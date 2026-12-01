//! The steps for one site.

use serde_json::{Value, json};

use super::messages::key;
use super::{Change, ChangeKind, Line, Outcome, RunOptions, Runner};
use crate::db::backups::{self, BackupKind, BackupStatus, NewBackup};
use crate::db::run_logs::LogLevel;
use crate::db::runs::{self, RunStatus, SiteResult};
use crate::db::sites::{ConnectionStatus, Site};
use crate::db::{self};
use crate::error::{AppError, AppResult, code};
use crate::health::{HealthReport, Level};
use crate::settings::{CorePolicy, Settings};
use crate::sites::connect::beyond_retention;
use crate::transport::SiteConnection;
use crate::transport::types::{
    BackupRef, BackupTarget, BlockedReason, ExtensionInfo, Inventory, UpdateResult,
};

/// What the runner sets on a site that it had to leave not loading.
pub const ATTENTION_BROKEN: &str = "broken";

pub(super) struct SiteRun<'a> {
    runner: &'a Runner,
    run_id: &'a str,
    site: Site,
    options: RunOptions,
    policy: CorePolicy,
    keep_backups: u32,
    /// Back up plugins, themes and translations before updating them (Settings).
    backup_updates: bool,
    pub changes: Vec<Change>,
    /// A short reason shown with a skipped or failed site.
    pub error: Option<String>,
    /// The site was left not loading. Nothing more is changed on it.
    broken: bool,
    /// The user pressed Stop while this site was being worked on.
    stopped: bool,
    /// The home page was already failing before the run, so a failing check afterwards
    /// says nothing about an update.
    was_unhealthy: bool,
}

/// What kind of extension is being updated.
#[derive(Clone, Copy)]
enum Extension {
    Plugin,
    Theme,
}

impl Extension {
    fn kind(self) -> ChangeKind {
        match self {
            Self::Plugin => ChangeKind::Plugin,
            Self::Theme => ChangeKind::Theme,
        }
    }

    fn step(self) -> &'static str {
        match self {
            Self::Plugin => "plugins",
            Self::Theme => "themes",
        }
    }

    fn target(self, slug: &str) -> BackupTarget {
        match self {
            Self::Plugin => BackupTarget::Plugin(slug.to_owned()),
            Self::Theme => BackupTarget::Theme(slug.to_owned()),
        }
    }
}

fn detail_of(error: &AppError) -> Option<String> {
    let payload = error.payload();
    Some(
        payload
            .detail
            .map(|detail| format!("{}\n{detail}", payload.message))
            .unwrap_or(payload.message),
    )
}

impl<'a> SiteRun<'a> {
    pub fn new(
        runner: &'a Runner,
        run_id: &'a str,
        site: Site,
        options: RunOptions,
        settings: &Settings,
    ) -> Self {
        Self {
            runner,
            run_id,
            site,
            options,
            policy: settings.core_update_policy,
            keep_backups: settings.backup_retention,
            backup_updates: settings.backup_before_updates,
            changes: Vec::new(),
            error: None,
            broken: false,
            stopped: false,
            was_unhealthy: false,
        }
    }

    async fn log(
        &self,
        level: LogLevel,
        step: &str,
        key: &'static str,
        params: Value,
    ) -> AppResult<()> {
        self.runner
            .write(
                self.run_id,
                Some(&self.site.id),
                Line {
                    level,
                    step,
                    key,
                    params,
                    detail: None,
                },
            )
            .await
    }

    async fn log_detail(
        &self,
        level: LogLevel,
        step: &str,
        key: &'static str,
        params: Value,
        detail: Option<String>,
    ) -> AppResult<()> {
        self.runner
            .write(
                self.run_id,
                Some(&self.site.id),
                Line {
                    level,
                    step,
                    key,
                    params,
                    detail,
                },
            )
            .await
    }

    /// Records which step the site is on, for the progress bar.
    async fn step(&self, step: &str) -> AppResult<()> {
        runs::set_site_step(&self.runner.db, self.run_id, &self.site.id, step).await?;
        self.runner
            .events
            .site(&runs::site(&self.runner.db, self.run_id, &self.site.id).await?);
        Ok(())
    }

    /// Whether to stop before starting the next thing. Logged once.
    async fn should_stop(&mut self, step: &str) -> AppResult<bool> {
        if !self.stopped && self.runner.stop_requested() {
            self.stopped = true;
            self.log(LogLevel::Warning, step, key::STOPPING, json!({}))
                .await?;
        }
        Ok(self.stopped)
    }

    fn change(
        &mut self,
        kind: ChangeKind,
        item: Option<&ExtensionInfo>,
        outcome: Outcome,
        reason: Option<&str>,
        backup: Option<&BackupRef>,
    ) {
        self.changes.push(Change {
            kind,
            slug: item.map(|item| item.slug.clone()).unwrap_or_default(),
            name: item.map(|item| item.name.clone()).unwrap_or_default(),
            from: item.map(|item| item.version.clone()),
            to: item.and_then(|item| item.update_version.clone()),
            outcome,
            reason: reason.map(str::to_owned),
            backup: backup.map(|backup| backup.location.clone()),
        });
    }

    /// Every backup is written to the `backups` table before the change it protects.
    async fn record_backup(&self, backup: &BackupRef) -> AppResult<String> {
        let row = backups::insert(
            &self.runner.db,
            &NewBackup {
                site_id: self.site.id.clone(),
                run_id: Some(self.run_id.to_owned()),
                kind: backup.kind,
                target: backup.target.clone(),
                version: backup.version.clone(),
                location: backup.location.clone(),
                size: backup.size,
                meta: None,
            },
        )
        .await?;
        Ok(row.id)
    }

    /// The whole of §1.3 for this site. Returns the site's final status.
    pub async fn steps(&mut self) -> AppResult<RunStatus> {
        let db = &self.runner.db;
        let site_id = self.site.id.clone();

        // --- connect ---------------------------------------------------------------
        self.step("connect").await?;
        self.log(LogLevel::Info, "connect", key::CONNECTING, json!({}))
            .await?;
        let connection = match self.runner.connections.open(&self.site).await {
            Ok(connection) => connection,
            Err(error) => return self.connect_failed(error).await,
        };
        let report = match connection.test().await {
            Ok(report) => report,
            Err(error) => return self.connect_failed(error).await,
        };
        if report.multisite {
            db::sites::set_connection_status(db, &site_id, ConnectionStatus::Error).await?;
            self.log(LogLevel::Warning, "connect", key::MULTISITE, json!({}))
                .await?;
            self.error = Some(code::MULTISITE_NOT_SUPPORTED.to_owned());
            return Ok(RunStatus::Skipped);
        }
        let capabilities = serde_json::to_value(report.capabilities).unwrap_or_else(|_| json!({}));
        db::sites::record_connected(
            db,
            &site_id,
            &report.wp_version,
            &report.php_version,
            &capabilities,
        )
        .await?;
        self.log(
            LogLevel::Success,
            "connect",
            key::CONNECTED,
            json!({ "wp": report.wp_version, "php": report.php_version }),
        )
        .await?;

        // --- health before ---------------------------------------------------------
        self.step("health_before").await?;
        self.log(
            LogLevel::Info,
            "health_before",
            key::HEALTH_BEFORE,
            json!({}),
        )
        .await?;
        let before = self.runner.health.full(&self.site).await;
        let before_json = serde_json::to_value(&before).unwrap_or(Value::Null);
        runs::set_site_result(
            db,
            self.run_id,
            &site_id,
            SiteResult::BeforeHealth(&before_json),
        )
        .await?;
        self.was_unhealthy = before.level == Level::Fail;
        if !self.was_unhealthy {
            self.log(
                LogLevel::Success,
                "health_before",
                key::HEALTH_BEFORE_OK,
                json!({}),
            )
            .await?;
        } else if self.options.check_only {
            self.log(
                LogLevel::Error,
                "health_before",
                key::HEALTH_AFTER_FAIL,
                json!({}),
            )
            .await?;
        } else if self.options.update_anyway {
            self.log(
                LogLevel::Warning,
                "health_before",
                key::HEALTH_BEFORE_FAIL_CONTINUE,
                json!({}),
            )
            .await?;
        } else {
            // Never pile an update on top of a site that is already broken.
            db::sites::record_health(db, &site_id, &before_json).await?;
            self.log(
                LogLevel::Warning,
                "health_before",
                key::HEALTH_BEFORE_FAIL,
                json!({}),
            )
            .await?;
            self.error = Some("unhealthy_before".to_owned());
            return Ok(RunStatus::Skipped);
        }

        // --- inventory -------------------------------------------------------------
        self.step("inventory").await?;
        self.log(LogLevel::Info, "inventory", key::INVENTORY, json!({}))
            .await?;
        let inventory = match connection.inventory().await {
            Ok(inventory) => inventory,
            Err(error) => {
                self.log_detail(
                    LogLevel::Error,
                    "inventory",
                    key::INVENTORY_FAILED,
                    json!({}),
                    detail_of(&error),
                )
                .await?;
                self.error = Some(error.code().to_owned());
                return Ok(RunStatus::Failed);
            }
        };
        self.store_inventory(&inventory).await?;
        if inventory.partial {
            self.log(
                LogLevel::Warning,
                "inventory",
                key::INVENTORY_PARTIAL,
                json!({}),
            )
            .await?;
        }
        let waiting = inventory.updates_count();
        if waiting == 0 {
            self.log(LogLevel::Info, "inventory", key::INVENTORY_NONE, json!({}))
                .await?;
        } else {
            self.log(
                LogLevel::Info,
                "inventory",
                key::INVENTORY_FOUND,
                json!({ "count": waiting }),
            )
            .await?;
        }

        if self.options.check_only {
            db::sites::record_health(db, &site_id, &before_json).await?;
            if !self.was_unhealthy {
                db::sites::set_needs_attention(db, &site_id, None).await?;
            }
            self.log(LogLevel::Info, "inventory", key::CHECK_ONLY_DONE, json!({}))
                .await?;
            return Ok(if self.was_unhealthy {
                RunStatus::Failed
            } else {
                RunStatus::Succeeded
            });
        }

        // --- updates ---------------------------------------------------------------
        self.update_core(connection.as_ref(), &inventory).await?;
        self.update_extensions(connection.as_ref(), Extension::Plugin, &inventory.plugins)
            .await?;
        if self.options.include_themes {
            self.update_extensions(connection.as_ref(), Extension::Theme, &inventory.themes)
                .await?;
        }
        if self.options.include_translations && inventory.translation_updates > 0 {
            self.update_translations(connection.as_ref()).await?;
        }

        // --- cache -----------------------------------------------------------------
        let changed = self
            .changes
            .iter()
            .any(|change| change.outcome == Outcome::Updated);
        if changed && !self.broken {
            self.step("cache").await?;
            // Clearing caches is a courtesy; a failure here is not worth reporting.
            if connection.flush_caches().await.is_ok() {
                self.log(LogLevel::Info, "cache", key::CACHE_FLUSHED, json!({}))
                    .await?;
            }
        }

        // --- health after ----------------------------------------------------------
        self.step("health_after").await?;
        self.log(LogLevel::Info, "health_after", key::HEALTH_AFTER, json!({}))
            .await?;
        let after = self
            .runner
            .health
            .full(&self.site)
            .await
            .compared_with(&before);
        let after_json = serde_json::to_value(&after).unwrap_or(Value::Null);
        runs::set_site_result(
            db,
            self.run_id,
            &site_id,
            SiteResult::AfterHealth(&after_json),
        )
        .await?;
        db::sites::record_health(db, &site_id, &after_json).await?;
        match after.level {
            Level::Ok => {
                self.log(
                    LogLevel::Success,
                    "health_after",
                    key::HEALTH_AFTER_OK,
                    json!({}),
                )
                .await?
            }
            Level::Warn => {
                self.log(
                    LogLevel::Warning,
                    "health_after",
                    key::HEALTH_AFTER_WARN,
                    json!({}),
                )
                .await?
            }
            Level::Fail => {
                self.log(
                    LogLevel::Error,
                    "health_after",
                    key::HEALTH_AFTER_FAIL,
                    json!({}),
                )
                .await?
            }
        }
        let failing = self.broken || after.level == Level::Fail;
        db::sites::set_needs_attention(db, &site_id, failing.then_some(ATTENTION_BROKEN)).await?;

        // --- tidy up ---------------------------------------------------------------
        // What is installed has changed: read it again so the app shows the truth.
        if let Ok(now) = connection.inventory().await {
            self.store_inventory(&now).await?;
        }
        self.apply_retention(connection.as_ref()).await;

        let had_trouble = self
            .changes
            .iter()
            .any(|change| matches!(change.outcome, Outcome::Failed | Outcome::RolledBack));
        // A site left failing is reported as failing even when Stop was pressed: that is
        // what the user must act on.
        Ok(if failing {
            RunStatus::Failed
        } else if self.stopped {
            RunStatus::Stopped
        } else if had_trouble {
            RunStatus::Partial
        } else {
            RunStatus::Succeeded
        })
    }

    async fn connect_failed(&mut self, error: AppError) -> AppResult<RunStatus> {
        let db = &self.runner.db;
        // Plugin mode cannot reach a site that is down. Look at the site itself, so the
        // user is told "the site is showing a problem" rather than "could not connect".
        let health = self.runner.health.full(&self.site).await;
        let stored = serde_json::to_value(&health).unwrap_or(Value::Null);
        runs::set_site_result(
            db,
            self.run_id,
            &self.site.id,
            SiteResult::BeforeHealth(&stored),
        )
        .await?;
        db::sites::record_health(db, &self.site.id, &stored).await?;
        if health.level == Level::Fail && !self.options.check_only {
            self.log_detail(
                LogLevel::Warning,
                "health_before",
                key::HEALTH_BEFORE_FAIL,
                json!({}),
                detail_of(&error),
            )
            .await?;
            self.error = Some("unhealthy_before".to_owned());
            return Ok(RunStatus::Skipped);
        }
        // A site that was never set up stays "not connected yet" rather than "problem".
        let never_set_up = matches!(
            error.code(),
            code::SSH_NOT_CONFIGURED | code::CONNECTOR_NOT_PAIRED
        );
        if !never_set_up {
            db::sites::set_connection_status(db, &self.site.id, ConnectionStatus::Error).await?;
        }
        self.log_detail(
            LogLevel::Error,
            "connect",
            key::CONNECT_FAILED,
            json!({}),
            detail_of(&error),
        )
        .await?;
        self.error = Some(error.code().to_owned());
        Ok(RunStatus::Failed)
    }

    async fn store_inventory(&self, inventory: &Inventory) -> AppResult<()> {
        let stored = serde_json::to_value(inventory)
            .map_err(|error| AppError::Internal(error.to_string()))?;
        db::sites::record_inventory(
            &self.runner.db,
            &self.site.id,
            &stored,
            inventory.updates_count(),
            &inventory.core.version,
        )
        .await
    }

    /// Looks at the home page after a change. If WordPress is still showing its
    /// maintenance page, waits for it, tries to clear it, and looks again.
    async fn check_after_change(
        &self,
        connection: &dyn SiteConnection,
        step: &str,
    ) -> AppResult<HealthReport> {
        let timing = self.runner.timing;
        let mut report = self.runner.health.quick(&self.site).await;
        if !report.in_maintenance() {
            return Ok(report);
        }
        self.log(LogLevel::Info, step, key::MAINTENANCE_WAIT, json!({}))
            .await?;
        let mut waited = std::time::Duration::ZERO;
        let mut tried_clearing = false;
        while report.in_maintenance() {
            if waited >= timing.maintenance_patience && !tried_clearing {
                tried_clearing = true;
                // SSH can delete the file. Plugin mode cannot (no plugin code runs while
                // the page shows), so there the runner waits out WordPress's own ten minutes.
                if connection.clear_maintenance_mode().await.is_ok() {
                    self.log(LogLevel::Info, step, key::MAINTENANCE_CLEARED, json!({}))
                        .await?;
                }
            } else if waited >= timing.maintenance_limit {
                break;
            } else {
                tokio::time::sleep(timing.maintenance_poll).await;
                waited += timing
                    .maintenance_poll
                    .max(std::time::Duration::from_millis(1));
            }
            report = self.runner.health.quick(&self.site).await;
        }
        Ok(report)
    }

    /// Whether a check right after a change shows that the change broke the site.
    fn broke_the_site(&self, check: &HealthReport) -> bool {
        check.level == Level::Fail && !self.was_unhealthy
    }

    // ------------------------------------------------------------------------ core

    async fn update_core(
        &mut self,
        connection: &dyn SiteConnection,
        inventory: &Inventory,
    ) -> AppResult<()> {
        use crate::transport::types::CoreUpdateKind;
        let core = &inventory.core;
        // Which version the policy allows: any, or only the newest security/maintenance release.
        let target = match self.policy {
            CorePolicy::None => None,
            CorePolicy::Major => core.update_version.clone(),
            CorePolicy::Minor => match core.update_kind {
                Some(CoreUpdateKind::Minor) => core.update_version.clone(),
                _ => core.minor_update_version.clone(),
            },
        };
        let Some(to) = target.filter(|_| self.options.include_core) else {
            return Ok(());
        };
        if self.should_stop("core").await? {
            return Ok(());
        }
        let names = json!({ "from": core.version, "to": to });
        let push = |run: &mut Self, outcome, reason: Option<&str>, backup: Option<&BackupRef>| {
            run.changes.push(Change {
                kind: ChangeKind::Core,
                slug: String::new(),
                name: "WordPress".to_owned(),
                from: Some(core.version.clone()),
                to: Some(to.clone()),
                outcome,
                reason: reason.map(str::to_owned),
                backup: backup.map(|backup| backup.location.clone()),
            });
        };

        // A WordPress update never runs without a database backup.
        self.step("backup_db").await?;
        if !connection.capabilities().db_backup {
            self.log(
                LogLevel::Warning,
                "backup_db",
                key::CORE_BACKUP_UNAVAILABLE,
                json!({}),
            )
            .await?;
            push(self, Outcome::Skipped, Some("no_db_backup"), None);
            return Ok(());
        }
        self.log(LogLevel::Info, "backup_db", key::CORE_BACKUP, json!({}))
            .await?;
        let backup = match connection.backup(&BackupTarget::Database).await {
            Ok(backup) => backup,
            Err(error) => {
                self.log_detail(
                    LogLevel::Warning,
                    "backup_db",
                    key::CORE_BACKUP_FAILED,
                    json!({}),
                    detail_of(&error),
                )
                .await?;
                push(self, Outcome::Skipped, Some("backup_failed"), None);
                return Ok(());
            }
        };
        self.record_backup(&backup).await?;

        self.step("core").await?;
        self.log(LogLevel::Info, "core", key::CORE_UPDATING, names.clone())
            .await?;
        let mut already_current = false;
        let updated = match connection.update_core(self.policy, &backup).await {
            Ok(result) if result.success => {
                // "Success" with the same version before and after: nothing was installed.
                already_current = result.from.is_some() && result.from == result.to;
                true
            }
            Ok(result) => {
                self.log_detail(
                    LogLevel::Error,
                    "core",
                    key::CORE_FAILED,
                    names.clone(),
                    result.detail,
                )
                .await?;
                false
            }
            Err(error) => {
                // The answer was lost. Do not assume it failed: ask the site which version it has now.
                self.log_detail(
                    LogLevel::Warning,
                    "core",
                    key::UPDATE_UNCLEAR,
                    json!({ "name": "WordPress" }),
                    detail_of(&error),
                )
                .await?;
                let now = connection
                    .inventory()
                    .await
                    .ok()
                    .map(|inventory| inventory.core.version);
                let arrived = now
                    .as_deref()
                    .is_some_and(|version| version != core.version);
                if !arrived {
                    self.log(LogLevel::Error, "core", key::CORE_FAILED, names.clone())
                        .await?;
                }
                arrived
            }
        };
        // Check the site even when the update reported failure: a half-applied core
        // update can break it, and the next plugin must not get the blame for that.
        let check = self.check_after_change(connection, "core").await?;
        if !updated && !self.broke_the_site(&check) {
            push(self, Outcome::Failed, Some("update_failed"), Some(&backup));
            return Ok(());
        }
        if self.broke_the_site(&check) {
            // A core update cannot be undone automatically. Stop here and show how to recover.
            self.broken = true;
            self.error = Some("core_broke_site".to_owned());
            self.log(LogLevel::Error, "core", key::CORE_BROKE, json!({}))
                .await?;
            push(self, Outcome::Failed, Some("broke_site"), Some(&backup));
        } else if already_current {
            self.log(LogLevel::Info, "core", key::CORE_ALREADY_CURRENT, names)
                .await?;
            push(
                self,
                Outcome::Skipped,
                Some("already_current"),
                Some(&backup),
            );
        } else {
            self.log(LogLevel::Success, "core", key::CORE_UPDATED, names)
                .await?;
            push(self, Outcome::Updated, None, Some(&backup));
        }
        Ok(())
    }

    // --------------------------------------------------------------- plugins, themes

    async fn update_extensions(
        &mut self,
        connection: &dyn SiteConnection,
        extension: Extension,
        items: &[ExtensionInfo],
    ) -> AppResult<()> {
        let step = extension.step();
        let mut started = false;
        for item in items {
            let Some(version) = item.update_version.clone() else {
                continue;
            };
            let names = json!({ "name": item.name, "version": version });
            if self.site.excluded_slugs.contains(&item.slug) {
                self.log(LogLevel::Info, step, key::EXCLUDED, names).await?;
                self.change(extension.kind(), Some(item), Outcome::Excluded, None, None);
                continue;
            }
            match item.update_blocked_reason {
                Some(BlockedReason::Requirements) => {
                    self.log(LogLevel::Warning, step, key::BLOCKED_REQUIREMENTS, names)
                        .await?;
                    self.change(
                        extension.kind(),
                        Some(item),
                        Outcome::Blocked,
                        Some("requirements"),
                        None,
                    );
                    continue;
                }
                Some(BlockedReason::Licence) => {
                    self.log(LogLevel::Warning, step, key::BLOCKED_LICENCE, names)
                        .await?;
                    self.change(
                        extension.kind(),
                        Some(item),
                        Outcome::Blocked,
                        Some("licence"),
                        None,
                    );
                    continue;
                }
                None => {}
            }
            // Stop is honoured between items: one that has started always finishes.
            if self.broken || self.should_stop(step).await? {
                break;
            }
            if !started {
                started = true;
                self.step(step).await?;
            }
            self.update_one(connection, extension, item).await?;
        }
        Ok(())
    }

    async fn update_one(
        &mut self,
        connection: &dyn SiteConnection,
        extension: Extension,
        item: &ExtensionInfo,
    ) -> AppResult<()> {
        let step = extension.step();
        let to = item.update_version.clone().unwrap_or_default();
        let names = json!({ "name": item.name, "from": item.version, "to": to });

        // 1. Back up, and write the backup down, before anything changes. The user can
        //    switch this off for plugins and themes; only on a site that accepts it.
        let skip_backup = !self.backup_updates && connection.capabilities().update_without_backup;
        let (backup, backup_row) = if skip_backup {
            self.log(LogLevel::Warning, step, key::BACKUP_SKIPPED, names.clone())
                .await?;
            (None, None)
        } else {
            self.log(LogLevel::Info, step, key::BACKUP_START, names.clone())
                .await?;
            match connection.backup(&extension.target(&item.slug)).await {
                Ok(backup) => {
                    let row = self.record_backup(&backup).await?;
                    (Some(backup), Some(row))
                }
                Err(error) => {
                    self.log_detail(
                        LogLevel::Error,
                        step,
                        key::BACKUP_FAILED,
                        names,
                        detail_of(&error),
                    )
                    .await?;
                    self.change(
                        extension.kind(),
                        Some(item),
                        Outcome::Failed,
                        Some("backup_failed"),
                        None,
                    );
                    return Ok(());
                }
            }
        };

        // 2. Update.
        self.log(LogLevel::Info, step, key::UPDATING, names.clone())
            .await?;
        let result = match extension {
            Extension::Plugin => connection.update_plugin(&item.slug, backup.as_ref()).await,
            Extension::Theme => connection.update_theme(&item.slug, backup.as_ref()).await,
        };
        let installed = match result {
            Ok(UpdateResult {
                rolled_back: true,
                detail,
                ..
            }) => {
                // Plugin mode: the site saw the break in the same request and restored the backup itself.
                if let Some(row) = &backup_row {
                    backups::set_status(&self.runner.db, row, BackupStatus::Restored).await?;
                }
                self.log_detail(
                    LogLevel::Warning,
                    step,
                    key::ROLLED_BACK_BY_SITE,
                    names.clone(),
                    detail,
                )
                .await?;
                self.change(
                    extension.kind(),
                    Some(item),
                    Outcome::RolledBack,
                    Some("broke_site"),
                    backup.as_ref(),
                );
                return Ok(());
            }
            Ok(result) if result.success => true,
            Ok(result) => {
                self.log_detail(
                    LogLevel::Error,
                    step,
                    key::UPDATE_FAILED,
                    names.clone(),
                    result.detail,
                )
                .await?;
                false
            }
            Err(error) => {
                // A timeout or dropped connection is not a failed update. Read what is
                // installed now, and decide from that.
                self.log_detail(
                    LogLevel::Warning,
                    step,
                    key::UPDATE_UNCLEAR,
                    names.clone(),
                    detail_of(&error),
                )
                .await?;
                let now = connection.inventory().await.ok().and_then(|inventory| {
                    let items = match extension {
                        Extension::Plugin => inventory.plugins,
                        Extension::Theme => inventory.themes,
                    };
                    items
                        .into_iter()
                        .find(|candidate| candidate.slug == item.slug)
                        .map(|candidate| candidate.version)
                });
                let arrived = now
                    .as_deref()
                    .is_some_and(|version| version != item.version);
                if !arrived {
                    self.log(LogLevel::Error, step, key::UPDATE_FAILED, names.clone())
                        .await?;
                }
                arrived
            }
        };

        // 3. Check the site, whether or not the update seemed to work.
        let check = self.check_after_change(connection, step).await?;
        if !self.broke_the_site(&check) {
            if installed {
                self.log(LogLevel::Success, step, key::UPDATED, names)
                    .await?;
                self.change(
                    extension.kind(),
                    Some(item),
                    Outcome::Updated,
                    None,
                    backup.as_ref(),
                );
            } else {
                self.change(
                    extension.kind(),
                    Some(item),
                    Outcome::Failed,
                    Some("update_failed"),
                    backup.as_ref(),
                );
            }
            return Ok(());
        }

        // 4. The site broke: put the old version back. Without a backup, the only way
        //    back is switching the plugin off.
        self.log(LogLevel::Error, step, key::BROKE, names.clone())
            .await?;
        let mut restored = false;
        if let Some(backup) = &backup {
            restored = connection.restore(backup).await.is_ok();
            if !restored {
                // The normal way is down with the site; rescue works before plugins load.
                restored = connection.rescue_restore(backup).await.is_ok();
            }
        }
        let mut disabled = false;
        if !restored && matches!(extension, Extension::Plugin) {
            disabled = connection.rescue_disable_plugin(&item.slug).await.is_ok();
        }
        if restored && let Some(row) = &backup_row {
            backups::set_status(&self.runner.db, row, BackupStatus::Restored).await?;
        }
        let recheck = self.check_after_change(connection, step).await?;
        if (restored || disabled) && !self.broke_the_site(&recheck) {
            let key = if restored {
                key::ROLLED_BACK
            } else {
                key::DISABLED
            };
            self.log(LogLevel::Warning, step, key, names).await?;
            self.change(
                extension.kind(),
                Some(item),
                Outcome::RolledBack,
                Some(if restored {
                    "broke_site"
                } else {
                    "broke_site_disabled"
                }),
                backup.as_ref(),
            );
        } else {
            self.broken = true;
            self.error = Some("left_broken".to_owned());
            self.log(LogLevel::Error, step, key::ROLLBACK_FAILED, names)
                .await?;
            self.change(
                extension.kind(),
                Some(item),
                Outcome::Failed,
                Some("rollback_failed"),
                backup.as_ref(),
            );
        }
        Ok(())
    }

    // ----------------------------------------------------------------- translations

    async fn update_translations(&mut self, connection: &dyn SiteConnection) -> AppResult<()> {
        if self.broken || self.should_stop("translations").await? {
            return Ok(());
        }
        self.step("translations").await?;
        let push = |run: &mut Self, outcome, reason: Option<&str>, backup: Option<&BackupRef>| {
            run.changes.push(Change {
                kind: ChangeKind::Translations,
                slug: String::new(),
                name: String::new(),
                from: None,
                to: None,
                outcome,
                reason: reason.map(str::to_owned),
                backup: backup.map(|backup| backup.location.clone()),
            });
        };
        let backup = if self.backup_updates {
            self.log(
                LogLevel::Info,
                "translations",
                key::TRANSLATIONS_BACKUP,
                json!({}),
            )
            .await?;
            match connection.backup(&BackupTarget::Languages).await {
                Ok(backup) => {
                    self.record_backup(&backup).await?;
                    Some(backup)
                }
                Err(error) => {
                    self.log_detail(
                        LogLevel::Warning,
                        "translations",
                        key::TRANSLATIONS_FAILED,
                        json!({}),
                        detail_of(&error),
                    )
                    .await?;
                    push(self, Outcome::Failed, Some("backup_failed"), None);
                    return Ok(());
                }
            }
        } else {
            self.log(
                LogLevel::Warning,
                "translations",
                key::TRANSLATIONS_NO_BACKUP,
                json!({}),
            )
            .await?;
            None
        };
        match connection.update_translations().await {
            Ok(result) if result.success => {
                self.log(
                    LogLevel::Success,
                    "translations",
                    key::TRANSLATIONS_UPDATED,
                    json!({}),
                )
                .await?;
                push(self, Outcome::Updated, None, backup.as_ref());
            }
            Ok(result) => {
                self.log_detail(
                    LogLevel::Warning,
                    "translations",
                    key::TRANSLATIONS_FAILED,
                    json!({}),
                    result.detail,
                )
                .await?;
                push(
                    self,
                    Outcome::Failed,
                    Some("update_failed"),
                    backup.as_ref(),
                );
            }
            Err(error) => {
                self.log_detail(
                    LogLevel::Warning,
                    "translations",
                    key::TRANSLATIONS_FAILED,
                    json!({}),
                    detail_of(&error),
                )
                .await?;
                push(self, Outcome::Failed, Some(error.code()), backup.as_ref());
            }
        }
        Ok(())
    }

    // -------------------------------------------------------------------- retention

    /// Keeps only the newest backups of each thing, as set in Settings. Best effort.
    async fn apply_retention(&self, connection: &dyn SiteConnection) {
        let Ok(existing) = connection.list_backups().await else {
            return;
        };
        for old in beyond_retention(&existing, self.keep_backups) {
            // Never delete a database backup made by this run: it is the only way back
            // from this run's WordPress update.
            if old.kind == BackupKind::Db
                && self
                    .changes
                    .iter()
                    .any(|change| change.backup.as_deref() == Some(old.location.as_str()))
            {
                continue;
            }
            if connection.delete_backup(&old).await.is_ok()
                && let Ok(rows) = backups::list_for_site(&self.runner.db, &self.site.id).await
            {
                for row in rows.into_iter().filter(|row| {
                    row.location == old.location && row.status == BackupStatus::Available
                }) {
                    let _ =
                        backups::set_status(&self.runner.db, &row.id, BackupStatus::Deleted).await;
                }
            }
        }
    }
}
