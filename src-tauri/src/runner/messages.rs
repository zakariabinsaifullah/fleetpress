//! Run log messages.
//!
//! A log line is stored with a message key and its values, so the app can show it in the
//! user's language. The English text is stored too (rendered here from the same
//! `en.json` the app uses) as a fallback and for reports.

use std::sync::LazyLock;

use serde_json::Value;

static ENGLISH: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str::<Value>(include_str!("../../../src/i18n/en.json"))
        .map(|all| all["runLog"].clone())
        .unwrap_or(Value::Null)
});

/// The message keys, translated under `runLog.<key>` in `src/i18n/*.json`.
pub mod key {
    macro_rules! keys {
        ($($name:ident = $text:literal),* $(,)?) => {
            $(pub const $name: &str = $text;)*
            /// Every key the runner can write.
            pub const ALL: &[&str] = &[$($text),*];
        };
    }
    keys! {
        SITE_START = "siteStart",
        LOCKED = "locked",
        SITE_GONE = "siteGone",
        CONNECTING = "connecting",
        CONNECTED = "connected",
        CONNECT_FAILED = "connectFailed",
        MULTISITE = "multisite",
        HEALTH_BEFORE = "healthBefore",
        HEALTH_BEFORE_OK = "healthBeforeOk",
        HEALTH_BEFORE_FAIL = "healthBeforeFail",
        HEALTH_BEFORE_FAIL_CONTINUE = "healthBeforeFailContinue",
        INVENTORY = "inventory",
        INVENTORY_FOUND = "inventoryFound",
        INVENTORY_NONE = "inventoryNone",
        INVENTORY_PARTIAL = "inventoryPartial",
        INVENTORY_FAILED = "inventoryFailed",
        CHECK_ONLY_DONE = "checkOnlyDone",
        BLOCKED_REQUIREMENTS = "blockedRequirements",
        BLOCKED_LICENCE = "blockedLicence",
        EXCLUDED = "excluded",
        CORE_BACKUP = "coreBackup",
        CORE_BACKUP_UNAVAILABLE = "coreBackupUnavailable",
        CORE_BACKUP_FAILED = "coreBackupFailed",
        CORE_UPDATING = "coreUpdating",
        CORE_UPDATED = "coreUpdated",
        CORE_ALREADY_CURRENT = "coreAlreadyCurrent",
        CORE_FAILED = "coreFailed",
        CORE_BROKE = "coreBroke",
        BACKUP_START = "backupStart",
        BACKUP_SKIPPED = "backupSkipped",
        BACKUP_FAILED = "backupFailed",
        UPDATING = "updating",
        UPDATED = "updated",
        UPDATE_FAILED = "updateFailed",
        UPDATE_UNCLEAR = "updateUnclear",
        ROLLED_BACK_BY_SITE = "rolledBackBySite",
        BROKE = "broke",
        ROLLED_BACK = "rolledBack",
        DISABLED = "disabled",
        ROLLBACK_FAILED = "rollbackFailed",
        MAINTENANCE_WAIT = "maintenanceWait",
        MAINTENANCE_CLEARED = "maintenanceCleared",
        TRANSLATIONS_BACKUP = "translationsBackup",
        TRANSLATIONS_NO_BACKUP = "translationsNoBackup",
        TRANSLATIONS_UPDATED = "translationsUpdated",
        TRANSLATIONS_FAILED = "translationsFailed",
        CACHE_FLUSHED = "cacheFlushed",
        HEALTH_AFTER = "healthAfter",
        HEALTH_AFTER_OK = "healthAfterOk",
        HEALTH_AFTER_WARN = "healthAfterWarn",
        HEALTH_AFTER_FAIL = "healthAfterFail",
        STOPPING = "stopping",
        TEST_SITE_FAILED = "testSiteFailed",
        STOPPED = "stopped",
        SITE_FAILED = "siteFailed",
        SITE_DONE = "siteDone",
    }
}

/// The template for a key. A key with a `count` value uses its `_one` / `_other` form.
pub(crate) fn template<'a>(messages: &'a Value, key: &str, params: &Value) -> Option<&'a str> {
    if let Some(text) = messages.get(key).and_then(Value::as_str) {
        return Some(text);
    }
    let count = params.get("count").and_then(Value::as_u64)?;
    let form = if count == 1 { "_one" } else { "_other" };
    messages.get(format!("{key}{form}")).and_then(Value::as_str)
}

/// Fills `{{name}}` placeholders from `params`.
pub(crate) fn fill(template: &str, params: &Value) -> String {
    let mut text = template.to_owned();
    if let Some(values) = params.as_object() {
        for (name, value) in values {
            let shown = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            text = text.replace(&format!("{{{{{name}}}}}"), &shown);
        }
    }
    text
}

/// The English text of a message.
pub fn english(key: &str, params: &Value) -> String {
    template(&ENGLISH, key, params)
        .map(|text| fill(text, params))
        .unwrap_or_else(|| key.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn renders_english_with_values_and_plurals() {
        assert_eq!(
            english(key::UPDATED, &json!({ "name": "Akismet", "to": "5.7.2" })),
            "Akismet is now 5.7.2."
        );
        assert_eq!(
            english(key::INVENTORY_FOUND, &json!({ "count": 1 })),
            "1 update can be installed."
        );
        assert_eq!(
            english(key::INVENTORY_FOUND, &json!({ "count": 4 })),
            "4 updates can be installed."
        );
        assert_eq!(
            english(key::INVENTORY_NONE, &json!({})),
            "Everything is up to date."
        );
        assert_eq!(english("noSuchKey", &json!({})), "noSuchKey");
    }

    /// Every key the runner writes has a message in both languages, and every message in
    /// the files is one the runner can write (no dead text).
    #[test]
    fn keys_and_translations_match_exactly() {
        for (language, file) in [
            ("en", include_str!("../../../src/i18n/en.json")),
            ("bn", include_str!("../../../src/i18n/bn.json")),
        ] {
            let all: Value = serde_json::from_str(file).expect("valid JSON");
            let messages = all["runLog"].as_object().expect("runLog section");
            for name in key::ALL {
                let present = messages.contains_key(*name)
                    || (messages.contains_key(&format!("{name}_one"))
                        && messages.contains_key(&format!("{name}_other")));
                assert!(present, "{language}.json is missing runLog.{name}");
            }
            for name in messages.keys() {
                let base = name
                    .strip_suffix("_one")
                    .or_else(|| name.strip_suffix("_other"))
                    .unwrap_or(name);
                assert!(
                    key::ALL.contains(&base),
                    "{language}.json has runLog.{name}, which the runner never writes"
                );
            }
        }
    }

    #[test]
    fn no_placeholder_is_left_unfilled_when_all_values_are_given() {
        let params = json!({ "name": "X", "from": "1", "to": "2", "version": "3", "wp": "6", "php": "8", "count": 2 });
        for name in key::ALL {
            let text = english(name, &params);
            assert!(
                !text.contains("{{"),
                "runLog.{name} has a placeholder the runner does not fill: {text}"
            );
        }
    }
}
