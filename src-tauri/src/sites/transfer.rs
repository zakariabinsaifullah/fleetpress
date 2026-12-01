//! Moving FleetPress to another computer: export the sites and settings to a file, and
//! import that file into a fresh install.
//!
//! The file holds **no secrets** and no keychain references: no SSH keys, connector keys,
//! PageSpeed key, server fingerprints or history. Imported sites therefore start as
//! `pending` and are connected again on the new computer, which also re-confirms each
//! server's identity instead of trusting a fingerprint read from a file.

use serde::{Deserialize, Serialize};

use super::{CreateSite, UpdateSite, create, update};
use crate::db::{self, Db};
use crate::error::{AppError, AppResult, code};
use crate::settings::{self, AiProvider, CorePolicy, Language, SettingsPatch, Theme};
use crate::transport::ConnectionMode;

/// Names the file type, so another JSON file is refused with a clear message.
pub const FORMAT: &str = "fleetpress-export";
/// Raised when the file's shape changes. Older files keep importing.
pub const FORMAT_VERSION: u32 = 1;
const MAX_FILE_BYTES: usize = 5 * 1024 * 1024;
const MAX_SITES: usize = 5000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFile {
    pub format: String,
    pub format_version: u32,
    pub exported_at: String,
    pub app_version: String,
    pub settings: ExportSettings,
    pub sites: Vec<ExportSite>,
}

/// The settings worth carrying over. Secrets (the PageSpeed key) are left behind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSettings {
    pub language: Option<Language>,
    pub theme: Option<Theme>,
    pub core_update_policy: Option<CorePolicy>,
    pub backup_retention: Option<u32>,
    pub backup_before_updates: Option<bool>,
    pub ai_provider: Option<AiProvider>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSite {
    pub name: String,
    pub url: String,
    pub connection_mode: ConnectionMode,
    #[serde(default)]
    pub ssh_host: Option<String>,
    #[serde(default)]
    pub ssh_port: Option<u16>,
    #[serde(default)]
    pub ssh_user: Option<String>,
    #[serde(default)]
    pub wp_path: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub extra_check_urls: Vec<String>,
    #[serde(default)]
    pub excluded_slugs: Vec<String>,
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferReport {
    pub imported: usize,
    /// Sites whose address is already in FleetPress; left as they are.
    pub already_there: Vec<String>,
    /// Sites that could not be imported, with the reason.
    pub failed: Vec<TransferFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferFailure {
    pub name: String,
    pub code: &'static str,
    pub message: String,
}

fn invalid_file(message: impl Into<String>) -> AppError {
    AppError::Validation {
        code: code::INVALID_EXPORT_FILE,
        message: message.into(),
    }
}

/// Everything to write into an export file.
pub async fn export(db: &Db, app_version: &str) -> AppResult<ExportFile> {
    let current = settings::load(db).await?;
    let sites = db::sites::list(db)
        .await?
        .into_iter()
        .map(|site| {
            let is_ssh = site.connection_mode == ConnectionMode::Ssh;
            ExportSite {
                name: site.name,
                url: site.url,
                connection_mode: site.connection_mode,
                ssh_host: site.ssh_host.filter(|_| is_ssh),
                ssh_port: is_ssh.then_some(site.ssh_port),
                ssh_user: site.ssh_user.filter(|_| is_ssh),
                wp_path: site.wp_path.filter(|_| is_ssh),
                tags: site.tags,
                notes: site.notes,
                extra_check_urls: site.extra_check_urls,
                excluded_slugs: site.excluded_slugs,
            }
        })
        .collect();
    Ok(ExportFile {
        format: FORMAT.to_owned(),
        format_version: FORMAT_VERSION,
        exported_at: crate::clock::now(),
        app_version: app_version.to_owned(),
        settings: ExportSettings {
            language: Some(current.language),
            theme: Some(current.theme),
            core_update_policy: Some(current.core_update_policy),
            backup_retention: Some(current.backup_retention),
            backup_before_updates: Some(current.backup_before_updates),
            ai_provider: Some(current.ai_provider),
        },
        sites,
    })
}

/// Reads an export file's text, refusing anything that is not one this app understands.
pub fn parse(text: &str) -> AppResult<ExportFile> {
    if text.len() > MAX_FILE_BYTES {
        return Err(invalid_file(
            "This file is too large to be a FleetPress export.",
        ));
    }
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|_| invalid_file("This is not a FleetPress export file."))?;
    if value.get("format").and_then(serde_json::Value::as_str) != Some(FORMAT) {
        return Err(invalid_file("This is not a FleetPress export file."));
    }
    let version = value
        .get("formatVersion")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if version == 0 || version > u64::from(FORMAT_VERSION) {
        return Err(invalid_file(
            "This export was made by a newer FleetPress. Update FleetPress, then import it again.",
        ));
    }
    let file: ExportFile = serde_json::from_value(value)
        .map_err(|_| invalid_file("This export file is damaged and cannot be read."))?;
    if file.sites.len() > MAX_SITES {
        return Err(invalid_file(
            "This file is too large to be a FleetPress export.",
        ));
    }
    Ok(file)
}

/// Applies an export file: settings first, then each site as a new, unconnected site.
/// A site whose address is already here is left alone; one bad site does not stop the rest.
pub async fn import(db: &Db, text: &str) -> AppResult<TransferReport> {
    let file = parse(text)?;
    let wanted = &file.settings;
    // A setting this version would refuse (say, a retention out of range) is skipped
    // rather than failing the whole import.
    let patches = [
        SettingsPatch {
            language: wanted.language,
            theme: wanted.theme,
            core_update_policy: wanted.core_update_policy,
            backup_before_updates: wanted.backup_before_updates,
            ai_provider: wanted.ai_provider,
            onboarding_done: Some(true),
            ..SettingsPatch::default()
        },
        SettingsPatch {
            backup_retention: wanted.backup_retention,
            ..SettingsPatch::default()
        },
    ];
    for patch in &patches {
        if let Err(error) = settings::update(db, patch).await
            && !matches!(error, AppError::Validation { .. })
        {
            return Err(error);
        }
    }

    let mut report = TransferReport {
        imported: 0,
        already_there: Vec::new(),
        failed: Vec::new(),
    };
    for site in file.sites {
        let name = site.name.clone();
        match import_site(db, site).await {
            Ok(()) => report.imported += 1,
            Err(AppError::Conflict { code: conflict, .. })
                if conflict == code::DUPLICATE_SITE_URL =>
            {
                report.already_there.push(name);
            }
            Err(error @ (AppError::Validation { .. } | AppError::Conflict { .. })) => {
                report.failed.push(TransferFailure {
                    name,
                    code: error.code(),
                    message: error.to_string(),
                });
            }
            Err(error) => return Err(error),
        }
    }
    Ok(report)
}

async fn import_site(db: &Db, site: ExportSite) -> AppResult<()> {
    let created = create(
        db,
        CreateSite {
            name: site.name.clone(),
            url: site.url.clone(),
            connection_mode: site.connection_mode,
            tags: site.tags.clone(),
            notes: site.notes.clone(),
            ssh_host: site.ssh_host,
            ssh_port: site.ssh_port,
            ssh_user: site.ssh_user,
            wp_path: site.wp_path,
        },
    )
    .await?;
    if !site.extra_check_urls.is_empty() || !site.excluded_slugs.is_empty() {
        let finished = update(
            db,
            &created.id,
            UpdateSite {
                name: created.name.clone(),
                url: created.url.clone(),
                tags: created.tags.clone(),
                notes: created.notes.clone(),
                extra_check_urls: site.extra_check_urls,
                excluded_slugs: site.excluded_slugs,
            },
        )
        .await;
        // Keep the import all-or-nothing per site.
        if let Err(error) = finished {
            db::sites::delete(db, &created.id).await?;
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sites::ConnectionStatus;

    async fn source() -> Db {
        let db = Db::in_memory().await.expect("db");
        let ssh = create(
            &db,
            CreateSite {
                name: "Shop".into(),
                url: "https://shop.example.com".into(),
                connection_mode: ConnectionMode::Ssh,
                tags: vec!["client".into()],
                notes: "Call first".into(),
                ssh_host: Some("ssh.example.com".into()),
                ssh_port: Some(2222),
                ssh_user: Some("deploy".into()),
                wp_path: Some("~/public_html".into()),
            },
        )
        .await
        .expect("ssh site");
        update(
            &db,
            &ssh.id,
            UpdateSite {
                name: ssh.name,
                url: ssh.url,
                tags: ssh.tags,
                notes: ssh.notes,
                extra_check_urls: vec!["https://shop.example.com/cart".into()],
                excluded_slugs: vec!["woocommerce".into()],
            },
        )
        .await
        .expect("extras");
        create(
            &db,
            CreateSite {
                name: "Blog".into(),
                url: "https://blog.example.com".into(),
                connection_mode: ConnectionMode::Connector,
                tags: vec![],
                notes: String::new(),
                ssh_host: None,
                ssh_port: None,
                ssh_user: None,
                wp_path: None,
            },
        )
        .await
        .expect("plugin site");
        settings::update(
            &db,
            &SettingsPatch {
                language: Some(Language::Bn),
                backup_retention: Some(5),
                ..SettingsPatch::default()
            },
        )
        .await
        .expect("settings");
        // Secrets that must not travel.
        db::settings::set_many(
            &db,
            &[("pagespeed_key_ref", serde_json::json!("keychain-ref-123"))],
        )
        .await
        .expect("secret ref");
        db
    }

    #[tokio::test]
    async fn moves_sites_and_settings_without_secrets_and_sites_start_unconnected() {
        let from = source().await;
        let file = export(&from, "1.0.0").await.expect("export");
        let text = serde_json::to_string_pretty(&file).expect("json");
        assert!(!text.contains("keychain"), "no keychain references: {text}");
        assert!(!text.to_lowercase().contains("fingerprint"));

        let to = Db::in_memory().await.expect("db");
        let report = import(&to, &text).await.expect("import");
        assert_eq!((report.imported, report.failed.len()), (2, 0));

        let sites = db::sites::list(&to).await.expect("sites");
        let shop = sites.iter().find(|site| site.name == "Shop").expect("shop");
        assert_eq!(shop.connection_status, ConnectionStatus::Pending);
        assert_eq!(shop.ssh_key_id, None);
        assert_eq!(
            (
                shop.ssh_host.as_deref(),
                shop.ssh_port,
                shop.ssh_user.as_deref()
            ),
            (Some("ssh.example.com"), 2222, Some("deploy"))
        );
        assert_eq!(shop.excluded_slugs, ["woocommerce"]);
        assert_eq!(shop.extra_check_urls, ["https://shop.example.com/cart"]);
        assert_eq!(shop.tags, ["client"]);
        let blog = sites.iter().find(|site| site.name == "Blog").expect("blog");
        assert_eq!(blog.connector_key_ref, None);

        let moved = settings::load(&to).await.expect("settings");
        assert_eq!((moved.language, moved.backup_retention), (Language::Bn, 5));
        assert!(!moved.has_pagespeed_key);
        assert!(moved.onboarding_done);

        // Importing again changes nothing and says why.
        let again = import(&to, &text).await.expect("again");
        assert_eq!(again.imported, 0);
        assert_eq!(again.already_there.len(), 2);
    }

    #[tokio::test]
    async fn refuses_files_that_are_not_exports_or_are_from_a_newer_app() {
        let to = Db::in_memory().await.expect("db");
        for text in [
            "not json",
            r#"{"format":"something-else","formatVersion":1}"#,
            r#"{"format":"fleetpress-export","formatVersion":99,"sites":[]}"#,
            r#"{"format":"fleetpress-export","formatVersion":1,"sites":"nope"}"#,
        ] {
            assert_eq!(
                import(&to, text).await.expect_err(text).code(),
                "invalid_export_file",
                "{text}"
            );
        }
    }

    #[tokio::test]
    async fn one_bad_site_does_not_stop_the_others() {
        let to = Db::in_memory().await.expect("db");
        let text = serde_json::json!({
            "format": FORMAT, "formatVersion": 1, "exportedAt": "x", "appVersion": "1",
            "settings": {},
            "sites": [
                {"name": "Good", "url": "https://good.example.com", "connectionMode": "ssh"},
                {"name": "", "url": "https://bad.example.com", "connectionMode": "ssh"},
                {"name": "Hostile", "url": "https://h.example.com", "connectionMode": "ssh", "sshHost": "-oProxyCommand=x"}
            ]
        })
        .to_string();
        let report = import(&to, &text).await.expect("import");
        assert_eq!(report.imported, 1);
        assert_eq!(report.failed.len(), 2);
    }
}
