//! The `runs` and `run_sites` tables: one row per run, and one per site in that run.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;

use super::{Db, new_id};
use crate::clock;
use crate::error::{AppError, AppResult, Entity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum RunKind {
    /// Look only: health and available updates. Changes nothing on the site.
    Check,
    Update,
}

/// Status of a run, and of each site within a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum RunStatus {
    Queued,
    Running,
    Succeeded,
    /// Some things worked and some did not.
    Partial,
    Failed,
    Skipped,
    /// The user pressed Stop.
    Stopped,
    /// The app closed or crashed while this was running.
    Interrupted,
}

impl RunStatus {
    /// Whether this status is an end state.
    pub fn is_finished(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub kind: RunKind,
    pub status: RunStatus,
    #[sqlx(json)]
    pub options: Value,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    #[sqlx(json(nullable))]
    pub summary: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct RunSite {
    pub run_id: String,
    pub site_id: String,
    /// Copied from the site when the run starts, so history survives deleting the site.
    pub site_name: String,
    pub position: u32,
    pub status: RunStatus,
    pub current_step: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub error: Option<String>,
    #[sqlx(json(nullable))]
    pub before_health: Option<Value>,
    #[sqlx(json(nullable))]
    pub after_health: Option<Value>,
    #[sqlx(json(nullable))]
    pub changes: Option<Value>,
}

/// A site to include in a new run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunTarget {
    pub site_id: String,
    pub site_name: String,
}

/// Creates a queued run with its sites, in the given order.
pub async fn create(
    db: &Db,
    kind: RunKind,
    options: &Value,
    targets: &[RunTarget],
) -> AppResult<Run> {
    let id = new_id();
    let mut transaction = db.pool().begin().await?;
    sqlx::query("INSERT INTO runs (id, kind, status, options, created_at) VALUES (?, ?, ?, ?, ?)")
        .bind(&id)
        .bind(kind)
        .bind(RunStatus::Queued)
        .bind(Json(options))
        .bind(clock::now())
        .execute(&mut *transaction)
        .await?;
    for (position, target) in targets.iter().enumerate() {
        sqlx::query("INSERT INTO run_sites (run_id, site_id, site_name, position, status) VALUES (?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(&target.site_id)
            .bind(&target.site_name)
            .bind(u32::try_from(position).unwrap_or(u32::MAX))
            .bind(RunStatus::Queued)
            .execute(&mut *transaction)
            .await?;
    }
    transaction.commit().await?;
    get(db, &id).await
}

pub async fn get(db: &Db, id: &str) -> AppResult<Run> {
    sqlx::query_as("SELECT * FROM runs WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?
        .ok_or_else(not_found)
}

/// The most recent runs first.
pub async fn list(db: &Db, limit: u32) -> AppResult<Vec<Run>> {
    Ok(
        sqlx::query_as("SELECT * FROM runs ORDER BY created_at DESC, id DESC LIMIT ?")
            .bind(limit)
            .fetch_all(db.pool())
            .await?,
    )
}

/// Which runs to list. Every field left out matches everything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunFilter {
    /// Only runs that included this site.
    pub site_id: Option<String>,
    pub status: Option<RunStatus>,
}

/// A run in the history list, with the names of the sites it covered.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunListItem {
    #[serde(flatten)]
    pub run: Run,
    pub site_names: Vec<String>,
}

/// The most recent matching runs first.
pub async fn list_filtered(db: &Db, filter: &RunFilter, limit: u32) -> AppResult<Vec<RunListItem>> {
    let runs: Vec<Run> = sqlx::query_as(
        "SELECT * FROM runs
         WHERE (?1 IS NULL OR status = ?1)
           AND (?2 IS NULL OR id IN (SELECT run_id FROM run_sites WHERE site_id = ?2))
         ORDER BY created_at DESC, id DESC LIMIT ?3",
    )
    .bind(filter.status)
    .bind(filter.site_id.as_deref())
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    let mut items = Vec::with_capacity(runs.len());
    for run in runs {
        let site_names: Vec<String> = sqlx::query_scalar(
            "SELECT site_name FROM run_sites WHERE run_id = ? ORDER BY position",
        )
        .bind(&run.id)
        .fetch_all(db.pool())
        .await?;
        items.push(RunListItem { run, site_names });
    }
    Ok(items)
}

pub async fn mark_started(db: &Db, id: &str) -> AppResult<()> {
    let result = sqlx::query("UPDATE runs SET status = ?, started_at = ? WHERE id = ?")
        .bind(RunStatus::Running)
        .bind(clock::now())
        .bind(id)
        .execute(db.pool())
        .await?;
    require_one(result.rows_affected())
}

/// Ends a run with its final status and summary.
pub async fn finish(db: &Db, id: &str, status: RunStatus, summary: &Value) -> AppResult<()> {
    if !status.is_finished() {
        return Err(AppError::Internal(format!(
            "a run cannot finish as {status:?}"
        )));
    }
    let result =
        sqlx::query("UPDATE runs SET status = ?, finished_at = ?, summary = ? WHERE id = ?")
            .bind(status)
            .bind(clock::now())
            .bind(Json(summary))
            .bind(id)
            .execute(db.pool())
            .await?;
    require_one(result.rows_affected())
}

/// Deletes a run with its sites and logs.
pub async fn delete(db: &Db, id: &str) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM runs WHERE id = ?")
        .bind(id)
        .execute(db.pool())
        .await?;
    require_one(result.rows_affected())
}

/// The sites of a run, in run order.
pub async fn sites(db: &Db, run_id: &str) -> AppResult<Vec<RunSite>> {
    Ok(
        sqlx::query_as("SELECT * FROM run_sites WHERE run_id = ? ORDER BY position")
            .bind(run_id)
            .fetch_all(db.pool())
            .await?,
    )
}

/// One site's row in a run.
pub async fn site(db: &Db, run_id: &str, site_id: &str) -> AppResult<RunSite> {
    sqlx::query_as("SELECT * FROM run_sites WHERE run_id = ? AND site_id = ?")
        .bind(run_id)
        .bind(site_id)
        .fetch_optional(db.pool())
        .await?
        .ok_or_else(not_found)
}

/// The runs a site took part in, most recent first.
pub async fn history_for_site(db: &Db, site_id: &str, limit: u32) -> AppResult<Vec<RunSite>> {
    Ok(sqlx::query_as(
        "SELECT run_sites.* FROM run_sites JOIN runs ON runs.id = run_sites.run_id
         WHERE run_sites.site_id = ? ORDER BY runs.created_at DESC, runs.id DESC LIMIT ?",
    )
    .bind(site_id)
    .bind(limit)
    .fetch_all(db.pool())
    .await?)
}

/// Moves a site within a run to a new status. Sets the start time when it starts running
/// and the end time when it reaches an end state.
pub async fn set_site_status(
    db: &Db,
    run_id: &str,
    site_id: &str,
    status: RunStatus,
    error: Option<&str>,
) -> AppResult<()> {
    let now = clock::now();
    let result = sqlx::query(
        "UPDATE run_sites
         SET status = ?1,
             error = ?2,
             started_at = CASE WHEN ?1 = 'running' THEN COALESCE(started_at, ?3) ELSE started_at END,
             finished_at = CASE WHEN ?4 THEN ?3 ELSE NULL END
         WHERE run_id = ?5 AND site_id = ?6",
    )
    .bind(status)
    .bind(error)
    .bind(&now)
    .bind(status.is_finished())
    .bind(run_id)
    .bind(site_id)
    .execute(db.pool())
    .await?;
    require_one(result.rows_affected())
}

pub async fn set_site_step(db: &Db, run_id: &str, site_id: &str, step: &str) -> AppResult<()> {
    let result =
        sqlx::query("UPDATE run_sites SET current_step = ? WHERE run_id = ? AND site_id = ?")
            .bind(step)
            .bind(run_id)
            .bind(site_id)
            .execute(db.pool())
            .await?;
    require_one(result.rows_affected())
}

/// The results recorded for one site in a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SiteResult<'a> {
    BeforeHealth(&'a Value),
    AfterHealth(&'a Value),
    Changes(&'a Value),
}

pub async fn set_site_result(
    db: &Db,
    run_id: &str,
    site_id: &str,
    result: SiteResult<'_>,
) -> AppResult<()> {
    let (sql, value) = match result {
        SiteResult::BeforeHealth(value) => (
            "UPDATE run_sites SET before_health = ? WHERE run_id = ? AND site_id = ?",
            value,
        ),
        SiteResult::AfterHealth(value) => (
            "UPDATE run_sites SET after_health = ? WHERE run_id = ? AND site_id = ?",
            value,
        ),
        SiteResult::Changes(value) => (
            "UPDATE run_sites SET changes = ? WHERE run_id = ? AND site_id = ?",
            value,
        ),
    };
    let done = sqlx::query(sql)
        .bind(Json(value))
        .bind(run_id)
        .bind(site_id)
        .execute(db.pool())
        .await?;
    require_one(done.rows_affected())
}

fn not_found() -> AppError {
    AppError::NotFound(Entity::Run)
}

fn require_one(rows_affected: u64) -> AppResult<()> {
    if rows_affected == 1 {
        Ok(())
    } else {
        Err(not_found())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub(crate) fn targets(names: &[&str]) -> Vec<RunTarget> {
        names
            .iter()
            .map(|name| RunTarget {
                site_id: format!("site-{name}"),
                site_name: (*name).to_owned(),
            })
            .collect()
    }

    #[tokio::test]
    async fn the_history_can_be_filtered_by_site_and_status() {
        let db = Db::in_memory().await.expect("db");
        let first = create(&db, RunKind::Check, &json!({}), &targets(&["a", "b"]))
            .await
            .expect("first");
        let second = create(&db, RunKind::Update, &json!({}), &targets(&["b"]))
            .await
            .expect("second");
        finish(&db, &first.id, RunStatus::Succeeded, &json!({}))
            .await
            .expect("finish");
        finish(&db, &second.id, RunStatus::Failed, &json!({}))
            .await
            .expect("finish");
        let ids = |items: Vec<RunListItem>| {
            items
                .into_iter()
                .map(|item| item.run.id)
                .collect::<Vec<_>>()
        };

        let all = list_filtered(&db, &RunFilter::default(), 10)
            .await
            .expect("all");
        assert_eq!(all[1].site_names, ["a", "b"], "site names in run order");
        assert_eq!(
            ids(all),
            [second.id.clone(), first.id.clone()],
            "newest first"
        );

        let site_a = RunFilter {
            site_id: Some("site-a".into()),
            status: None,
        };
        assert_eq!(
            ids(list_filtered(&db, &site_a, 10).await.expect("a")),
            std::slice::from_ref(&first.id)
        );
        let failed = RunFilter {
            site_id: None,
            status: Some(RunStatus::Failed),
        };
        assert_eq!(
            ids(list_filtered(&db, &failed, 10).await.expect("failed")),
            std::slice::from_ref(&second.id)
        );
        let both = RunFilter {
            site_id: Some("site-a".into()),
            status: Some(RunStatus::Failed),
        };
        assert!(
            list_filtered(&db, &both, 10)
                .await
                .expect("none")
                .is_empty()
        );
        assert_eq!(
            list_filtered(&db, &RunFilter::default(), 1)
                .await
                .expect("limit")
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn creates_a_queued_run_with_its_sites_in_order() {
        let db = Db::in_memory().await.expect("db");
        let run = create(
            &db,
            RunKind::Check,
            &json!({ "includeCore": false }),
            &targets(&["b", "a", "c"]),
        )
        .await
        .expect("create");

        assert_eq!((run.kind, run.status), (RunKind::Check, RunStatus::Queued));
        assert_eq!(run.options, json!({ "includeCore": false }));
        assert!(run.started_at.is_none() && run.finished_at.is_none() && run.summary.is_none());

        let run_sites = sites(&db, &run.id).await.expect("sites");
        let order: Vec<(&str, u32)> = run_sites
            .iter()
            .map(|site| (site.site_name.as_str(), site.position))
            .collect();
        assert_eq!(order, [("b", 0), ("a", 1), ("c", 2)]);
        assert!(
            run_sites
                .iter()
                .all(|site| site.status == RunStatus::Queued)
        );
    }

    #[tokio::test]
    async fn starts_finishes_and_lists_runs_newest_first() {
        let db = Db::in_memory().await.expect("db");
        let first = create(&db, RunKind::Check, &json!({}), &targets(&["a"]))
            .await
            .expect("create");
        let second = create(&db, RunKind::Update, &json!({}), &targets(&["a"]))
            .await
            .expect("create");

        mark_started(&db, &first.id).await.expect("start");
        assert_eq!(
            get(&db, &first.id).await.expect("get").status,
            RunStatus::Running
        );

        finish(
            &db,
            &first.id,
            RunStatus::Partial,
            &json!({ "updated": 2, "failed": 1 }),
        )
        .await
        .expect("finish");
        let finished = get(&db, &first.id).await.expect("get");
        assert_eq!(finished.status, RunStatus::Partial);
        assert_eq!(finished.summary, Some(json!({ "updated": 2, "failed": 1 })));
        assert!(finished.started_at.is_some() && finished.finished_at.is_some());

        let ids: Vec<String> = list(&db, 10)
            .await
            .expect("list")
            .into_iter()
            .map(|run| run.id)
            .collect();
        assert_eq!(ids, [second.id.clone(), first.id.clone()]);
        assert_eq!(list(&db, 1).await.expect("list").len(), 1);

        assert_eq!(
            finish(&db, &second.id, RunStatus::Running, &json!({}))
                .await
                .expect_err("not final")
                .code(),
            "internal"
        );
        assert_eq!(
            get(&db, "missing").await.expect_err("missing").code(),
            "run_not_found"
        );
    }

    #[tokio::test]
    async fn tracks_each_site_through_a_run() {
        let db = Db::in_memory().await.expect("db");
        let run = create(&db, RunKind::Update, &json!({}), &targets(&["a", "b"]))
            .await
            .expect("create");

        set_site_status(&db, &run.id, "site-a", RunStatus::Running, None)
            .await
            .expect("running");
        set_site_step(&db, &run.id, "site-a", "plugins")
            .await
            .expect("step");
        set_site_result(
            &db,
            &run.id,
            "site-a",
            SiteResult::BeforeHealth(&json!({ "status": 200 })),
        )
        .await
        .expect("before");
        set_site_result(
            &db,
            &run.id,
            "site-a",
            SiteResult::AfterHealth(&json!({ "status": 500 })),
        )
        .await
        .expect("after");
        set_site_result(
            &db,
            &run.id,
            "site-a",
            SiteResult::Changes(&json!([{ "slug": "akismet" }])),
        )
        .await
        .expect("changes");
        set_site_status(
            &db,
            &run.id,
            "site-a",
            RunStatus::Failed,
            Some("The site stopped loading."),
        )
        .await
        .expect("failed");

        let run_sites = sites(&db, &run.id).await.expect("sites");
        let (a, b) = (&run_sites[0], &run_sites[1]);
        assert_eq!(
            (a.status, a.current_step.as_deref()),
            (RunStatus::Failed, Some("plugins"))
        );
        assert_eq!(a.error.as_deref(), Some("The site stopped loading."));
        assert!(a.started_at.is_some() && a.finished_at.is_some());
        assert_eq!(a.before_health, Some(json!({ "status": 200 })));
        assert_eq!(a.after_health, Some(json!({ "status": 500 })));
        assert_eq!(a.changes, Some(json!([{ "slug": "akismet" }])));
        assert_eq!(
            (b.status, &b.started_at, &b.finished_at),
            (RunStatus::Queued, &None, &None)
        );

        let error = set_site_status(&db, &run.id, "site-missing", RunStatus::Running, None)
            .await
            .expect_err("missing");
        assert_eq!(error.code(), "run_not_found");
    }

    #[tokio::test]
    async fn keeps_history_per_site_and_deletes_a_run_with_its_rows() {
        let db = Db::in_memory().await.expect("db");
        let first = create(&db, RunKind::Check, &json!({}), &targets(&["a", "b"]))
            .await
            .expect("create");
        let second = create(&db, RunKind::Update, &json!({}), &targets(&["a"]))
            .await
            .expect("create");

        let history: Vec<String> = history_for_site(&db, "site-a", 10)
            .await
            .expect("history")
            .into_iter()
            .map(|row| row.run_id)
            .collect();
        assert_eq!(history, [second.id.clone(), first.id.clone()]);

        delete(&db, &first.id).await.expect("delete");
        assert_eq!(sites(&db, &first.id).await.expect("sites"), []);
        assert_eq!(
            history_for_site(&db, "site-a", 10)
                .await
                .expect("history")
                .len(),
            1
        );
    }
}
