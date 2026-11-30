//! What every command can reach: the database and the secret store.

use std::path::Path;
use std::sync::Arc;

use crate::db::{self, Db};
use crate::error::AppResult;
use crate::secrets::{KeychainStore, SecretStore};
use crate::transport::ssh::connect::SshPool;

pub struct AppState {
    pub db: Db,
    pub secrets: Arc<dyn SecretStore>,
    /// Open SSH connections, reused between commands.
    pub ssh: SshPool,
}

impl AppState {
    /// Opens the database in `data_dir`, updates its schema, and cleans up after a run
    /// that was cut short by the app closing.
    pub async fn start(data_dir: &Path) -> AppResult<Self> {
        std::fs::create_dir_all(data_dir)?;
        let db = Db::open(&data_dir.join(db::DATABASE_FILE)).await?;

        let recovery = db::recovery::recover_interrupted_runs(&db).await?;
        if recovery.found_anything() {
            tracing::warn!(?recovery, "the last session ended during a run; cleaned up");
        }

        Ok(Self {
            db,
            secrets: Arc::new(KeychainStore),
            ssh: SshPool::default(),
        })
    }
}
