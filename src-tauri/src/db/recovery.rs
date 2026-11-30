//! Startup recovery. If the app closed or crashed during a run, nothing is running any
//! more, so on the next start: unfinished runs become `interrupted`, every site lock is
//! released, and sites that were in the middle of an update are flagged for a check.

use serde::Serialize;

use super::Db;
use crate::clock;
use crate::error::AppResult;

/// The `needs_attention` reason set on a site whose update was cut short.
pub const ATTENTION_INTERRUPTED: &str = "interrupted";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryReport {
    /// Runs that were queued or running and are now `interrupted`.
    pub runs_interrupted: u64,
    /// Sites that were mid-update and now ask for a check.
    pub sites_flagged: u64,
    pub locks_released: u64,
}

impl RecoveryReport {
    pub fn found_anything(&self) -> bool {
        *self != Self::default()
    }
}

/// Call once at startup, before any run can start.
pub async fn recover_interrupted_runs(db: &Db) -> AppResult<RecoveryReport> {
    let now = clock::now();
    let mut transaction = db.pool().begin().await?;

    // Only an update can leave a site half-changed. A check changes nothing.
    let sites_flagged = sqlx::query(
        "UPDATE sites SET needs_attention = ?, updated_at = ?
         WHERE id IN (SELECT run_sites.site_id FROM run_sites JOIN runs ON runs.id = run_sites.run_id
                      WHERE runs.kind = 'update' AND runs.status = 'running' AND run_sites.status = 'running')",
    )
    .bind(ATTENTION_INTERRUPTED)
    .bind(&now)
    .execute(&mut *transaction)
    .await?
    .rows_affected();

    sqlx::query(
        "UPDATE run_sites SET status = 'interrupted', finished_at = ?
         WHERE status IN ('queued', 'running')
           AND run_id IN (SELECT id FROM runs WHERE status IN ('queued', 'running'))",
    )
    .bind(&now)
    .execute(&mut *transaction)
    .await?;

    let runs_interrupted =
        sqlx::query("UPDATE runs SET status = 'interrupted', finished_at = ? WHERE status IN ('queued', 'running')")
            .bind(&now)
            .execute(&mut *transaction)
            .await?
            .rows_affected();

    let locks_released =
        sqlx::query("UPDATE sites SET locked_by_run_id = NULL, locked_at = NULL WHERE locked_by_run_id IS NOT NULL")
            .execute(&mut *transaction)
            .await?
            .rows_affected();

    transaction.commit().await?;
    Ok(RecoveryReport {
        runs_interrupted,
        sites_flagged,
        locks_released,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::runs::{self, RunKind, RunStatus, RunTarget};
    use crate::db::sites::{self, Site};
    use crate::transport::ConnectionMode;
    use serde_json::json;

    async fn site(db: &Db, name: &str) -> Site {
        sites::insert(db, &sites::tests::new_site(name, ConnectionMode::Ssh))
            .await
            .expect("site")
    }

    fn targets(sites: &[&Site]) -> Vec<RunTarget> {
        sites
            .iter()
            .map(|site| RunTarget {
                site_id: site.id.clone(),
                site_name: site.name.clone(),
            })
            .collect()
    }

    #[tokio::test]
    async fn interrupts_the_run_releases_the_lock_and_flags_the_site() {
        let db = Db::in_memory().await.expect("db");
        let (done, current, waiting) = (
            site(&db, "Done").await,
            site(&db, "Current").await,
            site(&db, "Waiting").await,
        );

        // An update run that crashed while working on the second of three sites.
        let run = runs::create(
            &db,
            RunKind::Update,
            &json!({}),
            &targets(&[&done, &current, &waiting]),
        )
        .await
        .expect("run");
        runs::mark_started(&db, &run.id).await.expect("start");
        runs::set_site_status(&db, &run.id, &done.id, RunStatus::Succeeded, None)
            .await
            .expect("done");
        runs::set_site_status(&db, &run.id, &current.id, RunStatus::Running, None)
            .await
            .expect("running");
        assert!(
            sites::try_lock(&db, &current.id, &run.id)
                .await
                .expect("lock")
        );

        let report = recover_interrupted_runs(&db).await.expect("recover");
        assert_eq!(
            report,
            RecoveryReport {
                runs_interrupted: 1,
                sites_flagged: 1,
                locks_released: 1
            }
        );

        // 1. The run is interrupted.
        let recovered = runs::get(&db, &run.id).await.expect("run");
        assert_eq!(recovered.status, RunStatus::Interrupted);
        assert!(recovered.finished_at.is_some());
        let statuses: Vec<RunStatus> = runs::sites(&db, &run.id)
            .await
            .expect("sites")
            .into_iter()
            .map(|row| row.status)
            .collect();
        assert_eq!(
            statuses,
            [
                RunStatus::Succeeded,
                RunStatus::Interrupted,
                RunStatus::Interrupted
            ]
        );

        // 2. The lock is gone, so a new run can take the site.
        let current = sites::get(&db, &current.id).await.expect("site");
        assert_eq!((current.locked_by_run_id, current.locked_at), (None, None));
        assert!(
            sites::try_lock(&db, &current.id, "next-run")
                .await
                .expect("lock again")
        );

        // 3. Only the site that was mid-update asks for attention.
        assert_eq!(
            current.needs_attention.as_deref(),
            Some(ATTENTION_INTERRUPTED)
        );
        assert_eq!(
            sites::get(&db, &done.id)
                .await
                .expect("site")
                .needs_attention,
            None
        );
        assert_eq!(
            sites::get(&db, &waiting.id)
                .await
                .expect("site")
                .needs_attention,
            None
        );
    }

    #[tokio::test]
    async fn an_interrupted_check_does_not_flag_the_site() {
        let db = Db::in_memory().await.expect("db");
        let checked = site(&db, "Checked").await;
        let run = runs::create(&db, RunKind::Check, &json!({}), &targets(&[&checked]))
            .await
            .expect("run");
        runs::mark_started(&db, &run.id).await.expect("start");
        runs::set_site_status(&db, &run.id, &checked.id, RunStatus::Running, None)
            .await
            .expect("running");
        sites::try_lock(&db, &checked.id, &run.id)
            .await
            .expect("lock");

        let report = recover_interrupted_runs(&db).await.expect("recover");
        assert_eq!(
            report,
            RecoveryReport {
                runs_interrupted: 1,
                sites_flagged: 0,
                locks_released: 1
            }
        );
        assert_eq!(
            sites::get(&db, &checked.id)
                .await
                .expect("site")
                .needs_attention,
            None
        );
    }

    #[tokio::test]
    async fn a_queued_run_is_interrupted_and_finished_runs_are_left_alone() {
        let db = Db::in_memory().await.expect("db");
        let alpha = site(&db, "Alpha").await;
        let finished = runs::create(&db, RunKind::Update, &json!({}), &targets(&[&alpha]))
            .await
            .expect("run");
        runs::mark_started(&db, &finished.id).await.expect("start");
        runs::set_site_status(&db, &finished.id, &alpha.id, RunStatus::Succeeded, None)
            .await
            .expect("done");
        runs::finish(&db, &finished.id, RunStatus::Succeeded, &json!({}))
            .await
            .expect("finish");
        let finished = runs::get(&db, &finished.id).await.expect("run");
        let queued = runs::create(&db, RunKind::Update, &json!({}), &targets(&[&alpha]))
            .await
            .expect("run");

        let report = recover_interrupted_runs(&db).await.expect("recover");
        assert_eq!(
            report,
            RecoveryReport {
                runs_interrupted: 1,
                sites_flagged: 0,
                locks_released: 0
            }
        );
        assert_eq!(
            runs::get(&db, &queued.id).await.expect("run").status,
            RunStatus::Interrupted
        );
        assert_eq!(runs::get(&db, &finished.id).await.expect("run"), finished);
    }

    #[tokio::test]
    async fn a_clean_start_changes_nothing() {
        let db = Db::in_memory().await.expect("db");
        site(&db, "Alpha").await;
        let report = recover_interrupted_runs(&db).await.expect("recover");
        assert!(!report.found_anything());
        assert_eq!(
            recover_interrupted_runs(&db).await.expect("recover twice"),
            report
        );
    }
}
