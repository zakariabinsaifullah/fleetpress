//! Reading what is installed on a site, and what can be updated, from WP-CLI's JSON.

use serde::Deserialize;

use super::site::{READ_TIMEOUT, SshSite, parse_json};
use crate::error::AppResult;
use crate::transport::types::{BlockedReason, CoreInfo, CoreUpdateKind, ExtensionInfo, Inventory};

const EXTENSION_FIELDS: &str =
    "--fields=name,title,status,version,update,update_version,auto_update";

/// WP-CLI is loose about types: a field that is usually text can arrive as `false`,
/// `null` or a number (for example `"update": false` on must-use plugins). Read any of
/// those as text, with `false` and `null` meaning empty.
fn loose_text<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(text) => text,
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::Bool(true) => "true".to_owned(),
        _ => String::new(),
    })
}

/// One row of `wp plugin list` / `wp theme list`.
#[derive(Debug, Deserialize)]
struct ExtensionRow {
    #[serde(deserialize_with = "loose_text")]
    name: String,
    #[serde(default, deserialize_with = "loose_text")]
    title: String,
    #[serde(default, deserialize_with = "loose_text")]
    status: String,
    #[serde(default, deserialize_with = "loose_text")]
    version: String,
    #[serde(default, deserialize_with = "loose_text")]
    update: String,
    #[serde(default, deserialize_with = "loose_text")]
    update_version: String,
    #[serde(default, deserialize_with = "loose_text")]
    auto_update: String,
}

/// One row of `wp core check-update`.
#[derive(Debug, Deserialize)]
struct CoreUpdateRow {
    version: String,
    update_type: String,
}

fn extension(row: ExtensionRow) -> Option<ExtensionInfo> {
    // Must-use plugins and drop-ins are single files WordPress does not update.
    if matches!(row.status.as_str(), "must-use" | "dropin") {
        return None;
    }
    let update_version = Some(row.update_version).filter(|version| !version.is_empty());
    let update_blocked_reason = match row.update.as_str() {
        // WordPress knows a newer version but will not install it: it needs a newer
        // WordPress or PHP than this site has.
        "unavailable" if update_version.is_some() => Some(BlockedReason::Requirements),
        _ => None,
    };
    let has_update = row.update == "available" || update_blocked_reason.is_some();
    Some(ExtensionInfo {
        name: if row.title.is_empty() {
            row.name.clone()
        } else {
            row.title
        },
        slug: row.name,
        version: row.version,
        update_version: if has_update { update_version } else { None },
        active: matches!(row.status.as_str(), "active" | "active-network" | "parent"),
        auto_update: row.auto_update == "on",
        update_blocked_reason,
    })
}

pub(super) fn parse_extensions(stdout: &str) -> AppResult<Vec<ExtensionInfo>> {
    let rows: Vec<ExtensionRow> = parse_json(stdout)?;
    Ok(rows.into_iter().filter_map(extension).collect())
}

pub(super) fn parse_core(version: &str, check_update_stdout: &str) -> AppResult<CoreInfo> {
    // With no updates WP-CLI prints nothing, or a "Success" line, instead of `[]`.
    let rows: Vec<CoreUpdateRow> = if check_update_stdout.contains('[') {
        parse_json(check_update_stdout)?
    } else {
        Vec::new()
    };
    let newest = |kind: &str| {
        rows.iter()
            .filter(|row| row.update_type == kind)
            .map(|row| row.version.clone())
            .next_back()
    };
    let (major, minor) = (newest("major"), newest("minor"));
    Ok(CoreInfo {
        version: version.trim().to_owned(),
        update_kind: match (&major, &minor) {
            (Some(_), _) => Some(CoreUpdateKind::Major),
            (None, Some(_)) => Some(CoreUpdateKind::Minor),
            (None, None) => None,
        },
        minor_update_version: if major.is_some() { minor.clone() } else { None },
        update_version: major.or(minor),
    })
}

impl SshSite {
    pub(super) async fn read_inventory(&self) -> AppResult<Inventory> {
        // First with plugins loaded, because premium plugins announce their updates from
        // their own code. If a plugin is breaking WordPress, read again without them.
        match self.read_inventory_with(false).await {
            Ok(inventory) => Ok(inventory),
            Err(error) => {
                tracing::warn!(
                    code = error.code(),
                    "inventory failed with plugins loaded; retrying without them"
                );
                self.read_inventory_with(true).await
            }
        }
    }

    async fn read_inventory_with(&self, skip_extensions: bool) -> AppResult<Inventory> {
        let wp = |build: fn(super::command::Sh) -> super::command::Sh| {
            if skip_extensions {
                self.wp_safe(build)
            } else {
                self.wp(build)
            }
        };
        let version = self
            .run_ok(&wp(|wp| wp.flag("core").flag("version")), READ_TIMEOUT)
            .await?;
        let check = self
            .run_ok(
                &wp(|wp| wp.flag("core").flag("check-update").flag("--format=json")),
                READ_TIMEOUT,
            )
            .await?;
        let plugins = self
            .run_ok(
                &wp(|wp| {
                    wp.flag("plugin")
                        .flag("list")
                        .flag("--format=json")
                        .flag(EXTENSION_FIELDS)
                }),
                READ_TIMEOUT,
            )
            .await?;
        let themes = self
            .run_ok(
                &wp(|wp| {
                    wp.flag("theme")
                        .flag("list")
                        .flag("--format=json")
                        .flag(EXTENSION_FIELDS)
                }),
                READ_TIMEOUT,
            )
            .await?;

        Ok(Inventory {
            core: parse_core(&version.stdout, &check.stdout)?,
            plugins: parse_extensions(&plugins.stdout)?,
            themes: parse_extensions(&themes.stdout)?,
            translation_updates: self.count_translation_updates().await,
            partial: skip_extensions,
        })
    }

    /// Translation updates waiting. A failure here is not worth failing the inventory for.
    async fn count_translation_updates(&self) -> u32 {
        let commands = [
            self.wp_safe(|wp| {
                wp.flag("language")
                    .flag("core")
                    .flag("list")
                    .flag("--update=available")
                    .flag("--format=count")
            }),
            self.wp_safe(|wp| {
                wp.flag("language")
                    .flag("plugin")
                    .flag("list")
                    .flag("--all")
                    .flag("--update=available")
                    .flag("--format=count")
            }),
            self.wp_safe(|wp| {
                wp.flag("language")
                    .flag("theme")
                    .flag("list")
                    .flag("--all")
                    .flag("--update=available")
                    .flag("--format=count")
            }),
        ];
        let mut total = 0;
        for command in &commands {
            if let Ok(output) = self.run(command, READ_TIMEOUT).await
                && output.succeeded()
            {
                total += output.stdout.trim().parse::<u32>().unwrap_or(0);
            }
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLUGINS: &str = r#"[
        {"name":"akismet","title":"Akismet Anti-spam","status":"inactive","version":"5.5","update":"available","update_version":"5.7.2","auto_update":"off"},
        {"name":"classic-editor","title":"Classic Editor","status":"active","version":"1.6.3","update":"available","update_version":"1.7.0","auto_update":"on"},
        {"name":"contact-form-7","title":"Contact Form 7","status":"active","version":"5.9.8","update":"unavailable","update_version":"6.2.6","auto_update":"off"},
        {"name":"hello","title":"Hello Dolly","status":"inactive","version":"1.7.2","update":"none","update_version":"","auto_update":"off"},
        {"name":"fp-dev-updates","title":"","status":"must-use","version":"","update":"none","update_version":"","auto_update":"off"},
        {"name":"advanced-cache.php","title":"","status":"dropin","version":"","update":"none","update_version":"","auto_update":"off"}
    ]"#;

    #[test]
    fn reads_plugins_with_available_blocked_and_no_updates() {
        let plugins = parse_extensions(PLUGINS).expect("parse");
        let summary: Vec<(&str, bool, Option<&str>, Option<BlockedReason>)> = plugins
            .iter()
            .map(|plugin| {
                (
                    plugin.slug.as_str(),
                    plugin.active,
                    plugin.update_version.as_deref(),
                    plugin.update_blocked_reason,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("akismet", false, Some("5.7.2"), None),
                ("classic-editor", true, Some("1.7.0"), None),
                (
                    "contact-form-7",
                    true,
                    Some("6.2.6"),
                    Some(BlockedReason::Requirements)
                ),
                ("hello", false, None, None),
            ]
        );
        assert_eq!(plugins[0].name, "Akismet Anti-spam");
        assert!(plugins[1].auto_update && !plugins[0].auto_update);
        assert!(plugins[0].has_installable_update());
        assert!(
            !plugins[2].has_installable_update(),
            "blocked by requirements"
        );
    }

    /// Seen on a real site: must-use plugins come back with `"update": false`.
    #[test]
    fn tolerates_fields_that_are_not_text() {
        let rows = r#"[
            {"name":"fp-dev-updates","title":"FleetPress Dev Updates","status":"must-use","version":"","update":false,"update_version":"","auto_update":"off"},
            {"name":"odd","title":null,"status":"active","version":2,"update":false,"update_version":null,"auto_update":false}
        ]"#;
        let plugins = parse_extensions(rows).expect("parse");
        assert_eq!(plugins.len(), 1, "the must-use plugin is left out");
        assert_eq!(
            (
                plugins[0].slug.as_str(),
                plugins[0].name.as_str(),
                plugins[0].version.as_str()
            ),
            ("odd", "odd", "2")
        );
        assert_eq!(
            (&plugins[0].update_version, plugins[0].auto_update),
            (&None, false)
        );
    }

    #[test]
    fn tolerates_missing_fields_and_falls_back_to_the_slug_for_the_name() {
        let themes =
            parse_extensions(r#"[{"name":"twentytwentyfive","status":"active","version":"1.3"}]"#)
                .expect("parse");
        assert_eq!(themes.len(), 1);
        assert_eq!(
            (
                themes[0].name.as_str(),
                themes[0].active,
                &themes[0].update_version
            ),
            ("twentytwentyfive", true, &None)
        );
        assert!(parse_extensions("Error: something broke").is_err());
    }

    #[test]
    fn reads_core_updates() {
        let none = parse_core("6.8.3\n", "").expect("none");
        assert_eq!(
            (
                none.version.as_str(),
                &none.update_version,
                none.update_kind
            ),
            ("6.8.3", &None, None)
        );
        assert_eq!(
            parse_core("6.8.3", "Success: WordPress is at the latest version.")
                .expect("latest")
                .update_version,
            None
        );
        assert_eq!(
            parse_core("6.8.3", "[]").expect("empty").update_version,
            None
        );

        let minor = parse_core(
            "6.8.1",
            r#"[{"version":"6.8.3","update_type":"minor","package_url":"x"}]"#,
        )
        .expect("minor");
        assert_eq!(
            (
                minor.update_version.as_deref(),
                minor.update_kind,
                &minor.minor_update_version
            ),
            (Some("6.8.3"), Some(CoreUpdateKind::Minor), &None)
        );

        let both = parse_core(
            "6.8.1",
            r#"[{"version":"6.8.3","update_type":"minor","package_url":"x"},{"version":"7.1","update_type":"major","package_url":"y"}]"#,
        )
        .expect("both");
        assert_eq!(both.update_version.as_deref(), Some("7.1"));
        assert_eq!(both.update_kind, Some(CoreUpdateKind::Major));
        assert_eq!(both.minor_update_version.as_deref(), Some("6.8.3"));
    }
}
