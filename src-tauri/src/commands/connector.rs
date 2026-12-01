//! Commands for the Connector plugin: handing the plugin file to the user, opening the
//! right wp-admin pages, and pairing.

use crate::sites::{busy, connector_update};
use serde::{Deserialize, Serialize};
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::db::sites::Site;
use crate::db::{self};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::transport::connector::pair;
use crate::transport::types::ConnectionReport;

const PLUGIN_ZIP: &str = "fleetpress-connector.zip";

/// Where the plugin file was saved.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPlugin {
    pub file_name: String,
    pub folder: String,
}

/// The wp-admin pages the wizard sends the user to. The address is always built from
/// the site saved in FleetPress, never from text the frontend passes in.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AdminPage {
    /// Plugins → Add New → Upload Plugin.
    UploadPlugin,
    /// Tools → FleetPress (the connector's own page).
    FleetpressTools,
}

impl AdminPage {
    fn path(self) -> &'static str {
        match self {
            Self::UploadPlugin => "/wp-admin/plugin-install.php?tab=upload",
            Self::FleetpressTools => "/wp-admin/tools.php?page=fleetpress",
        }
    }
}

/// Saves the Connector plugin zip (bundled with the app) to the Downloads folder and
/// shows it in the file manager.
#[tauri::command]
pub async fn save_connector_plugin(app: AppHandle) -> AppResult<SavedPlugin> {
    let internal = |error: tauri::Error| {
        AppError::Internal(format!("could not find the bundled plugin: {error}"))
    };
    let source = app
        .path()
        .resolve(format!("resources/{PLUGIN_ZIP}"), BaseDirectory::Resource)
        .map_err(internal)?;
    let folder = app.path().download_dir().map_err(internal)?;
    tokio::fs::create_dir_all(&folder).await?;
    let target = folder.join(PLUGIN_ZIP);
    tokio::fs::copy(&source, &target).await?;
    // Showing the file is a convenience; the save already succeeded.
    if let Err(error) = app.opener().reveal_item_in_dir(&target) {
        tracing::warn!(%error, "could not show the saved plugin file");
    }
    Ok(SavedPlugin {
        file_name: PLUGIN_ZIP.to_owned(),
        folder: folder.display().to_string(),
    })
}

/// Opens one of the site's wp-admin pages in the user's browser.
#[tauri::command]
pub async fn open_site_admin(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    page: AdminPage,
) -> AppResult<()> {
    let site = db::sites::get(&state.db, &id).await?;
    // `site.url` was normalized when the site was saved: http or https only.
    let url = format!("{}{}", site.url.trim_end_matches('/'), page.path());
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| AppError::Internal(format!("could not open the browser: {error}")))
}

/// Pairs with the site using the code from its Tools → FleetPress page.
#[tauri::command]
pub async fn connector_pair(
    state: State<'_, AppState>,
    id: String,
    code: String,
) -> AppResult<Site> {
    busy::while_locked(&state.db, &id, || async {
        pair::pair(&state.db, state.secrets.as_ref(), &id, &code).await
    })
    .await
}

/// Disconnects this app from the site.
#[tauri::command]
pub async fn connector_unpair(state: State<'_, AppState>, id: String) -> AppResult<Site> {
    busy::while_locked(&state.db, &id, || async {
        pair::unpair(&state.db, state.secrets.as_ref(), &id).await
    })
    .await
}

/// The Connector version this app bundles, to compare with each site's.
#[tauri::command]
pub fn bundled_connector_version() -> &'static str {
    connector_update::BUNDLED_VERSION
}

/// Updates the site's Connector plugin to the bundled version, over the connector itself.
#[tauri::command]
pub async fn update_site_connector(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<ConnectionReport> {
    let zip = app
        .path()
        .resolve(format!("resources/{PLUGIN_ZIP}"), BaseDirectory::Resource)
        .map_err(|error| {
            AppError::Internal(format!("could not find the bundled plugin: {error}"))
        })?;
    busy::while_locked(&state.db, &id, || async {
        connector_update::update(&state, &id, &zip).await
    })
    .await
}
