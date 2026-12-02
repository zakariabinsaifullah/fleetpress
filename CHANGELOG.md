# Changelog

## 0.1.0 — first release

FleetPress keeps many WordPress sites updated and healthy from one computer, over SSH +
WP-CLI or through the FleetPress Connector plugin (0.2.0, bundled).

- **Sites:** add sites one by one, from a CSV file, or from another computer's export;
  connect over SSH (with server identity checks) or with the Connector plugin.
- **Checks and updates:** health and waiting updates for every site; updates one site and
  one item at a time, with a backup first, a check after each change, and automatic
  rollback when an update breaks a site. Test sites first, a preview before and a digest
  after each run, a daily check from the tray.
- **Backups:** list, restore and remove backups per site; keep copies on this computer.
- **Fleet:** bulk actions, fleet-wide plugin search, changelogs for waiting updates,
  certificate expiry and "not checked lately" warnings, optional security alerts, monthly
  client reports.
- **AI with Claude (optional):** Speed check, SEO check and questions about a site, using
  your own Claude Code plan or an API key. Nothing changes before you approve the plan;
  every change is backed up, checked and can be undone.
- English and Bangla.

These builds are not code-signed yet: see [docs/UNSIGNED-BUILDS.md](docs/UNSIGNED-BUILDS.md)
for the one extra step to open them the first time.
