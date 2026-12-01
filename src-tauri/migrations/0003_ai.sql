-- Phase 8: AI sessions with Claude.
--
-- A session works on one site. It has at most one plan; nothing on the site changes
-- until the user approves that plan. Each change made under it is recorded with the
-- backup taken just before (a `backups` row of kind 'file'; for an SEO field the target is
-- `seo:<post id>:<field>`), so it can be undone. AI backups are kept by the app itself
-- (their `location` starts with `app:`), so an edit that takes the site down can still be undone.

CREATE TABLE ai_sessions (
    id               TEXT PRIMARY KEY NOT NULL,
    site_id          TEXT NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    kind             TEXT NOT NULL CHECK (kind IN ('speed', 'seo', 'ask')),
    provider         TEXT NOT NULL CHECK (provider IN ('claudeCli', 'anthropicApi')),
    status           TEXT NOT NULL CHECK (status IN ('running', 'waiting_approval', 'applying',
                                                     'finished', 'failed', 'stopped')),
    plan             TEXT,           -- (json) the proposed plan
    plan_approved_at TEXT,
    report           TEXT,           -- (json) the final report
    error            TEXT,
    created_at       TEXT NOT NULL,
    finished_at      TEXT
);

-- What the user saw: text from Claude, tool calls and their results, in order.
CREATE TABLE ai_messages (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES ai_sessions (id) ON DELETE CASCADE,
    ts         TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('user', 'text', 'tool_call', 'tool_result', 'notice')),
    content    TEXT NOT NULL  -- (json)
);

-- Every change an AI session made, with the backup to undo it.
CREATE TABLE ai_changes (
    id          TEXT PRIMARY KEY NOT NULL,
    session_id  TEXT NOT NULL REFERENCES ai_sessions (id) ON DELETE CASCADE,
    site_id     TEXT NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    step_id     TEXT NOT NULL,   -- the plan step that allowed it
    tool        TEXT NOT NULL,   -- edit_file, seo_meta_write, ...
    target      TEXT NOT NULL,   -- file path, or post id + field
    backup_id   TEXT REFERENCES backups (id) ON DELETE SET NULL,
    summary     TEXT NOT NULL,   -- plain language, for the changes list
    diff        TEXT,
    status      TEXT NOT NULL CHECK (status IN ('applied', 'undone', 'auto_restored')),
    created_at  TEXT NOT NULL,
    undone_at   TEXT
);

CREATE INDEX idx_ai_sessions_site ON ai_sessions (site_id, created_at);
CREATE INDEX idx_ai_messages_session ON ai_messages (session_id, id);
CREATE INDEX idx_ai_changes_session ON ai_changes (session_id, created_at);
