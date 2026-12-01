//! The AI tables: sessions, what they showed, and the changes they made.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;

use super::{Db, new_id};
use crate::clock;
use crate::error::{AppError, AppResult, Entity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum SessionKind {
    /// Speed check: audit, plan, apply, compare scores.
    Speed,
    /// SEO check: fill missing titles and descriptions.
    Seo,
    /// Questions about the site. Never changes anything.
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum SessionStatus {
    Running,
    WaitingApproval,
    Applying,
    Finished,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AiSession {
    pub id: String,
    pub site_id: String,
    pub kind: SessionKind,
    pub provider: String,
    pub status: SessionStatus,
    #[sqlx(json(nullable))]
    pub plan: Option<Value>,
    pub plan_approved_at: Option<String>,
    #[sqlx(json(nullable))]
    pub report: Option<Value>,
    pub error: Option<String>,
    pub created_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum MessageKind {
    User,
    Text,
    ToolCall,
    ToolResult,
    Notice,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AiMessage {
    pub id: i64,
    pub session_id: String,
    pub ts: String,
    pub kind: MessageKind,
    #[sqlx(json)]
    pub content: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum ChangeStatus {
    Applied,
    Undone,
    /// The site stopped loading after the change, so FleetPress put the backup back.
    AutoRestored,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AiChange {
    pub id: String,
    pub session_id: String,
    pub site_id: String,
    pub step_id: String,
    pub tool: String,
    pub target: String,
    pub backup_id: Option<String>,
    pub summary: String,
    pub diff: Option<String>,
    pub status: ChangeStatus,
    pub created_at: String,
    pub undone_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewChange<'a> {
    pub session_id: &'a str,
    pub site_id: &'a str,
    pub step_id: &'a str,
    pub tool: &'a str,
    pub target: &'a str,
    pub backup_id: Option<&'a str>,
    pub summary: &'a str,
    pub diff: Option<&'a str>,
    pub status: ChangeStatus,
}

fn not_found() -> AppError {
    AppError::NotFound(Entity::AiSession)
}

pub async fn create_session(
    db: &Db,
    site_id: &str,
    kind: SessionKind,
    provider: &str,
) -> AppResult<AiSession> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO ai_sessions (id, site_id, kind, provider, status, created_at)
         VALUES (?, ?, ?, ?, 'running', ?)",
    )
    .bind(&id)
    .bind(site_id)
    .bind(kind)
    .bind(provider)
    .bind(clock::now())
    .execute(db.pool())
    .await?;
    get_session(db, &id).await
}

pub async fn get_session(db: &Db, id: &str) -> AppResult<AiSession> {
    sqlx::query_as("SELECT * FROM ai_sessions WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?
        .ok_or_else(not_found)
}

/// A site's sessions, newest first.
pub async fn list_sessions(db: &Db, site_id: &str) -> AppResult<Vec<AiSession>> {
    Ok(sqlx::query_as(
        "SELECT * FROM ai_sessions WHERE site_id = ? ORDER BY created_at DESC, id DESC LIMIT 50",
    )
    .bind(site_id)
    .fetch_all(db.pool())
    .await?)
}

pub async fn set_status(
    db: &Db,
    id: &str,
    status: SessionStatus,
    error: Option<&str>,
) -> AppResult<()> {
    let done = matches!(
        status,
        SessionStatus::Finished | SessionStatus::Failed | SessionStatus::Stopped
    );
    sqlx::query(
        "UPDATE ai_sessions SET status = ?, error = COALESCE(?, error),
                finished_at = CASE WHEN ? THEN ? ELSE finished_at END
         WHERE id = ?",
    )
    .bind(status)
    .bind(error)
    .bind(done)
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Stores a newly proposed plan. Any earlier approval no longer counts.
pub async fn set_plan(db: &Db, id: &str, plan: &Value) -> AppResult<()> {
    sqlx::query(
        "UPDATE ai_sessions SET plan = ?, plan_approved_at = NULL, status = 'waiting_approval' WHERE id = ?",
    )
    .bind(Json(plan))
    .bind(id)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// Records the user's approval. Only the "Approve" command calls this.
pub async fn approve_plan(db: &Db, id: &str) -> AppResult<bool> {
    let result = sqlx::query(
        "UPDATE ai_sessions SET plan_approved_at = ?, status = 'applying'
         WHERE id = ? AND plan IS NOT NULL AND status = 'waiting_approval'",
    )
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn set_report(db: &Db, id: &str, report: &Value) -> AppResult<()> {
    sqlx::query("UPDATE ai_sessions SET report = ? WHERE id = ?")
        .bind(Json(report))
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// Marks sessions left running when the app closed as stopped.
pub async fn stop_unfinished(db: &Db) -> AppResult<u64> {
    let result = sqlx::query(
        "UPDATE ai_sessions SET status = 'stopped', finished_at = ?
         WHERE status IN ('running', 'applying')",
    )
    .bind(clock::now())
    .execute(db.pool())
    .await?;
    Ok(result.rows_affected())
}

pub async fn add_message(
    db: &Db,
    session_id: &str,
    kind: MessageKind,
    content: &Value,
) -> AppResult<AiMessage> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO ai_messages (session_id, ts, kind, content) VALUES (?, ?, ?, ?) RETURNING id",
    )
    .bind(session_id)
    .bind(clock::now())
    .bind(kind)
    .bind(Json(content))
    .fetch_one(db.pool())
    .await?;
    Ok(sqlx::query_as("SELECT * FROM ai_messages WHERE id = ?")
        .bind(id)
        .fetch_one(db.pool())
        .await?)
}

pub async fn list_messages(db: &Db, session_id: &str) -> AppResult<Vec<AiMessage>> {
    Ok(
        sqlx::query_as("SELECT * FROM ai_messages WHERE session_id = ? ORDER BY id")
            .bind(session_id)
            .fetch_all(db.pool())
            .await?,
    )
}

pub async fn add_change(db: &Db, new: &NewChange<'_>) -> AppResult<AiChange> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO ai_changes (id, session_id, site_id, step_id, tool, target, backup_id, summary, diff, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(new.session_id)
    .bind(new.site_id)
    .bind(new.step_id)
    .bind(new.tool)
    .bind(new.target)
    .bind(new.backup_id)
    .bind(new.summary)
    .bind(new.diff)
    .bind(new.status)
    .bind(clock::now())
    .execute(db.pool())
    .await?;
    get_change(db, &id).await
}

pub async fn get_change(db: &Db, id: &str) -> AppResult<AiChange> {
    sqlx::query_as("SELECT * FROM ai_changes WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?
        .ok_or_else(not_found)
}

pub async fn list_changes(db: &Db, session_id: &str) -> AppResult<Vec<AiChange>> {
    Ok(
        sqlx::query_as("SELECT * FROM ai_changes WHERE session_id = ? ORDER BY created_at, id")
            .bind(session_id)
            .fetch_all(db.pool())
            .await?,
    )
}

/// Marks an applied change undone. False if it was not `applied` (already undone).
pub async fn mark_change(db: &Db, id: &str, status: ChangeStatus) -> AppResult<bool> {
    let result = sqlx::query(
        "UPDATE ai_changes SET status = ?, undone_at = ? WHERE id = ? AND status = 'applied'",
    )
    .bind(status)
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await?;
    Ok(result.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::{CreateSite, create};
    use crate::transport::ConnectionMode;

    async fn site(db: &Db) -> String {
        create(
            db,
            CreateSite {
                name: "Shop".into(),
                url: "https://shop.example.com".into(),
                connection_mode: ConnectionMode::Ssh,
                tags: vec![],
                notes: String::new(),
                ssh_host: None,
                ssh_port: None,
                ssh_user: None,
                wp_path: None,
            },
        )
        .await
        .expect("site")
        .id
    }

    #[tokio::test]
    async fn approval_needs_a_waiting_plan_and_a_new_plan_resets_it() {
        let db = Db::in_memory().await.expect("db");
        let site_id = site(&db).await;
        let session = create_session(&db, &site_id, SessionKind::Speed, "claudeCli")
            .await
            .expect("session");
        assert!(
            !approve_plan(&db, &session.id).await.expect("approve"),
            "no plan yet"
        );

        set_plan(&db, &session.id, &serde_json::json!({"steps": []}))
            .await
            .expect("plan");
        assert!(approve_plan(&db, &session.id).await.expect("approve"));
        assert!(
            !approve_plan(&db, &session.id).await.expect("again"),
            "only once"
        );
        let approved = get_session(&db, &session.id).await.expect("get");
        assert!(approved.plan_approved_at.is_some());
        assert_eq!(approved.status, SessionStatus::Applying);

        set_plan(&db, &session.id, &serde_json::json!({"steps": [1]}))
            .await
            .expect("new plan");
        assert_eq!(
            get_session(&db, &session.id)
                .await
                .expect("get")
                .plan_approved_at,
            None,
            "a new plan needs a new approval"
        );
    }

    #[tokio::test]
    async fn changes_are_undone_only_once_and_sessions_are_stopped_after_a_crash() {
        let db = Db::in_memory().await.expect("db");
        let site_id = site(&db).await;
        let session = create_session(&db, &site_id, SessionKind::Speed, "anthropicApi")
            .await
            .expect("session");
        add_message(
            &db,
            &session.id,
            MessageKind::Text,
            &serde_json::json!({"text": "hi"}),
        )
        .await
        .expect("message");
        assert_eq!(
            list_messages(&db, &session.id).await.expect("list").len(),
            1
        );
        let change = add_change(
            &db,
            &NewChange {
                session_id: &session.id,
                site_id: &site_id,
                step_id: "s1",
                tool: "edit_file",
                target: "style.css",
                backup_id: None,
                summary: "Changed style.css",
                diff: Some("- a\n+ b"),
                status: ChangeStatus::Applied,
            },
        )
        .await
        .expect("change");
        assert!(
            mark_change(&db, &change.id, ChangeStatus::Undone)
                .await
                .expect("undo")
        );
        assert!(
            !mark_change(&db, &change.id, ChangeStatus::Undone)
                .await
                .expect("twice")
        );

        assert_eq!(stop_unfinished(&db).await.expect("stop"), 1);
        assert_eq!(
            get_session(&db, &session.id).await.expect("get").status,
            SessionStatus::Stopped
        );
    }
}
