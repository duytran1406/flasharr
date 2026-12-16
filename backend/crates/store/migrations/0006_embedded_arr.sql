-- Migration 0006: Embedded Lite *arr catalog, profiles, wanted scheduler,
-- history, blocklist and subtitles (ADR 0019).
-- Applied files are never edited (adr/0002); a change is a new numbered file.
-- Timestamps are milliseconds since the Unix epoch, UTC. Every table is STRICT.

-- 1. Root folders for movies ('movie') and TV series ('series').
CREATE TABLE library_root_folders (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    kind       TEXT    NOT NULL CHECK (kind IN ('movie', 'series')),
    path       TEXT    NOT NULL UNIQUE,
    created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX library_root_folders_kind_idx ON library_root_folders (kind);

-- 2. Quality profiles (ordered allowed rungs, upgrade cutoff, custom format weights, size bounds).
CREATE TABLE quality_profiles (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    kind            TEXT    NOT NULL CHECK (kind IN ('movie', 'series', 'any')),
    name            TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    cutoff_quality  TEXT    NOT NULL,
    upgrade_allowed INTEGER NOT NULL DEFAULT 1 CHECK (upgrade_allowed IN (0, 1)),
    items_json      TEXT    NOT NULL,
    rules_json      TEXT    NOT NULL DEFAULT '{}',
    is_default      INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
) STRICT;

-- Seed the 3 built-in quality profiles (KR2.1 / KR2.2).
INSERT INTO quality_profiles (
    kind, name, cutoff_quality, upgrade_allowed, items_json, rules_json, is_default, created_at, updated_at
) VALUES
(
    'any',
    'Standard 1080p',
    'BluRay-1080p',
    1,
    '["HDTV-720p","WEBRip-720p","WEB-DL-720p","BluRay-720p","HDTV-1080p","WEBRip-1080p","WEB-DL-1080p","BluRay-1080p","Remux-1080p"]',
    '{"allowed_qualities":["HDTV-720p","WEBRip-720p","WEB-DL-720p","BluRay-720p","HDTV-1080p","WEBRip-1080p","WEB-DL-1080p","BluRay-1080p","Remux-1080p"],"cutoff_quality":"BluRay-1080p","upgrade_allowed":true,"min_custom_score":0,"cutoff_custom_score":null,"custom_weights":{"viet_dub":0,"viet_sub":0,"dolby_vision":50,"hdr10_plus":35,"hdr":30,"av1":10,"hevc":10,"atmos":15},"blocked_groups":[],"min_mib_per_minute":1.0,"max_mib_per_minute":400.0}',
    1,
    (unixepoch() * 1000),
    (unixepoch() * 1000)
),
(
    'any',
    'Ultra-HD 4K',
    'BluRay-2160p',
    1,
    '["WEBRip-1080p","WEB-DL-1080p","BluRay-1080p","Remux-1080p","HDTV-2160p","WEBRip-2160p","WEB-DL-2160p","BluRay-2160p","Remux-2160p"]',
    '{"allowed_qualities":["WEBRip-1080p","WEB-DL-1080p","BluRay-1080p","Remux-1080p","HDTV-2160p","WEBRip-2160p","WEB-DL-2160p","BluRay-2160p","Remux-2160p"],"cutoff_quality":"BluRay-2160p","upgrade_allowed":true,"min_custom_score":0,"cutoff_custom_score":null,"custom_weights":{"viet_dub":0,"viet_sub":0,"dolby_vision":50,"hdr10_plus":35,"hdr":30,"av1":15,"hevc":10,"atmos":15},"blocked_groups":[],"min_mib_per_minute":2.0,"max_mib_per_minute":900.0}',
    0,
    (unixepoch() * 1000),
    (unixepoch() * 1000)
),
(
    'any',
    'Vietnamese VIP Preferred',
    'BluRay-2160p',
    1,
    '["WEBRip-720p","WEB-DL-720p","BluRay-720p","WEBRip-1080p","WEB-DL-1080p","BluRay-1080p","Remux-1080p","WEBRip-2160p","WEB-DL-2160p","BluRay-2160p","Remux-2160p"]',
    '{"allowed_qualities":["WEBRip-720p","WEB-DL-720p","BluRay-720p","WEBRip-1080p","WEB-DL-1080p","BluRay-1080p","Remux-1080p","WEBRip-2160p","WEB-DL-2160p","BluRay-2160p","Remux-2160p"],"cutoff_quality":"BluRay-2160p","upgrade_allowed":true,"min_custom_score":0,"cutoff_custom_score":80,"custom_weights":{"viet_dub":100,"viet_sub":80,"dolby_vision":50,"hdr10_plus":35,"hdr":30,"av1":10,"hevc":10,"atmos":15},"blocked_groups":[],"min_mib_per_minute":1.0,"max_mib_per_minute":900.0}',
    0,
    (unixepoch() * 1000),
    (unixepoch() * 1000)
);

-- 3. Delay profiles (protocol preference & hold window).
CREATE TABLE delay_profiles (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    name               TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    preferred_protocol TEXT    NOT NULL DEFAULT 'debrid_direct',
    delay_seconds      INTEGER NOT NULL DEFAULT 0 CHECK (delay_seconds >= 0),
    created_at         INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL
) STRICT;

-- Seed default instant Fshare & Debrid delay profile.
INSERT INTO delay_profiles (
    name, preferred_protocol, delay_seconds, created_at, updated_at
) VALUES (
    'Fshare & Debrid Instant',
    'debrid_direct',
    0,
    (unixepoch() * 1000),
    (unixepoch() * 1000)
);

-- 4. Reusable tags shared across movies, series, and sources.
CREATE TABLE library_tags (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    label      TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    created_at INTEGER NOT NULL
) STRICT;

-- 5. TMDB movie collections.
CREATE TABLE library_collections (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    tmdb_id            INTEGER NOT NULL UNIQUE,
    title              TEXT    NOT NULL,
    monitored          INTEGER NOT NULL DEFAULT 0 CHECK (monitored IN (0, 1)),
    root_folder_id     INTEGER REFERENCES library_root_folders (id) ON DELETE SET NULL,
    quality_profile_id INTEGER REFERENCES quality_profiles (id) ON DELETE SET NULL,
    overview           TEXT,
    poster             TEXT,
    updated_at         INTEGER NOT NULL
) STRICT;

-- 6. Monitored & owned Movies (Radarr-lite).
CREATE TABLE library_movies (
    id                   INTEGER PRIMARY KEY AUTOINCREMENT,
    tmdb_id              INTEGER NOT NULL UNIQUE,
    imdb_id              TEXT,
    title                TEXT    NOT NULL,
    title_folded         TEXT    NOT NULL,
    original_title       TEXT,
    aliases_json         TEXT    NOT NULL DEFAULT '[]',
    year                 INTEGER,
    runtime_minutes      INTEGER,
    status               TEXT    NOT NULL DEFAULT 'released'
                         CHECK (status IN ('announced', 'in_cinemas', 'released')),
    minimum_availability TEXT    NOT NULL DEFAULT 'released'
                         CHECK (minimum_availability IN ('announced', 'in_cinemas', 'released')),
    release_date_ms      INTEGER,
    digital_date_ms      INTEGER,
    physical_date_ms     INTEGER,
    overview             TEXT,
    poster               TEXT,
    backdrop             TEXT,
    genres_json          TEXT    NOT NULL DEFAULT '[]',
    rating               REAL,
    collection_id        INTEGER REFERENCES library_collections (id) ON DELETE SET NULL,
    root_folder_id       INTEGER NOT NULL REFERENCES library_root_folders (id),
    folder_path          TEXT    NOT NULL,
    quality_profile_id   INTEGER NOT NULL REFERENCES quality_profiles (id),
    delay_profile_id     INTEGER REFERENCES delay_profiles (id) ON DELETE SET NULL,
    tags_json            TEXT    NOT NULL DEFAULT '[]',
    monitored            INTEGER NOT NULL DEFAULT 1 CHECK (monitored IN (0, 1)),
    has_file             INTEGER NOT NULL DEFAULT 0 CHECK (has_file IN (0, 1)),
    cutoff_met           INTEGER NOT NULL DEFAULT 0 CHECK (cutoff_met IN (0, 1)),
    size_on_disk         INTEGER NOT NULL DEFAULT 0 CHECK (size_on_disk >= 0),
    refreshed_at         INTEGER,
    created_at           INTEGER NOT NULL,
    updated_at           INTEGER NOT NULL
) STRICT;
CREATE INDEX library_movies_monitored_idx  ON library_movies (monitored, has_file, cutoff_met);
CREATE INDEX library_movies_release_idx    ON library_movies (release_date_ms);
CREATE INDEX library_movies_collection_idx ON library_movies (collection_id) WHERE collection_id IS NOT NULL;

-- 7. Monitored & owned TV Series (Sonarr-lite).
CREATE TABLE library_series (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    tvdb_id            INTEGER NOT NULL UNIQUE,
    tmdb_id            INTEGER,
    imdb_id            TEXT,
    title              TEXT    NOT NULL,
    title_folded       TEXT    NOT NULL,
    original_title     TEXT,
    aliases_json       TEXT    NOT NULL DEFAULT '[]',
    year               INTEGER,
    series_type        TEXT    NOT NULL DEFAULT 'standard'
                       CHECK (series_type IN ('standard', 'daily', 'anime')),
    status             TEXT    NOT NULL DEFAULT 'continuing'
                       CHECK (status IN ('continuing', 'ended', 'upcoming')),
    network            TEXT,
    runtime_minutes    INTEGER,
    overview           TEXT,
    poster             TEXT,
    backdrop           TEXT,
    genres_json        TEXT    NOT NULL DEFAULT '[]',
    rating             REAL,
    root_folder_id     INTEGER NOT NULL REFERENCES library_root_folders (id),
    folder_path        TEXT    NOT NULL,
    season_folder      INTEGER NOT NULL DEFAULT 1 CHECK (season_folder IN (0, 1)),
    quality_profile_id INTEGER NOT NULL REFERENCES quality_profiles (id),
    delay_profile_id   INTEGER REFERENCES delay_profiles (id) ON DELETE SET NULL,
    tags_json          TEXT    NOT NULL DEFAULT '[]',
    monitored          INTEGER NOT NULL DEFAULT 1 CHECK (monitored IN (0, 1)),
    next_air_date_ms   INTEGER,
    refreshed_at       INTEGER,
    created_at         INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL
) STRICT;
CREATE INDEX library_series_tmdb_idx ON library_series (tmdb_id) WHERE tmdb_id IS NOT NULL;

-- 8. TV Seasons (per-season monitoring toggle).
CREATE TABLE library_seasons (
    series_id     INTEGER NOT NULL REFERENCES library_series (id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    monitored     INTEGER NOT NULL DEFAULT 1 CHECK (monitored IN (0, 1)),
    poster        TEXT,
    overview      TEXT,
    PRIMARY KEY (series_id, season_number)
) STRICT;

-- 9. On-disk imported media files (shared structure for Movie files & Episode files).
CREATE TABLE library_files (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    kind                TEXT    NOT NULL CHECK (kind IN ('movie', 'episode')),
    movie_id            INTEGER REFERENCES library_movies (id) ON DELETE CASCADE,
    series_id           INTEGER REFERENCES library_series (id) ON DELETE CASCADE,
    relative_path       TEXT    NOT NULL,
    absolute_path       TEXT    NOT NULL UNIQUE,
    size_bytes          INTEGER NOT NULL CHECK (size_bytes >= 0),
    quality_name        TEXT    NOT NULL,
    quality_score       INTEGER NOT NULL DEFAULT 0,
    custom_format_score INTEGER NOT NULL DEFAULT 0,
    resolution          TEXT,
    source              TEXT,
    video_codec         TEXT,
    audio_codec         TEXT,
    hdr_flags           TEXT    NOT NULL DEFAULT '[]',
    languages_json      TEXT    NOT NULL DEFAULT '[]',
    probed_json         TEXT    NOT NULL DEFAULT '{}',
    release_group       TEXT,
    original_release    TEXT,
    acquisition_id      TEXT,
    placed_kind         TEXT    NOT NULL DEFAULT 'hardlink',
    imported_at         INTEGER NOT NULL,
    CHECK (
        (kind = 'movie'   AND movie_id IS NOT NULL AND series_id IS NULL) OR
        (kind = 'episode' AND series_id IS NOT NULL AND movie_id IS NULL)
    )
) STRICT;
CREATE INDEX library_files_movie_idx  ON library_files (movie_id)  WHERE movie_id IS NOT NULL;
CREATE INDEX library_files_series_idx ON library_files (series_id) WHERE series_id IS NOT NULL;

-- 10. TV Episodes (links 1..N episodes — including multi-episode files — to library_files).
CREATE TABLE library_episodes (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    series_id       INTEGER NOT NULL REFERENCES library_series (id) ON DELETE CASCADE,
    season_number   INTEGER NOT NULL,
    episode_number  INTEGER NOT NULL,
    absolute_number INTEGER,
    title           TEXT    NOT NULL DEFAULT '',
    overview        TEXT,
    air_date_ms     INTEGER,
    air_date_utc    TEXT,
    monitored       INTEGER NOT NULL DEFAULT 1 CHECK (monitored IN (0, 1)),
    has_file        INTEGER NOT NULL DEFAULT 0 CHECK (has_file IN (0, 1)),
    cutoff_met      INTEGER NOT NULL DEFAULT 0 CHECK (cutoff_met IN (0, 1)),
    file_id         INTEGER REFERENCES library_files (id) ON DELETE SET NULL,
    updated_at      INTEGER NOT NULL,
    UNIQUE (series_id, season_number, episode_number)
) STRICT;
CREATE INDEX library_episodes_calendar_idx ON library_episodes (air_date_ms) WHERE air_date_ms IS NOT NULL;
CREATE INDEX library_episodes_wanted_idx   ON library_episodes (series_id, monitored, has_file, cutoff_met);
CREATE INDEX library_episodes_file_idx     ON library_episodes (file_id) WHERE file_id IS NOT NULL;

-- 11. Wanted / Missing / Cutoff-Unmet / Delay-Held automation scheduler queue.
CREATE TABLE wanted_jobs (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    target_key          TEXT    NOT NULL UNIQUE,
    kind                TEXT    NOT NULL CHECK (kind IN ('movie', 'season', 'episode')),
    movie_id            INTEGER REFERENCES library_movies (id) ON DELETE CASCADE,
    series_id           INTEGER REFERENCES library_series (id) ON DELETE CASCADE,
    season_number       INTEGER,
    episode_number      INTEGER,
    reason              TEXT    NOT NULL
                        CHECK (reason IN ('missing', 'cutoff_unmet', 'upgrade', 'retry_after_fail')),
    state               TEXT    NOT NULL DEFAULT 'waiting_air_date'
                        CHECK (state IN ('waiting_air_date', 'wanted', 'searching', 'held', 'grabbed', 'paused')),
    eligible_at         INTEGER NOT NULL,
    last_searched_at    INTEGER,
    next_search_at      INTEGER NOT NULL,
    attempts            INTEGER NOT NULL DEFAULT 0,
    active_acq_id       TEXT,
    held_candidate_json TEXT,
    hold_until_ms       INTEGER,
    last_error          TEXT,
    updated_at          INTEGER NOT NULL
) STRICT;
CREATE INDEX wanted_jobs_due_idx  ON wanted_jobs (state, next_search_at) WHERE state IN ('wanted', 'held');
CREATE INDEX wanted_jobs_gate_idx ON wanted_jobs (state, eligible_at)    WHERE state = 'waiting_air_date';
CREATE INDEX wanted_jobs_acq_idx  ON wanted_jobs (active_acq_id)         WHERE active_acq_id IS NOT NULL;

-- 12. RSS deduplication window (pruned to 7 days so identical RSS GUIDs are parsed once).
CREATE TABLE rss_seen (
    source_id TEXT    NOT NULL,
    guid      TEXT    NOT NULL,
    seen_at   INTEGER NOT NULL,
    PRIMARY KEY (source_id, guid)
) STRICT;
CREATE INDEX rss_seen_age_idx ON rss_seen (seen_at);

-- 13. Release history (audit trail of grabbed, imported, upgraded, failed & deleted events).
CREATE TABLE release_history (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    kind           TEXT    NOT NULL CHECK (kind IN ('movie', 'series')),
    movie_id       INTEGER REFERENCES library_movies (id) ON DELETE SET NULL,
    series_id      INTEGER REFERENCES library_series (id) ON DELETE SET NULL,
    season_number  INTEGER,
    episode_number INTEGER,
    event_type     TEXT    NOT NULL
                   CHECK (event_type IN ('grabbed', 'imported', 'upgraded', 'failed', 'deleted', 'ignored')),
    release_title  TEXT    NOT NULL,
    quality_name   TEXT,
    score          INTEGER,
    source_id      TEXT,
    dedupe_key     TEXT,
    info_hash      TEXT,
    acquisition_id TEXT,
    file_path      TEXT,
    message        TEXT,
    created_at     INTEGER NOT NULL
) STRICT;
CREATE INDEX release_history_recent_idx ON release_history (created_at DESC);
CREATE INDEX release_history_kind_idx   ON release_history (kind, created_at DESC);
CREATE INDEX release_history_acq_idx    ON release_history (acquisition_id) WHERE acquisition_id IS NOT NULL;

-- 14. Blocklist (automatic failover & manual release exclusion by dedupe_key / info_hash).
CREATE TABLE blocklist (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    kind          TEXT    NOT NULL CHECK (kind IN ('movie', 'series')),
    movie_id      INTEGER REFERENCES library_movies (id) ON DELETE CASCADE,
    series_id     INTEGER REFERENCES library_series (id) ON DELETE CASCADE,
    release_title TEXT    NOT NULL,
    quality_name  TEXT,
    dedupe_key    TEXT    NOT NULL,
    info_hash     TEXT,
    reason        TEXT    NOT NULL,
    expires_at    INTEGER,
    created_at    INTEGER NOT NULL
) STRICT;
CREATE INDEX blocklist_dedupe_idx ON blocklist (dedupe_key);
CREATE INDEX blocklist_hash_idx   ON blocklist (info_hash) WHERE info_hash IS NOT NULL;
CREATE INDEX blocklist_kind_idx   ON blocklist (kind, created_at DESC);

-- 15. Verified embedded & downloaded sidecar subtitles (Bazarr-lite).
CREATE TABLE library_subtitles (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    file_id          INTEGER NOT NULL REFERENCES library_files (id) ON DELETE CASCADE,
    language         TEXT    NOT NULL,
    format           TEXT    NOT NULL
                     CHECK (format IN ('srt', 'ass', 'ssa', 'vtt', 'sub', 'pgs', 'embedded')),
    path             TEXT,
    provider         TEXT,
    score            INTEGER NOT NULL DEFAULT 0,
    hearing_impaired INTEGER NOT NULL DEFAULT 0 CHECK (hearing_impaired IN (0, 1)),
    forced           INTEGER NOT NULL DEFAULT 0 CHECK (forced IN (0, 1)),
    created_at       INTEGER NOT NULL
) STRICT;
CREATE INDEX library_subtitles_file_idx ON library_subtitles (file_id, language);
