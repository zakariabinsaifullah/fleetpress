//! The `settings` table: a small key → JSON value store. The typed settings the app
//! uses are in `crate::settings`.

use std::collections::HashMap;

use serde_json::Value;
use sqlx::types::Json;

use super::Db;
use crate::error::AppResult;

pub async fn get(db: &Db, key: &str) -> AppResult<Option<Value>> {
    let value: Option<Json<Value>> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(db.pool())
        .await?;
    Ok(value.map(|json| json.0))
}

pub async fn all(db: &Db) -> AppResult<HashMap<String, Value>> {
    let rows: Vec<(String, Json<Value>)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(db.pool())
        .await?;
    Ok(rows
        .into_iter()
        .map(|(key, value)| (key, value.0))
        .collect())
}

/// Saves several values together: either all are stored or none.
pub async fn set_many(db: &Db, values: &[(&str, Value)]) -> AppResult<()> {
    let mut transaction = db.pool().begin().await?;
    for (key, value) in values {
        sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
            .bind(key)
            .bind(Json(value))
            .execute(&mut *transaction)
            .await?;
    }
    transaction.commit().await?;
    Ok(())
}

pub async fn set(db: &Db, key: &str, value: Value) -> AppResult<()> {
    set_many(db, &[(key, value)]).await
}

/// Removes a value. Returns `false` if it was not set.
pub async fn delete(db: &Db, key: &str) -> AppResult<bool> {
    let result = sqlx::query("DELETE FROM settings WHERE key = ?")
        .bind(key)
        .execute(db.pool())
        .await?;
    Ok(result.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn sets_reads_replaces_and_deletes_values() {
        let db = Db::in_memory().await.expect("db");
        assert_eq!(get(&db, "language").await.expect("get"), None);

        set(&db, "language", json!("bn")).await.expect("set");
        set(&db, "backup_retention", json!(5)).await.expect("set");
        assert_eq!(get(&db, "language").await.expect("get"), Some(json!("bn")));

        set(&db, "language", json!("en")).await.expect("replace");
        assert_eq!(
            all(&db).await.expect("all"),
            HashMap::from([
                ("language".to_owned(), json!("en")),
                ("backup_retention".to_owned(), json!(5))
            ])
        );

        assert!(delete(&db, "language").await.expect("delete"));
        assert!(!delete(&db, "language").await.expect("delete again"));
        assert_eq!(get(&db, "language").await.expect("get"), None);
    }
}
