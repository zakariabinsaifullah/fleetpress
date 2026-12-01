//! FleetPress backend: Tauri builder, state and command registration.

pub mod ai;
pub mod changelog;
pub mod clock;
pub mod commands;
pub mod data_move;
pub mod db;
#[cfg(debug_assertions)]
mod dev_seed;
pub mod diagnostics;
pub mod error;
pub mod health;
pub mod logging;
pub mod reports;
pub mod runner;
pub mod schedule;
pub mod secrets;
pub mod security;
pub mod settings;
pub mod sites;
pub mod state;
pub mod transport;
pub mod tray;
pub mod updates;

use tauri::{Emitter, Manager};

use std::sync::Arc;

use crate::state::AppState;

/// Where the database lives. In development builds only, `FLEETPRESS_DATA_DIR` points the
/// app at another folder, so the docker test sites can be tried without touching real data.
fn data_dir(default: std::path::PathBuf) -> std::path::PathBuf {
    if cfg!(debug_assertions)
        && let Some(custom) = std::env::var_os("FLEETPRESS_DATA_DIR")
    {
        return custom.into();
    }
    // First start under the new identifier: bring the old folder's data along.
    match data_move::adopt_old_data(&default) {
        Ok(true) => tracing::info!("copied the data from the old app folder"),
        Ok(false) => {}
        Err(error) => tracing::error!(%error, "could not copy the data from the old app folder"),
    }
    default
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Used from Rust only (open a wp-admin page, show a saved file); the webview has no permission for it.
        .plugin(tauri_plugin_opener::init())
        // Used from Rust only, when a run finishes or a site fails; the webview has no permission for it.
        .plugin(tauri_plugin_notification::init())
        // Used from Rust only (Settings → About); the webview has no permission for it.
        // The release address and key are set at build time, see `updates.rs`.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let paths = app.path();
            // Logging comes first so that everything after it is recorded. The app still
            // starts if the log file cannot be opened.
            if let Err(error) = logging::init(&paths.app_log_dir()?) {
                eprintln!("FleetPress could not start logging: {error}");
            }
            tracing::info!(version = %app.package_info().version, "FleetPress is starting");

            let state = tauri::async_runtime::block_on(AppState::start(&data_dir(paths.app_data_dir()?))).inspect_err(
                |error| tracing::error!(code = error.code(), detail = ?error, "FleetPress could not start"),
            )?;
            #[cfg(debug_assertions)]
            {
                let state = state.clone();
                tauri::async_runtime::spawn(async move { dev_seed::run_if_asked(&state).await });
            }
            let current = tauri::async_runtime::block_on(settings::load(&state.db))?;
            state
                .keep_running
                .store(current.daily_check_time.is_some(), std::sync::atomic::Ordering::SeqCst);
            let handle = app.handle().clone();
            schedule::spawn(
                state.clone(),
                Arc::new(move |sites| tray::start_check(&handle, sites, true)),
            );
            app.manage(state);
            if let Err(error) = tray::install(app.handle(), current.language) {
                tracing::warn!(%error, "could not add the tray icon");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing during a run would cut an update short. Ask first; the window offers
            // "stop after this step and quit".
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if state.runs.active_run_id().is_some() {
                    api.prevent_close();
                    if let Err(error) = window.emit(runner::emit::CLOSE_REQUESTED, ()) {
                        tracing::warn!(%error, "could not ask the window to confirm closing");
                    }
                } else if state.keep_running.load(std::sync::atomic::Ordering::SeqCst) {
                    // A daily check is set: keep running in the tray.
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::ai::ai_status,
            commands::ai::set_ai_api_key,
            commands::ai::start_ai_session,
            commands::ai::approve_ai_plan,
            commands::ai::decline_ai_plan,
            commands::ai::ask_ai,
            commands::ai::stop_ai_session,
            commands::ai::get_ai_session,
            commands::ai::list_ai_sessions,
            commands::ai::undo_ai_change,
            commands::app::export_diagnostics,
            commands::app::export_app_data,
            commands::app::client_report,
            commands::app::update_changelog,
            commands::app::security_alerts,
            commands::app::save_report_file,
            commands::app::check_for_update,
            commands::app::install_update,
            commands::app::import_app_data,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::sites::list_sites,
            commands::sites::get_site,
            commands::sites::check_site_url,
            commands::sites::create_site,
            commands::sites::update_site,
            commands::sites::set_site_test,
            commands::sites::switch_site_connection,
            commands::sites::delete_site,
            commands::sites::import_sites,
            commands::sites::site_history,
            commands::connection::ssh_public_key,
            commands::connection::ssh_import_key,
            commands::connection::ssh_save_server,
            commands::connection::ssh_scan_host,
            commands::connection::ssh_trust_host,
            commands::connection::ssh_install_key,
            commands::connection::ssh_check_server,
            commands::connection::ssh_install_wp_cli,
            commands::connection::ssh_find_wordpress,
            commands::connection::ssh_choose_wordpress,
            commands::connection::ssh_remove_from_server,
            commands::connection::test_site_connection,
            commands::connection::refresh_site_inventory,
            commands::connection::list_site_backups,
            commands::connection::delete_site_backup,
            commands::connection::clean_site_backups,
            commands::connection::download_site_backup,
            commands::connection::list_offsite_copies,
            commands::connection::restore_offsite_copy,
            commands::connector::bundled_connector_version,
            commands::connector::update_site_connector,
            commands::connector::save_connector_plugin,
            commands::connector::open_site_admin,
            commands::connector::connector_pair,
            commands::connector::connector_unpair,
            commands::runs::start_run,
            commands::runs::stop_run,
            commands::runs::stop_run_and_quit,
            commands::runs::active_run,
            commands::runs::list_runs,
            commands::runs::get_run,
            commands::runs::get_run_logs,
            commands::runs::list_run_backups,
            commands::runs::restore_site_backup,
            commands::runs::disable_site_plugin,
        ])
        .build(tauri::generate_context!())
        .expect("error while building FleetPress")
        .run(|_app, _event| {
            // macOS: clicking the Dock icon brings a hidden window back. (The event exists
            // on macOS only; elsewhere the tray icon does this.)
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                tray::show_window(_app);
            }
        });
}
