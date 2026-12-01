//! Commands about the app itself.

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::diagnostics;
use crate::error::{AppError, AppResult};
use crate::sites::transfer;
use crate::state::AppState;
use crate::updates;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFile {
    pub file_name: String,
    pub folder: String,
}

/// Saves a redacted diagnostics file to the Downloads folder and shows it.
#[tauri::command]
pub async fn export_diagnostics(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<SavedFile> {
    let internal =
        |error: tauri::Error| AppError::Internal(format!("could not find a folder: {error}"));
    let paths = app.path();
    let log = diagnostics::recent_log(&paths.app_log_dir().map_err(internal)?);
    let facts = diagnostics::facts(&state.db, &app.package_info().version.to_string()).await?;
    let text = diagnostics::build(&facts, &log);

    let folder = paths.download_dir().map_err(internal)?;
    tokio::fs::create_dir_all(&folder).await?;
    // "2026-12-01T10:00:00.000Z" -> "2026-12-01-1000"
    let stamp: String = facts
        .created_at
        .chars()
        .take(16)
        .filter(|c| *c != ':')
        .collect::<String>()
        .replace('T', "-");
    let file_name = format!("fleetpress-diagnostics-{stamp}.txt");
    let target = folder.join(&file_name);
    tokio::fs::write(&target, text).await?;
    // Showing the file is a convenience; the save already succeeded.
    if let Err(error) = app.opener().reveal_item_in_dir(&target) {
        tracing::warn!(%error, "could not show the diagnostics file");
    }
    Ok(SavedFile {
        file_name,
        folder: folder.display().to_string(),
    })
}

/// Saves the sites and settings (no secrets) to a file in Downloads, for moving to
/// another computer, and shows it.
#[tauri::command]
pub async fn export_app_data(app: AppHandle, state: State<'_, AppState>) -> AppResult<SavedFile> {
    let internal =
        |error: tauri::Error| AppError::Internal(format!("could not find a folder: {error}"));
    let file = transfer::export(&state.db, &app.package_info().version.to_string()).await?;
    let text = serde_json::to_string_pretty(&file)
        .map_err(|error| AppError::Internal(format!("could not write the export: {error}")))?;
    let folder = app.path().download_dir().map_err(internal)?;
    tokio::fs::create_dir_all(&folder).await?;
    let file_name = format!(
        "fleetpress-export-{}.json",
        file.exported_at.get(..10).unwrap_or("today")
    );
    let target = folder.join(&file_name);
    tokio::fs::write(&target, text).await?;
    if let Err(error) = app.opener().reveal_item_in_dir(&target) {
        tracing::warn!(%error, "could not show the export file");
    }
    Ok(SavedFile {
        file_name,
        folder: folder.display().to_string(),
    })
}

/// Adds the sites and settings from an export file. The sites start unconnected.
#[tauri::command]
pub async fn import_app_data(
    state: State<'_, AppState>,
    text: String,
) -> AppResult<transfer::TransferReport> {
    transfer::import(&state.db, &text).await
}

/// Whether a newer FleetPress is published.
#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> AppResult<updates::UpdateCheck> {
    updates::check(&app).await
}

/// Installs the newer version and restarts. Refused while a check or update runs, so a
/// restart never cuts a site's update short.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    if state.runs.active_run_id().is_some() {
        return Err(AppError::Conflict {
            code: crate::error::code::RUN_IN_PROGRESS,
            message: "Wait for the check or update to finish, then install the new version.".into(),
        });
    }
    updates::install(&app).await
}

/// One month's report for a tag (client), from stored runs only.
#[tauri::command]
pub async fn client_report(
    state: State<'_, AppState>,
    tag: Option<String>,
    month: String,
) -> AppResult<crate::reports::ClientReport> {
    crate::reports::monthly(
        &state.db,
        tag.as_deref().filter(|tag| !tag.is_empty()),
        &month,
    )
    .await
}

/// Saves a report the app built to the Downloads folder and shows it.
#[tauri::command]
pub async fn save_report_file(
    app: AppHandle,
    file_name: String,
    html: String,
) -> AppResult<SavedFile> {
    let valid_name = file_name.len() <= 80
        && file_name.ends_with(".html")
        && file_name
            .trim_end_matches(".html")
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if !valid_name || html.len() > 5 * 1024 * 1024 {
        return Err(AppError::Validation {
            code: crate::error::code::INVALID_REPORT_MONTH,
            message: "That report cannot be saved.".into(),
        });
    }
    let folder = app
        .path()
        .download_dir()
        .map_err(|error| AppError::Internal(format!("could not find a folder: {error}")))?;
    tokio::fs::create_dir_all(&folder).await?;
    let target = folder.join(&file_name);
    tokio::fs::write(&target, html).await?;
    if let Err(error) = app.opener().reveal_item_in_dir(&target) {
        tracing::warn!(%error, "could not show the report file");
    }
    Ok(SavedFile {
        file_name,
        folder: folder.display().to_string(),
    })
}

/// What changed in a plugin between two versions, from WordPress.org.
#[tauri::command]
pub async fn update_changelog(
    slug: String,
    from: String,
    to: String,
) -> AppResult<crate::changelog::Changelog> {
    crate::changelog::for_update(&slug, &from, &to).await
}

/// Known vulnerabilities in the sites' installed plugins and themes. Empty while security
/// alerts are switched off in Settings (nothing is looked up then).
#[tauri::command]
pub async fn security_alerts(
    state: State<'_, AppState>,
) -> AppResult<Vec<crate::security::Vulnerability>> {
    if !crate::settings::load(&state.db).await?.security_alerts {
        return Ok(Vec::new());
    }
    let sites = crate::db::sites::list(&state.db).await?;
    crate::security::scan(&sites).await
}
