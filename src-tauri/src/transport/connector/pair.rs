//! Pairing with the connector plugin, and building a client for a paired site.

use serde::Deserialize;
use serde_json::json;

use super::client::{self, ConnectorClient, READ_TIMEOUT};
use super::errors;
use super::signing::ConnectorKey;
use crate::db::sites::{ConnectorPairing, Site};
use crate::db::{self, Db};
use crate::error::{AppError, AppResult};
use crate::secrets::SecretStore;
use crate::transport::ConnectionMode;

/// The oldest connector this app can talk to.
pub const MIN_CONNECTOR_VERSION: &str = "0.1.0";

#[derive(Debug, Deserialize)]
struct PairReply {
    site_id: String,
    key_id: String,
    connector_version: String,
}

/// Where a site's signing key lives in the keychain.
pub fn key_ref_for(site_id: &str) -> String {
    format!("connector:{site_id}")
}

/// Compares dotted versions number by number: `0.10.0` is newer than `0.9.5`.
pub fn version_at_least(found: &str, needed: &str) -> bool {
    let numbers = |version: &str| -> Vec<u64> {
        version
            .split(['.', '-', '+'])
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let (found, needed) = (numbers(found), numbers(needed));
    for index in 0..found.len().max(needed.len()) {
        let (a, b) = (
            found.get(index).copied().unwrap_or(0),
            needed.get(index).copied().unwrap_or(0),
        );
        if a != b {
            return a > b;
        }
    }
    true
}

async fn connector_site(db: &Db, site_id: &str) -> AppResult<Site> {
    let site = db::sites::get(db, site_id).await?;
    if site.connection_mode != ConnectionMode::Connector {
        return Err(AppError::NotSupported {
            mode: site.connection_mode,
            feature: "Pairing with the Connector plugin".into(),
        });
    }
    Ok(site)
}

/// Removes spaces and dashes from a typed code: "abcd-2345" and "ABCD 2345" are the same code.
pub fn clean_code(code: &str) -> String {
    code.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_uppercase()
}

/// Pairs this app with a site, using the code shown on the site's Tools → FleetPress page.
///
/// A new signing key is created for this site. Its private half goes to the keychain;
/// only the public half is sent.
pub async fn pair(
    db: &Db,
    secrets: &dyn SecretStore,
    site_id: &str,
    code: &str,
) -> AppResult<Site> {
    let site = connector_site(db, site_id).await?;
    let code = clean_code(code);
    if code.is_empty() {
        return Err(errors::pairing_failed());
    }
    let style = client::find_route_style(&site.url).await?;
    let key = ConnectorKey::generate();
    let request = json!({
        "code": code,
        "app_public_key": key.public_key_base64(),
        "app_label": format!("FleetPress ({})", std::env::consts::OS),
    });
    let reply: PairReply =
        serde_json::from_value(client::pair_request(&site.url, style, &request).await?)
            .map_err(|error| errors::other(format!("unexpected pairing answer: {error}")))?;
    if !version_at_least(&reply.connector_version, MIN_CONNECTOR_VERSION) {
        return Err(errors::too_old(
            &reply.connector_version,
            MIN_CONNECTOR_VERSION,
        ));
    }

    let key_ref = key_ref_for(site_id);
    secrets.put(&key_ref, &key.to_secret())?;
    let pairing = ConnectorPairing {
        key_ref: &key_ref,
        key_id: &reply.key_id,
        site_id: &reply.site_id,
        version: &reply.connector_version,
        route_style: style,
    };
    if let Err(error) = db::sites::set_connector(db, site_id, &pairing).await {
        // Without the record the key is unusable: do not leave it in the keychain.
        let _ = secrets.delete(&key_ref);
        return Err(error);
    }
    tracing::info!(site_id, connector_version = %reply.connector_version, "paired with the connector plugin");
    db::sites::get(db, site_id).await
}

/// A client for a paired site. Fails as `connector_not_paired` until pairing is done.
pub fn client_for(secrets: &dyn SecretStore, site: &Site) -> AppResult<ConnectorClient> {
    let (Some(key_ref), Some(key_id), Some(style)) = (
        &site.connector_key_ref,
        &site.connector_key_id,
        site.connector_route_style,
    ) else {
        return Err(errors::not_paired());
    };
    let secret = secrets.get(key_ref)?.ok_or_else(errors::not_paired)?;
    ConnectorClient::new(
        &site.url,
        style,
        key_id,
        ConnectorKey::from_secret(&secret)?,
    )
}

/// Disconnects this app from a site: tells the site to forget the key (if it can be
/// reached), then removes the key from the keychain and the pairing from the database.
pub async fn unpair(db: &Db, secrets: &dyn SecretStore, site_id: &str) -> AppResult<Site> {
    let site = connector_site(db, site_id).await?;
    if let Ok(client) = client_for(secrets, &site)
        && let Err(error) = client.post("/unpair", &json!({}), READ_TIMEOUT).await
    {
        // The local key is removed either way. The site keeps a public key that no longer
        // has a private half anywhere, which is harmless, and it can be removed in wp-admin.
        tracing::warn!(
            site_id,
            code = error.code(),
            "could not tell the site to forget this app"
        );
    }
    if let Some(key_ref) = &site.connector_key_ref {
        secrets.delete(key_ref)?;
    }
    db::sites::clear_connector(db, site_id).await?;
    db::sites::get(db, site_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::sites::RouteStyle;
    use crate::secrets::MemoryStore;
    use crate::sites::{CreateSite, create};

    async fn new_site(db: &Db, mode: ConnectionMode) -> Site {
        let input = CreateSite {
            name: "Blog".into(),
            url: "https://blog.example".into(),
            connection_mode: mode,
            tags: vec![],
            notes: String::new(),
            ssh_host: None,
            ssh_port: None,
            ssh_user: None,
            wp_path: None,
        };
        create(db, input).await.expect("site")
    }

    #[test]
    fn compares_versions_number_by_number() {
        for (found, needed, expected) in [
            ("0.1.0", "0.1.0", true),
            ("0.2.0", "0.1.9", true),
            ("0.10.0", "0.9.5", true),
            ("1.0", "0.9.9", true),
            ("0.1", "0.1.0", true),
            ("0.0.9", "0.1.0", false),
            ("0.9.5", "0.10.0", false),
            ("garbage", "0.1.0", false),
        ] {
            assert_eq!(
                version_at_least(found, needed),
                expected,
                "{found} >= {needed}"
            );
        }
    }

    #[test]
    fn cleans_typed_codes() {
        assert_eq!(clean_code(" abcd-2345 "), "ABCD2345");
        assert_eq!(clean_code("AB CD 23 45"), "ABCD2345");
        assert_eq!(clean_code("  -  "), "");
    }

    #[tokio::test]
    async fn a_site_without_a_pairing_has_no_client() {
        let (db, secrets) = (Db::in_memory().await.expect("db"), MemoryStore::default());
        let site = new_site(&db, ConnectionMode::Connector).await;
        assert_eq!(
            client_for(&secrets, &site).expect_err("not paired").code(),
            "connector_not_paired"
        );

        // A pairing record whose key is missing from the keychain is also "not paired".
        let pairing = ConnectorPairing {
            key_ref: "connector:x",
            key_id: "k",
            site_id: "s",
            version: "0.1.0",
            route_style: RouteStyle::Pretty,
        };
        db::sites::set_connector(&db, &site.id, &pairing)
            .await
            .expect("record");
        let site = db::sites::get(&db, &site.id).await.expect("site");
        assert_eq!(
            client_for(&secrets, &site).expect_err("no key").code(),
            "connector_not_paired"
        );

        secrets
            .put("connector:x", &ConnectorKey::generate().to_secret())
            .expect("put");
        client_for(&secrets, &site).expect("now it works");
    }

    #[tokio::test]
    async fn unpairing_removes_the_key_and_the_record_even_when_the_site_cannot_be_reached() {
        let (db, secrets) = (Db::in_memory().await.expect("db"), MemoryStore::default());
        let site = new_site(&db, ConnectionMode::Connector).await;
        let key_ref = key_ref_for(&site.id);
        secrets
            .put(&key_ref, &ConnectorKey::generate().to_secret())
            .expect("put");
        let pairing = ConnectorPairing {
            key_ref: &key_ref,
            key_id: "k",
            site_id: "s",
            version: "0.1.0",
            route_style: RouteStyle::Pretty,
        };
        db::sites::set_connector(&db, &site.id, &pairing)
            .await
            .expect("record");

        // blog.example does not exist, so the site cannot be told; unpairing still completes.
        let unpaired = unpair(&db, &secrets, &site.id).await.expect("unpair");
        assert_eq!(
            (unpaired.connector_key_ref, unpaired.connector_key_id),
            (None, None)
        );
        assert_eq!(secrets.get(&key_ref).expect("get"), None);
    }

    #[tokio::test]
    async fn pairing_is_only_for_plugin_sites_and_needs_a_code() {
        let (db, secrets) = (Db::in_memory().await.expect("db"), MemoryStore::default());
        let plugin_site = new_site(&db, ConnectionMode::Connector).await;
        assert_eq!(
            pair(&db, &secrets, &plugin_site.id, "  - ")
                .await
                .expect_err("empty code")
                .code(),
            "pairing_failed"
        );

        db::sites::set_connection_mode(&db, &plugin_site.id, ConnectionMode::Ssh)
            .await
            .expect("switch");
        assert_eq!(
            pair(&db, &secrets, &plugin_site.id, "ABCD2345")
                .await
                .expect_err("ssh site")
                .code(),
            "not_supported"
        );
    }
}
