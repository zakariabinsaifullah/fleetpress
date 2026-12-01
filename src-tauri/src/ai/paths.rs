//! Which files on a site an AI session may read or change (safety gate 2).
//!
//! Paths are always relative to the WordPress folder. Anything that could leave that
//! folder, or that holds secrets, is refused before a request reaches the site. The site
//! side resolves symlinks and calls [`inside_root`] on the real path as a second check.

use crate::error::{AppError, AppResult, code};

/// Longest path accepted, in bytes.
const MAX_PATH: usize = 512;

/// Files that are never read or written: secrets and FleetPress's own safety net.
const DENIED_NAMES: [&str; 6] = [
    "wp-config.php",
    "wp-config-sample.php",
    ".htpasswd",
    "fleetpress-rescue.php",
    "auth.json",
    "id_rsa",
];
const DENIED_PREFIXES: [&str; 3] = [".env", "id_ed25519", "id_ecdsa"];
const DENIED_EXTENSIONS: [&str; 7] = ["key", "pem", "p12", "pfx", "sql", "gz", "zip"];
/// Folders never entered: version control, and FleetPress's backups.
const DENIED_FOLDERS: [&str; 5] = [
    ".git",
    ".ssh",
    "fleetpress-backups",
    ".fleetpress",
    "fleetpress-connector",
];
/// What an edit may change. Others can be read (if not denied) but not written.
const EDITABLE_EXTENSIONS: [&str; 6] = ["php", "css", "js", "html", "txt", "json"];

/// A checked path inside the WordPress folder, with `/` separators and no `.` or `..`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitePath(String);

impl SitePath {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The file name's extension, lower-case.
    pub fn extension(&self) -> Option<String> {
        let name = self.0.rsplit('/').next()?;
        let (stem, extension) = name.rsplit_once('.')?;
        (!stem.is_empty()).then(|| extension.to_ascii_lowercase())
    }

    pub fn is_php(&self) -> bool {
        self.extension().as_deref() == Some("php")
    }
}

fn refused(message: impl Into<String>) -> AppError {
    AppError::Validation {
        code: code::AI_PATH_REFUSED,
        message: message.into(),
    }
}

/// Checks a path an AI tool asked for. Refuses anything outside the WordPress folder,
/// secrets, and FleetPress's own files.
pub fn check(input: &str) -> AppResult<SitePath> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_PATH {
        return Err(refused("That is not a valid file path."));
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with('~')
        || trimmed.starts_with('-')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.chars().any(char::is_control)
    {
        return Err(refused(
            "Use a path inside the WordPress folder, such as wp-content/themes/my-theme/style.css.",
        ));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in trimmed.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(refused("Paths may not go up out of the WordPress folder.")),
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Err(refused("That is not a valid file path."));
    }
    for folder in &parts[..parts.len() - 1] {
        if DENIED_FOLDERS
            .iter()
            .any(|denied| folder.eq_ignore_ascii_case(denied))
        {
            return Err(refused("FleetPress does not let AI look in that folder."));
        }
    }
    let name = parts[parts.len() - 1].to_ascii_lowercase();
    let path = SitePath(parts.join("/"));
    let denied_name = DENIED_NAMES.contains(&name.as_str())
        || DENIED_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
        || path
            .extension()
            .is_some_and(|extension| DENIED_EXTENSIONS.contains(&extension.as_str()));
    if denied_name {
        return Err(refused(
            "That file can hold passwords or keys, so AI may not read or change it.",
        ));
    }
    Ok(path)
}

/// Like [`check`], and the file must be a kind an edit may change.
pub fn check_editable(input: &str) -> AppResult<SitePath> {
    let path = check(input)?;
    match path.extension() {
        Some(extension) if EDITABLE_EXTENSIONS.contains(&extension.as_str()) => Ok(path),
        _ => Err(refused(
            "AI may only change PHP, CSS, JavaScript, HTML, text and JSON files.",
        )),
    }
}

/// Whether `resolved` (a real path, symlinks followed, as the server reports it) is still
/// inside `root` (the real WordPress folder). Catches a symlink pointing out of the site.
pub fn inside_root(root: &str, resolved: &str) -> bool {
    let root = root.trim_end_matches('/');
    !root.is_empty()
        && resolved
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/') && !rest.split('/').any(|part| part == ".."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paths_inside_the_site_are_accepted_and_normalised() {
        assert_eq!(
            check("wp-content/themes/shop/./style.css")
                .expect("ok")
                .as_str(),
            "wp-content/themes/shop/style.css"
        );
        assert!(check("index.php").expect("ok").is_php());
    }

    #[test]
    fn traversal_and_absolute_paths_are_refused() {
        for bad in [
            "../wp-config.php",
            "wp-content/../../etc/passwd",
            "/etc/passwd",
            "~/.ssh/id_rsa",
            "C:\\Windows\\win.ini",
            "wp-content\\..\\x",
            "-rf",
            "",
            "a\nb",
            "..",
        ] {
            assert_eq!(
                check(bad).expect_err(bad).code(),
                "ai_path_refused",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn secrets_and_fleetpress_files_are_on_the_deny_list() {
        for bad in [
            "wp-config.php",
            "WP-CONFIG.PHP",
            "sub/wp-config.php",
            ".env",
            ".env.production",
            ".htpasswd",
            "keys/site.pem",
            "backup.sql",
            "db.sql.gz",
            ".git/config",
            "wp-content/uploads/fleetpress-backups/x.php",
            "wp-content/plugins/fleetpress-connector/fleetpress-connector.php",
            "wp-content/mu-plugins/fleetpress-rescue.php",
            "home/.ssh/authorized_keys",
        ] {
            assert_eq!(
                check(bad).expect_err(bad).code(),
                "ai_path_refused",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn only_some_kinds_of_file_can_be_edited() {
        assert!(check_editable("wp-content/themes/t/functions.php").is_ok());
        assert!(check_editable("wp-content/themes/t/style.css").is_ok());
        assert!(check(".htaccess").is_ok(), "readable");
        assert!(check_editable(".htaccess").is_err(), "but not editable");
        assert!(check_editable("wp-content/uploads/photo.jpg").is_err());
    }

    #[test]
    fn a_symlink_that_resolves_outside_the_site_is_caught() {
        let root = "/var/www/html";
        assert!(inside_root(
            root,
            "/var/www/html/wp-content/themes/t/style.css"
        ));
        assert!(inside_root("/var/www/html/", "/var/www/html/index.php"));
        assert!(!inside_root(root, "/etc/passwd"));
        assert!(
            !inside_root(root, "/var/www/html-other/index.php"),
            "a sibling folder"
        );
        assert!(
            !inside_root(root, "/var/www/html"),
            "the folder itself is not a file in it"
        );
        assert!(!inside_root(root, "/var/www/html/../x"));
        assert!(!inside_root("", "/anything"));
    }
}
