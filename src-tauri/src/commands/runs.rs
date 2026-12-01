//! Commands for checks and update runs.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use crate::sites::busy;
use tauri::{AppHandle, State};

use crate::db::backups::Backup;
use crate::db::run_logs::{self, RunLog};
use crate::db::runs::{self, Run, RunFilter, RunListItem};
use crate::error::AppResult;
use crate::health::HealthReport;
use crate::runner::RunOptions;
use crate::runner::emit::WindowEvents;
use crate::runner::service::{self, RunDetail};
use crate::state::AppState;

/// Starts a check or an update run over the given sites. Only one run is active at a time.
#[tauri::command]
pub async fn start_run(
    app: AppHandle,
    state: State<'_, AppState>,
    site_ids: Vec<String>,
    options: RunOptions,
) -> AppResult<Run> {
    let quit = Arc::clone(&state.quit_after_run);
    let handle = app.clone();
    let when_done = move || {
        if quit.load(Ordering::SeqCst) {
            handle.exit(0);
        }
    };
    let events = Arc::new(WindowEvents {
        app,
        db: state.db.clone(),
        quiet_when_fine: false,
    });
    service::start(&state, events, options, &site_ids, when_done).await
}

/// Asks the run to stop after its current step. Returns false if it is not running.
#[tauri::command]
pub fn stop_run(state: State<'_, AppState>, id: String) -> bool {
    state.runs.stop(&id)
}

/// The id of the run in progress, if any.
#[tauri::command]
pub fn active_run(state: State<'_, AppState>) -> Option<String> {
    state.runs.active_run_id()
}

/// "Stop after this step and quit": the app closes once the run has stopped safely.
#[tauri::command]
pub fn stop_run_and_quit(app: AppHandle, state: State<'_, AppState>) {
    state.quit_after_run.store(true, Ordering::SeqCst);
    if !state.runs.stop_active() {
        app.exit(0);
    }
}

#[tauri::command]
pub async fn list_runs(
    state: State<'_, AppState>,
    filter: Option<RunFilter>,
) -> AppResult<Vec<RunListItem>> {
    // The site id is only ever a bound query value; no further check is needed.
    runs::list_filtered(&state.db, &filter.unwrap_or_default(), service::RUNS_LIMIT).await
}

#[tauri::command]
pub async fn get_run(state: State<'_, AppState>, id: String) -> AppResult<RunDetail> {
    service::detail(&state, &id).await
}

#[tauri::command]
pub async fn get_run_logs(state: State<'_, AppState>, id: String) -> AppResult<Vec<RunLog>> {
    run_logs::list(&state.db, &id, None).await
}

#[tauri::command]
pub async fn list_run_backups(
    state: State<'_, AppState>,
    id: String,
    site_id: String,
) -> AppResult<Vec<Backup>> {
    service::backups_of_run(&state, &id, &site_id).await
}

/// Puts a backup back in place on a site, then checks the site.
#[tauri::command]
pub async fn restore_site_backup(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
) -> AppResult<HealthReport> {
    busy::while_locked(&state.db, &id, || async {
        service::restore_backup(&state, &id, &backup_id).await
    })
    .await
}

/// Switches a plugin off on a site that is not loading, then checks the site.
#[tauri::command]
pub async fn disable_site_plugin(
    state: State<'_, AppState>,
    id: String,
    slug: String,
) -> AppResult<HealthReport> {
    busy::while_locked(&state.db, &id, || async {
        service::disable_plugin(&state, &id, &slug).await
    })
    .await
}
