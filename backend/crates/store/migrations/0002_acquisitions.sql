-- Migration 0002: acquisitions and their files (task M2-4).
-- Applied files are never edited (adr/0002); a change is a new numbered file.
-- Timestamps are milliseconds since the Unix epoch, UTC.

-- One row per acquisition. Locator, plan, media, target and the last error are
-- JSON written by serde from the core types. `seq` orders rows created in the
-- same millisecond and backs the list cursor. `title_folded` is the title
-- lowercased in Rust (Unicode-aware), for case-insensitive text filters.
-- `dedupe_key` is `Locator::dedupe_key()`; it never holds a URL.
CREATE TABLE acquisitions (
    seq           INTEGER PRIMARY KEY AUTOINCREMENT,
    id            TEXT    NOT NULL UNIQUE,
    origin        TEXT    NOT NULL,
    title         TEXT    NOT NULL,
    title_folded  TEXT    NOT NULL,
    media_json    TEXT,
    target_json   TEXT,
    locator_json  TEXT    NOT NULL,
    dedupe_key    TEXT    NOT NULL,
    state         TEXT    NOT NULL,
    plan_json     TEXT    NOT NULL,
    error_json    TEXT,
    done_bytes    INTEGER,
    total_bytes   INTEGER,
    bytes_per_sec INTEGER,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
) STRICT;
CREATE INDEX acquisitions_by_dedupe_key ON acquisitions (dedupe_key);
CREATE INDEX acquisitions_newest_first ON acquisitions (created_at DESC, seq DESC);
CREATE INDEX acquisitions_by_state ON acquisitions (state);

-- The files of an acquisition, for placement (M2-6). `name` is the path
-- relative to the acquisition's folder; `placed_path` is where placement put it.
CREATE TABLE acquisition_files (
    acquisition_id TEXT    NOT NULL REFERENCES acquisitions (id) ON DELETE CASCADE,
    position       INTEGER NOT NULL,
    name           TEXT    NOT NULL,
    size_bytes     INTEGER,
    placed_path    TEXT,
    PRIMARY KEY (acquisition_id, position)
) STRICT;
