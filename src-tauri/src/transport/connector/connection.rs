//! `SiteConnection` for connector mode: the same operations as SSH mode, done through
//! the plugin's signed REST API.

use std::path::Path;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use super::client::{ConnectorClient, Payload, READ_TIMEOUT, WORK_TIMEOUT};
use super::errors;
use crate::ai::gates::SeoField;
use crate::ai::paths::SitePath;
use crate::db::backups::BackupKind;
use crate::error::{AppError, AppResult, code};
use crate::settings::CorePolicy;
use crate::sites::validate::is_slug;
use crate::transport::types::{
    BackupRef, BackupTarget, BlockedReason, CacheFlushReport, Capabilities, ConnectionReport,
    CoreInfo, CoreUpdateKind, ExtensionInfo, FileContent, Inventory, SeoMeta, UpdateResult,
    sha256_hex,
};
use crate::transport::{ConnectionMode, SiteConnection};

/// A backup or restore works in steps; this many steps is far more than any site needs.
const MAX_STEPS: usize = 2000;
/// How long to keep asking about an operation whose answer was lost.
const OPERATION_WAIT: Duration = Duration::from_secs(600);
const OPERATION_POLL: Duration = Duration::from_secs(3);
/// Premium plugin zips larger than this are refused before sending.
const MAX_ZIP_BYTES: u64 = 200 * 1024 * 1024;

/// What a connector site can do until it has told us otherwise.
pub const BASE_CAPABILITIES: Capabilities = Capabilities {
    db_backup: false,
    rescue: false,
    core_rollback: false,
    file_access: false,
    loopback: false,
    self_update: true,
    update_without_backup: false,
};

// --- What the plugin sends (snake_case JSON with fixed types). ---

#[derive(Debug, Clone, Copy, Deserialize)]
struct WireCapabilities {
    db_backup: bool,
    rescue: bool,
    core_rollback: bool,
    file_access: bool,
    loopback: bool,
    self_update: bool,
    /// Sent by Connector versions that accept `no_backup`; older ones leave it out.
    #[serde(default)]
    update_without_backup: bool,
}

impl From<WireCapabilities> for Capabilities {
    fn from(wire: WireCapabilities) -> Self {
        Self {
            db_backup: wire.db_backup,
            rescue: wire.rescue,
            core_rollback: wire.core_rollback,
            file_access: wire.file_access,
            loopback: wire.loopback,
            self_update: wire.self_update,
            update_without_backup: wire.update_without_backup,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct WireInfo {
    pub connector_version: String,
    wp_version: String,
    php_version: String,
    site_url: String,
    multisite: bool,
    free_disk_kb: Option<u64>,
    capabilities: WireCapabilities,
}

#[derive(Debug, Deserialize)]
struct WireExtension {
    slug: String,
    name: String,
    version: String,
    update_version: Option<String>,
    active: bool,
    auto_update: bool,
    update_blocked_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireCore {
    version: String,
    update_version: Option<String>,
    update_kind: Option<String>,
    minor_update_version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireInventory {
    core: WireCore,
    plugins: Vec<WireExtension>,
    themes: Vec<WireExtension>,
    translation_updates: u32,
}

#[derive(Debug, Deserialize)]
struct WireBackup {
    kind: String,
    target: String,
    version: Option<String>,
    location: String,
    size: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct WireStep {
    done: bool,
    cursor: Option<Value>,
    backup: Option<WireBackup>,
}

#[derive(Debug, Deserialize)]
struct WireUpdate {
    success: bool,
    rolled_back: bool,
    from: Option<String>,
    to: Option<String>,
    message: String,
    detail: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireOperation {
    state: String,
    result: Option<Value>,
}

fn decode<T: for<'de> Deserialize<'de>>(value: Value, what: &str) -> AppResult<T> {
    serde_json::from_value(value)
        .map_err(|error| errors::other(format!("the site sent an unexpected {what}: {error}")))
}

fn extension(wire: WireExtension) -> ExtensionInfo {
    ExtensionInfo {
        slug: wire.slug,
        name: wire.name,
        version: wire.version,
        update_version: wire.update_version,
        active: wire.active,
        auto_update: wire.auto_update,
        update_blocked_reason: match wire.update_blocked_reason.as_deref() {
            Some("requirements") => Some(BlockedReason::Requirements),
            Some("licence") => Some(BlockedReason::Licence),
            _ => None,
        },
    }
}

fn backup_kind(word: &str) -> Option<BackupKind> {
    match word {
        "plugin" => Some(BackupKind::Plugin),
        "theme" => Some(BackupKind::Theme),
        "languages" => Some(BackupKind::Languages),
        "db" => Some(BackupKind::Db),
        _ => None,
    }
}

fn kind_word(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Plugin => "plugin",
        BackupKind::Theme => "theme",
        BackupKind::Languages => "languages",
        BackupKind::Db => "db",
        BackupKind::File => "file",
    }
}

fn backup_ref(wire: WireBackup) -> AppResult<BackupRef> {
    let kind = backup_kind(&wire.kind)
        .ok_or_else(|| errors::other(format!("unknown backup kind: {}", wire.kind)))?;
    Ok(BackupRef {
        kind,
        target: wire.target,
        version: wire.version,
        location: wire.location,
        size: wire.size,
    })
}

fn update_result(wire: WireUpdate) -> UpdateResult {
    UpdateResult {
        from: wire.from,
        to: wire.to,
        success: wire.success,
        rolled_back: wire.rolled_back,
        message: wire.message,
        detail: wire.detail.filter(|detail| !detail.is_empty()),
    }
}

fn require_slug(slug: &str) -> AppResult<()> {
    if is_slug(slug) {
        Ok(())
    } else {
        Err(AppError::Internal(format!("invalid slug: {slug:?}")))
    }
}

pub struct ConnectorConnection {
    client: ConnectorClient,
    capabilities: Capabilities,
}

impl ConnectorConnection {
    /// `capabilities` is what the site reported at its last successful test.
    pub fn new(client: ConnectorClient, capabilities: Capabilities) -> Self {
        Self {
            client,
            capabilities,
        }
    }

    /// Asks the site about itself.
    pub async fn info(&self) -> AppResult<WireInfo> {
        decode(
            self.client.get("/info", &[]).await?,
            "description of itself",
        )
    }

    /// Asks what became of an operation, until it is no longer running.
    pub(super) async fn wait_for_operation(&self, id: &str, lost: AppError) -> AppResult<Value> {
        let deadline = tokio::time::Instant::now() + OPERATION_WAIT;
        loop {
            tokio::time::sleep(OPERATION_POLL).await;
            match self.client.get(&format!("/operation/{id}"), &[]).await {
                Ok(value) => {
                    let operation: WireOperation = decode(value, "operation record")?;
                    if operation.state != "running" {
                        return finished_operation(operation.result);
                    }
                }
                // The site has no record of it: the request never arrived, so nothing was done.
                Err(error) if error.code() == code::CONNECTOR_ERROR => return Err(lost),
                // The site is still not answering. Keep asking until the deadline.
                Err(error) if errors::answer_may_be_lost(&error) => {}
                Err(error) => return Err(error),
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(lost);
            }
        }
    }

    /// Sends a changing request under a fresh operation ID. If the answer is lost on the
    /// way, asks the site what happened instead of sending the request again.
    async fn operate(
        &self,
        route: &str,
        query: &[(&str, &str)],
        payload: Option<Value>,
        bytes: Option<&[u8]>,
    ) -> AppResult<Value> {
        let id = uuid::Uuid::now_v7().to_string();
        let sent = match (payload, bytes) {
            (_, Some(bytes)) => {
                let mut with_id: Vec<(&str, &str)> = query.to_vec();
                with_id.push(("operation_id", &id));
                self.client
                    .send(
                        Method::POST,
                        route,
                        &with_id,
                        Payload::Bytes(bytes),
                        WORK_TIMEOUT,
                    )
                    .await
            }
            (payload, None) => {
                let mut body = payload.unwrap_or_else(|| json!({}));
                body["operation_id"] = json!(id);
                self.client.post(route, &body, WORK_TIMEOUT).await
            }
        };
        match sent {
            Err(error) if errors::answer_may_be_lost(&error) => {
                self.wait_for_operation(&id, error).await
            }
            other => other,
        }
    }

    /// Runs a stepwise backup or restore to the end.
    async fn run_steps(&self, route: &str, mut body: Value) -> AppResult<WireStep> {
        for _ in 0..MAX_STEPS {
            let step: WireStep = decode(
                self.client.post(route, &body, WORK_TIMEOUT).await?,
                "progress report",
            )?;
            if step.done {
                return Ok(step);
            }
            body["cursor"] = step.cursor.unwrap_or(Value::Null);
        }
        Err(errors::other(format!(
            "{route} did not finish after {MAX_STEPS} steps"
        )))
    }

    async fn update_extension(
        &self,
        route: &str,
        kind: BackupKind,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult> {
        require_slug(slug)?;
        if let Some(backup) = backup
            && (backup.kind != kind || backup.target != slug)
        {
            return Err(AppError::Internal(format!(
                "the backup given for {slug} is for something else"
            )));
        }
        let value = self
            .operate(
                route,
                &[],
                Some(match backup {
                    Some(backup) => json!({ "slug": slug, "backup_id": backup.location }),
                    // Asked for explicitly: a backup missing by mistake is still refused.
                    None => json!({ "slug": slug, "no_backup": true }),
                }),
                None,
            )
            .await?;
        Ok(update_result(decode(value, "update result")?))
    }

    /// Asks the must-use rescue helper to do something. It answers even when a plugin has
    /// broken the site. If it is not installed, the answer is whatever the broken site says.
    async fn rescue(&self, body: Value, feature: &str) -> AppResult<()> {
        match self.client.rescue(&body).await {
            Ok(value) if value.get("ok").and_then(Value::as_bool) == Some(true) => Ok(()),
            // An answer that is not the helper's: the helper is not there.
            Ok(_) => Err(self.rescue_missing(feature)),
            Err(error)
                if matches!(
                    error.code(),
                    code::SITE_BROKEN | code::CONNECTOR_BLOCKED | code::CONNECTOR_NOT_INSTALLED
                ) =>
            {
                Err(self.rescue_missing(feature))
            }
            Err(error) => Err(error),
        }
    }

    fn rescue_missing(&self, feature: &str) -> AppError {
        AppError::NotSupported {
            mode: ConnectionMode::Connector,
            feature: feature.to_owned(),
        }
    }
}

/// Turns a stored operation result into a value or the error it recorded.
fn finished_operation(result: Option<Value>) -> AppResult<Value> {
    let result = result.unwrap_or(Value::Null);
    match result.get("error").and_then(Value::as_str) {
        Some(wp_code) => {
            let message = result
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let detail = result.get("detail").and_then(Value::as_str);
            Err(errors::from_code(wp_code, message, detail, None))
        }
        None => Ok(result),
    }
}

#[async_trait]
impl SiteConnection for ConnectorConnection {
    fn mode(&self) -> ConnectionMode {
        ConnectionMode::Connector
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    async fn test(&self) -> AppResult<ConnectionReport> {
        let info = self.info().await?;
        if !super::pair::version_at_least(
            &info.connector_version,
            super::pair::MIN_CONNECTOR_VERSION,
        ) {
            return Err(errors::too_old(
                &info.connector_version,
                super::pair::MIN_CONNECTOR_VERSION,
            ));
        }
        Ok(ConnectionReport {
            wp_version: info.wp_version,
            php_version: info.php_version,
            site_url: info.site_url,
            multisite: info.multisite,
            free_disk_kb: info.free_disk_kb,
            capabilities: info.capabilities.into(),
            connector_version: Some(info.connector_version),
        })
    }

    async fn inventory(&self) -> AppResult<Inventory> {
        let wire: WireInventory = decode(
            self.client.get("/updates", &[("refresh", "1")]).await?,
            "list of updates",
        )?;
        Ok(Inventory {
            core: CoreInfo {
                version: wire.core.version,
                update_version: wire.core.update_version,
                update_kind: match wire.core.update_kind.as_deref() {
                    Some("major") => Some(CoreUpdateKind::Major),
                    Some("minor") => Some(CoreUpdateKind::Minor),
                    _ => None,
                },
                minor_update_version: wire.core.minor_update_version,
            },
            plugins: wire.plugins.into_iter().map(extension).collect(),
            themes: wire.themes.into_iter().map(extension).collect(),
            translation_updates: wire.translation_updates,
            // The plugin runs inside WordPress, so everything is always loaded.
            partial: false,
        })
    }

    async fn backup(&self, target: &BackupTarget) -> AppResult<BackupRef> {
        if matches!(target, BackupTarget::Plugin(_) | BackupTarget::Theme(_)) {
            require_slug(target.name())?;
        }
        let step = self
            .run_steps(
                "/backup",
                json!({ "kind": kind_word(target.kind()), "slug": target.name() }),
            )
            .await?;
        backup_ref(step.backup.ok_or_else(|| {
            errors::backup_failed("the site did not describe the backup it made".into())
        })?)
    }

    async fn restore(&self, backup: &BackupRef) -> AppResult<()> {
        self.run_steps("/restore", json!({ "backup_id": backup.location }))
            .await
            .map(|_| ())
    }

    async fn list_backups(&self) -> AppResult<Vec<BackupRef>> {
        #[derive(Deserialize)]
        struct Listing {
            backups: Vec<WireBackup>,
        }
        let listing: Listing = decode(self.client.get("/backups", &[]).await?, "list of backups")?;
        listing.backups.into_iter().map(backup_ref).collect()
    }

    async fn delete_backup(&self, backup: &BackupRef) -> AppResult<()> {
        self.client
            .post(
                "/backup/delete",
                &json!({ "backup_id": backup.location }),
                READ_TIMEOUT,
            )
            .await
            .map(|_| ())
    }

    async fn update_core(&self, policy: CorePolicy, backup: &BackupRef) -> AppResult<UpdateResult> {
        if backup.kind != BackupKind::Db {
            return Err(AppError::Internal(
                "a WordPress update needs a database backup".into(),
            ));
        }
        let policy = match policy {
            CorePolicy::None => {
                return Ok(UpdateResult {
                    from: None,
                    to: None,
                    success: true,
                    rolled_back: false,
                    message: "WordPress updates are switched off in Settings.".into(),
                    detail: None,
                });
            }
            CorePolicy::Minor => "minor",
            CorePolicy::Major => "major",
        };
        let value = self
            .operate(
                "/update/core",
                &[],
                Some(json!({ "policy": policy, "backup_id": backup.location })),
                None,
            )
            .await?;
        let result = update_result(decode(value, "update result")?);
        if result.success && result.from != result.to {
            // A separate request, so that it runs the new WordPress code.
            self.client
                .post("/update/core/database", &json!({}), WORK_TIMEOUT)
                .await?;
        }
        Ok(result)
    }

    async fn update_plugin(
        &self,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult> {
        self.update_extension("/update/plugin", BackupKind::Plugin, slug, backup)
            .await
    }

    async fn update_theme(
        &self,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult> {
        self.update_extension("/update/theme", BackupKind::Theme, slug, backup)
            .await
    }

    async fn update_translations(&self) -> AppResult<UpdateResult> {
        let value = self
            .operate("/update/translations", &[], None, None)
            .await?;
        Ok(update_result(decode(value, "update result")?))
    }

    async fn flush_caches(&self) -> AppResult<CacheFlushReport> {
        decode(
            self.client
                .post("/cache/flush", &json!({}), READ_TIMEOUT)
                .await?,
            "cache report",
        )
    }

    async fn install_plugin_zip(&self, zip: &Path, activate: bool) -> AppResult<UpdateResult> {
        if tokio::fs::metadata(zip).await?.len() > MAX_ZIP_BYTES {
            return Err(errors::upload_too_large());
        }
        let bytes = tokio::fs::read(zip).await?;
        let query = [("activate", if activate { "1" } else { "0" })];
        let value = self
            .operate("/plugin/install", &query, None, Some(&bytes))
            .await?;
        Ok(update_result(decode(value, "install result")?))
    }

    async fn rescue_disable_plugin(&self, slug: &str) -> AppResult<()> {
        require_slug(slug)?;
        self.rescue(
            json!({ "action": "disable_plugin", "slug": slug }),
            "Switching off a plugin while the site is down",
        )
        .await
    }

    async fn rescue_restore(&self, backup: &BackupRef) -> AppResult<()> {
        self.rescue(
            json!({ "action": "restore", "backup_id": backup.location }),
            "Restoring a backup while the site is down",
        )
        .await
    }

    async fn clear_maintenance_mode(&self) -> AppResult<()> {
        match self
            .client
            .post("/maintenance/clear", &json!({}), READ_TIMEOUT)
            .await
        {
            Ok(_) => Ok(()),
            // While WordPress shows its maintenance page, nothing reaches the plugin.
            // WordPress drops that page by itself ten minutes after the update began.
            Err(error) if error.code() == code::SITE_IN_MAINTENANCE => {
                Err(AppError::NotSupported {
                    mode: ConnectionMode::Connector,
                    feature: "Clearing maintenance mode".into(),
                })
            }
            Err(error) => Err(error),
        }
    }

    async fn download_backup(&self, backup: &BackupRef) -> AppResult<Vec<u8>> {
        let answer = self
            .client
            .get(
                "/backup/download",
                &[("backup_id", backup.location.as_str())],
            )
            .await?;
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD
            .decode(answer["content"].as_str().unwrap_or_default())
            .map_err(|error| errors::other(format!("the backup could not be read: {error}")))
    }

    async fn upload_backup(&self, backup: &BackupRef, bytes: &[u8]) -> AppResult<()> {
        self.client
            .send(
                reqwest::Method::POST,
                "/backup/upload",
                &[("backup_id", backup.location.as_str())],
                Payload::Bytes(bytes),
                WORK_TIMEOUT,
            )
            .await?;
        Ok(())
    }

    async fn read_file(&self, path: &SitePath) -> AppResult<FileContent> {
        let file: FileContent = decode(
            self.client
                .get("/files/read", &[("path", path.as_str())])
                .await?,
            "file",
        )?;
        // Never trust the site's hash: compute it from what arrived.
        Ok(FileContent {
            sha256: sha256_hex(&file.content),
            ..file
        })
    }

    async fn write_file(
        &self,
        path: &SitePath,
        content: &str,
        expected_sha256: &str,
    ) -> AppResult<()> {
        let body = json!({ "path": path.as_str(), "content": content, "expected_sha256": expected_sha256 });
        match self.client.post("/files/write", &body, READ_TIMEOUT).await {
            Ok(_) => Ok(()),
            // The site is down (say, a change to a PHP file broke it): the rescue helper
            // still runs and can put the file back.
            Err(error)
                if matches!(
                    error.code(),
                    code::SITE_BROKEN
                        | code::CONNECTOR_BLOCKED
                        | code::CONNECTOR_NOT_INSTALLED
                        | code::CONNECTOR_ERROR
                ) =>
            {
                let mut rescue = body;
                rescue["action"] = json!("write_file");
                self.rescue(rescue, "Putting a file back while the site is down")
                    .await
                    .map_err(|_| error)
            }
            Err(error) => Err(error),
        }
    }

    async fn seo_read(&self, post_id: u64) -> AppResult<SeoMeta> {
        let id = post_id.to_string();
        let wire: WireSeo = decode(
            self.client.get("/seo/meta", &[("post_id", &id)]).await?,
            "SEO fields",
        )?;
        Ok(wire.into())
    }

    async fn seo_write(&self, post_id: u64, field: SeoField, value: &str) -> AppResult<SeoMeta> {
        let field = match field {
            SeoField::Title => "title",
            SeoField::Description => "description",
        };
        let wire: WireSeo = decode(
            self.client
                .post(
                    "/seo/meta",
                    &json!({ "post_id": post_id, "field": field, "value": value }),
                    READ_TIMEOUT,
                )
                .await?,
            "SEO fields",
        )?;
        Ok(wire.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_plugins_inventory_shape() {
        let wire: WireInventory = serde_json::from_value(json!({
            "core": { "version": "6.8.3", "update_version": "7.1", "update_kind": "major", "minor_update_version": null },
            "plugins": [
                { "slug": "akismet", "name": "Akismet", "version": "5.5", "update_version": "5.7.2", "active": false, "auto_update": false, "update_blocked_reason": null },
                { "slug": "contact-form-7", "name": "Contact Form 7", "version": "5.9.8", "update_version": "6.2.6", "active": true, "auto_update": true, "update_blocked_reason": "requirements" },
                { "slug": "pro", "name": "Pro", "version": "1.0", "update_version": "2.0", "active": true, "auto_update": false, "update_blocked_reason": "licence" }
            ],
            "themes": [],
            "translation_updates": 3,
            "partial": false
        }))
        .expect("inventory");
        let plugins: Vec<ExtensionInfo> = wire.plugins.into_iter().map(extension).collect();
        assert!(plugins[0].has_installable_update());
        assert_eq!(
            plugins[1].update_blocked_reason,
            Some(BlockedReason::Requirements)
        );
        assert_eq!(
            plugins[2].update_blocked_reason,
            Some(BlockedReason::Licence)
        );
        assert_eq!(
            (wire.core.update_kind.as_deref(), wire.translation_updates),
            (Some("major"), 3)
        );
    }

    #[test]
    fn a_finished_operation_gives_its_result_or_its_recorded_error() {
        let done = finished_operation(Some(
            json!({ "success": true, "rolled_back": false, "from": "1.0", "to": "2.0", "message": "Updated.", "detail": "" }),
        ));
        let result = update_result(serde_json::from_value(done.expect("value")).expect("update"));
        assert!(
            result.success && result.detail.is_none(),
            "an empty detail becomes none"
        );

        let failed = finished_operation(Some(
            json!({ "error": "fleetpress_filesystem_credentials_required", "message": "FTP", "status": 409, "detail": "" }),
        ));
        assert_eq!(
            failed.expect_err("error").code(),
            "filesystem_credentials_required"
        );
        let interrupted = finished_operation(Some(
            json!({ "error": "fleetpress_interrupted", "message": "Interrupted", "status": 500, "detail": "Maximum execution time" }),
        ));
        let error = interrupted.expect_err("error");
        assert_eq!(error.code(), "connector_error");
        assert!(
            error
                .payload()
                .detail
                .unwrap_or_default()
                .contains("Maximum execution time")
        );
    }

    #[test]
    fn maps_backup_kinds_both_ways() {
        for kind in [
            BackupKind::Plugin,
            BackupKind::Theme,
            BackupKind::Languages,
            BackupKind::Db,
        ] {
            assert_eq!(backup_kind(kind_word(kind)), Some(kind));
        }
        assert_eq!(backup_kind("file"), None);
        let wire = WireBackup {
            kind: "virus".into(),
            target: String::new(),
            version: None,
            location: "x".into(),
            size: None,
        };
        assert!(backup_ref(wire).is_err());
    }
}

/// The plugin's SEO answer (snake_case, as PHP writes it).
#[derive(Debug, Deserialize)]
struct WireSeo {
    post_id: u64,
    plugin: String,
    url: String,
    post_title: String,
    title: String,
    description: String,
}

impl From<WireSeo> for SeoMeta {
    fn from(wire: WireSeo) -> Self {
        Self {
            post_id: wire.post_id,
            plugin: wire.plugin,
            url: wire.url,
            post_title: wire.post_title,
            title: wire.title,
            description: wire.description,
        }
    }
}
