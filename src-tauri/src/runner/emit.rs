//! Sends run progress to the window as Tauri events, and tells the user when a run
//! finishes or a site fails with a system notification.

use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

use super::RunEvents;
use super::notify::{self, Notice};
use crate::db::Db;
use crate::db::run_logs::RunLog;
use crate::db::runs::{Run, RunSite, RunStatus};
use crate::settings::{self, Language};

pub const RUN_LOG: &str = "run:log";
pub const RUN_SITE_STATUS: &str = "run:site-status";
pub const RUN_FINISHED: &str = "run:finished";
/// The user tried to close the window while a run was active.
pub const CLOSE_REQUESTED: &str = "app:close-requested";

pub struct WindowEvents {
    pub app: AppHandle,
    pub db: Db,
    /// Scheduled checks: no "finished" notification when everything is fine.
    pub quiet_when_fine: bool,
}

impl WindowEvents {
    fn send<T: serde::Serialize + Clone>(&self, event: &str, payload: &T) {
        // The line is already in SQLite; a window that is not listening loses nothing.
        if let Err(error) = self.app.emit(event, payload.clone()) {
            tracing::warn!(event, %error, "could not send a run event to the window");
        }
    }

    /// Shows a notification in the user's language. Best effort: a notification that
    /// cannot be shown changes nothing about the run.
    fn notify(&self, compose: impl FnOnce(Language) -> Notice + Send + 'static) {
        let (app, db) = (self.app.clone(), self.db.clone());
        tauri::async_runtime::spawn(async move {
            let language = settings::load(&db)
                .await
                .map(|settings| settings.language)
                .unwrap_or_default();
            let notice = compose(language);
            if let Err(error) = app
                .notification()
                .builder()
                .title(notice.title)
                .body(notice.body)
                .show()
            {
                tracing::info!(%error, "could not show a notification");
            }
        });
    }
}

impl RunEvents for WindowEvents {
    fn log(&self, log: &RunLog) {
        self.send(RUN_LOG, log);
    }
    fn site(&self, site: &RunSite) {
        self.send(RUN_SITE_STATUS, site);
        if site.status == RunStatus::Failed {
            let site = site.clone();
            self.notify(move |language| notify::site_failed(language, &site));
        }
    }
    fn finished(&self, run: &Run) {
        self.send(RUN_FINISHED, run);
        if self.quiet_when_fine && run.status == RunStatus::Succeeded {
            return;
        }
        let run = run.clone();
        self.notify(move |language| notify::run_finished(language, &run));
    }
}
