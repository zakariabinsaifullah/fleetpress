//! `SiteConnection` for SSH mode.

use std::path::Path;

use async_trait::async_trait;
use serde::Deserialize;

use super::command::Sh;
use super::errors;
use super::site::{READ_TIMEOUT, SshSite, WORK_TIMEOUT, fleetpress_dir, parse_json};
use crate::ai::gates::SeoField;
use crate::ai::paths::SitePath;
use crate::db::backups::BackupKind;
use crate::error::{AppError, AppResult};
use crate::settings::CorePolicy;
use crate::sites::validate::is_slug;
use crate::transport::types::{
    BackupRef, BackupTarget, CacheFlushReport, Capabilities, ConnectionReport, FileContent,
    Inventory, SeoMeta, UpdateResult,
};
use crate::transport::{ConnectionMode, SiteConnection};

/// Premium plugin zips larger than this are refused.
const MAX_ZIP_BYTES: u64 = 200 * 1024 * 1024;

pub const SSH_CAPABILITIES: Capabilities = Capabilities {
    db_backup: true,
    rescue: true,
    core_rollback: true,
    file_access: true,
    loopback: false,
    self_update: false,
    update_without_backup: true,
};

#[derive(Debug, Deserialize)]
struct SiteFacts {
    wp: String,
    php: String,
    url: String,
    multisite: bool,
}

/// One row of `wp plugin update --format=json` / `wp theme update --format=json`.
#[derive(Debug, Deserialize)]
struct UpdateRow {
    name: String,
    #[serde(default)]
    old_version: Option<String>,
    #[serde(default)]
    new_version: Option<String>,
    #[serde(default)]
    status: String,
}

fn require_slug(slug: &str) -> AppResult<()> {
    if is_slug(slug) {
        Ok(())
    } else {
        Err(AppError::Internal(format!("invalid slug: {slug:?}")))
    }
}

/// Reads the result of updating one plugin or theme.
pub(super) fn parse_update(slug: &str, exit: u32, stdout: &str, stderr: &str) -> UpdateResult {
    let detail = Some(
        format!(
            "exit code {exit}\n{}{}",
            stdout.trim_end(),
            stderr.trim_end()
        )
        .trim()
        .to_owned(),
    );
    let row = parse_json::<Vec<UpdateRow>>(stdout)
        .ok()
        .and_then(|rows| rows.into_iter().find(|row| row.name == slug));
    match row {
        Some(row) if row.status.eq_ignore_ascii_case("updated") => UpdateResult {
            message: "Updated.".into(),
            from: row.old_version,
            to: row.new_version,
            success: true,
            rolled_back: false,
            detail,
        },
        Some(row) => UpdateResult {
            message: "The update did not go through.".into(),
            from: row.old_version,
            to: None,
            success: false,
            rolled_back: false,
            detail,
        },
        None => UpdateResult {
            message: if exit == 0 {
                "There was nothing to update.".into()
            } else {
                "The update did not go through.".into()
            },
            from: None,
            to: None,
            success: false,
            rolled_back: false,
            detail,
        },
    }
}

impl SshSite {
    async fn update_extension(
        &self,
        word: &'static str,
        kind: BackupKind,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult> {
        require_slug(slug)?;
        // A backup passed in must be a backup of this very thing.
        if let Some(backup) = backup
            && (backup.kind != kind || backup.target != slug)
        {
            return Err(AppError::Internal(format!(
                "the backup given for {slug} is for something else"
            )));
        }
        let command = self.wp(|wp| wp.flag(word).flag("update").arg(slug).flag("--format=json"));
        let output = self.run(&command, WORK_TIMEOUT).await?;
        Ok(parse_update(
            slug,
            output.exit,
            &output.stdout,
            &output.stderr,
        ))
    }

    async fn core_version(&self) -> AppResult<String> {
        let output = self
            .run_ok(
                &self.wp_safe(|wp| wp.flag("core").flag("version")),
                READ_TIMEOUT,
            )
            .await?;
        Ok(output.stdout.trim().to_owned())
    }
}

#[async_trait]
impl SiteConnection for SshSite {
    fn mode(&self) -> ConnectionMode {
        ConnectionMode::Ssh
    }

    fn capabilities(&self) -> Capabilities {
        SSH_CAPABILITIES
    }

    async fn test(&self) -> AppResult<ConnectionReport> {
        const CODE: &str = r#"echo json_encode(["wp"=>get_bloginfo("version"),"php"=>PHP_VERSION,"url"=>get_option("siteurl"),"multisite"=>is_multisite()]);"#;
        let output = self
            .run_ok(&self.wp_safe(|wp| wp.flag("eval").arg(CODE)), READ_TIMEOUT)
            .await?;
        let facts: SiteFacts = parse_json(&output.stdout)?;
        Ok(ConnectionReport {
            wp_version: facts.wp,
            php_version: facts.php,
            site_url: facts.url,
            multisite: facts.multisite,
            free_disk_kb: self.free_disk_kb().await,
            capabilities: SSH_CAPABILITIES,
            connector_version: None,
        })
    }

    async fn inventory(&self) -> AppResult<Inventory> {
        self.read_inventory().await
    }

    async fn backup(&self, target: &BackupTarget) -> AppResult<BackupRef> {
        self.make_backup(target).await
    }

    async fn restore(&self, backup: &BackupRef) -> AppResult<()> {
        self.restore_backup(backup).await
    }

    async fn list_backups(&self) -> AppResult<Vec<BackupRef>> {
        self.list_backup_files().await
    }

    async fn delete_backup(&self, backup: &BackupRef) -> AppResult<()> {
        self.delete_backup_file(backup).await
    }

    async fn update_core(&self, policy: CorePolicy, backup: &BackupRef) -> AppResult<UpdateResult> {
        if backup.kind != BackupKind::Db {
            return Err(AppError::Internal(
                "a WordPress update needs a database backup".into(),
            ));
        }
        let from = self.core_version().await?;
        let update = match policy {
            CorePolicy::None => {
                return Ok(UpdateResult {
                    from: Some(from.clone()),
                    to: Some(from),
                    success: true,
                    rolled_back: false,
                    message: "WordPress updates are switched off in Settings.".into(),
                    detail: None,
                });
            }
            CorePolicy::Minor => self.wp(|wp| wp.flag("core").flag("update").flag("--minor")),
            CorePolicy::Major => self.wp(|wp| wp.flag("core").flag("update")),
        };
        let output = self.run(&update, WORK_TIMEOUT).await?;
        let mut detail = format!(
            "exit code {}\n{}{}",
            output.exit, output.stdout, output.stderr
        );
        if output.succeeded() {
            // New WordPress files may need the database tables brought up to date.
            let database = self
                .run(
                    &self.wp(|wp| wp.flag("core").flag("update-db")),
                    WORK_TIMEOUT,
                )
                .await?;
            detail.push_str(&format!("\n{}{}", database.stdout, database.stderr));
        }
        let to = self.core_version().await?;
        Ok(UpdateResult {
            success: output.succeeded(),
            message: if !output.succeeded() {
                "WordPress could not be updated.".into()
            } else if to == from {
                "WordPress was already up to date.".into()
            } else {
                "WordPress was updated.".into()
            },
            from: Some(from),
            to: Some(to),
            rolled_back: false,
            detail: Some(detail.trim().to_owned()),
        })
    }

    async fn update_plugin(
        &self,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult> {
        self.update_extension("plugin", BackupKind::Plugin, slug, backup)
            .await
    }

    async fn update_theme(
        &self,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult> {
        self.update_extension("theme", BackupKind::Theme, slug, backup)
            .await
    }

    async fn update_translations(&self) -> AppResult<UpdateResult> {
        let commands = [
            self.wp(|wp| wp.flag("language").flag("core").flag("update")),
            self.wp(|wp| {
                wp.flag("language")
                    .flag("plugin")
                    .flag("update")
                    .flag("--all")
            }),
            self.wp(|wp| {
                wp.flag("language")
                    .flag("theme")
                    .flag("update")
                    .flag("--all")
            }),
        ];
        let (mut success, mut detail) = (true, String::new());
        for command in &commands {
            let output = self.run(command, WORK_TIMEOUT).await?;
            success &= output.succeeded();
            detail.push_str(&format!("{}{}", output.stdout, output.stderr));
        }
        Ok(UpdateResult {
            from: None,
            to: None,
            success,
            rolled_back: false,
            message: if success {
                "Translations are up to date.".into()
            } else {
                "Some translations could not be updated.".into()
            },
            detail: Some(detail.trim().to_owned()),
        })
    }

    async fn flush_caches(&self) -> AppResult<CacheFlushReport> {
        let mut flushed = Vec::new();
        let object_cache = self
            .run(&self.wp(|wp| wp.flag("cache").flag("flush")), READ_TIMEOUT)
            .await?;
        if object_cache.succeeded() {
            flushed.push("object_cache".to_owned());
        }
        // Cache plugins, each only if it is active. A missing sub-command is not an error.
        let plugins: [(&str, &str, fn(Sh) -> Sh); 5] = [
            ("wp_rocket", "wp-rocket", |wp| {
                wp.flag("rocket").flag("clean").flag("--confirm")
            }),
            ("litespeed", "litespeed-cache", |wp| {
                wp.flag("litespeed-purge").flag("all")
            }),
            ("w3_total_cache", "w3-total-cache", |wp| {
                wp.flag("w3-total-cache").flag("flush").flag("all")
            }),
            ("wp_super_cache", "wp-super-cache", |wp| {
                wp.flag("super-cache").flag("flush")
            }),
            ("elementor", "elementor", |wp| {
                wp.flag("elementor").flag("flush-css")
            }),
        ];
        for (name, slug, build) in plugins {
            let is_active = self
                .run(
                    &self.wp(|wp| wp.flag("plugin").flag("is-active").arg(slug)),
                    READ_TIMEOUT,
                )
                .await?;
            if is_active.succeeded() && self.run(&self.wp(build), READ_TIMEOUT).await?.succeeded() {
                flushed.push(name.to_owned());
            }
        }
        Ok(CacheFlushReport { flushed })
    }

    async fn install_plugin_zip(&self, zip: &Path, activate: bool) -> AppResult<UpdateResult> {
        let size = tokio::fs::metadata(zip).await?.len();
        if size > MAX_ZIP_BYTES {
            return Err(AppError::Site {
                code: crate::error::code::UPDATE_FAILED,
                message: "This plugin file is too large to send.".into(),
                hint: Some("FleetPress can send plugin files of up to 200 MB."),
                detail: None,
            });
        }
        let bytes = tokio::fs::read(zip).await?;
        let uploads = fleetpress_dir().join("tmp")?;
        let remote = uploads.join(&format!("upload-{}.zip", uuid::Uuid::now_v7()))?;
        let receive = Sh::new("mkdir")
            .flag("-p")
            .path(&uploads)
            .and(Sh::new("cat").write_to(&remote))
            .build();
        self.session
            .exec_with_input(&receive, Some(&bytes), WORK_TIMEOUT)
            .await?
            .into_success()?;

        let install = self.wp(|wp| {
            let wp = wp
                .flag("plugin")
                .flag("install")
                .path(&remote)
                .flag("--force");
            if activate { wp.flag("--activate") } else { wp }
        });
        let output = self.run(&install, WORK_TIMEOUT).await;
        // Remove the uploaded file whether or not the install worked.
        let _ = self
            .run(
                &Sh::new("rm").flag("-f").path(&remote).build(),
                READ_TIMEOUT,
            )
            .await;
        let output = output?;
        Ok(UpdateResult {
            from: None,
            to: None,
            success: output.succeeded(),
            rolled_back: false,
            message: if output.succeeded() {
                "The plugin was installed.".into()
            } else {
                "The plugin could not be installed.".into()
            },
            detail: Some(
                format!(
                    "exit code {}\n{}{}",
                    output.exit, output.stdout, output.stderr
                )
                .trim()
                .to_owned(),
            ),
        })
    }

    async fn rescue_disable_plugin(&self, slug: &str) -> AppResult<()> {
        require_slug(slug)?;
        let deactivate = self.wp_safe(|wp| wp.flag("plugin").flag("deactivate").arg(slug));
        if self.run(&deactivate, READ_TIMEOUT).await?.succeeded() {
            return Ok(());
        }
        // WordPress itself would not start: rename the folder, which switches the plugin off.
        let plugins = &self.dirs().await?.plugins;
        let folder = plugins.join(slug)?;
        let disabled = plugins.join(&format!("{slug}.fleetpress-disabled"))?;
        let rename = Sh::new("rm")
            .flag("-rf")
            .path(&disabled)
            .and(Sh::new("mv").path(&folder).path(&disabled))
            .build();
        self.run_ok(&rename, READ_TIMEOUT).await?;
        Ok(())
    }

    async fn rescue_restore(&self, backup: &BackupRef) -> AppResult<()> {
        self.restore_backup(backup).await
    }

    async fn clear_maintenance_mode(&self) -> AppResult<()> {
        let file = self.wp_path.join(".maintenance")?;
        self.run_ok(&Sh::new("rm").flag("-f").path(&file).build(), READ_TIMEOUT)
            .await?;
        Ok(())
    }

    async fn download_backup(&self, backup: &BackupRef) -> AppResult<Vec<u8>> {
        let file = self.backups_dir()?.join(&backup.location)?;
        // Base64, so binary bytes survive the text channel.
        let output = self
            .run_ok(&Sh::new("base64").read_from(&file).build(), WORK_TIMEOUT)
            .await?;
        use base64::Engine as _;
        let text: String = output.stdout.split_whitespace().collect();
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(|error| {
                errors::backup_failed(format!("the backup could not be read: {error}"))
            })
    }

    async fn upload_backup(&self, backup: &BackupRef, bytes: &[u8]) -> AppResult<()> {
        let dir = self.backups_dir()?;
        let file = dir.join(&backup.location)?;
        let partial = dir.join(&format!(".partial-{}", backup.location))?;
        let command = Sh::new("mkdir")
            .flag("-p")
            .path(&dir)
            .and(Sh::new("cat").write_to(&partial))
            .and(Sh::new("mv").flag("-f").path(&partial).path(&file))
            .build();
        self.run_with_input(&command, bytes, WORK_TIMEOUT)
            .await?
            .into_success()?;
        Ok(())
    }

    async fn read_file(&self, path: &SitePath) -> AppResult<FileContent> {
        self.read_site_file(path).await
    }

    async fn write_file(
        &self,
        path: &SitePath,
        content: &str,
        expected_sha256: &str,
    ) -> AppResult<()> {
        self.write_site_file(path, content, expected_sha256).await
    }

    async fn lint_php(&self, code: &str) -> AppResult<Option<bool>> {
        self.lint_site_php(code).await
    }

    async fn seo_read(&self, post_id: u64) -> AppResult<SeoMeta> {
        self.read_seo(post_id).await
    }

    async fn seo_write(&self, post_id: u64, field: SeoField, value: &str) -> AppResult<SeoMeta> {
        self.write_seo(post_id, field, value).await
    }
}

/// A friendly error for an update that reported failure, for callers that want one.
pub fn update_error(name: &str, result: &UpdateResult) -> AppError {
    errors::update_failed(name, result.detail.clone().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_successful_update() {
        let stdout =
            r#"[{"name":"akismet","old_version":"5.5","new_version":"5.7.2","status":"Updated"}]"#;
        let result = parse_update("akismet", 0, stdout, "");
        assert!(result.success && !result.rolled_back);
        assert_eq!(
            (result.from.as_deref(), result.to.as_deref()),
            (Some("5.5"), Some("5.7.2"))
        );
    }

    #[test]
    fn reads_a_failed_update_and_keeps_the_server_output() {
        let stdout =
            r#"[{"name":"akismet","old_version":"5.5","new_version":"5.7.2","status":"Error"}]"#;
        let result = parse_update(
            "akismet",
            1,
            stdout,
            "Warning: Download failed.\nError: No plugins updated.",
        );
        assert!(!result.success);
        assert_eq!(
            (result.from.as_deref(), result.to.as_deref()),
            (Some("5.5"), None)
        );
        let detail = result.detail.unwrap_or_default();
        assert!(detail.contains("exit code 1") && detail.contains("Download failed"));
    }

    #[test]
    fn nothing_to_update_or_unreadable_output_is_not_a_success() {
        let nothing = parse_update("akismet", 0, "Success: Plugin already updated.", "");
        assert!(!nothing.success);
        assert_eq!(nothing.message, "There was nothing to update.");

        let other_plugin =
            r#"[{"name":"hello","old_version":"1","new_version":"2","status":"Updated"}]"#;
        assert!(!parse_update("akismet", 0, other_plugin, "").success);
        assert!(!parse_update("akismet", 255, "", "PHP Fatal error").success);
    }
}
