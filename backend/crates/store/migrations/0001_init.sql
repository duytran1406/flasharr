-- Migration 0001: accounts, sessions, settings, secrets and plugin instances.
-- Applied files are never edited (adr/0002); a change is a new numbered file.
-- Timestamps are milliseconds since the Unix epoch, UTC.

CREATE TABLE users (
    id            INTEGER PRIMARY KEY,
    username      TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT    NOT NULL,
    created_at    INTEGER NOT NULL
) STRICT;

-- Only a hash of each session token is stored.
CREATE TABLE sessions (
    token_hash   TEXT    PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at   INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL
) STRICT;
CREATE INDEX sessions_by_user ON sessions (user_id);
CREATE INDEX sessions_by_expiry ON sessions (expires_at);

-- One typed settings section per row, as JSON text.
CREATE TABLE settings (
    section    TEXT    PRIMARY KEY,
    json       TEXT    NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

-- AES-256-GCM; the associated data is scope, a zero byte, then name (adr/0006).
CREATE TABLE secrets (
    scope      TEXT    NOT NULL,
    name       TEXT    NOT NULL,
    nonce      BLOB    NOT NULL,
    ciphertext BLOB    NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (scope, name)
) STRICT;

-- Configured plugin instances (adr/0007). Their secrets live in `secrets`.
CREATE TABLE plugin_instances (
    id            TEXT    PRIMARY KEY,
    plugin        TEXT    NOT NULL,
    name          TEXT    NOT NULL,
    enabled       INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    settings_json TEXT    NOT NULL,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
) STRICT;
CREATE INDEX plugin_instances_by_plugin ON plugin_instances (plugin);
