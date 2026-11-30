//! Site address handling: turn what a user typed into one canonical form.

use reqwest::Url;

use crate::error::{AppError, AppResult, code};

fn invalid(message: &str) -> AppError {
    AppError::Validation {
        code: code::INVALID_SITE_URL,
        message: message.to_owned(),
    }
}

/// Normalizes a site address so the same site always has the same text:
/// `Example.com/` and `https://example.com` both become `https://example.com`.
///
/// - `https://` is assumed when no scheme is typed
/// - only `http` and `https` are accepted, and never with a username or password
/// - the host is lower-cased, default ports and the trailing slash are dropped
/// - the path is kept (WordPress can live in a subfolder); query and fragment are dropped
pub fn normalize_site_url(input: &str) -> AppResult<String> {
    let typed = input.trim();
    if typed.is_empty() {
        return Err(invalid(
            "Enter the address of the site, for example https://example.com.",
        ));
    }
    if typed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(invalid("A site address cannot contain spaces."));
    }

    let with_scheme = if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    let mut url = Url::parse(&with_scheme).map_err(|_| {
        invalid("This does not look like a site address. Try something like https://example.com.")
    })?;

    if !matches!(url.scheme(), "http" | "https") {
        return Err(invalid(
            "A site address must start with https:// or http://.",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(invalid(
            "Remove the username and password from the address.",
        ));
    }
    let has_usable_host = url
        .host_str()
        .is_some_and(|host| host.contains('.') || is_local_host(host) || host.contains(':'));
    if !has_usable_host {
        return Err(invalid(
            "This does not look like a site address. Try something like https://example.com.",
        ));
    }

    url.set_query(None);
    url.set_fragment(None);
    let normalized = url.to_string();
    Ok(normalized.trim_end_matches('/').to_owned())
}

/// Whether an already-normalized URL is plain `http://` to somewhere other than this computer.
/// The connector plugin refuses that, because signed requests must travel over HTTPS.
pub fn is_insecure_remote(normalized_url: &str) -> bool {
    Url::parse(normalized_url)
        .is_ok_and(|url| url.scheme() == "http" && !url.host_str().is_some_and(is_local_host))
}

fn is_local_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]") || host.ends_with(".localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_the_ways_people_type_an_address() {
        for (typed, expected) in [
            ("example.com", "https://example.com"),
            ("  Example.COM/  ", "https://example.com"),
            ("https://example.com/", "https://example.com"),
            ("HTTPS://WWW.Example.com", "https://www.example.com"),
            ("http://example.com", "http://example.com"),
            ("https://example.com:443/", "https://example.com"),
            ("http://example.com:80", "http://example.com"),
            ("https://example.com:8443", "https://example.com:8443"),
            ("example.com/blog/", "https://example.com/blog"),
            (
                "https://example.com/blog/?utm=1#top",
                "https://example.com/blog",
            ),
            ("https://example.com/Shop/WP", "https://example.com/Shop/WP"),
            ("localhost:8081", "https://localhost:8081"),
            ("http://localhost:8081/", "http://localhost:8081"),
            ("http://127.0.0.1:8082", "http://127.0.0.1:8082"),
            ("https://বাংলা.example", "https://xn--54b7fta0cc.example"),
        ] {
            assert_eq!(
                normalize_site_url(typed).expect(typed),
                expected,
                "typed: {typed:?}"
            );
        }
    }

    #[test]
    fn the_same_site_typed_differently_gives_the_same_address() {
        let forms = [
            "example.com",
            "https://example.com/",
            "HTTPS://EXAMPLE.COM",
            " example.com/#x ",
        ];
        let normalized: Vec<String> = forms
            .iter()
            .map(|form| normalize_site_url(form).expect(form))
            .collect();
        assert!(
            normalized.iter().all(|url| url == "https://example.com"),
            "{normalized:?}"
        );
    }

    #[test]
    fn rejects_things_that_are_not_site_addresses() {
        for typed in [
            "",
            "   ",
            "my site.com",
            "ftp://example.com",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://user:pass@example.com",
            "https://user@example.com",
            "https://",
            "example",
            "https://exa mple.com",
            "example.com\nevil.com",
        ] {
            let error = normalize_site_url(typed).expect_err(typed);
            assert_eq!(error.code(), "invalid_site_url", "typed: {typed:?}");
        }
    }

    #[test]
    fn knows_which_addresses_are_plain_http_to_a_remote_server() {
        assert!(is_insecure_remote("http://example.com"));
        assert!(!is_insecure_remote("https://example.com"));
        assert!(!is_insecure_remote("http://localhost:8082"));
        assert!(!is_insecure_remote("http://127.0.0.1:8082"));
        assert!(!is_insecure_remote("http://dev.localhost"));
    }
}
