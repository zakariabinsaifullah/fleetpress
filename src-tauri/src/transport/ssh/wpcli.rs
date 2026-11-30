//! Finding out what a server can do (PHP, WP-CLI), and installing WP-CLI when the host
//! does not provide it.

use serde::Serialize;

use super::client::SshSession;
use super::command::Sh;
use super::errors;
use super::site::{READ_TIMEOUT, WORK_TIMEOUT, WpCli, fleetpress_dir, phar_path};
use crate::error::{AppError, AppResult};

/// The WP-CLI release FleetPress installs. Pinned so the checksum is known in advance.
pub const WP_CLI_VERSION: &str = "2.12.0";

fn phar_url() -> String {
    format!(
        "https://github.com/wp-cli/wp-cli/releases/download/v{WP_CLI_VERSION}/wp-cli-{WP_CLI_VERSION}.phar"
    )
}

/// What FleetPress found on a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    /// Command-line PHP version, or `None` if PHP is not available.
    pub php_version: Option<String>,
    /// Version of the host's own `wp` command, if there is one.
    pub system_wp_cli: Option<String>,
    /// Version of the WP-CLI FleetPress installed earlier, if any.
    pub installed_wp_cli: Option<String>,
    /// Logged in as root. It works, but files WordPress creates may end up owned by root.
    pub is_root: bool,
}

impl ServerInfo {
    /// The WP-CLI to use: the host's own if it has one, else the one FleetPress installed.
    pub fn usable_wp_cli(&self) -> Option<WpCli> {
        if self.system_wp_cli.is_some() {
            Some(WpCli::System)
        } else if self.installed_wp_cli.is_some() {
            Some(WpCli::Phar)
        } else {
            None
        }
    }
}

/// `WP-CLI 2.12.0` → `2.12.0`.
fn parse_wp_cli_version(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("WP-CLI "))
        .map(|version| version.trim().to_owned())
}

/// `PHP 8.3.14 (cli) (built: …)` → `8.3.14`.
fn parse_php_version(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .next()?
        .trim()
        .strip_prefix("PHP ")?
        .split_whitespace()
        .next()
        .map(str::to_owned)
}

async fn wp_cli_version(
    session: &SshSession,
    kind: WpCli,
    is_root: bool,
) -> AppResult<Option<String>> {
    let mut command = kind.base().flag("--version");
    if is_root {
        command = command.flag("--allow-root");
    }
    let output = session
        .exec(&command.quiet_errors().build(), READ_TIMEOUT)
        .await?;
    Ok(if output.succeeded() {
        parse_wp_cli_version(&output.stdout)
    } else {
        None
    })
}

/// Looks at the server: who we are, whether PHP runs, and which WP-CLI is there.
pub async fn inspect(session: &SshSession) -> AppResult<ServerInfo> {
    let whoami = session
        .exec(&Sh::new("id").flag("-u").build(), READ_TIMEOUT)
        .await?;
    let is_root = whoami.stdout.trim() == "0";
    let php = session
        .exec(
            &Sh::new("php").flag("-v").quiet_errors().build(),
            READ_TIMEOUT,
        )
        .await?;
    Ok(ServerInfo {
        php_version: if php.succeeded() {
            parse_php_version(&php.stdout)
        } else {
            None
        },
        system_wp_cli: wp_cli_version(session, WpCli::System, is_root).await?,
        installed_wp_cli: wp_cli_version(session, WpCli::Phar, is_root).await?,
        is_root,
    })
}

/// A SHA-512 checksum is 128 hexadecimal characters.
fn parse_sha512(text: &str) -> Option<String> {
    let hash = text.split_whitespace().next()?.to_lowercase();
    (hash.len() == 128 && hash.chars().all(|c| c.is_ascii_hexdigit())).then_some(hash)
}

/// The checksum WP-CLI's authors published for the release, fetched by this computer
/// (not by the server), so the server's download is checked against an independent copy.
async fn published_sha512() -> AppResult<String> {
    let url = format!("{}.sha512", phar_url());
    let failed = |detail: String| {
        errors::wp_cli_download_failed(format!("could not fetch the official checksum: {detail}"))
    };
    let response = reqwest::Client::builder()
        .timeout(READ_TIMEOUT)
        .build()
        .map_err(|error| failed(error.to_string()))?
        .get(&url)
        .send()
        .await
        .map_err(|error| failed(error.to_string()))?;
    if !response.status().is_success() {
        return Err(failed(format!("HTTP {}", response.status())));
    }
    let text = response
        .text()
        .await
        .map_err(|error| failed(error.to_string()))?;
    parse_sha512(&text)
        .ok_or_else(|| failed("the checksum file was not in the expected form".into()))
}

/// Compares the checksum of the downloaded file with the published one.
pub(super) fn verify_checksum(expected: &str, actual_output: &str) -> AppResult<()> {
    let actual = parse_sha512(actual_output)
        .unwrap_or_else(|| actual_output.trim().chars().take(128).collect());
    if actual == expected.to_lowercase() {
        Ok(())
    } else {
        Err(errors::wp_cli_checksum_mismatch(expected, &actual))
    }
}

/// Downloads `wp-cli.phar` to `~/.fleetpress/`, checks it against the published SHA-512,
/// and only then puts it in place. Returns the installed version.
pub async fn install(session: &SshSession) -> AppResult<String> {
    let info = inspect(session).await?;
    if info.php_version.is_none() {
        return Err(errors::php_missing(None));
    }
    let expected = published_sha512().await?;
    install_with_checksum(session, &expected, info.is_root).await
}

pub(super) async fn install_with_checksum(
    session: &SshSession,
    expected_sha512: &str,
    is_root: bool,
) -> AppResult<String> {
    let download = fleetpress_dir().join("wp-cli.phar.download")?;
    let url = phar_url();
    // curl if the server has it, else wget.
    let fetch = Sh::new("mkdir")
        .flag("-p")
        .path(&fleetpress_dir())
        .and(Sh::new("chmod").flag("700").path(&fleetpress_dir()))
        .and(
            Sh::new("curl")
                .flag("-fsSL")
                .flag("-o")
                .path(&download)
                .arg(&url)
                .or(Sh::new("wget")
                    .flag("-q")
                    .flag("-O")
                    .path(&download)
                    .arg(&url))
                .group(),
        )
        .build();
    let fetched = session.exec(&fetch, WORK_TIMEOUT).await?;
    if !fetched.succeeded() {
        let _ = session
            .exec(
                &Sh::new("rm").flag("-f").path(&download).build(),
                READ_TIMEOUT,
            )
            .await;
        return Err(errors::wp_cli_download_failed(format!(
            "exit code {}\n{}",
            fetched.exit, fetched.stderr
        )));
    }

    // PHP is always there (WP-CLI needs it), so use it to hash the file.
    let hash = Sh::new("php")
        .flag("-r")
        .arg("echo hash_file('sha512', $argv[1]);")
        .path(&download)
        .build();
    let hashed = session.exec(&hash, READ_TIMEOUT).await?.into_success()?;
    if let Err(mismatch) = verify_checksum(expected_sha512, &hashed.stdout) {
        let _ = session
            .exec(
                &Sh::new("rm").flag("-f").path(&download).build(),
                READ_TIMEOUT,
            )
            .await;
        return Err(mismatch);
    }

    let place = Sh::new("mv")
        .flag("-f")
        .path(&download)
        .path(&phar_path())
        .and(Sh::new("chmod").flag("600").path(&phar_path()))
        .build();
    session.exec(&place, READ_TIMEOUT).await?.into_success()?;
    wp_cli_version(session, WpCli::Phar, is_root)
        .await?
        .ok_or_else(|| AppError::Internal("WP-CLI was installed but does not run".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_version_lines() {
        assert_eq!(
            parse_wp_cli_version("WP-CLI 2.12.0\n").as_deref(),
            Some("2.12.0")
        );
        assert_eq!(
            parse_wp_cli_version("PHP Deprecated: x\nWP-CLI 2.10.0").as_deref(),
            Some("2.10.0")
        );
        assert_eq!(parse_wp_cli_version("bash: wp: command not found"), None);
        assert_eq!(
            parse_php_version("PHP 8.3.14 (cli) (built: Nov 21 2026 12:00:00) (NTS)\nCopyright")
                .as_deref(),
            Some("8.3.14")
        );
        assert_eq!(parse_php_version(""), None);
    }

    #[test]
    fn prefers_the_hosts_own_wp_cli() {
        let info = |system: Option<&str>, installed: Option<&str>| ServerInfo {
            php_version: Some("8.3.0".into()),
            system_wp_cli: system.map(str::to_owned),
            installed_wp_cli: installed.map(str::to_owned),
            is_root: false,
        };
        assert_eq!(
            info(Some("2.11.0"), Some("2.12.0")).usable_wp_cli(),
            Some(WpCli::System)
        );
        assert_eq!(
            info(None, Some("2.12.0")).usable_wp_cli(),
            Some(WpCli::Phar)
        );
        assert_eq!(info(None, None).usable_wp_cli(), None);
    }

    #[test]
    fn accepts_a_matching_checksum_and_rejects_a_corrupted_download() {
        let good = "a".repeat(128);
        let other = format!("{}b", "a".repeat(127));

        verify_checksum(&good, &good).expect("same hash");
        verify_checksum(&good.to_uppercase(), &format!("{good}  wp-cli.phar\n"))
            .expect("case and file name do not matter");

        for bad in [other.as_str(), "", "not a hash", &good[..127]] {
            let error = verify_checksum(&good, bad).expect_err("mismatch");
            assert_eq!(error.code(), "wp_cli_checksum_mismatch", "{bad:?}");
        }
    }

    #[test]
    fn only_accepts_well_formed_published_checksums() {
        assert_eq!(
            parse_sha512(&format!("{}  wp-cli-2.12.0.phar\n", "0f".repeat(64))),
            Some("0f".repeat(64))
        );
        assert_eq!(parse_sha512("<html>Not Found</html>"), None);
        assert_eq!(parse_sha512(&"g".repeat(128)), None);
        assert_eq!(parse_sha512(""), None);
    }

    #[test]
    fn downloads_the_pinned_release_from_the_official_location() {
        assert_eq!(
            phar_url(),
            "https://github.com/wp-cli/wp-cli/releases/download/v2.12.0/wp-cli-2.12.0.phar"
        );
    }
}
