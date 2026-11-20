# 0016. Rich media detail endpoints for recovery UI

## Status

Accepted.

## Context

The recovery/2026-09-02 frontend UI has been ported onto the v2 backend
(commit `7f10bb9`). The recovery movie, TV, collection and smart-search
pages read ~40 TMDB fields that the current v2 `DiscoveryDetailDto` and
`MediaDetails` do not carry. The TMDB client also lacks several
`append_to_response` values and has no season-endpoint method.

The current v2 detail surface (`DiscoveryDetailDto` wrapping
`DiscoveryItemDto` + `aliases` + `Vec<SeasonDto>`) was designed for the
minimal M7 browsing flow: cards with poster, title, year, rating and
library state. The recovery UI needs the full TMDB detail shape that the
legacy backend proxied through `/api/tmdb/*`.

Recovery also calls three arr-proxy endpoints (`/api/arr/series`,
`/api/arr/movies`, `/api/arr/episodes`, `POST /api/arr/series/add`,
`POST /api/arr/movies/add`) and a smart-search endpoint
(`POST /api/search/smart`) that v2 does not serve. Those are the subject
of a separate task (M9-10 rewire), not this ADR.

## Decision

### 1. Extend `MediaDetails` with recovery-required fields

Add these fields to the `MediaDetails` port trait output (and the
underlying TMDB/TVDB models):

| Field | Type | Source | Used by |
|---|---|---|---|
| `tagline` | `Option<String>` | TMDB `tagline` | movie/tv hero |
| `runtime` | `Option<u32>` | TMDB `runtime` / `episode_run_time[0]` | movie/tv stats |
| `status` | `Option<String>` | TMDB `status` | action panel |
| `revenue` | `Option<u64>` | TMDB `revenue` | movie stats |
| `budget` | `Option<u64>` | TMDB `budget` | movie stats |
| `original_language` | `Option<String>` | TMDB `original_language` | stats |
| `genres` | `Vec<Genre>` (id+name) | TMDB `genres[]` | badges |
| `keywords` | `Vec<Keyword>` (id+name) | TMDB `keywords.keywords[]` / `keywords.results[]` | tags strip |
| `external_ids` | `ExternalIds` | TMDB `external_ids` | IMDb links, TVDB resolve |
| `belongs_to_collection` | `Option<CollectionRef>` | TMDB `belongs_to_collection` | collection banner |
| `release_dates` | `Vec<ReleaseDate>` | TMDB `release_dates.results[]` | US certification, theatrical/digital/physical dates |
| `content_ratings` | `Vec<ContentRating>` | TMDB `content_ratings.results[]` | US TV rating |
| `number_of_seasons` | `Option<u32>` | TMDB `number_of_seasons` | TV stats |
| `number_of_episodes` | `Option<u32>` | TMDB `number_of_episodes` | TV stats |
| `episode_run_time` | `Vec<u32>` | TMDB `episode_run_time` | TV stats |
| `seasons` | `Vec<SeasonInfo>` (extended) | TMDB `seasons[]` — add `name`, `overview`, `poster_path`, `air_date` | season selector |

`Genre`, `Keyword`, `ExternalIds`, `CollectionRef`, `ReleaseDate`,
`ContentRating` are new structs added to `core/src/ports/metadata.rs`.

### 2. Add TMDB client method for season details

`TmdbClient::season_details(series_tmdb_id, season_number)` calling
`GET /tv/{id}/season/{season_number}`. Response model `SeasonDetails`
with `episodes: Vec<Episode>` where `Episode` has `id`, `name`,
`overview`, `still_path`, `air_date`, `episode_number`, `season_number`,
`vote_average`.

The port-level `MetadataProvider::season_details` method and its `SeasonDetails`/
`EpisodeInfo` return types are covered by this ADR (per ADR 0008's rule for new
port methods): it has a default `Unavailable` body so only TMDB implements it.

### 3. Extend append_to_response

| Endpoint | Current | New |
|---|---|---|
| movie_details | `alternative_titles,external_ids` | `alternative_titles,external_ids,keywords,release_dates` |
| series_details | `alternative_titles,translations,external_ids` | `alternative_titles,translations,external_ids,keywords,content_ratings` |

### 4. New route: TV route resolve

`GET /api/discovery/tv/resolve/:id` — accepts either a TMDB id or a
TVDB id. When the id matches a known TVDB id (via TMDB `/find`), returns
`{canonical_tvdb_id, legacy_tmdb_id, is_canonical_tv_route}`. When the
id is already a TMDB id with a known TVDB mapping, returns the same
shape with `is_canonical_tv_route: false`. Returns 404 when neither
mapping exists.

Implementation: try TMDB `find` with `external_source=tvdb_id` first; if
no result, try `find` with `external_source=imdb_id` (not needed —
recovery only sends TVDB or TMDB); fall through to treating the id as a
TMDB id and looking up the TVDB id from `external_ids`.

### 5. Extend detail DTOs

`DiscoveryDetailDto` gains all new `MediaDetails` fields as flat DTO
fields (snake_case). A new `SeasonDetailDto` replaces the minimal
`SeasonDto`, carrying `name`, `overview`, `poster_path`, `air_date`
alongside `number` and `episode_count`.

A new `EpisodeDetailDto` is added for the season-detail endpoint
response.

### 6. Images route rename (no ADR needed, already exists)

Recovery calls `/api/tmdb/image/:size/:path`. V2 serves
`/api/images/:size/*path` (ADR 0008). The rewire (M9-10) adapts the
frontend helper `getPosterUrl`/`getBackdropUrl` to point at `/api/images/`
instead of adding a redirect.

### 7. Port trait change scope

The `MetadataProvider::details` return type `MediaDetails` gains fields
(§1). Every provider must produce them; providers that cannot fill a
field return `None`/empty. The TMDB provider fills everything; TVDB
fills `external_ids` (via its own id mapping) and `seasons` (via its
episodes endpoint); the arr metadata providers (Sonarr, Radarr lookup)
fill nothing beyond what they already produce.

This is a **non-breaking additive change** to the port trait — no
existing field is removed or renamed.

## Consequences

### Positive

- Recovery movie/tv/collection detail pages render with full data.
- TMDB client becomes feature-complete for the recovery surface.
- Season details available for episode lists.
- TV route resolve preserves the TVDB-canonical URL scheme.

### Negative

- TMDB API calls for details grow in response size (keywords and
  release_dates are large payloads). Cache TTL stays at 24h so the
  network cost is amortised.
- `MediaDetails` grows from ~10 to ~25 fields. Still well within the
  400-line function limit for the mapper.

### Neutral

- No breaking change to the existing `/api/discovery/movie/:id` or
  `/api/discovery/series/:id` response shape — fields are additive.
- The collection endpoint (`/api/discovery/collection/:id`) already
  returns the full collection; no change needed.
- Smart-search and arr-proxy endpoints are out of scope (M9-10).

## Migration

None. The new fields are all `Option`/default-empty, so existing clients
see the same responses plus new fields they ignore.

## Test plan

1. TMDB provider contract test: `movie_details` fixture includes
   keywords, release_dates, belongs_to_collection, tagline, runtime —
   asserts they are parsed and mapped.
2. TMDB provider contract test: `series_details` fixture includes
   keywords, content_ratings, episode_run_time — asserts mapping.
3. TMDB client unit test: `season_details` parses a fixture and returns
   all episode fields.
4. Server integration test: `GET /api/discovery/movie/:id` returns the
   new fields in the JSON.
5. Server integration test: `GET /api/discovery/tv/resolve/:id` with a
   known TVDB id returns `is_canonical_tv_route: true`; with a known
   TMDB id returns `is_canonical_tv_route: false` plus the TVDB id.
6. URL test: `API_BASE.join("tv/550/season/1")` preserves `/3/`.
