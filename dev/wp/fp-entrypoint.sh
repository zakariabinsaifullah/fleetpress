#!/bin/sh
# Dev-only entrypoint: makes Apache listen on FP_PORT (so the site's public URL also
# works from inside the container, which loopback checks need) and starts sshd if asked.
set -eu

PORT="${FP_PORT:-80}"
sed -i "s/^Listen 80\$/Listen ${PORT}/" /etc/apache2/ports.conf
sed -i "s/<VirtualHost \*:80>/<VirtualHost *:${PORT}>/" /etc/apache2/sites-available/000-default.conf

if [ "${FP_START_SSHD:-0}" = "1" ]; then
    mkdir -p /run/sshd
    ssh-keygen -A
    /usr/sbin/sshd
fi

exec docker-entrypoint.sh "$@"
