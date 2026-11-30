//! The `run_logs` table. Every log line shown during a run is also stored here.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;

use super::Db;
use crate::clock;
use crate::error::AppResult;
use crate::logging::redact;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct RunLog {
    pub id: i64,
    pub run_id: String,
    pub site_id: Option<String>,
    pub ts: String,
    pub level: LogLevel,
    pub step: Option<String>,
    /// Plain language, written for beginners.
    pub message: String,
    /// Raw technical output, shown under "Show technical details".
    pub detail: Option<String>,
    /// Names the message, so the app can show it in the user's language (`runLog.<key>`).
    pub key: Option<String>,
    /// The values that go into the translated message.
    #[sqlx(json(nullable))]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewRunLog<'a> {
    pub run_id: &'a str,
    /// `None` for lines about the run as a whole.
    pub site_id: Option<&'a str>,
    pub level: LogLevel,
    pub step: Option<&'a str>,
    pub message: &'a str,
    pub detail: Option<&'a str>,
    pub key: Option<&'a str>,
    pub params: Option<&'a Value>,
}

/// Stores a log line and returns it as stored. `detail` is redacted first, because it
/// holds raw command output.
pub async fn append(db: &Db, new: NewRunLog<'_>) -> AppResult<RunLog> {
    let log = sqlx::query_as(
        "INSERT INTO run_logs (run_id, site_id, ts, level, step, message, detail, key, params)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         RETURNING *",
    )
    .bind(new.run_id)
    .bind(new.site_id)
    .bind(clock::now())
    .bind(new.level)
    .bind(new.step)
    .bind(new.message)
    .bind(new.detail.map(redact))
    .bind(new.key)
    .bind(new.params.map(Json))
    .fetch_one(db.pool())
    .await?;
    Ok(log)
}

/// The log lines of a run in the order they were written. With `site_id`, only that site's lines.
pub async fn list(db: &Db, run_id: &str, site_id: Option<&str>) -> AppResult<Vec<RunLog>> {
    Ok(sqlx::query_as(
        "SELECT * FROM run_logs WHERE run_id = ?1 AND (?2 IS NULL OR site_id = ?2) ORDER BY id",
    )
    .bind(run_id)
    .bind(site_id)
    .fetch_all(db.pool())
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::runs::{self, RunKind};
    use serde_json::json;

    fn line<'a>(run_id: &'a str, site_id: Option<&'a str>, message: &'a str) -> NewRunLog<'a> {
        NewRunLog {
            run_id,
            site_id,
            level: LogLevel::Info,
            step: Some("plugins"),
            message,
            detail: None,
            key: None,
            params: None,
        }
    }

    #[tokio::test]
    async fn stores_lines_in_order_and_filters_by_site() {
        let db = Db::in_memory().await.expect("db");
        let run = runs::create(
            &db,
            RunKind::Update,
            &json!({}),
            &runs::tests::targets(&["a", "b"]),
        )
        .await
        .expect("run");

        let first = append(&db, line(&run.id, None, "Starting the run."))
            .await
            .expect("append");
        append(&db, line(&run.id, Some("site-a"), "Backing up Akismet."))
            .await
            .expect("append");
        append(&db, line(&run.id, Some("site-b"), "Checking the site."))
            .await
            .expect("append");
        append(
            &db,
            NewRunLog {
                level: LogLevel::Success,
                ..line(&run.id, Some("site-a"), "Akismet is up to date.")
            },
        )
        .await
        .expect("append");

        assert_eq!(
            (
                first.message.as_str(),
                first.level,
                first.site_id.as_deref()
            ),
            ("Starting the run.", LogLevel::Info, None)
        );

        let all: Vec<String> = list(&db, &run.id, None)
            .await
            .expect("list")
            .into_iter()
            .map(|log| log.message)
            .collect();
        assert_eq!(
            all,
            [
                "Starting the run.",
                "Backing up Akismet.",
                "Checking the site.",
                "Akismet is up to date."
            ]
        );

        let site_a = list(&db, &run.id, Some("site-a")).await.expect("list");
        assert_eq!(site_a.len(), 2);
        assert_eq!(site_a[1].level, LogLevel::Success);
        assert!(site_a[0].id < site_a[1].id);
    }

    #[tokio::test]
    async fn keeps_the_message_key_and_values_for_translation() {
        let db = Db::in_memory().await.expect("db");
        let run = runs::create(
            &db,
            RunKind::Update,
            &json!({}),
            &runs::tests::targets(&["a"]),
        )
        .await
        .expect("run");
        let params = json!({ "name": "Akismet", "to": "5.7.2" });
        let log = append(
            &db,
            NewRunLog {
                key: Some("updated"),
                params: Some(&params),
                ..line(&run.id, Some("site-a"), "Akismet is now 5.7.2.")
            },
        )
        .await
        .expect("append");
        assert_eq!(
            (log.key.as_deref(), log.params.as_ref()),
            (Some("updated"), Some(&params))
        );
        let plain = append(&db, line(&run.id, None, "No key"))
            .await
            .expect("append");
        assert_eq!((plain.key, plain.params), (None, None));
    }

    #[tokio::test]
    async fn redacts_technical_detail_before_storing_it() {
        let db = Db::in_memory().await.expect("db");
        let run = runs::create(
            &db,
            RunKind::Update,
            &json!({}),
            &runs::tests::targets(&["a"]),
        )
        .await
        .expect("run");

        let log = append(
            &db,
            NewRunLog {
                detail: Some("mysqldump --password=hunter2 failed"),
                ..line(&run.id, Some("site-a"), "The backup failed.")
            },
        )
        .await
        .expect("append");
        assert_eq!(
            log.detail.as_deref(),
            Some("mysqldump --password=[REDACTED] failed")
        );
    }

    #[tokio::test]
    async fn needs_an_existing_run_and_is_deleted_with_it() {
        let db = Db::in_memory().await.expect("db");
        assert_eq!(
            append(&db, line("no-such-run", None, "x"))
                .await
                .expect_err("no run")
                .code(),
            "database"
        );

        let run = runs::create(
            &db,
            RunKind::Check,
            &json!({}),
            &runs::tests::targets(&["a"]),
        )
        .await
        .expect("run");
        append(&db, line(&run.id, None, "Starting the run."))
            .await
            .expect("append");
        runs::delete(&db, &run.id).await.expect("delete run");
        assert_eq!(list(&db, &run.id, None).await.expect("list"), []);
    }
}
