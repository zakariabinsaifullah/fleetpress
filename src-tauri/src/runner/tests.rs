//! Runner tests with scripted sites: no network, no WordPress.
//!
//! Each site is a `World`: what is installed, how each update behaves, and whether the
//! site currently loads. The world records every call the runner makes, in order.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::json;

use super::*;
use crate::db::backups::{self, BackupKind, BackupStatus};
use crate::db::sites::{ConnectionStatus, Site};
use crate::error::{AppError, code};
use crate::health::tests::{page, report};
use crate::health::{HealthReport, Marker, PageCheck};
use crate::settings::{CorePolicy, SettingsPatch};
use crate::sites::{CreateSite, create};
use crate::transport::ConnectionMode;
use crate::transport::ssh::errors as ssh_errors;
use crate::transport::types::{
    BackupRef, BackupTarget, BlockedReason, CacheFlushReport, Capabilities, ConnectionReport,
    CoreInfo, CoreUpdateKind, ExtensionInfo, Inventory, UpdateResult,
};

/// How one update behaves.
#[derive(Clone, Copy, PartialEq)]
enum Behaviour {
    Works,
    /// Reports failure; nothing changes.
    Fails,
    /// Installs, and the site stops loading.
    Breaks,
    /// The site itself notices the break and restores (plugin mode).
    RolledBackBySite,
    /// The answer is lost, but the update was installed.
    LostAnswerButInstalled,
    /// The answer is lost, and nothing was installed.
    LostAnswerNothingInstalled,
    /// Reports failure, but leaves the site not loading (a half-applied core update).
    FailsAndBreaks,
    /// Reports success, but the version did not change (it was already current).
    AlreadyCurrent,
}

struct World {
    calls: Mutex<Vec<String>>,
    inventory: Mutex<Inventory>,
    behaviours: Mutex<HashMap<String, Behaviour>>,
    /// The site is currently not loading.
    broken: AtomicBool,
    /// How many more quick checks show WordPress's maintenance page.
    maintenance_checks: AtomicU32,
    capabilities: Mutex<Capabilities>,
    multisite: bool,
    connect_error: Option<fn() -> AppError>,
    backup_fails_for: Mutex<Vec<String>>,
    restore_fails: AtomicBool,
    rescue_restore_fails: AtomicBool,
    clear_maintenance_supported: bool,
    /// Pressing Stop when this call happens.
    stop_on: Mutex<Option<String>>,
    stop: Arc<AtomicBool>,
}

impl World {
    fn new(stop: &Arc<AtomicBool>) -> World {
        World {
            calls: Mutex::new(vec![]),
            inventory: Mutex::new(inventory(vec![], vec![])),
            behaviours: Mutex::new(HashMap::new()),
            broken: AtomicBool::new(false),
            maintenance_checks: AtomicU32::new(0),
            capabilities: Mutex::new(Capabilities {
                db_backup: true,
                rescue: true,
                core_rollback: true,
                file_access: true,
                loopback: false,
                self_update: false,
                update_without_backup: true,
            }),
            multisite: false,
            connect_error: None,
            backup_fails_for: Mutex::new(vec![]),
            restore_fails: AtomicBool::new(false),
            rescue_restore_fails: AtomicBool::new(false),
            clear_maintenance_supported: true,
            stop_on: Mutex::new(None),
            stop: Arc::clone(stop),
        }
    }

    fn call(&self, name: impl Into<String>) {
        let name = name.into();
        if self.stop_on.lock().expect("lock").as_deref() == Some(name.as_str()) {
            self.stop.store(true, Ordering::SeqCst);
        }
        self.calls.lock().expect("lock").push(name);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("lock").clone()
    }

    /// Calls that change or protect the site, without the reads and checks around them.
    fn work(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|call| {
                !call.starts_with("health")
                    && call != "inventory"
                    && call != "test"
                    && call != "list_backups"
            })
            .collect()
    }

    fn set(&self, slug: &str, behaviour: Behaviour) {
        self.behaviours
            .lock()
            .expect("lock")
            .insert(slug.to_owned(), behaviour);
    }

    fn version_of(&self, slug: &str) -> String {
        let inventory = self.inventory.lock().expect("lock");
        inventory
            .plugins
            .iter()
            .chain(&inventory.themes)
            .find(|item| item.slug == slug)
            .map(|item| item.version.clone())
            .unwrap_or_default()
    }

    fn set_version(&self, slug: &str, version: &str, clear_update: bool) {
        let mut inventory = self.inventory.lock().expect("lock");
        let Inventory {
            plugins, themes, ..
        } = &mut *inventory;
        if let Some(item) = plugins
            .iter_mut()
            .chain(themes.iter_mut())
            .find(|item| item.slug == slug)
        {
            item.version = version.to_owned();
            if clear_update {
                item.update_version = None;
            }
        }
    }

    fn update(&self, slug: &str) -> AppResult<UpdateResult> {
        let behaviour = self
            .behaviours
            .lock()
            .expect("lock")
            .get(slug)
            .copied()
            .unwrap_or(Behaviour::Works);
        let from = self.version_of(slug);
        let to = {
            let inventory = self.inventory.lock().expect("lock");
            inventory
                .plugins
                .iter()
                .chain(&inventory.themes)
                .find(|item| item.slug == slug)
                .and_then(|item| item.update_version.clone())
                .unwrap_or_default()
        };
        let result = |success, rolled_back| UpdateResult {
            from: Some(from.clone()),
            to: Some(to.clone()),
            success,
            rolled_back,
            message: String::new(),
            detail: Some("server said things password=hunter2".into()),
        };
        match behaviour {
            Behaviour::Works => {
                self.set_version(slug, &to, true);
                Ok(result(true, false))
            }
            Behaviour::Fails | Behaviour::AlreadyCurrent => Ok(result(false, false)),
            Behaviour::FailsAndBreaks => {
                self.broken.store(true, Ordering::SeqCst);
                Ok(result(false, false))
            }
            Behaviour::Breaks => {
                self.set_version(slug, &to, true);
                self.broken.store(true, Ordering::SeqCst);
                Ok(result(true, false))
            }
            Behaviour::RolledBackBySite => Ok(result(false, true)),
            Behaviour::LostAnswerButInstalled => {
                self.set_version(slug, &to, true);
                Err(ssh_errors::remote_timeout("wp plugin update"))
            }
            Behaviour::LostAnswerNothingInstalled => {
                Err(ssh_errors::remote_timeout("wp plugin update"))
            }
        }
    }

    fn put_back(&self, backup: &BackupRef) {
        if let Some(version) = &backup.version {
            self.set_version(&backup.target, version, false);
        }
        self.broken.store(false, Ordering::SeqCst);
    }
}

struct FakeConnection(Arc<World>);

#[async_trait]
impl SiteConnection for FakeConnection {
    fn mode(&self) -> ConnectionMode {
        ConnectionMode::Ssh
    }
    fn capabilities(&self) -> Capabilities {
        *self.0.capabilities.lock().expect("lock")
    }
    async fn test(&self) -> AppResult<ConnectionReport> {
        self.0.call("test");
        Ok(ConnectionReport {
            wp_version: "6.8.1".into(),
            php_version: "8.3.0".into(),
            site_url: "https://x.example".into(),
            multisite: self.0.multisite,
            free_disk_kb: Some(1_000_000),
            capabilities: self.capabilities(),
            connector_version: None,
        })
    }
    async fn inventory(&self) -> AppResult<Inventory> {
        self.0.call("inventory");
        Ok(self.0.inventory.lock().expect("lock").clone())
    }
    async fn backup(&self, target: &BackupTarget) -> AppResult<BackupRef> {
        let label = match target {
            BackupTarget::Plugin(slug) | BackupTarget::Theme(slug) => slug.clone(),
            BackupTarget::Languages => "languages".into(),
            BackupTarget::Database => "db".into(),
        };
        self.0.call(format!("backup:{label}"));
        if self
            .0
            .backup_fails_for
            .lock()
            .expect("lock")
            .contains(&label)
        {
            return Err(ssh_errors::backup_failed("disk full".into()));
        }
        let version = Some(self.0.version_of(target.name())).filter(|version| !version.is_empty());
        Ok(BackupRef {
            kind: target.kind(),
            target: target.name().to_owned(),
            version,
            location: format!("backup-of-{label}"),
            size: Some(10),
        })
    }
    async fn restore(&self, backup: &BackupRef) -> AppResult<()> {
        self.0.call(format!("restore:{}", backup.target));
        if self.0.restore_fails.load(Ordering::SeqCst) {
            return Err(ssh_errors::restore_failed("site is down".into()));
        }
        self.0.put_back(backup);
        Ok(())
    }
    async fn list_backups(&self) -> AppResult<Vec<BackupRef>> {
        self.0.call("list_backups");
        Ok(vec![])
    }
    async fn delete_backup(&self, backup: &BackupRef) -> AppResult<()> {
        self.0.call(format!("delete_backup:{}", backup.location));
        Ok(())
    }
    async fn update_core(
        &self,
        _policy: CorePolicy,
        backup: &BackupRef,
    ) -> AppResult<UpdateResult> {
        self.0.call("update_core");
        assert_eq!(
            backup.kind,
            BackupKind::Db,
            "a core update must be given a database backup"
        );
        let behaviour = self
            .0
            .behaviours
            .lock()
            .expect("lock")
            .get("core")
            .copied()
            .unwrap_or(Behaviour::Works);
        let mut inventory = self.0.inventory.lock().expect("lock");
        let from = inventory.core.version.clone();
        let to = if behaviour == Behaviour::AlreadyCurrent {
            from.clone()
        } else {
            inventory
                .core
                .minor_update_version
                .clone()
                .or(inventory.core.update_version.clone())
                .unwrap_or_default()
        };
        let installed = !matches!(behaviour, Behaviour::Fails | Behaviour::FailsAndBreaks);
        if installed {
            inventory.core.version = to.clone();
            inventory.core.update_version = None;
            inventory.core.update_kind = None;
        }
        if matches!(behaviour, Behaviour::Breaks | Behaviour::FailsAndBreaks) {
            self.0.broken.store(true, Ordering::SeqCst);
        }
        Ok(UpdateResult {
            from: Some(from),
            to: Some(to),
            success: installed,
            rolled_back: false,
            message: String::new(),
            detail: None,
        })
    }
    async fn update_plugin(
        &self,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult> {
        match backup {
            Some(backup) => {
                self.0.call(format!("update_plugin:{slug}"));
                assert_eq!(
                    (backup.kind, backup.target.as_str()),
                    (BackupKind::Plugin, slug),
                    "the backup must be of this plugin"
                );
            }
            None => self.0.call(format!("update_plugin_without_backup:{slug}")),
        }
        self.0.update(slug)
    }
    async fn update_theme(
        &self,
        slug: &str,
        backup: Option<&BackupRef>,
    ) -> AppResult<UpdateResult> {
        match backup {
            Some(backup) => {
                self.0.call(format!("update_theme:{slug}"));
                assert_eq!(
                    (backup.kind, backup.target.as_str()),
                    (BackupKind::Theme, slug),
                    "the backup must be of this theme"
                );
            }
            None => self.0.call(format!("update_theme_without_backup:{slug}")),
        }
        self.0.update(slug)
    }
    async fn update_translations(&self) -> AppResult<UpdateResult> {
        self.0.call("update_translations");
        self.0.inventory.lock().expect("lock").translation_updates = 0;
        Ok(UpdateResult {
            from: None,
            to: None,
            success: true,
            rolled_back: false,
            message: String::new(),
            detail: None,
        })
    }
    async fn flush_caches(&self) -> AppResult<CacheFlushReport> {
        self.0.call("flush_caches");
        Ok(CacheFlushReport {
            flushed: vec!["object_cache".into()],
        })
    }
    async fn install_plugin_zip(&self, _zip: &Path, _activate: bool) -> AppResult<UpdateResult> {
        unreachable!("the runner does not install zips")
    }
    async fn rescue_disable_plugin(&self, slug: &str) -> AppResult<()> {
        self.0.call(format!("rescue_disable:{slug}"));
        self.0.broken.store(false, Ordering::SeqCst);
        Ok(())
    }
    async fn rescue_restore(&self, backup: &BackupRef) -> AppResult<()> {
        self.0.call(format!("rescue_restore:{}", backup.target));
        if self.0.rescue_restore_fails.load(Ordering::SeqCst) {
            return Err(ssh_errors::restore_failed("no rescue".into()));
        }
        self.0.put_back(backup);
        Ok(())
    }
    async fn clear_maintenance_mode(&self) -> AppResult<()> {
        self.0.call("clear_maintenance");
        if !self.0.clear_maintenance_supported {
            return Err(AppError::NotSupported {
                mode: ConnectionMode::Connector,
                feature: "Clearing maintenance mode".into(),
            });
        }
        self.0.maintenance_checks.store(0, Ordering::SeqCst);
        Ok(())
    }
}

struct Worlds(HashMap<String, Arc<World>>);

impl Worlds {
    fn of(&self, site: &Site) -> Arc<World> {
        Arc::clone(&self.0[&site.name])
    }
}

#[async_trait]
impl Connections for Worlds {
    async fn open(&self, site: &Site) -> AppResult<Box<dyn SiteConnection>> {
        let world = self.of(site);
        match world.connect_error {
            Some(error) => Err(error()),
            None => Ok(Box::new(FakeConnection(world))),
        }
    }
}

fn health_of(world: &World, url: &str, quick: bool) -> HealthReport {
    let home = format!("{url}/");
    let mut check: PageCheck = page(&home);
    if quick && world.maintenance_checks.load(Ordering::SeqCst) > 0 {
        world.maintenance_checks.fetch_sub(1, Ordering::SeqCst);
        check = PageCheck {
            status: Some(503),
            markers: vec![Marker::Maintenance],
            ..check
        };
    } else if world.broken.load(Ordering::SeqCst) {
        check = PageCheck {
            status: Some(500),
            markers: vec![Marker::CriticalError],
            title: None,
            ..check
        };
    }
    report(vec![check])
}

#[async_trait]
impl HealthChecker for Worlds {
    async fn full(&self, site: &Site) -> HealthReport {
        let world = self.of(site);
        world.call("health:full");
        health_of(&world, &site.url, false)
    }
    async fn quick(&self, site: &Site) -> HealthReport {
        let world = self.of(site);
        world.call("health:quick");
        health_of(&world, &site.url, true)
    }
}

/// Collects what the live view would receive.
#[derive(Default)]
struct Collector {
    logs: Mutex<Vec<RunLog>>,
    sites: Mutex<Vec<(String, RunStatus, Option<String>)>>,
    finished: Mutex<Vec<RunStatus>>,
}

impl RunEvents for Collector {
    fn log(&self, log: &RunLog) {
        self.logs.lock().expect("lock").push(log.clone());
    }
    fn site(&self, site: &RunSite) {
        self.sites.lock().expect("lock").push((
            site.site_name.clone(),
            site.status,
            site.current_step.clone(),
        ));
    }
    fn finished(&self, run: &Run) {
        self.finished.lock().expect("lock").push(run.status);
    }
}

fn item(slug: &str, version: &str, update: Option<&str>) -> ExtensionInfo {
    ExtensionInfo {
        slug: slug.to_owned(),
        name: slug.to_owned(),
        version: version.to_owned(),
        update_version: update.map(str::to_owned),
        active: true,
        auto_update: false,
        update_blocked_reason: None,
    }
}

fn inventory(plugins: Vec<ExtensionInfo>, themes: Vec<ExtensionInfo>) -> Inventory {
    Inventory {
        core: CoreInfo {
            version: "6.8.1".into(),
            update_version: None,
            update_kind: None,
            minor_update_version: None,
        },
        plugins,
        themes,
        translation_updates: 0,
        partial: false,
    }
}

struct Harness {
    runner: Runner,
    worlds: Arc<Worlds>,
    events: Arc<Collector>,
    sites: Vec<Site>,
}

const EVERYTHING: RunOptions = RunOptions {
    check_only: false,
    include_core: true,
    include_themes: true,
    include_translations: true,
    update_anyway: false,
    test_sites_first: false,
};
const PLUGINS_ONLY: RunOptions = RunOptions {
    check_only: false,
    include_core: false,
    include_themes: false,
    include_translations: false,
    update_anyway: false,
    test_sites_first: false,
};
const CHECK_ONLY: RunOptions = RunOptions {
    check_only: true,
    include_core: false,
    include_themes: false,
    include_translations: false,
    update_anyway: false,
    test_sites_first: false,
};

impl Harness {
    /// One world per named site. `setup` scripts each world before the run.
    async fn new(names: &[&str], setup: impl Fn(&str, &mut World)) -> Harness {
        let db = Db::in_memory().await.expect("db");
        let stop = Arc::new(AtomicBool::new(false));
        let (mut worlds, mut sites) = (HashMap::new(), Vec::new());
        for name in names {
            let mut world = World::new(&stop);
            setup(name, &mut world);
            worlds.insert((*name).to_owned(), Arc::new(world));
            let input = CreateSite {
                name: (*name).to_owned(),
                url: format!("https://{}.example", name.to_lowercase()),
                connection_mode: ConnectionMode::Ssh,
                tags: vec![],
                notes: String::new(),
                ssh_host: None,
                ssh_port: None,
                ssh_user: None,
                wp_path: None,
            };
            sites.push(create(&db, input).await.expect("site"));
        }
        let worlds = Arc::new(Worlds(worlds));
        let events = Arc::new(Collector::default());
        let timing = Timing {
            maintenance_poll: Duration::ZERO,
            maintenance_patience: Duration::from_millis(2),
            maintenance_limit: Duration::from_millis(6),
        };
        let runner = Runner {
            db,
            connections: worlds.clone(),
            health: worlds.clone(),
            events: events.clone(),
            stop,
            timing,
        };
        Harness {
            runner,
            worlds,
            events,
            sites,
        }
    }

    fn world(&self, name: &str) -> Arc<World> {
        Arc::clone(&self.worlds.0[name])
    }

    async fn run(&self, options: RunOptions) -> (Run, Vec<RunSite>) {
        let targets: Vec<runs::RunTarget> = self
            .sites
            .iter()
            .map(|site| runs::RunTarget {
                site_id: site.id.clone(),
                site_name: site.name.clone(),
            })
            .collect();
        let kind = if options.check_only {
            runs::RunKind::Check
        } else {
            runs::RunKind::Update
        };
        let created = runs::create(
            &self.runner.db,
            kind,
            &serde_json::to_value(options).expect("options"),
            &targets,
        )
        .await
        .expect("create");
        let run = self.runner.run(&created.id).await.expect("run");
        let rows = runs::sites(&self.runner.db, &run.id).await.expect("rows");
        (run, rows)
    }

    fn keys(&self) -> Vec<String> {
        self.events
            .logs
            .lock()
            .expect("lock")
            .iter()
            .filter_map(|log| log.key.clone())
            .collect()
    }

    async fn site(&self, name: &str) -> Site {
        let id = &self
            .sites
            .iter()
            .find(|site| site.name == name)
            .expect("site")
            .id;
        db::sites::get(&self.runner.db, id).await.expect("site")
    }
}

fn changes(row: &RunSite) -> Vec<(String, Outcome, Option<String>)> {
    let changes: Vec<Change> =
        serde_json::from_value(row.changes.clone().unwrap_or_else(|| json!([]))).expect("changes");
    changes
        .into_iter()
        .map(|change| {
            (
                if change.slug.is_empty() {
                    format!("{:?}", change.kind).to_lowercase()
                } else {
                    change.slug
                },
                change.outcome,
                change.reason,
            )
        })
        .collect()
}

fn two_plugins(_: &str, world: &mut World) {
    *world.inventory.lock().expect("lock") = inventory(
        vec![
            item("alpha", "1.0", Some("1.1")),
            item("beta", "2.0", Some("2.1")),
            item("quiet", "3.0", None),
        ],
        vec![],
    );
}

// ------------------------------------------------------------------------------- tests

#[tokio::test]
async fn a_check_only_run_looks_and_changes_nothing() {
    let harness = Harness::new(&["Shop"], two_plugins).await;
    let (run, rows) = harness.run(CHECK_ONLY).await;

    assert_eq!(
        harness.world("Shop").calls(),
        ["test", "health:full", "inventory"]
    );
    assert_eq!(
        (run.kind, run.status, rows[0].status),
        (
            runs::RunKind::Check,
            RunStatus::Succeeded,
            RunStatus::Succeeded
        )
    );
    assert_eq!(changes(&rows[0]), []);
    let site = harness.site("Shop").await;
    assert_eq!(
        (site.updates_count, site.connection_status),
        (2, ConnectionStatus::Connected)
    );
    assert!(
        site.inventory.is_some() && site.last_health.is_some() && site.locked_by_run_id.is_none()
    );
    assert!(harness.keys().contains(&"checkOnlyDone".to_owned()));
    assert_eq!(run.summary.expect("summary")["succeeded"], 1);
}

#[tokio::test]
async fn an_update_run_does_each_step_in_order_with_a_backup_before_every_change() {
    let harness = Harness::new(&["Shop"], |_, world| {
        let mut inv = inventory(
            vec![
                item("alpha", "1.0", Some("1.1")),
                item("beta", "2.0", Some("2.1")),
            ],
            vec![item("theme-one", "4.0", Some("4.1"))],
        );
        inv.core = CoreInfo {
            version: "6.8.1".into(),
            update_version: Some("6.8.3".into()),
            update_kind: Some(CoreUpdateKind::Minor),
            minor_update_version: None,
        };
        inv.translation_updates = 2;
        *world.inventory.lock().expect("lock") = inv;
    })
    .await;
    let (run, rows) = harness.run(EVERYTHING).await;

    assert_eq!(
        harness.world("Shop").calls(),
        [
            "test",
            "health:full",
            "inventory",
            "backup:db",
            "update_core",
            "health:quick",
            "backup:alpha",
            "update_plugin:alpha",
            "health:quick",
            "backup:beta",
            "update_plugin:beta",
            "health:quick",
            "backup:theme-one",
            "update_theme:theme-one",
            "health:quick",
            "backup:languages",
            "update_translations",
            "flush_caches",
            "health:full",
            "inventory",
            "list_backups",
        ]
    );
    assert_eq!(
        (run.status, rows[0].status),
        (RunStatus::Succeeded, RunStatus::Succeeded)
    );
    assert_eq!(
        changes(&rows[0]),
        [
            ("core".to_owned(), Outcome::Updated, None),
            ("alpha".to_owned(), Outcome::Updated, None),
            ("beta".to_owned(), Outcome::Updated, None),
            ("theme-one".to_owned(), Outcome::Updated, None),
            ("translations".to_owned(), Outcome::Updated, None),
        ]
    );

    // Every backup was recorded for this run.
    let site = harness.site("Shop").await;
    let recorded = backups::list_for_site(&harness.runner.db, &site.id)
        .await
        .expect("backups");
    let mut kinds: Vec<(BackupKind, &str)> = recorded
        .iter()
        .map(|backup| (backup.kind, backup.target.as_str()))
        .collect();
    kinds.sort_by_key(|(kind, target)| (target.to_owned(), format!("{kind:?}")));
    assert_eq!(
        kinds,
        [
            (BackupKind::Db, ""),
            (BackupKind::Languages, ""),
            (BackupKind::Plugin, "alpha"),
            (BackupKind::Plugin, "beta"),
            (BackupKind::Theme, "theme-one")
        ]
    );
    assert!(
        recorded
            .iter()
            .all(|backup| backup.run_id.as_deref() == Some(run.id.as_str())
                && backup.status == BackupStatus::Available)
    );

    // The site's stored state reflects the run.
    assert_eq!(
        (site.updates_count, site.needs_attention.as_deref()),
        (0, None)
    );
    assert!(rows[0].before_health.is_some() && rows[0].after_health.is_some());
    let summary = run.summary.expect("summary");
    assert_eq!(
        (summary["updated"].as_u64(), summary["rolledBack"].as_u64()),
        (Some(5), Some(0))
    );
}

#[tokio::test]
async fn an_update_that_breaks_the_site_is_rolled_back_and_the_run_carries_on() {
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness.world("Shop").set("alpha", Behaviour::Breaks);
    let (run, rows) = harness.run(PLUGINS_ONLY).await;

    assert_eq!(
        harness.world("Shop").work(),
        [
            "backup:alpha",
            "update_plugin:alpha",
            "restore:alpha",
            "backup:beta",
            "update_plugin:beta",
            "flush_caches"
        ]
    );
    assert_eq!(
        changes(&rows[0]),
        [
            (
                "alpha".to_owned(),
                Outcome::RolledBack,
                Some("broke_site".to_owned())
            ),
            ("beta".to_owned(), Outcome::Updated, None)
        ]
    );
    assert_eq!(
        (rows[0].status, run.status),
        (RunStatus::Partial, RunStatus::Partial)
    );
    assert_eq!(
        harness.world("Shop").version_of("alpha"),
        "1.0",
        "back on the old version"
    );
    assert_eq!(harness.world("Shop").version_of("beta"), "2.1");

    let keys = harness.keys();
    let position = |key: &str| {
        keys.iter()
            .position(|k| k == key)
            .unwrap_or_else(|| panic!("{key} not logged: {keys:?}"))
    };
    assert!(
        position("broke") < position("rolledBack")
            && position("rolledBack") < position("healthAfterOk")
    );
    let site = harness.site("Shop").await;
    assert_eq!(site.needs_attention, None, "the site ends healthy");
    let restored: Vec<BackupStatus> = backups::list_for_site(&harness.runner.db, &site.id)
        .await
        .expect("backups")
        .into_iter()
        .filter(|b| b.target == "alpha")
        .map(|b| b.status)
        .collect();
    assert_eq!(restored, [BackupStatus::Restored]);
}

#[tokio::test]
async fn a_rollback_done_by_the_site_itself_is_reported_without_restoring_again() {
    let harness = Harness::new(&["Blog"], two_plugins).await;
    harness
        .world("Blog")
        .set("alpha", Behaviour::RolledBackBySite);
    let (_, rows) = harness.run(PLUGINS_ONLY).await;

    let work = harness.world("Blog").work();
    assert!(
        !work.iter().any(|call| call.starts_with("restore")),
        "{work:?}"
    );
    assert_eq!(
        changes(&rows[0])[0],
        (
            "alpha".to_owned(),
            Outcome::RolledBack,
            Some("broke_site".to_owned())
        )
    );
    assert_eq!(rows[0].status, RunStatus::Partial);
    assert!(harness.keys().contains(&"rolledBackBySite".to_owned()));
}

#[tokio::test]
async fn a_lost_answer_is_not_assumed_to_be_a_failure() {
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness
        .world("Shop")
        .set("alpha", Behaviour::LostAnswerButInstalled);
    harness
        .world("Shop")
        .set("beta", Behaviour::LostAnswerNothingInstalled);
    let (_, rows) = harness.run(PLUGINS_ONLY).await;

    // After each lost answer: read what is installed, then check the site, then decide.
    let calls = harness.world("Shop").calls();
    let after_alpha = calls
        .iter()
        .position(|call| call == "update_plugin:alpha")
        .expect("alpha")
        + 1;
    assert_eq!(
        &calls[after_alpha..after_alpha + 2],
        ["inventory", "health:quick"]
    );
    assert_eq!(
        changes(&rows[0]),
        [
            ("alpha".to_owned(), Outcome::Updated, None),
            (
                "beta".to_owned(),
                Outcome::Failed,
                Some("update_failed".to_owned())
            )
        ]
    );
    assert_eq!(rows[0].status, RunStatus::Partial);
    assert_eq!(
        harness
            .keys()
            .iter()
            .filter(|key| *key == "updateUnclear")
            .count(),
        2
    );
}

#[tokio::test]
async fn an_update_that_reports_failure_changes_nothing_and_the_rest_continues() {
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness.world("Shop").set("alpha", Behaviour::Fails);
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    assert_eq!(
        changes(&rows[0]),
        [
            (
                "alpha".to_owned(),
                Outcome::Failed,
                Some("update_failed".to_owned())
            ),
            ("beta".to_owned(), Outcome::Updated, None)
        ]
    );
    let failure = harness
        .events
        .logs
        .lock()
        .expect("lock")
        .iter()
        .find(|log| log.key.as_deref() == Some("updateFailed"))
        .cloned()
        .expect("logged");
    assert_eq!(
        failure.detail.as_deref(),
        Some("server said things password=[REDACTED]"),
        "the server's words are kept as technical detail, without secrets"
    );
    assert_eq!(
        failure.message,
        "alpha could not be updated. It is still on 1.0."
    );
}

#[tokio::test]
async fn stop_takes_effect_between_plugins_and_later_sites_are_not_started() {
    let harness = Harness::new(&["First", "Second"], two_plugins).await;
    *harness.world("First").stop_on.lock().expect("lock") = Some("update_plugin:alpha".into());
    let (run, rows) = harness.run(PLUGINS_ONLY).await;

    // The plugin that was being updated finished; the next one was never started.
    let work = harness.world("First").work();
    assert_eq!(
        work,
        ["backup:alpha", "update_plugin:alpha", "flush_caches"]
    );
    assert_eq!(
        changes(&rows[0]),
        [("alpha".to_owned(), Outcome::Updated, None)]
    );
    // The stopped site is still checked and unlocked, so its state is known.
    assert_eq!(
        harness
            .world("First")
            .calls()
            .iter()
            .filter(|call| *call == "health:full")
            .count(),
        2
    );
    assert_eq!(harness.site("First").await.locked_by_run_id, None);

    assert_eq!(
        harness.world("Second").calls(),
        Vec::<String>::new(),
        "the second site was not touched"
    );
    assert_eq!(
        (rows[0].status, rows[1].status, run.status),
        (RunStatus::Stopped, RunStatus::Stopped, RunStatus::Stopped)
    );
    assert!(harness.keys().contains(&"stopping".to_owned()));
}

#[tokio::test]
async fn a_site_that_is_already_failing_is_skipped_unless_told_to_update_anyway() {
    let unhealthy = |_: &str, world: &mut World| {
        two_plugins("", world);
        world.broken.store(true, Ordering::SeqCst);
    };
    let harness = Harness::new(&["Shop"], unhealthy).await;
    let (run, rows) = harness.run(PLUGINS_ONLY).await;
    assert_eq!(
        harness.world("Shop").calls(),
        ["test", "health:full"],
        "nothing after the first check"
    );
    assert_eq!(
        (rows[0].status, rows[0].error.as_deref(), run.status),
        (
            RunStatus::Skipped,
            Some("unhealthy_before"),
            RunStatus::Skipped
        )
    );
    assert!(harness.keys().contains(&"healthBeforeFail".to_owned()));

    let harness = Harness::new(&["Shop"], unhealthy).await;
    let (_, rows) = harness
        .run(RunOptions {
            update_anyway: true,
            ..PLUGINS_ONLY
        })
        .await;
    let work = harness.world("Shop").work();
    assert_eq!(
        work,
        [
            "backup:alpha",
            "update_plugin:alpha",
            "backup:beta",
            "update_plugin:beta",
            "flush_caches"
        ],
        "no rollbacks: the site was failing before"
    );
    assert_eq!(
        rows[0].status,
        RunStatus::Failed,
        "still failing afterwards"
    );

    // A check-only run on a failing site reports it as failing.
    let harness = Harness::new(&["Shop"], unhealthy).await;
    let (_, rows) = harness.run(CHECK_ONLY).await;
    assert_eq!(rows[0].status, RunStatus::Failed);
}

#[tokio::test]
async fn a_locked_site_is_skipped_and_the_next_site_still_runs() {
    let harness = Harness::new(&["Busy", "Free"], two_plugins).await;
    let busy = harness.site("Busy").await;
    assert!(
        db::sites::try_lock(&harness.runner.db, &busy.id, "another-run")
            .await
            .expect("lock")
    );
    let (run, rows) = harness.run(PLUGINS_ONLY).await;

    assert_eq!(harness.world("Busy").calls(), Vec::<String>::new());
    assert_eq!(
        (rows[0].status, rows[1].status, run.status),
        (
            RunStatus::Skipped,
            RunStatus::Succeeded,
            RunStatus::Succeeded
        )
    );
    assert_eq!(
        harness.site("Busy").await.locked_by_run_id.as_deref(),
        Some("another-run"),
        "the other run's lock is left alone"
    );
    assert!(harness.keys().contains(&"locked".to_owned()));
}

#[tokio::test]
async fn blocked_and_never_update_items_are_reported_and_left_alone() {
    let harness = Harness::new(&["Shop"], |_, world| {
        let mut premium = item("premium", "1.0", Some("2.0"));
        premium.update_blocked_reason = Some(BlockedReason::Licence);
        let mut needs_new_wp = item("modern", "1.0", Some("9.0"));
        needs_new_wp.update_blocked_reason = Some(BlockedReason::Requirements);
        *world.inventory.lock().expect("lock") = inventory(
            vec![
                premium,
                needs_new_wp,
                item("pinned", "1.0", Some("1.1")),
                item("alpha", "1.0", Some("1.1")),
            ],
            vec![],
        );
    })
    .await;
    let site = harness.site("Shop").await;
    let details = crate::db::sites::SiteDetails {
        name: site.name.clone(),
        url: site.url.clone(),
        tags: vec![],
        notes: String::new(),
        extra_check_urls: vec![],
        excluded_slugs: vec!["pinned".into()],
    };
    db::sites::update_details(&harness.runner.db, &site.id, &details)
        .await
        .expect("exclude");
    let (_, rows) = harness.run(PLUGINS_ONLY).await;

    assert_eq!(
        harness.world("Shop").work(),
        ["backup:alpha", "update_plugin:alpha", "flush_caches"]
    );
    assert_eq!(
        changes(&rows[0]),
        [
            (
                "premium".to_owned(),
                Outcome::Blocked,
                Some("licence".to_owned())
            ),
            (
                "modern".to_owned(),
                Outcome::Blocked,
                Some("requirements".to_owned())
            ),
            ("pinned".to_owned(), Outcome::Excluded, None),
            ("alpha".to_owned(), Outcome::Updated, None),
        ]
    );
    assert_eq!(
        rows[0].status,
        RunStatus::Succeeded,
        "blocked updates need attention but are not failures"
    );
}

#[tokio::test]
async fn nothing_is_updated_without_its_backup() {
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness
        .world("Shop")
        .backup_fails_for
        .lock()
        .expect("lock")
        .push("alpha".into());
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    assert_eq!(
        harness.world("Shop").work(),
        [
            "backup:alpha",
            "backup:beta",
            "update_plugin:beta",
            "flush_caches"
        ]
    );
    assert_eq!(
        changes(&rows[0])[0],
        (
            "alpha".to_owned(),
            Outcome::Failed,
            Some("backup_failed".to_owned())
        )
    );
}

fn with_core_update(_: &str, world: &mut World) {
    let mut inv = inventory(vec![item("alpha", "1.0", Some("1.1"))], vec![]);
    inv.core = CoreInfo {
        version: "6.8.1".into(),
        update_version: Some("7.1".into()),
        update_kind: Some(CoreUpdateKind::Major),
        minor_update_version: Some("6.8.3".into()),
    };
    *world.inventory.lock().expect("lock") = inv;
}

#[tokio::test]
async fn wordpress_is_never_updated_without_a_database_backup() {
    // The site cannot back up its database: core is skipped, plugins carry on.
    let harness = Harness::new(&["Shop"], with_core_update).await;
    harness
        .world("Shop")
        .capabilities
        .lock()
        .expect("lock")
        .db_backup = false;
    let (_, rows) = harness.run(EVERYTHING).await;
    assert_eq!(
        harness.world("Shop").work(),
        ["backup:alpha", "update_plugin:alpha", "flush_caches"]
    );
    assert_eq!(
        changes(&rows[0])[0],
        (
            "core".to_owned(),
            Outcome::Skipped,
            Some("no_db_backup".to_owned())
        )
    );
    assert_eq!(rows[0].status, RunStatus::Succeeded);

    // The backup fails: same.
    let harness = Harness::new(&["Shop"], with_core_update).await;
    harness
        .world("Shop")
        .backup_fails_for
        .lock()
        .expect("lock")
        .push("db".into());
    let (_, rows) = harness.run(EVERYTHING).await;
    assert!(
        !harness
            .world("Shop")
            .work()
            .contains(&"update_core".to_owned())
    );
    assert_eq!(
        changes(&rows[0])[0],
        (
            "core".to_owned(),
            Outcome::Skipped,
            Some("backup_failed".to_owned())
        )
    );
}

#[tokio::test]
async fn the_core_policy_decides_which_wordpress_version_is_installed() {
    for (policy, expected_call, expected_change) in [
        (CorePolicy::None, false, None),
        (CorePolicy::Minor, true, Some("6.8.3")),
        (CorePolicy::Major, true, Some("7.1")),
    ] {
        let harness = Harness::new(&["Shop"], with_core_update).await;
        settings::update(
            &harness.runner.db,
            &SettingsPatch {
                core_update_policy: Some(policy),
                ..Default::default()
            },
        )
        .await
        .expect("policy");
        let (_, rows) = harness.run(EVERYTHING).await;
        assert_eq!(
            harness
                .world("Shop")
                .work()
                .contains(&"update_core".to_owned()),
            expected_call,
            "{policy:?}"
        );
        let all: Vec<Change> =
            serde_json::from_value(rows[0].changes.clone().expect("changes")).expect("changes");
        let core = all
            .iter()
            .find(|change| change.kind == ChangeKind::Core)
            .and_then(|change| change.to.clone());
        assert_eq!(core.as_deref(), expected_change, "{policy:?}");
    }
    // Core is only touched when the run includes it.
    let harness = Harness::new(&["Shop"], with_core_update).await;
    harness.run(PLUGINS_ONLY).await;
    assert!(
        !harness
            .world("Shop")
            .work()
            .contains(&"backup:db".to_owned())
    );
}

#[tokio::test]
async fn a_wordpress_update_that_breaks_the_site_stops_the_site_and_flags_it() {
    let harness = Harness::new(&["Shop"], with_core_update).await;
    harness.world("Shop").set("core", Behaviour::Breaks);
    let (run, rows) = harness.run(EVERYTHING).await;

    assert_eq!(
        harness.world("Shop").work(),
        ["backup:db", "update_core"],
        "nothing else is changed on a broken site"
    );
    assert_eq!(
        changes(&rows[0]),
        [(
            "core".to_owned(),
            Outcome::Failed,
            Some("broke_site".to_owned())
        )]
    );
    assert_eq!(
        (rows[0].status, rows[0].error.as_deref(), run.status),
        (
            RunStatus::Failed,
            Some("core_broke_site"),
            RunStatus::Failed
        )
    );
    let site = harness.site("Shop").await;
    assert_eq!(
        site.needs_attention.as_deref(),
        Some(site_run::ATTENTION_BROKEN)
    );
    assert_eq!(site.locked_by_run_id, None);
    assert!(harness.keys().contains(&"coreBroke".to_owned()));
}

#[tokio::test]
async fn when_restoring_fails_rescue_is_tried_and_then_the_plugin_is_switched_off() {
    // Restore fails, rescue restore works.
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness.world("Shop").set("alpha", Behaviour::Breaks);
    harness
        .world("Shop")
        .restore_fails
        .store(true, Ordering::SeqCst);
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    let work = harness.world("Shop").work();
    assert_eq!(
        &work[..4],
        [
            "backup:alpha",
            "update_plugin:alpha",
            "restore:alpha",
            "rescue_restore:alpha"
        ]
    );
    assert_eq!(
        changes(&rows[0])[0],
        (
            "alpha".to_owned(),
            Outcome::RolledBack,
            Some("broke_site".to_owned())
        )
    );

    // Both fail: the plugin is switched off, and the site loads again.
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness.world("Shop").set("alpha", Behaviour::Breaks);
    harness
        .world("Shop")
        .restore_fails
        .store(true, Ordering::SeqCst);
    harness
        .world("Shop")
        .rescue_restore_fails
        .store(true, Ordering::SeqCst);
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    assert!(
        harness
            .world("Shop")
            .work()
            .contains(&"rescue_disable:alpha".to_owned())
    );
    assert_eq!(
        changes(&rows[0])[0],
        (
            "alpha".to_owned(),
            Outcome::RolledBack,
            Some("broke_site_disabled".to_owned())
        )
    );
    assert_eq!(rows[0].status, RunStatus::Partial);
    assert!(harness.keys().contains(&"disabled".to_owned()));
}

#[tokio::test]
async fn a_site_that_cannot_be_recovered_is_left_alone_and_flagged() {
    let harness = Harness::new(&["Shop"], |_, world| {
        // A theme: there is no "switch off" for themes.
        *world.inventory.lock().expect("lock") = inventory(
            vec![item("alpha", "1.0", Some("1.1"))],
            vec![
                item("theme-one", "1.0", Some("2.0")),
                item("theme-two", "1.0", Some("2.0")),
            ],
        );
        world.restore_fails.store(true, Ordering::SeqCst);
        world.rescue_restore_fails.store(true, Ordering::SeqCst);
    })
    .await;
    harness.world("Shop").set("theme-one", Behaviour::Breaks);
    let (run, rows) = harness.run(EVERYTHING).await;

    let work = harness.world("Shop").work();
    assert!(
        !work.contains(&"update_theme:theme-two".to_owned()),
        "nothing more is changed: {work:?}"
    );
    assert!(!work.contains(&"flush_caches".to_owned()));
    let last = changes(&rows[0]).pop().expect("change");
    assert_eq!(
        last,
        (
            "theme-one".to_owned(),
            Outcome::Failed,
            Some("rollback_failed".to_owned())
        )
    );
    assert_eq!(
        (rows[0].status, run.status),
        (RunStatus::Failed, RunStatus::Failed)
    );
    assert_eq!(
        harness.site("Shop").await.needs_attention.as_deref(),
        Some(site_run::ATTENTION_BROKEN)
    );
    assert!(harness.keys().contains(&"rollbackFailed".to_owned()));
}

#[tokio::test]
async fn maintenance_mode_is_waited_out_and_cleared_rather_than_treated_as_broken() {
    // SSH-style: the runner clears the maintenance file.
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness
        .world("Shop")
        .maintenance_checks
        .store(50, Ordering::SeqCst);
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    let work = harness.world("Shop").work();
    assert!(work.contains(&"clear_maintenance".to_owned()));
    assert!(
        !work.iter().any(|call| call.starts_with("restore")),
        "a site in maintenance mode is not rolled back: {work:?}"
    );
    assert_eq!(rows[0].status, RunStatus::Succeeded);
    let keys = harness.keys();
    assert!(
        keys.contains(&"maintenanceWait".to_owned())
            && keys.contains(&"maintenanceCleared".to_owned())
    );

    // Plugin-style: clearing is not possible, so the runner keeps waiting and it passes by itself.
    let harness = Harness::new(&["Blog"], |name, world| {
        two_plugins(name, world);
        world.clear_maintenance_supported = false;
        world.maintenance_checks.store(3, Ordering::SeqCst);
    })
    .await;
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    assert_eq!(rows[0].status, RunStatus::Succeeded);
    assert!(!harness.keys().contains(&"maintenanceCleared".to_owned()));
}

#[tokio::test]
async fn a_site_that_cannot_be_reached_fails_without_stopping_the_run() {
    let harness = Harness::new(&["Down", "Up"], |name, world| {
        two_plugins(name, world);
        if name == "Down" {
            world.connect_error = Some(|| ssh_errors::unreachable("connection refused".into()));
        }
    })
    .await;
    let (run, rows) = harness.run(PLUGINS_ONLY).await;
    assert_eq!(
        (rows[0].status, rows[0].error.as_deref()),
        (RunStatus::Failed, Some(code::SSH_UNREACHABLE))
    );
    assert_eq!(
        (rows[1].status, run.status),
        (RunStatus::Succeeded, RunStatus::Partial)
    );
    assert_eq!(
        harness.site("Down").await.connection_status,
        ConnectionStatus::Error
    );
    let failure = harness
        .events
        .logs
        .lock()
        .expect("lock")
        .iter()
        .find(|log| log.key.as_deref() == Some("connectFailed"))
        .cloned()
        .expect("logged");
    assert!(
        failure
            .detail
            .unwrap_or_default()
            .contains("connection refused")
    );

    // A site that cannot be reached because it is down is reported as already having a problem.
    let harness = Harness::new(&["Broken"], |name, world| {
        two_plugins(name, world);
        world.broken.store(true, Ordering::SeqCst);
        world.connect_error = Some(|| ssh_errors::unreachable("HTTP 500".into()));
    })
    .await;
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    assert_eq!(
        (rows[0].status, rows[0].error.as_deref()),
        (RunStatus::Skipped, Some("unhealthy_before"))
    );
    assert!(rows[0].before_health.is_some() && harness.site("Broken").await.last_health.is_some());

    // A site that was never set up stays "not connected yet".
    let harness = Harness::new(&["New"], |_, world| {
        world.connect_error = Some(ssh_errors::not_configured)
    })
    .await;
    let (_, rows) = harness.run(CHECK_ONLY).await;
    assert_eq!(rows[0].status, RunStatus::Failed);
    assert_eq!(
        harness.site("New").await.connection_status,
        ConnectionStatus::Pending
    );
}

#[tokio::test]
async fn a_multisite_network_is_skipped() {
    let harness = Harness::new(&["Network"], |name, world| {
        two_plugins(name, world);
        world.multisite = true;
    })
    .await;
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    assert_eq!(harness.world("Network").calls(), ["test"]);
    assert_eq!(
        (rows[0].status, rows[0].error.as_deref()),
        (RunStatus::Skipped, Some(code::MULTISITE_NOT_SUPPORTED))
    );
}

#[tokio::test]
async fn every_log_line_is_in_the_database_and_was_sent_in_the_same_order() {
    let harness = Harness::new(&["First", "Second"], two_plugins).await;
    harness.world("First").set("alpha", Behaviour::Breaks);
    let (run, _) = harness.run(PLUGINS_ONLY).await;

    let stored = run_logs::list(&harness.runner.db, &run.id, None)
        .await
        .expect("stored");
    let sent = harness.events.logs.lock().expect("lock").clone();
    assert!(stored.len() > 20);
    assert_eq!(
        stored, sent,
        "what the live view received is exactly what is stored"
    );
    assert!(
        stored
            .iter()
            .all(|log| log.key.is_some() && !log.message.is_empty() && !log.message.contains("{{"))
    );
    assert!(stored.windows(2).all(|pair| pair[0].id < pair[1].id));

    // Site status changes were sent too, ending with each site's final status, and the run's end once.
    let statuses = harness.events.sites.lock().expect("lock").clone();
    let last = |name: &str| {
        statuses
            .iter()
            .rev()
            .find(|(site, _, _)| site == name)
            .map(|(_, status, _)| *status)
    };
    assert_eq!(
        (last("First"), last("Second")),
        (Some(RunStatus::Partial), Some(RunStatus::Succeeded))
    );
    let steps: Vec<String> = statuses
        .iter()
        .filter(|(site, _, _)| site == "Second")
        .filter_map(|(_, _, step)| step.clone())
        .collect();
    let mut order = steps.clone();
    order.dedup();
    assert_eq!(
        order,
        [
            "connect",
            "health_before",
            "inventory",
            "plugins",
            "cache",
            "health_after",
            "done"
        ]
    );
    assert_eq!(
        *harness.events.finished.lock().expect("lock"),
        [RunStatus::Partial]
    );
}

#[test]
fn a_run_status_comes_from_its_sites() {
    use RunStatus::*;
    for (sites, expected) in [
        (vec![Succeeded, Succeeded], Succeeded),
        (vec![Succeeded, Skipped], Succeeded),
        (vec![Skipped, Skipped], Skipped),
        (vec![Failed, Failed], Failed),
        (vec![Failed, Skipped], Failed),
        (vec![Succeeded, Failed], Partial),
        (vec![Partial], Partial),
        (vec![Succeeded, Stopped], Stopped),
        (vec![Failed, Stopped, Stopped], Stopped),
    ] {
        assert_eq!(overall_status(&sites), expected, "{sites:?}");
    }
}

#[tokio::test]
async fn only_one_run_is_active_at_a_time_and_a_finished_run_frees_the_slot() {
    use super::manager::{RunDeps, RunManager};
    let harness = Harness::new(&["Shop"], two_plugins).await;
    let manager = Arc::new(RunManager::default());
    let deps = || RunDeps {
        db: harness.runner.db.clone(),
        connections: harness.worlds.clone(),
        health: harness.worlds.clone(),
        events: harness.events.clone(),
    };
    let ids = vec![harness.sites[0].id.clone()];
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();

    assert_eq!(
        manager
            .start(deps(), CHECK_ONLY, &[], || {})
            .await
            .expect_err("no sites")
            .code(),
        code::NO_SITES_SELECTED
    );
    assert_eq!(
        manager
            .start(deps(), CHECK_ONLY, &["gone".to_owned()], || {})
            .await
            .expect_err("unknown site")
            .code(),
        code::NO_SITES_SELECTED
    );
    assert_eq!(manager.active_run_id(), None);

    let run = manager
        .start(deps(), CHECK_ONLY, &ids, move || {
            let _ = done_tx.send(());
        })
        .await
        .expect("start");
    // The run is in the background now; a second start is refused while it is active.
    if manager.active_run_id().is_some() {
        assert_eq!(
            manager
                .start(deps(), CHECK_ONLY, &ids, || {})
                .await
                .expect_err("busy")
                .code(),
            code::RUN_ALREADY_ACTIVE
        );
    }
    done_rx.await.expect("the run finishes");
    assert_eq!(manager.active_run_id(), None);
    assert!(!manager.stop(&run.id), "nothing to stop any more");
    assert_eq!(
        runs::get(&harness.runner.db, &run.id)
            .await
            .expect("run")
            .status,
        RunStatus::Succeeded
    );
    manager
        .start(deps(), CHECK_ONLY, &ids, || {})
        .await
        .expect("a new run can start");
}

fn without_backups() -> SettingsPatch {
    SettingsPatch {
        backup_before_updates: Some(false),
        ..Default::default()
    }
}

#[tokio::test]
async fn with_backups_switched_off_plugins_themes_and_translations_update_without_one() {
    let harness = Harness::new(&["Shop"], |_, world| {
        let mut inv = inventory(
            vec![item("alpha", "1.0", Some("1.1"))],
            vec![item("theme-one", "4.0", Some("4.1"))],
        );
        inv.core = CoreInfo {
            version: "6.8.1".into(),
            update_version: Some("6.8.3".into()),
            update_kind: Some(CoreUpdateKind::Minor),
            minor_update_version: None,
        };
        inv.translation_updates = 1;
        *world.inventory.lock().expect("lock") = inv;
    })
    .await;
    settings::update(&harness.runner.db, &without_backups())
        .await
        .expect("switch off");
    let (_, rows) = harness.run(EVERYTHING).await;

    assert_eq!(
        harness.world("Shop").work(),
        [
            "backup:db",
            "update_core",
            "update_plugin_without_backup:alpha",
            "update_theme_without_backup:theme-one",
            "update_translations",
            "flush_caches"
        ],
        "WordPress itself still gets its database backup"
    );
    let all: Vec<Change> =
        serde_json::from_value(rows[0].changes.clone().expect("changes")).expect("changes");
    let backups: Vec<(ChangeKind, bool)> = all
        .iter()
        .map(|change| (change.kind, change.backup.is_some()))
        .collect();
    assert_eq!(
        backups,
        [
            (ChangeKind::Core, true),
            (ChangeKind::Plugin, false),
            (ChangeKind::Theme, false),
            (ChangeKind::Translations, false)
        ]
    );
    assert_eq!(rows[0].status, RunStatus::Succeeded);
    let keys = harness.keys();
    assert_eq!(keys.iter().filter(|key| *key == "backupSkipped").count(), 2);
    assert!(keys.contains(&"translationsNoBackup".to_owned()));
    let site = harness.site("Shop").await;
    let recorded = backups::list_for_site(&harness.runner.db, &site.id)
        .await
        .expect("backups");
    assert_eq!(
        recorded
            .iter()
            .map(|backup| backup.kind)
            .collect::<Vec<_>>(),
        [BackupKind::Db]
    );
}

#[tokio::test]
async fn a_site_that_cannot_update_without_a_backup_still_gets_one() {
    // An older Connector refuses updates without a backup.
    let harness = Harness::new(&["Blog"], |name, world| {
        two_plugins(name, world);
        world
            .capabilities
            .lock()
            .expect("lock")
            .update_without_backup = false;
    })
    .await;
    settings::update(&harness.runner.db, &without_backups())
        .await
        .expect("switch off");
    harness.run(PLUGINS_ONLY).await;
    assert_eq!(
        harness.world("Blog").work(),
        [
            "backup:alpha",
            "update_plugin:alpha",
            "backup:beta",
            "update_plugin:beta",
            "flush_caches"
        ]
    );
}

#[tokio::test]
async fn without_a_backup_a_breaking_plugin_is_switched_off_and_a_breaking_theme_is_flagged() {
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness.world("Shop").set("alpha", Behaviour::Breaks);
    settings::update(&harness.runner.db, &without_backups())
        .await
        .expect("switch off");
    let (_, rows) = harness.run(PLUGINS_ONLY).await;
    let work = harness.world("Shop").work();
    assert!(
        !work.iter().any(|call| call.contains("restore")),
        "nothing to restore: {work:?}"
    );
    assert_eq!(
        &work[..2],
        ["update_plugin_without_backup:alpha", "rescue_disable:alpha"]
    );
    assert_eq!(
        changes(&rows[0])[0],
        (
            "alpha".to_owned(),
            Outcome::RolledBack,
            Some("broke_site_disabled".to_owned())
        )
    );

    let harness = Harness::new(&["Shop"], |_, world| {
        *world.inventory.lock().expect("lock") =
            inventory(vec![], vec![item("theme-one", "1.0", Some("2.0"))]);
    })
    .await;
    harness.world("Shop").set("theme-one", Behaviour::Breaks);
    settings::update(&harness.runner.db, &without_backups())
        .await
        .expect("switch off");
    let (_, rows) = harness.run(EVERYTHING).await;
    assert_eq!(
        changes(&rows[0]),
        [(
            "theme-one".to_owned(),
            Outcome::Failed,
            Some("rollback_failed".to_owned())
        )]
    );
    assert_eq!(rows[0].status, RunStatus::Failed);
    assert_eq!(
        harness.site("Shop").await.needs_attention.as_deref(),
        Some(site_run::ATTENTION_BROKEN)
    );
}

#[tokio::test]
async fn a_failed_wordpress_update_that_still_broke_the_site_stops_before_any_plugin() {
    let harness = Harness::new(&["Shop"], with_core_update).await;
    harness.world("Shop").set("core", Behaviour::FailsAndBreaks);
    let (_, rows) = harness.run(EVERYTHING).await;

    let work = harness.world("Shop").work();
    assert!(
        !work
            .iter()
            .any(|call| call.starts_with("update_plugin") || call.starts_with("restore")),
        "no plugin is touched or blamed on a site the core update broke: {work:?}"
    );
    assert_eq!(
        changes(&rows[0]),
        [(
            "core".to_owned(),
            Outcome::Failed,
            Some("broke_site".to_owned())
        )]
    );
    assert_eq!(rows[0].error.as_deref(), Some("core_broke_site"));
}

#[tokio::test]
async fn a_failed_wordpress_update_that_left_the_site_fine_carries_on_with_plugins() {
    let harness = Harness::new(&["Shop"], with_core_update).await;
    harness.world("Shop").set("core", Behaviour::Fails);
    let (_, rows) = harness.run(EVERYTHING).await;
    assert!(
        harness
            .world("Shop")
            .work()
            .contains(&"update_plugin:alpha".to_owned())
    );
    assert_eq!(
        changes(&rows[0])[0],
        (
            "core".to_owned(),
            Outcome::Failed,
            Some("update_failed".to_owned())
        )
    );
}

#[tokio::test]
async fn a_site_left_broken_is_reported_failing_even_when_stop_was_pressed() {
    let harness = Harness::new(&["Shop"], with_core_update).await;
    harness.world("Shop").set("core", Behaviour::Breaks);
    *harness.world("Shop").stop_on.lock().expect("lock") = Some("update_core".into());
    let (_, rows) = harness.run(EVERYTHING).await;
    assert_eq!(rows[0].status, RunStatus::Failed);
}

#[tokio::test]
async fn wordpress_that_was_already_current_is_not_counted_as_updated() {
    let harness = Harness::new(&["Shop"], with_core_update).await;
    harness.world("Shop").set("core", Behaviour::AlreadyCurrent);
    let (_, rows) = harness.run(EVERYTHING).await;
    assert_eq!(
        changes(&rows[0])[0],
        (
            "core".to_owned(),
            Outcome::Skipped,
            Some("already_current".to_owned())
        )
    );
    assert!(harness.keys().contains(&"coreAlreadyCurrent".to_owned()));
}

#[tokio::test]
async fn secrets_in_server_output_are_redacted_before_the_log_stores_them() {
    let harness = Harness::new(&["Shop"], two_plugins).await;
    harness.world("Shop").set("alpha", Behaviour::Fails);
    harness.run(PLUGINS_ONLY).await;
    let details: Vec<String> = harness
        .events
        .logs
        .lock()
        .expect("lock")
        .iter()
        .filter_map(|log| log.detail.clone())
        .collect();
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("password=[REDACTED]")),
        "{details:?}"
    );
    assert!(
        !details.iter().any(|detail| detail.contains("hunter2")),
        "{details:?}"
    );
}

#[tokio::test]
async fn with_test_sites_first_a_failing_test_site_keeps_the_others_untouched() {
    // "Shop" is listed first, but "Staging" is the test site: it goes first.
    let harness = Harness::new(&["Shop", "Staging"], two_plugins).await;
    let staging = harness.site("Staging").await;
    crate::db::sites::set_test_site(&harness.runner.db, &staging.id, true)
        .await
        .expect("mark test site");
    harness.world("Staging").set("alpha", Behaviour::Breaks);

    let (_, rows) = harness
        .run(RunOptions {
            test_sites_first: true,
            ..PLUGINS_ONLY
        })
        .await;
    let status_of = |name: &str| {
        rows.iter()
            .find(|row| row.site_name == name)
            .map(|row| (row.status, row.error.clone()))
            .expect(name)
    };
    assert_eq!(
        status_of("Staging").0,
        RunStatus::Partial,
        "rolled back on the test site"
    );
    assert_eq!(
        status_of("Shop"),
        (RunStatus::Skipped, Some("test_site_failed".to_owned()))
    );
    assert!(
        harness.world("Shop").work().is_empty(),
        "nothing was done on Shop"
    );
    assert!(harness.keys().contains(&"testSiteFailed".to_owned()));
}

#[tokio::test]
async fn with_test_sites_first_a_good_test_site_lets_the_others_go_ahead() {
    let harness = Harness::new(&["Shop", "Staging"], two_plugins).await;
    let staging = harness.site("Staging").await;
    crate::db::sites::set_test_site(&harness.runner.db, &staging.id, true)
        .await
        .expect("mark test site");
    let (_, rows) = harness
        .run(RunOptions {
            test_sites_first: true,
            ..PLUGINS_ONLY
        })
        .await;
    assert!(
        rows.iter().all(|row| row.status == RunStatus::Succeeded),
        "{rows:?}"
    );
    assert!(
        harness
            .world("Shop")
            .work()
            .contains(&"update_plugin:alpha".to_owned())
    );
}
