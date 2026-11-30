//! What every command can reach: the database, the secret store, open connections and
//! the run in progress.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use async_trait::async_trait;

use crate::db::sites::Site;
use crate::db::{self, Db};
use crate::error::AppResult;
use crate::runner::Connections;
use crate::runner::manager::RunManager;
use crate::secrets::{KeychainStore, SecretStore};
use crate::transport::SiteConnection;
use crate::transport::ssh::connect::SshPool;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub secrets: Arc<dyn SecretStore>,
    /// Open SSH connections, reused between commands.
    pub ssh: Arc<SshPool>,
    /// The run in progress, if any. Only one runs at a time.
    pub runs: Arc<RunManager>,
    /// The user asked to quit while a run was active: close the app when it has stopped.
    pub quit_after_run: Arc<AtomicBool>,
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

        Ok(Self::with(db, Arc::new(KeychainStore)))
    }

    pub fn with(db: Db, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            db,
            secrets,
            ssh: Arc::default(),
            runs: Arc::default(),
            quit_after_run: Arc::default(),
        }
    }
}

/// The runner opens its connections the same way every other part of the app does.
#[async_trait]
impl Connections for AppState {
    async fn open(&self, site: &Site) -> AppResult<Box<dyn SiteConnection>> {
        crate::sites::connect::open(self, site).await
    }
}
