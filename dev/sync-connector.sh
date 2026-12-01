#!/usr/bin/env bash
# Copies connector-plugin/fleetpress-connector from this repo into the wp-plugin test site.
# The repo folder is mounted read-only at /connector-src; the site gets its own copy, so
# an update pushed from the app can replace it without touching the source.
set -euo pipefail
cd "$(dirname "$0")"
docker compose exec -T -u root wp-plugin sh -c '
  target=/var/www/html/wp-content/plugins/fleetpress-connector
  rm -rf "$target" && cp -R /connector-src "$target" && chown -R www-data:www-data "$target"'
echo "Copied the connector into wp-plugin."
