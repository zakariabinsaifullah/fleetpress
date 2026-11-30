-- FleetPress v1.0 schema. See docs/PLAN.md §1.2.
-- Never edit this file after it is merged: add a new numbered migration instead.
-- Timestamps are UTC text, `YYYY-MM-DDTHH:MM:SS.mmmZ`, so they sort as text.
-- Columns marked (json) hold JSON text.

CREATE TABLE ssh_keys (
    id          TEXT PRIMARY KEY NOT NULL,
    label       TEXT NOT NULL,
    public_key  TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    -- Where the private key lives in the OS keychain. The key itself is never stored here.
    keyring_ref TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

CREATE TABLE sites (
    id                    TEXT PRIMARY KEY NOT NULL,
    name                  TEXT NOT NULL,
    url                   TEXT NOT NULL UNIQUE,
    connection_mode       TEXT NOT NULL CHECK (connection_mode IN ('ssh', 'connector')),
    connection_status     TEXT NOT NULL DEFAULT 'pending'
                          CHECK (connection_status IN ('pending', 'connected', 'error')),
    -- SSH mode
    ssh_host              TEXT,
    ssh_port              INTEGER NOT NULL DEFAULT 22 CHECK (ssh_port BETWEEN 1 AND 65535),
    ssh_user              TEXT,
    ssh_key_id            TEXT REFERENCES ssh_keys (id) ON DELETE SET NULL,
    wp_path               TEXT,
    wp_cli_cmd            TEXT,
    -- Connector mode
    connector_key_ref     TEXT, -- keychain reference of the signing key
    connector_key_id      TEXT,
    connector_site_id     TEXT,
    connector_version     TEXT,
    connector_route_style TEXT CHECK (connector_route_style IN ('pretty', 'query')),
    -- State
    tags                  TEXT NOT NULL DEFAULT '[]', -- (json) list of strings
    notes                 TEXT NOT NULL DEFAULT '',
    extra_check_urls      TEXT NOT NULL DEFAULT '[]', -- (json) list of strings
    excluded_slugs        TEXT NOT NULL DEFAULT '[]', -- (json) list of strings
    capabilities          TEXT,                       -- (json)
    inventory             TEXT,                       -- (json)
    inventory_checked_at  TEXT,
    updates_count         INTEGER NOT NULL DEFAULT 0,
    last_health           TEXT,                       -- (json)
    last_checked_at       TEXT,
    wp_version            TEXT,
    php_version           TEXT,
    needs_attention       TEXT,
    locked_by_run_id      TEXT,
    locked_at             TEXT,
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL
);

CREATE TABLE known_hosts (
    host          TEXT NOT NULL,
    port          INTEGER NOT NULL,
    key_type      TEXT NOT NULL,
    fingerprint   TEXT NOT NULL,
    first_seen_at TEXT NOT NULL,
    PRIMARY KEY (host, port)
);

CREATE TABLE runs (
    id          TEXT PRIMARY KEY NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('check', 'update')),
    status      TEXT NOT NULL CHECK (status IN ('queued', 'running', 'succeeded', 'partial',
                                                'failed', 'skipped', 'stopped', 'interrupted')),
    options     TEXT NOT NULL DEFAULT '{}', -- (json)
    created_at  TEXT NOT NULL,
    started_at  TEXT,
    finished_at TEXT,
    summary     TEXT                        -- (json)
);

-- One row per site in a run. `site_id` has no foreign key and `site_name` is copied,
-- so history stays readable after a site is deleted.
CREATE TABLE run_sites (
    run_id        TEXT NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
    site_id       TEXT NOT NULL,
    site_name     TEXT NOT NULL,
    position      INTEGER NOT NULL,
    status        TEXT NOT NULL CHECK (status IN ('queued', 'running', 'succeeded', 'partial',
                                                  'failed', 'skipped', 'stopped', 'interrupted')),
    current_step  TEXT,
    started_at    TEXT,
    finished_at   TEXT,
    error         TEXT,
    before_health TEXT, -- (json)
    after_health  TEXT, -- (json)
    changes       TEXT, -- (json)
    PRIMARY KEY (run_id, site_id)
);

CREATE TABLE run_logs (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id  TEXT NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
    site_id TEXT,
    ts      TEXT NOT NULL,
    level   TEXT NOT NULL CHECK (level IN ('info', 'success', 'warning', 'error')),
    step    TEXT,
    message TEXT NOT NULL, -- plain language, for beginners
    detail  TEXT           -- raw technical output, shown under "Show technical details"
);

CREATE TABLE backups (
    id         TEXT PRIMARY KEY NOT NULL,
    site_id    TEXT NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    run_id     TEXT REFERENCES runs (id) ON DELETE SET NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('plugin', 'theme', 'languages', 'db', 'file')),
    target     TEXT NOT NULL, -- plugin or theme slug, file path, or '' for db and languages
    version    TEXT,
    location   TEXT NOT NULL, -- where the backup is on the site
    size       INTEGER,
    status     TEXT NOT NULL DEFAULT 'available'
               CHECK (status IN ('available', 'restored', 'deleted', 'missing')),
    created_at TEXT NOT NULL,
    meta       TEXT           -- (json)
);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL -- (json)
);

CREATE INDEX idx_run_logs_run_site ON run_logs (run_id, site_id);
CREATE INDEX idx_run_sites_site ON run_sites (site_id);
CREATE INDEX idx_backups_site_created ON backups (site_id, created_at);
CREATE INDEX idx_sites_locked ON sites (locked_by_run_id) WHERE locked_by_run_id IS NOT NULL;
