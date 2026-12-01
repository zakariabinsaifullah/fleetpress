//! What the app does with runs: start one, read one, and recover a site that a run left broken.

use std::sync::Arc;

use serde::Serialize;

use super::manager::RunDeps;
use super::{RunEvents, RunOptions};
use crate::db::backups::{self, BackupStatus};
use crate::db::runs::{self, Run, RunSite};
use crate::db::{self};
use crate::error::{AppError, AppResult, Entity, code};
use crate::health::{HealthChecker, HealthReport, HttpHealth, Level};
use crate::sites::connect;
use crate::sites::validate;
use crate::state::AppState;
use crate::transport::types::BackupRef;

/// Most runs shown in the history list.
pub const RUNS_LIMIT: u32 = 50;
/// Most sites in one run.
pub const MAX_SITES: usize = 1000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDetail {
    pub run: Run,
    pub sites: Vec<RunSite>,
}

pub async fn start(
    state: &AppState,
    events: Arc<dyn RunEvents>,
    options: RunOptions,
    site_ids: &[String],
    when_done: impl FnOnce() + Send + 'static,
) -> AppResult<Run> {
    if site_ids.len() > MAX_SITES {
        return Err(AppError::Validation {
            code: code::NO_SITES_SELECTED,
            message: "Too many sites for one run.".into(),
        });
    }
    let deps = RunDeps {
        db: state.db.clone(),
        connections: Arc::new(state.clone()),
        health: Arc::new(HttpHealth::default()),
        events,
    };
    state.runs.start(deps, options, site_ids, when_done).await
}

pub async fn detail(state: &AppState, run_id: &str) -> AppResult<RunDetail> {
    Ok(RunDetail {
        run: runs::get(&state.db, run_id).await?,
        sites: runs::sites(&state.db, run_id).await?,
    })
}

/// Recovery actions change a site, so they wait their turn like everything else.
pub(crate) fn refuse_during_a_run(state: &AppState) -> AppResult<()> {
    if state.runs.active_run_id().is_some() {
        return Err(AppError::Conflict {
            code: code::RUN_ALREADY_ACTIVE,
            message: "FleetPress is already running a check or update.".into(),
        });
    }
    Ok(())
}

/// Looks at the site after a recovery action and records what it found.
async fn check_after_recovery(state: &AppState, site_id: &str) -> AppResult<HealthReport> {
    let site = db::sites::get(&state.db, site_id).await?;
    let report = HttpHealth::default().quick(&site).await;
    let stored =
        serde_json::to_value(&report).map_err(|error| AppError::Internal(error.to_string()))?;
    db::sites::record_health(&state.db, site_id, &stored).await?;
    if report.level != Level::Fail {
        db::sites::set_needs_attention(&state.db, site_id, None).await?;
    }
    Ok(report)
}

/// "Roll back": puts a backup made by a run back in place, then checks the site.
/// Tries the normal way first, then the rescue way that works while the site is down.
pub async fn restore_backup(
    state: &AppState,
    site_id: &str,
    backup_id: &str,
) -> AppResult<HealthReport> {
    refuse_during_a_run(state)?;
    let record = backups::get(&state.db, backup_id).await?;
    if record.site_id != site_id
        || matches!(record.status, BackupStatus::Deleted | BackupStatus::Missing)
    {
        return Err(AppError::NotFound(Entity::Backup));
    }
    if crate::ai::backups::is_app_backup(&record.location) {
        let site = db::sites::get(&state.db, site_id).await?;
        let connection = connect::open(state, &site).await?;
        crate::ai::changes::put_back(state, connection.as_ref(), &record).await?;
        return Ok(HttpHealth::default().full(&site).await);
    }
    let backup = BackupRef {
        kind: record.kind,
        target: record.target.clone(),
        version: record.version.clone(),
        location: record.location.clone(),
        size: record.size,
    };
    let site = db::sites::get(&state.db, site_id).await?;
    let connection = connect::open(state, &site).await?;
    if let Err(first) = connection.restore(&backup).await {
        // Keep the first error: it says why the normal way did not work.
        if connection.rescue_restore(&backup).await.is_err() {
            return Err(first);
        }
    }
    backups::set_status(&state.db, &record.id, BackupStatus::Restored).await?;
    // What is installed has changed. Best effort: the site may still be down.
    if let Err(error) = connect::refresh_inventory(state, site_id).await {
        tracing::info!(
            code = error.code(),
            "could not re-read the site after a restore"
        );
    }
    check_after_recovery(state, site_id).await
}

/// "Disable plugin": switches a plugin off without loading WordPress's plugins, then checks the site.
pub async fn disable_plugin(
    state: &AppState,
    site_id: &str,
    slug: &str,
) -> AppResult<HealthReport> {
    refuse_during_a_run(state)?;
    if !validate::is_slug(slug) {
        return Err(AppError::Validation {
            code: code::INVALID_SLUG,
            message: "That is not a valid plugin name.".into(),
        });
    }
    let site = db::sites::get(&state.db, site_id).await?;
    connect::open(state, &site)
        .await?
        .rescue_disable_plugin(slug)
        .await?;
    check_after_recovery(state, site_id).await
}

/// The backups a run recorded for a site, newest first, so the recovery card can offer them.
pub async fn backups_of_run(
    state: &AppState,
    run_id: &str,
    site_id: &str,
) -> AppResult<Vec<backups::Backup>> {
    Ok(backups::list_for_site(&state.db, site_id)
        .await?
        .into_iter()
        .filter(|backup| backup.run_id.as_deref() == Some(run_id))
        .collect())
}
