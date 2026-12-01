//! One WordPress site reached over SSH: where it is, how to run WP-CLI there, and the
//! helpers every operation uses.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use tokio::sync::OnceCell;

use super::client::{ExecOutput, SshSession};
use super::command::{RemotePath, Sh, in_dir};
use crate::error::{AppError, AppResult};

/// Reading information.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// Backups, restores and updates.
pub const WORK_TIMEOUT: Duration = Duration::from_secs(300);
/// PHP memory for the WP-CLI phar FleetPress installs.
const PHAR_MEMORY: &str = "memory_limit=512M";

/// Everything FleetPress keeps on a server lives under this folder in the SSH user's home.
pub fn fleetpress_dir() -> RemotePath {
    RemotePath::home(".fleetpress")
}

pub fn phar_path() -> RemotePath {
    RemotePath::home(".fleetpress/wp-cli.phar")
}

/// How WP-CLI is started on this server. Stored in `sites.wp_cli_cmd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WpCli {
    /// A `wp` command the host already provides.
    System,
    /// The `wp-cli.phar` FleetPress downloaded to `~/.fleetpress/`.
    Phar,
}

impl WpCli {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "wp",
            Self::Phar => "phar",
        }
    }

    pub fn parse(stored: &str) -> Option<Self> {
        match stored {
            "wp" => Some(Self::System),
            "phar" => Some(Self::Phar),
            _ => None,
        }
    }

    /// The start of a WP-CLI command line.
    pub fn base(self) -> Sh {
        match self {
            Self::System => Sh::new("wp"),
            Self::Phar => Sh::new("php")
                .flag("-d")
                .flag(PHAR_MEMORY)
                .path(&phar_path()),
        }
    }
}

/// The folders WordPress keeps its extensions in. Usually under `wp-content`, but a
/// site can move them, so they are asked from WordPress itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentDirs {
    pub plugins: RemotePath,
    pub themes: RemotePath,
    pub languages: RemotePath,
}

pub struct SshSite {
    pub(super) session: Arc<SshSession>,
    pub(super) site_id: String,
    pub(super) wp_path: RemotePath,
    pub(super) wp_cli: WpCli,
    /// WP-CLI refuses to run as root unless told to.
    pub(super) allow_root: bool,
    dirs: OnceCell<ContentDirs>,
}

impl SshSite {
    pub fn new(
        session: Arc<SshSession>,
        site_id: &str,
        wp_path: RemotePath,
        wp_cli: WpCli,
        allow_root: bool,
    ) -> Self {
        Self {
            session,
            site_id: site_id.to_owned(),
            wp_path,
            wp_cli,
            allow_root,
            dirs: OnceCell::new(),
        }
    }

    /// Builds `cd <wp_path> && <wp-cli> … --no-color`. The closure adds the WP-CLI words.
    pub(super) fn wp(&self, build: impl FnOnce(Sh) -> Sh) -> String {
        let mut command = build(self.wp_cli.base()).flag("--no-color");
        if self.allow_root {
            command = command.flag("--allow-root");
        }
        in_dir(&self.wp_path, command).build()
    }

    /// Like [`SshSite::wp`], without loading any plugin or theme. Use for anything that
    /// must work while a plugin is breaking the site.
    pub(super) fn wp_safe(&self, build: impl FnOnce(Sh) -> Sh) -> String {
        self.wp(|command| build(command).flag("--skip-plugins").flag("--skip-themes"))
    }

    pub(super) async fn run(&self, command: &str, limit: Duration) -> AppResult<ExecOutput> {
        self.session.exec(command, limit).await
    }

    /// Runs a command with `input` on its standard input.
    pub(super) async fn run_with_input(
        &self,
        command: &str,
        input: &[u8],
        limit: Duration,
    ) -> AppResult<ExecOutput> {
        self.session
            .exec_with_input(command, Some(input), limit)
            .await
    }

    /// Runs a command and fails with a friendly error unless it exits with 0.
    pub(super) async fn run_ok(&self, command: &str, limit: Duration) -> AppResult<ExecOutput> {
        self.run(command, limit).await?.into_success()
    }

    /// Where this site's backups are kept on the server.
    pub(super) fn backups_dir(&self) -> AppResult<RemotePath> {
        fleetpress_dir().join("backups")?.join(&self.site_id)
    }

    /// The plugin, theme and language folders, asked from WordPress once per connection.
    pub(super) async fn dirs(&self) -> AppResult<&ContentDirs> {
        self.dirs.get_or_try_init(|| self.find_dirs()).await
    }

    async fn find_dirs(&self) -> AppResult<ContentDirs> {
        const CODE: &str = "echo json_encode([WP_PLUGIN_DIR, get_theme_root(), WP_LANG_DIR]);";
        let command = self.wp_safe(|wp| wp.flag("eval").arg(CODE));
        let from_wordpress = match self.run(&command, READ_TIMEOUT).await? {
            output if output.succeeded() => parse_dirs(&output.stdout),
            _ => None,
        };
        // If WordPress itself cannot start, fall back to the standard layout so that
        // rescue still works.
        match from_wordpress {
            Some(dirs) => Ok(dirs),
            None => {
                let content = self.wp_path.join("wp-content")?;
                Ok(ContentDirs {
                    plugins: content.join("plugins")?,
                    themes: content.join("themes")?,
                    languages: content.join("languages")?,
                })
            }
        }
    }
}

fn parse_dirs(stdout: &str) -> Option<ContentDirs> {
    let [plugins, themes, languages]: [String; 3] = parse_json(stdout).ok()?;
    Some(ContentDirs {
        plugins: RemotePath::parse(&plugins).ok()?,
        themes: RemotePath::parse(&themes).ok()?,
        languages: RemotePath::parse(&languages).ok()?,
    })
}

/// Parses JSON from WP-CLI output. PHP notices can be printed before the JSON, so parsing
/// starts at the first `[` or `{`.
pub(super) fn parse_json<'a, T: Deserialize<'a>>(stdout: &'a str) -> AppResult<T> {
    let start = stdout.find(['[', '{']).unwrap_or(0);
    let mut stream = serde_json::Deserializer::from_str(&stdout[start..]).into_iter::<T>();
    match stream.next() {
        Some(Ok(value)) => Ok(value),
        Some(Err(error)) => Err(AppError::Internal(format!(
            "unexpected WP-CLI output ({error}): {stdout}"
        ))),
        None => Err(AppError::Internal(format!(
            "WP-CLI printed nothing where JSON was expected: {stdout}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_wp_cli_command_lines() {
        assert_eq!(
            WpCli::System.base().flag("core").flag("version").build(),
            "wp core version"
        );
        assert_eq!(
            WpCli::Phar.base().flag("core").flag("version").build(),
            "php -d memory_limit=512M \"$HOME\"/.fleetpress/wp-cli.phar core version"
        );
        for kind in [WpCli::System, WpCli::Phar] {
            assert_eq!(WpCli::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(
            WpCli::parse("rm -rf /"),
            None,
            "only the two known values are accepted"
        );
    }

    #[test]
    fn reads_json_after_php_notices() {
        let noisy = "PHP Notice:  Undefined index in /x.php on line 3\n[\"/a/plugins\",\"/a/themes\",\"/a/languages\"]\n";
        let dirs = parse_dirs(noisy).expect("dirs");
        assert_eq!(dirs.plugins.to_string(), "/a/plugins");
        assert_eq!(dirs.languages.to_string(), "/a/languages");
        assert_eq!(parse_dirs("Error: nope"), None);
        assert_eq!(
            parse_dirs("[\"relative\",\"/a\",\"/b\"]"),
            None,
            "a relative folder is not trusted"
        );
        assert!(parse_json::<Vec<String>>("").is_err());
    }
}
