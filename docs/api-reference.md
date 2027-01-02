# Flasharr REST API Reference (v2 Final Form)

Complete HTTP API reference for **Flasharr Final Form** (`flasharr-server`). All REST and WebSocket endpoints live under `/api`; every non-`/api` path serves the compiled Svelte 5 static SPA.

- **Base URL:** `http://<host>:8484/api`
- **Realtime Feed:** `ws://<host>:8484/api/ws` — see [WebSocket Protocol](websocket-protocol.md)
- **Generated TypeScript Bindings:** Every request and response DTO in `backend/crates/server/src/http/dto/` exports a TypeScript interface to `frontend/src/lib/api/generated/` via `ts-rs` (`scripts/generate-api-types.sh`).

---

## Conventions & Error Envelope (`ADR-0005`)

- **JSON Only on `/api/*`:** Unknown `/api/*` paths always return `404` JSON (`not_found`), never an HTML SPA fallback. Unsupported HTTP methods on a valid path return `405` JSON (`method_not_allowed`) with an `Allow` header.
- **No `200` + `success: false`:** Failures always carry an appropriate HTTP `4xx`/`5xx` status code and a single uniform JSON envelope:

```json
{
  "error": {
    "code": "invalid",
    "message": "Check the highlighted fields.",
    "details": {
      "fields": [
        { "field": "segments_per_file", "message": "Must be 1 to 16 connections per file." }
      ]
    }
  }
}
```

### Error Codes (`ErrorCode`)

| Code | HTTP Status | When Returned |
| --- | --- | --- |
| `bad_request` | `400 Bad Request` | Malformed JSON body, invalid query string, or unparseable path parameter |
| `session_required` | `401 Unauthorized` | Missing, expired, or unverified session / API key / proxy header |
| `auth_failed` | `401 Unauthorized` | Invalid login password or rejected upstream provider credentials |
| `forbidden` | `403 Forbidden` | Disallowed cross-origin WebSocket `Origin` header |
| `not_found` | `404 Not Found` | Unknown `/api/*` endpoint or missing resource ID |
| `method_not_allowed` | `405 Method Not Allowed` | Valid endpoint called with an unsupported HTTP verb (includes `Allow` header) |
| `conflict` | `409 Conflict` | Action invalid for current resource state (e.g., pausing a completed acquisition) |
| `invalid` | `422 Unprocessable Entity` | Semantic or field validation failure (`details.fields` lists per-field errors) |
| `unsupported_link` | `422 Unprocessable Entity` | Submitted URL cannot be resolved by any enabled plugin or built-in HTTP resolver |
| `rate_limited` | `429 Too Many Requests` | Throttled login attempt or upstream rate limit (includes `Retry-After` seconds header) |
| `temporarily_unavailable` | `503 Service Unavailable` | Transient upstream or network failure |
| `unavailable` | `503 Service Unavailable` | Required subsystem or provider is not configured or offline |
| `failed` | `500 Internal Server Error` | Permanent internal or storage error |

---

## Authentication & M10 Reverse-Proxy SSO (`ADR-0015`)

Every `/api/*` endpoint requires authentication **except** the 5 explicit public bootstrap/liveness routes enforced by `PUBLIC_ROUTES` and router-walk tests:

1. `GET /api/health`
2. `GET /api/capabilities`
3. `POST /api/auth/login`
4. `GET /api/setup/status`
5. `POST /api/setup` *(returns `404` once the administrator account exists)*

### `FLASHARR_AUTH_MODE` Modes

Authentication behavior is controlled at startup by `FLASHARR_AUTH_MODE` (`builtin`, `trusted_proxy`, or `hybrid`), `FLASHARR_PROXY_USER_HEADER` (default `Remote-User`), and `FLASHARR_TRUSTED_PROXIES` (comma-separated IPv4/IPv6 addresses or CIDRs):

| Mode | `flasharr_session` Cookie | Header API Key (`X-Api-Key` / `Authorization: Bearer`) | CIDR-Verified Proxy Header (`Remote-User`) |
| --- | :---: | :---: | :---: |
| `builtin` *(default)* | Yes | Yes | Ignored |
| `trusted_proxy` | No | No | Yes *(fail-closed if `FLASHARR_TRUSTED_PROXIES` is empty)* |
| `hybrid` | Yes | Yes | Yes *(when peer IP matches `FLASHARR_TRUSTED_PROXIES`)* |

- **Header-Only API Keys:** External scripts authenticate with `X-Api-Key: <api-key>` or `Authorization: Bearer <api-key>`. Query-parameter keys (`?apikey=...`) are never accepted on `/api/*`, and duplicate auth headers are rejected.
- **Zero-Spoof Reverse-Proxy Rule:** Proxy identity headers (`Remote-User` or custom `FLASHARR_PROXY_USER_HEADER`) are trusted **only** when the direct TCP socket peer IP matches at least one configured IPv4/IPv6 CIDR in `FLASHARR_TRUSTED_PROXIES` and the header carries a single printable username (`1..=128` chars). `X-Forwarded-For` and `X-Real-IP` are never consulted for peer verification.

---

## 1. Core, Setup & Authentication

### Health & Capabilities

- **`GET /api/health`** *(public)* — Liveness check and build stamp:
  ```json
  {
    "status": "ok",
    "version": "2.0.0",
    "commit": "7c2ca51",
    "built_at": "2026-12-16T18:00:00Z"
  }
  ```
- **`GET /api/capabilities`** *(public)* — Active compiled feature slices:
  ```json
  {
    "features": [
      "auth",
      "settings",
      "plugins",
      "acquisitions",
      "catalog",
      "search",
      "library",
      "discovery"
    ]
  }
  ```

### First-Run Setup & Session Management

- **`GET /api/setup/status`** *(public)* — Returns `{"setup_needed": true}` until the administrator account is created.
- **`POST /api/setup`** *(public, first-run only)* — Creates the administrator account (`{"username": "admin", "password": "..."}`), sets the `HttpOnly` `flasharr_session` cookie, and returns `{"user": {"id": 1, "username": "admin"}, "api_key": "<one-time-key>"}`. Answers `404` once a user exists.
- **`POST /api/auth/login`** *(public)* — Validates `{"username", "password"}` (throttled after 8 failed attempts per client), sets `flasharr_session`, and returns `{"user": {"id": 1, "username": "admin"}}`.
- **`POST /api/auth/logout`** — Invalidates the current session token and clears `flasharr_session` (`204 No Content`).
- **`GET /api/auth/me`** — Returns `{"user": {"id": 1, "username": "<local-or-sso-username>"}}`.
- **`GET /api/auth/config`** — Reports active M10 authentication posture (`AuthConfigResponse`):
  ```json
  {
    "auth_mode": "hybrid",
    "proxy_user_header": "Remote-User",
    "trusted_proxies": ["172.18.0.0/16", "::1/128"],
    "trusted_proxy_enabled": true,
    "local_auth_enabled": true,
    "api_key_auth_enabled": true,
    "authenticated_via_proxy": false
  }
  ```
- **`PUT /api/auth/password`** — Body: `{"current_password", "new_password"}`. Rotates password, revokes all other sessions, and issues a fresh session cookie (`204 No Content`).
- **`GET /api/auth/api-key`** — Returns `{"is_set": true}` (never exposes the raw key).
- **`POST /api/auth/api-key/rotate`** — Generates and returns a new API key once: `{"api_key": "..."}`.

---

## 2. Typed Settings & Plugin Registry

### Settings Sections (`/api/settings/:section`)

- **`GET /api/settings/:section`** — Read a typed settings section (`general`, `downloads`, or `library`).
- **`PUT /api/settings/:section`** — Validate and persist a section; publishes `settings_changed` on `/api/ws` and hot-reloads the running engine and root-folder followers without restart.

| Section | Payload Fields |
| --- | --- |
| `general` | `instance_name` (`1..=64` chars), `public_url` (`string \| null`) |
| `downloads` | `download_root` (absolute path, default `"/appData/downloads"`), `max_concurrent` (`1..=10`, default `3`), `speed_limit_kib` (`number \| null`), `segments_per_file` (`1..=16`, default `4`), `max_reassign_kib` (`64..=65536`, default `512`), `auto_speed_up` (`bool`) |
| `library` | `movies_root` (absolute path), `series_root` (absolute path), `link_kind` (`"move"` \| `"hardlink"` \| `"copy"` \| `"symlink"`), `symlink_real_base` (`string \| null`) |

### Plugins & Live Instances

- **`GET /api/plugins`** — Lists compiled plugin descriptors (`PluginDto[]`) and their form schemas (`fields`, `ports`). Built-in plugin IDs:
  - **Hosting & Debrid Resolvers:** `fshare`, `torbox`, `http_host`
  - **Indexers & Public Trackers:** `torznab`, `prowlarr`, `stremio`, `nyaa`, `subsplease`, `yts`, `eztv`, `x1337`
  - **Subtitle Providers (Bazarr-lite):** `opensubtitles`, `subdl`, `podnapisi`
  - **Media Server Notifiers:** `jellyfin`, `emby`
  - **Metadata Providers:** `tmdb`, `tvdb`
- **`POST /api/plugins/:plugin/test`** — Tests unsaved plugin settings (`{"settings": {...}, "secrets": {...}}`) and returns `HealthCheckDto` (`{healthy, message, latency_ms}`).
- **`GET /api/plugin-instances`** — Lists configured plugin instances (`PluginInstanceDto[]`). Secret values are encrypted at rest (AES-256-GCM) and reported strictly as `secrets: [{"name": "api_key", "set": true}]`.
- **`POST /api/plugin-instances`** — Creates and hot-activates an instance (`{plugin, name, enabled, settings, secrets}`).
- **`GET /api/plugin-instances/:id`** — Fetches one configured instance.
- **`PUT /api/plugin-instances/:id`** — Updates an instance (`{name, enabled, settings, secrets}`); omitted secret keys retain their stored encrypted value, while `null`/`""` clears them.
- **`DELETE /api/plugin-instances/:id`** — Deletes an instance and unloads it from the live `Registry`.
- **`POST /api/plugin-instances/:id/test`** — Runs an on-demand health check against a saved instance.
- **`GET /api/providers/status`** — Returns cached health-monitor statuses (`ProviderStatusDto[]`) for all instances.

---

## 3. Acquisitions & Unified Download Engine (`/api/acquisitions`)

Every download — Fshare VIP file/folder, TorBox cached debrid item, direct HTTP/DDL link, or native `librqbit` BitTorrent magnet/torrent — is represented as a single **`Acquisition`** progressing through `queued → resolving → downloading → placing → importing → completed` (plus `paused`, `waiting`, `failed`, `cancelled`).

- **`GET /api/acquisitions`** — Cursor-paginated list, newest first.
  - Query params: `state` (comma-separated, e.g. `downloading,failed`), `origin` (`ui` | `sonarr` | `radarr`), `q` (case-insensitive title substring), `batch` (batch ID filter), `sort` (`created_desc`), `limit` (`1..=200`, default `50`), `cursor`.
  - Returns `AcquisitionPage`: `{"items": [AcquisitionDto, ...], "next_cursor": "..."}`.
- **`POST /api/acquisitions`** — Creates an acquisition from a URL or magnet link:
  ```json
  {
    "url": "https://www.fshare.vn/file/EXAMPLE12345",
    "batch_id": "season-pack-01",
    "batch_name": "Severance S01",
    "media": {
      "type": "series",
      "tmdb": 95396,
      "tvdb": 371980,
      "title": "Severance",
      "year": 2022
    },
    "target": { "kind": "episode", "season": 1, "episode": 1 }
  }
  ```
- **`POST /api/acquisitions/batch`** — Bulk action across up to 200 acquisition IDs:
  ```json
  {
    "action": "pause",
    "ids": ["acq_01J...", "acq_01K..."]
  }
  ```
  Supported `action` values: `pause`, `resume`, `cancel`, `retry`, `remove`. Returns per-item outcomes (`{"results": [{"id": "...", "ok": true}]}`).
- **`GET /api/acquisitions/:id`** — Returns one `AcquisitionDto` (including `eta_seconds`, `tmdb_id`, `tvdb_id`, `media_kind`, `media_ref`, `files`, `step_index`, `step_total`, `fallback_reason`, and credential-redacted `source`).
- **`DELETE /api/acquisitions/:id`** — Removes a terminal/cancelled acquisition record.
- **`POST /api/acquisitions/:id/pause`** — Pauses an active transfer (preserving `.part` and `FSRG` `.segrecord` state).
- **`POST /api/acquisitions/:id/resume`** — Resumes a paused transfer from checkpointed byte offsets.
- **`POST /api/acquisitions/:id/cancel`** — Cancels an in-flight acquisition.
- **`POST /api/acquisitions/:id/retry`** — Retries a failed acquisition.
- **`POST /api/acquisitions/:id/retry-placement`** — Re-runs archive extraction, `MediaProbe`, library placement, and embedded import without re-downloading.

---

## 4. Fshare Folder Catalog (`/api/catalog`)

Manages the SQLite FTS5 Fshare folder index (bundled with `6,178` curated folders in `fshare_folder_list.txt`). Completing a sync automatically triggers `EmbeddedArrScheduler::on_catalog_synced` for instant monitored-title delta grabs.

- **`GET /api/catalog/sources`** — Lists configured Fshare folder sources (`{"sources": [FolderSourceDto, ...]}`).
- **`POST /api/catalog/sources`** — Adds a single Fshare folder/file URL (`{"url": "https://www.fshare.vn/folder/...", "label": "4K Remux"}`).
- **`POST /api/catalog/sources/import`** — Bulk-imports newline/whitespace-separated Fshare folder URLs (`#` comments ignored) or loads the bundled `6,178`-folder list:
  ```json
  {
    "content": "https://www.fshare.vn/folder/ABC123\nhttps://www.fshare.vn/folder/DEF456",
    "use_bundled_default": true
  }
  ```
  Returns `{"added": 6178, "skipped": 0, "invalid": 0, "total": 6178}`.
- **`DELETE /api/catalog/sources/:id`** — Removes a folder source and its indexed items.
- **`GET /api/catalog/sync-status`** — Returns `SyncStatusDto` (`{status, total_items, last_sync, last_error}`).
- **`POST /api/catalog/sync`** — Triggers an immediate background crawl and FTS5 index refresh.

---

## 5. Interactive Release Search Sessions (`/api/searches`)

Fans out a release search across `fshare-catalog`, direct `torznab` feeds, built-in public trackers (`nyaa`, `subsplease`, `yts`, `eztv`, `x1337`), `stremio`, and optional `prowlarr`, batch-checking `torbox` debrid cache availability in real time over `/api/ws` topic `search:<id>`.

- **`POST /api/searches`** — Starts a search session:
  ```json
  {
    "media": { "type": "movie", "tmdb": 603, "title": "The Matrix", "year": 1999 },
    "target": { "kind": "movie" }
  }
  ```
  Returns `SearchSessionDto` (`{id, topic: "search:<id>", media, target}`). Subscribe to `topic` on `/api/ws` with `after: 0` to stream ranked `search_candidates` and `search_cache_updated` deltas.
- **`GET /api/searches/:id`** — Snapshot of the session (`{id, state, rows, sources}`) for reconnect recovery.
- **`DELETE /api/searches/:id`** — Cancels an active search session.
- **`POST /api/searches/:id/grab`** — Creates an `Acquisition` from a candidate ID (`{"candidate": "cand_1", "path": "cached", "batch_id": "...", "batch_name": "..."}`), where optional `path` is `"cached"` (debrid first, then native BitTorrent fallback) or `"torrent_client"` (direct native BitTorrent). Returns `{"acquisition": AcquisitionDto, "duplicate": false}`.

---

## 6. Embedded Library — Movies & Series (`/api/library`)

Backed directly by in-process `EmbeddedLibraryManager` (`Radarr` + `Sonarr` kinds) over the 15-table `STRICT` SQLite catalog (`0006_embedded_arr.sql`).

### Read Endpoints

- **`GET /api/library/movies`** — Lists movies in the embedded catalog (`LibraryListDto`: `{items, total}`), enriched with active in-flight acquisition state.
- **`GET /api/library/series`** — Lists TV/anime series (`LibraryListDto`).
- **`GET /api/library/series/:id`** — Returns `SeriesDetailDto` (`{series, episodes: [EpisodeDto, ...]}`).
- **`GET /api/library/calendar`** — Upcoming and recent movie releases and episode airings (`CalendarDto`).

### Write & Automation Endpoints

- **`POST /api/library/movies`** / **`POST /api/library/series`** — Adds a title (`AddTitleRequest`: `{tmdb_id, tvdb_id, root_folder_id, quality_profile_id, monitored, tags, season_folder, search_on_add}`).
- **`PATCH /api/library/movies/:id`** / **`PATCH /api/library/series/:id`** — Updates monitoring, quality profile, tags, or root folder (`EditTitleRequest`).
- **`DELETE /api/library/movies/:id`** / **`DELETE /api/library/series/:id`** — Removes a title (`?delete_files=true&add_import_list_exclusion=false`).
- **`POST /api/library/movies/editor`** / **`POST /api/library/series/editor`** — Bulk-edits multiple title IDs (`BulkEditRequest`).
- **`DELETE /api/library/movies/editor`** / **`DELETE /api/library/series/editor`** — Bulk-deletes multiple title IDs (`BulkDeleteRequest`).
- **`PUT /api/library/series/:id/monitor`** — Updates monitoring at `"series"`, `"season"`, or `"episode"` scope (`MonitorRequest`).
- **`POST /api/library/movies/:id/search`** / **`POST /api/library/series/:id/search`** — Triggers an immediate automated release search & grab (`SearchRequest`: `{target, season?, episode?}`).
- **`POST /api/library/movies/:id/refresh`** / **`POST /api/library/series/:id/refresh`** — Refreshes TMDB/TVDB metadata and rescans the title's disk folder.
- **`POST /api/library/movies/:id/rename`** / **`POST /api/library/series/:id/rename`** — Normalizes media filenames to canonical naming rules.
- **`POST /api/library/movies/import`** / **`POST /api/library/series/import`** — Manual file/folder import (`ManualImportRequest`: `{folder, files, upgrade}`).
- **`DELETE /api/library/movies/files/:id`** / **`DELETE /api/library/series/files/:id`** — Deletes a specific linked `library_files` entry.
- **`POST /api/library/sync`** — Refreshes all monitored titles (`{"refreshed": <count>}`).

---

## 7. 1-Click Legacy \*arr Migration & Disk Scanner (`/api/library/migrate/arr*`, `/api/library/scan`)

### Preview Legacy Sonarr / Radarr Import

**`POST /api/library/migrate/arr/preview`**

Connects to an external Sonarr v3 or Radarr v3 server (via SSRF-guarded `net_guard`) and returns a dry-run inventory without modifying Flasharr's database.

```json
// Request
{
  "kind": "radarr",
  "url": "http://192.168.1.50:7878",
  "api_key": "legacy-radarr-api-key"
}

// Response (ArrMigratePreviewResponse)
{
  "app_name": "Radarr",
  "version": "5.14.0.9383",
  "root_folders": ["/data/media/movies"],
  "quality_profiles": 4,
  "tags": 3,
  "titles_count": 312,
  "monitored_count": 240,
  "episodes_count": 0,
  "files_count": 298
}
```

### Execute 1-Click Sonarr / Radarr Migration

**`POST /api/library/migrate/arr`**

Imports root folders, quality profiles, movies/series/episodes, existing on-disk file links (with prefix rewriting), and queues missing wanted jobs idempotently.

```json
// Request (ArrMigrateExecuteRequest)
{
  "kind": "sonarr",
  "url": "http://192.168.1.50:8989",
  "api_key": "legacy-sonarr-api-key",
  "path_mappings": [
    { "from": "/data/media/tv", "to": "/media/tv" }
  ],
  "monitored_only": false
}

// Response (ArrMigrateExecuteResponse)
{
  "root_folders_imported": 1,
  "profiles_imported": 3,
  "movies_imported": 0,
  "series_imported": 48,
  "episodes_imported": 1420,
  "files_linked": 1315,
  "wanted_queued": 105
}
```

### Existing-Disk Library Folder Scanner

**`POST /api/library/scan`**

Walks configured root folders (or an explicit `path`), parses release names, runs zero-`ffprobe` `MediaProbe` header checks, links existing `.srt`/`.ass` sidecars, and adopts matched titles into the embedded catalog.

```json
// Request (LibraryDiskScanRequest)
{
  "kind": "all",
  "path": "/media/movies"
}

// Response (LibraryDiskScanResponse)
{
  "movies_adopted": 84,
  "series_adopted": 0,
  "episodes_linked": 0,
  "files_adopted": 84,
  "subtitles_linked": 112,
  "skipped_existing": 12,
  "unmatched_files": [
    {
      "path": "/media/movies/home_video_clip.mkv",
      "kind": "movie",
      "reason": "No TMDB match found"
    }
  ]
}
```

---

## 8. Embedded \*arr Operations & Configuration (`/api/arr/*`)

All `/api/arr/*` endpoints accept an optional `?library=radarr` or `?library=sonarr` query parameter (`LibraryInstanceQuery`) to scope operations to movies or series; omitting `library` aggregates both embedded managers.

### Queue, History, Blocklist, Wanted & Tasks

- **`GET /api/arr/queue`** — Lists held delay-gate jobs and active acquisitions (`QueueListDto`).
- **`DELETE /api/arr/queue/:id`** — Removes a queue item.
- **`POST /api/arr/queue/grab/:id`** — Immediately bypasses a delay gate and dispatches a held release.
- **`POST /api/arr/queue/sweep`** — Sweeps completed/stale queue items (`{"removed": <count>}`).
- **`GET /api/arr/history`** — Lists grab, import, upgrade, and failure events (`HistoryListDto`).
- **`POST /api/arr/history/:id/failed`** — Marks a history release failed, adds its hash/URL to `blocklist`, and triggers immediate failover search.
- **`GET /api/arr/blocklist`** — Lists blocklisted releases (`BlocklistDto`).
- **`DELETE /api/arr/blocklist/:id`** — Unblocks one release.
- **`DELETE /api/arr/blocklist`** — Clears the blocklist (`{"removed": <count>}`).
- **`GET /api/arr/wanted/missing`** — Monitored movies and episodes with no file (`WantedListDto`).
- **`GET /api/arr/wanted/cutoff`** — Monitored titles below their quality or custom-format cutoff (`WantedListDto`).
- **`POST /api/arr/wanted/search`** — Triggers batch wanted search (`{"cutoff": false}` for missing, `{"cutoff": true}` for cutoff-unmet).
- **`GET /api/arr/disk-space`** — Free and total bytes per configured library root folder (`DiskSpaceListDto`).
- **`GET /api/arr/health`** — Library health warnings (`HealthListDto`, e.g., missing root folders or indexers).
- **`GET /api/arr/status`** — Embedded manager version/runtime metadata (`InstanceStatusListDto`).
- **`GET /api/arr/tasks`** — Lists the 5 supervised `EmbeddedArrScheduler` automation tasks with `interval`, `last_execution`, and `next_execution` (`TaskListDto`).
- **`POST /api/arr/tasks/run`** — Runs a named scheduler task immediately (`{"task_name": "rss_sync"}`).

### Profiles, Root Folders, Tags & Collections

- **`GET /api/arr/config/root-folders`** / **`POST /api/arr/config/root-folders`** (`{"path": "/media/movies"}`) / **`DELETE /api/arr/config/root-folders/:id`**
- **`GET /api/arr/config/quality-profiles`** / **`POST /api/arr/config/quality-profiles`** / **`DELETE /api/arr/config/quality-profiles/:id`** — Manage seeded (`Standard 1080p`, `Ultra-HD 4K`, `Vietnamese VIP Preferred`) and custom profiles, including `VietDub`, `VietSub`, `Dolby Vision`, `HDR10+`, `HDR`, `AV1`, `HEVC`, and `Atmos` weights.
- **`GET /api/arr/config/delay-profiles`** / **`POST /api/arr/config/delay-profiles`** / **`DELETE /api/arr/config/delay-profiles/:id`**
- **`GET /api/arr/config/tags`** / **`POST /api/arr/config/tags`** (`{"label": "anime"}`) / **`PUT /api/arr/config/tags/:id`** / **`DELETE /api/arr/config/tags/:id`**
- **`GET /api/arr/config/collections`** / **`PUT /api/arr/config/collections/:id`** / **`PUT /api/arr/config/collections`**

---

## 9. Embedded Bazarr-lite Subtitles & MediaProbe (`/api/subtitles/*`)

Inspects pure-Rust `MediaProbe` container stream headers (`Matroska`/`WebM`/`MP4`/`MPEG-TS`/`AVI`) and searches, ranks, and downloads Vietnamese (`vi`) and English (`en`) `.srt`/`.ass` sidecar subtitles via `OpenSubtitles`, `Subdl`, and zero-key `Podnapisi`.

### Connect External Bazarr to Sonarr-lite and Radarr-lite

Flasharr provides a read-only Sonarr/Radarr REST subset for Bazarr (contract checked against [Bazarr v1.6.3](https://github.com/morpheus65535/bazarr/tree/v1.6.3/bazarr)). Bazarr reads Flasharr's embedded Library directly; no separate Sonarr or Radarr is required. Keep the existing **Bazarr provider** in Flasharr for the reverse direction (subtitle search/download).

1. As a Flasharr admin, call `POST /api/arr/bazarr/key` with your Flasharr session or `X-Api-Key` header. Copy the returned `api_key` into Bazarr only. This creates or rotates a separate read token. `DELETE /api/arr/bazarr/key` revokes it. Builtin or hybrid Flasharr auth mode required.
2. In Bazarr, set both integrations to the Flasharr host and port (e.g. `192.168.1.112`, `8686`). Use these **Base URL** values and the same read token in both **API Key** fields:

   | Bazarr settings | Base URL |
   |---|---|
   | Sonarr | `/api/arr/sonarr` |
   | Radarr | `/api/arr/radarr` |

   Run **Test**, then save. Use a private network or TLS. Bazarr's native client passes its scoped token as `apikey`; redact query strings from intermediary access logs. The Flasharr admin key is not accepted by these catalog endpoints.
3. Mount the same media in Bazarr. If the paths differ, add a path mapping for each root, e.g. `/data/media/tv` and `/data/media/movies`. Bazarr needs read access to the video and write access to its directory to save subtitles. Flasharr supplies paths, not video files.
4. Leave **Sync Only Monitored** off for catalogs that include unmonitored titles. In Bazarr **System → Tasks**, run **Sync with Sonarr** and **Sync with Radarr**. Assign the desired subtitle language profile (e.g. Vietnamese and English), enable Subsource, then try Manual Search on an imported episode. Ongoing updates use Bazarr's scheduled REST sync, not SignalR. If both integrations use Flasharr, `NO_SIGNALR=true` disables unnecessary hub reconnects.

`GET /api/v3/history` under either compatibility base returns an empty grab-history page. Bazarr can continue subtitle search when no `nzbInfoUrl` is available; this is not the Flasharr activity history.

> [!WARNING]
> Back up Bazarr before replacing an existing Sonarr/Radarr source. Bazarr can remove entries absent from the new catalog or associate old records with different IDs. Verify in a separate Bazarr instance if the previous catalog must be preserved.

### Inspect File Streams & Linked Subtitles

**`GET /api/subtitles/file/:file_id`**

Returns `FileMediaTracksResponse`:

```json
{
  "file_id": 42,
  "relative_path": "The Matrix (1999)/The.Matrix.1999.2160p.BluRay.REMUX.HEVC.Atmos.mkv",
  "size_bytes": 58421903360,
  "quality_name": "Remux-2160p",
  "probe": {
    "container": "matroska",
    "video_tracks": [
      { "codec": "HEVC", "width": 3840, "height": 2160, "hdr_hint": "Dolby Vision" }
    ],
    "audio_tracks": [
      { "codec": "TrueHD Atmos", "channels": 8, "language": "en", "title": "English Atmos 7.1" }
    ],
    "subtitle_tracks": [
      { "codec": "SubRip", "language": "en", "title": "English", "forced": false, "hearing_impaired": false }
    ]
  },
  "subtitles": [
    {
      "id": 7,
      "file_id": 42,
      "language": "vi",
      "format": "srt",
      "path": "/media/movies/The Matrix (1999)/The.Matrix.1999.2160p.BluRay.REMUX.HEVC.Atmos.vi.srt",
      "provider": "subdl",
      "score": 285,
      "hearing_impaired": false,
      "forced": false,
      "created_at": 1765900000000
    }
  ]
}
```

### Search Ranked Subtitle Candidates

**`POST /api/subtitles/search`**

- Request (`SubtitleSearchRequest`): `{file_id?, movie_id?, series_id?, season?, episode?, languages?: ["vi", "en"], include_hearing_impaired?: false}` (defaults to `["vi", "en"]` when `languages` is omitted).
- Response (`SubtitleCandidateDto[]`): Ranked candidates with deterministic `score` and `breakdown` (`{hash_bonus, episode_bonus, release_overlap_bonus, format_bonus, hearing_impaired_adjustment, forced_penalty, popularity_bonus}`).

### Download a Chosen Subtitle Sidecar

**`POST /api/subtitles/download`**

- Request (`SubtitleDownloadRequest`): `{file_id, provider, download_id, language, hearing_impaired?, release_name?, format?, forced?}`.
- Writes `<video_stem>.<lang>.<ext>` alongside the media file, records it in `library_subtitles`, and returns `SubtitleRecordDto`.

### Automatic `VI`/`EN` Subtitle Ensure

**`POST /api/subtitles/auto/:file_id`**

- Request (`SubtitleAutoRequest`, optional fields): `{"languages": ["vi", "en"], "force": false, "include_hearing_impaired": false}`.
- Checks `MediaProbe` embedded tracks first (`already_embedded`), then existing sidecars (`already_sidecar`), and downloads the highest-scoring external candidate only for missing languages (`downloaded` or `missing`). Returns `SubtitleEnsureOutcomeDto[]`.

---

## 10. Media Discovery & Image Proxy (`/api/discovery/*`, `/api/images/*`)

Enriches TMDB / TVDB metadata with live embedded library membership (`library`) and active `acquisition_state`.

- **`GET /api/discovery/trending`** — Trending movies and series (`DiscoveryPageDto`).
- **`GET /api/discovery/popular`** — Popular movies and series (`DiscoveryPageDto`).
- **`GET /api/discovery/discover`** — Filtered genre/year/sort browse (`DiscoveryPageDto`).
- **`GET /api/discovery/search`** — Multi-title metadata search (`?q=...&page=1`).
- **`GET /api/discovery/movie/:id`** — Full movie details, cast/keywords, release dates, and collection link (`DiscoveryDetailDto`).
- **`GET /api/discovery/series/:id`** — Full series details, seasons, ratings, and TVDB/IMDb IDs (`DiscoveryDetailDto`).
- **`GET /api/discovery/series/:id/season/:season`** — Episode list and synopses for one season (`DiscoverySeasonDetailDto`).
- **`GET /api/discovery/related/:kind/:id`** — Recommendations / similar titles (`kind`: `movie` | `series`).
- **`GET /api/discovery/tv/resolve/:id`** — Resolves canonical TVDB ↔ TMDB series route identifiers (`TvResolutionDto`).
- **`GET /api/discovery/calendar`** — Upcoming discovery release calendar (`DiscoveryCalendarDto`).
- **`GET /api/discovery/collection/:id`** — TMDB movie collection header and parts (`DiscoveryPageDto`).
- **`GET /api/images/:size/*path`** — Authenticated, SSRF-safe TMDB poster/backdrop caching proxy (e.g., `/api/images/w500/abc123.jpg`).

---

## 11. System Diagnostics (`/api/system/logs`, `/api/system/storage`)

### In-Memory Server Log Ring Buffer

**`GET /api/system/logs`**

Reads recent structured `tracing` events from the server's in-memory ring buffer with automatic credential/URL redaction.

- **Query Parameters (`SystemLogsQuery`):**
  - `level` (optional): Minimum severity filter — `ERROR`, `WARN`, `INFO`, or `DEBUG` (case-insensitive).
  - `limit` (optional): `1..=1000` (default `200`).
  - `search` (optional): Case-insensitive substring match across `target` and `message`.
- **Response (`LogEntryDto[]`):**
  ```json
  [
    {
      "timestamp_ms": 1765900123456,
      "level": "INFO",
      "target": "flasharr_server::bootstrap::wiring",
      "message": "plugin instances loaded instances=6"
    }
  ]
  ```

### Root Filesystem Storage Readouts

**`GET /api/system/storage`**

Inspects disk capacity (`statvfs`) for `download_root`, `movies_root`, and `series_root` (falling back to the nearest existing ancestor directory when a configured folder has not been created yet).

- **Response (`StoragePathDto[]`):**
  ```json
  [
    {
      "key": "download_root",
      "label": "Downloads",
      "path": "/media/downloads",
      "resolved_path": "/media/downloads",
      "configured": true,
      "exists": true,
      "total_bytes": 4000787030016,
      "free_bytes": 1820441120768,
      "available_bytes": 1619982458880
    }
  ]
  ```
