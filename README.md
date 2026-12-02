# FleetPress

[![Build](https://github.com/zakariabinsaifullah/fleetpress/actions/workflows/build.yml/badge.svg)](https://github.com/zakariabinsaifullah/fleetpress/actions/workflows/build.yml)

Keep many WordPress sites updated and healthy from one computer.

> **Public beta.** FleetPress works and is careful, but it is new: try it on a staging or
> low-risk site first, and [tell us what you find](https://github.com/zakariabinsaifullah/fleetpress/issues/new/choose).
> Website and guide: **https://fleetpress.devzakaria.com**

FleetPress is a free desktop app for macOS, Windows and Linux. Add your sites once, then
check them all with one click, see what is waiting, and install updates safely: FleetPress
backs up before each change, checks that the site still loads afterwards, and puts the old
version back if an update breaks it.

Everything stays on your computer. There is no account, no server and no tracking.

## Two ways to connect a site

| | SSH + WP-CLI | FleetPress Connector plugin |
|---|---|---|
| Needs | SSH access to the server | Only WordPress admin access |
| Works on | VPS and most hosting with SSH | Any hosting, including shared hosting without SSH |
| Rescue a site that shows an error | Yes | Yes, through the rescue helper the plugin installs |

You choose per site and can switch later. Updates, health checks, backups and history work
the same way for both.

## What it does

- Checks every site: WordPress, PHP, plugin, theme and translation updates, and whether each site loads.
- Installs updates one site and one item at a time, with a backup first and a check after each.
- Rolls back a plugin or theme update that stops the site loading; guides you through recovery for WordPress itself.
- Keeps a history of every run with plain-language logs, and "Show technical details" for the rest.
- Lists and restores backups per site; "never update" lists per site.
- English and Bangla.

## Download

Get the installer for your system from the [Releases page](https://github.com/zakariabinsaifullah/fleetpress/releases). The builds are not code-signed
yet, so your computer asks once before opening the app: see
[docs/UNSIGNED-BUILDS.md](docs/UNSIGNED-BUILDS.md).

## Documentation

- [Website and online guide](https://fleetpress.devzakaria.com)
- [User guide](docs/USER-GUIDE.md)
- [Privacy](PRIVACY.md)
- [Opening an unsigned build](docs/UNSIGNED-BUILDS.md)
- [Releasing](docs/RELEASING.md)
- [Project plan and decisions](docs/PLAN.md)

## Development

Requirements: Node 22 with pnpm, the Rust toolchain in `rust-toolchain.toml`, PHP 7.4+
(for the plugin's checks) and Docker (for the local test sites).

```bash
pnpm install                  # frontend dependencies
pnpm tauri dev                # run the app
pnpm check                    # format, lint, typecheck, unit tests (web, PHP, Rust)
docker compose -f dev/docker-compose.yml up -d && ./dev/setup.sh   # test WordPress sites
cargo test --workspace -- --ignored   # live tests against those sites
pnpm tauri build              # installers for this computer
```

`CLAUDE.md` describes the architecture and the security rules every change must keep.

## Contributing

Bug reports, ideas, translations and pull requests are all welcome: see
[CONTRIBUTING.md](CONTRIBUTING.md). Good first issues are labelled `good first issue`.
Security problems: please report them privately through
[GitHub's security advisories](https://github.com/zakariabinsaifullah/fleetpress/security/advisories/new).

## Licence

The desktop app is free software under the **GNU General Public License v3.0 or later**
([LICENSE](LICENSE)). The FleetPress Connector plugin is under the **GNU GPL v2.0 or later**,
like WordPress ([its LICENSE](connector-plugin/fleetpress-connector/LICENSE)). Libraries
and fonts used by FleetPress are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
