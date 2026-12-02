# FleetPress — Execution Plan

> Source of truth for building FleetPress with Claude Code. Work top to bottom, one phase at a time.
> Plan revision 2 (2026-11-30). What changed from revision 1 is listed in "Gap review" near the bottom.

## How to track progress

- Task states: `- [ ]` not started · `- [~]` in progress · `- [x]` done (its **Accept** line passes) · `- [!]` blocked (say why on the next line).
- Every task has an **Accept** line. A task is ticked only when that line was actually checked. If part of it
  could not be checked on this machine, tick it and add a `Not verified:` note under it saying what is left.
- A phase is finished only when every box in its **Phase exit** list is ticked. Then fill in the tracker row.
- After each task: update the task box, update the tracker table, run the checks, commit.

### Progress tracker

| Phase | What | Tasks done | Status | Exit verified |
|---|---|---|---|---|
| 0 | Scaffold and dev environment | 8 / 8 | Done | 2026-11-30 |
| 1 | Data layer, secrets, settings | 7 / 7 | Done | 2026-11-30 |
| 2 | Sites UI and Add-site wizard shell | 6 / 6 | Done, one exit check open | |
| 3 | SSH mode | 8 / 8 | Done, in-app click-through open | 2026-11-30 |
| 4 | Connector plugin mode | 12 / 13 | Done except PHPCS (4.2.12) | 2026-11-30 |
| 5 | Update runner, health, live logs | 8 / 8 | Done; three items listed under Phase 5 are open | 2026-11-30 |
| 6 | History, dashboard, beginner polish | 7 / 8 | Built; 6.5 waits on allowing notifications | |
| 7 | Packaging and release (v1.0) | 6 / 8 | In progress | 7.3, 7.4 wait on following the guide and the updater key |
| 8 | AI with Claude (v1.1) | 7 / 8 | Built; 8.7 waits on a check by hand | |
| 9 | Later options | not counted | Backlog | |
| 10 | Fleet features (after Phase 8) | 10 / 10 | Built; in-app check by hand open | |
| 11 | Guideline parity | 0 / 9 | Planned 2026-12-02 | |

**Current task:** everything is built through Phase 10. Open items that need a person or an outside account: 6.5 (allow notifications once; the new app identifier asks again), the beginner test and keyboard check (Phase 6 exit), 7.2/7.3/7.4 (put the repo on GitHub, add the updater key, follow the unsigned-build guide once, then publish two signed releases to prove an update), 8.7 and Phase 8/10 checks by hand in the app in both modes, a fresh install on each OS (Phase 7 exit). Earlier: PHPCS for 4.2.12.

**Decisions that block a later phase** (see "Open questions"): Q2, Q1 and Q5 before Phase 7. Q3, Q4 and Q6 were decided on 2026-11-30.

---

## 0. Product summary

**What it is:** A desktop app (Tauri 2: macOS, Windows, Linux) that lets a beginner keep many WordPress
sites updated and healthy, with safety built in. Everything runs on the user's computer. Data is stored in a local SQLite file
and secrets in the OS keychain.

**Who it's for:** Freelancers and small agencies, including people who have never used SSH.

**Core promise:** "Click Update. FleetPress checks the site before and after, backs up first,
rolls back automatically if something breaks, and tells you in plain words what happened."

**Two connection modes. The user chooses per site:**

| | SSH + WP-CLI | FleetPress Connector plugin |
|---|---|---|
| Setup | Add a key in hosting panel (wizard guides) | Upload plugin, paste pairing code |
| Needs | SSH access on the hosting | Nothing extra (any hosting, HTTPS required) |
| Core / plugin / theme updates | ✅ | ✅ |
| Health check before/after | ✅ | ✅ |
| Auto-rollback of a broken plugin or theme update | ✅ | ✅ (in-request loopback + rescue mu-plugin) |
| Rescue a site that is fully down | ✅ | ⚠️ Only via rescue mu-plugin; otherwise manual steps shown |
| Database backup before core update | ✅ `wp db export` | ✅ PHP export made by the connector (slower on big databases) |
| Roll back a core update | ⚠️ Guided (reinstall old version + import DB backup) | ❌ Manual steps shown |
| Cache flush | ✅ | ✅ |
| Install premium plugin zips | ✅ | ✅ |
| AI file read / edit (Phase 8) | ✅ | ⚠️ Only if admin enables it in the plugin |
| Speed | Faster on big fleets | Fine for small/medium fleets |

**Out of scope for v1** (the app detects these and says so in plain words): WordPress multisite networks,
sites behind HTTP basic auth, connector mode over plain `http://` (except `localhost` for development).

**Versions:**
- **v1.0** = Phases 0–7 (no AI, fully useful).
- **v1.1** = Phase 8 (AI with Claude).
- **Later** = Phase 9 options.

---

## 1. Architecture

```
┌──────────────────────────── User's computer ─────────────────────────────┐
│  React UI (webview)  ⇄  Tauri commands/events  ⇄  Rust core              │
│                                                  ├─ db (SQLite)          │
│                                                  ├─ secrets (keychain)   │
│                                                  ├─ runner + health      │
│                                                  └─ transport            │
│                                                      ├─ SshConnection ───┼──► SSH ──► WP-CLI on server
│                                                      └─ ConnectorConn ───┼──► HTTPS (signed) ──► Connector plugin
│  (Phase 8) claude CLI ⇄ fleetpress-mcp sidecar ⇄ local tool API (127.0.0.1, token)
└──────────────────────────────────────────────────────────────────────────┘
```

### 1.1 The `SiteConnection` trait (core abstraction)

```rust
#[async_trait]
pub trait SiteConnection: Send + Sync {
    fn mode(&self) -> ConnectionMode;                       // Ssh | Connector
    fn capabilities(&self) -> Capabilities;                 // drives UI badges + runner decisions
    async fn test(&self) -> Result<ConnectionReport>;       // reachable, WP found, versions, multisite flag
    async fn inventory(&self, refresh: bool) -> Result<Inventory>; // core/plugins/themes/translations + available updates

    // Backups. BackupTarget = Plugin(slug) | Theme(slug) | Languages | Database
    async fn backup(&self, target: &BackupTarget) -> Result<BackupRef>;
    async fn restore(&self, backup: &BackupRef) -> Result<()>;
    async fn list_backups(&self) -> Result<Vec<BackupRef>>;     // what really exists on the site
    async fn delete_backup(&self, backup: &BackupRef) -> Result<()>;

    // Updates
    async fn update_core(&self, policy: CorePolicy, backup: &BackupRef) -> Result<UpdateResult>; // a database backup
    async fn update_plugin(&self, slug: &str, backup: &BackupRef) -> Result<UpdateResult>;
    async fn update_theme(&self, slug: &str, backup: &BackupRef) -> Result<UpdateResult>;
    async fn update_translations(&self) -> Result<UpdateResult>;
    async fn flush_caches(&self) -> Result<CacheFlushReport>;
    async fn install_plugin_zip(&self, zip: &Path, activate: bool) -> Result<UpdateResult>;

    // Rescue: must work when the site shows a fatal error
    async fn rescue_disable_plugin(&self, slug: &str) -> Result<()>;
    async fn rescue_restore(&self, backup: &BackupRef) -> Result<()>;
    async fn clear_maintenance_mode(&self) -> Result<()>;       // remove a stuck .maintenance file
}
```

- `update_plugin` / `update_theme` take the backup made just before, so the type system enforces "backup first"
  and the connector does not make a second backup inside the request.
- `Capabilities { db_backup, rescue, core_rollback, file_access, loopback, self_update }`. The runner and UI read
  only this struct to decide what to offer. Anything else returns `AppError::NotSupported { mode, feature }`.
- Shared types live in `transport/types.rs`: `Inventory`, `PluginInfo { slug, name, version, update_version, active,
  auto_update, update_blocked_reason }`, `UpdateResult { from, to, success, rolled_back, message, detail }`,
  `BackupRef { id, kind, target, version, location, size, created_at }`.
- `update_blocked_reason` covers updates that exist but cannot be installed: a premium plugin that needs a licence,
  or a version that needs a newer WordPress or PHP than the site has. The runner reports these as "needs attention",
  not as failures, and never attempts them.

### 1.2 Data model (SQLite)

Migration `0001_init.sql` holds the v1.0 tables. Phase 8 tables go in their own later migration, because
merged migrations are never edited.

```
sites(id TEXT PK, name, url UNIQUE, connection_mode TEXT CHECK IN ('ssh','connector'),
      connection_status TEXT CHECK IN ('pending','connected','error') DEFAULT 'pending',
      -- ssh
      ssh_host, ssh_port INT DEFAULT 22, ssh_user, ssh_key_id REF ssh_keys, wp_path, wp_cli_cmd,
      -- connector
      connector_key_ref, connector_key_id, connector_site_id, connector_version, connector_route_style,
      -- state
      tags TEXT(json), notes, extra_check_urls TEXT(json), excluded_slugs TEXT(json),
      capabilities TEXT(json), inventory TEXT(json), inventory_checked_at, updates_count INT DEFAULT 0,
      last_health TEXT(json), last_checked_at, wp_version, php_version, needs_attention TEXT,
      locked_by_run_id, locked_at, created_at, updated_at)
ssh_keys(id PK, label, public_key, fingerprint, keyring_ref, created_at)
known_hosts(host, port, key_type, fingerprint, first_seen_at, PRIMARY KEY(host, port))
runs(id PK, kind TEXT CHECK IN ('check','update'), status TEXT, options TEXT(json),
     started_at, finished_at, summary TEXT(json))
run_sites(run_id, site_id, site_name, position INT, status, current_step, started_at, finished_at, error,
          before_health TEXT(json), after_health TEXT(json), changes TEXT(json), PRIMARY KEY(run_id, site_id))
run_logs(id INTEGER PK AUTOINCREMENT, run_id, site_id, ts, level, step, message, detail)
backups(id PK, site_id, run_id, kind TEXT ('plugin','theme','languages','db','file'), target, version, location, size,
        status TEXT ('available','restored','deleted','missing'), created_at, meta TEXT(json))
settings(key PK, value TEXT(json))
-- Phase 8, migration 0003_ai.sql
ai_sessions(id PK, site_id, kind ('speed','seo','chat'), status, provider, plan TEXT(json), approved_at, created_at)
ai_messages(id PK, session_id, role, content TEXT(json), ts)
ai_changes(id PK, session_id, backup_id, path, diff, applied_at, reverted_at)
```

- Indexes: `run_logs(run_id, site_id)`, `run_sites(site_id)`, `backups(site_id, created_at)`.
- Pragmas on every connection: `foreign_keys=ON`, `journal_mode=WAL`, `busy_timeout=5000`.
- Deleting a site keeps its run history (`run_sites.site_name` keeps the name) and removes its keychain secrets and its `backups` rows.
- Queries use runtime-checked `sqlx::query_as` (no compile-time macros), so builds and CI need no database.

### 1.3 Update run: steps (same for both modes)

Only **one run is active at a time** in v1. For each selected site, one site at a time:

1. **lock**: atomic lock the site (skip with a message if locked).
2. **connect**: `test()`; fail fast with a friendly fix suggestion. A multisite network is skipped with a message.
3. **health_before**: HTTP health check (see 1.4). **If the site is already failing, do not update it**: mark the
   site `skipped`, explain why, and move on. (A run option "update anyway" exists but is off by default.)
4. **inventory**: list what needs updating, minus the site's `excluded_slugs`. Save it to `sites.inventory`.
   In **check-only** mode, stop here and report.
5. **backup_db**: before a core update, always. If the backup cannot be made (`capabilities().db_backup` is false or it fails),
   the core update is skipped with a plain explanation and the run continues with plugins.
6. **core**: update core according to `CorePolicy` (default: minor/security only; major needs opt-in), then update
   the database schema, then a quick health check. A failure here stops the site's run and shows the recovery card.
7. **plugins**: for each plugin with an update: `backup` → `update_plugin` → **quick health check** →
   if broken: `restore`, mark this plugin failed, then continue with the next plugin.
8. **themes**: same pattern as plugins (`backup` → `update_theme` → quick check → `restore` if broken).
   **translations** if enabled: `backup(Languages)` first (the `wp-content/languages` folder), then update.
9. **cache**: `flush_caches`.
10. **health_after**: full check, compared with health_before.
11. **unlock**: write the summary, apply backup retention.

Rules that apply across the steps:

- **Stop:** the user can press Stop at any time. The current step (or current plugin) finishes, then the run stops.
- **Timeouts:** every step has one. A timed-out update is not assumed to have failed: re-read the inventory to see
  what version is installed, then run the quick health check, then decide.
- **Stuck maintenance mode:** if the quick check sees "Briefly unavailable for scheduled maintenance" for more than
  60 seconds after an update, call `clear_maintenance_mode()` and check again.
- **Interrupted runs:** on app start, runs left in `running` become `interrupted`, locks are released, and each
  site that was mid-update gets `needs_attention = 'interrupted'` so the UI offers "Check this site now".
- **Closing the app during a run** asks for confirmation and, if confirmed, stops cooperatively first.
- Status values: `queued, running, succeeded, partial, failed, skipped, stopped, interrupted`.

### 1.4 Health check (app-side, HTTP, mode-independent)

- GET the home URL plus any `extra_check_urls`, with a cache-buster query (`?fp=<ts>`). Follow up to 5 redirects, 20s timeout.
  Requests are made from Rust (`reqwest`), never from the webview.
- The full check also GETs `/wp-login.php`, because some broken plugins only break the admin side.
- Record: status code, response time, size in bytes, `<title>`, final URL, and markers found:
  `"There has been a critical error"`, `"Fatal error"`, `"Error establishing a database connection"`, `"Briefly unavailable for scheduled maintenance"`.
- **Compare** after vs before:
  - **FAIL**: it was 2xx before and isn't now, or a fatal/db marker appeared, or the request now fails (TLS, DNS, timeout).
  - **WARN**: the title disappeared, the size changed by more than 50%, it's more than 3× slower (and over 2s), or it now redirects to a different host.
  - **OK**: anything else.
- A site whose **before** check is already FAIL is "unhealthy before the run" (see step 3).
- The quick check (steps 6–8) is the home URL only, retried once after 3 seconds before it counts as a failure.
  PHP's opcache can keep serving the old plugin code for about 2 seconds after an update or a restore, so a check that
  runs immediately can report the wrong state. The first quick check therefore waits 3 seconds after the change.

### 1.5 Cross-cutting rules

- **Logging:** `tracing` writes to a rotating log file in the app log dir. A redaction layer strips anything that
  looks like a key, password, pairing code or signature. The same redaction is used for "Export diagnostics".
- **i18n:** `en.json` is the source. A unit test fails if `bn.json` is missing a key or has an extra one.
- **Fonts:** local only; the CSP forbids remote fonts. Both the Latin font (Geist) and the Bangla font (Noto Sans Bengali) are bundled.
- **Privacy:** no telemetry, no analytics, no network calls except to the user's sites, the updater and (Phase 8) the user's AI provider.
- **Mode parity:** every feature task must say how it behaves in both modes, per CLAUDE.md.

---

## Phase 0: Scaffold and dev environment

- [x] **0.0 Repo bootstrap**: `git init`, this file at `docs/PLAN.md`, `.gitignore`, `.editorconfig`, `rust-toolchain.toml`, pinned `packageManager`.
  - Accept: `git status` is clean after the first commit; no build output or secrets are tracked.
- [x] **0.1 Create the Tauri 2 + React + TS project** (`pnpm create tauri-app`, React-TS template), app name `FleetPress`, identifier `me.rasel.fleetpress` (placeholder, see Q1).
  - Accept: `pnpm tauri dev` opens a window that says "FleetPress".
- [x] **0.2 Cargo workspace**: root `Cargo.toml` with members `src-tauri`, `crates/fleetpress-mcp` (empty crate for now).
  - Accept: `cargo build --workspace` succeeds from the repo root with one shared `target/` and one `Cargo.lock`.
- [x] **0.3 Frontend foundations**: Tailwind, shadcn/ui init, TanStack Query, react-router (hash router), i18next with `en.json` + `bn.json`, light/dark theme, local fonts only, `src/lib/api.ts` as the only `invoke()` caller, app shell (sidebar: Dashboard, Sites, Runs, Settings, Help).
  - Accept: you can navigate between empty pages, toggle the language between English and Bangla, and toggle light/dark. Bangla text is readable.
  - Note: Geist (Latin) and Noto Sans Bengali are both bundled.
  - Verified 2026-11-30 in the real app window: all five pages open, Bangla and dark theme switch on, and the choice is kept after a reload.
- [x] **0.4 Lint, format, typecheck, test**: eslint, prettier, `tsc --noEmit`, vitest (with the i18n key-parity test), `cargo fmt`, `clippy -D warnings`. Add `pnpm check` that runs all of them.
  - Accept: `pnpm check` passes on a clean checkout and fails when a key is removed from `bn.json`. An ESLint rule also fails any `@tauri-apps/*` import outside `src/lib/api.ts`.
- [x] **0.5 CI** (GitHub Actions): run the checks and unit tests on macOS, Windows and Linux (Linux installs the Tauri system packages).
  - Accept: the workflow file is valid and every command in it passes locally. Green on GitHub is confirmed once the repo has a remote.
  - Not verified: the repo has no GitHub remote yet, so the workflow has never run there. The Windows and Linux legs are untested.
- [x] **0.6 Dev test sites** in `dev/`:
  - `docker-compose.yml` with services: `db` (mariadb), `wp-ssh` (WordPress + openssh-server + WP-CLI, SSH user `fleet`, port 2222→22, http 8081), `wp-plugin` (WordPress, http 8082, `connector-plugin/fleetpress-connector` bind-mounted into plugins).
  - `setup.sh`: installs WP on both sites, installs **older versions** of a few plugins so updates exist, puts `dev/fixtures/fp-breaker` v1.0 on both, and generates a dev-only SSH key into `dev/.keys/` (git-ignored). Running it again resets both sites. `verify.sh` checks the result.
  - Update states the sites give us: `classic-editor` and `akismet` have normal updates; `contact-form-7` has an update that WordPress marks **unavailable** because it needs a newer WordPress (the "blocked by requirements" case); `fp-breaker` 1.0 → 2.0 breaks the site.
  - `fixtures/fp-breaker/1.0` (fine) and `2.0` (causes a fatal error on the front end), plus zips.
  - **How 2.0 is offered as an update:** `fp-breaker` is not on wordpress.org, so it declares an `Update URI` and the dev mu-plugin `fp-dev-updates.php` hooks
    `update_plugins_{host}` to offer 2.0, with the zip served by each test site itself. Without this the rollback tests in Phases 3–5 cannot run.
  - Version 2.0 breaks the front end, the REST API and WP-CLI (everything except wp-admin and the login page), so it exercises `--skip-plugins` and the rescue mu-plugin.
  - Accept: both sites load in a browser, `ssh -p 2222 fleet@localhost` works with the dev key, and `wp plugin list` shows updates available **including `fp-breaker` 1.0 → 2.0**. Installing 2.0 by hand produces the fatal error; putting 1.0 back fixes it.
  - Verified 2026-11-30: `./dev/verify.sh` reports 24 passed, 0 failed.
- [x] **0.7 Tauri security baseline**: strict CSP in `tauri.conf.json` (also in dev), minimal `capabilities/default.json`, no remote URLs.
  - Accept: the built config has no `unsafe-eval`, no remote origins in `default-src`/`script-src`/`font-src`, and the capability file lists only what the app shell uses. The app still runs in dev with the CSP on.
  - Note: the dev policy (`devCsp`, also sent by the Vite dev server) differs from the production one in two ways only, both needed by Vite: inline scripts are allowed and the hot-reload websocket is allowed. `style-src` allows inline styles in both, which UI libraries need for positioning.
  - Verified 2026-11-30: the app renders and reads its version over IPC both in `pnpm tauri dev` and as a built app (`pnpm tauri build --debug --no-bundle`) running under the production policy. The only capability granted is `core:app:allow-version`.

**Phase exit**
- [x] `pnpm check` and `cargo test --workspace` pass.
- [x] `pnpm tauri dev` shows the shell; navigation, language and theme toggles work.
- [x] Docker sites are up and the 0.6 acceptance line passes.
- [x] Tracker row updated.

Left open from Phase 0: CI has not run on GitHub yet (no remote), see 0.5.

## Phase 1: Data layer, secrets, settings

- [x] **1.1 SQLite pool** at `app_data_dir()/fleetpress.db`, pragmas from §1.2, `sqlx::migrate!` on startup. Write migration `0001_init.sql`. Before applying pending migrations to an existing database, copy the file to `fleetpress.db.bak-<version>`.
  - Accept: first start creates the database; a second start applies nothing; a test proves the pre-migration copy is made.
  - Note: the copy is made with `VACUUM INTO`, so it is complete even while changes sit in the WAL file.
- [x] **1.2 Repositories** in `db/`: `sites`, `ssh_keys`, `known_hosts`, `runs`, `run_logs`, `backups`, `settings`. Typed structs, no SQL outside `db/`.
  - Accept: unit tests (in-memory SQLite) cover create/read/update/delete for each repository.
- [x] **1.3 `AppError`**: serializable to the frontend as `{ code, message, hint?, detail? }`. `hint` is a beginner-friendly next step. Includes `NotSupported { mode, feature }`. Mirrored in `api.ts`.
  - Accept: a test serializes each variant and checks the JSON shape; `detail` never contains a secret.
  - Note: every error has a specific `code` (for example `duplicate_site_url`, `site_not_found`). The frontend translates by code, and a Rust test fails if a code has no message in `en.json` or `bn.json`. `not_supported` still shows a generic translated message; naming the feature in both languages comes with the feature list in Phase 3.
- [x] **1.4 `secrets.rs`**: `put/get/delete(ref)` on the OS keychain (service `FleetPress`) behind a trait. Unit-test it with a mock backend. A missing keychain service (some Linux setups) gives a clear error with a hint.
  - Accept: mock-backed unit tests pass; a manual round trip works on this machine's real keychain.
  - Verified 2026-11-30 on the macOS keychain: `cargo test -p fleetpress --lib keychain_round_trip -- --ignored`. Windows and Linux stores are untested.
- [x] **1.5 Startup recovery**: mark `running` runs as `interrupted`, clear stale locks, set `needs_attention` on sites that were mid-update.
  - Accept: unit test seeds a running run with a locked site and checks all three effects.
- [x] **1.6 Settings**: language, theme, core update policy, backup retention (default: keep the last 5 per plugin), PageSpeed key ref, AI provider (Phase 8). Settings screen wired to the backend.
  - Accept: settings survive an app restart; lock semantics (two lockers, one wins) are unit-tested.
  - Verified 2026-11-30 in the real app: language, theme, WordPress update policy and backups-to-keep were changed, the app was restarted, and all four were still set.
  - Note: PageSpeed key and AI provider are stored and typed but have no controls yet; those arrive with Phase 8.
- [x] **1.7 App logging**: `tracing` to a rotating file with the redaction layer from §1.5.
  - Accept: unit test feeds a private key, a password and a pairing code through the redactor and none appear in the output.
  - Note: the redactor removes private-key blocks, values after secret-sounding names, and long mixed letter-and-digit tokens. It is a safety net; an unlabelled short secret (such as a bare 8-character pairing code) is not detectable, so the rule stays "never log secrets". Run-log `detail` and every error `detail` pass through it too.

**Phase exit**
- [x] `cargo test --workspace` and `pnpm check` pass (57 backend tests, 12 frontend tests).
- [x] Language and theme chosen in Settings are still set after restarting the app.
- [x] Tracker row updated.

## Phase 2: Sites UI and "Add site" wizard shell

- [x] **2.1 Sites list**: cards/table with name, URL, mode badge (SSH / Plugin), connection status, WP version, last health (OK/WARN/FAIL dot), updates-available count, tags, search and filter. Friendly empty state.
  - Accept: the list shows seeded sites in both modes; search and the mode/tag filters work.
- [x] **2.2 Site detail**: Overview (health, versions), Updates (inventory), History (runs), Connection (mode settings, "Test connection", "Switch connection method"), Notes.
  - Accept: every tab renders for a site in each mode; actions that need Phase 3/4 show a clear "not connected yet" state.
- [x] **2.3 Add-site wizard**, step 1: name + URL (normalize it, reject duplicates, and check from Rust that it responds and looks like WordPress).
  - Accept: unit tests cover URL normalization; a non-WordPress or unreachable URL gives a friendly message and still lets the user continue.
  - Verified 2026-11-30: the live check recognises both docker sites (`cargo test -p fleetpress --lib recognises_the_dev_wordpress_sites -- --ignored`), and in the real app a live `https://` site passed the check and moved on to step 2.
- [x] **2.4 Wizard step 2, "How should FleetPress connect?"**: two big cards with the comparison table above in plain words, plus a "Help me choose" helper:
  - Q1 "Does your hosting give you SSH access?" (Yes / No / Not sure → link with host-specific tips)
  - Q2 "Do you want FleetPress to be able to fix a site that's completely down?"
  - Q3 "Are you allowed to install plugins on this site?"
  - It recommends a mode with a one-line reason. **The user always makes the final choice.**
  - Accept: the recommendation logic is unit-tested for every answer combination.
- [x] **2.5 Edit / delete site** (with confirmation; deleting also removes its keychain secrets and offers "also remove FleetPress from the server", which Phases 3 and 4 implement).
  - Accept: after delete, the site row and its keychain entries are gone and its run history remains.
  - Note: the delete dialog says that nothing on the website changes. The "also remove FleetPress from the server" choice is added by 3.8 (SSH) and 4.2.1 (plugin), when there is something on the server to remove. Shared SSH keys are not deleted with a site.
- [x] **2.6 Bulk import** from CSV (name, url, mode, ssh_host, ssh_user, ssh_port, wp_path). Optional; mark it optional in the UI. Imported sites start as `pending`.
  - Accept: a CSV with one bad row imports the good rows and reports the bad one by line number.
  - Note: CSV is parsed in Rust (quoted fields, commas and line breaks inside quotes, any column order). Limits: 1 MB and 1,000 rows.

**Phase exit**
- [x] Sites can be created in both modes (connection steps stubbed), edited and deleted.
- [x] All text is in en + bn; the parity test passes.
- [~] Screens checked by hand in `pnpm tauri dev`, in light and dark.
  - Not verified: only the wizard (all three steps, light theme) was seen in the real app window. Every other Phase 2 screen and flow (list, search and filters, detail tabs, edit, switch connection, notes, delete, import, Bangla, dark) was checked in a headless browser against a stand-in backend, because the screen was locked and then in use. The real backend behind those flows is covered by unit tests. A full pass in the real app is still to do.
- [x] Tracker row updated.

## Phase 3: SSH mode

- [x] **3.1 SSH client** (`transport/ssh/client.rs`, russh): a connection pool keyed by site, with keepalive and reconnect. `exec(cmd) -> {stdout, stderr, exit}` with a timeout. One command-builder helper that shell-escapes every argument.
  - Accept: unit tests feed hostile slugs and paths (`; rm -rf`, quotes, newlines, `$()`) through the builder and the output is inert.
  - Note: connections are pooled per site and reopened when they have dropped. A command that fails because the connection was lost is not re-run automatically, since re-running an update is not safe; the caller decides. Home-folder paths are written as `"$HOME"/…` because `~` does not expand inside quotes.
- [x] **3.2 Key management**: generate an Ed25519 key in the app (private key → keychain, public key + fingerprint → db). Also import an existing key file (with passphrase support; the passphrase is used once and never stored). Copy the public key with one click.
  - Accept: a generated key authenticates against `wp-ssh`; no private key material appears in SQLite or logs.
  - Note: one FleetPress key is created on first use and shared by all sites. An imported key is stored decrypted in the keychain (the keychain is its protection from then on); its passphrase is used once and never stored.
- [x] **3.3 Wizard, SSH branch**:
  1. Host, port, username (with host-specific hints: cPanel, Hostinger, SiteGround, Cloudways, Plesk, generic VPS).
  2. Choose how to install the key:
     - **(a) "Paste this key into your hosting panel"**, with a step-by-step guide per host.
     - **(b) "Enter your SSH password once"**: the app appends the public key to `~/.ssh/authorized_keys` with correct permissions (700/600), then forgets the password. Supports password and keyboard-interactive auth.
  3. **Host key check**: show the fingerprint on first use and ask "Trust this server?". Store it. A later mismatch → block with a red warning.
  - Accept: both key-install options complete against `wp-ssh`.
  - Verified 2026-11-30 by the live test `the_wizard_connects_a_site_with_either_way_of_installing_the_key`.
  - Not verified: keyboard-interactive password login is implemented but the test server only offers plain password login. The per-host guides (cPanel, Hostinger, SiteGround, Cloudways, Plesk) are written from general knowledge of those panels and have not been checked against each host's current screens.
  - Note: a changed host key is blocked everywhere. It can be replaced only from the Trust step, behind a separate confirmation ("My host confirmed the change"), and the server must still show exactly the fingerprint the user was shown.
- [x] **3.4 Find WordPress**: search for `wp-load.php` in `~/public_html`, `~/www`, `~/htdocs`, `~/domains/*/public_html`, `/var/www/*` (max depth 3, short timeout). Match the right install by `siteurl`. Let the user pick if there are several, or type a path.
  - Accept: finds the `wp-ssh` install and rejects a typed path that has no `wp-load.php`.
- [x] **3.5 WP-CLI detection**: try `wp --version`. If it's missing, offer "Install WP-CLI for me": download `wp-cli.phar` to `~/.fleetpress/wp-cli.phar`, **verify its published SHA-512 checksum**, and use `php -d memory_limit=512M ~/.fleetpress/wp-cli.phar`. Store the chosen `wp_cli_cmd`. If PHP CLI is missing, say so and suggest the plugin mode. If the SSH user is root, warn and add `--allow-root`.
  - Accept: works on `wp-ssh` both with the system `wp` and with the downloaded phar; a corrupted download is rejected.
  - Note: WP-CLI 2.12.0 is pinned. The checksum is fetched by this computer and compared with a hash computed on the server, so the two copies travel separately. `sites.wp_cli_cmd` stores only `wp` or `phar`, never a free-form command.
- [x] **3.6 Implement `SshConnection`**:
  - test: also reports multisite (`wp core is-installed --network`) and free disk space.
  - inventory: `wp core version`, `wp core check-update --format=json`, `wp plugin list --format=json`, `wp theme list --format=json`. Run it normally first, because premium plugins announce their updates from their own code; if that fails, run it again with `--skip-plugins --skip-themes` so a broken plugin can't block it, and say that some premium updates may be missing.
  - backup (plugin/theme): `tar -czf ~/.fleetpress/backups/<kind>-<slug>-<version>-<ts>.tgz -C wp-content/<plugins|themes> <slug>`. Check free disk space first.
  - restore: extract to a temp folder next to the target, then swap folders, so a failed extract never leaves the site without the plugin.
  - backup (database): `wp db export - | gzip > ~/.fleetpress/backups/db-<ts>.sql.gz`.
  - backup (languages): tar of `wp-content/languages`, same pattern as plugins.
  - update_core: `wp core update [--minor]`, then `wp core update-db`.
  - update_plugin / update_theme: `wp plugin update <slug> --format=json`; map licence/package errors to `update_blocked_reason`.
  - flush_caches: `wp cache flush`, plus plugin-specific commands when the plugin is detected (WP Rocket, LiteSpeed, W3TC, WP Super Cache, Elementor `wp elementor flush-css`). Ignore "command not found" for these.
  - rescue_disable_plugin: `wp plugin deactivate <slug> --skip-plugins --skip-themes`, falling back to renaming the folder to `<slug>.fleetpress-disabled`.
  - clear_maintenance_mode: remove `<wp_path>/.maintenance`.
  - All commands run as `cd <wp_path> && <wp_cli_cmd> ... --no-color`.
  - Accept: integration tests against `wp-ssh` cover inventory, backup → update → restore of `fp-breaker`, db backup, and rescue while the site shows a fatal error.
  - Verified 2026-11-30: 12 live tests pass (`cargo test -p fleetpress --lib -- --ignored`).
  - Note: backups live in `~/.fleetpress/backups/<site id>/` and are named `<kind>@<slug>@<version>@<time>.tgz`. A backup is addressed by file name only, and the name must parse as one FleetPress made. The database backup is `wp db export` then `gzip` (no pipe, so a failed export cannot look like a success).
  - Not verified: `install_plugin_zip`, `update_core` with a real update, `update_theme` and `update_translations` are implemented but have no live test yet; they are exercised by the runner tests in Phase 5.
- [x] **3.7 Friendly error mapping**: permission denied (publickey), host unreachable, timeout, WP-CLI memory exhausted (retry with a higher memory limit), "not a WordPress install", disk full, multisite. Each gets a `hint`.
  - Accept: unit tests map sample stderr output to the right error code and hint.
  - Not done: the automatic retry with a higher memory limit. A memory error is reported with a hint instead. To do in Phase 5 with the runner, where retries are decided.
- [x] **3.8 Server cleanup**: apply backup retention on the server, list/delete backups, and "Remove FleetPress from this server" (deletes `~/.fleetpress` and the app's line in `authorized_keys`, after confirmation).
  - Accept: after cleanup, `~/.fleetpress` is gone and the key no longer authenticates.
  - Note: "Remove FleetPress from this server" is on the Connection tab and offered as a checkbox when deleting a site. Listing, deleting and cleaning up backups have commands but no screen until the Backups screen in 6.7.

**Phase exit**
- [x] Against `wp-ssh`: wizard completes with both key-install options, Test connection passes, inventory shows the outdated plugins.
- [x] Changing the server host key blocks the connection with the red warning.
- [x] `cargo test --workspace -- --ignored` passes for the SSH tests.
- [x] Tracker row updated.

Phase 3 in the real app: on 2026-11-30 the user connected a real site over SSH through the wizard in the running
app, and it reached "connected". That is the real-app click-through for the SSH wizard, against a real host.

## Phase 4: Connector plugin mode

### 4.1 Protocol (implement exactly)

- **Transport:** HTTPS only. Plain `http://` is accepted only for `localhost` / `127.0.0.1` (development).
- **Base URL:** `{site}/wp-json/fleetpress/v1/`, with fallback `{site}/?rest_route=/fleetpress/v1/` if pretty permalinks are off or `/wp-json` is blocked. The style that worked is stored in `sites.connector_route_style`.
- **Pairing:**
  1. In WP admin → **Tools → FleetPress**, an admin clicks "Connect a FleetPress app". The plugin creates an **8-character code** (unambiguous alphabet), stores only its hash plus the admin's user ID, and it expires in 10 minutes.
  2. In the app, the user pastes the code. The app generates an **Ed25519 keypair** for this site (private key → keychain) and calls `POST /pair {code, app_public_key, app_label}`.
  3. The plugin checks the code (constant-time, single-use, max 5 attempts per 10 min per IP), stores the public key with a `key_id`, and returns `{site_id, key_id, connector_version, wp_version, capabilities}`.
- **Every other request is signed**, with these headers:
  `X-FP-Key-Id`, `X-FP-Timestamp` (unix seconds), `X-FP-Nonce` (16 random bytes, base64url), `X-FP-Signature`.
  Canonical string (UTF-8, `\n`-joined):
  `FP1`, METHOD, route path (e.g. `/fleetpress/v1/updates`), sorted query string, timestamp, nonce, hex(sha256(body)).
  Signature = base64(Ed25519 sign(canonical)). The plugin verifies with `sodium_crypto_sign_verify_detached`,
  rejects a timestamp skew over 300s, and stores used nonces for 10 minutes. Failures return a generic 401.
  - The route path is always the canonical REST route, whichever URL style carried it. The `rest_route` parameter is **not** part of the signed query string.
  - The body hash is over the raw request bytes. Because PHP cannot read the raw body of a `multipart/form-data` request, **no endpoint uses multipart**: files are sent as a raw `application/octet-stream` body with options in the query string.
  - Used nonces are stored in the plugin's own table (not transients, which an object cache may drop), with expired rows cleaned on each request.
  - On success, the plugin calls `wp_set_current_user(<pairing admin id>)` and then checks that this user still exists and still has the capability the endpoint needs. If not, the key is rejected and the admin page says why.
- **Long requests:** shared hosts and proxies often cut requests at 30–100s. Every changing request carries an `operation_id`. The plugin records its state and result, so if the connection drops the app asks `GET /operation/{id}` instead of guessing or repeating the update.
- **Endpoints:**
  | Method | Route | Purpose |
  |---|---|---|
  | POST | `/pair` | pairing (unsigned, code-protected) |
  | POST | `/unpair` | revoke this key |
  | GET | `/info` | versions, site URL, capabilities, multisite flag, filesystem method, loopback status, upload size limit |
  | GET | `/updates?refresh=1` | core/plugins/themes/translations + available versions |
  | POST | `/backup` `{kind, slug}` | zip a plugin, theme or the languages folder, or export the database → `wp-content/fleetpress-backups/<random>/` |
  | GET | `/backups` | list backups that exist |
  | POST | `/backup/delete` `{backup_id}` | delete one backup |
  | POST | `/restore` `{backup_id}` | restore a plugin or theme folder from a backup |
  | POST | `/update/core` `{policy, backup_id}` | `Core_Upgrader`; needs a database backup |
  | POST | `/update/core/database` | `wp_upgrade()`, in its own request so it runs the new code |
  | POST | `/update/plugin` `{slug, backup_id}` or `{slug, no_backup: true}` | `Plugin_Upgrader` → loopback check → auto-restore from `backup_id` if broken. With `no_backup` (only when the user switched backups off; capability `update_without_backup`) there is nothing to restore, so the loopback check is skipped and the app checks the site |
  | POST | `/update/theme` `{slug, backup_id}` | `Theme_Upgrader` → loopback check → auto-restore if broken |
  | POST | `/update/translations` | `Language_Pack_Upgrader` |
  | POST | `/cache/flush` | `wp_cache_flush` + known cache plugins |
  | POST | `/plugin/install?activate=0|1` (raw zip body) | premium plugin install/overwrite |
  | POST | `/maintenance/clear` | remove a stuck `.maintenance` file |
  | GET | `/operation/{id}` | state and result of a changing request |
  | GET | `/health/self` | loopback request to the home page |

### 4.2 Tasks

- [x] **4.2.1 Plugin skeleton** `fleetpress-connector`: main file, `includes/class-fleetpress-*.php` (Auth, Pairing, Routes, Updater, Backups, Cache, Rescue, Admin), activation creates the nonce/operations tables, uninstall cleanup removes tables, options, backups and the rescue mu-plugin, i18n-ready, PHP 7.4+ and WP 6.3+ checks, GPL-2.0-or-later header. Refuses to activate on multisite with a clear notice.
  - Accept: activates and deactivates cleanly on `wp-plugin`; `php -l` passes on every file; uninstall leaves nothing behind.
  - Verified 2026-11-30: installed from the built zip on the clean `wp-ssh` site, activated, then uninstalled; tables, options, rescue helper, backups folder and plugin folder were all gone.
  - Note: translatable (text domain, translator comments) but no `.pot` file or Bangla translation of the plugin yet.
- [x] **4.2.2 Admin page** (Tools → FleetPress): connection status, generate a pairing code (big, copyable, countdown), connected apps list with **Revoke**, toggle "Allow AI file read/edit" (default OFF, used in Phase 8), rescue status, and an activity log of the last 100 actions.
  - Accept: only users with `manage_options` can open it; every form has a nonce; all output is escaped.
  - Verified 2026-11-30 through a real login on `wp-plugin`: the page renders with no PHP notices, the form creates a code, a post without the nonce gets 403, a logged-out visitor is redirected.
  - Note: the page shows the time the code stops working instead of a live countdown (no JavaScript on the page).
- [x] **4.2.3 Auth + pairing** exactly as in §4.1. Unit-test the canonical string on both sides with the **same test vectors** (put them in `dev/fixtures/signing-vectors.json`).
  - Accept: Rust and PHP produce identical canonical strings and signatures for every vector, including both URL styles.
- [x] **4.2.4 Updater endpoints**: load `wp-admin/includes/{file,misc,plugin,class-wp-upgrader}.php`, use a quiet skin that captures messages, `set_time_limit(300)`, `ignore_user_abort(true)`. If `WP_Filesystem()` needs FTP credentials, return the error code `filesystem_credentials_required` with a hint. After an update, make sure the plugin is still active if it was active before.
  - Accept: plugin, theme, translation and core updates work on `wp-plugin`; an update without a valid `backup_id` is refused.
  - Note: WordPress switches an active plugin off before updating it. The plugin switches it back on **before** checking the site, otherwise a broken update looks fine during the check. After a core update the database upgrade runs in a separate request (`POST /update/core/database`) so that it uses the new code.
  - Not verified: a real theme update and a real core version change (the test site has no installable ones), and the `filesystem_credentials_required` path.
- [x] **4.2.5 Backups + auto-restore**: copy the folder to the backups dir (random subfolder and file names, `index.php` + `.htaccess` deny; the random names are the protection on nginx, where `.htaccess` is ignored). After an update, do a loopback GET of the home page. If it was OK before and now fails (5xx or a fatal marker), restore the folder and return `{success:false, rolled_back:true}`. If loopback doesn't work on the host (tested before the update), skip it and rely on the app-side check. Keep the last 5 backups per plugin.
  - Accept: updating `fp-breaker` to 2.0 on `wp-plugin` restores 1.0 and reports `rolled_back`.
- [x] **4.2.6 Rescue mu-plugin (recommended)**: when activated, the connector tries to copy `fleetpress-rescue.php` into `wp-content/mu-plugins/`. It runs **before normal plugins**. It handles only a signed `?fleetpress_rescue=1` request, which can (a) restore a backup or (b) rename a plugin folder to disable it, then exits. It uses the same signature, timestamp and nonce checks as the REST API and shares no code path that a broken plugin can break. If mu-plugins isn't writable, show "Rescue not available" in the admin page and in the app. The connector keeps the mu-plugin's version in step with its own.
  - Accept: with `fp-breaker` 2.0 forced active and the site showing a fatal error, a rescue request disables it and the site recovers; unsigned and replayed rescue requests are rejected.
- [x] **4.2.7 Cache flush**: `wp_cache_flush()`, plus WP Rocket (`rocket_clean_domain`), LiteSpeed (`do_action('litespeed_purge_all')`), W3TC (`w3tc_flush_all`), WP Super Cache (`wp_cache_clear_cache`), Autoptimize, and Elementor CSS regeneration, each only if `function_exists`/the class exists.
  - Accept: the endpoint reports which caches it flushed and never fatals when none are installed.
- [x] **4.2.8 Packaging**: `pnpm build:connector` builds `fleetpress-connector.zip`. The app bundles it as a resource, and the wizard has a **"Download connector plugin"** button.
  - Accept: the built zip installs through Plugins → Add New → Upload on a clean WordPress.
- [x] **4.2.9 App side** `transport/connector/`: an HTTP client with signing, the `?rest_route=` fallback, HTTPS enforcement, timeouts (300s for updates), retry once on network error for GET only, operation polling after a dropped connection, and mapping of plugin error codes → `AppError` with hints (REST blocked by a security plugin, filesystem credentials needed, signature rejected → "re-pair", clock wrong on this computer, connector too old → "update connector", upload too large).
  - Accept: `ConnectorConnection` passes the same trait-level integration tests as `SshConnection`, apart from documented `NotSupported` cases.
  - Note: `NotSupported` in plugin mode: rescue when the helper is not installed; clearing maintenance mode while WordPress is showing its maintenance page (nothing reaches a plugin then; WordPress drops the page by itself after ten minutes).
  - Note: a rejected signature is reported as "clock wrong" when the site's `Date` header is more than 240 seconds from this computer's clock.
- [x] **4.2.10 Wizard, plugin branch**: (1) download the zip + show how to upload it (Plugins → Add New → Upload), (2) "Open your WP admin" button, (3) paste the pairing code, (4) Test connection, which shows whether rescue is available.
  - Accept: the wizard completes against `wp-plugin`; a wrong or expired code gives a friendly message.
  - Not verified: the screens were checked in a headless browser against a stand-in backend and the pairing flow by live tests, but not together in the real app. "Save the plugin to Downloads" and "Open … in WordPress" need the running app and have not been clicked.
- [x] **4.2.11 Operation tracking**: `operation_id` handling, `GET /operation/{id}`, and cleanup of old records.
  - Accept: an integration test drops the connection mid-update and the app still reports the correct outcome without running the update twice.
- [~] **4.2.12 Plugin tests and standards**: PHP unit tests for the canonical string, pairing limits and nonce reuse; `composer lint` (PHPCS with WordPress standards, dev-only dependency).
  - Accept: `composer lint` and the PHP tests pass. (Adding PHPCS as a dev dependency needs the user's OK first.)
  - Done: `pnpm check:php` lints every PHP file and runs `connector-plugin/tests/run.php`, a dependency-free test script (108 checks: shared signing vectors, timestamps, nonce reuse, full request verification, transport, pairing limits, backup file names).
  - Open: `composer lint` with PHPCS and the WordPress standards. The code is written to those standards with `phpcs:ignore` notes where it departs, but PHPCS has never been run on it. Waiting for the OK to add the dev dependency.
- [x] **4.2.13 Database export in the connector** (decision Q3): `/backup` with `kind: database` writes a gzipped SQL dump into the protected backups folder using `$wpdb`, table by table and in row batches so it stays within memory and time limits, continuing across requests through the operation record when the database is large. `/restore` can import it. Reports `db_backup` in capabilities only after a self-test succeeds.
  - Accept: on `wp-plugin` the dump restores into an empty database and WordPress works; a core update without a successful database backup is refused; the dump file is not downloadable over HTTP.
  - Note: both directions work in 20-second steps with a cursor the app sends back. A restore loads into temporary tables and swaps them in with one `RENAME TABLE`, carrying the connector's own options across so the pairing survives.
  - Known limits: the export is not a single point-in-time snapshot (the site stays live while it runs), and a table with named foreign-key constraints may fail to load into its temporary copy, in which case the restore stops before changing anything.

**Phase exit**
- [x] Against `wp-plugin`: pairing works; a replayed request, a changed body, an old timestamp and a plain-http remote URL are all rejected.
- [x] Inventory works; `fp-breaker` 2.0 auto-restores to 1.0; rescue disables a plugin while the site shows a fatal error.
- [x] Unpair/Revoke from either side stops further requests. (App-side unpair and a demoted administrator are covered by live tests; revoking from the admin page is covered by the plugin's own tests.)
- [x] `cargo test --workspace -- --ignored` passes for both modes (20 live tests, 2026-11-30).
- [x] Tracker row updated.

Left open from Phase 4: PHPCS (4.2.12, needs an OK), and a click-through of the plugin connect wizard in the real app.

## Phase 5: Update runner, health checks, live logs

- [x] **5.1 Health module** (§1.4) with unit tests for the comparison rules.
  - Accept: one unit test per FAIL/WARN/OK rule, plus the "already unhealthy before" case.
  - Done 2026-11-30: `health/` (16 unit tests, one per rule, plus "already unhealthy before").
- [x] **5.2 Runner** (§1.3): a `tokio` task per run, cancellation token, site lock/unlock, step functions that take `&dyn SiteConnection`. Mode differences are handled only through `capabilities()`. Every backup is recorded in `backups` before the change it protects.
  - Accept: step ordering is unit-tested with a fake `SiteConnection`, including rollback, timeout-then-recheck, and Stop between plugins.
  - Done 2026-11-30: `runner/` (`mod.rs`, `site_run.rs`, `manager.rs`). 21 unit tests against a scripted `SiteConnection`: step order, rollback, restore → rescue restore → switch plugin off, timeout-then-recheck, Stop between plugins, locked, unhealthy, blocked, excluded, backup failure, core policy, maintenance mode in both styles.
  - Changed while building: when connecting fails the runner looks at the site itself; a site that is down is reported as "already showing a problem, skipped" instead of "could not connect" (plugin mode cannot reach a broken site at all).
- [x] **5.3 Events + persistence**: every log line goes to `run_logs` **and** is emitted as `run:log`. Site status changes go out as `run:site-status`, the end as `run:finished`.
  - Accept: after a run, the rows in `run_logs` match the events received, in order.
  - Done 2026-11-30: migration `0002_run_log_keys.sql` adds `key` and `params` to `run_logs`, so each line is stored with its message key and shown in the user's language (gap 36). A unit test compares the stored rows with the events received.
- [x] **5.4 Run screen**: pick sites (select all / by tag / only sites with updates), options (check only, include core, include themes, include translations). **"Check only" is the default the first time.** The live view shows one row per site with a step progress bar, plain-language log lines, "Show technical details", and a **Stop** button with a "will stop after the current step" note. Starting a run while one is active is not offered.
  - Accept: checked by hand in `pnpm tauri dev` with a mixed-mode run.
  - Done 2026-11-30. Checked by hand in `pnpm tauri dev` with both docker sites in one run: site picker, options, live progress and log, Stop. "Check only" is preselected the first time.
- [x] **5.5 Results summary**: per site, what was updated (from → to), what was rolled back and why, what needs attention (licence needed, skipped because unhealthy), and the health before/after side by side. "Copy report" produces a client-ready text summary.
  - Accept: report text is unit-tested from a fixed run fixture, in en and bn.
  - Done 2026-11-30: `features/runs/results.ts`; the report text has snapshot tests in en and bn for an update run and a check.
  - Not verified: pressing "Copy report" in the real app (it would have overwritten the clipboard of the person using the computer). The text and the copy helper are tested separately.
- [x] **5.6 Broken site flow**: if health_after is FAIL, show a red card with what changed and buttons: "Roll back last update" (both modes), "Disable plugin X" (SSH, or plugin + rescue), and "Manual steps" (recovery-mode email, rename the folder via File Manager). A failed core update shows the guided core recovery for SSH and manual steps for plugin mode.
  - Accept: each button works against the docker sites in the mode that supports it and shows the "Available with SSH only" style message in the other.
  - Done 2026-11-30: recovery card on the run results and on the site page. A live test breaks each docker site with FP Breaker 2.0 and recovers it with "roll back" and with "switch off the plugin", in both modes.
  - Changed: core recovery is guided steps in both modes (the SSH steps show the exact commands and the database backup's path). There is no one-click core rollback; see the Decision log.
  - Not verified: the card itself on screen (no run left a docker site broken, because rollback worked every time), and a plugin site without the rescue helper (the docker site has it; the button is disabled with an explanation in that case).
- [x] **5.7 Per-site skip list**: "Never update this plugin/theme on this site" (`excluded_slugs`), shown in the Updates tab and respected by the runner.
  - Accept: an excluded plugin with an update is listed as skipped and left untouched.
  - Done 2026-11-30: "Never update" switch on each plugin and theme in the Updates tab; unit-tested in the runner. Not checked by hand in the real app.
- [x] **5.8 Interrupted and closing**: the close-during-run confirmation, and the "Check this site now" prompt for sites with `needs_attention`.
  - Accept: killing the app mid-run, then restarting, shows the run as interrupted, the site unlocked, and the prompt.
  - Done 2026-11-30. Checked by hand: closing the window during a run shows the dialog, and "Stop after this step and quit" stops the run and closes the app; killing the app mid-run and restarting shows the run as interrupted, the site unlocked, and the "Check this site now" prompt.
  - Not verified: that check running to its end in the dev app. macOS asked for keychain access for the rebuilt dev binary (see Risks), which needs the user's password.

**Phase exit**
- [x] A mixed run over `wp-ssh` + `wp-plugin` updates the outdated plugins and rolls back `fp-breaker` 2.0 on both. (Live test `runner::live_tests`, and by hand in the app.)
- [x] The summary is correct, Stop works between steps, and a second run on a locked site is skipped. (Same live test; Stop also by hand.)
- [x] A site made unhealthy before the run is skipped, not updated. (Same live test.)
- [x] Tracker row updated.

**Open after Phase 5**
- The automatic WP-CLI retry with a higher memory limit (deferred from 3.7) is still not built. A memory error is reported with a hint.
- `update_core`, `update_theme` and `update_translations` have no live test with a real update: the docker sites offer none within the default policy. They are covered by the scripted runner tests only.
- The on-screen checks listed as "Not verified" under 5.5, 5.6, 5.7 and 5.8.

## Phase 6: History, dashboard, beginner polish

- [x] **6.1 Runs history**: list + detail, filter by site/status, re-open full logs.
  - Accept: a finished run re-opens with the same log lines that were shown live.
  - Done 2026-12-01: filters by site and by result on the Runs page (`list_runs` with `RunFilter`, unit-tested). Each run lists the sites it covered. Logs re-open from SQLite exactly as sent live (Phase 5 test `every_log_line_is_in_the_database_and_was_sent_in_the_same_order`).
- [x] **6.2 Dashboard**: fleet health at a glance (OK/WARN/FAIL counts), "X updates available across Y sites", sites needing attention, last run, a big **"Check all sites"** button.
  - Accept: counts match the database for a seeded fleet.
  - Done 2026-12-01: `features/dashboard/summary.ts`, tested against a seeded fleet of eight sites. Checked by hand in the app, in Bangla and in English with the dark theme.
- [x] **6.3 First-run onboarding**: welcome → language → add your first site → first check-only run → "You're set up!".
  - Accept: shown only on a fresh database and can be skipped.
  - Done 2026-12-01: `/welcome`, shown when the new `onboarding_done` setting is false and there are no sites; a reminder above every page until setup is finished or skipped. Progress is worked out from the sites and runs, so it survives leaving the page. Checked by hand on a fresh database: welcome → Bangla → checklist → first check → "You're set up!" → the reminder disappears.
- [x] **6.4 Help center**: "Which connection should I choose?", host-specific SSH guides, glossary (SSH, WP-CLI, plugin, rollback), common errors and fixes. Error hints link to the matching help entry.
  - Accept: every `AppError` code used so far has a help entry.
  - Done 2026-12-01: Help page with 11 problem topics, the connection choice, host guides and a 10-word glossary, all searchable. Every error message has a "How to fix this" link to its topic. A test fails if any error code in `en.json` has no topic. Checked by hand: the link opens and scrolls to the topic.
- [ ] **6.5 Notifications**: native OS notification when a run finishes or a site fails.
  - Accept: seen on this machine; the capability file grants only the notification permission needed.
  - Built 2026-12-01: `tauri-plugin-notification`, used from Rust only, so the window's capability file grants nothing for it. A notification when a run ends and when a site fails, in the user's language (unit-tested in en and bn).
  - Not verified yet: seeing one. In `tauri dev` the plugin sends as Terminal and nothing showed. A bundled debug build sends as FleetPress, and macOS showed its one-time "FleetPress Notifications" permission prompt, which was left for the user to answer.
- [x] **6.6 Full Bangla translation** review. Every string comes from i18n; no hard-coded text (add a lint check).
  - Accept: the lint check fails on a hard-coded JSX string.
  - Done 2026-12-01: in-repo ESLint rule `eslint-rules/no-literal-ui-text.js` (no new package) reports words in JSX text and in readable attributes (`title`, `aria-label`, `placeholder`, `alt`, `label`). A test shows it failing on hard-coded JSX; the app has no violations.
  - Bangla: every English key has a Bangla value. The English words left in `bn.json` are brand names, paths, commands, and labels that are English on screen in other software (hosting panels, WordPress admin, a macOS button). A review by a native speaker is still worth doing.
- [x] **6.7 Backups screen** (live test passed in both modes, 2026-12-01): list per site (from `backups`, reconciled with `list_backups()` so missing files are marked), restore, delete, retention cleanup. Works in both modes.
  - Accept: restore and delete work against both docker sites.
  - Built 2026-12-01: Backups tab on each site (`sites/backups.rs`): records are checked against the site's own list; a backup gone from the site is marked missing, one the app never recorded is added. Restore, remove, and "remove old backups". All refused during a run. A database restore warns that later changes are lost. Reconciliation is unit-tested.
  - Not verified yet: the live test `the_backups_screen_lists_restores_and_deletes_in_both_modes` is written but not run, because the docker sites were down (colima is no longer installed on this machine). Checked by hand only with an unreachable site (the "could not ask the site" state).
- [x] **6.8 Export diagnostics**: one button that saves the redacted app log and version info to a file the user can send for support.
  - Accept: the exported file contains no key, password, pairing code or signature.
  - Done 2026-12-01: Settings → "Export diagnostics" saves `fleetpress-diagnostics-<date>.txt` to Downloads with the version, counts (no site names), and the newest 3000 log lines, redacted again as a whole. A unit test feeds it a password, a private key, a pairing code, a signature, a bearer token and an API key, and none survive.
  - Not verified: pressing the button in the app (it opens a Finder window on the user's screen).

**Phase exit**
- [ ] A first-time user can go from install to a successful check-only run without reading docs (test with a real beginner and note any friction in the Decision log).
  - Needs a real person. Not something a session can do.
- [ ] Keyboard navigation works on the main path and both themes are readable.
  - Both themes checked by hand on the new screens (light in Bangla, dark in English). Keyboard: every control is a real button, link or form field with a visible focus ring, but tabbing through the app was not tried (it would send keystrokes to whatever window is in front).
- [ ] Tracker row updated.

## Phase 7: Packaging and release (v1.0)

- [x] **7.0 Fix the 2026-12-01 review findings** before anything is packaged. A three-part review (backend, connector, frontend) found these; items marked (checked) were confirmed in code.
  - Safety:
    - (checked) A site can be deleted, switched, disconnected or re-set-up while a run updates it. Refuse these during a run: one site-lock helper used by every manual change (restore, disable, backup delete/clean, wizard steps, switch, delete), and disabled buttons in the app.
    - (checked) Slugs may start with `-`, so `--all` reaches WP-CLI as a flag. Reject a leading `-` (and tighten the CLAUDE.md regex wording).
    - (checked) SSH database restore pipes `gunzip | wp db import` without `pipefail`. Test the archive first and fail on any part of the pipe.
    - (checked) The connector keeps the plain pairing code in a transient for 10 minutes. Store nothing readable; show it once.
    - A backup that times out leaves a partial archive that looks valid, and retention can then delete the last good one. Temp name + rename on success, clean up on error (SSH and connector).
    - A failed WordPress core update is not followed by a health check, so the next plugin gets the blame.
    - Connector: a plugin that fatals on activation skips the in-request rollback (add a fixture that fatals at load time and test both modes).
    - Connector: database export pages with OFFSET (rows can be skipped on a busy site); revoke can be undone by a concurrent "last used" write; installing a zip over an existing plugin takes no backup; the operation lock is not atomic.
  - Bugs: the runs list is not refreshed when a run starts (wrong query key); "Install updates" opens the Runs page set to check only; plugin pairing gets stuck when the test after pairing fails; the close-during-run dialog can freeze; site History rows are not links; the Dashboard shows zeros while loading; one hung SSH login blocks SSH for all sites; a panic in the run task blocks all later runs; a broken site is reported "Stopped" when Stop was pressed; raw server output in run logs is not redacted; "already up to date" counts as an update.
  - Polish: screen-reader announcements for live runs, focus on wizard step change, muted text contrast in light mode, localised digits in Bangla, double-submit on CSV import, "Copied" never resets, connector readme.txt and languages folder for wordpress.org.
  - Accept: each safety item has a test that failed before the fix (unit or live), and `pnpm check` passes.
- [x] **7.1 Icons + metadata**, app version shown in Settings → About, final bundle identifier (Q1).
  - Accept: the built app shows the right name, icon and version.
- [x] **7.2 Build installers** (done 2026-12-02: tag v0.1.0 built the universal .dmg, .msi, setup .exe, .AppImage, .deb and .rpm in CI): `.dmg` (macOS universal), `.msi`/NSIS (Windows), `.AppImage`/`.deb` (Linux) via CI on tags.
  - Accept: a tag produces all artifacts in CI.
- [ ] **7.3 Code signing** (`docs/UNSIGNED-BUILDS.md` written; waits on someone following it once with a downloaded build): macOS Developer ID + notarization and a Windows code-signing certificate for public release. For personal use, unsigned/ad-hoc builds are fine (document how to open them).
  - Accept: either signed builds verify, or the "how to open an unsigned build" page exists and was followed once.
- [ ] **7.4 Auto-updater** (built 2026-12-01: Settings → About checks and installs, refused during a run; CI bakes in the address and public key. Waits on the first two signed releases on GitHub to prove an update): `tauri-plugin-updater` with signed update manifests hosted on GitHub Releases. The updater private key lives only in CI secrets.
  - Accept: an older build updates itself to a newer test release.
- [x] **7.5 Connector plugin release**: version check in the app ("Connector update available"), and the app can push a connector update to a site over the connector itself (which also refreshes the rescue mu-plugin).
  - Accept: `wp-plugin` goes from an older connector build to the current one, stays paired, and rescue still works.
- [x] **7.6 Export/import app data** (sites + settings, **without** secrets), with a format version, for moving to a new computer. Imported sites are `pending` until re-connected.
  - Accept: export on one data dir, import on a fresh one, sites appear and ask to be re-connected.
- [x] **7.7 Release docs**: README, user guide, privacy statement ("no telemetry"), licences (app licence per Q5, connector GPL-2.0-or-later), third-party notices.
  - Accept: all four documents exist and match what the app does.

**Phase exit**
- [ ] A fresh install on each supported OS (Q2) can add a site in both modes and run an update.
- [ ] Tracker row updated.

## Phase 8: AI with Claude (v1.1)

- [x] **8.0 Re-verify before building**: check the current `claude` CLI flags, the stream-json event format, the MCP config format and the current model IDs against the official docs, and correct this phase's tasks if they changed. Add migration `0003_ai.sql`.
  - Accept: a Decision log entry records what was checked and any corrections.
- [x] **8.1 Provider abstraction** `ai::Provider`:
  - `ClaudeCodeCli`: find the `claude` binary (login shell `command -v claude`, then known paths on macOS/Windows/Linux), check that it's signed in (`claude -p "ok" --output-format json`), and spawn it with `-p --output-format stream-json --verbose --mcp-config <tmp> --allowedTools <list> --permission-mode dontAsk`. Remove `ANTHROPIC_API_KEY` from the child env. Parse the JSONL stream into UI events.
  - `AnthropicApi`: Messages API with tool use, the key from the keychain, and a configurable model in Settings.
  - Settings shows which provider is active. CLI mode is labeled "Uses your own Claude plan (personal use)".
  - Accept: both providers complete a no-tool round trip; the stream parser is unit-tested from recorded output.
- [x] **8.2 Local tool API**: an HTTP server on `127.0.0.1:<random port>`, active only during an AI session, requiring a per-session random bearer token. It checks the `Host` header.
  - Accept: requests without the token, with a wrong `Host`, or after the session ends are refused.
- [x] **8.3 `fleetpress-mcp` sidecar** (rmcp, stdio): exposes the tools and forwards each call to the local tool API (port + token passed via env). Bundle it via `externalBin` (binary names need target-triple suffixes; add a build script).
  - Accept: the bundled app starts the sidecar and a tool call reaches the local API.
- [x] **8.4 Tools**:
  - Read: `site_info`, `list_plugins`, `read_file` (within the WP root; deny `wp-config.php`, `.env`, keys), `http_get` (site URLs only), `pagespeed` (PageSpeed Insights v5), `seo_meta_read`.
  - Plan: `propose_plan` (structured steps, each with a risk level).
  - Write (gated): `backup_file`, `edit_file` (exact search/replace, shows a diff), `seo_meta_write`, `clear_caches`, `restore_backup`.
  - Report: `final_report`.
  - Everything a tool returns from a site is untrusted text: it can never approve a plan, widen the scope, or reach a secret.
  - Accept: path traversal, symlink escape and deny-list reads are refused in unit tests.
- [x] **8.5 Four safety gates** for every write:
  1. The session has a **user-approved plan**, and this step is in it.
  2. The path is in the allowed scope and not on the deny list.
  3. A **backup** of the target exists from this session.
  4. **Validation**: PHP files pass `php -l` (SSH mode); in connector mode, PHP edits are refused unless rescue is available. The size change is reasonable.
  After the write: quick health check; if it fails → auto-restore and stop the session.
  - Accept: one unit test per gate shows the write refused when that gate alone fails.
- [x] **8.6 Mode parity**: SSH mode uses SSH for file tools. Connector mode adds the `/files/read` and `/files/write` endpoints (raw body, signed like the rest), which work **only if the admin enabled the toggle** in the plugin; otherwise the tool returns NotSupported with a hint.
  - Accept: with the toggle off, both endpoints refuse; with it on, they work and still deny `wp-config.php`.
- [ ] **8.7 AI screens** (built 2026-12-01: site → AI tab with Speed check, SEO check and Ask, plan with Approve/Decline, changes with Undo, report; Settings → AI. Waits on the check by hand in both modes): "Speed check" (audit → plan → approve → apply → before/after PageSpeed scores), "SEO check" (keep existing SEO data, fill only the gaps), and "Ask about this site" chat. Every change is listed with **Undo**.
  - Accept: checked by hand in both modes.

**Phase exit**
- [ ] In both modes, a speed session produces a plan, nothing changes before approval, an approved edit creates a backup and can be undone, and a deliberately broken edit is auto-restored.
- [ ] Tracker row updated.

## Phase 9: Later options (pick as needed)

- Premium plugin library: now task 11.2.
- Scheduled runs: built as 10.3.
- ClickUp integration: now task 11.7.
- Phone access and team sync: now tasks 11.8 and 11.9.
- Parallel runs (up to 3 sites at once) for big fleets.
- Publish the connector on wordpress.org.
- Multisite support, HTTP basic auth sites, chunked uploads for very large plugin zips.

## Phase 10: Fleet features (after Phase 8)

Ideas from the 2026-12-01 review, for someone managing 5–50 sites. Start after Phases 6–8 are done; pick the order then. Overlaps with Phase 9 are noted.

Order chosen on 2026-12-01: 10.1, 10.2, 10.5, 10.8, 10.6, 10.9, 10.3, 10.7, 10.10, 10.4.

- [x] **10.1 Bulk actions**: tick several sites in the Sites table, then Check, Update, Tag or Delete. An "Update this site" button on each site's page.
  - Accept: ticking 3 sites and choosing Check starts one check of exactly those 3; Tag adds a tag to all ticked sites; Delete asks once and removes only the ticked ones (refused for a busy site); a site page's "Update this site" opens the run form in install mode with only that site.
- [x] **10.2 Update preview and digest**: before a big run, "12 sites, 34 updates, backups on, WordPress core off"; afterwards a digest ("8 updated, 1 rolled back, 1 needs you") with links to the sites that need attention.
  - Accept: the run form shows the preview (sites, updates by kind, backups on/off, core policy) before Start, computed from the stored inventories (unit-tested); a finished update run shows a digest line with counts and links to each site that needs attention.
- [x] **10.3 Scheduled checks** from the menu bar or tray: a check every morning, a notification only when something is wrong (Phase 9's "Scheduled runs").
  - Accept: Settings has "Check all sites every day at HH:MM" (off by default); while FleetPress runs (window open or hidden to the tray), the check starts at that time if no run is active, and a notification appears only when a site fails or needs attention. The schedule logic (next time, missed-while-asleep) is unit-tested.
- [x] **10.4 Security alerts** (WPVulnerability.net, no key; off by default; matching is unit-tested on the real answer format): flag installed plugin and theme versions with known vulnerabilities, from a public vulnerability feed, and offer the fixing update.
  - Accept: after a check, each installed plugin/theme version is looked up in a public vulnerability database (cached per version for a day); vulnerable ones are flagged on the site and dashboard with the fixing version when known; the lookup sends only slugs and versions, is listed in PRIVACY.md, and can be switched off.
- [x] **10.5 Fleet-wide plugin search**: "which sites run plugin X older than version Y?", with one click to update them.
  - Accept: a Plugins page lists every plugin and theme across all sites from stored inventories, filterable by name and "older than version"; selecting the result opens the run form with those sites ticked. The search/filter is unit-tested.
- [x] **10.6 Safer rollouts** (test sites first built; the "wait N days after a release" option moved to 10.7, which brings release dates from WordPress.org): update a chosen test site first, then the rest; optionally wait N days after a release before installing it.
  - Accept: a site can be marked "test site"; with "Test site first" ticked, the run updates test sites first and stops before the others if any test site fails or rolls back (runner test); optional "only updates released at least N days ago" skips newer versions with a clear reason.
- [x] **10.7 Changelogs** (built for plugins on WordPress.org. Not built: the "wait N days after a release" run option moved here from 10.6; it needs release dates for every version, which the directory gives only for the newest): show what is new next to each waiting update.
  - Accept: next to a waiting update, "What's new" shows the changelog section for that version from WordPress.org (plugins and themes hosted there), cached; premium/unknown ones say so. Listed in PRIVACY.md.
- [x] **10.8 Expiry and staleness warnings** (domain expiry left out: it needs an outside WHOIS/RDAP service): SSL certificate and domain expiry, and "not checked in 7 days" with a one-click check of those sites.
  - Accept: each check records the site's TLS certificate expiry; sites expiring within 21 days and sites not checked for 7 days are flagged on the dashboard with a one-click check of those sites. Unit-tested thresholds.
- [x] **10.9 Client reports**: a monthly report per tag (client), built from the runs, as a file to send.
  - Accept: Reports → choose a tag and month → an HTML report file (sites, updates installed, rollbacks, health, uptime of checks) is saved to Downloads; built only from stored runs (unit-tested), no site is contacted.
- [x] **10.10 Off-site backup copy** (connector downloads are limited to 50 MB): download backups to this computer, and keep the newest N locally.
  - Accept: a backup in the Backups tab can be downloaded to this computer (both modes), stored under the data folder, listed, and the newest N per site are kept (setting); a downloaded copy can be uploaded back for a restore.

**Phase exit**
- [x] Each feature that was built has its acceptance written into its task before work starts.
- [ ] Tracker row updated.

## Phase 11: Guideline parity (after Phases 6–10 are verified)

On 2026-12-02 the app was compared with the guide it follows (ai-automation-guideline.rasel.me). These features are in the guide but not in FleetPress. The project owner asked to keep them all in the plan. Work in this order: the small tasks come first and the big ones (11.7–11.9) last. Each big one starts with plan mode and the owner's go-ahead. Every task follows the usual rules: both connection modes, or a clear "Available with SSH only / plugin only" message; en + bn text; and approval before adding any dependency outside the Tech stack.

- [ ] **11.1 "Clear caches" run**: a third run kind next to Check and Update. It only clears caches on the chosen sites (the same cache step the update run uses), with no inventory or update. The update run keeps clearing caches only when something was updated.
  - Accept: the run form offers "Clear caches"; a run over `wp-ssh` + `wp-plugin` logs the cache step per site, changes no versions, and appears in Runs history as its own kind. `RunKind::Cache` is added with a new migration, and runner step ordering is unit-tested.
- [ ] **11.2 Premium plugin library**: a local folder (Settings → "Premium plugins folder") holding `<slug>-<version>.zip` files. When an update run finds a plugin that needs a licence and the folder has a newer zip for that slug, it installs that zip through `install_plugin_zip` (both modes), with the usual backup, health check and rollback. The newest version wins, and a zip that is not newer than the installed version is skipped with a reason. The zip's top folder must equal the slug, or the zip is refused. An optional S3-compatible bucket (as in the guide) stays out of scope until team sync (11.8).
  - Accept: with `fp-breaker-2.0.zip` in the folder, a run on both test sites installs it from the library, rolls it back, and reports "from the premium library". Zip picking (version compare, slug/folder check) is unit-tested, and a run without the folder behaves as today.
- [ ] **11.3 AI conversations and session undo**:
  - Ask sessions continue: follow-up questions keep the conversation. In CLI mode this uses `--session-id` / `--resume`. If the CLI's own memory is gone, a new session is started from the stored messages. API mode sends the stored history.
  - "Undo everything from this session": one button that restores every change of a session in reverse order. It stops at the first restore that fails and says which one.
  - Accept: a second Ask question can refer to the first answer. A session with three changes can be undone in one click, and the site files match the backups (live test, both modes).
- [ ] **11.4 Extra approval for existing SEO data**: a plan step that changes SEO data the site already has (Yoast, Rank Math, AIOSEO or SEOPress fields, or `seo_meta_write` on a field that is not empty) needs a second, separate confirmation after the plan is approved ("This step changes SEO data your site already has"). Without it, gate 1 refuses the step.
  - Accept: unit test in `gates.rs`: an approved plan alone cannot overwrite a non-empty SEO field; after the extra confirmation it can. Filling an empty field needs only the plan approval.
- [ ] **11.5 More read-only AI tools**:
  - (a) Optional web search for the AI (Settings → AI, off by default): `WebSearch`/`WebFetch` in CLI mode, the server-side web search tool in API mode. Listed in PRIVACY.md.
  - (b) A read-only `site_read` tool with a **fixed list** of read actions and validated arguments: read an option, list cron events, tail the PHP error log, list users without emails, and show `wp --info` or the PHP info. The guide's `ssh_read` takes any command and filters it with regexes. That would break the rule against putting untrusted strings into remote shell commands, so it is not copied (see Decision log). In connector mode, each action is either a new signed endpoint or returns NotSupported with a hint.
  - Accept: each `site_read` action works in both modes or gives the NotSupported message. No action can take a free-form command (unit test on argument validation). With web search off, the CLI arguments and API tools include no web tools (unit test).
- [ ] **11.6 Use the computer's own SSH setup**: an option per SSH site, "Use my SSH agent". It signs with keys from the running ssh-agent (`SSH_AUTH_SOCK`, or Pageant/OpenSSH agent on Windows), so passphrase keys already loaded there work. It also offers "Import from ~/.ssh/config", which fills host, user, port and key path from a `Host` entry. FleetPress's own host-key store (trust on first use, block on change) still applies. Nothing is read from `known_hosts`, and nothing is auto-accepted.
  - Accept: against `wp-ssh`, a site connects with a key that is only in the agent. Importing a config alias fills the form. Parsing the config file is unit-tested on a fixture, including `Include` and wildcards being ignored safely. A parser crate needs approval first.
- [ ] **11.7 ClickUp task board** (needs plan mode and the owner's go-ahead):
  - Connect: paste a personal API token (stored in the keychain), choose workspaces, and add more accounts if needed.
  - Sync: assigned open tasks, every 10 minutes while the app runs. Tasks that drop off the list are marked "closed in ClickUp". The first sync does not auto-analyse old tasks.
  - Match each task to a site: exact domain in the name, list, folder, description or comments; then the domain's base name in the list name; then a one-shot AI question over the domain list only. On low confidence it suggests and never guesses.
  - A "task" AI session audits (read only), plans and stops. After approval it applies the change, and the report can be posted back as a ClickUp comment in one click.
  - The board has four columns (Assigned, Waiting for approval, Done, Ignored) and search, including pasting a ClickUp task link.
  - Notifications for: new task, ready for review, report done. Attachments are fetched by the backend, and the token never reaches the webview.
  - Accept: written before work starts (needs a ClickUp test workspace; site matching is unit-tested on fixtures).
- [ ] **11.8 Phone access** (needs plan mode, a security design and the owner's go-ahead):
  - A second screen on the phone over Tailscale (`tailscale serve`, HTTPS, a non-443 port). The local server listens on `127.0.0.1` only.
  - Each new device is approved on the computer by matching a 4-digit code. Requests expire after 5 minutes, at most 10 per 10 minutes and 3 waiting at once. Device tokens are random, only their SHA-256 hash is stored, and they are compared in constant time. Cookies are `HttpOnly; Secure; SameSite=Strict`. A linked-devices list shows who is online and has a Log out button.
  - Origin/Host checks block CSRF and DNS rebinding. Installable as a PWA, with web push for run finished, site failed and task events.
  - The phone can see runs, sites and tasks, and can start or stop runs and approve plans. Approving devices and switching phone access on or off work only on the computer.
  - Accept: written before work starts. This adds a network listener to a Tauri app, so the CSP and capability impact gets its own review.
- [ ] **11.9 Team sync** (needs plan mode and the owner's go-ahead; it changes the local-first decision of 2026-11-26):
  - An optional shared Postgres for sites, runs, logs, AI sessions and tasks. Secrets never go there.
  - Each run records who started it. Site locks become shared, so two people cannot work on the same site. Interrupted runs are released by the computer that owns them.
  - SQLite stays the default, and sync is opt-in.
  - Accept: written before work starts.

**Phase exit**
- [ ] Each task's Accept line passes, or its "Not verified" note says what is left.
- [ ] Tracker row updated.

---

## How to drive this with Claude Code

1. Open Claude Code in the repo and start each phase with a prompt like:
   - "Read CLAUDE.md and docs/PLAN.md. Start the next phase. Use plan mode first, then implement its tasks one by one, ticking each box."
   - "Continue with the next unchecked task in docs/PLAN.md."
   - "Run all checks and the integration tests for Phase 4, fix any failures, and summarize what's left."
2. Commit after every task. Start a fresh session for each phase to keep context small.
3. At the end of each phase, go through its **Phase exit** list yourself in the app (`pnpm tauri dev`) before moving on.

## Gap review (revision 2, 2026-11-30)

What the review of revision 1 found, and where it was fixed.

| # | Gap | Fix |
|---|---|---|
| 1 | No way to see progress across phases; several tasks had no acceptance line | Tracker table, task states, an Accept line on every task, a Phase exit list per phase |
| 2 | Plan file was at the repo root and there was no git repo | Task 0.0 |
| 3 | `fp-breaker` 2.0 could never appear as an available update, so rollback tests could not run | Update URI mechanism in 0.6 |
| 4 | Theme updates had no backup or rollback, against the "backup before any change" rule | Generic `backup`/`restore` in the trait, step 8, connector `/backup` and `/update/theme` |
| 5 | The runner backed up a plugin and then the connector backed it up again inside `/update/plugin` | `update_plugin(slug, backup)` passes the existing backup |
| 6 | `/plugin/install` used multipart, whose raw body PHP cannot hash, so it could not be signed | Raw body uploads only (§4.1) |
| 7 | Signed query string was ambiguous under the `?rest_route=` fallback | Rule added in §4.1 |
| 8 | Nonces in transients can be lost with an object cache, re-opening replay | Own table (§4.1) |
| 9 | Pairing admin deleted or demoted still left a working key | Capability re-check per request (§4.1) |
| 10 | Connector worked over plain http | HTTPS only, localhost excepted |
| 11 | Long updates on shared hosts get cut off; the app would guess or repeat | `operation_id` + `/operation/{id}` (4.2.11), timeout-then-recheck rule in §1.3 |
| 12 | Runner would update a site that was already broken | Step 3 rule |
| 13 | Stuck `.maintenance` file, admin-only breakage, and transient blips not handled | `clear_maintenance_mode`, `/wp-login.php` in the full check, one retry on the quick check |
| 14 | Premium plugins without a licence were reported as failures | `update_blocked_reason` |
| 15 | Sites list needed data the schema did not store (updates count, connection status, capabilities) | New `sites` columns in §1.2 |
| 16 | Phase 8 tables sat in `0001_init.sql`, which may not be edited later | Moved to `0003_ai.sql` (8.0) |
| 17 | Backups screen (6.7) and retention had no trait methods or SSH cleanup task | `list_backups`/`delete_backup`, task 3.8 |
| 18 | WP-CLI phar was downloaded without verification | SHA-512 check in 3.5 |
| 19 | Restore deleted the plugin folder before extracting | Extract-then-swap in 3.6 |
| 20 | Multisite, basic-auth sites and root SSH users were not considered | Declared out of scope and detected; root warning in 3.5 |
| 21 | No app log, no redaction, no diagnostics export | 1.7, 6.8, §1.5 |
| 22 | App database had no safety copy before migrations | 1.1 |
| 23 | Interrupted runs left no prompt to re-check the site; closing mid-run was undefined | §1.3 rules, 1.5, 5.8 |
| 24 | No per-site "never update this plugin" | 5.7 |
| 25 | Bangla font would need a remote load, which the CSP forbids | Bundled fonts (0.3, §1.5) |
| 26 | i18n keys could drift between en and bn | Parity test (0.4) |
| 27 | Removing a site left keys and files on the server | 2.5, 3.8, uninstall cleanup in 4.2.1 |
| 28 | Phase 8 depends on CLI flags and model IDs that change | Task 8.0 |
| 29 | Release had no privacy, licence or user docs | 7.7 |
| 30 | Core update rollback was implied but not possible automatically | Stated honestly in the comparison table and 5.6 |
| 31 | Found while building the dev sites: an update can exist but be blocked because it needs a newer WordPress or PHP | `update_blocked_reason` (§1.1) |
| 32 | Found while building the dev sites: `--skip-plugins` hides updates that premium plugins announce from their own code | Inventory order in 3.6 |
| 33 | Found while building the dev sites: opcache serves old code for about 2 seconds after a change | Wait before the first quick check (§1.4) |
| 34 | Found in Phase 3: WP-CLI JSON is loose about types (`"update": false` on must-use plugins) | Tolerant parsing in `transport/ssh/inventory.rs`; the connector's JSON (Phase 4) should be strict on the PHP side |
| 35 | Found in Phase 3: newer OpenSSH servers penalise an address after failed logins (`PerSourcePenalties`), which looks like a dropped connection | Hint on `ssh_disconnected`; the wizard never retries a failed login by itself |
| 36 | Run log messages are written in English by the backend, so a Bangla user would read English logs | Decide in 5.3: store a message key and its values with each log line and translate when shown, keeping the English text as a fallback |
| 37 | Tauri's default dev port 1420 clashes with other Tauri projects on the same machine | FleetPress uses 1431 |
| 38 | Found in Phase 4: WordPress deactivates an active plugin before updating it, so an in-request health check passes on a broken update | Reactivate before the check (4.2.4) |
| 39 | Found in Phase 4: updates WordPress holds back for requirements are under `no_update`, not `response` | `offer_for()` in the plugin's updater |
| 40 | The trait's `update_core(policy)` could run without a database backup | It now takes the backup, like plugin and theme updates (§1.1) |
| 41 | While WordPress shows its maintenance page, no plugin code runs, so plugin mode cannot clear a stuck `.maintenance` | `NotSupported` in plugin mode; the runner (5.2) must wait the ten minutes out |
| 42 | Found in Phase 5: WordPress forgets its list of available updates after every upgrade, so the connector's second update in one run answered "already at the latest version" | The connector refreshes the offer before each upgrade (`refresh_offer`) |
| 43 | Found in Phase 5: a keychain read can wait forever on a macOS permission dialog, and the run waits with it | Only seen with rebuilt, unsigned dev binaries; check again with the signed build in Phase 7 |
| 44 | Found in Phase 6: in `tauri dev` on macOS, notifications are sent as Terminal, so they cannot be checked there | Check them in a bundled build (6.5, and again in Phase 7) |
| 45 | Found in Phase 6: an "Install updates" choice remembered from an earlier session preselected itself | The Runs page always starts on "Check only" (Decision log 2026-12-01) |

## Decision log

| Date | Decision | Why |
|---|---|---|
| 2026-11-26 | Name: FleetPress. Tauri 2 desktop app. | Cross-platform, small installers |
| 2026-11-26 | Local SQLite + OS keychain instead of shared Postgres | Zero setup for beginners; team sync is a later option |
| 2026-11-26 | Two equal connection modes per site: SSH + WP-CLI or Connector plugin; the user chooses | Not every host has SSH; SSH is more powerful |
| 2026-11-26 | Connector auth: Ed25519 signed requests + one-time pairing code | No shared secret travels after pairing; replay-safe |
| 2026-11-26 | AI: Claude Code CLI (user's own plan, personal use) or the user's own API key; nothing embedded | Follows Anthropic's rules for third-party apps |
| 2026-11-26 | UI: English first, Bangla included via i18n | Target users in Bangladesh and beyond |
| 2026-11-30 | Plan revision 2: gaps in the table above fixed; tracker and per-task acceptance added | Plan review before Phase 0 |
| 2026-11-30 | Trait uses generic `backup(target)` / `restore(backup)`; updates take the backup as an argument | Themes need the same safety as plugins; no double backups in connector mode |
| 2026-11-30 | Connector sends files as a raw body, never multipart | PHP cannot read a multipart raw body, so it could not be signed |
| 2026-11-30 | sqlx without compile-time query macros | Builds and CI need no database |
| 2026-11-30 | One active run at a time in v1; multisite and basic-auth sites out of scope | Keeps locking and recovery simple; parallel runs are a Phase 9 option |
| 2026-11-30 | AI tables move to their own migration, now `0003_ai.sql` (`0002` is the run log change from Phase 5) | Merged migrations are never edited |
| 2026-11-30 | Added `tracing-subscriber` and `tracing-appender` (companions of `tracing`) for the log file | `tracing` alone cannot write anywhere |
| 2026-11-30 | Timestamps are fixed-width UTC text; JSON columns are typed as generic JSON until Phases 3–5 define their shapes | Text timestamps sort correctly and stay readable in the database |
| 2026-11-30 | Connector sites must use `https://` from the moment they are added (this computer excepted) | The rule from §4.1, enforced early so a site cannot be saved in a state that can never connect |
| 2026-11-30 | Added `reqwest` features `rustls`, `http2`, `charset`, `gzip`, `system-proxy`; added shadcn input, label, textarea, badge, tabs, dialog and alert-dialog | Needed for the site check and the Phase 2 screens; all within the listed stack |
| 2026-11-30 | Added `russh`, `async-trait`, `shell-escape`, `sha2`, `base64`, `rand` (for key generation) | The SSH stack from the tech list; `rand` is what `russh` itself uses to create keys |
| 2026-11-30 | Dev server port is 1431, not Tauri's default 1420 | Another Tauri project on this machine uses 1420 |
| 2026-11-30 | Trust-on-first-use is a separate wizard step that scans the server before any login | The user sees the fingerprint before a key or password is ever sent |
| 2026-11-30 | Added `ed25519-dalek` and `tauri-plugin-opener`; `time` gained the `parsing` feature | Signing; opening wp-admin and showing the saved plugin file (used from Rust only, the webview has no permission for it); reading the HTTP `Date` header |
| 2026-11-30 | The plugin zip is built by a dependency-free Node script and bundled as an app resource; "download" means saving it to the Downloads folder | No zip dependency in Rust or PHP tooling, and no file-dialog plugin |
| 2026-11-30 | Rescue requests are a signed POST to `/?fleetpress_rescue=1`, with the route `/fleetpress/v1/rescue` in the signature | Works before normal plugins load, with the same replay protection as the REST API |
| 2026-11-30 | Q3: the connector gets its own PHP database export (task 4.2.13); a core update never runs without a database backup | Keeps the "backup before every change" rule in both modes |
| 2026-11-30 | Q4: translation updates back up `wp-content/languages` first | No exceptions to the backup rule; the folder is small |
| 2026-11-30 | Q6: bundle Noto Sans Bengali (`@fontsource-variable/noto-sans-bengali`) | Bangla looks the same on every OS, including Linux without a Bangla font |
| 2026-11-30 | Run log lines are stored with a message key and its values (`0002_run_log_keys.sql`), plus the English text as a fallback | Logs are shown in the user's language, and old logs follow a language change |
| 2026-11-30 | A failed core update gets guided recovery steps, not a one-click rollback, in both modes | Putting WordPress's files and database back automatically on a site that is down is too risky to do blind; the steps name the exact commands and the backup |
| 2026-11-30 | Recovery actions (roll back, switch a plugin off) are refused while a run is active | One thing changes a site at a time |
| 2026-11-30 | Development builds read `FLEETPRESS_DATA_DIR`, and with `FLEETPRESS_DEV_SEED` connect the docker sites at startup (`dev_seed.rs`, not compiled into release builds) | Screens can be tried by hand against the test sites without touching real data |
| 2026-12-01 | Added `tauri-plugin-notification` (6.5), used from Rust only | The user approved finishing Phase 6, which needs it; no webview permission is granted |
| 2026-12-01 | The hard-coded-text lint rule lives in the repo (`eslint-rules/`) instead of an ESLint plugin package | No new dependency; the rule is 60 lines and tested |
| 2026-12-01 | The Runs page always starts on "Check only"; only the extra update options are remembered | On 2026-11-30 a remembered "Install updates" carried over from a test session and an update was started on a live site without the user meaning to |
| 2026-12-01 | First-run setup is offered only when setup was never finished or skipped and there are no sites | People who already added sites never see it |
| 2026-12-01 | Help topics group the error codes (11 topics); a test requires every code to belong to one | Sixty-plus single-error pages would repeat each other; the error's own message and hint are listed inside its topic |
| 2026-12-01 | Status badges do not animate their colour | In a window in the background the colour transition froze half-way, so a failed run showed a black badge |
| 2026-12-01 | UI accent colour is blue (chosen by the user); success, warning and danger have their own theme tokens | One accent for actions; red, amber and green stay reserved for site health |
| 2026-12-01 | A site shows one state, most urgent first: broken, interrupted, not loading, can't connect, needs a look, not connected, not checked, healthy (`siteState`) | The site list, dashboard and sidebar count all ask the same function, so they never disagree; sites that need a look sort first |
| 2026-12-01 | The sidebar keeps the existing "FleetPress" wordmark; no new logo mark | The user asked to keep the existing logo |
| 2026-12-01 | Users can switch off backups before plugin, theme and translation updates (Settings → "Backups before updates", on by default, confirmed when switched off). WordPress core keeps its database backup. Connector sites only skip when they report `update_without_backup` (new plugin versions); older ones keep backing up. Without a backup, a breaking plugin is switched off; a breaking theme leaves the site flagged for recovery | Asked by the project owner because runs were too slow. This relaxes the "backup before every change" rule in CLAUDE.md for these three kinds of update only, recorded there |
| 2026-12-01 | UI restyled after serverias.com, which the user likes: IBM Plex Sans + IBM Plex Mono (replacing Geist; mono for addresses, versions, numbers, logs), a soft charcoal dark theme, compact page headers with actions on the right, joined stat strips, a "Quick actions" grid on the site page, panels with title rows, grouped sidebar with an open-site block | Asked by the user; the font packages were approved in the same conversation |
| 2026-12-01 | Review fixes (7.0): every manual change to a site takes the same site lock as a run (refused with `site_busy` while busy); "Install updates" buttons open the run form in install mode with sites ticked, while a plain visit to Runs still starts on "Check only"; a site left failing is reported Failed even if Stop was pressed; WordPress that was already current is "skipped: already up to date"; numbers in sentences use the language's digits (no grouping, so ports read as typed) | Found by the review; the "Install updates" preset keeps decision 45 (nothing installs without the user pressing Start) |
| 2026-12-01 | App identifier will be `com.devzakaria.fleetpress` (the owner gave fleetpress.devzakaria.com; identifiers are reverse-DNS), with a one-time copy of data from `me.rasel.fleetpress` on first start. Installers for macOS, Windows and Linux. Licence GPL-3.0-or-later for the app; the connector stays GPL-2.0-or-later (WordPress.org) | Answers from the project owner for Phase 7 |
| 2026-12-01 | App icon: the original yellow-and-teal mark is kept (the owner preferred it to a new "F" icon, which was tried and removed the same day). On first start under the new identifier the old folder's database (with its -wal/-shm) is copied across through a staging folder; the old folder is left untouched. Language and theme are stored in the database, so they come along; the webview's own storage does not | Owner's choice. Swap in other artwork with `pnpm tauri icon <1024px png>` |
| 2026-12-01 | The wp-plugin test site no longer mounts the connector from the repo: it is mounted read-only at `/connector-src` and copied in by `dev/sync-connector.sh` (setup and each live-test run). Connector bumped to 0.2.0; the app reads the bundled version at build time and offers "Update the connector" on outdated sites, sending the bundled zip over the connector itself | A connector update replaces the plugin folder; with the old writable mount that would have deleted the plugin's source in the repo |
| 2026-12-01 | Self-update uses `tauri-plugin-updater` (named in 7.4), from Rust only. The update address (`github.com/<repo>/releases/latest/download/latest.json`) and public key are compile-time values set by CI (`FLEETPRESS_UPDATE_URL`, repo variable `TAURI_UPDATER_PUBKEY`); builds without them say they cannot update themselves. `requireSignedVersion` is on, downgrades are off. Installing is refused while a run is active | There is no GitHub remote yet, and a key in the repo would tie every fork to one publisher; this keeps local builds working and the private key in CI only |

| 2026-12-01 | **8.0 checked** against Claude Code 2.1.332 on this machine: `-p`, `--output-format stream-json`, `--verbose`, `--mcp-config`, `--allowedTools`, `--permission-mode dontAsk` all exist as planned. Added to the plan: `--strict-mcp-config` (only FleetPress's MCP server), `--no-session-persistence`, `--restricted` (no built-in tools that run code) and `--tools ""` (no built-in tools at all; only FleetPress's). The stream is `system/init`, `assistant` (content blocks), `user` (tool results), `rate_limit_event`, `result`; one real no-tool run is the parser's test fixture. API mode: raw HTTP with reqwest (no official Rust SDK), `anthropic-version: 2026-10-21`, default model `claude-opus-5-5` with adaptive thinking (always on) and explicit effort, no `temperature`; server-side refusal fallbacks on by default (`server-side-fallback-2026-07-01`, `fallbacks: "default"`). Forced `tool_choice` is not available on this model, so the plan step uses `auto` plus a strict `propose_plan` tool. AI file backups are `backups` rows of kind `file` whose content the app keeps (`location` = `app:…`), so an edit that takes the site down can still be undone | Phase 8.0 asks for this check before building |
| 2026-12-01 | AI sessions run in two phases: an audit (read tools + `propose_plan`) and, only after the user's Approve click (stored in `ai_sessions.plan_approved_at`), an apply phase with the write tools, holding the same site lock as an update run. Approval is read only from the database; tool output is wrapped as site content. A change that makes the home page fail is put back at once and stops the session; on connector sites the put-back goes through the rescue helper's new `write_file` action when the site is down. 8.1's API-mode round trip is unit-tested on request/response shapes (no key on this machine); the CLI mode was run for real (Ask session, `site_info` through the sidecar) | 8.1–8.5 built; the live safety test plays the model so it does not depend on model answers |
| 2026-12-02 | Phase 11 added: the guide's features that FleetPress lacks (cache-only run, premium library, AI resume and session undo, extra SEO approval, read-only AI tools, ssh-agent and ~/.ssh/config, ClickUp, phone access, team sync). Three deliberate differences from the guide: the AI read tool is a fixed list of actions, not a filtered free-form shell command; FleetPress keeps its own trust-on-first-use host-key store instead of `StrictHostKeyChecking=accept-new`; team sync is opt-in on top of local SQLite | Asked by the project owner after the comparison. The differences keep the Security rules in CLAUDE.md intact |

## Open questions

| # | Question | Needed before | Recommendation |
|---|---|---|---|
| Q1 | Final bundle identifier (`me.rasel.fleetpress` is a placeholder). | 7.1 | **Answered 2026-12-01:** `com.devzakaria.fleetpress`, with a one-time data copy (see Decision log). |
| Q2 | Windows and Linux in v1.0, or macOS first? | Phase 7 | Keep CI on all three from Phase 0 (cheap), decide installers at Phase 7. |
| Q5 | Licence for the desktop app (the connector must be GPL-2.0-or-later to be published on wordpress.org). | 7.7 | Decide at Phase 7. |

## Risks to watch

| Risk | Where it bites | Mitigation |
|---|---|---|
| Shared hosts cut long PHP requests | Connector updates | Operation tracking (4.2.11), one plugin per request |
| Security plugins or WAFs block the REST API or custom headers | Connector pairing | `?rest_route=` fallback, specific error hint, help entry |
| Loopback requests disabled on the host | Connector auto-rollback | Detect up front, rely on the app-side check + rescue |
| Unsigned dev builds prompt for keychain access after each rebuild (macOS) | Phases 1–6 development | Mock secrets backend in tests; expect prompts in dev |
| `russh` and `rmcp` APIs move quickly | Phases 3 and 8 | Read current docs at the start of the phase, pin versions |
| WordPress images and plugin versions in `dev/` drift | Integration tests | Pin image tags and the "old" plugin versions in `setup.sh` |
