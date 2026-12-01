//! `AppError`: the one error type that crosses from Rust to the frontend.
//!
//! It serializes as `{ code, message, hint?, detail? }`. `message` and `hint` are plain
//! language for beginners; the frontend translates them by `code` and falls back to these
//! English texts. `detail` is raw technical output, always passed through the redactor.

use serde::{Serialize, Serializer};

use crate::logging::redact;
use crate::transport::ConnectionMode;

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// The user's input is not acceptable. `message` says what to fix; `code` is one of
    /// the constants in [`code`], so the frontend can translate it.
    #[error("{message}")]
    Validation { code: &'static str, message: String },

    #[error("{} was not found. It may have been deleted.", .0.label())]
    NotFound(Entity),

    /// The change clashes with something that already exists. `code` is one of [`code`].
    #[error("{message}")]
    Conflict { code: &'static str, message: String },

    #[error("{feature} is not available with the {} connection.", mode.label())]
    NotSupported {
        mode: ConnectionMode,
        feature: String,
    },

    /// Something went wrong while talking to a site or its server. Built by the
    /// constructors in `transport`, each with its own `code`, message and hint.
    #[error("{message}")]
    Site {
        code: &'static str,
        message: String,
        hint: Option<&'static str>,
        detail: Option<String>,
    },

    #[error("FleetPress could not reach your computer's secure password storage.")]
    KeychainUnavailable(String),

    #[error(
        "FleetPress could not read or save a secret in your computer's secure password storage."
    )]
    Keychain(String),

    #[error("FleetPress could not read or save its data.")]
    Database(#[from] sqlx::Error),

    #[error("FleetPress could not update its database to this version.")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("FleetPress could not read or write a file on this computer.")]
    Io(#[from] std::io::Error),

    #[error("Something unexpected went wrong inside FleetPress.")]
    Internal(String),
}

/// The kinds of thing a user can look for and not find.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entity {
    Site,
    SshKey,
    Run,
    Backup,
    AiSession,
}

impl Entity {
    pub const ALL: [Self; 5] = [
        Self::Site,
        Self::SshKey,
        Self::Run,
        Self::Backup,
        Self::AiSession,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Site => "This site",
            Self::SshKey => "This SSH key",
            Self::Run => "This run",
            Self::Backup => "This backup",
            Self::AiSession => "This AI session",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Site => "site_not_found",
            Self::SshKey => "ssh_key_not_found",
            Self::Run => "run_not_found",
            Self::Backup => "backup_not_found",
            Self::AiSession => "ai_session_not_found",
        }
    }
}

/// Codes of the specific validation and conflict errors. Each needs a translation under
/// `errors.<code>` in `src/i18n/*.json`; a test checks that.
pub mod code {
    pub const INVALID_BACKUP_RETENTION: &str = "invalid_backup_retention";
    pub const DUPLICATE_SITE_URL: &str = "duplicate_site_url";
    pub const HOST_ALREADY_TRUSTED: &str = "host_already_trusted";
    pub const INVALID_SITE_NAME: &str = "invalid_site_name";
    pub const INVALID_SITE_URL: &str = "invalid_site_url";
    pub const CONNECTOR_NEEDS_HTTPS: &str = "connector_needs_https";
    pub const INVALID_TAGS: &str = "invalid_tags";
    pub const INVALID_NOTES: &str = "invalid_notes";
    pub const INVALID_SLUG: &str = "invalid_slug";
    pub const INVALID_EXTRA_URLS: &str = "invalid_extra_urls";
    pub const INVALID_SSH_HOST: &str = "invalid_ssh_host";
    pub const INVALID_SSH_PORT: &str = "invalid_ssh_port";
    pub const INVALID_SSH_USER: &str = "invalid_ssh_user";
    pub const INVALID_WP_PATH: &str = "invalid_wp_path";
    pub const INVALID_CONNECTION_MODE: &str = "invalid_connection_mode";
    pub const CSV_INVALID: &str = "csv_invalid";
    pub const CSV_MISSING_COLUMNS: &str = "csv_missing_columns";
    pub const CSV_TOO_LARGE: &str = "csv_too_large";
    pub const INVALID_EXPORT_FILE: &str = "invalid_export_file";
    pub const INVALID_REPORT_MONTH: &str = "invalid_report_month";
    pub const INVALID_CHECK_TIME: &str = "invalid_check_time";
    pub const CHANGELOG_UNAVAILABLE: &str = "changelog_unavailable";
    pub const APP_UPDATE_FAILED: &str = "app_update_failed";
    pub const RUN_IN_PROGRESS: &str = "run_in_progress";
    pub const AI_PATH_REFUSED: &str = "ai_path_refused";
    pub const AI_PLAN_INVALID: &str = "ai_plan_invalid";
    pub const AI_NOT_APPROVED: &str = "ai_not_approved";
    pub const AI_NO_BACKUP: &str = "ai_no_backup";
    pub const AI_VALIDATION_FAILED: &str = "ai_validation_failed";
    pub const FILE_ACCESS_OFF: &str = "file_access_off";
    pub const AI_PROVIDER_FAILED: &str = "ai_provider_failed";
    pub const AI_NOT_READY: &str = "ai_not_ready";
    pub const AI_SESSION_ACTIVE: &str = "ai_session_active";
    pub const AI_QUESTION_EMPTY: &str = "ai_question_empty";
    pub const INVALID_AI_MODEL: &str = "invalid_ai_model";
    pub const INVALID_API_KEY: &str = "invalid_api_key";

    pub const SSH_NOT_CONFIGURED: &str = "ssh_not_configured";
    pub const SSH_AUTH_FAILED: &str = "ssh_auth_failed";
    pub const SSH_PASSWORD_REJECTED: &str = "ssh_password_rejected";
    pub const SSH_UNREACHABLE: &str = "ssh_unreachable";
    pub const SSH_TIMEOUT: &str = "ssh_timeout";
    pub const SSH_DISCONNECTED: &str = "ssh_disconnected";
    pub const HOST_KEY_UNKNOWN: &str = "host_key_unknown";
    pub const HOST_KEY_CHANGED: &str = "host_key_changed";
    pub const SSH_KEY_INVALID: &str = "ssh_key_invalid";
    pub const SSH_KEY_PASSPHRASE: &str = "ssh_key_passphrase";
    pub const PHP_MISSING: &str = "php_missing";
    pub const WP_CLI_MISSING: &str = "wp_cli_missing";
    pub const WP_CLI_DOWNLOAD_FAILED: &str = "wp_cli_download_failed";
    pub const WP_CLI_CHECKSUM_MISMATCH: &str = "wp_cli_checksum_mismatch";
    pub const WP_MEMORY_EXHAUSTED: &str = "wp_memory_exhausted";
    pub const NOT_WORDPRESS: &str = "not_wordpress";
    pub const WP_DATABASE_ERROR: &str = "wp_database_error";
    pub const DISK_FULL: &str = "disk_full";
    pub const MULTISITE_NOT_SUPPORTED: &str = "multisite_not_supported";
    pub const REMOTE_COMMAND_FAILED: &str = "remote_command_failed";
    pub const REMOTE_TIMEOUT: &str = "remote_timeout";
    pub const UPDATE_FAILED: &str = "update_failed";
    pub const BACKUP_FAILED: &str = "backup_failed";
    pub const RESTORE_FAILED: &str = "restore_failed";
    pub const INVALID_BACKUP: &str = "invalid_backup";

    pub const CONNECTOR_NOT_PAIRED: &str = "connector_not_paired";
    pub const CONNECTOR_UNAUTHORIZED: &str = "connector_unauthorized";
    pub const CONNECTOR_CLOCK_WRONG: &str = "connector_clock_wrong";
    pub const CONNECTOR_NOT_INSTALLED: &str = "connector_not_installed";
    pub const CONNECTOR_BLOCKED: &str = "connector_blocked";
    pub const CONNECTOR_BUSY: &str = "connector_busy";
    pub const CONNECTOR_TIMEOUT: &str = "connector_timeout";
    pub const CONNECTOR_UNREACHABLE: &str = "connector_unreachable";
    pub const CONNECTOR_REDIRECTED: &str = "connector_redirected";
    pub const CONNECTOR_TOO_OLD: &str = "connector_too_old";
    pub const CONNECTOR_ERROR: &str = "connector_error";
    pub const FILESYSTEM_CREDENTIALS_REQUIRED: &str = "filesystem_credentials_required";
    pub const PAIRING_FAILED: &str = "pairing_failed";
    pub const PAIRING_RATE_LIMITED: &str = "pairing_rate_limited";
    pub const UPLOAD_TOO_LARGE: &str = "upload_too_large";
    pub const SITE_IN_MAINTENANCE: &str = "site_in_maintenance";
    pub const SITE_BROKEN: &str = "site_broken";

    pub const RUN_ALREADY_ACTIVE: &str = "run_already_active";
    pub const NO_SITES_SELECTED: &str = "no_sites_selected";

    pub const SITE_BUSY: &str = "site_busy";

    pub const ALL: &[&str] = &[
        INVALID_BACKUP_RETENTION,
        DUPLICATE_SITE_URL,
        HOST_ALREADY_TRUSTED,
        INVALID_SITE_NAME,
        INVALID_SITE_URL,
        CONNECTOR_NEEDS_HTTPS,
        INVALID_TAGS,
        INVALID_NOTES,
        INVALID_SLUG,
        INVALID_EXTRA_URLS,
        INVALID_SSH_HOST,
        INVALID_SSH_PORT,
        INVALID_SSH_USER,
        INVALID_WP_PATH,
        INVALID_CONNECTION_MODE,
        CSV_INVALID,
        CSV_MISSING_COLUMNS,
        CSV_TOO_LARGE,
        INVALID_EXPORT_FILE,
        INVALID_REPORT_MONTH,
        INVALID_CHECK_TIME,
        CHANGELOG_UNAVAILABLE,
        APP_UPDATE_FAILED,
        RUN_IN_PROGRESS,
        AI_PATH_REFUSED,
        AI_PLAN_INVALID,
        AI_NOT_APPROVED,
        AI_NO_BACKUP,
        AI_VALIDATION_FAILED,
        FILE_ACCESS_OFF,
        AI_PROVIDER_FAILED,
        AI_NOT_READY,
        AI_SESSION_ACTIVE,
        AI_QUESTION_EMPTY,
        INVALID_AI_MODEL,
        INVALID_API_KEY,
        SSH_NOT_CONFIGURED,
        SSH_AUTH_FAILED,
        SSH_PASSWORD_REJECTED,
        SSH_UNREACHABLE,
        SSH_TIMEOUT,
        SSH_DISCONNECTED,
        HOST_KEY_UNKNOWN,
        HOST_KEY_CHANGED,
        SSH_KEY_INVALID,
        SSH_KEY_PASSPHRASE,
        PHP_MISSING,
        WP_CLI_MISSING,
        WP_CLI_DOWNLOAD_FAILED,
        WP_CLI_CHECKSUM_MISMATCH,
        WP_MEMORY_EXHAUSTED,
        NOT_WORDPRESS,
        WP_DATABASE_ERROR,
        DISK_FULL,
        MULTISITE_NOT_SUPPORTED,
        REMOTE_COMMAND_FAILED,
        REMOTE_TIMEOUT,
        UPDATE_FAILED,
        BACKUP_FAILED,
        RESTORE_FAILED,
        INVALID_BACKUP,
        CONNECTOR_NOT_PAIRED,
        CONNECTOR_UNAUTHORIZED,
        CONNECTOR_CLOCK_WRONG,
        CONNECTOR_NOT_INSTALLED,
        CONNECTOR_BLOCKED,
        CONNECTOR_BUSY,
        CONNECTOR_TIMEOUT,
        CONNECTOR_UNREACHABLE,
        CONNECTOR_REDIRECTED,
        CONNECTOR_TOO_OLD,
        CONNECTOR_ERROR,
        FILESYSTEM_CREDENTIALS_REQUIRED,
        PAIRING_FAILED,
        PAIRING_RATE_LIMITED,
        UPLOAD_TOO_LARGE,
        SITE_IN_MAINTENANCE,
        SITE_BROKEN,
        RUN_ALREADY_ACTIVE,
        NO_SITES_SELECTED,
        SITE_BUSY,
    ];
}

/// What the frontend receives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorPayload {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AppError {
    /// A stable identifier the frontend uses to translate the error.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Validation { code, .. }
            | Self::Conflict { code, .. }
            | Self::Site { code, .. } => code,
            Self::NotFound(entity) => entity.code(),
            Self::NotSupported { .. } => "not_supported",
            Self::KeychainUnavailable(_) => "keychain_unavailable",
            Self::Keychain(_) => "keychain",
            Self::Database(_) => "database",
            Self::Migration(_) => "database_upgrade",
            Self::Io(_) => "io",
            Self::Internal(_) => "internal",
        }
    }

    /// A beginner-friendly next step, when there is one.
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Self::Validation { .. } | Self::Conflict { .. } | Self::NotFound(_) => None,
            Self::Site { hint, .. } => *hint,
            Self::NotSupported {
                mode: ConnectionMode::Ssh,
                ..
            } => Some(
                "This needs the FleetPress Connector plugin. You can switch the connection method in the site's Connection tab.",
            ),
            Self::NotSupported {
                mode: ConnectionMode::Connector,
                ..
            } => Some(
                "This needs an SSH connection. You can switch the connection method in the site's Connection tab.",
            ),
            Self::KeychainUnavailable(_) => Some(
                "On Linux, install and unlock a keyring such as GNOME Keyring or KWallet, then restart FleetPress. On macOS or Windows, restart your computer and try again.",
            ),
            Self::Keychain(_) => {
                Some("If your computer asked for permission, choose Allow. Then try again.")
            }
            Self::Database(_) | Self::Internal(_) => {
                Some("Try again. If it keeps happening, restart FleetPress.")
            }
            Self::Migration(_) => Some(
                "Your data is safe: FleetPress made a copy before changing anything. Install the latest version of FleetPress and start it again.",
            ),
            Self::Io(_) => Some(
                "Check that your disk is not full and that FleetPress may write to its data folder.",
            ),
        }
    }

    /// Raw technical text for "Show technical details". Not yet redacted.
    fn raw_detail(&self) -> Option<String> {
        match self {
            Self::Validation { .. }
            | Self::NotFound(_)
            | Self::Conflict { .. }
            | Self::NotSupported { .. } => None,
            Self::KeychainUnavailable(detail) | Self::Keychain(detail) | Self::Internal(detail) => {
                Some(detail.clone())
            }
            Self::Site { detail, .. } => detail.clone(),
            Self::Database(source) => Some(source.to_string()),
            Self::Migration(source) => Some(source.to_string()),
            Self::Io(source) => Some(source.to_string()),
        }
    }

    pub fn payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code(),
            message: self.to_string(),
            hint: self.hint().map(str::to_owned),
            detail: self.raw_detail().map(|detail| redact(&detail)),
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.payload().serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn to_json(error: AppError) -> Value {
        serde_json::to_value(error).expect("AppError serializes")
    }

    fn all_variants() -> Vec<AppError> {
        vec![
            AppError::Validation {
                code: code::INVALID_BACKUP_RETENTION,
                message: "Choose how many backups to keep.".into(),
            },
            AppError::NotFound(Entity::Site),
            AppError::Conflict {
                code: code::DUPLICATE_SITE_URL,
                message: "A site with this address already exists.".into(),
            },
            AppError::NotSupported {
                mode: ConnectionMode::Connector,
                feature: "Database backup".into(),
            },
            AppError::KeychainUnavailable("no secret service".into()),
            AppError::Keychain("denied".into()),
            AppError::Database(sqlx::Error::PoolClosed),
            AppError::Migration(sqlx::migrate::MigrateError::VersionMissing(7)),
            AppError::Io(std::io::Error::other("disk full")),
            AppError::Internal("unexpected".into()),
        ]
    }

    #[test]
    fn every_variant_has_the_frontend_shape() {
        let mut codes = Vec::new();
        for error in all_variants() {
            let value = to_json(error);
            let object = value.as_object().expect("an object");
            assert!(object["code"].is_string());
            assert!(!object["message"].as_str().unwrap_or_default().is_empty());
            for key in object.keys() {
                assert!(
                    ["code", "message", "hint", "detail"].contains(&key.as_str()),
                    "unexpected key {key}"
                );
            }
            codes.push(object["code"].as_str().unwrap_or_default().to_owned());
        }
        let unique: std::collections::HashSet<_> = codes.iter().collect();
        assert_eq!(unique.len(), codes.len(), "codes must be unique: {codes:?}");
    }

    #[test]
    fn validation_is_just_a_specific_code_and_a_message() {
        let error = AppError::Validation {
            code: code::INVALID_BACKUP_RETENTION,
            message: "Choose how many backups to keep.".into(),
        };
        assert_eq!(
            to_json(error),
            json!({ "code": "invalid_backup_retention", "message": "Choose how many backups to keep." })
        );
    }

    #[test]
    fn not_found_says_what_is_missing() {
        let value = to_json(AppError::NotFound(Entity::Backup));
        assert_eq!(value["code"], "backup_not_found");
        assert_eq!(
            value["message"],
            "This backup was not found. It may have been deleted."
        );
    }

    /// Every code the backend can send has a message in both languages, so the UI never
    /// has to fall back to English text from Rust.
    #[test]
    fn every_code_is_translated_in_english_and_bangla() {
        let mut codes: Vec<&str> = all_variants().iter().map(AppError::code).collect();
        codes.extend(code::ALL);
        codes.extend(Entity::ALL.iter().map(|entity| entity.code()));

        for (language, file) in [
            ("en", include_str!("../../src/i18n/en.json")),
            ("bn", include_str!("../../src/i18n/bn.json")),
        ] {
            let translations: Value = serde_json::from_str(file).expect("valid JSON");
            for code in &codes {
                let message = &translations["errors"][code]["message"];
                assert!(
                    message.is_string(),
                    "{language}.json is missing errors.{code}.message"
                );
            }
        }
    }

    #[test]
    fn not_supported_names_the_mode_and_suggests_the_other_one() {
        let value = to_json(AppError::NotSupported {
            mode: ConnectionMode::Connector,
            feature: "Rescuing a site that is fully down".into(),
        });
        assert_eq!(value["code"], "not_supported");
        assert_eq!(
            value["message"],
            "Rescuing a site that is fully down is not available with the plugin connection."
        );
        assert!(value["hint"].as_str().unwrap_or_default().contains("SSH"));
    }

    #[test]
    fn technical_errors_keep_the_message_friendly_and_put_the_cause_in_detail() {
        let value = to_json(AppError::Io(std::io::Error::other("disk full")));
        assert_eq!(
            value["message"],
            "FleetPress could not read or write a file on this computer."
        );
        assert_eq!(value["detail"], "disk full");
        assert!(value["hint"].is_string());
    }

    #[test]
    fn detail_never_contains_a_secret() {
        let key = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----";
        let value = to_json(AppError::Internal(format!(
            "ssh failed, password=hunter2 key:\n{key}"
        )));
        let detail = value["detail"].as_str().unwrap_or_default();
        assert!(!detail.contains("hunter2"), "{detail}");
        assert!(!detail.contains("b3BlbnNzaC1rZXktdjEAAAAA"), "{detail}");
        assert!(detail.contains("ssh failed"));
    }
}
