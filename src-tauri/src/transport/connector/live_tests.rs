//! Integration tests against the `wp-plugin` docker site from `dev/`.
//!
//!   colima start && ./dev/setup.sh
//!   cargo test -p fleetpress --lib transport::connector::live_tests -- --ignored
//!
//! They change the test site (update, break, restore), so they take turns.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use reqwest::Method;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::client::{ConnectorClient, Payload, READ_TIMEOUT, route_url};
use super::connection::ConnectorConnection;
use super::pair;
use super::signing::{self, ConnectorKey};
use crate::db::backups::BackupKind;
use crate::db::sites::{ConnectionStatus, RouteStyle, Site};
use crate::db::{self, Db};
use crate::secrets::MemoryStore;
use crate::settings::CorePolicy;
use crate::sites::probe::probe;
use crate::sites::{self, CreateSite, connect};
use crate::state::AppState;
use crate::transport::types::{BackupRef, BackupTarget, BlockedReason};
use crate::transport::{ConnectionMode, SiteConnection};

const SITE_URL: &str = "http://localhost:8082";

/// One test at a time: they share one WordPress site.
pub(crate) static TURN: Mutex<()> = Mutex::const_new(());

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Copies this repo's connector into the wp-plugin site: once per test process, so the
/// tests always run the code being tested. The site has a copy, never the source itself.
pub(crate) fn sync_connector() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(copy_connector);
}

fn copy_connector() {
    let status = Command::new("./dev/sync-connector.sh")
        .current_dir(repo())
        .status()
        .expect("dev/sync-connector.sh runs");
    assert!(
        status.success(),
        "could not copy the connector into wp-plugin"
    );
}

/// Runs WP-CLI inside the wp-plugin container. This is the test's "administrator":
/// it stands in for a person clicking in wp-admin.
fn wp(args: &[&str]) -> String {
    sync_connector();
    let output = Command::new("docker")
        .current_dir(repo())
        .args([
            "compose",
            "-f",
            "dev/docker-compose.yml",
            "exec",
            "-T",
            "-u",
            "www-data",
            "-w",
            "/var/www/html",
        ])
        .args([
            "-e",
            "WP_CLI_CACHE_DIR=/tmp/wp-cli-cache",
            "wp-plugin",
            "wp",
        ])
        .args(args)
        .output()
        .expect("docker compose is available; run ./dev/setup.sh first");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// What an administrator does on Tools → FleetPress: "Connect a FleetPress app".
fn new_pairing_code() -> String {
    let code = wp(&[
        "eval",
        "echo FleetPress_Pairing::create_code(1);",
        "--skip-themes",
    ]);
    assert_eq!(code.len(), 8, "could not create a pairing code: {code:?}");
    code
}

fn clear_attempt_limits() {
    wp(&["transient", "delete", "--all", "--skip-plugins"]);
}

async fn wait_for_status(status: u16) {
    for _ in 0..30 {
        if probe(SITE_URL).await.status == Some(status) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!(
        "the site never answered {status}; it answers {:?}",
        probe(SITE_URL).await.status
    );
}

/// Puts FP Breaker back to the working 1.0, active, with the 2.0 update on offer.
async fn reset_breaker() {
    wp(&[
        "plugin",
        "install",
        "/fixtures/dist/fp-breaker-1.0.zip",
        "--force",
        "--activate",
        "--skip-plugins",
    ]);
    wp(&[
        "eval",
        "delete_site_transient('update_plugins'); wp_update_plugins();",
        "--skip-plugins",
    ]);
    wait_for_status(200).await;
}

/// Puts Akismet back to the old version the tests update from.
fn reset_akismet() {
    wp(&[
        "plugin",
        "install",
        "akismet",
        "--version=5.5",
        "--force",
        "--skip-plugins",
    ]);
    wp(&[
        "eval",
        "delete_site_transient('update_plugins'); wp_update_plugins();",
        "--skip-plugins",
    ]);
}

fn state() -> AppState {
    let db =
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(Db::in_memory()))
            .expect("db");
    AppState::with(db, Arc::new(MemoryStore::default()))
}

async fn new_site(state: &AppState) -> Site {
    let input = CreateSite {
        name: "Dev plugin site".into(),
        url: SITE_URL.into(),
        connection_mode: ConnectionMode::Connector,
        tags: vec![],
        notes: String::new(),
        ssh_host: None,
        ssh_port: None,
        ssh_user: None,
        wp_path: None,
    };
    sites::create(&state.db, input).await.expect("site")
}

/// A freshly paired site, tested once so its capabilities are known.
async fn paired() -> (AppState, Site) {
    // Never start on a site that an earlier failed test left broken.
    reset_breaker().await;
    clear_attempt_limits();
    wp(&[
        "plugin",
        "activate",
        "fleetpress-connector",
        "--skip-plugins",
    ]);
    let state = state();
    let site = new_site(&state).await;
    pair::pair(
        &state.db,
        state.secrets.as_ref(),
        &site.id,
        &new_pairing_code(),
    )
    .await
    .expect("pair");
    connect::test(&state, &site.id)
        .await
        .expect("test connection");
    let site = db::sites::get(&state.db, &site.id).await.expect("site");
    (state, site)
}

fn client(state: &AppState, site: &Site) -> ConnectorClient {
    pair::client_for(state.secrets.as_ref(), site).expect("client")
}

fn connection(state: &AppState, site: &Site) -> ConnectorConnection {
    let capabilities =
        serde_json::from_value(site.capabilities.clone().expect("tested")).expect("capabilities");
    ConnectorConnection::new(client(state, site), capabilities)
}

/// Sends a request with headers chosen by the test, to try things the real client never does.
async fn raw(
    method: Method,
    url: &str,
    headers: &signing::SignedHeaders,
    body: &str,
) -> (u16, Value) {
    let response = reqwest::Client::new()
        .request(method, url)
        .header(signing::HEADER_KEY_ID, &headers.key_id)
        .header(signing::HEADER_TIMESTAMP, &headers.timestamp)
        .header(signing::HEADER_NONCE, &headers.nonce)
        .header(signing::HEADER_SIGNATURE, &headers.signature)
        .header("Content-Type", "application/json")
        .body(body.to_owned())
        .send()
        .await
        .expect("request");
    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn pairing_needs_a_valid_single_use_code_and_is_rate_limited() {
    let _turn = TURN.lock().await;
    clear_attempt_limits();
    let state = state();
    let site = new_site(&state).await;
    let (db, secrets) = (&state.db, state.secrets.as_ref());

    assert_eq!(
        connect::test(&state, &site.id)
            .await
            .expect_err("not paired")
            .code(),
        "connector_not_paired"
    );
    assert_eq!(
        db::sites::get(db, &site.id)
            .await
            .expect("site")
            .connection_status,
        ConnectionStatus::Pending
    );

    let code = new_pairing_code();
    assert_eq!(
        pair::pair(db, secrets, &site.id, "WRONGCDE")
            .await
            .expect_err("wrong code")
            .code(),
        "pairing_failed"
    );

    // The right code, typed the way people type: lower case with a dash.
    let typed = format!("{}-{}", code[..4].to_lowercase(), &code[4..]);
    let paired = pair::pair(db, secrets, &site.id, &typed)
        .await
        .expect("pair");
    assert_eq!(paired.connector_route_style, Some(RouteStyle::Pretty));
    assert_eq!(
        paired.connector_version.as_deref(),
        Some(crate::sites::connector_update::BUNDLED_VERSION)
    );
    let key_ref = paired.connector_key_ref.clone().expect("key ref");
    assert!(
        secrets.get(&key_ref).expect("get").is_some(),
        "the signing key is in the keychain"
    );
    assert!(
        !serde_json::to_string(&paired)
            .expect("json")
            .contains(&key_ref),
        "the key reference stays in the backend"
    );

    // The code is single-use.
    let other = new_site_at(&state, "http://127.0.0.1:8082").await;
    assert_eq!(
        pair::pair(db, secrets, &other.id, &code)
            .await
            .expect_err("used code")
            .code(),
        "pairing_failed"
    );

    // Five attempts per ten minutes from one address; the sixth is refused even with a good code.
    for _ in 0..2 {
        assert_eq!(
            pair::pair(db, secrets, &other.id, "WRONGCDE")
                .await
                .expect_err("wrong")
                .code(),
            "pairing_failed"
        );
    }
    let good = new_pairing_code();
    assert_eq!(
        pair::pair(db, secrets, &other.id, &good)
            .await
            .expect_err("limited")
            .code(),
        "pairing_rate_limited"
    );
    clear_attempt_limits();

    // Disconnecting from the app makes the site forget the key.
    let report = connect::test(&state, &site.id)
        .await
        .expect("paired site answers");
    assert_eq!(report.site_url, SITE_URL);
    let old_client = client(&state, &paired);
    pair::unpair(db, secrets, &site.id).await.expect("unpair");
    assert_eq!(secrets.get(&key_ref).expect("get"), None);
    assert_eq!(
        old_client
            .get("/info", &[])
            .await
            .expect_err("revoked")
            .code(),
        "connector_unauthorized"
    );
    assert_eq!(
        connect::test(&state, &site.id)
            .await
            .expect_err("not paired any more")
            .code(),
        "connector_not_paired"
    );
}

async fn new_site_at(state: &AppState, url: &str) -> Site {
    let input = CreateSite {
        name: format!("Other {url}"),
        url: url.into(),
        connection_mode: ConnectionMode::Connector,
        tags: vec![],
        notes: String::new(),
        ssh_host: None,
        ssh_port: None,
        ssh_user: None,
        wp_path: None,
    };
    sites::create(&state.db, input).await.expect("site")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn replayed_changed_and_old_requests_are_rejected() {
    let _turn = TURN.lock().await;
    let (state, site) = paired().await;
    let key_id = site.connector_key_id.clone().expect("key id");
    let secret = state
        .secrets
        .get(site.connector_key_ref.as_deref().expect("ref"))
        .expect("get")
        .expect("key");
    let key = ConnectorKey::from_secret(&secret).expect("key");
    let route = "/fleetpress/v1/info";
    let url = route_url(SITE_URL, RouteStyle::Pretty, "/info", &[]);

    // A correctly signed request works once…
    let signed = signing::sign_request(&key, &key_id, "GET", route, &[], b"");
    let (status, body) = raw(Method::GET, &url, &signed, "").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["site_url"], SITE_URL);
    // …and the very same request again is a replay.
    let (status, body) = raw(Method::GET, &url, &signed, "").await;
    assert_eq!(
        (status, body["code"].as_str()),
        (401, Some("fleetpress_unauthorized"))
    );

    // A changed body: signed for one slug, sent with another.
    let update_url = route_url(SITE_URL, RouteStyle::Pretty, "/backup", &[]);
    let signed = signing::sign_request(
        &key,
        &key_id,
        "POST",
        "/fleetpress/v1/backup",
        &[],
        br#"{"kind":"plugin","slug":"akismet"}"#,
    );
    let (status, _) = raw(
        Method::POST,
        &update_url,
        &signed,
        r#"{"kind":"plugin","slug":"hello"}"#,
    )
    .await;
    assert_eq!(status, 401);

    // An old timestamp, correctly signed.
    let mut old = signing::sign_request(&key, &key_id, "GET", route, &[], b"");
    old.timestamp = (old.timestamp.parse::<u64>().expect("number") - 301).to_string();
    old.signature = key.sign(&signing::canonical_string(
        "GET",
        route,
        &[],
        &old.timestamp,
        &old.nonce,
        b"",
    ));
    assert_eq!(raw(Method::GET, &url, &old, "").await.0, 401);

    // A signature for one route does not open another, and an added query parameter breaks it.
    let signed = signing::sign_request(&key, &key_id, "GET", route, &[], b"");
    assert_eq!(
        raw(
            Method::GET,
            &route_url(SITE_URL, RouteStyle::Pretty, "/backups", &[]),
            &signed,
            ""
        )
        .await
        .0,
        401
    );
    let signed = signing::sign_request(&key, &key_id, "GET", route, &[], b"");
    assert_eq!(
        raw(Method::GET, &format!("{url}?refresh=1"), &signed, "")
            .await
            .0,
        401
    );

    // Someone else's key, and no signature at all.
    let stranger = ConnectorKey::generate();
    let signed = signing::sign_request(&stranger, &key_id, "GET", route, &[], b"");
    assert_eq!(raw(Method::GET, &url, &signed, "").await.0, 401);
    assert_eq!(
        reqwest::get(&url).await.expect("request").status().as_u16(),
        401
    );

    // Both URL styles carry the same signature.
    let by_query = ConnectorClient::new(
        SITE_URL,
        RouteStyle::Query,
        &key_id,
        ConnectorKey::from_secret(&secret).expect("key"),
    )
    .expect("client");
    assert_eq!(
        by_query.get("/info", &[]).await.expect("query style")["site_url"],
        SITE_URL
    );
    let inventory = by_query
        .get("/updates", &[("refresh", "1")])
        .await
        .expect("query style with a parameter");
    assert!(
        inventory["plugins"]
            .as_array()
            .is_some_and(|plugins| !plugins.is_empty())
    );

    // If the administrator who paired the app loses their rights, the key stops working at once.
    wp(&["user", "set-role", "1", "subscriber", "--skip-plugins"]);
    let demoted = client(&state, &site).get("/info", &[]).await;
    wp(&["user", "set-role", "1", "administrator", "--skip-plugins"]);
    assert_eq!(
        demoted.expect_err("demoted admin").code(),
        "connector_unauthorized"
    );
    client(&state, &site)
        .get("/info", &[])
        .await
        .expect("works again");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn reads_the_site_and_its_updates() {
    let _turn = TURN.lock().await;
    reset_breaker().await;
    let (state, site) = paired().await;

    assert_eq!(site.connection_status, ConnectionStatus::Connected);
    assert!(
        site.wp_version
            .as_deref()
            .is_some_and(|version| version.starts_with("6.8"))
    );
    let conn = connection(&state, &site);
    let report = conn.test().await.expect("test");
    assert_eq!(
        (report.site_url.as_str(), report.multisite),
        (SITE_URL, false)
    );
    assert!(
        report.php_version.starts_with('8') && report.free_disk_kb.is_some_and(|free| free > 0)
    );
    assert!(
        report.capabilities.rescue,
        "the rescue helper is installed on the test site"
    );
    assert!(
        report.capabilities.db_backup
            && report.capabilities.loopback
            && !report.capabilities.core_rollback
    );
    assert_eq!(conn.capabilities(), report.capabilities);

    let refreshed = connect::refresh_inventory(&state, &site.id)
        .await
        .expect("inventory");
    assert!(refreshed.updates_count >= 4, "{}", refreshed.updates_count);
    let inventory = conn.inventory().await.expect("inventory");
    let plugin = |slug: &str| {
        inventory
            .plugins
            .iter()
            .find(|plugin| plugin.slug == slug)
            .unwrap_or_else(|| panic!("{slug} missing"))
    };
    let breaker = plugin("fp-breaker");
    assert_eq!(
        (
            breaker.name.as_str(),
            breaker.version.as_str(),
            breaker.update_version.as_deref(),
            breaker.active
        ),
        ("FP Breaker", "1.0.0", Some("2.0.0"), true)
    );
    assert!(plugin("classic-editor").has_installable_update());
    assert!(plugin("akismet").has_installable_update() && !plugin("akismet").active);
    assert_eq!(
        plugin("contact-form-7").update_blocked_reason,
        Some(BlockedReason::Requirements)
    );
    assert!(
        plugin("fleetpress-connector").active
            && plugin("fleetpress-connector").update_version.is_none()
    );
    assert!(
        inventory
            .plugins
            .iter()
            .any(|plugin| plugin.slug == "hello"),
        "single-file plugins are listed by file name"
    );
    assert!(inventory.core.update_version.is_some() && !inventory.partial);
    assert!(inventory.themes.iter().any(|theme| theme.active));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn a_broken_update_is_rolled_back_by_the_site_itself() {
    let _turn = TURN.lock().await;
    reset_akismet();
    reset_breaker().await;
    let (state, site) = paired().await;
    let conn = connection(&state, &site);

    // No update without a backup of that very plugin: refused by the app and by the site.
    let other = conn
        .backup(&BackupTarget::Plugin("akismet".into()))
        .await
        .expect("other backup");
    assert_eq!(
        conn.update_plugin("fp-breaker", Some(&other))
            .await
            .expect_err("wrong backup")
            .code(),
        "internal"
    );
    let direct = client(&state, &site)
        .post("/update/plugin", &json!({ "slug": "fp-breaker", "backup_id": other.location, "operation_id": format!("op-nb-{}", uuid::Uuid::now_v7()) }), READ_TIMEOUT)
        .await;
    assert_eq!(direct.expect_err("site refuses").code(), "backup_failed");

    let backup = conn
        .backup(&BackupTarget::Plugin("fp-breaker".into()))
        .await
        .expect("backup");
    assert_eq!(
        (
            backup.kind,
            backup.target.as_str(),
            backup.version.as_deref()
        ),
        (BackupKind::Plugin, "fp-breaker", Some("1.0.0"))
    );
    assert!(backup.size.is_some_and(|bytes| bytes > 100));

    // Version 2.0 breaks the site. The plugin notices in the same request and restores 1.0.
    let update = conn
        .update_plugin("fp-breaker", Some(&backup))
        .await
        .expect("update");
    assert!(!update.success && update.rolled_back, "{update:?}");
    assert_eq!(
        (update.from.as_deref(), update.to.as_deref()),
        (Some("1.0.0"), Some("2.0.0"))
    );
    wait_for_status(200).await;
    let after = conn.inventory().await.expect("inventory");
    let breaker = after
        .plugins
        .iter()
        .find(|plugin| plugin.slug == "fp-breaker")
        .expect("installed");
    assert_eq!(
        (breaker.version.as_str(), breaker.active),
        ("1.0.0", true),
        "back on 1.0 and still active"
    );

    // A good update goes through, and its backup puts the old version back afterwards.
    let good = conn
        .update_plugin("akismet", Some(&other))
        .await
        .expect("update akismet");
    assert!(good.success && !good.rolled_back, "{good:?}");
    assert_eq!(good.from.as_deref(), Some("5.5"));
    conn.restore(&other).await.expect("restore akismet");
    let restored = conn.inventory().await.expect("inventory");
    assert_eq!(
        restored
            .plugins
            .iter()
            .find(|plugin| plugin.slug == "akismet")
            .expect("akismet")
            .version,
        "5.5"
    );

    for item in conn.list_backups().await.expect("list") {
        conn.delete_backup(&item).await.expect("delete");
    }
    reset_breaker().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn rescue_works_while_the_site_shows_a_fatal_error() {
    let _turn = TURN.lock().await;
    reset_breaker().await;
    let (state, site) = paired().await;
    let conn = connection(&state, &site);
    let backup = conn
        .backup(&BackupTarget::Plugin("fp-breaker".into()))
        .await
        .expect("backup");

    // Break the site the way a bad update would, behind the connector's back.
    wp(&[
        "plugin",
        "install",
        "/fixtures/dist/fp-breaker-2.0.zip",
        "--force",
        "--skip-plugins",
    ]);
    wait_for_status(500).await;
    // The normal API is dead with the rest of WordPress…
    assert_eq!(
        conn.test().await.expect_err("site is down").code(),
        "site_broken"
    );

    // …but an unsigned or replayed rescue request is still refused,
    let rescue_url = format!("{SITE_URL}/?fleetpress_rescue=1");
    let body = r#"{"action":"ping"}"#;
    let unsigned = reqwest::Client::new()
        .post(&rescue_url)
        .body(body)
        .send()
        .await
        .expect("request");
    assert_eq!(unsigned.status().as_u16(), 401);
    let secret = state
        .secrets
        .get(site.connector_key_ref.as_deref().expect("ref"))
        .expect("get")
        .expect("key");
    let key = ConnectorKey::from_secret(&secret).expect("key");
    let signed = signing::sign_request(
        &key,
        site.connector_key_id.as_deref().expect("id"),
        "POST",
        "/fleetpress/v1/rescue",
        &[],
        body.as_bytes(),
    );
    assert_eq!(raw(Method::POST, &rescue_url, &signed, body).await.0, 200);
    assert_eq!(
        raw(Method::POST, &rescue_url, &signed, body).await.0,
        401,
        "replay"
    );

    // …and a signed one switches the plugin off.
    conn.rescue_disable_plugin("fp-breaker")
        .await
        .expect("rescue");
    wait_for_status(200).await;
    let inventory = conn.inventory().await.expect("inventory");
    assert!(
        !inventory
            .plugins
            .iter()
            .find(|plugin| plugin.slug == "fp-breaker")
            .expect("installed")
            .active
    );

    // Rescue can also put the backup back while the site is down.
    wp(&["plugin", "activate", "fp-breaker", "--skip-plugins"]);
    wait_for_status(500).await;
    conn.rescue_restore(&backup).await.expect("rescue restore");
    wait_for_status(200).await;
    assert_eq!(
        conn.rescue_disable_plugin("x; rm -rf /")
            .await
            .expect_err("bad slug")
            .code(),
        "internal"
    );

    // Without the helper, rescue is "not supported" rather than a confusing error.
    wp(&["eval", "FleetPress_Rescue::uninstall();", "--skip-themes"]);
    let missing = conn.rescue_disable_plugin("hello").await;
    wp(&["eval", "FleetPress_Rescue::install();", "--skip-themes"]);
    assert_eq!(missing.expect_err("no helper").code(), "not_supported");

    conn.delete_backup(&backup).await.expect("delete");
    reset_breaker().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn backs_up_and_restores_the_database_themes_and_languages() {
    let _turn = TURN.lock().await;
    let (state, site) = paired().await;
    let conn = connection(&state, &site);

    let database = conn
        .backup(&BackupTarget::Database)
        .await
        .expect("database backup");
    assert_eq!(database.kind, BackupKind::Db);
    assert!(
        database.location.ends_with(".sql.gz") && database.size.is_some_and(|bytes| bytes > 1000),
        "{database:?}"
    );

    // The dump is not downloadable: the folder name is random and web access is denied.
    let folder = wp(&[
        "option",
        "get",
        "fleetpress_connector_backup_dir",
        "--skip-plugins",
    ]);
    assert_eq!(folder.len(), 32);
    let direct = reqwest::get(format!(
        "{SITE_URL}/wp-content/fleetpress-backups/{folder}/{}",
        database.location
    ))
    .await
    .expect("request");
    assert_eq!(
        direct.status().as_u16(),
        403,
        "the backup file must not be served"
    );
    let listing = reqwest::get(format!("{SITE_URL}/wp-content/fleetpress-backups/"))
        .await
        .expect("request");
    assert_ne!(
        listing.status().as_u16(),
        200,
        "the folder must not be listed"
    );

    // Change something, restore, and see the change undone, with the pairing still valid.
    wp(&[
        "option",
        "update",
        "blogdescription",
        "changed after the backup",
        "--skip-plugins",
    ]);
    conn.restore(&database).await.expect("database restore");
    assert_ne!(
        wp(&["option", "get", "blogdescription", "--skip-plugins"]),
        "changed after the backup"
    );
    let report = conn.test().await.expect("still paired after the restore");
    assert_eq!(report.site_url, SITE_URL);
    wait_for_status(200).await;
    let leftovers = wp(&[
        "db",
        "query",
        "SHOW TABLES LIKE 'fpt\\_%'",
        "--skip-column-names",
        "--skip-plugins",
    ]);
    assert_eq!(leftovers, "", "no temporary tables are left behind");

    // A WordPress update is refused unless it comes with a database backup.
    let theme_name = conn
        .inventory()
        .await
        .expect("inventory")
        .themes
        .into_iter()
        .find(|theme| theme.active)
        .expect("active theme");
    let theme = conn
        .backup(&BackupTarget::Theme(theme_name.slug.clone()))
        .await
        .expect("theme backup");
    assert_eq!(
        (theme.kind, theme.version.as_deref()),
        (BackupKind::Theme, Some(theme_name.version.as_str()))
    );
    assert_eq!(
        conn.update_core(CorePolicy::Minor, &theme)
            .await
            .expect_err("wrong backup")
            .code(),
        "internal"
    );
    let refused = client(&state, &site)
        .post("/update/core", &json!({ "policy": "minor", "backup_id": theme.location, "operation_id": format!("op-core-{}", uuid::Uuid::now_v7()) }), READ_TIMEOUT)
        .await;
    assert_eq!(refused.expect_err("site refuses").code(), "backup_failed");
    // With one, a "minor only" update on an up-to-date branch changes nothing and says so.
    let core = conn
        .update_core(CorePolicy::Minor, &database)
        .await
        .expect("core update");
    assert!(core.success, "{core:?}");
    assert!(
        conn.update_core(CorePolicy::None, &database)
            .await
            .expect("off")
            .success
    );

    conn.restore(&theme).await.expect("theme restore");
    wait_for_status(200).await;
    assert_eq!(
        conn.backup(&BackupTarget::Plugin("no-such-plugin".into()))
            .await
            .expect_err("missing")
            .code(),
        "connector_error"
    );

    let listed = conn.list_backups().await.expect("list");
    assert!(
        listed.iter().any(|item| item.location == database.location)
            && listed.iter().any(|item| item.location == theme.location)
    );
    let outside = BackupRef {
        location: "../../../wp-config.php".into(),
        ..database.clone()
    };
    assert_eq!(
        conn.delete_backup(&outside)
            .await
            .expect_err("outside")
            .code(),
        "invalid_backup"
    );
    assert_eq!(
        conn.restore(&outside).await.expect_err("outside").code(),
        "invalid_backup"
    );
    for item in listed {
        conn.delete_backup(&item).await.expect("delete");
    }
    assert_eq!(conn.list_backups().await.expect("list"), []);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn a_lost_answer_is_recovered_from_the_operation_record_without_updating_twice() {
    let _turn = TURN.lock().await;
    reset_akismet();
    reset_breaker().await;
    let (state, site) = paired().await;
    let conn = connection(&state, &site);
    let low_level = client(&state, &site);
    let backup = conn
        .backup(&BackupTarget::Plugin("akismet".into()))
        .await
        .expect("backup");
    let operation = format!("op-lost-{}", uuid::Uuid::now_v7());
    let request =
        json!({ "slug": "akismet", "backup_id": backup.location, "operation_id": operation });

    // Give up waiting almost at once, as a proxy that cuts long requests would.
    let lost = low_level
        .send(
            Method::POST,
            "/update/plugin",
            &[],
            Payload::Json(&request),
            Duration::from_millis(150),
        )
        .await
        .expect_err("the answer is lost");
    assert_eq!(lost.code(), "connector_timeout");

    // The site finished the update anyway, and its record says how it went.
    let recovered = conn
        .wait_for_operation(&operation, lost)
        .await
        .expect("recovered");
    assert_eq!(
        (recovered["success"].as_bool(), recovered["from"].as_str()),
        (Some(true), Some("5.5"))
    );
    let updated_to = recovered["to"].as_str().expect("to").to_owned();
    assert_ne!(updated_to, "5.5");

    // Sending the same operation again does not run it again: same stored answer.
    let again = low_level
        .post("/update/plugin", &request, READ_TIMEOUT)
        .await
        .expect("replayed operation");
    assert_eq!(
        again, recovered,
        "the stored result is returned, the update is not repeated"
    );
    let log = wp(&[
        "eval",
        "echo count(array_filter(FleetPress_Log::entries(), function($e){ return 'update_plugin' === $e['action']; }));",
        "--skip-themes",
    ]);
    assert!(log.parse::<u32>().expect("count") >= 1);

    // Nobody knows an operation that never reached the site.
    let unknown = low_level
        .get("/operation/op-never-sent-0001", &[])
        .await
        .expect_err("unknown operation");
    assert_eq!(unknown.code(), "connector_error");

    conn.restore(&backup).await.expect("put akismet 5.5 back");
    conn.delete_backup(&backup).await.expect("delete");
    reset_breaker().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn flushes_caches_installs_a_zip_and_updates_translations() {
    let _turn = TURN.lock().await;
    reset_breaker().await;
    let (state, site) = paired().await;
    let conn = connection(&state, &site);

    let caches = conn.flush_caches().await.expect("flush");
    assert_eq!(
        caches.flushed,
        ["object_cache"],
        "no cache plugins on the test site"
    );
    conn.clear_maintenance_mode()
        .await
        .expect("nothing to clear is fine");

    // Install (replace) a plugin from a zip file on this computer.
    let zip = repo().join("dev/fixtures/dist/fp-breaker-1.0.zip");
    let installed = conn
        .install_plugin_zip(&zip, true)
        .await
        .expect("install zip");
    assert!(installed.success, "{installed:?}");
    wait_for_status(200).await;
    let not_a_zip = repo().join("dev/setup.sh");
    assert_eq!(
        conn.install_plugin_zip(&not_a_zip, false)
            .await
            .expect_err("not a zip")
            .code(),
        "connector_error"
    );

    let translations = conn.update_translations().await.expect("translations");
    assert!(translations.success, "{translations:?}");

    // The site's activity log (shown in wp-admin) recorded what was done, with no secrets in it.
    let log = wp(&[
        "eval",
        "echo wp_json_encode(FleetPress_Log::entries());",
        "--skip-themes",
    ]);
    assert!(
        log.contains("plugin_install") && log.contains("cache_flush"),
        "{log}"
    );
    reset_breaker().await;
}

/// 7.5: a site on the released 0.1.0 connector is updated from the app to the bundled
/// version over the connector itself, stays paired, and its rescue helper follows.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn an_older_connector_is_updated_from_the_app_and_stays_paired() {
    let _turn = TURN.lock().await;
    let old = repo().join("dev/fixtures/dist/fleetpress-connector-0.1.0.zip");
    assert!(old.is_file(), "run ./dev/setup.sh to build {old:?}");
    let built = Command::new("node")
        .arg("scripts/build-connector.mjs")
        .current_dir(repo())
        .status()
        .expect("node");
    assert!(built.success());
    let bundled = repo().join("src-tauri/resources/fleetpress-connector.zip");

    wp(&[
        "plugin",
        "install",
        "/fixtures/dist/fleetpress-connector-0.1.0.zip",
        "--force",
        "--skip-plugins",
    ]);
    let rescue_version = || {
        wp(&[
            "eval",
            "echo get_file_data( WPMU_PLUGIN_DIR . '/fleetpress-rescue.php', array( 'v' => 'Version' ) )['v'];",
        ])
    };
    let (state, site) = paired().await;
    assert_eq!(site.connector_version.as_deref(), Some("0.1.0"));
    assert_eq!(
        rescue_version(),
        "0.1.0",
        "the old rescue helper is in place"
    );
    assert!(crate::sites::connector_update::is_outdated(&site));

    let report = crate::sites::connector_update::update(&state, &site.id, &bundled)
        .await
        .expect("update the connector");
    let bundled_version = crate::sites::connector_update::BUNDLED_VERSION;
    assert_eq!(report.connector_version.as_deref(), Some(bundled_version));
    assert!(report.capabilities.rescue, "rescue is still available");
    assert_eq!(
        wp(&[
            "plugin",
            "get",
            "fleetpress-connector",
            "--field=version",
            "--skip-plugins"
        ]),
        bundled_version
    );
    assert_eq!(
        rescue_version(),
        bundled_version,
        "the rescue helper followed"
    );

    // Still paired: another signed request works, and the site is no longer outdated.
    connection(&state, &site)
        .test()
        .await
        .expect("still paired");
    let site = db::sites::get(&state.db, &site.id).await.expect("site");
    assert!(!crate::sites::connector_update::is_outdated(&site));

    // Back to this repo's code for the other tests.
    copy_connector();
}

/// 8.6: the file endpoints refuse everything while file access is off; with it on they read
/// and write, still refuse wp-config.php (even asked directly), and refuse broken PHP.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn file_endpoints_work_only_when_switched_on_and_never_reach_secrets() {
    use crate::ai::paths;
    let _turn = TURN.lock().await;
    let (state, site) = paired().await;
    let connection = connection(&state, &site);
    wp(&[
        "eval",
        "file_put_contents( ABSPATH . 'wp-content/fp-ai-test.css', 'body{color:red}' ); file_put_contents( ABSPATH . 'wp-content/fp-ai-test.php', '<?php // ok' );",
        "--skip-plugins",
    ]);
    let css = paths::check_editable("wp-content/fp-ai-test.css").expect("path");
    let php = paths::check_editable("wp-content/fp-ai-test.php").expect("path");

    wp(&[
        "option",
        "update",
        "fleetpress_connector_file_access",
        "0",
        "--skip-plugins",
    ]);
    for error in [
        connection.read_file(&css).await.expect_err("off"),
        connection
            .write_file(&css, "x", "0")
            .await
            .expect_err("off"),
    ] {
        assert_eq!(error.code(), "file_access_off", "{error:?}");
    }

    wp(&[
        "option",
        "update",
        "fleetpress_connector_file_access",
        "1",
        "--skip-plugins",
    ]);
    let read = connection.read_file(&css).await.expect("read");
    assert_eq!(read.content, "body{color:red}");
    connection
        .write_file(&css, "body{color:blue}", &read.sha256)
        .await
        .expect("write");
    assert_eq!(
        connection.read_file(&css).await.expect("again").content,
        "body{color:blue}"
    );
    // A stale hash (the file changed meanwhile) is refused.
    assert!(
        connection
            .write_file(&css, "x{}", &read.sha256)
            .await
            .is_err()
    );

    // Asked directly, skipping the app's own check, the site still refuses secrets.
    let direct = client(&state, &site)
        .get("/files/read", &[("path", "wp-config.php")])
        .await
        .expect_err("wp-config.php");
    assert_eq!(direct.code(), "ai_path_refused", "{direct:?}");

    // Broken PHP is refused by the site's own syntax check, and the file is unchanged.
    let before = connection.read_file(&php).await.expect("php");
    let broken = connection
        .write_file(&php, "<?php echo 'x' }", &before.sha256)
        .await
        .expect_err("broken php");
    assert_eq!(broken.code(), "ai_validation_failed");
    assert_eq!(
        connection.read_file(&php).await.expect("php").content,
        "<?php // ok"
    );

    wp(&[
        "option",
        "update",
        "fleetpress_connector_file_access",
        "0",
        "--skip-plugins",
    ]);
    wp(&[
        "eval",
        "unlink( ABSPATH . 'wp-content/fp-ai-test.css' ); unlink( ABSPATH . 'wp-content/fp-ai-test.php' );",
        "--skip-plugins",
    ]);
}
