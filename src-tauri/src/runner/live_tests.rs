//! A real run over both docker test sites, one per connection mode.
//!
//!     ./dev/setup.sh
//!     cargo test -p fleetpress --lib -- --ignored runner::live_tests
//!
//! This is the Phase 5 exit check: the same runner updates a site over SSH and a site
//! through the Connector plugin, and puts FP Breaker 1.0 back on both after 2.0 breaks them.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::db::runs::{RunKind, RunTarget};
use crate::db::sites::Site;
use crate::health::{HttpHealth, Level};
use crate::secrets::MemoryStore;
use crate::sites::probe::probe;
use crate::sites::{self, CreateSite, connect};
use crate::state::AppState;
use crate::transport::ConnectionMode;
use crate::transport::connector::pair;
use crate::transport::ssh::wizard::{self, ServerDetails};

pub(crate) const SSH: (&str, &str, &str) = ("wp-ssh", "fleet", "http://localhost:8081");
pub(crate) const PLUGIN: (&str, &str, &str) = ("wp-plugin", "www-data", "http://localhost:8082");

/// Runs WP-CLI inside a site's container: the test's "administrator".
pub(crate) fn wp(site: (&str, &str, &str), args: &[&str]) -> String {
    crate::transport::connector::live_tests::sync_connector();
    let output = Command::new("docker")
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .args([
            "compose",
            "-f",
            "dev/docker-compose.yml",
            "exec",
            "-T",
            "-u",
            site.1,
            "-w",
            "/var/www/html",
        ])
        .args(["-e", "WP_CLI_CACHE_DIR=/tmp/wp-cli-cache", site.0, "wp"])
        .args(args)
        .arg("--skip-plugins")
        .output()
        .expect("docker compose is available; run ./dev/setup.sh first");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn version(site: (&str, &str, &str), plugin: &str) -> String {
    wp(site, &["plugin", "get", plugin, "--field=version"])
}

pub(crate) async fn wait_for_status(site: (&str, &str, &str), status: u16) {
    for _ in 0..30 {
        if probe(site.2).await.status == Some(status) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!("{} never answered {status}", site.2);
}

/// Back to what ./dev/setup.sh leaves: old plugins with updates on offer, FP Breaker on the working 1.0.
async fn reset(site: (&str, &str, &str)) {
    wp(
        site,
        &[
            "plugin",
            "install",
            "/fixtures/dist/fp-breaker-1.0.zip",
            "--force",
            "--activate",
        ],
    );
    wp(
        site,
        &[
            "plugin",
            "install",
            "/fixtures/dist/fp-loadfatal-1.0.zip",
            "--force",
            "--activate",
        ],
    );
    wp(
        site,
        &["plugin", "install", "akismet", "--version=5.5", "--force"],
    );
    wp(
        site,
        &[
            "plugin",
            "install",
            "classic-editor",
            "--version=1.6.3",
            "--force",
            "--activate",
        ],
    );
    wp(
        site,
        &[
            "eval",
            "delete_site_transient('update_plugins'); wp_update_plugins();",
        ],
    );
    wait_for_status(site, 200).await;
}

fn new_site(name: &str, url: &str, mode: ConnectionMode) -> CreateSite {
    CreateSite {
        name: name.into(),
        url: url.into(),
        connection_mode: mode,
        tags: vec![],
        notes: String::new(),
        ssh_host: None,
        ssh_port: None,
        ssh_user: None,
        wp_path: None,
    }
}

/// Connects the SSH site the way the wizard does.
pub(crate) async fn connect_ssh(state: &AppState) -> Site {
    let (db, secrets, pool) = (&state.db, state.secrets.as_ref(), state.ssh.as_ref());
    let site = sites::create(db, new_site("SSH site", SSH.2, ConnectionMode::Ssh))
        .await
        .expect("site");
    let id = site.id.as_str();
    let server = ServerDetails {
        host: "localhost".into(),
        port: 2222,
        user: "fleet".into(),
        key_id: None,
    };
    wizard::save_server(db, secrets, pool, id, &server)
        .await
        .expect("server");
    let scan = wizard::scan_host(db, id).await.expect("scan");
    wizard::trust_host(db, pool, id, &scan.fingerprint, false)
        .await
        .expect("trust");
    wizard::install_key_with_password(db, secrets, id, "fleetpress-dev")
        .await
        .expect("key");
    wizard::check_server(db, secrets, pool, id)
        .await
        .expect("server check");
    wizard::choose_wordpress(db, secrets, pool, id, "/var/www/html")
        .await
        .expect("folder");
    connect::test(state, id).await.expect("test ssh");
    crate::db::sites::get(db, id).await.expect("site")
}

/// Connects the plugin site with a pairing code, as an administrator would create one.
pub(crate) async fn connect_plugin(state: &AppState) -> Site {
    wp(PLUGIN, &["transient", "delete", "--all"]);
    wp(PLUGIN, &["plugin", "activate", "fleetpress-connector"]);
    // Creating a code needs the connector loaded, so this one call runs with plugins.
    let output = Command::new("docker")
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .args([
            "compose",
            "-f",
            "dev/docker-compose.yml",
            "exec",
            "-T",
            "-u",
            PLUGIN.1,
            "-w",
            "/var/www/html",
        ])
        .args([
            "-e",
            "WP_CLI_CACHE_DIR=/tmp/wp-cli-cache",
            PLUGIN.0,
            "wp",
            "eval",
            "echo FleetPress_Pairing::create_code(1);",
            "--skip-themes",
        ])
        .output()
        .expect("docker");
    let code = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    assert_eq!(code.len(), 8, "could not create a pairing code: {code:?}");
    let site = sites::create(
        &state.db,
        new_site("Plugin site", PLUGIN.2, ConnectionMode::Connector),
    )
    .await
    .expect("site");
    pair::pair(&state.db, state.secrets.as_ref(), &site.id, &code)
        .await
        .expect("pair");
    connect::test(state, &site.id).await.expect("test plugin");
    crate::db::sites::get(&state.db, &site.id)
        .await
        .expect("site")
}

/// Records log keys; can press Stop when a given message appears.
#[derive(Default)]
struct Watcher {
    keys: Mutex<Vec<String>>,
    stop_on: Option<&'static str>,
    stop: Arc<AtomicBool>,
}

impl RunEvents for Watcher {
    fn log(&self, log: &RunLog) {
        let key = log.key.clone().unwrap_or_default();
        if self.stop_on == Some(key.as_str()) {
            self.stop.store(true, Ordering::SeqCst);
        }
        self.keys.lock().expect("lock").push(key);
    }
    fn site(&self, _: &RunSite) {}
    fn finished(&self, _: &Run) {}
}

const PLUGINS_ONLY: RunOptions = RunOptions {
    check_only: false,
    include_core: false,
    include_themes: false,
    include_translations: false,
    update_anyway: false,
    test_sites_first: false,
};

async fn run(
    state: &AppState,
    sites: &[&Site],
    stop_on: Option<&'static str>,
) -> (Run, Vec<RunSite>, Vec<String>) {
    let stop = Arc::new(AtomicBool::new(false));
    let events = Arc::new(Watcher {
        keys: Mutex::default(),
        stop_on,
        stop: Arc::clone(&stop),
    });
    let runner = Runner {
        db: state.db.clone(),
        connections: Arc::new(state.clone()),
        health: Arc::new(HttpHealth::default()),
        events: events.clone(),
        stop,
        timing: Timing::default(),
    };
    let targets: Vec<RunTarget> = sites
        .iter()
        .map(|site| RunTarget {
            site_id: site.id.clone(),
            site_name: site.name.clone(),
        })
        .collect();
    let options = serde_json::to_value(PLUGINS_ONLY).expect("options");
    let created = runs::create(&state.db, RunKind::Update, &options, &targets)
        .await
        .expect("create");
    let finished = runner.run(&created.id).await.expect("run");
    let rows = runs::sites(&state.db, &finished.id).await.expect("rows");
    for log in run_logs::list(&state.db, &finished.id, None)
        .await
        .expect("logs")
    {
        if matches!(log.level, LogLevel::Warning | LogLevel::Error) {
            eprintln!(
                "[{:?}] {} :: {}",
                log.level,
                log.message,
                log.detail.unwrap_or_default()
            );
        }
    }
    let keys = events.keys.lock().expect("lock").clone();
    (finished, rows, keys)
}

fn changes(row: &RunSite) -> Vec<(String, Outcome, Option<String>)> {
    let changes: Vec<Change> =
        serde_json::from_value(row.changes.clone().expect("changes")).expect("changes");
    changes
        .into_iter()
        .map(|change| (change.slug, change.outcome, change.reason))
        .collect()
}

fn outcome_of(row: &RunSite, slug: &str) -> Option<(Outcome, Option<String>)> {
    changes(row)
        .into_iter()
        .find(|(name, _, _)| name == slug)
        .map(|(_, outcome, reason)| (outcome, reason))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn one_run_updates_a_site_in_each_mode_and_rolls_back_the_plugin_that_breaks_them() {
    // Both sites are shared with the other live tests.
    let _ssh = crate::transport::ssh::live_tests::TURN.lock().await;
    let _plugin = crate::transport::connector::live_tests::TURN.lock().await;
    reset(SSH).await;
    reset(PLUGIN).await;

    let state = AppState::with(
        crate::db::Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    let ssh = connect_ssh(&state).await;
    let plugin = connect_plugin(&state).await;

    // ---- 1. The mixed run ----------------------------------------------------------
    let (finished, rows, keys) = run(&state, &[&ssh, &plugin], None).await;
    for (row, site) in rows.iter().zip([SSH, PLUGIN]) {
        let all = changes(row);
        assert_eq!(
            outcome_of(row, "fp-breaker"),
            Some((Outcome::RolledBack, Some("broke_site".into()))),
            "{}: {all:?}",
            site.0
        );
        assert_eq!(
            outcome_of(row, "akismet"),
            Some((Outcome::Updated, None)),
            "{}: {all:?}",
            site.0
        );
        assert_eq!(
            outcome_of(row, "classic-editor"),
            Some((Outcome::Updated, None)),
            "{}: {all:?}",
            site.0
        );
        assert_eq!(
            outcome_of(row, "contact-form-7"),
            Some((Outcome::Blocked, Some("requirements".into()))),
            "{}: {all:?}",
            site.0
        );
        assert_eq!(row.status, RunStatus::Partial, "{}", site.0);

        // On the site itself: updated plugins are new, FP Breaker is back on 1.0, the site loads.
        assert_eq!(version(site, "fp-breaker"), "1.0.0", "{}", site.0);
        assert_ne!(version(site, "akismet"), "5.5", "{}", site.0);
        assert_ne!(version(site, "classic-editor"), "1.6.3", "{}", site.0);
        assert_eq!(probe(site.2).await.status, Some(200), "{}", site.0);
        let after: crate::health::HealthReport =
            serde_json::from_value(row.after_health.clone().expect("after")).expect("health");
        assert_ne!(after.level, Level::Fail, "{}", site.0);
    }
    assert_eq!(finished.status, RunStatus::Partial);
    assert!(
        keys.contains(&"rolledBack".to_owned()),
        "SSH mode restores from the app"
    );
    assert!(
        keys.contains(&"rolledBackBySite".to_owned())
            || keys.iter().filter(|key| *key == "rolledBack").count() == 2,
        "plugin mode rolls back too"
    );
    let summary = finished.summary.expect("summary");
    assert_eq!(
        (
            summary["updated"].as_u64(),
            summary["rolledBack"].as_u64(),
            summary["blocked"].as_u64()
        ),
        // Put back in each mode: FP Breaker and FP Load Fatal.
        (Some(4), Some(4), Some(2))
    );
    for site in [&ssh, &plugin] {
        let now = crate::db::sites::get(&state.db, &site.id)
            .await
            .expect("site");
        assert_eq!(
            (now.locked_by_run_id, now.needs_attention),
            (None, None),
            "{}",
            site.name
        );
        let recorded = crate::db::backups::list_for_site(&state.db, &site.id)
            .await
            .expect("backups");
        assert_eq!(
            recorded.len(),
            // classic-editor, FP Breaker and FP Load Fatal (akismet is switched off).
            4,
            "one backup per attempted update on {}",
            site.name
        );
    }

    // ---- 2. A locked site and an unhealthy site are both left alone --------------------
    reset(SSH).await;
    reset(PLUGIN).await;
    assert!(
        crate::db::sites::try_lock(&state.db, &ssh.id, "another-run")
            .await
            .expect("lock")
    );
    wp(
        PLUGIN,
        &[
            "plugin",
            "install",
            "/fixtures/dist/fp-breaker-2.0.zip",
            "--force",
        ],
    );
    wait_for_status(PLUGIN, 500).await;
    let (finished, rows, keys) = run(&state, &[&ssh, &plugin], None).await;
    assert_eq!(
        (rows[0].status, rows[1].status, finished.status),
        (RunStatus::Skipped, RunStatus::Skipped, RunStatus::Skipped)
    );
    assert_eq!(rows[1].error.as_deref(), Some("unhealthy_before"));
    assert!(keys.contains(&"locked".to_owned()) && keys.contains(&"healthBeforeFail".to_owned()));
    assert_eq!(
        (version(SSH, "akismet"), version(PLUGIN, "akismet")),
        ("5.5".to_owned(), "5.5".to_owned()),
        "nothing was updated"
    );
    crate::db::sites::unlock(&state.db, &ssh.id, "another-run")
        .await
        .expect("unlock");
    reset(PLUGIN).await;

    // ---- 3. Stop: the plugin being updated finishes, nothing after it starts -----------
    let (finished, rows, _) = run(&state, &[&ssh, &plugin], Some("updated")).await;
    assert_eq!(
        (rows[0].status, rows[1].status, finished.status),
        (RunStatus::Stopped, RunStatus::Stopped, RunStatus::Stopped)
    );
    assert_eq!(
        changes(&rows[0])
            .iter()
            .filter(|(_, outcome, _)| *outcome == Outcome::Updated)
            .count(),
        1,
        "{:?}",
        changes(&rows[0])
    );
    assert_ne!(
        version(SSH, "akismet"),
        "5.5",
        "the update in progress was finished"
    );
    assert_eq!(
        version(SSH, "classic-editor"),
        "1.6.3",
        "the next plugin was not started"
    );
    assert_eq!(
        version(PLUGIN, "akismet"),
        "5.5",
        "the second site was not started"
    );
    assert_eq!(probe(SSH.2).await.status, Some(200));

    // ---- Leave the sites as the other tests expect them --------------------------------
    wizard::remove_from_server(
        &state.db,
        state.secrets.as_ref(),
        state.ssh.as_ref(),
        &ssh.id,
    )
    .await
    .expect("remove key");
    reset(SSH).await;
    reset(PLUGIN).await;
}

/// The recovery card's buttons, against a site that really is down (task 5.6).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn a_broken_site_is_recovered_by_rolling_back_or_switching_the_plugin_off() {
    use crate::db::backups::{self, BackupStatus, NewBackup};
    use crate::transport::types::BackupTarget;

    let _ssh = crate::transport::ssh::live_tests::TURN.lock().await;
    let _plugin = crate::transport::connector::live_tests::TURN.lock().await;
    reset(SSH).await;
    reset(PLUGIN).await;
    let state = AppState::with(
        crate::db::Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    let ssh = connect_ssh(&state).await;
    let plugin = connect_plugin(&state).await;

    for (site, docker) in [(&ssh, SSH), (&plugin, PLUGIN)] {
        let now = crate::db::sites::get(&state.db, &site.id)
            .await
            .expect("site");
        let capabilities: crate::transport::types::Capabilities =
            serde_json::from_value(now.capabilities.clone().expect("tested"))
                .expect("capabilities");
        let can_rescue = now.connection_mode == ConnectionMode::Ssh || capabilities.rescue;

        // A backup of the working version, recorded the way a run records it.
        let backup = connect::open(&state, &now)
            .await
            .expect("open")
            .backup(&BackupTarget::Plugin("fp-breaker".into()))
            .await
            .expect("backup");
        let record = backups::insert(
            &state.db,
            &NewBackup {
                site_id: site.id.clone(),
                run_id: None,
                kind: backup.kind,
                target: backup.target.clone(),
                version: backup.version.clone(),
                location: backup.location.clone(),
                size: backup.size,
                meta: None,
            },
        )
        .await
        .expect("record");

        // "Roll back": the site is down, and comes back on the old version.
        wp(
            docker,
            &[
                "plugin",
                "install",
                "/fixtures/dist/fp-breaker-2.0.zip",
                "--force",
            ],
        );
        wait_for_status(docker, 500).await;
        let restored = service::restore_backup(&state, &site.id, &record.id).await;
        if can_rescue {
            assert_ne!(
                restored.expect("restore").level,
                Level::Fail,
                "{}",
                docker.0
            );
            assert_eq!(version(docker, "fp-breaker"), "1.0.0", "{}", docker.0);
            assert_eq!(
                backups::get(&state.db, &record.id)
                    .await
                    .expect("row")
                    .status,
                BackupStatus::Restored
            );
        } else {
            let error = restored.expect_err(
                "a plugin site without the rescue helper cannot be reached while it is down",
            );
            eprintln!("{}: roll back without rescue -> {}", docker.0, error.code());
        }

        // "Switch off the plugin": same, without needing a backup.
        reset(docker).await;
        wp(
            docker,
            &[
                "plugin",
                "install",
                "/fixtures/dist/fp-breaker-2.0.zip",
                "--force",
            ],
        );
        wait_for_status(docker, 500).await;
        let disabled = service::disable_plugin(&state, &site.id, "fp-breaker").await;
        if can_rescue {
            assert_ne!(
                disabled.expect("disable").level,
                Level::Fail,
                "{}",
                docker.0
            );
            assert_eq!(
                wp(docker, &["plugin", "get", "fp-breaker", "--field=status"]),
                "inactive",
                "{}",
                docker.0
            );
        } else {
            let error = disabled.expect_err("needs the rescue helper");
            assert_eq!(error.code(), "not_supported", "{}", docker.0);
        }
        eprintln!("{}: rescue available = {can_rescue}", docker.0);

        // Input is checked, and a backup of another site is refused.
        assert_eq!(
            service::disable_plugin(&state, &site.id, "../etc")
                .await
                .expect_err("slug")
                .code(),
            crate::error::code::INVALID_SLUG
        );
        let other = if site.id == ssh.id {
            &plugin.id
        } else {
            &ssh.id
        };
        assert_eq!(
            service::restore_backup(&state, other, &record.id)
                .await
                .expect_err("other site")
                .code(),
            "backup_not_found"
        );
        reset(docker).await;
    }
    wizard::remove_from_server(
        &state.db,
        state.secrets.as_ref(),
        state.ssh.as_ref(),
        &ssh.id,
    )
    .await
    .expect("remove key");
}

/// The Backups screen's service against both docker sites (task 6.7): the list matches the
/// site, restore puts the old version back, delete removes the file, and a backup that
/// vanished from the site is marked missing.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn the_backups_screen_lists_restores_and_deletes_in_both_modes() {
    use crate::db::backups::{self, BackupStatus, NewBackup};
    use crate::sites::backups as screen;
    use crate::transport::types::BackupTarget;

    let _ssh = crate::transport::ssh::live_tests::TURN.lock().await;
    let _plugin = crate::transport::connector::live_tests::TURN.lock().await;
    reset(SSH).await;
    reset(PLUGIN).await;
    let state = AppState::with(
        crate::db::Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    let ssh = connect_ssh(&state).await;
    let plugin = connect_plugin(&state).await;

    for (site, docker) in [(&ssh, SSH), (&plugin, PLUGIN)] {
        let connection = connect::open(&state, site).await.expect("open");
        // Start from no backups, so counts are exact.
        for old in connection.list_backups().await.expect("list") {
            connection.delete_backup(&old).await.expect("clear");
        }

        // A backup recorded the way a run records it, and one the site made on its own.
        let recorded = connection
            .backup(&BackupTarget::Plugin("akismet".into()))
            .await
            .expect("backup");
        let row = backups::insert(
            &state.db,
            &NewBackup {
                site_id: site.id.clone(),
                run_id: None,
                kind: recorded.kind,
                target: recorded.target.clone(),
                version: recorded.version.clone(),
                location: recorded.location.clone(),
                size: recorded.size,
                meta: None,
            },
        )
        .await
        .expect("record");
        let unrecorded = connection
            .backup(&BackupTarget::Plugin("classic-editor".into()))
            .await
            .expect("backup");

        let list = screen::list(&state, &site.id).await.expect("list");
        assert!(list.checked, "{}", docker.0);
        let locations: Vec<&str> = list
            .backups
            .iter()
            .map(|backup| backup.location.as_str())
            .collect();
        assert_eq!(list.backups.len(), 2, "{}: {locations:?}", docker.0);
        assert!(
            locations.contains(&recorded.location.as_str())
                && locations.contains(&unrecorded.location.as_str()),
            "{}: the recorded backup is matched, not duplicated, and the unrecorded one is added",
            docker.0
        );

        // Restore: Akismet goes forward, then back to the backed-up version.
        wp(docker, &["plugin", "update", "akismet"]);
        assert_ne!(version(docker, "akismet"), "5.5", "{}", docker.0);
        let health = service::restore_backup(&state, &site.id, &row.id)
            .await
            .expect("restore");
        assert_ne!(health.level, Level::Fail, "{}", docker.0);
        assert_eq!(version(docker, "akismet"), "5.5", "{}", docker.0);
        assert_eq!(
            backups::get(&state.db, &row.id).await.expect("row").status,
            BackupStatus::Restored
        );

        // Delete: the file goes from the site and the record is marked.
        screen::delete(&state, &site.id, &row.id)
            .await
            .expect("delete");
        let on_site = connection.list_backups().await.expect("list");
        assert!(
            !on_site
                .iter()
                .any(|backup| backup.location == recorded.location),
            "{}",
            docker.0
        );
        assert_eq!(
            backups::get(&state.db, &row.id).await.expect("row").status,
            BackupStatus::Deleted
        );

        // A backup removed from the site behind FleetPress's back shows as missing, and
        // can then be cleared from the list without asking the site.
        connection.delete_backup(&unrecorded).await.expect("vanish");
        let list = screen::list(&state, &site.id).await.expect("list");
        assert_eq!(list.backups.len(), 1, "{}", docker.0);
        assert_eq!(
            list.backups[0].status,
            BackupStatus::Missing,
            "{}",
            docker.0
        );
        screen::delete(&state, &site.id, &list.backups[0].id)
            .await
            .expect("forget");
        assert!(
            screen::list(&state, &site.id)
                .await
                .expect("list")
                .backups
                .is_empty()
        );

        // An unknown backup is refused.
        assert_eq!(
            screen::delete(&state, &site.id, "anything")
                .await
                .expect_err("unknown id")
                .code(),
            "backup_not_found"
        );
        reset(docker).await;
    }
    wizard::remove_from_server(
        &state.db,
        state.secrets.as_ref(),
        state.ssh.as_ref(),
        &ssh.id,
    )
    .await
    .expect("remove key");
}

/// With backups switched off in Settings, both modes update without one, and a plugin
/// that breaks the site is switched off instead of rolled back.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn with_backups_switched_off_both_modes_update_and_switch_a_breaking_plugin_off() {
    let _ssh = crate::transport::ssh::live_tests::TURN.lock().await;
    let _plugin = crate::transport::connector::live_tests::TURN.lock().await;
    reset(SSH).await;
    reset(PLUGIN).await;
    let state = AppState::with(
        crate::db::Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    let ssh = connect_ssh(&state).await;
    let plugin = connect_plugin(&state).await;
    crate::settings::update(
        &state.db,
        &crate::settings::SettingsPatch {
            backup_before_updates: Some(false),
            ..Default::default()
        },
    )
    .await
    .expect("switch backups off");

    let (_, rows, keys) = run(&state, &[&ssh, &plugin], None).await;
    for (row, site, docker) in [(&rows[0], &ssh, SSH), (&rows[1], &plugin, PLUGIN)] {
        let all = changes(row);
        assert_eq!(
            outcome_of(row, "akismet"),
            Some((Outcome::Updated, None)),
            "{}: {all:?}",
            docker.0
        );
        assert_eq!(
            outcome_of(row, "fp-breaker"),
            Some((Outcome::RolledBack, Some("broke_site_disabled".into()))),
            "{}: {all:?}",
            docker.0
        );
        assert_eq!(
            wp(docker, &["plugin", "get", "fp-breaker", "--field=status"]),
            "inactive",
            "{}",
            docker.0
        );
        assert_eq!(probe(docker.2).await.status, Some(200), "{}", docker.0);
        let recorded = crate::db::backups::list_for_site(&state.db, &site.id)
            .await
            .expect("backups");
        assert!(recorded.is_empty(), "{}: {recorded:?}", docker.0);
    }
    assert!(keys.iter().filter(|key| *key == "backupSkipped").count() >= 6);

    wizard::remove_from_server(
        &state.db,
        state.secrets.as_ref(),
        state.ssh.as_ref(),
        &ssh.id,
    )
    .await
    .expect("remove key");
    reset(SSH).await;
    reset(PLUGIN).await;
}

/// A new version that fails the moment WordPress loads it (not only on a later hook) must
/// still be put back in both modes, active, with the site loading.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn a_plugin_that_fails_while_loading_is_put_back_in_both_modes() {
    let _ssh = crate::transport::ssh::live_tests::TURN.lock().await;
    let _plugin = crate::transport::connector::live_tests::TURN.lock().await;
    reset(SSH).await;
    reset(PLUGIN).await;
    let state = AppState::with(
        crate::db::Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    let ssh = connect_ssh(&state).await;
    let plugin = connect_plugin(&state).await;

    let (_, rows, _) = run(&state, &[&ssh, &plugin], None).await;
    for (row, docker) in [(&rows[0], SSH), (&rows[1], PLUGIN)] {
        let outcome = outcome_of(row, "fp-loadfatal");
        assert!(
            matches!(
                outcome,
                Some((Outcome::RolledBack, _)) | Some((Outcome::Failed, Some(_)))
            ),
            "{}: {outcome:?} in {:?}",
            docker.0,
            changes(row)
        );
        assert_eq!(
            version(docker, "fp-loadfatal"),
            "1.0.0",
            "{}: back on the old version",
            docker.0
        );
        assert_eq!(
            wp(docker, &["plugin", "get", "fp-loadfatal", "--field=status"]),
            "active",
            "{}: and switched on again",
            docker.0
        );
        assert_eq!(probe(docker.2).await.status, Some(200), "{}", docker.0);
    }

    wizard::remove_from_server(
        &state.db,
        state.secrets.as_ref(),
        state.ssh.as_ref(),
        &ssh.id,
    )
    .await
    .expect("remove key");
    reset(SSH).await;
    reset(PLUGIN).await;
}

/// 10.10: a backup is copied to this computer, removed from the site, and restored from
/// the copy, in both modes.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the dev/ docker sites"]
async fn a_backup_kept_on_this_computer_can_be_restored_after_the_site_lost_it() {
    use crate::transport::types::BackupTarget;
    let _ssh = crate::transport::ssh::live_tests::TURN.lock().await;
    let _plugin = crate::transport::connector::live_tests::TURN.lock().await;
    reset(SSH).await;
    reset(PLUGIN).await;
    let state = AppState::with(
        crate::db::Db::in_memory().await.expect("db"),
        Arc::new(MemoryStore::default()),
    );
    for site in [connect_ssh(&state).await, connect_plugin(&state).await] {
        let connection = connect::open(&state, &site).await.expect("open");
        let made = connection
            .backup(&BackupTarget::Plugin("akismet".into()))
            .await
            .expect("backup");
        // The Backups screen records what the site has.
        crate::sites::backups::list(&state, &site.id)
            .await
            .expect("list");
        let record = crate::db::backups::list_for_site(&state.db, &site.id)
            .await
            .expect("records")
            .into_iter()
            .find(|record| record.location == made.location)
            .expect("recorded");

        let copies = crate::sites::offsite::download(&state, &site.id, &record.id)
            .await
            .expect("download");
        assert!(
            copies
                .iter()
                .any(|copy| copy.file_name == made.location && copy.size > 0),
            "{}: {copies:?}",
            site.name
        );

        connection
            .delete_backup(&made)
            .await
            .expect("delete on the site");
        assert!(
            !connection
                .list_backups()
                .await
                .expect("list")
                .iter()
                .any(|backup| backup.location == made.location),
            "gone from the site"
        );

        let health = crate::sites::offsite::restore(&state, &site.id, &made.location)
            .await
            .expect("restore from the copy");
        assert_ne!(health.level, crate::health::Level::Fail, "{}", site.name);
        assert!(
            connection
                .list_backups()
                .await
                .expect("list")
                .iter()
                .any(|backup| backup.location == made.location),
            "{}: back on the site",
            site.name
        );
    }
    let ssh_site = crate::db::sites::list(&state.db)
        .await
        .expect("sites")
        .into_iter()
        .find(|site| site.connection_mode == ConnectionMode::Ssh)
        .expect("ssh site");
    wizard::remove_from_server(
        &state.db,
        state.secrets.as_ref(),
        state.ssh.as_ref(),
        &ssh_site.id,
    )
    .await
    .expect("remove key");
}
