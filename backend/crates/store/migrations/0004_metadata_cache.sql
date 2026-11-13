-- Migration 0004: the metadata cache (task M3-1).
-- Applied files are never edited (adr/0002); a change is a new numbered file.
-- Timestamps are milliseconds since the Unix epoch, UTC.
--
-- One row per provider response, as the cache key names it. The key is the
-- provider id, the kind of call (details, seasons, find, search, discover) and
-- the identity of what was asked, folded into one text; the value is the JSON
-- the provider returned, stored only for what the adapter re-parses (never a
-- secret: keys are not part of a response). Each kind has its own TTL in
-- seconds, decided by the adapter that wrote the row.

CREATE TABLE metadata_cache (
    key        TEXT    PRIMARY KEY,
    value_json TEXT    NOT NULL,
    expires_at INTEGER NOT NULL
) STRICT;

CREATE INDEX metadata_cache_expiry ON metadata_cache (expires_at);
