//! Managing the list of sites: adding, editing, deleting and importing.
//! Connecting to a site (SSH or connector) comes in Phases 3 and 4.

pub mod backups;
pub mod busy;
pub mod connect;
pub mod connector_update;
pub mod import;
pub mod offsite;
pub mod probe;
pub mod transfer;
pub mod url;
pub mod validate;

use serde::{Deserialize, Serialize};

use crate::db::sites::{NewSite, Site, SiteDetails};
use crate::db::{self, Db};
use crate::error::{AppError, AppResult, code};
use crate::secrets::SecretStore;
use crate::transport::ConnectionMode;

/// What the user provides to add a site.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateSite {
    pub name: String,
    pub url: String,
    pub connection_mode: ConnectionMode,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub ssh_host: Option<String>,
    #[serde(default)]
    pub ssh_port: Option<u16>,
    #[serde(default)]
    pub ssh_user: Option<String>,
    #[serde(default)]
    pub wp_path: Option<String>,
}

/// The fields a user edits on an existing site.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateSite {
    pub name: String,
    pub url: String,
    pub tags: Vec<String>,
    pub notes: String,
    pub extra_check_urls: Vec<String>,
    pub excluded_slugs: Vec<String>,
}

/// The result of checking an address before adding or editing a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlCheck {
    pub normalized_url: String,
    /// Another site in FleetPress already has this address.
    pub duplicate: bool,
    pub probe: probe::ProbeReport,
}

/// The connector signs requests, and they must travel over HTTPS (this computer excepted).
fn require_https_for_connector(mode: ConnectionMode, normalized_url: &str) -> AppResult<()> {
    if mode == ConnectionMode::Connector && url::is_insecure_remote(normalized_url) {
        return Err(AppError::Validation {
            code: code::CONNECTOR_NEEDS_HTTPS,
            message: "The plugin connection needs an address that starts with https://.".into(),
        });
    }
    Ok(())
}

pub async fn create(db: &Db, input: CreateSite) -> AppResult<Site> {
    let name = validate::name(&input.name)?;
    let url = url::normalize_site_url(&input.url)?;
    require_https_for_connector(input.connection_mode, &url)?;
    let is_ssh = input.connection_mode == ConnectionMode::Ssh;

    let new = NewSite {
        name,
        url,
        connection_mode: input.connection_mode,
        tags: validate::tags(&input.tags)?,
        notes: validate::notes(&input.notes)?,
        // SSH details only make sense for an SSH site.
        ssh_host: if is_ssh {
            validate::ssh_host(input.ssh_host.as_deref())?
        } else {
            None
        },
        ssh_port: if is_ssh {
            validate::ssh_port(input.ssh_port)?
        } else {
            None
        },
        ssh_user: if is_ssh {
            validate::ssh_user(input.ssh_user.as_deref())?
        } else {
            None
        },
        wp_path: if is_ssh {
            validate::wp_path(input.wp_path.as_deref())?
        } else {
            None
        },
    };
    db::sites::insert(db, &new).await
}

pub async fn update(db: &Db, id: &str, input: UpdateSite) -> AppResult<Site> {
    let site = db::sites::get(db, id).await?;
    let url = url::normalize_site_url(&input.url)?;
    require_https_for_connector(site.connection_mode, &url)?;

    if input
        .extra_check_urls
        .iter()
        .filter(|extra| !extra.trim().is_empty())
        .count()
        > validate::MAX_EXTRA_URLS
    {
        return Err(AppError::Validation {
            code: code::INVALID_EXTRA_URLS,
            message: format!("Add {} extra pages or fewer.", validate::MAX_EXTRA_URLS),
        });
    }
    let extra_check_urls = input
        .extra_check_urls
        .iter()
        .filter(|extra| !extra.trim().is_empty())
        .map(|extra| url::normalize_site_url(extra))
        .collect::<AppResult<Vec<_>>>()?;

    let details = SiteDetails {
        name: validate::name(&input.name)?,
        url,
        tags: validate::tags(&input.tags)?,
        notes: validate::notes(&input.notes)?,
        extra_check_urls,
        excluded_slugs: validate::slugs(&input.excluded_slugs)?,
    };
    db::sites::update_details(db, id, &details).await
}

/// Changes how a site connects. The new connection still has to be set up.
pub async fn switch_connection(db: &Db, id: &str, mode: ConnectionMode) -> AppResult<Site> {
    let site = db::sites::get(db, id).await?;
    if site.connection_mode != mode {
        require_https_for_connector(mode, &site.url)?;
        db::sites::set_connection_mode(db, id, mode).await?;
    }
    db::sites::get(db, id).await
}

/// Deletes a site from FleetPress, with its keychain secrets. Run history is kept.
/// Nothing on the website itself is touched.
pub async fn delete(db: &Db, secrets: &dyn SecretStore, id: &str) -> AppResult<()> {
    let site = db::sites::get(db, id).await?;
    // Secrets first: if the keychain refuses, the site stays and the user can try again.
    if let Some(key_ref) = &site.connector_key_ref {
        secrets.delete(key_ref)?;
    }
    db::sites::delete(db, id).await?;
    tracing::info!(site_id = id, "site deleted");
    Ok(())
}

/// Normalizes an address, checks whether another site already uses it, and looks at
/// what answers there. `except_site_id` is the site being edited, if any.
pub async fn check_url(db: &Db, input: &str, except_site_id: Option<&str>) -> AppResult<UrlCheck> {
    let normalized_url = url::normalize_site_url(input)?;
    let duplicate = db::sites::find_by_url(db, &normalized_url)
        .await?
        .is_some_and(|existing| Some(existing.id.as_str()) != except_site_id);
    let probe = probe::probe(&normalized_url).await;
    Ok(UrlCheck {
        normalized_url,
        duplicate,
        probe,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::runs::{self, RunKind, RunTarget};
    use crate::secrets::MemoryStore;
    use serde_json::json;

    fn input(name: &str, url: &str, mode: ConnectionMode) -> CreateSite {
        CreateSite {
            name: name.to_owned(),
            url: url.to_owned(),
            connection_mode: mode,
            tags: vec![],
            notes: String::new(),
            ssh_host: None,
            ssh_port: None,
            ssh_user: None,
            wp_path: None,
        }
    }

    fn edit(site: &Site) -> UpdateSite {
        UpdateSite {
            name: site.name.clone(),
            url: site.url.clone(),
            tags: site.tags.clone(),
            notes: site.notes.clone(),
            extra_check_urls: site.extra_check_urls.clone(),
            excluded_slugs: site.excluded_slugs.clone(),
        }
    }

    #[tokio::test]
    async fn creates_a_site_in_each_mode_with_cleaned_input() {
        let db = Db::in_memory().await.expect("db");

        let ssh = create(
            &db,
            CreateSite {
                tags: vec![" client ".into(), "Client".into()],
                ssh_host: Some("SSH.Example.com".into()),
                ssh_user: Some("fleet".into()),
                ssh_port: Some(2222),
                wp_path: Some("~/public_html/".into()),
                ..input("  My Shop ", "Example.com/", ConnectionMode::Ssh)
            },
        )
        .await
        .expect("ssh site");
        assert_eq!(
            (ssh.name.as_str(), ssh.url.as_str()),
            ("My Shop", "https://example.com")
        );
        assert_eq!(ssh.tags, ["client"]);
        assert_eq!(
            (
                ssh.ssh_host.as_deref(),
                ssh.ssh_port,
                ssh.wp_path.as_deref()
            ),
            (Some("ssh.example.com"), 2222, Some("~/public_html"))
        );
        assert_eq!(ssh.connection_status, db::sites::ConnectionStatus::Pending);

        let plugin = create(
            &db,
            CreateSite {
                ssh_host: Some("ignored.example".into()),
                ..input("Blog", "https://blog.example", ConnectionMode::Connector)
            },
        )
        .await
        .expect("plugin site");
        assert_eq!(plugin.connection_mode, ConnectionMode::Connector);
        assert_eq!(
            plugin.ssh_host, None,
            "SSH details are not kept for a plugin site"
        );
    }

    #[tokio::test]
    async fn rejects_bad_input_and_duplicates() {
        let db = Db::in_memory().await.expect("db");
        create(&db, input("Shop", "example.com", ConnectionMode::Ssh))
            .await
            .expect("first");

        let cases = [
            (
                input("Shop 2", "https://EXAMPLE.com/", ConnectionMode::Ssh),
                "duplicate_site_url",
            ),
            (
                input("", "other.example", ConnectionMode::Ssh),
                "invalid_site_name",
            ),
            (
                input("X", "not a url", ConnectionMode::Ssh),
                "invalid_site_url",
            ),
            (
                input("X", "http://plain.example", ConnectionMode::Connector),
                "connector_needs_https",
            ),
            (
                CreateSite {
                    ssh_user: Some("root;id".into()),
                    ..input("X", "x.example", ConnectionMode::Ssh)
                },
                "invalid_ssh_user",
            ),
        ];
        for (bad, expected) in cases {
            assert_eq!(create(&db, bad).await.expect_err(expected).code(), expected);
        }
        // Plain http is fine over SSH, and for a plugin site on this computer.
        create(
            &db,
            input("Plain", "http://plain.example", ConnectionMode::Ssh),
        )
        .await
        .expect("http over ssh");
        create(
            &db,
            input("Local", "http://localhost:8082", ConnectionMode::Connector),
        )
        .await
        .expect("local plugin site");
        assert_eq!(db::sites::list(&db).await.expect("list").len(), 3);
    }

    #[tokio::test]
    async fn edits_a_site() {
        let db = Db::in_memory().await.expect("db");
        let site = create(&db, input("Shop", "example.com", ConnectionMode::Ssh))
            .await
            .expect("site");
        create(&db, input("Other", "other.example", ConnectionMode::Ssh))
            .await
            .expect("other");

        let updated = update(
            &db,
            &site.id,
            UpdateSite {
                name: " Main Shop ".into(),
                url: "shop.example".into(),
                tags: vec!["vip".into()],
                notes: "Ask first.".into(),
                extra_check_urls: vec!["shop.example/cart/".into(), "  ".into()],
                excluded_slugs: vec!["woocommerce".into()],
            },
        )
        .await
        .expect("update");
        assert_eq!(
            (updated.name.as_str(), updated.url.as_str()),
            ("Main Shop", "https://shop.example")
        );
        assert_eq!(updated.extra_check_urls, ["https://shop.example/cart"]);
        assert_eq!(updated.excluded_slugs, ["woocommerce"]);

        // Saving without changing the address is not a duplicate of itself.
        update(&db, &site.id, edit(&updated))
            .await
            .expect("unchanged save");

        let taken = UpdateSite {
            url: "other.example".into(),
            ..edit(&updated)
        };
        assert_eq!(
            update(&db, &site.id, taken)
                .await
                .expect_err("taken")
                .code(),
            "duplicate_site_url"
        );
        let hostile = UpdateSite {
            excluded_slugs: vec!["x; rm -rf /".into()],
            ..edit(&updated)
        };
        assert_eq!(
            update(&db, &site.id, hostile)
                .await
                .expect_err("slug")
                .code(),
            "invalid_slug"
        );
        assert_eq!(
            update(&db, "missing", edit(&updated))
                .await
                .expect_err("missing")
                .code(),
            "site_not_found"
        );
    }

    #[tokio::test]
    async fn switching_connection_resets_the_status_and_checks_https() {
        let db = Db::in_memory().await.expect("db");
        let secure = create(
            &db,
            input("Secure", "https://secure.example", ConnectionMode::Ssh),
        )
        .await
        .expect("site");
        let plain = create(
            &db,
            input("Plain", "http://plain.example", ConnectionMode::Ssh),
        )
        .await
        .expect("site");
        db::sites::set_connection_status(&db, &secure.id, db::sites::ConnectionStatus::Connected)
            .await
            .expect("status");

        let same = switch_connection(&db, &secure.id, ConnectionMode::Ssh)
            .await
            .expect("same mode");
        assert_eq!(
            same.connection_status,
            db::sites::ConnectionStatus::Connected,
            "nothing changes"
        );

        let switched = switch_connection(&db, &secure.id, ConnectionMode::Connector)
            .await
            .expect("switch");
        assert_eq!(
            (switched.connection_mode, switched.connection_status),
            (
                ConnectionMode::Connector,
                db::sites::ConnectionStatus::Pending
            )
        );

        let error = switch_connection(&db, &plain.id, ConnectionMode::Connector)
            .await
            .expect_err("needs https");
        assert_eq!(error.code(), "connector_needs_https");
    }

    #[tokio::test]
    async fn deleting_removes_the_site_and_its_secrets_but_keeps_run_history() {
        let db = Db::in_memory().await.expect("db");
        let secrets = MemoryStore::default();
        let site = create(
            &db,
            input("Blog", "https://blog.example", ConnectionMode::Connector),
        )
        .await
        .expect("site");
        let other = create(
            &db,
            input("Other", "https://other.example", ConnectionMode::Connector),
        )
        .await
        .expect("other");

        secrets.put("connector:blog", "signing-key").expect("put");
        secrets.put("connector:other", "other-key").expect("put");
        db::sites::set_connector_key_ref(&db, &site.id, Some("connector:blog"))
            .await
            .expect("ref");
        db::sites::set_connector_key_ref(&db, &other.id, Some("connector:other"))
            .await
            .expect("ref");
        let target = RunTarget {
            site_id: site.id.clone(),
            site_name: site.name.clone(),
        };
        let run = runs::create(&db, RunKind::Check, &json!({}), &[target])
            .await
            .expect("run");

        delete(&db, &secrets, &site.id).await.expect("delete");

        assert_eq!(db::sites::find(&db, &site.id).await.expect("find"), None);
        assert_eq!(
            secrets.get("connector:blog").expect("get"),
            None,
            "the site's secret is gone"
        );
        assert_eq!(
            secrets.get("connector:other").expect("get").as_deref(),
            Some("other-key"),
            "other sites are untouched"
        );
        let history = runs::sites(&db, &run.id).await.expect("history");
        assert_eq!(history.len(), 1);
        assert_eq!(
            history[0].site_name, "Blog",
            "history still shows the site's name"
        );
        assert_eq!(
            delete(&db, &secrets, &site.id)
                .await
                .expect_err("gone")
                .code(),
            "site_not_found"
        );
    }

    #[tokio::test]
    async fn checking_an_address_normalizes_it_and_spots_duplicates() {
        let db = Db::in_memory().await.expect("db");
        // Port 9 on this computer refuses connections at once, so this test needs no network.
        let site = create(
            &db,
            input("Local", "http://127.0.0.1:9", ConnectionMode::Ssh),
        )
        .await
        .expect("site");

        let check = check_url(&db, " HTTP://127.0.0.1:9/ ", None)
            .await
            .expect("check");
        assert_eq!(check.normalized_url, "http://127.0.0.1:9");
        assert!(check.duplicate);
        assert!(!check.probe.reachable);

        let editing_itself = check_url(&db, "http://127.0.0.1:9", Some(&site.id))
            .await
            .expect("check");
        assert!(!editing_itself.duplicate);
        assert_eq!(
            check_url(&db, "nonsense address", None)
                .await
                .expect_err("invalid")
                .code(),
            "invalid_site_url"
        );
    }
}
