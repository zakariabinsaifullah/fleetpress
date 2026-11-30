//! Friendly errors for SSH mode: every failure gets a plain message, a next step, and the
//! raw output as technical detail.

use crate::error::{AppError, code};

fn site(code: &'static str, message: &str, hint: &'static str, detail: Option<String>) -> AppError {
    AppError::Site {
        code,
        message: message.to_owned(),
        hint: Some(hint),
        detail,
    }
}

pub fn not_configured() -> AppError {
    site(
        code::SSH_NOT_CONFIGURED,
        "This site's SSH connection is not set up yet.",
        "Open the site's Connection tab and finish connecting.",
        None,
    )
}

pub fn auth_failed(detail: Option<String>) -> AppError {
    site(
        code::SSH_AUTH_FAILED,
        "The server did not accept FleetPress's key.",
        "Check that the username is right and that the FleetPress key was added to this hosting account. Some hosts need you to click \"Authorize\" on the key after adding it.",
        detail,
    )
}

pub fn password_rejected() -> AppError {
    site(
        code::SSH_PASSWORD_REJECTED,
        "The server did not accept that username and password.",
        "Check the SSH username and password in your hosting panel. They are often different from your WordPress login.",
        None,
    )
}

pub fn unreachable(detail: String) -> AppError {
    site(
        code::SSH_UNREACHABLE,
        "FleetPress could not reach the server.",
        "Check the server name and port, and that SSH access is switched on in your hosting panel. Some hosts use a port other than 22.",
        Some(detail),
    )
}

pub fn timeout() -> AppError {
    site(
        code::SSH_TIMEOUT,
        "The server took too long to answer.",
        "Check your internet connection and the server name and port, then try again.",
        None,
    )
}

pub fn disconnected(detail: String) -> AppError {
    site(
        code::SSH_DISCONNECTED,
        "The connection to the server was lost.",
        "Try again. If it keeps happening, your host may be limiting SSH connections.",
        Some(detail),
    )
}

pub fn host_key_unknown() -> AppError {
    site(
        code::HOST_KEY_UNKNOWN,
        "FleetPress has not connected to this server before.",
        "Check the server's fingerprint and choose to trust it before connecting.",
        None,
    )
}

pub fn host_key_changed(expected: &str, actual: &str) -> AppError {
    site(
        code::HOST_KEY_CHANGED,
        "This server's identity has changed, so FleetPress stopped the connection.",
        "This can mean someone is intercepting the connection. Only continue if your hosting company confirms that they changed or moved your server.",
        Some(format!(
            "trusted fingerprint: {expected}\nfingerprint now: {actual}"
        )),
    )
}

pub fn key_invalid(detail: String) -> AppError {
    site(
        code::SSH_KEY_INVALID,
        "FleetPress could not read this SSH key.",
        "Choose the private key file (it usually has no file extension, or ends in .pem), not the .pub file.",
        Some(detail),
    )
}

pub fn key_needs_passphrase() -> AppError {
    site(
        code::SSH_KEY_PASSPHRASE,
        "This SSH key is protected by a passphrase, and the passphrase was missing or wrong.",
        "Enter the key's passphrase. FleetPress uses it once and does not store it.",
        None,
    )
}

pub fn remote_timeout(what: &str) -> AppError {
    site(
        code::REMOTE_TIMEOUT,
        "The server took too long to finish.",
        "Try again. Large sites can be slow; if it keeps happening, ask your host whether the server is overloaded.",
        Some(what.to_owned()),
    )
}

/// What went wrong with a remote command, judged from its exit code and output.
pub fn command_failed(exit: u32, stdout: &str, stderr: &str) -> AppError {
    let output = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    let detail = Some(format!("exit code {exit}\n{output}"));
    let lower = output.to_lowercase();
    let has = |needle: &str| lower.contains(needle);

    if has("no space left on device") || has("disk quota exceeded") {
        return site(
            code::DISK_FULL,
            "The server has run out of disk space.",
            "Free up space in your hosting account (old backups and logs are common culprits), then try again.",
            detail,
        );
    }
    if has("allowed memory size") || has("out of memory") {
        return site(
            code::WP_MEMORY_EXHAUSTED,
            "WordPress ran out of memory on the server while FleetPress was working.",
            "Ask your host to raise the PHP memory limit for the command line, or connect this site with the plugin instead.",
            detail,
        );
    }
    if has("does not seem to be a wordpress install") || has("this does not seem to be a wordpress")
    {
        return site(
            code::NOT_WORDPRESS,
            "FleetPress did not find WordPress in this folder.",
            "Choose the folder that contains wp-config.php. It is often public_html or a folder named after your domain.",
            detail,
        );
    }
    if has("error establishing a database connection") || has("access denied for user") {
        return site(
            code::WP_DATABASE_ERROR,
            "WordPress on the server could not connect to its database.",
            "Open the site in a browser. If it shows a database error too, contact your host; the problem is with the site, not FleetPress.",
            detail,
        );
    }
    let wp_missing = exit == 127 || has("wp: command not found") || has("wp: not found");
    if wp_missing && (has("php: command not found") || has("php: not found")) {
        return php_missing(detail);
    }
    if wp_missing {
        return site(
            code::WP_CLI_MISSING,
            "WP-CLI is not available on this server.",
            "Let FleetPress install WP-CLI for you in the site's Connection tab. WP-CLI is the tool FleetPress uses to update WordPress over SSH.",
            detail,
        );
    }
    site(
        code::REMOTE_COMMAND_FAILED,
        "The server reported a problem while FleetPress was working.",
        "Open the technical details to see what the server said. Trying again often works for temporary problems.",
        detail,
    )
}

pub fn php_missing(detail: Option<String>) -> AppError {
    site(
        code::PHP_MISSING,
        "PHP is not available on the command line on this server.",
        "FleetPress needs command-line PHP for SSH mode. Ask your host to enable it, or connect this site with the plugin instead.",
        detail,
    )
}

pub fn multisite() -> AppError {
    site(
        code::MULTISITE_NOT_SUPPORTED,
        "This is a WordPress multisite network, which FleetPress does not support yet.",
        "You can keep this site in your list, but FleetPress cannot update it.",
        None,
    )
}

pub fn wp_cli_download_failed(detail: String) -> AppError {
    site(
        code::WP_CLI_DOWNLOAD_FAILED,
        "FleetPress could not download WP-CLI to the server.",
        "The server may block outgoing downloads. Ask your host, or connect this site with the plugin instead.",
        Some(detail),
    )
}

pub fn wp_cli_checksum_mismatch(expected: &str, actual: &str) -> AppError {
    site(
        code::WP_CLI_CHECKSUM_MISMATCH,
        "The WP-CLI download did not match its official checksum, so FleetPress deleted it.",
        "Try again. If it keeps happening, the server's connection may be altering downloads; tell your host.",
        Some(format!(
            "expected sha512: {expected}\nactual sha512: {actual}"
        )),
    )
}

pub fn update_failed(what: &str, detail: String) -> AppError {
    AppError::Site {
        code: code::UPDATE_FAILED,
        message: format!("{what} could not be updated."),
        hint: Some(
            "Nothing else was changed. Open the technical details to see what the server said.",
        ),
        detail: Some(detail),
    }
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
        "The backup file is still on the server. Open the technical details, and contact your host if the site is not loading.",
        Some(detail),
    )
}

pub fn invalid_backup() -> AppError {
    site(
        code::INVALID_BACKUP,
        "This backup's file name is not one FleetPress created.",
        "Refresh the list of backups and try again.",
        None,
    )
}

/// Turns a connection-level failure into a friendly error.
pub fn connect_failed(error: &russh::Error) -> AppError {
    use russh::Error;
    let detail = error.to_string();
    match error {
        Error::ConnectionTimeout | Error::Elapsed(_) => timeout(),
        Error::IO(io) => match io.kind() {
            std::io::ErrorKind::TimedOut => timeout(),
            _ => unreachable(detail),
        },
        Error::Disconnect
        | Error::HUP
        | Error::KeepaliveTimeout
        | Error::InactivityTimeout
        | Error::SendError
        | Error::RecvError => disconnected(detail),
        Error::NoCommonAlgo { .. } | Error::KexInit | Error::Kex | Error::Version => {
            unreachable(format!(
                "{detail} (the server may be too old or may not be an SSH server on this port)"
            ))
        }
        _ => unreachable(detail),
    }
}

/// Whether an error means the connection is gone and a fresh one might work.
pub fn is_connection_lost(error: &AppError) -> bool {
    matches!(error.code(), code::SSH_DISCONNECTED | code::SSH_TIMEOUT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_sample_server_output_to_the_right_error() {
        let cases: &[(u32, &str, &str)] = &[
            (
                1,
                "tar: /home/u/.fleetpress/backups/x.tgz: Cannot write: No space left on device",
                "disk_full",
            ),
            (1, "gzip: stdout: Disk quota exceeded", "disk_full"),
            (
                255,
                "PHP Fatal error:  Allowed memory size of 134217728 bytes exhausted (tried to allocate 20480 bytes)",
                "wp_memory_exhausted",
            ),
            (
                1,
                "Error: This does not seem to be a WordPress installation.\nThe used path is: /home/u/public_html/",
                "not_wordpress",
            ),
            (
                1,
                "Error: Error establishing a database connection. This either means that the username and password...",
                "wp_database_error",
            ),
            (127, "bash: line 1: wp: command not found", "wp_cli_missing"),
            (127, "sh: 1: wp: not found", "wp_cli_missing"),
            (
                127,
                "bash: php: command not found\nbash: wp: command not found",
                "php_missing",
            ),
            (1, "Error: Plugin 'x' not found.", "remote_command_failed"),
            (2, "", "remote_command_failed"),
        ];
        for (exit, stderr, expected) in cases {
            let error = command_failed(*exit, "", stderr);
            assert_eq!(error.code(), *expected, "stderr: {stderr}");
            let payload = error.payload();
            assert!(
                payload.hint.is_some_and(|hint| !hint.is_empty()),
                "{expected} needs a hint"
            );
            assert!(
                payload
                    .detail
                    .is_some_and(|detail| detail.contains(&format!("exit code {exit}")))
            );
        }
    }

    #[test]
    fn uses_standard_output_when_error_output_is_empty() {
        let error = command_failed(
            1,
            "Error: This does not seem to be a WordPress installation.",
            "  ",
        );
        assert_eq!(error.code(), "not_wordpress");
    }

    #[test]
    fn maps_connection_failures() {
        use russh::Error;
        let refused = Error::IO(std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            "connection refused",
        ));
        assert_eq!(connect_failed(&refused).code(), "ssh_unreachable");
        let timed_out = Error::IO(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "timed out",
        ));
        assert_eq!(connect_failed(&timed_out).code(), "ssh_timeout");
        assert_eq!(
            connect_failed(&Error::ConnectionTimeout).code(),
            "ssh_timeout"
        );
        assert_eq!(connect_failed(&Error::HUP).code(), "ssh_disconnected");
        assert_eq!(connect_failed(&Error::KexInit).code(), "ssh_unreachable");

        assert!(is_connection_lost(&disconnected("x".into())));
        assert!(!is_connection_lost(&auth_failed(None)));
    }

    #[test]
    fn every_ssh_error_has_a_hint_and_a_changed_host_key_shows_both_fingerprints() {
        let errors = [
            not_configured(),
            auth_failed(None),
            password_rejected(),
            unreachable("x".into()),
            timeout(),
            disconnected("x".into()),
            host_key_unknown(),
            host_key_changed("SHA256:old", "SHA256:new"),
            key_invalid("x".into()),
            key_needs_passphrase(),
            remote_timeout("x"),
            php_missing(None),
            multisite(),
            wp_cli_download_failed("x".into()),
            wp_cli_checksum_mismatch("a", "b"),
            update_failed("Akismet", "x".into()),
            backup_failed("x".into()),
            restore_failed("x".into()),
            invalid_backup(),
        ];
        for error in &errors {
            assert!(error.hint().is_some(), "{} needs a hint", error.code());
        }
        let changed = host_key_changed("SHA256:old", "SHA256:new").payload();
        let detail = changed.detail.unwrap_or_default();
        assert!(detail.contains("SHA256:old") && detail.contains("SHA256:new"));
    }
}
