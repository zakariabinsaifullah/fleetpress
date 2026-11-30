//! FleetPress backend: Tauri builder, state and command registration.

pub mod clock;
pub mod commands;
pub mod db;
pub mod error;
pub mod logging;
pub mod secrets;
pub mod settings;
pub mod sites;
pub mod state;
pub mod transport;

use tauri::Manager;

use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let paths = app.path();
            // Logging comes first so that everything after it is recorded. The app still
            // starts if the log file cannot be opened.
            if let Err(error) = logging::init(&paths.app_log_dir()?) {
                eprintln!("FleetPress could not start logging: {error}");
            }
            tracing::info!(version = %app.package_info().version, "FleetPress is starting");

            let state = tauri::async_runtime::block_on(AppState::start(&paths.app_data_dir()?)).inspect_err(
                |error| tracing::error!(code = error.code(), detail = ?error, "FleetPress could not start"),
            )?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::sites::list_sites,
            commands::sites::get_site,
            commands::sites::check_site_url,
            commands::sites::create_site,
            commands::sites::update_site,
            commands::sites::switch_site_connection,
            commands::sites::delete_site,
            commands::sites::import_sites,
            commands::sites::site_history,
        ])
        .run(tauri::generate_context!())
        .expect("error while running FleetPress");
}
