# Contributing to FleetPress

Thank you for helping. FleetPress is in **public beta**: it works and it is careful, and
the fastest way to make it great is feedback and fixes from the people who use it.

## Ways to help

- **Try it and report what you find.** Use a staging or low-risk site first. Open a
  [bug report](https://github.com/zakariabinsaifullah/fleetpress/issues/new?template=bug_report.md)
  with the steps, what you expected and what happened. Attach the file from
  *Settings → Help from support → Export diagnostics* (passwords and keys are removed).
- **Suggest ideas.** Open an
  [idea](https://github.com/zakariabinsaifullah/fleetpress/issues/new?template=idea.md).
  Say what you were trying to do, not only the feature you want.
- **Fix something.** Issues labelled `good first issue` are a gentle start.
- **Translate.** See [Translations](#translations) below.
- **Improve the docs or the website** (`docs/`, `website/`).

## Getting started

Requirements: Node 22 with pnpm, the Rust toolchain in `rust-toolchain.toml`, PHP 7.4+, and
Docker for the local test WordPress sites.

```bash
pnpm install
pnpm tauri dev                     # run the app
pnpm check                         # format, lint, types, unit tests (web, PHP, Rust)
docker compose -f dev/docker-compose.yml up -d && ./dev/setup.sh
cargo test --workspace -- --ignored   # live tests against the test sites
```

Read [`CLAUDE.md`](CLAUDE.md) before your first change: it describes the architecture and
the **security rules** every change must keep (secrets only in the keychain, no untrusted
text in shell commands, backups before every change, and so on). The plan and every
decision so far are in [`docs/PLAN.md`](docs/PLAN.md).

## Pull requests

- One logical change per pull request, with tests for logic you add.
- Both connection modes are first-class: a feature works over SSH **and** with the
  Connector plugin, or says clearly where it is not available.
- All user-facing text goes through `src/i18n/en.json` and `bn.json` (a lint rule checks).
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/):
  `feat(runner): …`, `fix(ssh): …`, `docs: …`.
- CI must be green on macOS, Windows and Linux.

## Translations

Every screen reads its text from one file per language in `src/i18n/`. To add a language,
copy `en.json`, translate the values (keep the keys and the `{{placeholders}}`), add the
language to `src/i18n/index.ts`, and open a pull request. A test checks that no key is
missing.

## Security issues

Please do not open a public issue for a security problem. Use GitHub's
[private vulnerability reporting](https://github.com/zakariabinsaifullah/fleetpress/security/advisories/new)
instead.

## Licence

By contributing you agree that your contribution is licensed under the
[GPL-3.0-or-later](LICENSE) (the Connector plugin under GPL-2.0-or-later).
