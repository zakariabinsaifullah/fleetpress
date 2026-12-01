//! FleetPress updating itself from its GitHub releases.
//!
//! The release address and the public key that update files must be signed with are
//! set when the app is built (by CI, from the repository's settings). A build without
//! them, such as a local one, says updates are not set up instead of guessing.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

use crate::error::{AppError, AppResult, code};

/// Where `latest.json` is published, e.g. `https://github.com/o/r/releases/latest/download/latest.json`.
const UPDATE_URL: Option<&str> = option_env!("FLEETPRESS_UPDATE_URL");
/// The minisign public key that release files are signed with (the private key is a CI secret).
const PUBKEY: Option<&str> = option_env!("FLEETPRESS_UPDATER_PUBKEY");

/// The release address and key, when this build has both.
fn settings() -> Option<(&'static str, &'static str)> {
    match (UPDATE_URL, PUBKEY) {
        (Some(url), Some(key)) if url.starts_with("https://") && !key.trim().is_empty() => {
            Some((url, key))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum UpdateCheck {
    /// This build was made without an update address or key.
    NotConfigured,
    UpToDate,
    Available {
        version: String,
        notes: Option<String>,
        date: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

fn failed(error: &tauri_plugin_updater::Error) -> AppError {
    AppError::Site {
        code: code::APP_UPDATE_FAILED,
        message: "FleetPress could not check for or install a new version.".into(),
        hint: Some(
            "Check your internet connection and try again later. You can also download the new version from the releases page.",
        ),
        detail: Some(error.to_string()),
    }
}

fn updater(app: &AppHandle) -> AppResult<Option<tauri_plugin_updater::Updater>> {
    let Some((url, key)) = settings() else {
        return Ok(None);
    };
    let url = url
        .parse()
        .map_err(|error| AppError::Internal(format!("bad update address: {error}")))?;
    let updater = app
        .updater_builder()
        .pubkey(key)
        .endpoints(vec![url])
        .and_then(|builder| builder.build())
        .map_err(|error| failed(&error))?;
    Ok(Some(updater))
}

/// Asks the releases page whether a newer FleetPress exists.
pub async fn check(app: &AppHandle) -> AppResult<UpdateCheck> {
    let Some(updater) = updater(app)? else {
        return Ok(UpdateCheck::NotConfigured);
    };
    Ok(
        match updater.check().await.map_err(|error| failed(&error))? {
            None => UpdateCheck::UpToDate,
            Some(update) => UpdateCheck::Available {
                version: update.version,
                notes: update.body,
                date: update.date.map(|date| date.to_string()),
            },
        },
    )
}

/// Downloads the new version, checks its signature, installs it and restarts FleetPress.
/// Sends `update:progress` events while downloading.
pub async fn install(app: &AppHandle) -> AppResult<()> {
    let Some(updater) = updater(app)? else {
        return Err(AppError::Validation {
            code: code::APP_UPDATE_FAILED,
            message: "This build of FleetPress cannot update itself.".into(),
        });
    };
    let Some(update) = updater.check().await.map_err(|error| failed(&error))? else {
        return Ok(());
    };
    let mut downloaded: u64 = 0;
    update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk as u64;
                let _ = app.emit("update:progress", Progress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|error| failed(&error))?;
    tracing::info!(version = %update.version, "installed a new version; restarting");
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app would not start if the plugin could not read its section of tauri.conf.json.
    #[test]
    fn the_updater_section_of_the_app_config_is_valid_and_strict() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        let section = conf["plugins"]["updater"].clone();
        let config: tauri_plugin_updater::Config =
            serde_json::from_value(section).expect("updater config");
        assert!(config.require_signed_version);
        assert!(!config.dangerous_insecure_transport_protocol);
        assert!(!config.allow_downgrades);
    }

    #[test]
    fn local_builds_are_not_configured() {
        // CI sets both at build time; a plain `cargo test` has neither.
        if UPDATE_URL.is_none() {
            assert_eq!(settings(), None);
        }
    }
}
