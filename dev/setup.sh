#!/usr/bin/env bash
# Sets up the two FleetPress test sites. Safe to run again: it resets the plugins to
# their "outdated" state and puts FP Breaker back to the working 1.0.
#
#   wp-ssh     http://localhost:8081   SSH: fleet@localhost -p 2222 (key: dev/.keys/fleet_ed25519)
#   wp-plugin  http://localhost:8082   connector plugin copied in from this repo
#
# Dev only. The passwords below are public and every port is bound to 127.0.0.1.
set -euo pipefail
cd "$(dirname "$0")"

ADMIN_USER=admin
ADMIN_PASSWORD=fleetpress-dev
SSH_PASSWORD=fleetpress-dev
KEY=.keys/fleet_ed25519
# Old versions on purpose, so updates exist. The bundled Akismet is outdated as well.
# Contact Form 7's newest version needs a newer WordPress than the image has, which gives
# the tests an "update blocked by requirements" case.
OLD_PLUGINS=("classic-editor:1.6.3" "contact-form-7:5.9.8")

compose() { docker compose -f docker-compose.yml "$@"; }
step() { printf '\n==> %s\n' "$*"; }

# run_in <service> <user> <command...>   runs a command inside a site container
run_in() {
  local service=$1 user=$2
  shift 2
  compose exec -T -u "$user" -w /var/www/html -e WP_CLI_CACHE_DIR=/tmp/wp-cli-cache "$service" "$@"
}

step "Dev SSH key"
mkdir -p .keys
if [[ ! -f $KEY ]]; then
  ssh-keygen -q -t ed25519 -N "" -C "fleetpress-dev" -f "$KEY"
  echo "Created $KEY (git-ignored)"
else
  echo "Using existing $KEY"
fi

step "Fixture zips"
rm -rf fixtures/dist
mkdir -p fixtures/dist
# The connector as it was released at 0.1.0, to test updating it from the app (7.5).
git -C .. archive --format=zip -o dev/fixtures/dist/fleetpress-connector-0.1.0.zip \
  2653689:connector-plugin/ fleetpress-connector
echo "Built fixtures/dist/fleetpress-connector-0.1.0.zip"
for fixture in fp-breaker fp-loadfatal; do
  for version in 1.0 2.0; do
    (cd "fixtures/$fixture/$version" && zip -qr "../../dist/$fixture-$version.zip" "$fixture")
    echo "Built fixtures/dist/$fixture-$version.zip"
  done
done

step "Containers"
compose up -d --build --wait

# setup_site <service> <user> <url> <database> <title>
setup_site() {
  local service=$1 user=$2 url=$3 database=$4 title=$5
  wp() { run_in "$service" "$user" wp "$@"; }

  step "$service: WordPress at $url"
  if ! run_in "$service" "$user" test -f wp-config.php; then
    wp config create --dbhost=db --dbname="$database" --dbuser=wp --dbpass=fleetpress-dev --extra-php <<'PHP'
define( 'WP_ENVIRONMENT_TYPE', 'local' );
// Keep the "updates available" state stable: nothing updates itself in the background.
define( 'AUTOMATIC_UPDATER_DISABLED', true );
define( 'WP_AUTO_UPDATE_CORE', false );
PHP
  fi
  if ! wp core is-installed --skip-plugins 2>/dev/null; then
    wp core install --url="$url" --title="$title" --admin_user="$ADMIN_USER" \
      --admin_password="$ADMIN_PASSWORD" --admin_email=admin@example.test --skip-email
  fi
  # Pretty permalinks, so /wp-json/ works. The .htaccess is written here because WP-CLI
  # cannot detect mod_rewrite from the command line.
  wp rewrite structure '/%postname%/' --skip-plugins >/dev/null
  run_in "$service" "$user" sh -c 'cat > .htaccess' <<'HTACCESS'
# BEGIN WordPress
<IfModule mod_rewrite.c>
RewriteEngine On
RewriteRule .* - [E=HTTP_AUTHORIZATION:%{HTTP:Authorization}]
RewriteBase /
RewriteRule ^index\.php$ - [L]
RewriteCond %{REQUEST_FILENAME} !-f
RewriteCond %{REQUEST_FILENAME} !-d
RewriteRule . /index.php [L]
</IfModule>
# END WordPress
HTACCESS

  step "$service: outdated plugins"
  local entry
  for entry in "${OLD_PLUGINS[@]}"; do
    wp plugin install "${entry%%:*}" --version="${entry##*:}" --force --activate --skip-plugins
  done

  # Akismet comes with WordPress. Pin it to an old version too, left switched off.
  wp plugin install akismet --version=5.5 --force --skip-plugins

  step "$service: FP Breaker 1.0 and the dev update offer"
  run_in "$service" "$user" sh -c '
    mkdir -p wp-content/mu-plugins wp-content/uploads/fleetpress-fixtures &&
    cp /fixtures/mu-plugins/*.php wp-content/mu-plugins/ &&
    cp /fixtures/dist/fp-breaker-2.0.zip /fixtures/dist/fp-loadfatal-2.0.zip wp-content/uploads/fleetpress-fixtures/'
  wp plugin install /fixtures/dist/fp-breaker-1.0.zip --force --activate --skip-plugins
  wp plugin install /fixtures/dist/fp-loadfatal-1.0.zip --force --activate --skip-plugins

  # Ask WordPress to look for updates now instead of waiting for its schedule.
  wp eval 'delete_site_transient( "update_plugins" ); wp_update_plugins();' --skip-plugins
  wp plugin list --fields=name,status,version,update_version --skip-plugins
}

setup_site wp-ssh fleet http://localhost:8081 wp_ssh "FleetPress SSH test site"
setup_site wp-plugin www-data http://localhost:8082 wp_plugin "FleetPress Plugin test site"

step "wp-plugin: copy in and activate the FleetPress Connector"
# A copy, not a mount: updating the connector from the app replaces its folder, and that
# must never touch connector-plugin/ in this repo. Copy again after editing the plugin:
#   ./dev/sync-connector.sh
./sync-connector.sh
run_in wp-plugin www-data wp plugin activate fleetpress-connector --skip-plugins
# Pairing attempts are limited per address; start each setup with a clean slate.
run_in wp-plugin www-data wp transient delete --all --skip-plugins >/dev/null

step "wp-ssh: install the dev public key for user fleet"
compose exec -T -u fleet wp-ssh sh -c '
  mkdir -p ~/.ssh && chmod 700 ~/.ssh &&
  cat > ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys' <"$KEY.pub"

cat <<DONE

Done.
  wp-ssh     http://localhost:8081   ssh -i dev/$KEY -p 2222 fleet@localhost   (password: $SSH_PASSWORD)
  wp-plugin  http://localhost:8082
  WP admin   $ADMIN_USER / $ADMIN_PASSWORD   at /wp-admin on both sites
Run ./dev/verify.sh to check the setup.
DONE
