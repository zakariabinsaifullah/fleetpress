//! The local SQLite database. All SQL lives in this module tree; the rest of the app
//! calls the typed functions in the repository files.

pub mod ai;
pub mod backups;
pub mod known_hosts;
pub mod recovery;
pub mod run_logs;
pub mod runs;
pub mod settings;
pub mod sites;
pub mod ssh_keys;

use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

use crate::error::{AppError, AppResult};

/// Migrations in `src-tauri/migrations`, compiled into the app.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

pub const DATABASE_FILE: &str = "fleetpress.db";

/// A handle to the database. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Db {
    pool: SqlitePool,
}

impl Db {
    /// Opens (or creates) the database file and brings its schema up to date.
    pub async fn open(path: &Path) -> AppResult<Self> {
        Self::open_with(path, &MIGRATOR).await
    }

    /// Like [`Db::open`], with an explicit set of migrations.
    ///
    /// If the file already holds data and there are migrations to apply, a copy named
    /// `<file>.bak-v<current schema version>` is written first.
    pub async fn open_with(path: &Path, migrator: &Migrator) -> AppResult<Self> {
        let existed = path.exists();
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;

        if existed && let Some(copy) = backup_before_migration(&pool, path, migrator).await? {
            tracing::info!(copy = %copy.display(), "copied the database before upgrading it");
        }
        migrator.run(&pool).await?;
        Ok(Self { pool })
    }

    /// A private in-memory database with the full schema, for tests.
    pub async fn in_memory() -> AppResult<Self> {
        let options = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true);
        // One connection, kept open: every new in-memory connection would be a new database.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?;
        MIGRATOR.run(&pool).await?;
        Ok(Self { pool })
    }

    pub(crate) fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}

/// Copies the database if it has a schema and that schema is about to change.
async fn backup_before_migration(
    pool: &SqlitePool,
    path: &Path,
    migrator: &Migrator,
) -> AppResult<Option<PathBuf>> {
    let has_history: Option<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_optional(pool)
    .await?;
    if has_history.is_none() {
        return Ok(None);
    }

    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success = 1")
            .fetch_all(pool)
            .await?;
    let Some(current) = applied.iter().max() else {
        return Ok(None);
    };
    let has_pending = migrator
        .iter()
        .filter(|migration| !migration.migration_type.is_down_migration())
        .any(|migration| !applied.contains(&migration.version));
    if !has_pending {
        return Ok(None);
    }

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(DATABASE_FILE);
    let copy = path.with_file_name(format!("{file_name}.bak-v{current}"));
    if copy.exists() {
        std::fs::remove_file(&copy)?;
    }
    let target = copy
        .to_str()
        .ok_or_else(|| AppError::Internal("the database path is not valid UTF-8".into()))?;
    // VACUUM INTO writes a complete, consistent copy, including changes still in the WAL.
    sqlx::query("VACUUM INTO ?")
        .bind(target)
        .execute(pool)
        .await?;
    Ok(Some(copy))
}

/// Turns a "UNIQUE constraint failed" error into a friendly conflict.
pub(crate) fn conflict_or_database(
    error: sqlx::Error,
    code: &'static str,
    message: &str,
) -> AppError {
    let is_unique = error
        .as_database_error()
        .is_some_and(|database| database.is_unique_violation());
    if is_unique {
        AppError::Conflict {
            code,
            message: message.to_owned(),
        }
    } else {
        AppError::Database(error)
    }
}

/// A new time-ordered unique id.
pub(crate) fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("fleetpress-db-test-{}", uuid::Uuid::now_v7()));
            std::fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn migrator_from(dir: &Path, migrations: &[(&str, &str)]) -> Migrator {
        std::fs::create_dir_all(dir).expect("migrations dir");
        for (name, sql) in migrations {
            std::fs::write(dir.join(name), sql).expect("write migration");
        }
        Migrator::new(dir).await.expect("migrator")
    }

    async fn table_names(db: &Db) -> Vec<String> {
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '\\_%' ESCAPE '\\' AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .fetch_all(db.pool())
            .await
            .expect("table names")
    }

    fn backup_copies(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("read dir")
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.contains(".bak-"))
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn first_start_creates_the_schema_and_a_second_start_changes_nothing() {
        let dir = TempDir::new();
        let path = dir.0.join(DATABASE_FILE);

        let db = Db::open(&path).await.expect("first open");
        assert_eq!(
            table_names(&db).await,
            [
                "ai_changes",
                "ai_messages",
                "ai_sessions",
                "backups",
                "known_hosts",
                "run_logs",
                "run_sites",
                "runs",
                "settings",
                "sites",
                "ssh_keys"
            ]
        );
        let applied_first: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations")
            .fetch_one(db.pool())
            .await
            .expect("count");
        db.close().await;

        let db = Db::open(&path).await.expect("second open");
        let applied_second: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations")
            .fetch_one(db.pool())
            .await
            .expect("count");
        assert_eq!(applied_first, applied_second);
        assert_eq!(
            backup_copies(&dir.0),
            Vec::<String>::new(),
            "no upgrade, so no copy"
        );
        db.close().await;
    }

    #[tokio::test]
    async fn uses_wal_mode_and_enforces_foreign_keys() {
        let dir = TempDir::new();
        let db = Db::open(&dir.0.join(DATABASE_FILE)).await.expect("open");

        let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(db.pool())
            .await
            .expect("pragma");
        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(db.pool())
            .await
            .expect("pragma");
        let busy_timeout: i64 = sqlx::query_scalar("PRAGMA busy_timeout")
            .fetch_one(db.pool())
            .await
            .expect("pragma");
        assert_eq!(
            (journal.as_str(), foreign_keys, busy_timeout),
            ("wal", 1, 5000)
        );
        db.close().await;
    }

    #[tokio::test]
    async fn copies_the_database_before_applying_new_migrations() {
        let dir = TempDir::new();
        let path = dir.0.join(DATABASE_FILE);
        let first = (
            "0001_first.sql",
            "CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL);",
        );
        let second = (
            "0002_second.sql",
            "ALTER TABLE notes ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;",
        );

        let old = migrator_from(&dir.0.join("old"), &[first]).await;
        let db = Db::open_with(&path, &old).await.expect("open at version 1");
        sqlx::query("INSERT INTO notes (body) VALUES ('keep me')")
            .execute(db.pool())
            .await
            .expect("insert");
        db.close().await;
        assert_eq!(backup_copies(&dir.0), Vec::<String>::new());

        let new = migrator_from(&dir.0.join("new"), &[first, second]).await;
        let db = Db::open_with(&path, &new)
            .await
            .expect("upgrade to version 2");
        let pinned: i64 = sqlx::query_scalar("SELECT pinned FROM notes")
            .fetch_one(db.pool())
            .await
            .expect("new column");
        assert_eq!(pinned, 0);
        db.close().await;

        // The copy holds the data as it was, at the old schema.
        assert_eq!(backup_copies(&dir.0), ["fleetpress.db.bak-v1"]);
        let copy = Db::open_with(&dir.0.join("fleetpress.db.bak-v1"), &old)
            .await
            .expect("open the copy");
        let body: String = sqlx::query_scalar("SELECT body FROM notes")
            .fetch_one(copy.pool())
            .await
            .expect("data");
        let columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('notes')")
                .fetch_all(copy.pool())
                .await
                .expect("columns");
        assert_eq!(body, "keep me");
        assert_eq!(columns, ["id", "body"]);
        copy.close().await;
    }
}
