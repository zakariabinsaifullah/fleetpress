//! The `backups` table: a record of every backup FleetPress made on a site.
//! The backup files themselves stay on the site.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;

use super::{Db, new_id};
use crate::clock;
use crate::error::{AppError, AppResult, Entity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum BackupKind {
    Plugin,
    Theme,
    /// The `wp-content/languages` folder.
    Languages,
    /// The database.
    Db,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum BackupStatus {
    Available,
    Restored,
    Deleted,
    /// The record exists but the file is no longer on the site.
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub id: String,
    pub site_id: String,
    pub run_id: Option<String>,
    pub kind: BackupKind,
    /// Plugin or theme slug, file path, or empty for the database and languages.
    pub target: String,
    pub version: Option<String>,
    /// Where the backup is on the site.
    pub location: String,
    pub size: Option<i64>,
    pub status: BackupStatus,
    pub created_at: String,
    #[sqlx(json(nullable))]
    pub meta: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewBackup {
    pub site_id: String,
    pub run_id: Option<String>,
    pub kind: BackupKind,
    pub target: String,
    pub version: Option<String>,
    pub location: String,
    pub size: Option<i64>,
    pub meta: Option<Value>,
}

pub async fn insert(db: &Db, new: &NewBackup) -> AppResult<Backup> {
    let id = new_id();
    sqlx::query(
        "INSERT INTO backups (id, site_id, run_id, kind, target, version, location, size, created_at, meta)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&new.site_id)
    .bind(&new.run_id)
    .bind(new.kind)
    .bind(&new.target)
    .bind(&new.version)
    .bind(&new.location)
    .bind(new.size)
    .bind(clock::now())
    .bind(new.meta.as_ref().map(Json))
    .execute(db.pool())
    .await?;
    get(db, &id).await
}

pub async fn get(db: &Db, id: &str) -> AppResult<Backup> {
    sqlx::query_as("SELECT * FROM backups WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?
        .ok_or_else(not_found)
}

/// A site's backups, newest first.
pub async fn list_for_site(db: &Db, site_id: &str) -> AppResult<Vec<Backup>> {
    Ok(
        sqlx::query_as("SELECT * FROM backups WHERE site_id = ? ORDER BY created_at DESC, id DESC")
            .bind(site_id)
            .fetch_all(db.pool())
            .await?,
    )
}

pub async fn set_status(db: &Db, id: &str, status: BackupStatus) -> AppResult<()> {
    let result = sqlx::query("UPDATE backups SET status = ? WHERE id = ?")
        .bind(status)
        .bind(id)
        .execute(db.pool())
        .await?;
    require_one(result.rows_affected())
}

pub async fn delete(db: &Db, id: &str) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM backups WHERE id = ?")
        .bind(id)
        .execute(db.pool())
        .await?;
    require_one(result.rows_affected())
}

/// The available backups of one thing (say, one plugin on one site) that fall outside the
/// newest `keep`. These are the ones retention cleanup should remove, oldest last.
pub async fn beyond_retention(
    db: &Db,
    site_id: &str,
    kind: BackupKind,
    target: &str,
    keep: u32,
) -> AppResult<Vec<Backup>> {
    Ok(sqlx::query_as(
        "SELECT * FROM backups WHERE site_id = ? AND kind = ? AND target = ? AND status = 'available'
         ORDER BY created_at DESC, id DESC LIMIT -1 OFFSET ?",
    )
    .bind(site_id)
    .bind(kind)
    .bind(target)
    .bind(keep)
    .fetch_all(db.pool())
    .await?)
}

fn not_found() -> AppError {
    AppError::NotFound(Entity::Backup)
}

fn require_one(rows_affected: u64) -> AppResult<()> {
    if rows_affected == 1 {
        Ok(())
    } else {
        Err(not_found())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sites;
    use crate::transport::ConnectionMode;
    use serde_json::json;

    async fn site(db: &Db) -> sites::Site {
        sites::insert(db, &sites::tests::new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("site")
    }

    fn plugin_backup(site_id: &str, slug: &str, version: &str) -> NewBackup {
        NewBackup {
            site_id: site_id.to_owned(),
            run_id: None,
            kind: BackupKind::Plugin,
            target: slug.to_owned(),
            version: Some(version.to_owned()),
            location: format!("~/.fleetpress/backups/plugin-{slug}-{version}.tgz"),
            size: Some(1024),
            meta: Some(json!({ "active": true })),
        }
    }

    #[tokio::test]
    async fn creates_reads_updates_and_deletes_backups() {
        let db = Db::in_memory().await.expect("db");
        let site = site(&db).await;

        let backup = insert(&db, &plugin_backup(&site.id, "akismet", "5.5"))
            .await
            .expect("insert");
        assert_eq!(
            (backup.kind, backup.status),
            (BackupKind::Plugin, BackupStatus::Available)
        );
        assert_eq!(backup.meta, Some(json!({ "active": true })));
        assert_eq!(get(&db, &backup.id).await.expect("get"), backup);

        set_status(&db, &backup.id, BackupStatus::Restored)
            .await
            .expect("status");
        assert_eq!(
            get(&db, &backup.id).await.expect("get").status,
            BackupStatus::Restored
        );

        delete(&db, &backup.id).await.expect("delete");
        assert_eq!(
            get(&db, &backup.id).await.expect_err("gone").code(),
            "backup_not_found"
        );
        assert_eq!(
            delete(&db, &backup.id).await.expect_err("gone").code(),
            "backup_not_found"
        );
    }

    #[tokio::test]
    async fn accepts_every_backup_kind() {
        let db = Db::in_memory().await.expect("db");
        let site = site(&db).await;
        for kind in [
            BackupKind::Plugin,
            BackupKind::Theme,
            BackupKind::Languages,
            BackupKind::Db,
            BackupKind::File,
        ] {
            let new = NewBackup {
                kind,
                ..plugin_backup(&site.id, "x", "1")
            };
            assert_eq!(insert(&db, &new).await.expect("insert").kind, kind);
        }
    }

    #[tokio::test]
    async fn lists_newest_first_and_finds_backups_beyond_retention() {
        let db = Db::in_memory().await.expect("db");
        let site = site(&db).await;
        let mut ids = Vec::new();
        for version in ["1.0", "1.1", "1.2", "1.3"] {
            ids.push(
                insert(&db, &plugin_backup(&site.id, "akismet", version))
                    .await
                    .expect("insert")
                    .id,
            );
        }
        insert(&db, &plugin_backup(&site.id, "other-plugin", "9.0"))
            .await
            .expect("insert");

        let versions: Vec<Option<String>> = list_for_site(&db, &site.id)
            .await
            .expect("list")
            .into_iter()
            .map(|backup| backup.version)
            .collect();
        assert_eq!(versions[0].as_deref(), Some("9.0"));
        assert_eq!(versions.len(), 5);

        let extra = beyond_retention(&db, &site.id, BackupKind::Plugin, "akismet", 2)
            .await
            .expect("retention");
        let extra_versions: Vec<Option<&str>> = extra
            .iter()
            .map(|backup| backup.version.as_deref())
            .collect();
        assert_eq!(extra_versions, [Some("1.1"), Some("1.0")]);

        // A backup that is no longer available does not count towards the ones kept.
        set_status(&db, &ids[3], BackupStatus::Deleted)
            .await
            .expect("status");
        let extra = beyond_retention(&db, &site.id, BackupKind::Plugin, "akismet", 2)
            .await
            .expect("retention");
        assert_eq!(extra.len(), 1);
        assert_eq!(extra[0].version.as_deref(), Some("1.0"));
        assert_eq!(
            beyond_retention(&db, &site.id, BackupKind::Plugin, "akismet", 5)
                .await
                .expect("retention"),
            []
        );
    }

    #[tokio::test]
    async fn belongs_to_a_site_and_goes_when_the_site_is_deleted() {
        let db = Db::in_memory().await.expect("db");
        assert_eq!(
            insert(&db, &plugin_backup("no-such-site", "akismet", "5.5"))
                .await
                .expect_err("no site")
                .code(),
            "database"
        );

        let site = site(&db).await;
        insert(&db, &plugin_backup(&site.id, "akismet", "5.5"))
            .await
            .expect("insert");
        sites::delete(&db, &site.id).await.expect("delete site");
        assert_eq!(list_for_site(&db, &site.id).await.expect("list"), []);
    }
}
