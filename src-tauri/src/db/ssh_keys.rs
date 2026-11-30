//! The `ssh_keys` table: public halves and keychain references of SSH keys.
//! Private keys are only ever in the OS keychain.

use serde::Serialize;

use super::{Db, new_id};
use crate::clock;
use crate::error::{AppError, AppResult, Entity};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SshKey {
    pub id: String,
    pub label: String,
    pub public_key: String,
    pub fingerprint: String,
    /// Where the private key is in the keychain. Stays in the backend.
    #[serde(skip_serializing)]
    pub keyring_ref: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSshKey {
    pub label: String,
    pub public_key: String,
    pub fingerprint: String,
}

/// The keychain reference for an SSH key's private half.
pub fn keyring_ref_for(id: &str) -> String {
    format!("ssh-key:{id}")
}

pub async fn insert(db: &Db, new: &NewSshKey) -> AppResult<SshKey> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO ssh_keys (id, label, public_key, fingerprint, keyring_ref, created_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&new.label)
    .bind(&new.public_key)
    .bind(&new.fingerprint)
    .bind(keyring_ref_for(&id))
    .bind(clock::now())
    .execute(db.pool())
    .await?;
    get(db, &id).await
}

pub async fn get(db: &Db, id: &str) -> AppResult<SshKey> {
    sqlx::query_as("SELECT * FROM ssh_keys WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?
        .ok_or_else(|| AppError::NotFound(Entity::SshKey))
}

pub async fn list(db: &Db) -> AppResult<Vec<SshKey>> {
    Ok(
        sqlx::query_as("SELECT * FROM ssh_keys ORDER BY created_at, id")
            .fetch_all(db.pool())
            .await?,
    )
}

/// Deletes a key and returns it, so the caller can remove the private key from the
/// keychain. Sites that used it keep working details but lose the link to the key.
pub async fn delete(db: &Db, id: &str) -> AppResult<SshKey> {
    let key = get(db, id).await?;
    sqlx::query("DELETE FROM ssh_keys WHERE id = ?")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_key(label: &str) -> NewSshKey {
        NewSshKey {
            label: label.to_owned(),
            public_key: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample fleetpress".into(),
            fingerprint: "SHA256:example".into(),
        }
    }

    #[tokio::test]
    async fn creates_reads_lists_and_deletes_keys() {
        let db = Db::in_memory().await.expect("db");
        let first = insert(&db, &new_key("FleetPress key"))
            .await
            .expect("insert");
        let second = insert(&db, &new_key("Imported key")).await.expect("insert");

        assert_eq!(first.keyring_ref, format!("ssh-key:{}", first.id));
        assert_eq!(get(&db, &first.id).await.expect("get"), first);
        assert_eq!(
            list(&db).await.expect("list"),
            [first.clone(), second.clone()]
        );

        assert_eq!(delete(&db, &first.id).await.expect("delete"), first);
        assert_eq!(list(&db).await.expect("list"), [second]);
        assert_eq!(
            get(&db, &first.id).await.expect_err("gone").code(),
            "ssh_key_not_found"
        );
    }

    #[tokio::test]
    async fn the_keychain_reference_is_not_sent_to_the_frontend() {
        let db = Db::in_memory().await.expect("db");
        let key = insert(&db, &new_key("FleetPress key"))
            .await
            .expect("insert");
        let json = serde_json::to_value(&key).expect("serializes");
        assert!(json.get("keyringRef").is_none());
        assert_eq!(json["publicKey"], key.public_key);
    }

    #[tokio::test]
    async fn deleting_a_key_unlinks_it_from_sites() {
        use crate::db::sites;
        use crate::transport::ConnectionMode;

        let db = Db::in_memory().await.expect("db");
        let key = insert(&db, &new_key("FleetPress key"))
            .await
            .expect("insert");
        let site = sites::insert(&db, &sites::tests::new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("site");
        sqlx::query("UPDATE sites SET ssh_key_id = ? WHERE id = ?")
            .bind(&key.id)
            .bind(&site.id)
            .execute(db.pool())
            .await
            .expect("link");

        delete(&db, &key.id).await.expect("delete");
        assert_eq!(
            sites::get(&db, &site.id).await.expect("site").ssh_key_id,
            None
        );
    }
}
