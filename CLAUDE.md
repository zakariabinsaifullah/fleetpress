# CLAUDE.md — FleetPress

FleetPress is a beginner-friendly, local-first **desktop app (Tauri 2)** for keeping many WordPress
sites updated and healthy from one computer. Each site connects in ONE of two ways, chosen by the user:

1. **SSH + WP-CLI** — the app connects over SSH and runs `wp` commands. Most powerful; can rescue a broken site.
2. **FleetPress Connector plugin** — a small WordPress plugin exposes a signed REST API. Works on any hosting, even without SSH.

Both modes are first-class. The update runner, health checks, logs and UI must work identically
for both. Never build a feature for one mode without either building it for the other or showing
a clear "Available with SSH only" / "Available with plugin only" message.

The full execution plan lives in **`docs/PLAN.md`**. Read it before starting any task.

---

## Working agreement (how to work in this repo)

- Work **one phase at a time**, in the order in `docs/PLAN.md`. Do not start a later phase early.
- At the start of a session: read `docs/PLAN.md`, find the first unchecked task, and say which task you are doing.
- After finishing a task: tick its checkbox in `docs/PLAN.md`, run the checks below, and commit.
- A task is done only when its **acceptance criteria** pass. If you can't verify something, say so plainly.
- Use plan mode for anything touching more than ~3 files. Propose, then implement.
- Ask before adding a dependency that is not listed in the Tech stack section below.
- Never weaken a rule in the Security section to make something work. Stop and ask instead.
- Record any decision that changes the plan in `docs/PLAN.md` → "Decision log".
- Commit style: Conventional Commits (`feat(runner): ...`, `fix(ssh): ...`). One logical change per commit.

## Commands

```bash
pnpm install                 # frontend deps
pnpm tauri dev               # run the app in dev mode
pnpm tauri build             # build installers
pnpm lint && pnpm typecheck  # frontend checks (eslint + tsc --noEmit)
pnpm test                    # vitest (frontend logic)
cargo fmt --all && cargo clippy --workspace -- -D warnings
cargo test --workspace                     # unit tests
cargo test --workspace -- --ignored        # integration tests (need dev/ docker sites running)
docker compose -f dev/docker-compose.yml up -d   # local test WordPress sites
./dev/setup.sh               # install WP + outdated plugins on the test sites
php -l connector-plugin/fleetpress-connector/**/*.php   # PHP syntax check (or composer lint)
```

Run `cargo clippy`, `cargo test`, `pnpm lint`, `pnpm typecheck` before every commit.

## Tech stack (use current stable versions)

- **Shell:** Tauri 2 (Rust backend + webview frontend). Targets: macOS, Windows, Linux.
- **Frontend:** React + TypeScript + Vite, Tailwind CSS, shadcn/ui, TanStack Query, react-router (memory/hash router), i18next (English + Bangla), lucide-react icons. Fonts are bundled (never loaded from the internet): IBM Plex Sans for text, IBM Plex Mono for technical values (`@fontsource/ibm-plex-sans`, `@fontsource/ibm-plex-mono`), Noto Sans Bengali for Bangla.
- **Backend (Rust):** tokio, serde, thiserror, anyhow (only at the top level), tracing,
  sqlx (sqlite, runtime-tokio, migrate), russh (SSH client + Ed25519 key generation),
  reqwest (rustls), keyring (OS keychain; enable the apple/windows/secret-service features),
  ed25519-dalek + sha2 + base64 (connector request signing), uuid, time/chrono, shell-escape.
- **Self-update (Phase 7.4):** `tauri-plugin-updater`, used from Rust only; the release address and public key are set at build time by CI.
- **MCP sidecar (Phase 8):** separate crate `crates/fleetpress-mcp` using `rmcp` (official Rust MCP SDK), bundled via Tauri `externalBin`.
- **Connector plugin:** PHP 7.4+, WordPress 6.3+, no Composer runtime deps. Uses WP's bundled sodium (`sodium_crypto_sign_verify_detached`).
- **Storage:** local SQLite file in the app data dir. No server, no cloud database.

## Repo layout

```
fleetpress/
├── CLAUDE.md
├── docs/PLAN.md                  # execution plan + decision log (source of truth)
├── src/                          # React frontend
│   ├── app/                      # routes/screens
│   ├── components/               # shared UI (shadcn in components/ui)
│   ├── features/<area>/          # sites, runs, wizard, settings, ai
│   ├── lib/api.ts                # ONLY place that calls invoke()/listen()
│   └── i18n/{en,bn}.json
├── src-tauri/
│   ├── src/
│   │   ├── lib.rs                # Tauri builder, state, command registration
│   │   ├── commands/             # thin #[tauri::command] wrappers, no logic
│   │   ├── db/                   # pool, repositories (one file per table group)
│   │   ├── secrets.rs            # keyring wrapper
│   │   ├── transport/            # SiteConnection trait + ssh/ + connector/
│   │   ├── runner/               # update runner, steps, locking, cancellation
│   │   ├── health/               # HTTP health checks + comparison
│   │   ├── ai/                   # Phase 8
│   │   └── error.rs              # AppError (serializable to the frontend)
│   ├── migrations/               # sqlx migrations, numbered, never edited after merge
│   └── capabilities/             # Tauri permission files (keep minimal)
├── crates/fleetpress-mcp/        # Phase 8 MCP bridge sidecar
├── connector-plugin/fleetpress-connector/   # the WordPress plugin (PHP)
└── dev/                          # docker-compose test sites, setup scripts, fixtures
```

## Architecture rules

- **Transport abstraction is the core idea.** `transport::SiteConnection` is an async trait with
  `SshConnection` and `ConnectorConnection` implementations. The runner, health checks and UI
  only talk to the trait. Mode-specific code stays in `transport/ssh/` or `transport/connector/`.
- Each method on the trait returns typed results (`Inventory`, `UpdateResult`, `BackupRef`…), never raw strings.
  Unsupported operations return `AppError::NotSupported { mode, feature }` so the UI can explain it.
- `commands/` are thin: validate input → call a service → map the error. No SQL or SSH in commands.
- All frontend ↔ backend calls go through `src/lib/api.ts`. Rust structs use `#[serde(rename_all = "camelCase")]`;
  mirror the types in `api.ts`.
- Live progress uses Tauri events (`run:log`, `run:site-status`, `run:finished`). Every log line is ALSO written to SQLite.
- The runner processes sites **one at a time** by default. Cancellation is cooperative: check the token
  between steps and between plugins. Never kill an update mid-way.
- Site locking uses an atomic `UPDATE ... WHERE locked_by_run_id IS NULL` and checks `rows_affected`.
- On app start, mark runs left in `running` as `interrupted` and release their locks.
- Log messages are written for beginners: a plain-language `message` plus an optional `detail` (raw command output) shown under "Show technical details".

## Security rules (non-negotiable)

- **Secrets only in the OS keychain** (`secrets.rs`): SSH private keys, connector signing keys, API keys,
  PageSpeed key. SQLite stores only a keychain reference. Never log secrets, never send them to the frontend.
- **Never interpolate untrusted strings into remote shell commands.** Validate slugs with `^[a-z0-9._-]+$` and reject a leading `-` (WP-CLI would read it as an option),
  validate paths, and shell-escape every argument (`shell-escape`). Build commands through one helper.
- **SSH host keys:** trust on first use. Show the fingerprint, store it, and **block** on mismatch with a clear warning. Never auto-accept a changed key.
- **SSH passwords** (used once to install the key) are kept in memory only and never stored.
- **Connector requests are signed** (Ed25519, see `docs/PLAN.md` §4). The plugin rejects anything with a bad signature, a timestamp skew over 300s, or a reused nonce. Pairing codes are single-use, expire in 10 minutes, and are rate-limited.
- The connector never exposes `wp-config.php`, never runs arbitrary PHP, and file read/write endpoints are **off by default** (admin opt-in).
- Tauri: strict CSP, no remote content loaded in the webview, minimal capabilities, validate every command argument in Rust.
- Before any change to a site (update, file edit), take a backup and record it in `backups`. Rollback must be possible.
  One exception, decided by the project owner on 2026-12-01: Settings → "Backups before updates" lets the user skip backups for plugin, theme and translation updates (on by default; switching it off is confirmed and explained). WordPress core updates always get a database backup, file edits always get a backup, and the connector only accepts an update without a backup when the request says `no_backup: true` explicitly.
- AI may never change a site without an approved plan + a backup (Phase 8 "four gates").
- Never commit real site credentials, keys, or `.env` files. Test fixtures use the `dev/` docker sites only.

## AI (Phase 8) — two provider modes

- **Claude Code CLI mode (default for personal use):** spawn the user's installed `claude` binary with
  `-p --output-format stream-json --verbose --mcp-config <file> --allowedTools <list>`. Remove
  `ANTHROPIC_API_KEY` from the child env so it uses the user's own plan. Resolve the binary path
  explicitly (GUI apps don't inherit the shell PATH): try `$SHELL -lc 'command -v claude'`, then common install paths.
- **API key mode:** call the Anthropic Messages API with tool use, using a key the user pasted (stored in the keychain).
- Never embed any key or account login in the app. FleetPress never offers its own "Sign in with Claude".

## Testing

- Unit-test pure logic: command building/escaping, signature canonical string, health comparison, runner step ordering.
- Integration tests (`#[ignore]`) run against the docker sites in `dev/`: `wp-ssh` (SSH on port 2222, http://localhost:8081)
  and `wp-plugin` (connector mounted, http://localhost:8082).
- `dev/fixtures/fp-breaker` has a v1.0 that works and a v2.0 that causes a fatal error. Use it to prove that rollback works in BOTH modes.
- UI changes: run `pnpm tauri dev` and check the screen yourself before calling it done.

## Style

- Rust: no `unwrap()`/`expect()` outside tests and startup. Use `AppError` with `thiserror`. Keep functions small.
- TypeScript: strict mode, no `any`. Components in PascalCase files. User-facing text always via i18n keys.
- PHP: WordPress coding standards, prefix everything `fleetpress_` / `FleetPress_`, escape output, sanitize input, capability checks everywhere.
- UI copy: short, friendly, no jargon on the main path. Explain jargon in tooltips ("WP-CLI is a tool that lets FleetPress update WordPress over SSH").
