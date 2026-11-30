//! Sends run progress to the window as Tauri events.

use tauri::{AppHandle, Emitter};

use super::RunEvents;
use crate::db::run_logs::RunLog;
use crate::db::runs::{Run, RunSite};

pub const RUN_LOG: &str = "run:log";
pub const RUN_SITE_STATUS: &str = "run:site-status";
pub const RUN_FINISHED: &str = "run:finished";
/// The user tried to close the window while a run was active.
pub const CLOSE_REQUESTED: &str = "app:close-requested";

pub struct WindowEvents(pub AppHandle);

impl WindowEvents {
    fn send<T: serde::Serialize + Clone>(&self, event: &str, payload: &T) {
        // The line is already in SQLite; a window that is not listening loses nothing.
        if let Err(error) = self.0.emit(event, payload.clone()) {
            tracing::warn!(event, %error, "could not send a run event to the window");
        }
    }
}

impl RunEvents for WindowEvents {
    fn log(&self, log: &RunLog) {
        self.send(RUN_LOG, log);
    }
    fn site(&self, site: &RunSite) {
        self.send(RUN_SITE_STATUS, site);
    }
    fn finished(&self, run: &Run) {
        self.send(RUN_FINISHED, run);
    }
}
