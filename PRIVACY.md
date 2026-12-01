# Privacy

**FleetPress collects nothing.** There is no telemetry, no analytics, no crash reporting,
no account and no FleetPress server. Nothing about you or your sites is sent to the people
who make FleetPress.

## What stays on your computer

- **Your sites, settings, run history and logs** are in a database file in the app's data
  folder (for example `~/Library/Application Support/com.devzakaria.fleetpress` on macOS).
- **Secrets** are in your system's password storage (macOS Keychain, Windows Credential
  Manager, or the Secret Service on Linux): SSH private keys, the keys that sign requests
  to the Connector plugin, and the PageSpeed key if you add one. The database only holds a
  reference to them. They are never written to logs or shown in the app's screens.
- **SSH passwords** are used once to install FleetPress's key on a server, kept in memory
  only, and never saved.
- **The app's log file** has passwords, keys and codes removed before anything is written.
  "Export diagnostics" writes a copy to your Downloads folder; it goes nowhere unless you
  send it to someone yourself.
- **"Export" in Settings** writes your sites and settings to a file, without any keys or
  passwords.

## What FleetPress connects to, and why

| Where | When | What is sent |
|---|---|---|
| **Your own sites**, over SSH or HTTPS | When you check, update, back up, restore or connect a site | The commands and requests needed for that job. Requests to the Connector plugin are signed with a key only your computer holds. |
| **Your site's pages** (HTTP) | Health checks | Ordinary page requests, like a visitor's |
| **GitHub** (`github.com`), from your *server* | Only when you ask FleetPress to install WP-CLI on a server | The server downloads WP-CLI from its official releases and checks it before using it |
| **GitHub Releases** | When FleetPress checks for a new version of itself | A request for the release notes file; no information about you or your sites |

Your WordPress sites themselves contact wordpress.org (and the makers of any premium
plugins) to learn about updates, as they always do. FleetPress asks them to do that when it
checks; it does not add anything to those requests.

## The Connector plugin

The plugin talks only to the FleetPress apps you paired with it. It has no tracking or
adverts, sends nothing to FleetPress, never shows `wp-config.php`, never runs code sent to
it, and keeps its file access switched off unless an administrator turns it on.

## AI features

FleetPress has no AI features yet. When they arrive they will be off until you turn them
on, and this page will say exactly what is sent and where.

## Questions

Open an issue on the project's GitHub page.
