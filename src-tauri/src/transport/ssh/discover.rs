//! Finding the WordPress folder on a server.

use serde::Serialize;

use super::client::SshSession;
use super::command::{RemotePath, Sh, in_dir};
use super::site::{READ_TIMEOUT, WpCli};
use crate::error::AppResult;
use crate::sites::url::normalize_site_url;

const MAX_CANDIDATES: usize = 20;

/// The usual places hosts put WordPress, searched three folders deep. These are fixed
/// text chosen by FleetPress (the `*` must reach the shell unquoted to match folders).
const SEARCH: &str = "find \"$HOME\"/public_html \"$HOME\"/www \"$HOME\"/htdocs \"$HOME\"/domains/*/public_html \"$HOME\"/sites/*/public /var/www/* \"$HOME\" -maxdepth 3 -name wp-load.php -not -path '*/.fleetpress/*' 2>/dev/null | head -n 50";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WpCandidate {
    /// The folder that contains `wp-load.php`.
    pub path: String,
    /// The address this WordPress says it has, when it could be asked.
    pub site_url: Option<String>,
    /// That address is the same as the site being connected.
    pub matches: bool,
}

/// Turns `find` output into a list of folders: each once, in the order found.
fn folders_from(find_output: &str) -> Vec<String> {
    let mut folders: Vec<String> = Vec::new();
    for line in find_output.lines() {
        let Some(folder) = line.trim().strip_suffix("/wp-load.php") else {
            continue;
        };
        let folder = if folder.is_empty() { "/" } else { folder };
        if RemotePath::parse(folder).is_ok() && !folders.iter().any(|known| known == folder) {
            folders.push(folder.to_owned());
        }
    }
    folders.truncate(MAX_CANDIDATES);
    folders
}

/// Whether two site addresses are the same site, ignoring `http`/`https`, `www.` and a trailing slash.
fn same_site(a: &str, b: &str) -> bool {
    let key = |url: &str| {
        normalize_site_url(url).ok().map(|normalized| {
            let without_scheme = normalized
                .split_once("://")
                .map(|(_, rest)| rest.to_owned())
                .unwrap_or(normalized);
            without_scheme
                .strip_prefix("www.")
                .map(str::to_owned)
                .unwrap_or(without_scheme)
        })
    };
    matches!((key(a), key(b)), (Some(a), Some(b)) if a == b)
}

/// Looks for WordPress installs and says which one belongs to `site_url`.
/// Without WP-CLI the folders are still listed, but cannot be matched to the address.
pub async fn find_wordpress(
    session: &SshSession,
    wp_cli: Option<WpCli>,
    is_root: bool,
    site_url: &str,
) -> AppResult<Vec<WpCandidate>> {
    let found = session.exec(SEARCH, READ_TIMEOUT).await?;
    let mut candidates = Vec::new();
    for path in folders_from(&found.stdout) {
        let reported = match wp_cli {
            Some(wp_cli) => reported_url(session, wp_cli, is_root, &path).await,
            None => None,
        };
        let matches = reported
            .as_deref()
            .is_some_and(|reported| same_site(reported, site_url));
        candidates.push(WpCandidate {
            path,
            site_url: reported,
            matches,
        });
    }
    // The matching install first.
    candidates.sort_by_key(|candidate| !candidate.matches);
    Ok(candidates)
}

async fn reported_url(
    session: &SshSession,
    wp_cli: WpCli,
    is_root: bool,
    folder: &str,
) -> Option<String> {
    let dir = RemotePath::parse(folder).ok()?;
    let mut wp = wp_cli
        .base()
        .flag("option")
        .flag("get")
        .flag("siteurl")
        .flag("--skip-plugins")
        .flag("--skip-themes")
        .flag("--no-color");
    if is_root {
        wp = wp.flag("--allow-root");
    }
    let output = session
        .exec(&in_dir(&dir, wp).quiet_errors().build(), READ_TIMEOUT)
        .await
        .ok()?;
    let url = output.stdout.lines().last()?.trim();
    (output.succeeded() && url.starts_with("http")).then(|| url.to_owned())
}

/// Whether a folder the user typed really contains WordPress.
pub async fn is_wordpress_folder(session: &SshSession, folder: &RemotePath) -> AppResult<bool> {
    let file = folder.join("wp-load.php")?;
    Ok(session
        .exec(
            &Sh::new("test").flag("-f").path(&file).build(),
            READ_TIMEOUT,
        )
        .await?
        .succeeded())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_each_folder_once_in_the_order_found() {
        let output = "/var/www/html/wp-load.php\n/home/u/public_html/wp-load.php\n/home/u/public_html/wp-load.php\n\
                      /home/u/domains/shop.example/public_html/wp-load.php\nnot a match\n/home/u/a b/wp-load.php\n";
        assert_eq!(
            folders_from(output),
            [
                "/var/www/html",
                "/home/u/public_html",
                "/home/u/domains/shop.example/public_html",
                "/home/u/a b",
            ]
        );
        assert_eq!(folders_from(""), Vec::<String>::new());
        let many: String = (0..40)
            .map(|n| format!("/srv/site{n}/wp-load.php\n"))
            .collect();
        assert_eq!(folders_from(&many).len(), MAX_CANDIDATES);
    }

    #[test]
    fn matches_addresses_ignoring_scheme_www_and_trailing_slash() {
        assert!(same_site("https://example.com", "http://www.example.com/"));
        assert!(same_site("http://localhost:8081", "http://localhost:8081/"));
        assert!(same_site(
            "https://example.com/blog",
            "https://example.com/blog/"
        ));
        assert!(!same_site(
            "https://example.com",
            "https://shop.example.com"
        ));
        assert!(!same_site(
            "https://example.com",
            "https://example.com/blog"
        ));
        assert!(!same_site("https://example.com", "nonsense value"));
    }
}
