# Dev-only WordPress images for FleetPress integration tests. Never use in production.
ARG WORDPRESS_IMAGE=wordpress:6.8-php8.3-apache

# --- base: WordPress + WP-CLI (used by scripts in dev/, and by SSH mode) -------------
FROM ${WORDPRESS_IMAGE} AS base
ARG WP_CLI_VERSION=2.12.0

RUN apt-get update \
    && apt-get install -y --no-install-recommends default-mysql-client less unzip \
    && rm -rf /var/lib/apt/lists/*

# Download WP-CLI and verify its published SHA-512 checksum.
RUN set -eux; \
    cd /tmp; \
    base="https://github.com/wp-cli/wp-cli/releases/download/v${WP_CLI_VERSION}/wp-cli-${WP_CLI_VERSION}.phar"; \
    curl -fsSL -o wp-cli.phar "${base}"; \
    curl -fsSL -o wp-cli.phar.sha512 "${base}.sha512"; \
    echo "$(cat wp-cli.phar.sha512)  wp-cli.phar" | sha512sum -c -; \
    install -m 0755 wp-cli.phar /usr/local/bin/wp; \
    rm wp-cli.phar wp-cli.phar.sha512

COPY fp-entrypoint.sh /usr/local/bin/fp-entrypoint.sh
RUN chmod 0755 /usr/local/bin/fp-entrypoint.sh
ENTRYPOINT ["fp-entrypoint.sh"]
CMD ["apache2-foreground"]

# --- ssh: adds an SSH server and the `fleet` user, like typical shared hosting -------
FROM base AS ssh

RUN apt-get update \
    && apt-get install -y --no-install-recommends openssh-server \
    && rm -rf /var/lib/apt/lists/* \
    && rm -f /etc/ssh/ssh_host_*_key /etc/ssh/ssh_host_*_key.pub \
    && useradd --create-home --shell /bin/bash fleet \
    && echo 'fleet:fleetpress-dev' | chpasswd \
    && ln -s /var/www/html /home/fleet/public_html \
    && printf '%s\n' \
        'PermitRootLogin no' \
        'AllowUsers fleet' \
        'PasswordAuthentication yes' \
        'KbdInteractiveAuthentication no' \
        'PubkeyAuthentication yes' \
        '# The integration tests log in wrongly on purpose, many times. Do not lock them out.' \
        'PerSourcePenalties no' \
        'MaxStartups 100:30:200' \
        'MaxAuthTries 20' \
        > /etc/ssh/sshd_config.d/fleetpress-dev.conf

# The web server runs as the SSH user, so files updated over SSH stay writable.
ENV APACHE_RUN_USER=fleet \
    APACHE_RUN_GROUP=fleet \
    FP_START_SSHD=1
EXPOSE 22
