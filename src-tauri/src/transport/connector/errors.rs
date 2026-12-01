//! Friendly errors for connector mode. The plugin answers with a code; this turns each
//! code, and each way a request can fail before reaching the plugin, into a plain
//! message with a next step.

use serde::Deserialize;

use crate::error::{AppError, code};

fn site(code: &'static str, message: &str, hint: &'static str, detail: Option<String>) -> AppError {
    AppError::Site {
        code,
        message: message.to_owned(),
        hint: Some(hint),
        detail,
    }
}

pub fn not_paired() -> AppError {
    site(
        code::CONNECTOR_NOT_PAIRED,
        "This site is not connected to the FleetPress Connector plugin yet.",
        "Open the site's Connection tab and finish connecting.",
        None,
    )
}

pub fn unauthorized() -> AppError {
    site(
        code::CONNECTOR_UNAUTHORIZED,
        "The site no longer accepts this FleetPress app.",
        "Someone may have disconnected the app in WordPress, or the administrator who connected it was removed. Connect the site again with a new pairing code.",
        None,
    )
}

pub fn clock_wrong(seconds: i64) -> AppError {
    site(
        code::CONNECTOR_CLOCK_WRONG,
        "This computer's clock and the site's clock disagree, so the site refused the request.",
        "Set this computer's date and time to automatic, then try again.",
        Some(format!(
            "the clocks differ by about {seconds} seconds; the limit is 300"
        )),
    )
}

pub fn not_installed(detail: String) -> AppError {
    site(
        code::CONNECTOR_NOT_INSTALLED,
        "FleetPress could not find the Connector plugin on this site.",
        "In WordPress, check under Plugins that FleetPress Connector is installed and activated.",
        Some(detail),
    )
}

pub fn blocked(detail: String) -> AppError {
    site(
        code::CONNECTOR_BLOCKED,
        "Something on the site is blocking FleetPress.",
        "A security plugin or the host's firewall is probably blocking the WordPress REST API. Allow requests to /wp-json/fleetpress/ in that plugin or ask your host.",
        Some(detail),
    )
}

pub fn busy() -> AppError {
    site(
        code::CONNECTOR_BUSY,
        "The site is still busy with FleetPress's previous request.",
        "Wait a minute and try again.",
        None,
    )
}

pub fn timeout() -> AppError {
    site(
        code::CONNECTOR_TIMEOUT,
        "The site took too long to answer.",
        "Try again. Slow hosting can need a second attempt.",
        None,
    )
}

pub fn unreachable(detail: String) -> AppError {
    site(
        code::CONNECTOR_UNREACHABLE,
        "FleetPress could not reach the site.",
        "Check your internet connection and that the site's address is right.",
        Some(detail),
    )
}

pub fn redirected(location: String) -> AppError {
    site(
        code::CONNECTOR_REDIRECTED,
        "The site sent FleetPress to a different address.",
        "The site's address may have changed (for example to www or https). Edit the site and use the address shown in the technical details.",
        Some(format!("redirected to: {location}")),
    )
}

pub fn too_old(found: &str, needed: &str) -> AppError {
    site(
        code::CONNECTOR_TOO_OLD,
        "The Connector plugin on this site is too old for this version of FleetPress.",
        "Update the FleetPress Connector plugin on the site.",
        Some(format!(
            "the site has version {found}; version {needed} or newer is needed"
        )),
    )
}

pub fn filesystem_credentials_required() -> AppError {
    site(
        code::FILESYSTEM_CREDENTIALS_REQUIRED,
        "WordPress on this site asks for FTP details before it can change files, so FleetPress cannot update it.",
        "Ask your host to let WordPress write its own files, or connect this site over SSH instead.",
        None,
    )
}

pub fn pairing_failed() -> AppError {
    site(
        code::PAIRING_FAILED,
        "That pairing code did not work.",
        "Codes work once and for ten minutes. In WordPress, open Tools → FleetPress, create a new code and type it in.",
        None,
    )
}

pub fn pairing_rate_limited() -> AppError {
    site(
        code::PAIRING_RATE_LIMITED,
        "Too many pairing attempts.",
        "Wait ten minutes, create a new code in WordPress, and try again.",
        None,
    )
}

pub fn needs_https() -> AppError {
    AppError::Validation {
        code: code::CONNECTOR_NEEDS_HTTPS,
        message: "The plugin connection needs an address that starts with https://.".into(),
    }
}

pub fn upload_too_large() -> AppError {
    site(
        code::UPLOAD_TOO_LARGE,
        "This file is larger than the site accepts.",
        "Ask your host to raise the upload limit (post_max_size), or install the plugin from WordPress itself.",
        None,
    )
}

pub fn in_maintenance() -> AppError {
    site(
        code::SITE_IN_MAINTENANCE,
        "The site is showing WordPress's \"briefly unavailable for scheduled maintenance\" page.",
        "This clears by itself within ten minutes of an update. Try again shortly.",
        None,
    )
}

pub fn site_broken(status: u16, detail: String) -> AppError {
    site(
        code::SITE_BROKEN,
        "The site is showing an error instead of answering FleetPress.",
        "Open the site in a browser. If it shows a critical error, a plugin or theme is broken; FleetPress's rescue can switch it off.",
        Some(format!("HTTP {status}\n{detail}")),
    )
}

pub fn backup_failed(detail: String) -> AppError {
    site(
        code::BACKUP_FAILED,
        "FleetPress could not make a backup, so it did not change anything.",
        "Check that the hosting account has free disk space, then try again.",
        Some(detail),
    )
}

pub fn restore_failed(detail: String) -> AppError {
    site(
        code::RESTORE_FAILED,
        "FleetPress could not put the backup back.",
        "The backup file is still on the site. Open the technical details, and contact your host if the site is not loading.",
        Some(detail),
    )
}

pub fn invalid_backup() -> AppError {
    site(
        code::INVALID_BACKUP,
        "That backup is no longer on the site.",
        "Refresh the list of backups and try again.",
        None,
    )
}

pub fn other(detail: String) -> AppError {
    site(
        code::CONNECTOR_ERROR,
        "The site reported a problem while FleetPress was working.",
        "Open the technical details to see what the site said.",
        Some(detail),
    )
}

/// How WordPress describes an error in JSON.
#[derive(Debug, Deserialize)]
struct WpError {
    code: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    data: Option<WpErrorData>,
}

#[derive(Debug, Deserialize)]
struct WpErrorData {
    #[serde(default)]
    detail: Option<String>,
}

/// Maps a plugin error code to a friendly error.
pub fn from_code(
    wp_code: &str,
    message: &str,
    detail: Option<&str>,
    clock_skew_seconds: Option<i64>,
) -> AppError {
    let described = match detail.filter(|detail| !detail.is_empty()) {
        Some(detail) => format!("{wp_code}: {message}\n{detail}"),
        None => format!("{wp_code}: {message}"),
    };
    match wp_code {
        "fleetpress_unauthorized" => match clock_skew_seconds {
            // The plugin allows 300 seconds. Past most of that, the clock is the likely cause.
            Some(skew) if skew.abs() > 240 => clock_wrong(skew),
            _ => unauthorized(),
        },
        "rest_no_route" => not_installed(described),
        "rest_forbidden"
        | "rest_cannot_access"
        | "rest_disabled"
        | "rest_login_required"
        | "rest_not_logged_in" => blocked(described),
        "fleetpress_busy" => busy(),
        "fleetpress_filesystem_credentials_required" => filesystem_credentials_required(),
        "fleetpress_pairing_failed" | "fleetpress_invalid_key" => pairing_failed(),
        "fleetpress_rate_limited" => pairing_rate_limited(),
        "fleetpress_https_required" => needs_https(),
        "fleetpress_backup_failed" | "fleetpress_backup_required" => backup_failed(described),
        "fleetpress_restore_failed" => restore_failed(described),
        "fleetpress_backup_not_found" => invalid_backup(),
        "fleetpress_file_access_off" => site(
            code::FILE_ACCESS_OFF,
            "File access is switched off on this site.",
            "In WordPress, open Tools → FleetPress and switch on file access for AI, then try again.",
            None,
        ),
        "fleetpress_path_refused" => site(
            code::AI_PATH_REFUSED,
            "The site did not let FleetPress use that file.",
            "AI can only use files inside the WordPress folder, and never files that hold passwords or keys.",
            Some(described),
        ),
        "fleetpress_php_invalid" | "fleetpress_file_changed" | "fleetpress_no_seo_plugin" => site(
            code::AI_VALIDATION_FAILED,
            "The site refused the change, so nothing was changed.",
            "Open the technical details to see why.",
            Some(described),
        ),
        _ => other(described),
    }
}

/// Turns a failed HTTP response into a friendly error.
pub fn from_response(
    status: u16,
    body: &str,
    location: Option<&str>,
    clock_skew_seconds: Option<i64>,
) -> AppError {
    if (300..400).contains(&status) {
        return redirected(location.unwrap_or("(no address given)").to_owned());
    }
    if let Ok(error) = serde_json::from_str::<WpError>(body) {
        let detail = error.data.and_then(|data| data.detail);
        return from_code(
            &error.code,
            &error.message,
            detail.as_deref(),
            clock_skew_seconds,
        );
    }
    // Not JSON: the request never reached the plugin, or WordPress itself is broken.
    let excerpt: String = body.chars().filter(|c| !c.is_control()).take(300).collect();
    let lower = body.to_lowercase();
    if status == 413 {
        upload_too_large()
    } else if lower.contains("briefly unavailable for scheduled maintenance") {
        in_maintenance()
    } else if status == 404 {
        not_installed(format!("HTTP 404\n{excerpt}"))
    } else if status >= 500 || lower.contains("there has been a critical error") {
        site_broken(status, excerpt)
    } else {
        blocked(format!("HTTP {status}\n{excerpt}"))
    }
}

/// Turns a request that never got an answer into a friendly error.
pub fn from_network(error: &reqwest::Error) -> AppError {
    if error.is_timeout() {
        timeout()
    } else {
        unreachable(error.to_string())
    }
}

/// Whether an error means the answer was lost on the way, so the work may still have
/// been done and the operation record should be consulted.
pub fn answer_may_be_lost(error: &AppError) -> bool {
    matches!(
        error.code(),
        code::CONNECTOR_TIMEOUT
            | code::CONNECTOR_UNREACHABLE
            | code::SITE_BROKEN
            | code::SITE_IN_MAINTENANCE
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(code: &str) -> String {
        format!(
            r#"{{"code":"{code}","message":"Something.","data":{{"status":400,"detail":"more"}}}}"#
        )
    }

    #[test]
    fn maps_plugin_error_codes() {
        let cases = [
            ("fleetpress_unauthorized", "connector_unauthorized"),
            ("rest_no_route", "connector_not_installed"),
            ("rest_forbidden", "connector_blocked"),
            ("fleetpress_busy", "connector_busy"),
            (
                "fleetpress_filesystem_credentials_required",
                "filesystem_credentials_required",
            ),
            ("fleetpress_pairing_failed", "pairing_failed"),
            ("fleetpress_invalid_key", "pairing_failed"),
            ("fleetpress_rate_limited", "pairing_rate_limited"),
            ("fleetpress_https_required", "connector_needs_https"),
            ("fleetpress_backup_failed", "backup_failed"),
            ("fleetpress_backup_required", "backup_failed"),
            ("fleetpress_restore_failed", "restore_failed"),
            ("fleetpress_backup_not_found", "invalid_backup"),
            ("fleetpress_something_new", "connector_error"),
        ];
        for (wp_code, expected) in cases {
            let error = from_response(400, &json(wp_code), None, None);
            assert_eq!(error.code(), expected, "{wp_code}");
            if expected != "connector_needs_https" {
                assert!(error.hint().is_some(), "{expected} needs a hint");
            }
        }
        let detail = from_response(500, &json("fleetpress_something_new"), None, None)
            .payload()
            .detail
            .unwrap_or_default();
        assert!(
            detail.contains("fleetpress_something_new") && detail.contains("more"),
            "{detail}"
        );
    }

    #[test]
    fn a_rejected_signature_with_a_wrong_clock_blames_the_clock() {
        let unauthorized = json("fleetpress_unauthorized");
        assert_eq!(
            from_response(401, &unauthorized, None, Some(5)).code(),
            "connector_unauthorized"
        );
        assert_eq!(
            from_response(401, &unauthorized, None, Some(-400)).code(),
            "connector_clock_wrong"
        );
        assert_eq!(
            from_response(401, &unauthorized, None, Some(3600)).code(),
            "connector_clock_wrong"
        );
        assert_eq!(
            from_response(401, &unauthorized, None, None).code(),
            "connector_unauthorized"
        );
    }

    #[test]
    fn maps_answers_that_did_not_come_from_the_plugin() {
        let cases: [(u16, &str, Option<&str>, &str); 8] = [
            (
                404,
                "<html><body>Not Found</body></html>",
                None,
                "connector_not_installed",
            ),
            (
                403,
                "<html>Access denied by Wordfence</html>",
                None,
                "connector_blocked",
            ),
            (
                406,
                "Not Acceptable! ModSecurity",
                None,
                "connector_blocked",
            ),
            (
                413,
                "<html>Request Entity Too Large</html>",
                None,
                "upload_too_large",
            ),
            (
                503,
                "<p>Briefly unavailable for scheduled maintenance. Check back in a minute.</p>",
                None,
                "site_in_maintenance",
            ),
            (
                500,
                "<p>There has been a critical error on this website.</p>",
                None,
                "site_broken",
            ),
            (502, "Bad Gateway", None, "site_broken"),
            (
                301,
                "",
                Some("https://www.example.com/wp-json/"),
                "connector_redirected",
            ),
        ];
        for (status, body, location, expected) in cases {
            assert_eq!(
                from_response(status, body, location, None).code(),
                expected,
                "HTTP {status}"
            );
        }
        let redirected = from_response(302, "", Some("https://www.example.com/"), None)
            .payload()
            .detail
            .unwrap_or_default();
        assert!(redirected.contains("https://www.example.com/"));
    }

    #[test]
    fn knows_when_an_answer_may_have_been_lost() {
        assert!(answer_may_be_lost(&timeout()));
        assert!(answer_may_be_lost(&unreachable("reset".into())));
        assert!(answer_may_be_lost(&site_broken(
            504,
            "Gateway Timeout".into()
        )));
        assert!(!answer_may_be_lost(&unauthorized()));
        assert!(!answer_may_be_lost(&busy()));
        assert!(!answer_may_be_lost(&filesystem_credentials_required()));
    }
}
