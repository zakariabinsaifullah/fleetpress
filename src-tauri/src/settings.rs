//! The app's settings, typed. Stored one value per key in the `settings` table.
//! A missing or unreadable value falls back to its default, so the app always starts.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::db::{self, Db};
use crate::error::{AppError, AppResult, code};

pub const MIN_BACKUP_RETENTION: u32 = 1;
pub const MAX_BACKUP_RETENTION: u32 = 20;
const DEFAULT_BACKUP_RETENTION: u32 = 5;

mod key {
    pub const LANGUAGE: &str = "language";
    pub const THEME: &str = "theme";
    pub const CORE_UPDATE_POLICY: &str = "core_update_policy";
    pub const BACKUP_RETENTION: &str = "backup_retention";
    pub const PAGESPEED_KEY_REF: &str = "pagespeed_key_ref";
    pub const AI_PROVIDER: &str = "ai_provider";
    pub const ONBOARDING_DONE: &str = "onboarding_done";
    pub const BACKUP_BEFORE_UPDATES: &str = "backup_before_updates";
    pub const AI_MODEL: &str = "ai_model";
    pub const DAILY_CHECK_TIME: &str = "daily_check_time";
    pub const UTC_OFFSET_MINUTES: &str = "utc_offset_minutes";
    pub const LAST_SCHEDULED_DATE: &str = "last_scheduled_date";
    pub const SECURITY_ALERTS: &str = "security_alerts";
    pub const ANTHROPIC_KEY_REF: &str = "anthropic_key_ref";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Bn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    /// Follow the computer's setting.
    #[default]
    System,
}

/// Which WordPress core updates a run may install.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CorePolicy {
    /// Never update WordPress itself.
    None,
    /// Security and maintenance releases only (6.8.1 → 6.8.3).
    #[default]
    Minor,
    /// Also new major versions (6.8 → 6.9).
    Major,
}

/// How the AI features (Phase 8) reach Claude.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AiProvider {
    /// The user's own installed Claude Code CLI.
    #[default]
    ClaudeCli,
    /// The user's own Anthropic API key.
    AnthropicApi,
}

/// What the frontend sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    pub core_update_policy: CorePolicy,
    /// How many backups to keep per plugin or theme.
    pub backup_retention: u32,
    pub ai_provider: AiProvider,
    /// Whether a PageSpeed key is saved. The key lives in the keychain; even its reference stays in the backend.
    pub has_pagespeed_key: bool,
    /// The first-run setup was finished or skipped.
    pub onboarding_done: bool,
    /// Back up each plugin, theme and the translations before updating them. On unless the
    /// user switched it off; without it a broken update cannot be put back. WordPress core
    /// always gets its database backup, whatever this says.
    pub backup_before_updates: bool,
    /// The Claude model used in API mode (one of `ai::api::MODELS`).
    pub ai_model: String,
    /// Whether an Anthropic API key is saved. The key itself stays in the keychain.
    pub has_anthropic_key: bool,
    /// Local "HH:MM" of the daily check, or `None` when it is off.
    pub daily_check_time: Option<String>,
    /// The computer's offset from UTC, as the window last reported it.
    pub utc_offset_minutes: i32,
    /// Look installed versions up in a public vulnerability database. Off by default.
    pub security_alerts: bool,
}

/// A change to some settings. Fields left out stay as they are.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsPatch {
    pub language: Option<Language>,
    pub theme: Option<Theme>,
    pub core_update_policy: Option<CorePolicy>,
    pub backup_retention: Option<u32>,
    pub ai_provider: Option<AiProvider>,
    pub onboarding_done: Option<bool>,
    pub backup_before_updates: Option<bool>,
    pub ai_model: Option<String>,
    /// "HH:MM" to switch the daily check on, "" to switch it off.
    pub daily_check_time: Option<String>,
    pub utc_offset_minutes: Option<i32>,
    pub security_alerts: Option<bool>,
}

pub async fn load(db: &Db) -> AppResult<Settings> {
    let stored = db::settings::all(db).await?;
    Ok(Settings {
        language: read(&stored, key::LANGUAGE).unwrap_or_default(),
        theme: read(&stored, key::THEME).unwrap_or_default(),
        core_update_policy: read(&stored, key::CORE_UPDATE_POLICY).unwrap_or_default(),
        backup_retention: read::<u32>(&stored, key::BACKUP_RETENTION)
            .filter(|keep| (MIN_BACKUP_RETENTION..=MAX_BACKUP_RETENTION).contains(keep))
            .unwrap_or(DEFAULT_BACKUP_RETENTION),
        ai_provider: read(&stored, key::AI_PROVIDER).unwrap_or_default(),
        has_pagespeed_key: read::<String>(&stored, key::PAGESPEED_KEY_REF).is_some(),
        onboarding_done: read(&stored, key::ONBOARDING_DONE).unwrap_or(false),
        backup_before_updates: read(&stored, key::BACKUP_BEFORE_UPDATES).unwrap_or(true),
        ai_model: read::<String>(&stored, key::AI_MODEL)
            .filter(|model| crate::ai::api::MODELS.contains(&model.as_str()))
            .unwrap_or_else(|| crate::ai::api::DEFAULT_MODEL.to_owned()),
        has_anthropic_key: read::<String>(&stored, key::ANTHROPIC_KEY_REF).is_some(),
        daily_check_time: read::<String>(&stored, key::DAILY_CHECK_TIME)
            .filter(|time| crate::schedule::parse_time(time).is_some()),
        utc_offset_minutes: read(&stored, key::UTC_OFFSET_MINUTES).unwrap_or(0),
        security_alerts: read(&stored, key::SECURITY_ALERTS).unwrap_or(false),
    })
}

/// Validates and saves a change, then returns the settings as they now are.
pub async fn update(db: &Db, patch: &SettingsPatch) -> AppResult<Settings> {
    if let Some(keep) = patch.backup_retention
        && !(MIN_BACKUP_RETENTION..=MAX_BACKUP_RETENTION).contains(&keep)
    {
        return Err(AppError::Validation {
            code: code::INVALID_BACKUP_RETENTION,
            message: format!(
                "Choose how many backups to keep, from {MIN_BACKUP_RETENTION} to {MAX_BACKUP_RETENTION}."
            ),
        });
    }

    if let Some(model) = &patch.ai_model
        && !crate::ai::api::MODELS.contains(&model.as_str())
    {
        return Err(AppError::Validation {
            code: code::INVALID_AI_MODEL,
            message: "Choose one of the Claude models in the list.".into(),
        });
    }

    let mut changes: Vec<(&str, Value)> = Vec::new();
    push(&mut changes, key::LANGUAGE, patch.language)?;
    push(&mut changes, key::THEME, patch.theme)?;
    push(
        &mut changes,
        key::CORE_UPDATE_POLICY,
        patch.core_update_policy,
    )?;
    push(&mut changes, key::BACKUP_RETENTION, patch.backup_retention)?;
    push(&mut changes, key::AI_PROVIDER, patch.ai_provider)?;
    push(&mut changes, key::ONBOARDING_DONE, patch.onboarding_done)?;
    push(
        &mut changes,
        key::BACKUP_BEFORE_UPDATES,
        patch.backup_before_updates,
    )?;
    push(&mut changes, key::AI_MODEL, patch.ai_model.clone())?;
    if let Some(time) = &patch.daily_check_time
        && !time.is_empty()
        && crate::schedule::parse_time(time).is_none()
    {
        return Err(AppError::Validation {
            code: code::INVALID_CHECK_TIME,
            message: "Choose a time such as 08:00.".into(),
        });
    }
    if let Some(offset) = patch.utc_offset_minutes
        && !(-840..=840).contains(&offset)
    {
        return Err(AppError::Validation {
            code: code::INVALID_CHECK_TIME,
            message: "That time zone is not valid.".into(),
        });
    }
    push(
        &mut changes,
        key::DAILY_CHECK_TIME,
        patch.daily_check_time.clone(),
    )?;
    push(
        &mut changes,
        key::UTC_OFFSET_MINUTES,
        patch.utc_offset_minutes,
    )?;
    push(&mut changes, key::SECURITY_ALERTS, patch.security_alerts)?;
    if !changes.is_empty() {
        db::settings::set_many(db, &changes).await?;
    }
    load(db).await
}

/// The local date the daily check last started.
pub async fn last_scheduled_date(db: &Db) -> AppResult<Option<String>> {
    read_ref(db, key::LAST_SCHEDULED_DATE).await
}

pub async fn set_last_scheduled_date(db: &Db, date: &str) -> AppResult<()> {
    db::settings::set(db, key::LAST_SCHEDULED_DATE, Value::from(date)).await
}

/// Where the Anthropic API key is kept in the keychain.
const ANTHROPIC_KEY: &str = "anthropic-api-key";

/// Saves (or, with `None`, removes) the user's Anthropic API key. The key goes to the
/// keychain only; the database keeps just the reference.
pub async fn set_anthropic_key(
    db: &Db,
    secrets: &dyn crate::secrets::SecretStore,
    api_key: Option<&str>,
) -> AppResult<Settings> {
    match api_key.map(str::trim).filter(|key| !key.is_empty()) {
        Some(api_key) => {
            if api_key.len() > 300
                || !api_key.starts_with("sk-ant-")
                || api_key.chars().any(char::is_whitespace)
            {
                return Err(AppError::Validation {
                    code: code::INVALID_API_KEY,
                    message:
                        "That does not look like an Anthropic API key (it starts with sk-ant-)."
                            .into(),
                });
            }
            secrets.put(ANTHROPIC_KEY, api_key)?;
            db::settings::set(db, key::ANTHROPIC_KEY_REF, Value::from(ANTHROPIC_KEY)).await?;
        }
        None => {
            secrets.delete(ANTHROPIC_KEY)?;
            db::settings::delete(db, key::ANTHROPIC_KEY_REF).await?;
        }
    }
    load(db).await
}

/// The Anthropic API key from the keychain, if one is saved.
pub async fn anthropic_key(
    db: &Db,
    secrets: &dyn crate::secrets::SecretStore,
) -> AppResult<Option<String>> {
    match read_ref(db, key::ANTHROPIC_KEY_REF).await? {
        Some(reference) => secrets.get(&reference),
        None => Ok(None),
    }
}

async fn read_ref(db: &Db, key: &str) -> AppResult<Option<String>> {
    Ok(db::settings::get(db, key)
        .await?
        .and_then(|value| serde_json::from_value(value).ok()))
}

/// The keychain reference of the PageSpeed key, if one is saved.
pub async fn pagespeed_key_ref(db: &Db) -> AppResult<Option<String>> {
    Ok(db::settings::get(db, key::PAGESPEED_KEY_REF)
        .await?
        .and_then(|value| serde_json::from_value(value).ok()))
}

fn read<T: DeserializeOwned>(stored: &HashMap<String, Value>, key: &str) -> Option<T> {
    stored
        .get(key)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
}

fn push<T: Serialize>(
    changes: &mut Vec<(&'static str, Value)>,
    key: &'static str,
    value: Option<T>,
) -> AppResult<()> {
    if let Some(value) = value {
        let json =
            serde_json::to_value(value).map_err(|error| AppError::Internal(error.to_string()))?;
        changes.push((key, json));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn defaults() -> Settings {
        Settings {
            language: Language::En,
            theme: Theme::System,
            core_update_policy: CorePolicy::Minor,
            backup_retention: 5,
            ai_provider: AiProvider::ClaudeCli,
            has_pagespeed_key: false,
            onboarding_done: false,
            backup_before_updates: true,
            ai_model: "claude-opus-5-5".into(),
            has_anthropic_key: false,
            daily_check_time: None,
            utc_offset_minutes: 0,
            security_alerts: false,
        }
    }

    #[tokio::test]
    async fn the_api_key_goes_to_the_keychain_and_only_known_models_are_accepted() {
        use crate::secrets::{MemoryStore, SecretStore};
        let db = Db::in_memory().await.expect("db");
        let secrets = MemoryStore::default();
        assert_eq!(
            set_anthropic_key(&db, &secrets, Some("not-a-key"))
                .await
                .expect_err("bad")
                .code(),
            "invalid_api_key"
        );
        let saved = set_anthropic_key(&db, &secrets, Some("sk-ant-test123"))
            .await
            .expect("save");
        assert!(saved.has_anthropic_key);
        assert_eq!(
            anthropic_key(&db, &secrets).await.expect("read").as_deref(),
            Some("sk-ant-test123")
        );
        let stored = db::settings::all(&db).await.expect("all");
        assert!(
            !stored
                .values()
                .any(|value| value.to_string().contains("sk-ant-")),
            "the key itself is never in the database"
        );
        assert!(
            !set_anthropic_key(&db, &secrets, None)
                .await
                .expect("clear")
                .has_anthropic_key
        );
        assert_eq!(secrets.get("anthropic-api-key").expect("get"), None);

        let patch = SettingsPatch {
            ai_model: Some("gpt-9".into()),
            ..SettingsPatch::default()
        };
        assert_eq!(
            update(&db, &patch).await.expect_err("model").code(),
            "invalid_ai_model"
        );
        let patch = SettingsPatch {
            ai_model: Some("claude-sonnet-5-5".into()),
            ..SettingsPatch::default()
        };
        assert_eq!(
            update(&db, &patch).await.expect("ok").ai_model,
            "claude-sonnet-5-5"
        );
    }

    #[tokio::test]
    async fn a_new_database_has_the_defaults() {
        let db = Db::in_memory().await.expect("db");
        assert_eq!(load(&db).await.expect("load"), defaults());
    }

    #[tokio::test]
    async fn a_change_touches_only_the_fields_it_names() {
        let db = Db::in_memory().await.expect("db");

        let patch = SettingsPatch {
            language: Some(Language::Bn),
            backup_retention: Some(3),
            ..Default::default()
        };
        let updated = update(&db, &patch).await.expect("update");
        assert_eq!(
            updated,
            Settings {
                language: Language::Bn,
                backup_retention: 3,
                ..defaults()
            }
        );

        let patch = SettingsPatch {
            theme: Some(Theme::Dark),
            core_update_policy: Some(CorePolicy::Major),
            ..Default::default()
        };
        let updated = update(&db, &patch).await.expect("update");
        assert_eq!(
            updated,
            Settings {
                language: Language::Bn,
                backup_retention: 3,
                theme: Theme::Dark,
                core_update_policy: CorePolicy::Major,
                ..defaults()
            }
        );
        assert_eq!(
            update(&db, &SettingsPatch::default())
                .await
                .expect("empty change"),
            updated
        );
    }

    #[tokio::test]
    async fn settings_survive_closing_and_reopening_the_database() {
        let dir =
            std::env::temp_dir().join(format!("fleetpress-settings-test-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(db::DATABASE_FILE);

        let db = Db::open(&path).await.expect("open");
        let patch = SettingsPatch {
            language: Some(Language::Bn),
            theme: Some(Theme::Dark),
            ..Default::default()
        };
        let saved = update(&db, &patch).await.expect("update");
        db.close().await;

        let db = Db::open(&path).await.expect("reopen");
        let loaded = load(&db).await.expect("load");
        db.close().await;
        std::fs::remove_dir_all(&dir).expect("cleanup");

        assert_eq!(loaded, saved);
        assert_eq!((loaded.language, loaded.theme), (Language::Bn, Theme::Dark));
    }

    #[tokio::test]
    async fn rejects_a_backup_count_outside_the_allowed_range() {
        let db = Db::in_memory().await.expect("db");
        for keep in [0, MAX_BACKUP_RETENTION + 1] {
            let patch = SettingsPatch {
                backup_retention: Some(keep),
                language: Some(Language::Bn),
                ..Default::default()
            };
            assert_eq!(
                update(&db, &patch).await.expect_err("out of range").code(),
                "invalid_backup_retention"
            );
        }
        assert_eq!(
            load(&db).await.expect("load"),
            defaults(),
            "a rejected change saves nothing"
        );
    }

    #[tokio::test]
    async fn unreadable_stored_values_fall_back_to_defaults() {
        let db = Db::in_memory().await.expect("db");
        db::settings::set_many(
            &db,
            &[
                (key::LANGUAGE, json!("klingon")),
                (key::BACKUP_RETENTION, json!(9000)),
                (key::THEME, json!(42)),
            ],
        )
        .await
        .expect("seed");
        assert_eq!(load(&db).await.expect("load"), defaults());
    }

    #[tokio::test]
    async fn reports_a_pagespeed_key_without_revealing_its_reference() {
        let db = Db::in_memory().await.expect("db");
        db::settings::set(&db, key::PAGESPEED_KEY_REF, json!("pagespeed:key"))
            .await
            .expect("seed");

        let settings = load(&db).await.expect("load");
        assert!(settings.has_pagespeed_key);
        assert!(
            !serde_json::to_string(&settings)
                .expect("serializes")
                .contains("pagespeed:key")
        );
        assert_eq!(
            pagespeed_key_ref(&db).await.expect("ref"),
            Some("pagespeed:key".to_owned())
        );
    }

    #[tokio::test]
    async fn first_run_setup_is_remembered_once_finished_or_skipped() {
        let db = Db::in_memory().await.expect("db");
        assert!(
            !load(&db).await.expect("load").onboarding_done,
            "a fresh database shows setup"
        );
        let patch = SettingsPatch {
            onboarding_done: Some(true),
            ..Default::default()
        };
        assert!(update(&db, &patch).await.expect("update").onboarding_done);
        assert!(load(&db).await.expect("reload").onboarding_done);
    }

    #[test]
    fn the_frontend_shape_is_camel_case_and_patches_reject_unknown_fields() {
        assert_eq!(
            serde_json::to_value(defaults()).expect("serializes"),
            json!({
                "aiModel": "claude-opus-5-5",
                "hasAnthropicKey": false,
                "dailyCheckTime": null,
                "utcOffsetMinutes": 0,
                "securityAlerts": false,
                "language": "en",
                "theme": "system",
                "coreUpdatePolicy": "minor",
                "backupRetention": 5,
                "aiProvider": "claudeCli",
                "hasPagespeedKey": false,
                "onboardingDone": false,
                "backupBeforeUpdates": true
            })
        );
        let patch: SettingsPatch =
            serde_json::from_value(json!({ "coreUpdatePolicy": "none" })).expect("patch");
        assert_eq!(patch.core_update_policy, Some(CorePolicy::None));
        assert!(
            serde_json::from_value::<SettingsPatch>(json!({ "hasPagespeedKey": true })).is_err()
        );
        assert!(serde_json::from_value::<SettingsPatch>(json!({ "language": "fr" })).is_err());
    }
}
