//! The tray (menu bar) icon, so FleetPress can keep running for the daily check with its
//! window hidden. Its menu is in the user's language.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::Value;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

use crate::runner::emit::{CLOSE_REQUESTED, WindowEvents};
use crate::settings::Language;
use crate::state::AppState;

fn label(language: Language, key: &str) -> String {
    let file = match language {
        Language::En => include_str!("../../src/i18n/en.json"),
        Language::Bn => include_str!("../../src/i18n/bn.json"),
    };
    serde_json::from_str::<Value>(file)
        .ok()
        .and_then(|all| all["tray"][key].as_str().map(str::to_owned))
        .unwrap_or_else(|| key.to_owned())
}

/// Shows the main window again.
pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Starts a check of the given sites. `quiet`: no "all fine" notification (scheduled checks).
pub fn start_check(app: &AppHandle, site_ids: Vec<String>, quiet: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>().inner().clone();
        let events = Arc::new(WindowEvents {
            app: app.clone(),
            db: state.db.clone(),
            quiet_when_fine: quiet,
        });
        if let Err(error) = crate::runner::service::start(
            &state,
            events,
            crate::schedule::check_options(),
            &site_ids,
            || {},
        )
        .await
        {
            tracing::warn!(code = error.code(), "could not start the check");
        }
    });
}

/// Every connected site.
async fn connected_sites(state: &AppState) -> Vec<String> {
    crate::db::sites::list(&state.db)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|site| site.connection_status != crate::db::sites::ConnectionStatus::Pending)
        .map(|site| site.id)
        .collect()
}

pub fn install(app: &AppHandle, language: Language) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", label(language, "open"), true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", label(language, "check"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", label(language, "quit"), true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &check, &quit])?;
    let mut builder = TrayIconBuilder::with_id("fleetpress")
        .tooltip("FleetPress")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "check" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<AppState>().inner().clone();
                    let sites = connected_sites(&state).await;
                    if !sites.is_empty() && state.runs.active_run_id().is_none() {
                        start_check(&app, sites, false);
                    }
                    show_window(&app);
                });
            }
            "quit" => {
                let state = app.state::<AppState>();
                if state.runs.active_run_id().is_some() {
                    // Never cut an update short: ask in the window first.
                    show_window(app);
                    let _ = app.emit(CLOSE_REQUESTED, ());
                } else {
                    state.keep_running.store(false, Ordering::SeqCst);
                    app.exit(0);
                }
            }
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}
