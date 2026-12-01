//! Starts and stops runs. Only one run is active at a time.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::{Connections, RunEvents, RunOptions, Runner, Timing};
use crate::db::runs::{self, Run, RunKind, RunTarget};
use crate::db::{self, Db};
use crate::error::{AppError, AppResult, code};
use crate::health::HealthChecker;

struct Active {
    run_id: String,
    stop: Arc<AtomicBool>,
}

/// What a run needs from the app.
pub struct RunDeps {
    pub db: Db,
    pub connections: Arc<dyn Connections>,
    pub health: Arc<dyn HealthChecker>,
    pub events: Arc<dyn RunEvents>,
}

#[derive(Default)]
pub struct RunManager {
    active: Mutex<Option<Active>>,
}

impl RunManager {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Active>> {
        // A poisoned lock only means another thread panicked while holding it; the
        // `Option` inside is still valid.
        self.active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The run in progress, if any.
    pub fn active_run_id(&self) -> Option<String> {
        self.lock()
            .as_ref()
            .map(|active| active.run_id.clone())
            .filter(|id| !id.is_empty())
    }

    fn claim(&self, stop: &Arc<AtomicBool>) -> AppResult<()> {
        let mut active = self.lock();
        if active.is_some() {
            return Err(already_active());
        }
        *active = Some(Active {
            run_id: String::new(),
            stop: Arc::clone(stop),
        });
        Ok(())
    }

    /// Asks the active run to stop after its current step. Returns false if `run_id` is not active.
    pub fn stop(&self, run_id: &str) -> bool {
        match self.lock().as_ref() {
            Some(active) if active.run_id == run_id => {
                active.stop.store(true, Ordering::SeqCst);
                true
            }
            _ => false,
        }
    }

    /// Asks whatever run is active to stop. Returns whether there was one.
    pub fn stop_active(&self) -> bool {
        match self.lock().as_ref() {
            Some(active) => {
                active.stop.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// Creates a run for the given sites and starts it in the background.
    /// `when_done` is called after the run has finished, whatever happened.
    pub async fn start(
        self: &Arc<Self>,
        deps: RunDeps,
        options: RunOptions,
        site_ids: &[String],
        when_done: impl FnOnce() + Send + 'static,
    ) -> AppResult<Run> {
        if site_ids.is_empty() {
            return Err(AppError::Validation {
                code: code::NO_SITES_SELECTED,
                message: "Choose at least one site.".into(),
            });
        }
        // Sites that no longer exist are simply left out.
        let mut targets = Vec::new();
        for id in site_ids {
            if let Some(site) = db::sites::find(&deps.db, id).await?
                && !targets
                    .iter()
                    .any(|target: &RunTarget| target.site_id == site.id)
            {
                targets.push(RunTarget {
                    site_id: site.id,
                    site_name: site.name,
                });
            }
        }
        if targets.is_empty() {
            return Err(AppError::Validation {
                code: code::NO_SITES_SELECTED,
                message: "Choose at least one site.".into(),
            });
        }

        let stop = Arc::new(AtomicBool::new(false));
        // Claim the single slot before creating the run, so two starts cannot both win.
        self.claim(&stop)?;
        let run = {
            let kind = if options.check_only {
                RunKind::Check
            } else {
                RunKind::Update
            };
            let stored = serde_json::to_value(options).unwrap_or(Value::Null);
            match runs::create(&deps.db, kind, &stored, &targets).await {
                Ok(run) => run,
                Err(error) => {
                    *self.lock() = None;
                    return Err(error);
                }
            }
        };
        if let Some(active) = self.lock().as_mut() {
            active.run_id = run.id.clone();
        }

        let manager = Arc::clone(self);
        let run_id = run.id.clone();
        tokio::spawn(async move {
            let db = deps.db.clone();
            let events = Arc::clone(&deps.events);
            let runner = Runner {
                db: deps.db,
                connections: deps.connections,
                health: deps.health,
                events: deps.events,
                stop,
                timing: Timing::default(),
            };
            // The run works in its own task, so even a panic inside it comes back here as
            // an error and the slot below is always freed for the next run.
            let worker = {
                let run_id = run_id.clone();
                tokio::spawn(async move { runner.run(&run_id).await })
            };
            let failure = match worker.await {
                Ok(Ok(_)) => None,
                Ok(Err(error)) => Some(format!("{}: {error:?}", error.code())),
                Err(panic) => Some(format!("panic: {panic}")),
            };
            if let Some(detail) = failure {
                tracing::error!(run_id, detail, "the run ended with an internal error");
                // Leave nothing "running" behind: the same clean-up as after a crash.
                let _ = db::recovery::recover_interrupted_runs(&db).await;
                if let Ok(run) = runs::get(&db, &run_id).await {
                    events.finished(&run);
                }
            }
            *manager.lock() = None;
            when_done();
        });
        Ok(run)
    }
}

fn already_active() -> AppError {
    AppError::Conflict {
        code: code::RUN_ALREADY_ACTIVE,
        message: "FleetPress is already running a check or update.".into(),
    }
}
