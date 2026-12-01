//! Integration tests against the `wp-ssh` docker site from `dev/`.
//!
//!   colima start && ./dev/setup.sh
//!   cargo test -p fleetpress --lib transport::ssh::live_tests -- --ignored
//!
//! They change the test site (update, break, restore), so they take turns.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use russh::keys::{Algorithm, PrivateKey};
use tokio::sync::Mutex;

use super::client::{ExecOutput, SshAuth, SshSession, SshTarget, scan_server_key};
use super::command::{RemotePath, Sh};
use super::site::{READ_TIMEOUT, SshSite, WpCli, phar_path};
use super::{discover, keys, setup, wpcli};
use crate::db::backups::BackupKind;
use crate::settings::CorePolicy;
use crate::sites::probe::probe;
use crate::transport::SiteConnection;
use crate::transport::types::{BackupTarget, BlockedReason};

const SITE_URL: &str = "http://localhost:8081";
const PASSWORD: &str = "fleetpress-dev";
const WP_PATH: &str = "/var/www/html";

/// One test at a time: they share one WordPress site.
pub(crate) static TURN: Mutex<()> = Mutex::const_new(());

fn target() -> SshTarget {
    SshTarget {
        host: "localhost".into(),
        port: 2222,
        user: "fleet".into(),
    }
}

fn dev_key() -> Arc<PrivateKey> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dev/.keys/fleet_ed25519");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("run ./dev/setup.sh first: {} is missing", path.display()));
    Arc::new(keys::parse_private(&text, None).expect("dev key"))
}

async fn fingerprint() -> String {
    scan_server_key("localhost", 2222)
        .await
        .expect("scan")
        .fingerprint
}

async fn session() -> Arc<SshSession> {
    let trusted = fingerprint().await;
    Arc::new(
        SshSession::connect(&target(), &SshAuth::Key(dev_key()), Some(&trusted))
            .await
            .expect("connect"),
    )
}

async fn site(wp_cli: WpCli) -> SshSite {
    SshSite::new(
        session().await,
        "live-test-site",
        RemotePath::parse(WP_PATH).expect("path"),
        wp_cli,
        false,
    )
}

async fn sh(session: &SshSession, command: &str) -> ExecOutput {
    session.exec(command, READ_TIMEOUT).await.expect("exec")
}

/// Waits for the home page to answer with `status` (PHP's opcache lags a couple of seconds).
async fn wait_for_status(status: u16) {
    for _ in 0..20 {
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
async fn reset_breaker(site: &SshSite) {
    let reinstall = site.wp_safe(|wp| {
        wp.flag("plugin")
            .flag("install")
            .flag("/fixtures/dist/fp-breaker-1.0.zip")
            .flag("--force")
            .flag("--activate")
    });
    site.run_ok(&reinstall, super::site::WORK_TIMEOUT)
        .await
        .expect("reinstall 1.0");
    let recheck = site.wp_safe(|wp| {
        wp.flag("eval")
            .arg("delete_site_transient('update_plugins'); wp_update_plugins();")
    });
    site.run_ok(&recheck, READ_TIMEOUT)
        .await
        .expect("recheck updates");
    wait_for_status(200).await;
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn server_identity_is_trusted_on_first_use_and_a_changed_key_blocks() {
    let _turn = TURN.lock().await;
    let key = scan_server_key("localhost", 2222).await.expect("scan");
    assert!(
        key.fingerprint.starts_with("SHA256:") && !key.key_type.is_empty(),
        "{key:?}"
    );
    assert_eq!(
        scan_server_key("localhost", 2222)
            .await
            .expect("scan again"),
        key,
        "the identity is stable"
    );

    let auth = SshAuth::Key(dev_key());
    let unknown = SshSession::connect(&target(), &auth, None)
        .await
        .expect_err("not trusted yet");
    assert_eq!(unknown.code(), "host_key_unknown");

    // What a changed (or impersonated) server looks like: the stored fingerprint no longer matches.
    let changed = SshSession::connect(
        &target(),
        &auth,
        Some("SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
    )
    .await
    .expect_err("blocked");
    assert_eq!(changed.code(), "host_key_changed");
    assert!(
        changed
            .payload()
            .detail
            .unwrap_or_default()
            .contains(&key.fingerprint)
    );

    SshSession::connect(&target(), &auth, Some(&key.fingerprint))
        .await
        .expect("trusted")
        .close()
        .await;

    let nobody_home = scan_server_key("localhost", 9)
        .await
        .expect_err("nothing listens on port 9");
    assert_eq!(nobody_home.code(), "ssh_unreachable");
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn runs_commands_with_output_exit_codes_input_and_timeouts() {
    let _turn = TURN.lock().await;
    let session = session().await;

    let hello = sh(&session, "printf 'out'; printf 'err' >&2; exit 3").await;
    assert_eq!(
        (hello.stdout.as_str(), hello.stderr.as_str(), hello.exit),
        ("out", "err", 3)
    );
    assert_eq!(
        hello.into_success().expect_err("exit 3").code(),
        "remote_command_failed"
    );

    // A hostile argument arrives as plain text.
    let hostile = "x'; touch /tmp/fleetpress-pwned; echo '$(id)";
    let echoed = sh(&session, &Sh::new("printf").arg("%s").arg(hostile).build()).await;
    assert_eq!(echoed.stdout, hostile);
    assert!(
        !sh(&session, "test -e /tmp/fleetpress-pwned")
            .await
            .succeeded(),
        "nothing was executed"
    );

    let piped = session
        .exec_with_input("wc -c", Some(b"12345"), READ_TIMEOUT)
        .await
        .expect("stdin");
    assert_eq!(piped.stdout.trim(), "5");

    let slow = session
        .exec("sleep 5", Duration::from_secs(1))
        .await
        .expect_err("too slow");
    assert_eq!(slow.code(), "remote_timeout");
    assert_eq!(
        sh(&session, "echo still-usable").await.stdout.trim(),
        "still-usable",
        "the connection survives a timeout"
    );

    // Several commands at once on one connection.
    let (a, b) = tokio::join!(
        session.exec("echo a", READ_TIMEOUT),
        session.exec("echo b", READ_TIMEOUT)
    );
    assert_eq!(
        (
            a.expect("a").stdout.trim().to_owned(),
            b.expect("b").stdout.trim().to_owned()
        ),
        ("a".into(), "b".into())
    );
    session.close().await;
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn a_key_the_server_does_not_know_is_refused_and_a_password_installs_it() {
    let _turn = TURN.lock().await;
    let trusted = fingerprint().await;
    let fresh = keys::generate().expect("generate");
    let private = Arc::new(PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("key"));
    let public = private.public_key().to_openssh().expect("public");
    assert!(fresh.public_key.starts_with("ssh-ed25519 "));

    let refused = SshSession::connect(
        &target(),
        &SshAuth::Key(Arc::clone(&private)),
        Some(&trusted),
    )
    .await
    .expect_err("unknown key");
    assert_eq!(refused.code(), "ssh_auth_failed");

    let wrong = SshSession::connect(
        &target(),
        &SshAuth::Password("not-the-password".into()),
        Some(&trusted),
    )
    .await
    .expect_err("wrong password");
    assert_eq!(wrong.code(), "ssh_password_rejected");

    // Option (b): the password is used once to add the key.
    let by_password = SshSession::connect(
        &target(),
        &SshAuth::Password(PASSWORD.into()),
        Some(&trusted),
    )
    .await
    .expect("password login");
    setup::install_public_key(&by_password, &public)
        .await
        .expect("install");
    setup::install_public_key(&by_password, &public)
        .await
        .expect("install twice");
    let lines = sh(
        &by_password,
        &format!("grep -cxF '{public}' ~/.ssh/authorized_keys"),
    )
    .await;
    assert_eq!(lines.stdout.trim(), "1", "the key is added once");
    let modes = sh(&by_password, "stat -c '%a' ~/.ssh ~/.ssh/authorized_keys").await;
    assert_eq!(
        modes.stdout.split_whitespace().collect::<Vec<_>>(),
        ["700", "600"]
    );
    by_password.close().await;

    let with_key = SshSession::connect(
        &target(),
        &SshAuth::Key(Arc::clone(&private)),
        Some(&trusted),
    )
    .await
    .expect("the new key logs in");
    assert_eq!(sh(&with_key, "whoami").await.stdout.trim(), "fleet");

    // Removing FleetPress from the server: the folder goes and this key stops working,
    // while the other key in the file (the dev key) still works.
    sh(
        &with_key,
        "mkdir -p ~/.fleetpress/backups && echo x > ~/.fleetpress/backups/marker",
    )
    .await;
    setup::remove_from_server(&with_key, &public)
        .await
        .expect("remove");
    with_key.close().await;
    let gone = SshSession::connect(&target(), &SshAuth::Key(private), Some(&trusted))
        .await
        .expect_err("key removed");
    assert_eq!(gone.code(), "ssh_auth_failed");
    let other = session().await;
    assert!(
        !sh(&other, "test -e ~/.fleetpress").await.succeeded(),
        "~/.fleetpress is gone"
    );
    other.close().await;
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites and internet access"]
async fn detects_the_server_installs_wp_cli_and_rejects_a_corrupted_download() {
    let _turn = TURN.lock().await;
    let session = session().await;

    let info = wpcli::inspect(&session).await.expect("inspect");
    assert!(
        info.php_version
            .as_deref()
            .is_some_and(|version| version.starts_with('8')),
        "{info:?}"
    );
    assert!(info.system_wp_cli.is_some() && !info.is_root, "{info:?}");
    assert_eq!(info.usable_wp_cli(), Some(WpCli::System));

    // A download that does not match the published checksum is deleted, not installed.
    sh(&session, "rm -rf ~/.fleetpress").await;
    let corrupted = wpcli::install_with_checksum(&session, &"0".repeat(128), false)
        .await
        .expect_err("mismatch");
    assert_eq!(corrupted.code(), "wp_cli_checksum_mismatch");
    assert!(
        !sh(
            &session,
            "test -e ~/.fleetpress/wp-cli.phar || test -e ~/.fleetpress/wp-cli.phar.download"
        )
        .await
        .succeeded()
    );

    // The real install: checksum fetched by this computer, file downloaded by the server.
    let version = wpcli::install(&session).await.expect("install");
    assert_eq!(version, wpcli::WP_CLI_VERSION);
    assert_eq!(
        wpcli::inspect(&session)
            .await
            .expect("inspect")
            .installed_wp_cli
            .as_deref(),
        Some(wpcli::WP_CLI_VERSION)
    );
    assert_eq!(
        sh(
            &session,
            &Sh::new("stat")
                .flag("-c")
                .flag("%a")
                .path(&phar_path())
                .build()
        )
        .await
        .stdout
        .trim(),
        "600"
    );

    // The installed phar runs WordPress commands just like the system `wp`.
    let with_phar = site(WpCli::Phar).await;
    let with_system = site(WpCli::System).await;
    let (phar, system) = (
        with_phar.test().await.expect("phar"),
        with_system.test().await.expect("system"),
    );
    assert_eq!(phar.wp_version, system.wp_version);
    assert_eq!(
        with_phar
            .inventory()
            .await
            .expect("inventory through the phar")
            .core
            .version,
        system.wp_version
    );
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn finds_the_wordpress_folder_and_matches_it_to_the_site_address() {
    let _turn = TURN.lock().await;
    let session = session().await;

    let found = discover::find_wordpress(&session, Some(WpCli::System), false, SITE_URL)
        .await
        .expect("find");
    let first = found.first().expect("at least one install");
    assert!(first.matches, "{found:?}");
    assert_eq!(first.site_url.as_deref(), Some(SITE_URL));
    // The same folder is reachable two ways (~/public_html is a link to /var/www/html).
    assert!(
        ["/var/www/html", "/home/fleet/public_html"].contains(&first.path.as_str()),
        "{found:?}"
    );

    let elsewhere = discover::find_wordpress(
        &session,
        Some(WpCli::System),
        false,
        "https://other.example",
    )
    .await
    .expect("find");
    assert!(elsewhere.iter().all(|candidate| !candidate.matches));
    let unmatched = discover::find_wordpress(&session, None, false, SITE_URL)
        .await
        .expect("find without wp-cli");
    assert!(
        !unmatched.is_empty()
            && unmatched
                .iter()
                .all(|candidate| candidate.site_url.is_none() && !candidate.matches)
    );

    for (folder, expected) in [
        (WP_PATH, true),
        ("~/public_html", true),
        ("/tmp", false),
        ("~/nowhere", false),
    ] {
        let path = RemotePath::parse(folder).expect("path");
        assert_eq!(
            discover::is_wordpress_folder(&session, &path)
                .await
                .expect("check"),
            expected,
            "{folder}"
        );
    }
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn reads_the_site_and_its_updates() {
    let _turn = TURN.lock().await;
    let site = site(WpCli::System).await;
    reset_breaker(&site).await;

    let report = site.test().await.expect("test");
    assert!(report.wp_version.starts_with("6.8"), "{report:?}");
    assert!(report.php_version.starts_with('8'));
    assert_eq!(
        (report.site_url.as_str(), report.multisite),
        (SITE_URL, false)
    );
    assert!(report.free_disk_kb.is_some_and(|free| free > 0));
    assert!(report.capabilities.db_backup && report.capabilities.rescue);

    let inventory = site.inventory().await.expect("inventory");
    assert!(!inventory.partial);
    assert!(inventory.core.version.starts_with("6.8"));
    assert!(
        inventory.core.update_version.is_some(),
        "the pinned image is behind: {:?}",
        inventory.core
    );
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
            breaker.version.as_str(),
            breaker.update_version.as_deref(),
            breaker.active
        ),
        ("1.0.0", Some("2.0.0"), true)
    );
    assert_eq!(breaker.name, "FP Breaker");
    assert!(plugin("classic-editor").has_installable_update());
    assert!(plugin("akismet").has_installable_update() && !plugin("akismet").active);
    let blocked = plugin("contact-form-7");
    assert_eq!(
        blocked.update_blocked_reason,
        Some(BlockedReason::Requirements)
    );
    assert!(blocked.update_version.is_some() && !blocked.has_installable_update());
    assert!(
        inventory
            .plugins
            .iter()
            .all(|plugin| plugin.slug != "fp-dev-updates"),
        "must-use plugins are not listed"
    );
    assert!(!inventory.themes.is_empty() && inventory.themes.iter().any(|theme| theme.active));
    assert!(inventory.updates_count() >= 4);
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn a_broken_update_is_rolled_back_from_its_backup() {
    let _turn = TURN.lock().await;
    let site = site(WpCli::System).await;
    reset_breaker(&site).await;
    let target = BackupTarget::Plugin("fp-breaker".into());

    let backup = site.backup(&target).await.expect("backup");
    assert_eq!(
        (
            backup.kind,
            backup.target.as_str(),
            backup.version.as_deref()
        ),
        (BackupKind::Plugin, "fp-breaker", Some("1.0.0"))
    );
    assert!(backup.size.is_some_and(|bytes| bytes > 100), "{backup:?}");

    // An update needs the backup of that same plugin.
    let other = site
        .backup(&BackupTarget::Plugin("akismet".into()))
        .await
        .expect("other backup");
    assert_eq!(
        site.update_plugin("fp-breaker", Some(&other))
            .await
            .expect_err("wrong backup")
            .code(),
        "internal"
    );

    let update = site
        .update_plugin("fp-breaker", Some(&backup))
        .await
        .expect("update");
    assert!(update.success, "{update:?}");
    assert_eq!(
        (update.from.as_deref(), update.to.as_deref()),
        (Some("1.0.0"), Some("2.0.0"))
    );
    wait_for_status(500).await;
    assert!(
        !probe(SITE_URL).await.reachable,
        "version 2.0 breaks the site"
    );

    // WordPress cannot load the broken plugin, yet the inventory still comes back.
    let while_broken = site.inventory().await.expect("inventory while broken");
    assert!(while_broken.partial, "read with plugins switched off");
    assert!(
        while_broken
            .plugins
            .iter()
            .any(|plugin| plugin.slug == "fp-breaker" && plugin.version == "2.0.0")
    );

    site.restore(&backup).await.expect("restore");
    wait_for_status(200).await;
    let after = site.inventory().await.expect("inventory after restore");
    let breaker = after
        .plugins
        .iter()
        .find(|plugin| plugin.slug == "fp-breaker")
        .expect("still installed");
    assert_eq!(
        (breaker.version.as_str(), breaker.active),
        ("1.0.0", true),
        "back on 1.0 and still active"
    );
    assert!(!after.partial);

    // A restore from a damaged archive must not remove the working plugin.
    let damaged_name = backup.location.replace("@1.0.0@", "@9.9.9@");
    let dir = site.backups_dir().expect("dir");
    let damage = Sh::new("printf")
        .arg("not a tar file")
        .write_to(&dir.join(&damaged_name).expect("path"))
        .build();
    site.run_ok(&damage, READ_TIMEOUT)
        .await
        .expect("write damaged file");
    let damaged = crate::transport::types::BackupRef {
        location: damaged_name,
        version: Some("9.9.9".into()),
        ..backup.clone()
    };
    assert_eq!(
        site.restore(&damaged).await.expect_err("damaged").code(),
        "restore_failed"
    );
    wait_for_status(200).await;

    // Backups can be listed and deleted.
    let listed = site.list_backups().await.expect("list");
    assert!(
        listed
            .iter()
            .any(|item| item.location == backup.location && item.size == backup.size),
        "{listed:?}"
    );
    for item in &listed {
        site.delete_backup(item).await.expect("delete");
    }
    assert_eq!(site.list_backups().await.expect("list"), []);
    let outside = crate::transport::types::BackupRef {
        location: "../../.ssh/authorized_keys".into(),
        ..backup
    };
    assert_eq!(
        site.delete_backup(&outside)
            .await
            .expect_err("outside")
            .code(),
        "invalid_backup"
    );
    reset_breaker(&site).await;
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn rescue_switches_off_a_plugin_while_the_site_is_down() {
    let _turn = TURN.lock().await;
    let site = site(WpCli::System).await;
    reset_breaker(&site).await;

    let backup = site
        .backup(&BackupTarget::Plugin("fp-breaker".into()))
        .await
        .expect("backup");
    assert!(
        site.update_plugin("fp-breaker", Some(&backup))
            .await
            .expect("update")
            .success
    );
    wait_for_status(500).await;

    site.rescue_disable_plugin("fp-breaker")
        .await
        .expect("rescue");
    wait_for_status(200).await;
    let inventory = site.inventory().await.expect("inventory");
    let breaker = inventory
        .plugins
        .iter()
        .find(|plugin| plugin.slug == "fp-breaker")
        .expect("still installed");
    assert!(!breaker.active, "switched off, not deleted");

    // Rescue by restoring also works while WordPress is down.
    let activate = site.wp_safe(|wp| wp.flag("plugin").flag("activate").flag("fp-breaker"));
    site.run(&activate, READ_TIMEOUT)
        .await
        .expect("activate the broken version again");
    wait_for_status(500).await;
    site.rescue_restore(&backup).await.expect("rescue restore");
    wait_for_status(200).await;

    assert_eq!(
        site.rescue_disable_plugin("x; rm -rf /")
            .await
            .expect_err("bad slug")
            .code(),
        "internal"
    );
    site.delete_backup(&backup).await.expect("delete");
    reset_breaker(&site).await;
}

#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn backs_up_the_database_themes_and_clears_maintenance_mode() {
    let _turn = TURN.lock().await;
    let site = site(WpCli::System).await;

    let database = site
        .backup(&BackupTarget::Database)
        .await
        .expect("database backup");
    assert_eq!(database.kind, BackupKind::Db);
    assert!(
        database.location.ends_with(".sql.gz") && database.size.is_some_and(|bytes| bytes > 1000),
        "{database:?}"
    );
    let dump = site
        .backups_dir()
        .expect("dir")
        .join(&database.location)
        .expect("path");
    let peek = Sh::new("gunzip")
        .flag("-c")
        .path(&dump)
        .pipe(Sh::new("grep").flag("-c").arg("CREATE TABLE"))
        .build();
    assert!(
        site.run_ok(&peek, READ_TIMEOUT)
            .await
            .expect("peek")
            .stdout
            .trim()
            .parse::<u32>()
            .unwrap_or(0)
            > 5
    );

    // The dump can be imported again, and WordPress still works afterwards.
    site.restore(&database).await.expect("database restore");
    assert_eq!(site.test().await.expect("test").site_url, SITE_URL);

    let inventory = site.inventory().await.expect("inventory");
    let theme = inventory
        .themes
        .iter()
        .find(|theme| theme.active)
        .expect("an active theme");
    let theme_backup = site
        .backup(&BackupTarget::Theme(theme.slug.clone()))
        .await
        .expect("theme backup");
    assert_eq!(
        (theme_backup.kind, theme_backup.version.as_deref()),
        (BackupKind::Theme, Some(theme.version.as_str()))
    );
    site.restore(&theme_backup).await.expect("theme restore");
    wait_for_status(200).await;

    let missing = site
        .backup(&BackupTarget::Plugin("no-such-plugin".into()))
        .await
        .expect_err("missing plugin");
    assert_eq!(missing.code(), "backup_failed");

    // A stuck maintenance file takes the site down until it is cleared.
    let maintenance = Sh::new("printf")
        .arg("<?php $upgrading = time();")
        .write_to(&RemotePath::parse("/var/www/html/.maintenance").expect("path"))
        .build();
    site.run_ok(&maintenance, READ_TIMEOUT)
        .await
        .expect("create .maintenance");
    wait_for_status(503).await;
    site.clear_maintenance_mode().await.expect("clear");
    wait_for_status(200).await;

    let caches = site.flush_caches().await.expect("flush");
    assert_eq!(
        caches.flushed,
        ["object_cache"],
        "no cache plugins are installed on the test site"
    );

    let wrong_backup = site
        .update_core(CorePolicy::None, &theme_backup)
        .await
        .expect_err("needs a database backup");
    assert_eq!(wrong_backup.code(), "internal");
    let off = site
        .update_core(CorePolicy::None, &database)
        .await
        .expect("core updates off");
    assert!(
        off.success && off.from == off.to,
        "nothing changes when core updates are switched off"
    );

    for backup in site.list_backups().await.expect("list") {
        site.delete_backup(&backup).await.expect("delete");
    }
}

/// The whole wizard, as the app runs it: server details → trust → key → WP-CLI →
/// WordPress folder → test → inventory → remove from server. Both key-install options.
#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn the_wizard_connects_a_site_with_either_way_of_installing_the_key() {
    use super::wizard::{self, HostKeyStatus, ServerDetails};
    use crate::db::sites::ConnectionStatus;
    use crate::db::{self, Db};
    use crate::secrets::MemoryStore;
    use crate::sites::{self, CreateSite, connect};
    use crate::state::AppState;
    use crate::transport::ConnectionMode;

    let _turn = TURN.lock().await;
    reset_breaker(&site(WpCli::System).await).await;
    let state = AppState::with(
        Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    let (db, secrets, pool) = (&state.db, state.secrets.as_ref(), state.ssh.as_ref());
    let created = sites::create(
        db,
        CreateSite {
            name: "Dev SSH site".into(),
            url: SITE_URL.into(),
            connection_mode: ConnectionMode::Ssh,
            tags: vec![],
            notes: String::new(),
            ssh_host: None,
            ssh_port: None,
            ssh_user: None,
            wp_path: None,
        },
    )
    .await
    .expect("site");
    let id = created.id.as_str();

    // Nothing is set up yet: testing says so and leaves the site "not connected yet".
    assert_eq!(
        connect::test(&state, id)
            .await
            .expect_err("not set up")
            .code(),
        "ssh_not_configured"
    );
    assert_eq!(
        db::sites::get(db, id)
            .await
            .expect("site")
            .connection_status,
        ConnectionStatus::Pending
    );

    // Step 1: server details.
    let server = ServerDetails {
        host: "localhost".into(),
        port: 2222,
        user: "fleet".into(),
        key_id: None,
    };
    wizard::save_server(db, secrets, pool, id, &server)
        .await
        .expect("save server");
    let key = wizard::public_key(db, secrets, id)
        .await
        .expect("public key");

    // Step 2: the server is new, and nothing connects until the user trusts it.
    let scan = wizard::scan_host(db, id).await.expect("scan");
    assert_eq!(scan.status, HostKeyStatus::New);
    assert_eq!(
        wizard::check_server(db, secrets, pool, id)
            .await
            .expect_err("not trusted")
            .code(),
        "host_key_unknown"
    );
    let not_what_was_shown = wizard::trust_host(db, pool, id, "SHA256:somethingelse", false)
        .await
        .expect_err("different key");
    assert_eq!(not_what_was_shown.code(), "host_key_changed");
    assert_eq!(
        wizard::trust_host(db, pool, id, &scan.fingerprint, false)
            .await
            .expect("trust")
            .status,
        HostKeyStatus::Trusted
    );
    assert_eq!(
        wizard::scan_host(db, id).await.expect("scan").status,
        HostKeyStatus::Trusted
    );

    // Step 3, option (b): the SSH password, used once.
    assert_eq!(
        wizard::check_server(db, secrets, pool, id)
            .await
            .expect_err("key not installed")
            .code(),
        "ssh_auth_failed"
    );
    assert_eq!(
        wizard::install_key_with_password(db, secrets, id, "wrong")
            .await
            .expect_err("wrong")
            .code(),
        "ssh_password_rejected"
    );
    wizard::install_key_with_password(db, secrets, id, PASSWORD)
        .await
        .expect("install with password");
    let info = wizard::check_server(db, secrets, pool, id)
        .await
        .expect("the key now logs in");
    assert!(info.php_version.is_some() && info.system_wp_cli.is_some());

    // Step 4: find WordPress, pick it.
    let found = wizard::find_wordpress(db, secrets, pool, id)
        .await
        .expect("find");
    let best = found.first().expect("an install");
    assert!(best.matches, "{found:?}");
    assert_eq!(
        wizard::choose_wordpress(db, secrets, pool, id, "/tmp")
            .await
            .expect_err("not wordpress")
            .code(),
        "not_wordpress"
    );
    assert_eq!(
        wizard::choose_wordpress(db, secrets, pool, id, "../etc")
            .await
            .expect_err("bad path")
            .code(),
        "invalid_wp_path"
    );
    let chosen = wizard::choose_wordpress(db, secrets, pool, id, &best.path)
        .await
        .expect("choose");
    assert_eq!(
        (chosen.wp_path.as_deref(), chosen.wp_cli_cmd.as_deref()),
        (Some(best.path.as_str()), Some("wp"))
    );

    // Step 5: test the connection, then read the updates.
    let report = connect::test(&state, id).await.expect("test connection");
    assert_eq!(
        (report.site_url.as_str(), report.multisite),
        (SITE_URL, false)
    );
    let connected = db::sites::get(db, id).await.expect("site");
    assert_eq!(connected.connection_status, ConnectionStatus::Connected);
    assert!(
        connected.wp_version.is_some()
            && connected.php_version.is_some()
            && connected.capabilities.is_some()
    );

    let with_inventory = connect::refresh_inventory(&state, id)
        .await
        .expect("inventory");
    assert!(
        with_inventory.updates_count >= 4 && with_inventory.inventory_checked_at.is_some(),
        "{}",
        with_inventory.updates_count
    );
    let stored: crate::transport::types::Inventory =
        serde_json::from_value(with_inventory.inventory.expect("stored")).expect("typed");
    assert!(
        stored
            .plugins
            .iter()
            .any(|plugin| plugin.slug == "fp-breaker"
                && plugin.update_version.as_deref() == Some("2.0.0"))
    );

    // Backups: keep the newest two of each, as the retention setting says.
    let connection = connect::open(&state, &connected).await.expect("open");
    for _ in 0..3 {
        connection
            .backup(&BackupTarget::Plugin("akismet".into()))
            .await
            .expect("backup");
    }
    crate::settings::update(
        db,
        &crate::settings::SettingsPatch {
            backup_retention: Some(2),
            ..Default::default()
        },
    )
    .await
    .expect("setting");
    assert_eq!(connect::clean_backups(&state, id).await.expect("clean"), 1);
    assert_eq!(
        connect::list_backups(&state, id).await.expect("list").len(),
        2
    );

    // A changed server key blocks everything, until the user explicitly replaces it.
    db::known_hosts::forget(db, "localhost", 2222)
        .await
        .expect("forget");
    db::known_hosts::trust(
        db,
        "localhost",
        2222,
        "ssh-ed25519",
        "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
    )
    .await
    .expect("pretend the key changed");
    pool.forget(id).await;
    let scan = wizard::scan_host(db, id).await.expect("scan");
    assert_eq!(scan.status, HostKeyStatus::Changed);
    assert!(scan.trusted_fingerprint.is_some());
    assert_eq!(
        connect::test(&state, id).await.expect_err("blocked").code(),
        "host_key_changed"
    );
    assert_eq!(
        db::sites::get(db, id)
            .await
            .expect("site")
            .connection_status,
        ConnectionStatus::Error
    );
    assert_eq!(
        wizard::trust_host(db, pool, id, &scan.fingerprint, false)
            .await
            .expect_err("never automatic")
            .code(),
        "host_key_changed"
    );
    wizard::trust_host(db, pool, id, &scan.fingerprint, true)
        .await
        .expect("explicit replace");
    connect::test(&state, id).await.expect("works again");

    // "Remove FleetPress from this server": backups and WP-CLI folder go, the key stops working.
    let removed = wizard::remove_from_server(db, secrets, pool, id)
        .await
        .expect("remove");
    assert_eq!(
        (removed.connection_status, removed.wp_path),
        (ConnectionStatus::Pending, None)
    );
    assert_eq!(
        wizard::check_server(db, secrets, pool, id)
            .await
            .expect_err("key removed")
            .code(),
        "ssh_auth_failed"
    );
    let admin = session().await;
    assert!(!sh(&admin, "test -e ~/.fleetpress").await.succeeded());

    // Step 3, option (a): the user pastes the public key in their hosting panel.
    // Here the "panel" is the dev key appending the line, exactly as shown in the app.
    let paste = Sh::new("printf")
        .arg("%s\n")
        .arg(&key.public_key)
        .append_to(&RemotePath::home(".ssh/authorized_keys"))
        .build();
    admin
        .exec(&paste, READ_TIMEOUT)
        .await
        .expect("paste")
        .into_success()
        .expect("pasted");
    wizard::check_server(db, secrets, pool, id)
        .await
        .expect("the pasted key logs in");
    wizard::choose_wordpress(db, secrets, pool, id, "~/public_html")
        .await
        .expect("choose by home path");
    connect::test(&state, id).await.expect("connected again");

    // Deleting the site closes its connection and leaves the server tidy for other tests.
    wizard::remove_from_server(db, secrets, pool, id)
        .await
        .expect("cleanup");
    sites::delete(db, secrets, id).await.expect("delete");
    admin.close().await;
}

/// A damaged database backup is refused before anything is imported, and leaves no
/// half-written files behind.
#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn a_damaged_database_backup_is_refused_and_partial_files_are_never_listed() {
    let _turn = TURN.lock().await;
    let site = site(WpCli::System).await;
    let database = site
        .backup(&BackupTarget::Database)
        .await
        .expect("database backup");
    let dir = site.backups_dir().expect("dir");
    let dump = dir.join(&database.location).expect("path");

    // Cut the archive short, as a full disk or an interrupted copy would.
    let truncate = Sh::new("truncate")
        .flag("-s")
        .arg("2000")
        .path(&dump)
        .build();
    site.run_ok(&truncate, READ_TIMEOUT)
        .await
        .expect("truncate");
    let posts_before = site
        .run_ok(
            &site.wp_safe(|wp| wp.flag("post").flag("list").flag("--format=count")),
            READ_TIMEOUT,
        )
        .await
        .expect("count")
        .stdout;

    let error = site.restore(&database).await.expect_err("damaged archive");
    assert_eq!(error.code(), "restore_failed", "{error:?}");
    let posts_after = site
        .run_ok(
            &site.wp_safe(|wp| wp.flag("post").flag("list").flag("--format=count")),
            READ_TIMEOUT,
        )
        .await
        .expect("count")
        .stdout;
    assert_eq!(posts_before, posts_after, "nothing was imported");

    // A partial file left in the folder is not offered as a backup.
    let partial = dir
        .join(".partial-plugin@akismet@5.5@20261201T000000000Z.tgz")
        .expect("path");
    site.run_ok(&Sh::new("touch").path(&partial).build(), READ_TIMEOUT)
        .await
        .expect("touch");
    let listed = site.list_backups().await.expect("list");
    assert!(
        listed
            .iter()
            .all(|backup| !backup.location.starts_with(".partial-")),
        "{listed:?}"
    );
    site.run_ok(
        &Sh::new("rm").flag("-f").path(&partial).path(&dump).build(),
        READ_TIMEOUT,
    )
    .await
    .expect("clean up");
}

/// 8.6: over SSH, files inside the site can be read and replaced, a symlink that leads out
/// of the site is refused, and PHP is syntax-checked on the server.
#[tokio::test]
#[ignore = "needs the dev/ docker sites"]
async fn files_are_read_and_written_inside_the_site_only() {
    use crate::ai::paths;
    use crate::transport::SiteConnection;
    let _turn = TURN.lock().await;
    let site = site(WpCli::System).await;
    let content = RemotePath::parse(WP_PATH)
        .expect("path")
        .join("wp-content")
        .expect("dir");
    let css_file = content.join("fp-ai-test.css").expect("file");
    let link = content.join("fp-ai-link.css").expect("file");
    site.run_ok(
        &Sh::new("printf")
            .arg("body{color:red}")
            .write_to(&css_file)
            .and(
                Sh::new("ln")
                    .flag("-sf")
                    .path(&RemotePath::parse("/etc/passwd").expect("path"))
                    .path(&link),
            )
            .build(),
        READ_TIMEOUT,
    )
    .await
    .expect("prepare");

    let css = paths::check_editable("wp-content/fp-ai-test.css").expect("path");
    let read = site.read_file(&css).await.expect("read");
    assert_eq!(read.content, "body{color:red}");
    site.write_file(&css, "body{color:blue}", &read.sha256)
        .await
        .expect("write");
    assert_eq!(
        site.read_file(&css).await.expect("again").content,
        "body{color:blue}"
    );
    assert!(
        site.write_file(&css, "x{}", &read.sha256).await.is_err(),
        "stale hash"
    );

    let escape = paths::check("wp-content/fp-ai-link.css").expect("looks fine");
    assert_eq!(
        site.read_file(&escape)
            .await
            .expect_err("symlink out")
            .code(),
        "ai_path_refused"
    );

    assert_eq!(
        site.lint_php("<?php echo 'ok';").await.expect("lint"),
        Some(true)
    );
    assert_eq!(
        site.lint_php("<?php echo 'x' }").await.expect("lint"),
        Some(false)
    );

    site.run_ok(
        &Sh::new("rm").flag("-f").path(&css_file).path(&link).build(),
        READ_TIMEOUT,
    )
    .await
    .expect("clean up");
}
