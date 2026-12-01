//! The `sites` table, including the per-site run lock.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;

use super::{Db, conflict_or_database, new_id};
use crate::clock;
use crate::error::{AppError, AppResult, Entity, code};
use crate::transport::ConnectionMode;

const DUPLICATE_URL: &str = "A site with this address is already in FleetPress.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum ConnectionStatus {
    /// Added, but the connection has not been set up yet.
    Pending,
    Connected,
    Error,
}

/// Which URL style reaches the connector's REST API on this site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum RouteStyle {
    /// `/wp-json/fleetpress/v1/…`
    Pretty,
    /// `/?rest_route=/fleetpress/v1/…`
    Query,
}

#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub id: String,
    pub name: String,
    pub url: String,
    pub connection_mode: ConnectionMode,
    pub connection_status: ConnectionStatus,
    pub ssh_host: Option<String>,
    pub ssh_port: u16,
    pub ssh_user: Option<String>,
    pub ssh_key_id: Option<String>,
    pub wp_path: Option<String>,
    pub wp_cli_cmd: Option<String>,
    /// Keychain reference of the connector signing key. Stays in the backend.
    #[serde(skip_serializing)]
    pub connector_key_ref: Option<String>,
    pub connector_key_id: Option<String>,
    pub connector_site_id: Option<String>,
    pub connector_version: Option<String>,
    pub connector_route_style: Option<RouteStyle>,
    #[sqlx(json)]
    pub tags: Vec<String>,
    pub notes: String,
    #[sqlx(json)]
    pub extra_check_urls: Vec<String>,
    #[sqlx(json)]
    pub excluded_slugs: Vec<String>,
    #[sqlx(json(nullable))]
    pub capabilities: Option<Value>,
    #[sqlx(json(nullable))]
    pub inventory: Option<Value>,
    pub inventory_checked_at: Option<String>,
    pub updates_count: u32,
    #[sqlx(json(nullable))]
    pub last_health: Option<Value>,
    pub last_checked_at: Option<String>,
    pub wp_version: Option<String>,
    pub php_version: Option<String>,
    /// Why the site needs a look, for example `interrupted` after a run was cut short.
    pub needs_attention: Option<String>,
    pub locked_by_run_id: Option<String>,
    pub locked_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Updated first when a run uses "test sites first".
    pub is_test_site: bool,
}

/// What is needed to add a site. It starts as `pending` until its connection is set up.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSite {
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

/// The fields a user edits directly.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteDetails {
    pub name: String,
    pub url: String,
    pub tags: Vec<String>,
    pub notes: String,
    pub extra_check_urls: Vec<String>,
    pub excluded_slugs: Vec<String>,
}

pub async fn insert(db: &Db, new: &NewSite) -> AppResult<Site> {
    let id = new_id();
    let now = clock::now();
    sqlx::query(
        "INSERT INTO sites (id, name, url, connection_mode, tags, notes, ssh_host, ssh_port, ssh_user, wp_path,
                            created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&new.name)
    .bind(&new.url)
    .bind(new.connection_mode)
    .bind(Json(&new.tags))
    .bind(&new.notes)
    .bind(&new.ssh_host)
    .bind(new.ssh_port.unwrap_or(22))
    .bind(&new.ssh_user)
    .bind(&new.wp_path)
    .bind(&now)
    .bind(&now)
    .execute(db.pool())
    .await
    .map_err(|error| conflict_or_database(error, code::DUPLICATE_SITE_URL, DUPLICATE_URL))?;
    get(db, &id).await
}

pub async fn find(db: &Db, id: &str) -> AppResult<Option<Site>> {
    Ok(sqlx::query_as("SELECT * FROM sites WHERE id = ?")
        .bind(id)
        .fetch_optional(db.pool())
        .await?)
}

/// Finds a site by its (normalized) address.
pub async fn find_by_url(db: &Db, url: &str) -> AppResult<Option<Site>> {
    Ok(sqlx::query_as("SELECT * FROM sites WHERE url = ?")
        .bind(url)
        .fetch_optional(db.pool())
        .await?)
}

pub async fn get(db: &Db, id: &str) -> AppResult<Site> {
    find(db, id).await?.ok_or_else(not_found)
}

pub async fn list(db: &Db) -> AppResult<Vec<Site>> {
    Ok(
        sqlx::query_as("SELECT * FROM sites ORDER BY name COLLATE NOCASE, id")
            .fetch_all(db.pool())
            .await?,
    )
}

pub async fn update_details(db: &Db, id: &str, details: &SiteDetails) -> AppResult<Site> {
    let result = sqlx::query(
        "UPDATE sites SET name = ?, url = ?, tags = ?, notes = ?, extra_check_urls = ?, excluded_slugs = ?,
                          updated_at = ?
         WHERE id = ?",
    )
    .bind(&details.name)
    .bind(&details.url)
    .bind(Json(&details.tags))
    .bind(&details.notes)
    .bind(Json(&details.extra_check_urls))
    .bind(Json(&details.excluded_slugs))
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await
    .map_err(|error| conflict_or_database(error, code::DUPLICATE_SITE_URL, DUPLICATE_URL))?;
    require_one(result.rows_affected())?;
    get(db, id).await
}

pub async fn set_connection_status(db: &Db, id: &str, status: ConnectionStatus) -> AppResult<()> {
    let result = sqlx::query("UPDATE sites SET connection_status = ?, updated_at = ? WHERE id = ?")
        .bind(status)
        .bind(clock::now())
        .bind(id)
        .execute(db.pool())
        .await?;
    require_one(result.rows_affected())
}

/// Changes how a site connects. The new connection still has to be set up, so the
/// site goes back to `pending`.
pub async fn set_connection_mode(db: &Db, id: &str, mode: ConnectionMode) -> AppResult<()> {
    let result = sqlx::query(
        "UPDATE sites SET connection_mode = ?, connection_status = 'pending', updated_at = ? WHERE id = ?",
    )
    .bind(mode)
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await?;
    require_one(result.rows_affected())
}

/// Records (or clears) where the connector signing key is kept in the keychain.
pub async fn set_connector_key_ref(db: &Db, id: &str, key_ref: Option<&str>) -> AppResult<()> {
    let result = sqlx::query("UPDATE sites SET connector_key_ref = ?, updated_at = ? WHERE id = ?")
        .bind(key_ref)
        .bind(clock::now())
        .bind(id)
        .execute(db.pool())
        .await?;
    require_one(result.rows_affected())
}

/// Where and as whom to log in over SSH, and with which key.
pub async fn set_ssh_server(
    db: &Db,
    id: &str,
    host: &str,
    port: u16,
    user: &str,
    key_id: &str,
) -> AppResult<()> {
    let result = sqlx::query(
        "UPDATE sites SET ssh_host = ?, ssh_port = ?, ssh_user = ?, ssh_key_id = ?, updated_at = ? WHERE id = ?",
    )
    .bind(host)
    .bind(port)
    .bind(user)
    .bind(key_id)
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await?;
    require_one(result.rows_affected())
}

/// Where WordPress is on the server and how WP-CLI is started there.
pub async fn set_ssh_wordpress(
    db: &Db,
    id: &str,
    wp_path: Option<&str>,
    wp_cli_cmd: Option<&str>,
) -> AppResult<()> {
    let result =
        sqlx::query("UPDATE sites SET wp_path = ?, wp_cli_cmd = ?, updated_at = ? WHERE id = ?")
            .bind(wp_path)
            .bind(wp_cli_cmd)
            .bind(clock::now())
            .bind(id)
            .execute(db.pool())
            .await?;
    require_one(result.rows_affected())
}

/// Stores what a successful "Test connection" learned and marks the site connected.
pub async fn record_connected(
    db: &Db,
    id: &str,
    wp_version: &str,
    php_version: &str,
    capabilities: &Value,
) -> AppResult<()> {
    let result = sqlx::query(
        "UPDATE sites SET connection_status = 'connected', wp_version = ?, php_version = ?, capabilities = ?,
                          updated_at = ?
         WHERE id = ?",
    )
    .bind(wp_version)
    .bind(php_version)
    .bind(Json(capabilities))
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await?;
    require_one(result.rows_affected())
}

/// Stores a freshly read inventory and how many updates it offers.
pub async fn record_inventory(
    db: &Db,
    id: &str,
    inventory: &Value,
    updates_count: u32,
    wp_version: &str,
) -> AppResult<()> {
    let now = clock::now();
    let result = sqlx::query(
        "UPDATE sites SET inventory = ?, updates_count = ?, wp_version = ?, inventory_checked_at = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(Json(inventory))
    .bind(updates_count)
    .bind(wp_version)
    .bind(&now)
    .bind(&now)
    .bind(id)
    .execute(db.pool())
    .await?;
    require_one(result.rows_affected())
}

/// What pairing with the connector plugin produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorPairing<'a> {
    /// Where the signing key is in the keychain.
    pub key_ref: &'a str,
    pub key_id: &'a str,
    pub site_id: &'a str,
    pub version: &'a str,
    pub route_style: RouteStyle,
}

/// Stores the result of pairing with the connector plugin.
pub async fn set_connector(db: &Db, id: &str, pairing: &ConnectorPairing<'_>) -> AppResult<()> {
    let result = sqlx::query(
        "UPDATE sites SET connector_key_ref = ?, connector_key_id = ?, connector_site_id = ?, connector_version = ?,
                          connector_route_style = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(pairing.key_ref)
    .bind(pairing.key_id)
    .bind(pairing.site_id)
    .bind(pairing.version)
    .bind(pairing.route_style)
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await?;
    require_one(result.rows_affected())
}

/// Forgets the pairing. The site goes back to "not connected yet".
pub async fn clear_connector(db: &Db, id: &str) -> AppResult<()> {
    let result = sqlx::query(
        "UPDATE sites SET connector_key_ref = NULL, connector_key_id = NULL, connector_site_id = NULL,
                          connector_version = NULL, connector_route_style = NULL, connection_status = 'pending',
                          updated_at = ?
         WHERE id = ?",
    )
    .bind(clock::now())
    .bind(id)
    .execute(db.pool())
    .await?;
    require_one(result.rows_affected())
}

/// Marks a site as a test site (updated first), or not.
pub async fn set_test_site(db: &Db, id: &str, test: bool) -> AppResult<Site> {
    let result = sqlx::query("UPDATE sites SET is_test_site = ?, updated_at = ? WHERE id = ?")
        .bind(test)
        .bind(clock::now())
        .bind(id)
        .execute(db.pool())
        .await?;
    if result.rows_affected() == 0 {
        return Err(not_found());
    }
    get(db, id).await
}

/// Records the connector version a site reports.
pub async fn set_connector_version(db: &Db, id: &str, version: &str) -> AppResult<()> {
    let result = sqlx::query("UPDATE sites SET connector_version = ?, updated_at = ? WHERE id = ?")
        .bind(version)
        .bind(clock::now())
        .bind(id)
        .execute(db.pool())
        .await?;
    require_one(result.rows_affected())
}

/// Stores the result of a health check.
pub async fn record_health(db: &Db, id: &str, health: &Value) -> AppResult<()> {
    let now = clock::now();
    let result = sqlx::query(
        "UPDATE sites SET last_health = ?, last_checked_at = ?, updated_at = ? WHERE id = ?",
    )
    .bind(Json(health))
    .bind(&now)
    .bind(&now)
    .bind(id)
    .execute(db.pool())
    .await?;
    require_one(result.rows_affected())
}

/// Sets or clears the "needs attention" reason.
pub async fn set_needs_attention(db: &Db, id: &str, reason: Option<&str>) -> AppResult<()> {
    let result = sqlx::query("UPDATE sites SET needs_attention = ?, updated_at = ? WHERE id = ?")
        .bind(reason)
        .bind(clock::now())
        .bind(id)
        .execute(db.pool())
        .await?;
    require_one(result.rows_affected())
}

/// Deletes a site and returns it, so the caller can remove its keychain secrets.
/// Its `backups` rows go with it; its run history stays.
pub async fn delete(db: &Db, id: &str) -> AppResult<Site> {
    let site = get(db, id).await?;
    sqlx::query("DELETE FROM sites WHERE id = ?")
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(site)
}

/// Tries to lock a site for a run. Returns `false` if another run holds the lock.
///
/// The check and the write are one atomic statement, so two runs can never both win.
pub async fn try_lock(db: &Db, site_id: &str, run_id: &str) -> AppResult<bool> {
    let result =
        sqlx::query("UPDATE sites SET locked_by_run_id = ?, locked_at = ? WHERE id = ? AND locked_by_run_id IS NULL")
            .bind(run_id)
            .bind(clock::now())
            .bind(site_id)
            .execute(db.pool())
            .await?;
    Ok(result.rows_affected() == 1)
}

/// Releases a site's lock. Only the run that holds the lock can release it;
/// returns `false` if this run did not hold it.
pub async fn unlock(db: &Db, site_id: &str, run_id: &str) -> AppResult<bool> {
    let result = sqlx::query(
        "UPDATE sites SET locked_by_run_id = NULL, locked_at = NULL WHERE id = ? AND locked_by_run_id = ?",
    )
    .bind(site_id)
    .bind(run_id)
    .execute(db.pool())
    .await?;
    Ok(result.rows_affected() == 1)
}

fn not_found() -> AppError {
    AppError::NotFound(Entity::Site)
}

fn require_one(rows_affected: u64) -> AppResult<()> {
    if rows_affected == 1 {
        Ok(())
    } else {
        Err(not_found())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn new_site(name: &str, mode: ConnectionMode) -> NewSite {
        NewSite {
            name: name.to_owned(),
            url: format!("https://{}.example", name.to_lowercase().replace(' ', "-")),
            connection_mode: mode,
            tags: vec!["client".into()],
            notes: String::new(),
            ssh_host: None,
            ssh_port: None,
            ssh_user: None,
            wp_path: None,
        }
    }

    #[tokio::test]
    async fn creates_and_reads_a_site_in_each_mode() {
        let db = Db::in_memory().await.expect("db");

        let ssh = insert(
            &db,
            &NewSite {
                ssh_host: Some("ssh.example".into()),
                ssh_port: Some(2222),
                ssh_user: Some("fleet".into()),
                ..new_site("Alpha", ConnectionMode::Ssh)
            },
        )
        .await
        .expect("insert ssh");
        let plugin = insert(&db, &new_site("Beta", ConnectionMode::Connector))
            .await
            .expect("insert connector");

        assert_eq!(ssh.connection_mode, ConnectionMode::Ssh);
        assert_eq!(
            (
                ssh.ssh_host.as_deref(),
                ssh.ssh_port,
                ssh.ssh_user.as_deref()
            ),
            (Some("ssh.example"), 2222, Some("fleet"))
        );
        assert_eq!(plugin.connection_mode, ConnectionMode::Connector);
        assert_eq!(plugin.ssh_port, 22);
        assert_eq!(plugin.connection_status, ConnectionStatus::Pending);
        assert_eq!(plugin.tags, ["client"]);
        assert_eq!(plugin.updates_count, 0);
        assert!(plugin.capabilities.is_none() && plugin.locked_by_run_id.is_none());
        assert_eq!(get(&db, &ssh.id).await.expect("get"), ssh);
    }

    #[tokio::test]
    async fn lists_sites_by_name_ignoring_case() {
        let db = Db::in_memory().await.expect("db");
        for name in ["zeta", "Alpha", "beta"] {
            insert(&db, &new_site(name, ConnectionMode::Ssh))
                .await
                .expect("insert");
        }
        let names: Vec<String> = list(&db)
            .await
            .expect("list")
            .into_iter()
            .map(|site| site.name)
            .collect();
        assert_eq!(names, ["Alpha", "beta", "zeta"]);
    }

    #[tokio::test]
    async fn rejects_a_duplicate_address_with_a_friendly_conflict() {
        let db = Db::in_memory().await.expect("db");
        insert(&db, &new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("first");
        let error = insert(&db, &new_site("Alpha", ConnectionMode::Connector))
            .await
            .expect_err("duplicate");
        assert_eq!(error.code(), "duplicate_site_url");
        assert_eq!(error.to_string(), DUPLICATE_URL);
    }

    #[tokio::test]
    async fn updates_details_status_and_attention() {
        let db = Db::in_memory().await.expect("db");
        let site = insert(&db, &new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("insert");

        let details = SiteDetails {
            name: "Alpha Shop".into(),
            url: "https://shop.example".into(),
            tags: vec!["shop".into(), "vip".into()],
            notes: "Ask before core updates".into(),
            extra_check_urls: vec!["https://shop.example/cart".into()],
            excluded_slugs: vec!["woocommerce".into()],
        };
        let updated = update_details(&db, &site.id, &details)
            .await
            .expect("update");
        assert_eq!(updated.name, "Alpha Shop");
        assert_eq!(updated.tags, ["shop", "vip"]);
        assert_eq!(updated.extra_check_urls, ["https://shop.example/cart"]);
        assert_eq!(updated.excluded_slugs, ["woocommerce"]);
        assert!(updated.updated_at >= site.updated_at);

        set_connection_status(&db, &site.id, ConnectionStatus::Connected)
            .await
            .expect("status");
        set_needs_attention(&db, &site.id, Some("interrupted"))
            .await
            .expect("flag");
        let site = get(&db, &site.id).await.expect("get");
        assert_eq!(site.connection_status, ConnectionStatus::Connected);
        assert_eq!(site.needs_attention.as_deref(), Some("interrupted"));

        set_needs_attention(&db, &site.id, None)
            .await
            .expect("clear");
        assert_eq!(get(&db, &site.id).await.expect("get").needs_attention, None);
    }

    #[tokio::test]
    async fn finds_by_address_and_switches_connection_mode() {
        let db = Db::in_memory().await.expect("db");
        let site = insert(&db, &new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("insert");
        set_connection_status(&db, &site.id, ConnectionStatus::Connected)
            .await
            .expect("status");

        assert_eq!(
            find_by_url(&db, "https://alpha.example")
                .await
                .expect("find")
                .map(|found| found.id),
            Some(site.id.clone())
        );
        assert_eq!(
            find_by_url(&db, "https://other.example")
                .await
                .expect("find"),
            None
        );

        set_connection_mode(&db, &site.id, ConnectionMode::Connector)
            .await
            .expect("switch");
        set_connector_key_ref(&db, &site.id, Some("connector:abc"))
            .await
            .expect("key ref");
        let switched = get(&db, &site.id).await.expect("get");
        assert_eq!(switched.connection_mode, ConnectionMode::Connector);
        assert_eq!(
            switched.connection_status,
            ConnectionStatus::Pending,
            "a new connection must be set up again"
        );
        assert_eq!(switched.connector_key_ref.as_deref(), Some("connector:abc"));
    }

    #[tokio::test]
    async fn stores_ssh_details_connection_results_and_inventory() {
        use serde_json::json;
        let db = Db::in_memory().await.expect("db");
        let site = insert(&db, &new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("insert");
        let key_id: String = {
            sqlx::query("INSERT INTO ssh_keys (id, label, public_key, fingerprint, keyring_ref, created_at) VALUES ('k1','FleetPress','ssh-ed25519 AAAA','SHA256:x','ssh-key:k1','2026-01-01T00:00:00.000Z')")
                .execute(db.pool())
                .await
                .expect("key");
            "k1".into()
        };

        set_ssh_server(&db, &site.id, "ssh.alpha.example", 2222, "fleet", &key_id)
            .await
            .expect("server");
        set_ssh_wordpress(&db, &site.id, Some("~/public_html"), Some("wp"))
            .await
            .expect("wordpress");
        record_connected(&db, &site.id, "6.8.3", "8.3.14", &json!({ "rescue": true }))
            .await
            .expect("connected");
        record_inventory(&db, &site.id, &json!({ "plugins": [] }), 4, "6.8.3")
            .await
            .expect("inventory");

        let site = get(&db, &site.id).await.expect("get");
        assert_eq!(
            (
                site.ssh_host.as_deref(),
                site.ssh_port,
                site.ssh_user.as_deref(),
                site.ssh_key_id.as_deref()
            ),
            (Some("ssh.alpha.example"), 2222, Some("fleet"), Some("k1"))
        );
        assert_eq!(
            (site.wp_path.as_deref(), site.wp_cli_cmd.as_deref()),
            (Some("~/public_html"), Some("wp"))
        );
        assert_eq!(site.connection_status, ConnectionStatus::Connected);
        assert_eq!(
            (site.wp_version.as_deref(), site.php_version.as_deref()),
            (Some("6.8.3"), Some("8.3.14"))
        );
        assert_eq!(site.capabilities, Some(json!({ "rescue": true })));
        assert_eq!(
            (
                site.updates_count,
                site.inventory.is_some(),
                site.inventory_checked_at.is_some()
            ),
            (4, true, true)
        );
    }

    #[tokio::test]
    async fn stores_and_clears_a_connector_pairing() {
        let db = Db::in_memory().await.expect("db");
        let site = insert(&db, &new_site("Beta", ConnectionMode::Connector))
            .await
            .expect("insert");
        let pairing = ConnectorPairing {
            key_ref: "connector:beta",
            key_id: "0123456789abcdef",
            site_id: "1033a674-8f5a-46fa-aad2-01b3ddf30678",
            version: "0.1.0",
            route_style: RouteStyle::Query,
        };
        set_connector(&db, &site.id, &pairing).await.expect("pair");
        set_connection_status(&db, &site.id, ConnectionStatus::Connected)
            .await
            .expect("status");
        set_connector_version(&db, &site.id, "0.2.0")
            .await
            .expect("version");

        let paired = get(&db, &site.id).await.expect("get");
        assert_eq!(paired.connector_key_ref.as_deref(), Some("connector:beta"));
        assert_eq!(
            (
                paired.connector_key_id.as_deref(),
                paired.connector_version.as_deref()
            ),
            (Some("0123456789abcdef"), Some("0.2.0"))
        );
        assert_eq!(paired.connector_route_style, Some(RouteStyle::Query));

        clear_connector(&db, &site.id).await.expect("unpair");
        let cleared = get(&db, &site.id).await.expect("get");
        assert_eq!(
            (
                cleared.connector_key_ref,
                cleared.connector_key_id,
                cleared.connector_route_style
            ),
            (None, None, None)
        );
        assert_eq!(cleared.connection_status, ConnectionStatus::Pending);
    }

    #[tokio::test]
    async fn deletes_a_site_and_reports_missing_ones() {
        let db = Db::in_memory().await.expect("db");
        let site = insert(&db, &new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("insert");

        assert_eq!(delete(&db, &site.id).await.expect("delete").id, site.id);
        assert_eq!(find(&db, &site.id).await.expect("find"), None);
        assert_eq!(
            get(&db, &site.id).await.expect_err("gone").code(),
            "site_not_found"
        );
        assert_eq!(
            delete(&db, &site.id).await.expect_err("gone").code(),
            "site_not_found"
        );
        assert_eq!(
            set_connection_status(&db, &site.id, ConnectionStatus::Error)
                .await
                .expect_err("gone")
                .code(),
            "site_not_found"
        );
    }

    #[tokio::test]
    async fn only_one_run_can_lock_a_site() {
        let db = Db::in_memory().await.expect("db");
        let site = insert(&db, &new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("insert");

        assert!(try_lock(&db, &site.id, "run-1").await.expect("first lock"));
        assert!(
            !try_lock(&db, &site.id, "run-2").await.expect("second lock"),
            "the second locker must lose"
        );
        assert!(
            !try_lock(&db, &site.id, "run-1").await.expect("relock"),
            "locks are not re-entrant"
        );

        let locked = get(&db, &site.id).await.expect("get");
        assert_eq!(locked.locked_by_run_id.as_deref(), Some("run-1"));
        assert!(locked.locked_at.is_some());

        assert!(
            !unlock(&db, &site.id, "run-2").await.expect("wrong owner"),
            "only the holder may unlock"
        );
        assert!(unlock(&db, &site.id, "run-1").await.expect("unlock"));
        assert!(
            try_lock(&db, &site.id, "run-2")
                .await
                .expect("lock after release")
        );
    }

    #[tokio::test]
    async fn two_lockers_racing_have_exactly_one_winner() {
        let dir =
            std::env::temp_dir().join(format!("fleetpress-lock-test-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        // A file database, so the two lockers really use separate connections.
        let db = Db::open(&dir.join("fleetpress.db")).await.expect("db");
        let site = insert(&db, &new_site("Alpha", ConnectionMode::Ssh))
            .await
            .expect("insert");

        let mut attempts = Vec::new();
        for run in 0..8 {
            let (db, site_id) = (db.clone(), site.id.clone());
            attempts.push(tokio::spawn(async move {
                try_lock(&db, &site_id, &format!("run-{run}")).await
            }));
        }
        let mut winners = 0;
        for attempt in attempts {
            if attempt.await.expect("task").expect("lock query") {
                winners += 1;
            }
        }
        db.close().await;
        std::fs::remove_dir_all(&dir).expect("cleanup");
        assert_eq!(winners, 1);
    }

    #[tokio::test]
    async fn locking_a_missing_site_fails_quietly() {
        let db = Db::in_memory().await.expect("db");
        assert!(!try_lock(&db, "no-such-site", "run-1").await.expect("lock"));
    }
}
