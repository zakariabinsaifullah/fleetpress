# FleetPress user guide

FleetPress keeps your WordPress sites updated from your computer. This guide walks through
the first site, the first check, and installing updates safely. The **Help** page inside the
app explains every message you might see.

## 1. Add a site

1. Open **Sites → Add site**.
2. Give it a name you will recognise and type its address, for example `https://example.com`.
   **Check address** confirms the site answers and looks like WordPress.
3. Choose how FleetPress connects to it:
   - **SSH** if you have SSH access (a VPS, or hosting that offers SSH). Most powerful:
     it can even fix a site that shows an error.
   - **Connector plugin** if you only have the WordPress admin. Works on any hosting.

You can add many sites at once with **Import sites from a file** (a CSV), or bring all your sites from another
computer with **Settings → Move to another computer**.

## 2a. Connect over SSH

The wizard has five steps: **Server → Trust → Key → WordPress → Done**.

1. **Server:** the SSH host, port and username from your hosting panel. Choose your host
   in the list to see where it shows these.
2. **Trust:** FleetPress shows the server's fingerprint, its identity. Trust it the first
   time. If it ever changes, FleetPress stops and warns you, because someone may be
   pretending to be your server.
3. **Key:** FleetPress made a key for this site. Either add it in your hosting panel (copy
   it with one click), or type your SSH password once and FleetPress installs the key
   itself. The password is not saved.
4. **WordPress:** FleetPress finds the WordPress folder and checks WP-CLI, the tool it uses
   to update WordPress over SSH. If WP-CLI is missing, it can install it for this site.
5. **Done:** you see the WordPress and PHP versions and what is waiting.

## 2b. Connect with the Connector plugin

The wizard has three steps: **Plugin → Code → Done**.

1. **Plugin:** click **Save the plugin to Downloads**, then upload it in WordPress under
   **Plugins → Add New → Upload Plugin**, and activate it.
2. **Code:** in WordPress open **Tools → FleetPress**, click **Connect a FleetPress app**,
   and type the code into FleetPress. A code works once and for ten minutes.
3. **Done:** FleetPress tests the connection. If the test fails after the code was
   accepted, fix the problem it shows and press **Test again**: you do not need a new code.

Your site must use `https://` for this mode.

## 3. Check your sites

On the **Dashboard**, click **Check all sites**. A check only looks: it reads each site's
health and which updates are waiting, and changes nothing. You can watch it live; each site
gets a plain-language log, with **Show technical details** for the raw output.

## 4. Install updates

Click **Install updates** on the Dashboard or on a site's page. The **Runs** page opens with
**Install updates** chosen and the sites with updates ticked. Choose whether to include
WordPress itself, themes and translations, then press **Start update**.

For each site, FleetPress:

1. checks that the site loads before touching it (a site that is already broken is left
   alone unless you tick "Also update sites that are already showing a problem"),
2. for each plugin: backs it up, updates it, and checks the site again,
3. if an update stops the site loading, **puts the old version back** and carries on with
   the next plugin,
4. for WordPress itself: backs up the database first. A WordPress update cannot be undone
   automatically; if it breaks the site, FleetPress stops and shows recovery steps.

Sites are updated one at a time. **Stop** finishes the current step safely and then stops;
FleetPress never cuts an update off halfway.

## 5. Backups

Each site's **Backups** tab lists what FleetPress backed up on that site. You can put a
backup back or remove old ones. **Settings → Backups to keep** sets how many are kept per
plugin or theme.

**Settings → Backups before updates** can be switched off to make runs faster. Then a
plugin or theme update that breaks a site cannot be put back automatically (FleetPress
switches the broken plugin off instead). WordPress itself always gets a database backup.

## 6. When a site shows an error

If a site stops loading, its page shows what went wrong and offers a fix, such as switching
off the plugin that broke it. This works even while the site shows a fatal error: over SSH
FleetPress skips the broken plugin, and with the Connector a small rescue helper does it.

## 7. Settings

- **Language:** English or বাংলা.
- **WordPress updates:** never, security fixes only, or all versions.
- **Backups to keep** and **Backups before updates:** see above.
- **Move to another computer:** export your sites and settings to a file, and import it on
  the new computer. Keys and passwords are not in the file, so you connect each site again.
- **Help from support → Export diagnostics:** a support file with passwords and keys removed.
- **About:** version and licence.

## 8. Privacy

FleetPress has no account and sends nothing to its makers. See [PRIVACY.md](../PRIVACY.md).
