//! How FleetPress talks to a site.
//!
//! `SiteConnection` is the core abstraction: the runner, health checks and UI only use
//! this trait. Mode-specific code stays in `ssh/` (Phase 3) and `connector/` (Phase 4).

pub mod connector;
pub mod ssh;
pub mod types;

use std::path::Path;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::settings::CorePolicy;
use types::{
    BackupRef, BackupTarget, CacheFlushReport, Capabilities, ConnectionReport, Inventory,
    UpdateResult,
};

/// The two ways a site can be connected. The user chooses per site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum ConnectionMode {
    /// SSH + WP-CLI.
    Ssh,
    /// The FleetPress Connector plugin.
    Connector,
}

impl ConnectionMode {
    /// The name shown to users.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ssh => "SSH",
            Self::Connector => "plugin",
        }
    }
}

/// A live connection to one site. Every method returns typed results; anything a mode
/// cannot do returns `AppError::NotSupported { mode, feature }`.
#[async_trait]
pub trait SiteConnection: Send + Sync {
    fn mode(&self) -> ConnectionMode;
    fn capabilities(&self) -> Capabilities;

    /// Checks that the site is reachable and is WordPress, and reports its versions.
    async fn test(&self) -> AppResult<ConnectionReport>;
    /// Core, plugins, themes and translations, with the updates on offer.
    async fn inventory(&self) -> AppResult<Inventory>;

    async fn backup(&self, target: &BackupTarget) -> AppResult<BackupRef>;
    async fn restore(&self, backup: &BackupRef) -> AppResult<()>;
    /// The backups that really exist on the site.
    async fn list_backups(&self) -> AppResult<Vec<BackupRef>>;
    async fn delete_backup(&self, backup: &BackupRef) -> AppResult<()>;

    /// Every update takes the backup made just before, so "backup first" cannot be skipped.
    /// A core update takes a database backup.
    async fn update_core(&self, policy: CorePolicy, backup: &BackupRef) -> AppResult<UpdateResult>;
    /// `backup` is `None` only when the user switched plugin and theme backups off and the
    /// connection reports `update_without_backup`.
    async fn update_plugin(
        &self,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult>;
    async fn update_theme(&self, slug: &str, backup: Option<&BackupRef>)
    -> AppResult<UpdateResult>;
    async fn update_translations(&self) -> AppResult<UpdateResult>;
    async fn flush_caches(&self) -> AppResult<CacheFlushReport>;
    async fn install_plugin_zip(&self, zip: &Path, activate: bool) -> AppResult<UpdateResult>;

    /// These three must work while the site shows a fatal error.
    async fn rescue_disable_plugin(&self, slug: &str) -> AppResult<()>;
    async fn rescue_restore(&self, backup: &BackupRef) -> AppResult<()>;
    /// Removes a `.maintenance` file left behind by an update that was cut short.
    async fn clear_maintenance_mode(&self) -> AppResult<()>;
}
