#!/usr/bin/env bash
# Checks the dev test sites (Phase 0, task 0.6). Run ./dev/setup.sh first.
# It breaks each site on purpose with FP Breaker 2.0, then puts 1.0 back.
set -uo pipefail
cd "$(dirname "$0")"

KEY=.keys/fleet_ed25519
PASS=0
FAIL=0

compose() { docker compose -f docker-compose.yml "$@"; }
ok() { PASS=$((PASS + 1)); printf '  PASS  %s\n' "$1"; }
bad() { FAIL=$((FAIL + 1)); printf '  FAIL  %s\n' "$1"; }
check() { # check "<label>" <command...>
  local label=$1
  shift
  if "$@" >/dev/null 2>&1; then ok "$label"; else bad "$label"; fi
}

ssh_fleet() {
  ssh -i "$KEY" -p 2222 -o BatchMode=yes -o StrictHostKeyChecking=no \
    -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR fleet@localhost "$@"
}
# Runs WP-CLI on wp-ssh over SSH. Each argument is quoted for the remote shell.
wp_ssh_site() {
  local command="cd ~/public_html && wp" arg
  for arg in "$@"; do command+=" $(printf '%q' "$arg")"; done
  ssh_fleet "$command"
}
wp_plugin_site() {
  compose exec -T -u www-data -w /var/www/html -e WP_CLI_CACHE_DIR=/tmp/wp-cli-cache wp-plugin wp "$@"
}
status_of() { curl -s -o /dev/null -w '%{http_code}' "$1"; }
# PHP's opcache can serve the old plugin file for a couple of seconds after a change.
becomes() { # becomes <url> <status>
  local attempt
  for attempt in 1 2 3 4 5 6; do
    [[ "$(status_of "$1")" = "$2" ]] && return 0
    sleep 1
  done
  return 1
}
body_has() { curl -s "$1" | grep -q "$2"; }

# check_site <label> <url> <wp command prefix...>
check_site() {
  local label=$1 url=$2
  shift 2
  local updates

  echo "$label ($url)"
  check "home page answers 200" test "$(status_of "$url/")" = 200
  check "FP Breaker 1.0 is running" body_has "$url/" "fp-breaker 1.0.0 OK"
  check "REST API answers at /wp-json/" test "$(status_of "$url/wp-json/")" = 200

  updates=$("$@" plugin list --update=available --field=name 2>/dev/null)
  for plugin in classic-editor akismet fp-breaker; do
    check "update available: $plugin" grep -qx "$plugin" <<<"$updates"
  done
  # Contact Form 7's newest version needs a newer WordPress than this site runs, so
  # WordPress reports its update as "unavailable". FleetPress must explain that case.
  check "update blocked by requirements: contact-form-7" \
    grep -qx contact-form-7 <<<"$("$@" plugin list --update=unavailable --field=name 2>/dev/null)"

  # A real update, so this also proves the site can download the 2.0 package itself.
  "$@" plugin update fp-breaker >/dev/null 2>&1
  check "after updating to 2.0 the home page fails" becomes "$url/" 500
  check "the page shows WordPress's critical error text" body_has "$url/" "critical error"

  "$@" plugin install /fixtures/dist/fp-breaker-1.0.zip --force --skip-plugins >/dev/null 2>&1
  "$@" eval 'delete_site_transient( "update_plugins" ); wp_update_plugins();' --skip-plugins >/dev/null 2>&1
  check "after putting 1.0 back the home page answers 200" becomes "$url/" 200
  check "2.0 is offered again" grep -qx fp-breaker <<<"$("$@" plugin list --update=available --field=name 2>/dev/null)"
  echo
}

echo "SSH access"
check "key login as fleet on port 2222" ssh_fleet true
check "WP-CLI works over SSH" ssh_fleet "cd ~/public_html && wp core version"
echo

check_site "wp-ssh" http://localhost:8081 wp_ssh_site
check_site "wp-plugin" http://localhost:8082 wp_plugin_site

echo "$PASS passed, $FAIL failed"
[[ $FAIL -eq 0 ]]
