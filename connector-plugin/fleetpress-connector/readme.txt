=== FleetPress Connector ===
Contributors: fleetpress
Tags: updates, maintenance, backups, management, multiple sites
Requires at least: 6.3
Tested up to: 6.9
Requires PHP: 7.4
Stable tag: 0.2.0
License: GPLv2 or later
License URI: https://www.gnu.org/licenses/gpl-2.0.html

Lets the FleetPress desktop app keep this site updated and healthy over a signed, secure connection. No SSH needed.

== Description ==

FleetPress is a free desktop app for keeping many WordPress sites updated from one computer. It can reach a site over SSH, or through this small plugin when SSH is not available.

With the connector, the app can:

* see which plugins, themes, translations and WordPress versions are waiting,
* back up a plugin, theme, translations or the database before changing it,
* update one thing at a time and check that the site still loads afterwards,
* put the old version back by itself if an update breaks the site,
* switch off a plugin that stops the site loading, even while the site shows an error.

= Security =

* Every request from the app is signed with an Ed25519 key that never leaves your computer. Requests with a bad signature, an old timestamp or a reused nonce are refused.
* Pairing uses a single-use code that expires after ten minutes, and attempts are rate-limited.
* The plugin never shows `wp-config.php`, never runs code sent to it, and its file access is off unless an administrator switches it on.
* Backups are kept in a protected folder that the web server does not serve.

= Your data =

The connector talks only to the FleetPress app you paired. It sends nothing to FleetPress or anyone else, and has no account, tracking or adverts.

== Installation ==

1. In the FleetPress app, add your site, choose "Connector plugin" and save the plugin file.
2. In WordPress, go to Plugins → Add New → Upload Plugin, choose the file and activate it.
3. Go to Tools → FleetPress, click "Connect a FleetPress app" and type the code it shows into the app.

== Frequently Asked Questions ==

= Do I need SSH? =

No. That is what this plugin is for. If you do have SSH, FleetPress can connect that way instead, without the plugin.

= How do I disconnect the app? =

Go to Tools → FleetPress and click "Disconnect" next to the app. It can no longer reach the site.

= What happens when I delete the plugin? =

Its settings, log, backups and rescue helper are removed.

== Changelog ==

= 0.2.0 =
* The app can update the connector over its own connection; the rescue helper follows.
* A waiting pairing code is stored encrypted.
* A new version that fails while loading is put back by itself.
* Database backups page by primary key, and are written under a temporary name until complete.
* Installing a plugin zip over an existing plugin backs that plugin up first.
* Plugin and theme names starting with "-" are refused.

= 0.1.0 =
* First release.
