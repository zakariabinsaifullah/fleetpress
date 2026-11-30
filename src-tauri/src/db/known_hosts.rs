//! The `known_hosts` table: SSH server keys the user has trusted (trust on first use).

use serde::Serialize;

use super::{Db, conflict_or_database};
use crate::clock;
use crate::error::{AppResult, code};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct KnownHost {
    pub host: String,
    pub port: u16,
    pub key_type: String,
    pub fingerprint: String,
    pub first_seen_at: String,
}

pub async fn find(db: &Db, host: &str, port: u16) -> AppResult<Option<KnownHost>> {
    Ok(
        sqlx::query_as("SELECT * FROM known_hosts WHERE host = ? AND port = ?")
            .bind(host)
            .bind(port)
            .fetch_optional(db.pool())
            .await?,
    )
}

pub async fn list(db: &Db) -> AppResult<Vec<KnownHost>> {
    Ok(
        sqlx::query_as("SELECT * FROM known_hosts ORDER BY host, port")
            .fetch_all(db.pool())
            .await?,
    )
}

/// Records a server key the user chose to trust.
///
/// This never replaces a key that is already trusted: a changed key must be blocked, and
/// only an explicit [`forget`] by the user allows a new one to be trusted.
pub async fn trust(
    db: &Db,
    host: &str,
    port: u16,
    key_type: &str,
    fingerprint: &str,
) -> AppResult<KnownHost> {
    let known = KnownHost {
        host: host.to_owned(),
        port,
        key_type: key_type.to_owned(),
        fingerprint: fingerprint.to_owned(),
        first_seen_at: clock::now(),
    };
    sqlx::query("INSERT INTO known_hosts (host, port, key_type, fingerprint, first_seen_at) VALUES (?, ?, ?, ?, ?)")
        .bind(&known.host)
        .bind(known.port)
        .bind(&known.key_type)
        .bind(&known.fingerprint)
        .bind(&known.first_seen_at)
        .execute(db.pool())
        .await
        .map_err(|error| conflict_or_database(error, code::HOST_ALREADY_TRUSTED, "A key for this server is already trusted."))?;
    Ok(known)
}

/// Removes a trusted key. Returns `false` if there was none.
pub async fn forget(db: &Db, host: &str, port: u16) -> AppResult<bool> {
    let result = sqlx::query("DELETE FROM known_hosts WHERE host = ? AND port = ?")
        .bind(host)
        .bind(port)
        .execute(db.pool())
        .await?;
    Ok(result.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn trusts_finds_lists_and_forgets_hosts() {
        let db = Db::in_memory().await.expect("db");
        assert_eq!(find(&db, "example.com", 22).await.expect("find"), None);

        let known = trust(&db, "example.com", 22, "ssh-ed25519", "SHA256:aaa")
            .await
            .expect("trust");
        trust(&db, "example.com", 2222, "ssh-ed25519", "SHA256:bbb")
            .await
            .expect("same host, other port");

        assert_eq!(
            find(&db, "example.com", 22).await.expect("find"),
            Some(known)
        );
        assert_eq!(list(&db).await.expect("list").len(), 2);

        assert!(forget(&db, "example.com", 22).await.expect("forget"));
        assert!(!forget(&db, "example.com", 22).await.expect("forget again"));
        assert_eq!(find(&db, "example.com", 22).await.expect("find"), None);
    }

    #[tokio::test]
    async fn never_replaces_a_trusted_key() {
        let db = Db::in_memory().await.expect("db");
        trust(&db, "example.com", 22, "ssh-ed25519", "SHA256:original")
            .await
            .expect("trust");

        let error = trust(&db, "example.com", 22, "ssh-ed25519", "SHA256:changed")
            .await
            .expect_err("must refuse");
        assert_eq!(error.code(), "host_already_trusted");
        let kept = find(&db, "example.com", 22)
            .await
            .expect("find")
            .expect("still there");
        assert_eq!(kept.fingerprint, "SHA256:original");
    }
}
