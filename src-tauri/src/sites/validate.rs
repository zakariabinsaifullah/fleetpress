//! Checks on what a user typed for a site. Each failure names the field through its
//! error code, so the UI can show the message next to the right input.

use crate::error::{AppError, AppResult, code};

pub const MAX_NAME_LENGTH: usize = 100;
pub const MAX_TAGS: usize = 20;
pub const MAX_TAG_LENGTH: usize = 30;
pub const MAX_NOTES_LENGTH: usize = 10_000;
pub const MAX_EXTRA_URLS: usize = 10;
pub const MAX_EXCLUDED_SLUGS: usize = 200;

fn invalid(code: &'static str, message: impl Into<String>) -> AppError {
    AppError::Validation {
        code,
        message: message.into(),
    }
}

pub fn name(input: &str) -> AppResult<String> {
    let name = input.trim();
    if name.is_empty() {
        return Err(invalid(
            code::INVALID_SITE_NAME,
            "Give the site a name, so you can recognise it in your list.",
        ));
    }
    if name.chars().count() > MAX_NAME_LENGTH || name.chars().any(char::is_control) {
        return Err(invalid(
            code::INVALID_SITE_NAME,
            format!("Use a name of {MAX_NAME_LENGTH} characters or fewer."),
        ));
    }
    Ok(name.to_owned())
}

/// Trims tags, drops empty ones and repeats (ignoring letter case), and keeps their order.
pub fn tags(input: &[String]) -> AppResult<Vec<String>> {
    let mut tags: Vec<String> = Vec::new();
    for tag in input
        .iter()
        .map(|tag| tag.trim())
        .filter(|tag| !tag.is_empty())
    {
        if tag.chars().count() > MAX_TAG_LENGTH || tag.chars().any(|c| c.is_control() || c == ',') {
            return Err(invalid(
                code::INVALID_TAGS,
                format!("Keep each tag to {MAX_TAG_LENGTH} characters or fewer."),
            ));
        }
        if !tags
            .iter()
            .any(|existing| existing.to_lowercase() == tag.to_lowercase())
        {
            tags.push(tag.to_owned());
        }
    }
    if tags.len() > MAX_TAGS {
        return Err(invalid(
            code::INVALID_TAGS,
            format!("Use {MAX_TAGS} tags or fewer."),
        ));
    }
    Ok(tags)
}

pub fn notes(input: &str) -> AppResult<String> {
    if input.chars().count() > MAX_NOTES_LENGTH {
        return Err(invalid(
            code::INVALID_NOTES,
            format!("Keep notes to {MAX_NOTES_LENGTH} characters or fewer."),
        ));
    }
    Ok(input.trim_end().to_owned())
}

/// Plugin and theme slugs. These end up in remote commands in later phases, so the
/// allowed characters are strict: `^[a-z0-9._-]+$`.
pub fn slugs(input: &[String]) -> AppResult<Vec<String>> {
    let mut slugs: Vec<String> = Vec::new();
    for slug in input
        .iter()
        .map(|slug| slug.trim())
        .filter(|slug| !slug.is_empty())
    {
        if !is_slug(slug) {
            return Err(invalid(
                code::INVALID_SLUG,
                "A plugin or theme name here can only use a-z, 0-9, dots, dashes and underscores.",
            ));
        }
        if !slugs.iter().any(|existing| existing == slug) {
            slugs.push(slug.to_owned());
        }
    }
    if slugs.len() > MAX_EXCLUDED_SLUGS {
        return Err(invalid(
            code::INVALID_SLUG,
            format!("Use {MAX_EXCLUDED_SLUGS} entries or fewer."),
        ));
    }
    Ok(slugs)
}

pub fn is_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 200
        && slug != "."
        && slug != ".."
        // WP-CLI reads an argument starting with "-" as an option, even when it is
        // shell-quoted: "--all" would act on every plugin.
        && !slug.starts_with('-')
        && slug.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}

/// An SSH host name or IP address. `None` when left empty.
pub fn ssh_host(input: Option<&str>) -> AppResult<Option<String>> {
    let Some(host) = input.map(str::trim).filter(|host| !host.is_empty()) else {
        return Ok(None);
    };
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':');
    if host.len() > 253 || host.starts_with('-') || !host.chars().all(allowed) {
        return Err(invalid(
            code::INVALID_SSH_HOST,
            "Enter the server name only, for example ssh.example.com, without ssh:// or a username.",
        ));
    }
    Ok(Some(host.to_lowercase()))
}

pub fn ssh_port(input: Option<u16>) -> AppResult<Option<u16>> {
    match input {
        Some(0) => Err(invalid(
            code::INVALID_SSH_PORT,
            "Enter a port number from 1 to 65535. Most servers use 22.",
        )),
        other => Ok(other),
    }
}

/// An SSH username. `None` when left empty.
pub fn ssh_user(input: Option<&str>) -> AppResult<Option<String>> {
    let Some(user) = input.map(str::trim).filter(|user| !user.is_empty()) else {
        return Ok(None);
    };
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    if user.len() > 64 || user.starts_with('-') || !user.chars().all(allowed) {
        return Err(invalid(
            code::INVALID_SSH_USER,
            "An SSH username can only use letters, numbers, dots, dashes and underscores.",
        ));
    }
    Ok(Some(user.to_owned()))
}

/// The folder WordPress is in on the server. `None` when left empty.
pub fn wp_path(input: Option<&str>) -> AppResult<Option<String>> {
    let Some(path) = input.map(str::trim).filter(|path| !path.is_empty()) else {
        return Ok(None);
    };
    let starts_right = path.starts_with('/') || path == "~" || path.starts_with("~/");
    let has_bad_part = path.split('/').any(|part| part == "..");
    if !starts_right || has_bad_part || path.len() > 1024 || path.chars().any(char::is_control) {
        return Err(invalid(
            code::INVALID_WP_PATH,
            "Enter the full folder path, starting with / or ~/, for example ~/public_html.",
        ));
    }
    Ok(Some(path.trim_end_matches('/').to_owned()).map(|path| {
        if path.is_empty() {
            "/".to_owned()
        } else {
            path
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn names_are_trimmed_and_must_not_be_empty_or_too_long() {
        assert_eq!(name("  My Shop  ").expect("name"), "My Shop");
        assert_eq!(name("আমার দোকান").expect("bangla name"), "আমার দোকান");
        assert_eq!(name("   ").expect_err("empty").code(), "invalid_site_name");
        assert_eq!(
            name(&"x".repeat(MAX_NAME_LENGTH + 1))
                .expect_err("long")
                .code(),
            "invalid_site_name"
        );
        assert_eq!(
            name("line\nbreak").expect_err("control").code(),
            "invalid_site_name"
        );
    }

    #[test]
    fn tags_are_cleaned_and_deduplicated() {
        assert_eq!(
            tags(&strings(&[" client ", "", "VIP", "vip", "Client"])).expect("tags"),
            ["client", "VIP"]
        );
        assert_eq!(
            tags(&strings(&["a,b"])).expect_err("comma").code(),
            "invalid_tags"
        );
        assert_eq!(
            tags(&strings(&[&"x".repeat(MAX_TAG_LENGTH + 1)]))
                .expect_err("long")
                .code(),
            "invalid_tags"
        );
        let many: Vec<String> = (0..=MAX_TAGS).map(|n| format!("tag{n}")).collect();
        assert_eq!(tags(&many).expect_err("too many").code(), "invalid_tags");
    }

    #[test]
    fn slugs_allow_only_safe_characters() {
        assert_eq!(
            slugs(&strings(&[
                "woocommerce",
                " contact-form-7 ",
                "woocommerce",
                "my_plugin.v2"
            ]))
            .expect("slugs"),
            ["woocommerce", "contact-form-7", "my_plugin.v2"]
        );
        for hostile in [
            // An option to WP-CLI even when quoted: "--all" would act on every plugin.
            "--all",
            "-x",
            "; rm -rf /",
            "a b",
            "UPPER",
            "$(id)",
            "a/b",
            "..",
            "`x`",
            "plugin'",
        ] {
            assert_eq!(
                slugs(&strings(&[hostile])).expect_err(hostile).code(),
                "invalid_slug",
                "{hostile:?}"
            );
        }
    }

    #[test]
    fn ssh_fields_accept_normal_values_and_reject_tricks() {
        assert_eq!(
            ssh_host(Some(" SSH.Example.com ")).expect("host"),
            Some("ssh.example.com".to_owned())
        );
        assert_eq!(
            ssh_host(Some("192.168.1.10")).expect("ip"),
            Some("192.168.1.10".to_owned())
        );
        assert_eq!(ssh_host(Some("  ")).expect("empty"), None);
        assert_eq!(ssh_host(None).expect("none"), None);
        for bad in [
            "ssh://example.com",
            "user@example.com",
            "-oProxyCommand=x",
            "example.com;id",
            "exa mple.com",
        ] {
            assert_eq!(
                ssh_host(Some(bad)).expect_err(bad).code(),
                "invalid_ssh_host",
                "{bad:?}"
            );
        }

        assert_eq!(
            ssh_user(Some("fleet_user-1")).expect("user"),
            Some("fleet_user-1".to_owned())
        );
        for bad in ["root;id", "-l", "user name", "user@host", "$(id)"] {
            assert_eq!(
                ssh_user(Some(bad)).expect_err(bad).code(),
                "invalid_ssh_user",
                "{bad:?}"
            );
        }

        assert_eq!(ssh_port(Some(2222)).expect("port"), Some(2222));
        assert_eq!(ssh_port(None).expect("none"), None);
        assert_eq!(
            ssh_port(Some(0)).expect_err("zero").code(),
            "invalid_ssh_port"
        );
    }

    #[test]
    fn wordpress_paths_must_be_full_paths_without_parent_steps() {
        assert_eq!(
            wp_path(Some("~/public_html/")).expect("home"),
            Some("~/public_html".to_owned())
        );
        assert_eq!(
            wp_path(Some("/var/www/html")).expect("absolute"),
            Some("/var/www/html".to_owned())
        );
        assert_eq!(wp_path(Some("/")).expect("root"), Some("/".to_owned()));
        assert_eq!(wp_path(Some("")).expect("empty"), None);
        for bad in [
            "public_html",
            "../etc",
            "/var/www/../../etc",
            "~user/site",
            "/var/www\n/x",
        ] {
            assert_eq!(
                wp_path(Some(bad)).expect_err(bad).code(),
                "invalid_wp_path",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn notes_have_a_length_limit() {
        assert_eq!(
            notes("Call before updating.\n\n").expect("notes"),
            "Call before updating."
        );
        assert_eq!(
            notes(&"x".repeat(MAX_NOTES_LENGTH + 1))
                .expect_err("long")
                .code(),
            "invalid_notes"
        );
    }
}
