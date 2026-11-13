-- Migration 0003: the catalog index (task M3-4 part B).
-- Applied files are never edited (adr/0002); a change is a new numbered file.
-- Timestamps are milliseconds since the Unix epoch, UTC.
--
-- The catalog is the searchable index of items crawled from folder-list
-- sources (`CatalogIndex` in core, ARCHITECTURE section 4). The parsed-name
-- values (media kind, year, season, episode) come from the domain parser and
-- are stored here for fast season queries; they are not a provider mapping,
-- so the legacy `folder_tmdb_map` and its always-`tv` bug are not ported
-- (`specs/fshare.md` rule 46, FIX).

-- One row per configured folder source. `source_id` is the value the crawler
-- and the search source report; it is a string id shared with the settings.
CREATE TABLE catalog_sources (
    source_id     TEXT    NOT NULL PRIMARY KEY,
    url           TEXT    NOT NULL,
    -- The Fshare link code, extracted from the URL.
    code          TEXT    NOT NULL,
    -- `folder` or `file`.
    kind          TEXT    NOT NULL,
    label         TEXT    NOT NULL,
    token         TEXT,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
) STRICT;

-- One row per crawled file or folder. Keyed by (source, item id): the Fshare
-- link code. `locator_json` is the serialized core `Locator`. `name`,
-- `year`, `season`, `episode`, `kind` hold the parsed values used by season
-- and episode queries; the text search runs against `catalog_fts`.
CREATE TABLE catalog_items (
    source_id      TEXT NOT NULL,
    source_item_id TEXT NOT NULL,
    name           TEXT NOT NULL,
    locator_json   TEXT NOT NULL,
    size_bytes     INTEGER,
    is_folder      INTEGER NOT NULL,
    media_kind     TEXT,
    year           INTEGER,
    season         INTEGER,
    episode        INTEGER,
    first_seen_at  INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL,
    PRIMARY KEY (source_id, source_item_id)
) STRICT;
CREATE INDEX catalog_items_by_media ON catalog_items (source_id, media_kind, season, episode);

-- What the previous crawl saw in each folder of a source, for the
-- "only changed" crawl (`specs/fshare.md` rule 43). `modified` is the highest
-- `modified` on page 1, `pages` how many pages the folder had, `item_ids` a
-- JSON array of the link codes the folder listed directly, and `parent_code`
-- the folder it was found in. Keeping the ids per folder is the FIX: the
-- legacy code re-added every retained item of the source at the first
-- unchanged folder, so items deleted elsewhere survived.
CREATE TABLE catalog_folders (
    source_id   TEXT    NOT NULL,
    folder_code TEXT    NOT NULL,
    parent_code TEXT,
    modified    INTEGER NOT NULL,
    pages       INTEGER NOT NULL,
    item_ids    TEXT    NOT NULL,
    updated_at  INTEGER NOT NULL,
    PRIMARY KEY (source_id, folder_code)
) STRICT;

-- The full-text index over `name`, one row per item. `item_key` is the
-- catalog key (`source_id` and `source_item_id` joined by a unit separator)
-- and is not indexed itself; it joins the FTS row to its item. The key is
-- used instead of `name` because two sources may hold the same file name.
-- `rank` is FTS5 BM25 (more negative = more relevant).
CREATE VIRTUAL TABLE catalog_fts USING fts5(
    item_key UNINDEXED,
    name,
    tokenize = 'unicode61'
);

-- Key/value sync state, shared by every source: `last_sync` (millis),
-- `sync_status` (`idle` | `syncing` | `failed`), `sync_generation`,
-- `total_items`, `last_error`, `last_sync_errors` (JSON array). The status
-- is reset at startup (rule 47, FIX) and the last errors are persisted
-- (rule 48, FIX).
CREATE TABLE catalog_meta (
    key   TEXT NOT NULL PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
