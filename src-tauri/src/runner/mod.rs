//! The update runner (docs/PLAN.md §1.3).
//!
//! A run works through its sites one at a time. For each site: lock, connect, check its
//! health, list updates, then (unless it is a check-only run) back up and update each
//! thing in turn, checking the site after every change and putting the old version back
//! if the change broke it.
//!
//! The runner talks to sites only through `SiteConnection`, so both connection modes
//! behave the same. Differences are handled through `capabilities()` and `NotSupported`.

pub mod emit;
#[cfg(test)]
pub(crate) mod live_tests;
pub mod manager;
pub mod messages;
pub mod notify;
pub mod service;
mod site_run;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::run_logs::{self, LogLevel, NewRunLog, RunLog};
use crate::db::runs::{self, Run, RunSite, RunStatus};
use crate::db::sites::Site;
use crate::db::{self, Db};
use crate::error::AppResult;
use crate::health::HealthChecker;
use crate::settings;
use crate::transport::SiteConnection;

use messages::key;

/// What the user chose for a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunOptions {
    /// Look only: health and available updates. Changes nothing on any site.
    pub check_only: bool,
    /// Update WordPress itself, within the policy chosen in Settings.
    pub include_core: bool,
    pub include_themes: bool,
    pub include_translations: bool,
    /// Update a site even though it is already showing a problem. Off unless asked for.
    pub update_anyway: bool,
    /// Update test sites first, and stop before the others if one of them has a problem.
    #[serde(default)]
    pub test_sites_first: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Core,
    Plugin,
    Theme,
    Translations,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Updated,
    /// The update broke the site and the old version was put back.
    RolledBack,
    /// The update did not go through; nothing changed.
    Failed,
    /// An update exists but cannot be installed (needs a licence, or newer WordPress/PHP).
    Blocked,
    /// On the site's "never update" list.
    Excluded,
    /// Left alone for another reason, given in `reason`.
    Skipped,
}

/// One thing a run did, or deliberately did not do, on a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: ChangeKind,
    /// Plugin or theme slug; empty for core and translations.
    pub slug: String,
    pub name: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub outcome: Outcome,
    /// A short machine-readable reason: `broke_site`, `backup_failed`, `requirements`, an error code…
    pub reason: Option<String>,
    /// The backup taken before the change, if one was.
    pub backup: Option<String>,
}

/// Opens a connection to a site. A trait so the runner can be tested without real sites.
#[async_trait]
pub trait Connections: Send + Sync {
    async fn open(&self, site: &Site) -> AppResult<Box<dyn SiteConnection>>;
}

/// Receives live progress. Everything sent here has already been written to SQLite.
pub trait RunEvents: Send + Sync {
    fn log(&self, log: &RunLog);
    fn site(&self, site: &RunSite);
    fn finished(&self, run: &Run);
}

/// How long the runner waits in the few places it has to.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Between looks at a site that is in maintenance mode.
    pub maintenance_poll: Duration,
    /// How long maintenance mode may last before the runner tries to clear it.
    pub maintenance_patience: Duration,
    /// How long to keep waiting when maintenance mode cannot be cleared. WordPress drops
    /// its maintenance page by itself after ten minutes.
    pub maintenance_limit: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            maintenance_poll: Duration::from_secs(10),
            maintenance_patience: Duration::from_secs(60),
            maintenance_limit: Duration::from_secs(660),
        }
    }
}

pub struct Runner {
    pub db: Db,
    pub connections: Arc<dyn Connections>,
    pub health: Arc<dyn HealthChecker>,
    pub events: Arc<dyn RunEvents>,
    /// Set when the user presses Stop. Checked between steps and between plugins;
    /// an update that has started is never cut short.
    pub stop: Arc<AtomicBool>,
    pub timing: Timing,
}

/// One log line to write.
pub(crate) struct Line<'a> {
    pub level: LogLevel,
    pub step: &'a str,
    pub key: &'static str,
    pub params: Value,
    pub detail: Option<String>,
}

impl Runner {
    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Writes a log line to SQLite, then sends it to the live view.
    pub(crate) async fn write(
        &self,
        run_id: &str,
        site_id: Option<&str>,
        line: Line<'_>,
    ) -> AppResult<()> {
        let message = messages::english(line.key, &line.params);
        // Raw server output can carry passwords or keys (a plugin printing its settings,
        // a URL with a token): clean it before it is stored or shown.
        let detail = line.detail.as_deref().map(crate::logging::redact);
        let log = run_logs::append(
            &self.db,
            NewRunLog {
                run_id,
                site_id,
                level: line.level,
                step: Some(line.step),
                message: &message,
                detail: detail.as_deref(),
                key: Some(line.key),
                params: Some(&line.params),
            },
        )
        .await?;
        self.events.log(&log);
        Ok(())
    }

    /// Stores a site's new status, then sends the site's row to the live view.
    pub(crate) async fn set_status(
        &self,
        run_id: &str,
        site_id: &str,
        status: RunStatus,
        error: Option<&str>,
    ) -> AppResult<()> {
        runs::set_site_status(&self.db, run_id, site_id, status, error).await?;
        self.events
            .site(&runs::site(&self.db, run_id, site_id).await?);
        Ok(())
    }

    /// Runs every site of a run, one at a time, and finishes the run.
    pub async fn run(&self, run_id: &str) -> AppResult<Run> {
        let run = runs::get(&self.db, run_id).await?;
        let options: RunOptions = serde_json::from_value(run.options.clone()).unwrap_or_default();
        let settings = settings::load(&self.db).await?;
        runs::mark_started(&self.db, run_id).await?;

        let mut rows = runs::sites(&self.db, run_id).await?;
        let mut test_sites = std::collections::HashSet::new();
        if options.test_sites_first && !options.check_only {
            for row in &rows {
                if db::sites::find(&self.db, &row.site_id)
                    .await?
                    .is_some_and(|site| site.is_test_site)
                {
                    test_sites.insert(row.site_id.clone());
                }
            }
            // Test sites first; the order among the others stays as chosen.
            rows.sort_by_key(|row| !test_sites.contains(&row.site_id));
        }
        let mut test_failed = false;
        let mut statuses = Vec::new();
        for row in rows {
            let is_test = test_sites.contains(&row.site_id);
            let status = if self.stop_requested() {
                // Not started, because the user stopped the run.
                self.set_status(run_id, &row.site_id, RunStatus::Stopped, None)
                    .await?;
                RunStatus::Stopped
            } else if test_failed && !is_test {
                // A test site had trouble with these updates: the others are left alone.
                self.write(
                    run_id,
                    Some(&row.site_id),
                    Line {
                        level: LogLevel::Warning,
                        step: "start",
                        key: messages::key::TEST_SITE_FAILED,
                        params: json!({ "name": row.site_name }),
                        detail: None,
                    },
                )
                .await?;
                self.set_status(
                    run_id,
                    &row.site_id,
                    RunStatus::Skipped,
                    Some("test_site_failed"),
                )
                .await?;
                RunStatus::Skipped
            } else {
                self.run_site(run_id, &row, options, &settings).await?
            };
            if is_test && matches!(status, RunStatus::Failed | RunStatus::Partial) {
                test_failed = true;
            }
            statuses.push(status);
        }

        let status = overall_status(&statuses);
        let summary = self.summarize(run_id).await?;
        runs::finish(&self.db, run_id, status, &summary).await?;
        let finished = runs::get(&self.db, run_id).await?;
        self.events.finished(&finished);
        Ok(finished)
    }

    /// One site: lock it, do the work, always unlock it, and record how it went.
    async fn run_site(
        &self,
        run_id: &str,
        row: &RunSite,
        options: RunOptions,
        settings: &settings::Settings,
    ) -> AppResult<RunStatus> {
        let site_id = row.site_id.as_str();
        let name = json!({ "name": row.site_name });
        let line = |level, step, key, params: Value| Line {
            level,
            step,
            key,
            params,
            detail: None,
        };

        let Some(site) = db::sites::find(&self.db, site_id).await? else {
            self.write(
                run_id,
                Some(site_id),
                line(LogLevel::Warning, "lock", key::SITE_GONE, json!({})),
            )
            .await?;
            self.set_status(run_id, site_id, RunStatus::Skipped, Some("site_gone"))
                .await?;
            return Ok(RunStatus::Skipped);
        };
        self.set_status(run_id, site_id, RunStatus::Running, None)
            .await?;
        self.write(
            run_id,
            Some(site_id),
            line(LogLevel::Info, "lock", key::SITE_START, name.clone()),
        )
        .await?;

        // Atomic: if another run holds the site, this one leaves it alone.
        if !db::sites::try_lock(&self.db, site_id, run_id).await? {
            self.write(
                run_id,
                Some(site_id),
                line(LogLevel::Warning, "lock", key::LOCKED, name),
            )
            .await?;
            self.set_status(run_id, site_id, RunStatus::Skipped, Some("locked"))
                .await?;
            return Ok(RunStatus::Skipped);
        }

        let mut work = site_run::SiteRun::new(self, run_id, site, options, settings);
        let outcome = work.steps().await;
        db::sites::unlock(&self.db, site_id, run_id).await?;

        let (status, error) = match outcome {
            Ok(status) => (status, work.error.clone()),
            Err(error) => {
                // Something went wrong in FleetPress itself, not on the site.
                let failed = Line {
                    level: LogLevel::Error,
                    step: "done",
                    key: key::SITE_FAILED,
                    params: json!({}),
                    detail: error.payload().detail.or_else(|| Some(error.to_string())),
                };
                self.write(run_id, Some(site_id), failed).await?;
                (RunStatus::Failed, Some(error.code().to_owned()))
            }
        };
        let changes = serde_json::to_value(&work.changes).unwrap_or_else(|_| json!([]));
        runs::set_site_result(
            &self.db,
            run_id,
            site_id,
            runs::SiteResult::Changes(&changes),
        )
        .await?;
        runs::set_site_step(&self.db, run_id, site_id, "done").await?;
        self.write(
            run_id,
            Some(site_id),
            line(LogLevel::Info, "done", key::SITE_DONE, name),
        )
        .await?;
        self.set_status(run_id, site_id, status, error.as_deref())
            .await?;
        Ok(status)
    }

    /// Counts for the run as a whole.
    async fn summarize(&self, run_id: &str) -> AppResult<Value> {
        let rows = runs::sites(&self.db, run_id).await?;
        let count = |status: RunStatus| rows.iter().filter(|row| row.status == status).count();
        let changes: Vec<Change> = rows
            .iter()
            .filter_map(|row| row.changes.clone())
            .filter_map(|value| serde_json::from_value::<Vec<Change>>(value).ok())
            .flatten()
            .collect();
        let made = |outcome: Outcome| {
            changes
                .iter()
                .filter(|change| change.outcome == outcome)
                .count()
        };
        Ok(json!({
            "sites": rows.len(),
            "succeeded": count(RunStatus::Succeeded),
            "partial": count(RunStatus::Partial),
            "failed": count(RunStatus::Failed),
            "skipped": count(RunStatus::Skipped),
            "stopped": count(RunStatus::Stopped),
            "updated": made(Outcome::Updated),
            "rolledBack": made(Outcome::RolledBack),
            "failedUpdates": made(Outcome::Failed),
            "blocked": made(Outcome::Blocked),
        }))
    }
}

/// The run's status from its sites' statuses.
pub fn overall_status(sites: &[RunStatus]) -> RunStatus {
    let any = |status: RunStatus| sites.contains(&status);
    let worked: Vec<RunStatus> = sites
        .iter()
        .copied()
        .filter(|status| *status != RunStatus::Skipped)
        .collect();
    if any(RunStatus::Stopped) {
        RunStatus::Stopped
    } else if worked.is_empty() {
        RunStatus::Skipped
    } else if worked.iter().all(|status| *status == RunStatus::Succeeded) {
        RunStatus::Succeeded
    } else if worked.iter().all(|status| *status == RunStatus::Failed) {
        RunStatus::Failed
    } else {
        RunStatus::Partial
    }
}
