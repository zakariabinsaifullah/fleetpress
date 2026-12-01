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

use crate::ai::gates::SeoField;
use crate::ai::paths::SitePath;
use crate::error::AppResult;
use crate::settings::CorePolicy;
use types::{
    BackupRef, BackupTarget, CacheFlushReport, Capabilities, ConnectionReport, FileContent,
    Inventory, SeoMeta, UpdateResult,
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

    /// A backup file's bytes, to keep a copy on this computer (Phase 10.10).
    async fn download_backup(&self, backup: &BackupRef) -> AppResult<Vec<u8>> {
        let _ = backup;
        Err(not_supported(self.mode(), "download backups"))
    }
    /// Puts a backup file back on the site under its own name, so it can be restored.
    async fn upload_backup(&self, backup: &BackupRef, bytes: &[u8]) -> AppResult<()> {
        let _ = (backup, bytes);
        Err(not_supported(self.mode(), "upload backups"))
    }

    // --- AI features (Phase 8). Paths are checked by `ai::paths` before they get here. ---

    /// Reads a text file inside the WordPress folder (symlinks followed and re-checked).
    async fn read_file(&self, path: &SitePath) -> AppResult<FileContent> {
        let _ = path;
        Err(not_supported(self.mode(), "read files"))
    }
    /// Replaces an existing file, only if it still has the content hashed as `expected_sha256`.
    async fn write_file(
        &self,
        path: &SitePath,
        content: &str,
        expected_sha256: &str,
    ) -> AppResult<()> {
        let _ = (path, content, expected_sha256);
        Err(not_supported(self.mode(), "change files"))
    }
    /// Whether PHP code passes a syntax check on the server. `None` when it cannot be checked here.
    async fn lint_php(&self, code: &str) -> AppResult<Option<bool>> {
        let _ = code;
        Ok(None)
    }
    async fn seo_read(&self, post_id: u64) -> AppResult<SeoMeta> {
        let _ = post_id;
        Err(not_supported(self.mode(), "read SEO fields"))
    }
    async fn seo_write(&self, post_id: u64, field: SeoField, value: &str) -> AppResult<SeoMeta> {
        let _ = (post_id, field, value);
        Err(not_supported(self.mode(), "change SEO fields"))
    }
}

fn not_supported(mode: ConnectionMode, feature: &str) -> crate::error::AppError {
    crate::error::AppError::NotSupported {
        mode,
        feature: feature.to_owned(),
    }
}
