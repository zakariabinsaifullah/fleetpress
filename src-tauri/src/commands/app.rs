//! Commands about the app itself.

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::diagnostics;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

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
