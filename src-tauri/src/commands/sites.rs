use crate::sites::busy;
use tauri::State;

use crate::db::runs::RunSite;
use crate::db::sites::Site;
use crate::db::{self};
use crate::error::AppResult;
use crate::sites::import::ImportReport;
use crate::sites::{self, CreateSite, UpdateSite, UrlCheck};
use crate::state::AppState;
use crate::transport::ConnectionMode;

/// How many past runs the History tab shows.
const HISTORY_LIMIT: u32 = 50;

#[tauri::command]
pub async fn list_sites(state: State<'_, AppState>) -> AppResult<Vec<Site>> {
    db::sites::list(&state.db).await
}

#[tauri::command]
pub async fn get_site(state: State<'_, AppState>, id: String) -> AppResult<Site> {
    db::sites::get(&state.db, &id).await
}

#[tauri::command]
pub async fn check_site_url(
    state: State<'_, AppState>,
    url: String,
    except_site_id: Option<String>,
) -> AppResult<UrlCheck> {
    sites::check_url(&state.db, &url, except_site_id.as_deref()).await
}

#[tauri::command]
pub async fn create_site(state: State<'_, AppState>, input: CreateSite) -> AppResult<Site> {
    sites::create(&state.db, input).await
}

/// Marks a site as a test site (updated first in "test sites first" runs), or not.
#[tauri::command]
pub async fn set_site_test(state: State<'_, AppState>, id: String, test: bool) -> AppResult<Site> {
    crate::db::sites::set_test_site(&state.db, &id, test).await
}

#[tauri::command]
pub async fn update_site(
    state: State<'_, AppState>,
    id: String,
    input: UpdateSite,
) -> AppResult<Site> {
    sites::update(&state.db, &id, input).await
}

#[tauri::command]
pub async fn switch_site_connection(
    state: State<'_, AppState>,
    id: String,
    mode: ConnectionMode,
) -> AppResult<Site> {
    busy::while_locked(&state.db, &id, || async {
        state.ssh.forget(&id).await;
        forget_on_site(&state, &id).await;
        sites::switch_connection(&state.db, &id, mode).await
    })
    .await
}

#[tauri::command]
pub async fn delete_site(state: State<'_, AppState>, id: String) -> AppResult<()> {
    busy::while_locked(&state.db, &id, || async {
        state.ssh.forget(&id).await;
        forget_on_site(&state, &id).await;
        sites::delete(&state.db, state.secrets.as_ref(), &id).await
    })
    .await
}

#[tauri::command]
pub async fn import_sites(state: State<'_, AppState>, csv: String) -> AppResult<ImportReport> {
    sites::import::import_csv(&state.db, &csv).await
}

#[tauri::command]
pub async fn site_history(state: State<'_, AppState>, id: String) -> AppResult<Vec<RunSite>> {
    db::runs::history_for_site(&state.db, &id, HISTORY_LIMIT).await
}

/// Before a plugin site is deleted or switched to SSH: tell the site to forget this app
/// and remove the signing key. Best effort; an unreachable site does not block the change.
async fn forget_on_site(state: &AppState, id: &str) {
    let is_paired = db::sites::find(&state.db, id)
        .await
        .ok()
        .flatten()
        .is_some_and(|site| {
            site.connection_mode == ConnectionMode::Connector && site.connector_key_ref.is_some()
        });
    if is_paired
        && let Err(error) =
            crate::transport::connector::pair::unpair(&state.db, state.secrets.as_ref(), id).await
    {
        tracing::warn!(
            site_id = id,
            code = error.code(),
            "could not unpair before the change"
        );
    }
}
