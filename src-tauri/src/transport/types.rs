//! Typed results shared by both connection modes. The runner, health checks and UI see
//! only these, never raw command output.

use serde::{Deserialize, Serialize};

use crate::db::backups::BackupKind;

/// What a connection can do. The runner and the UI read only this to decide what to offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// Can back up the database before a core update.
    pub db_backup: bool,
    /// Can disable a plugin or restore a backup while the site shows a fatal error.
    pub rescue: bool,
    /// Can put an older WordPress version back.
    pub core_rollback: bool,
    /// Can read and write site files (used by the AI features in Phase 8).
    pub file_access: bool,
    /// The site can request its own pages (connector mode's in-request check).
    pub loopback: bool,
    /// The connection can update its own helper on the site.
    pub self_update: bool,
    /// The site accepts a plugin or theme update without a backup, when the user switched
    /// those backups off. Older Connector versions do not, and always get one.
    #[serde(default)]
    pub update_without_backup: bool,
}

/// The result of "Test connection".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionReport {
    pub wp_version: String,
    pub php_version: String,
    /// The address WordPress itself reports.
    pub site_url: String,
    pub multisite: bool,
    /// Free space where backups are kept, in kilobytes.
    pub free_disk_kb: Option<u64>,
    pub capabilities: Capabilities,
    /// The Connector plugin's version; `None` in SSH mode.
    pub connector_version: Option<String>,
}

/// Why an update exists but cannot be installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockedReason {
    /// The new version needs a newer WordPress or PHP than the site has.
    Requirements,
    /// A premium plugin whose update needs a licence.
    Licence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CoreUpdateKind {
    /// A security or maintenance release (6.8.1 → 6.8.3).
    Minor,
    /// A new major version (6.8 → 6.9).
    Major,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreInfo {
    pub version: String,
    /// The newest version on offer, if any.
    pub update_version: Option<String>,
    pub update_kind: Option<CoreUpdateKind>,
    /// The newest security/maintenance release on offer, when a major one is also offered.
    pub minor_update_version: Option<String>,
}

/// A plugin or a theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionInfo {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub update_version: Option<String>,
    pub active: bool,
    pub auto_update: bool,
    pub update_blocked_reason: Option<BlockedReason>,
}

impl ExtensionInfo {
    /// An update that can actually be installed.
    pub fn has_installable_update(&self) -> bool {
        self.update_version.is_some() && self.update_blocked_reason.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub core: CoreInfo,
    pub plugins: Vec<ExtensionInfo>,
    pub themes: Vec<ExtensionInfo>,
    /// How many translation updates are waiting.
    pub translation_updates: u32,
    /// True when the list had to be read with plugins switched off because a plugin was
    /// breaking WordPress. Updates that premium plugins announce themselves may be missing.
    pub partial: bool,
}

impl Inventory {
    /// Updates that can be installed: core, plugins and themes. Blocked ones do not count.
    pub fn updates_count(&self) -> u32 {
        let extensions = self
            .plugins
            .iter()
            .chain(&self.themes)
            .filter(|item| item.has_installable_update())
            .count();
        u32::try_from(extensions).unwrap_or(u32::MAX)
            + u32::from(self.core.update_version.is_some())
    }
}

/// The outcome of one update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
    pub from: Option<String>,
    pub to: Option<String>,
    pub success: bool,
    /// The connection itself put the old version back (connector mode does this in-request).
    pub rolled_back: bool,
    /// Plain language.
    pub message: String,
    /// Raw output for "Show technical details".
    pub detail: Option<String>,
}

/// Something that can be backed up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupTarget {
    Plugin(String),
    Theme(String),
    /// The `wp-content/languages` folder.
    Languages,
    Database,
}

impl BackupTarget {
    pub fn kind(&self) -> BackupKind {
        match self {
            Self::Plugin(_) => BackupKind::Plugin,
            Self::Theme(_) => BackupKind::Theme,
            Self::Languages => BackupKind::Languages,
            Self::Database => BackupKind::Db,
        }
    }

    /// The slug for plugins and themes; empty otherwise.
    pub fn name(&self) -> &str {
        match self {
            Self::Plugin(slug) | Self::Theme(slug) => slug,
            Self::Languages | Self::Database => "",
        }
    }
}

/// A backup that exists on the site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRef {
    pub kind: BackupKind,
    /// Plugin or theme slug; empty for languages and the database.
    pub target: String,
    /// The version that was backed up, when known.
    pub version: Option<String>,
    /// The backup's file name inside the site's FleetPress backups folder.
    pub location: String,
    /// Size in bytes.
    pub size: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheFlushReport {
    /// The caches that were cleared, by name (for example `WordPress object cache`).
    pub flushed: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extension(
        slug: &str,
        update: Option<&str>,
        blocked: Option<BlockedReason>,
    ) -> ExtensionInfo {
        ExtensionInfo {
            slug: slug.to_owned(),
            name: slug.to_owned(),
            version: "1.0".into(),
            update_version: update.map(str::to_owned),
            active: true,
            auto_update: false,
            update_blocked_reason: blocked,
        }
    }

    #[test]
    fn counts_only_updates_that_can_be_installed() {
        let inventory = Inventory {
            core: CoreInfo {
                version: "6.8.3".into(),
                update_version: Some("6.9".into()),
                update_kind: Some(CoreUpdateKind::Major),
                minor_update_version: None,
            },
            plugins: vec![
                extension("akismet", Some("5.7"), None),
                extension(
                    "contact-form-7",
                    Some("6.2"),
                    Some(BlockedReason::Requirements),
                ),
                extension("hello", None, None),
            ],
            themes: vec![extension("twentytwentyfive", Some("1.4"), None)],
            translation_updates: 3,
            partial: false,
        };
        assert_eq!(
            inventory.updates_count(),
            3,
            "core + akismet + theme; the blocked plugin does not count"
        );
    }
}

/// A text file read from a site for the AI features, with a hash of exactly these bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub path: String,
    pub content: String,
    pub sha256: String,
}

/// One post's SEO title and description, as its SEO plugin keeps them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeoMeta {
    pub post_id: u64,
    /// `yoast` or `rankmath`.
    pub plugin: String,
    pub url: String,
    pub post_title: String,
    pub title: String,
    pub description: String,
}

/// The sha256 of some text, in lower-case hex.
pub fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
