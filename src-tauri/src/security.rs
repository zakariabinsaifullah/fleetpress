//! Security alerts (Phase 10.4): installed plugin and theme versions with known
//! vulnerabilities, from the public WPVulnerability database (wpvulnerability.net).
//!
//! Off unless switched on in Settings. Only slugs are sent (one request per plugin or
//! theme, cached for a day); versions are compared here, on this computer.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::db::sites::Site;
use crate::error::AppResult;
use crate::sites::validate::is_slug;
use crate::transport::connector::pair::version_at_least;
use crate::transport::types::Inventory;

const CACHE_FOR: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vulnerability {
    pub site_id: String,
    pub site_name: String,
    /// `plugin` or `theme`.
    pub kind: String,
    pub slug: String,
    pub name: String,
    pub version: String,
    pub title: String,
    /// The first version without this problem, when known.
    pub fixed_in: Option<String>,
}

fn same(a: &str, b: &str) -> bool {
    version_at_least(a, b) && version_at_least(b, a)
}

/// Whether `version` is in the affected range of one database entry.
pub fn affected(version: &str, operator: &Value) -> bool {
    let text = |key: &str| operator[key].as_str().filter(|value| !value.is_empty());
    let above_min = match (text("min_version"), text("min_operator")) {
        (Some(min), Some("gt")) => version_at_least(version, min) && !same(version, min),
        (Some(min), _) => version_at_least(version, min),
        (None, _) => true,
    };
    let below_max = match (text("max_version"), text("max_operator")) {
        (Some(max), Some("le")) => !version_at_least(version, max) || same(version, max),
        (Some(max), _) => !version_at_least(version, max),
        // No upper bound: every version from the minimum on.
        (None, _) => true,
    };
    above_min && below_max
}

/// The fixing version: the upper bound of an "older than" range that has a fix.
pub fn fixed_in(operator: &Value) -> Option<String> {
    let unfixed = operator["unfixed"].as_str() == Some("1");
    (!unfixed && operator["max_operator"] == "lt")
        .then(|| operator["max_version"].as_str().map(str::to_owned))
        .flatten()
}

/// The entries that affect `version`, as (title, fixed in).
pub fn matching(data: &Value, version: &str) -> Vec<(String, Option<String>)> {
    data.pointer("/data/vulnerability")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|entry| affected(version, &entry["operator"]))
        .map(|entry| {
            (
                entry["name"]
                    .as_str()
                    .unwrap_or("Known vulnerability")
                    .to_owned(),
                fixed_in(&entry["operator"]),
            )
        })
        .collect()
}

static CACHE: LazyLock<Mutex<HashMap<String, (Instant, Value)>>> = LazyLock::new(Mutex::default);

async fn lookup(kind: &str, slug: &str) -> Option<Value> {
    let key = format!("{kind}:{slug}");
    if let Ok(cache) = CACHE.lock()
        && let Some((at, value)) = cache.get(&key)
        && at.elapsed() < CACHE_FOR
    {
        return Some(value.clone());
    }
    let url = format!("https://www.wpvulnerability.net/{kind}/{slug}/");
    let value: Value = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("FleetPress/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?
        .get(url)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(key, (Instant::now(), value.clone()));
    }
    Some(value)
}

/// Known vulnerabilities in what the sites last reported as installed.
pub async fn scan(sites: &[Site]) -> AppResult<Vec<Vulnerability>> {
    let mut found = Vec::new();
    for site in sites {
        let Some(inventory) = site
            .inventory
            .clone()
            .and_then(|value| serde_json::from_value::<Inventory>(value).ok())
        else {
            continue;
        };
        for (kind, items) in [("plugin", &inventory.plugins), ("theme", &inventory.themes)] {
            for item in items.iter().filter(|item| is_slug(&item.slug)) {
                let Some(data) = lookup(kind, &item.slug).await else {
                    continue;
                };
                for (title, fixed) in matching(&data, &item.version) {
                    found.push(Vulnerability {
                        site_id: site.id.clone(),
                        site_name: site.name.clone(),
                        kind: kind.to_owned(),
                        slug: item.slug.clone(),
                        name: item.name.clone(),
                        version: item.version.clone(),
                        title,
                        fixed_in: fixed,
                    });
                }
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn op(min: Option<(&str, &str)>, max: Option<(&str, &str)>, unfixed: &str) -> Value {
        json!({
            "min_version": min.map(|m| m.0), "min_operator": min.map(|m| m.1),
            "max_version": max.map(|m| m.0), "max_operator": max.map(|m| m.1),
            "unfixed": unfixed, "closed": "0"
        })
    }

    #[test]
    fn version_ranges_are_read_like_the_database_means_them() {
        let below = op(None, Some(("5.3.2", "lt")), "0");
        assert!(affected("5.3.1", &below));
        assert!(!affected("5.3.2", &below));
        assert!(!affected("5.10", &below), "5.10 is newer than 5.3.2");
        assert_eq!(fixed_in(&below).as_deref(), Some("5.3.2"));

        let up_to = op(Some(("2.0", "ge")), Some(("2.4", "le")), "1");
        assert!(affected("2.4", &up_to));
        assert!(affected("2.0", &up_to));
        assert!(!affected("1.9", &up_to));
        assert_eq!(fixed_in(&up_to), None, "no fix yet");

        let above = op(Some(("1.0", "gt")), None, "1");
        assert!(!affected("1.0", &above));
        assert!(affected("1.0.1", &above));
    }

    #[test]
    fn matching_entries_are_picked_from_a_database_answer() {
        let data = json!({ "error": 0, "data": { "vulnerability": [
            { "name": "Contact Form 7 < 5.3.2 - File upload", "operator": op(None, Some(("5.3.2", "lt")), "0") },
            { "name": "Old issue < 4.0", "operator": op(None, Some(("4.0", "lt")), "0") }
        ] } });
        assert_eq!(
            matching(&data, "5.2"),
            [(
                "Contact Form 7 < 5.3.2 - File upload".to_owned(),
                Some("5.3.2".to_owned())
            )]
        );
        assert!(matching(&data, "5.9.8").is_empty());
        assert!(matching(&json!({ "error": 1, "data": null }), "1.0").is_empty());
    }
}
