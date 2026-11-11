# Flasharr audit findings

Audit of `recovery/2026-09-02` at `1d97f27`, done 2026-11-10. This file is evidence only. The plan is in `REFACTOR_PLAN.md`.

How to read it: **Measured** numbers came from commands run on this checkout. **Inference** is labelled where a conclusion was drawn without reading every call site. Paths are relative to `backend/src` (which becomes `backend-legacy/src` after task M0-1) or to `frontend/src`.

## 1. Snapshot

| Area | Measured |
|---|---|
| Backend | 113 Rust files, 65,887 lines, 185 `.route(` registrations |
| Frontend | 116 Svelte files and 39 TS files, 45,435 lines |
| core-ui | Local UI kit, 3,732 lines, version `0.0.0-recovered` |
| Backend tests | 527 test attributes, all inline. `cargo test` does not compile |
| Frontend tests | None. No eslint, prettier, vitest or playwright config |
| CI | Builds and publishes the Docker image only. No check, lint or test job |
| `cargo check` | Passes with 135 warnings |

## 2. Reasons to refactor

Each reason has an ID that the tasks in section 5 refer to.

### Safety net

- **R1. The test suite cannot run.** `cargo test` fails with 4 errors: `src/torbox/client.rs:654,678,697,715` use `include_str!` on fixtures under `backend/tests/fixtures/torbox/`, and that directory is not in the repo. None of the 527 tests can run until this is fixed.
- **R2. CI does not check anything.** `.github/workflows/docker-publish.yml` only builds the image. A change that breaks compilation of tests, or type checking of the frontend, is published anyway.
- **R3. Some tests assert on source text.** `api/indexer.rs:1478`, `api/search.rs:2690` and `api/smart_search.rs:3025` read their own source file with `include_str!`. Inference: these break as soon as the files are split, so they have to be handled before the splits.
- **R4. The running app cannot say which commit it is.** `/api/health` reports `1.0.0` and the image built here carries no revision label, because the build args `VERSION` and `VCS_REF` were not passed. Verifying the last deploy needed an image ID comparison.

### Security

- **R5. Search, TMDB and discovery routes have no auth layer.** `main.rs:540-543` nests `/api/search`, `/api/tmdb`, `/api/discovery` and `/api/discover` outside the protected router. Inference: anyone who can reach port 8484 can run searches that use the stored Fshare, TMDB and indexer credentials.
- **R6. Setup routes stay open until the first user exists, and one of them returns the indexer API key** (`api/auth.rs:260-272`, `api/setup/handlers.rs:458-469`).
- **R7. Passwords are stored in plain text.** `fshare_password` and `qbittorrent_password` go into the `settings` table through `save_setting` (`providers/fshare/accounts.rs:118`, `api/settings.rs:1750`). Only Stremio add-on URLs are AES-GCM encrypted.
- **R8. Smaller auth weaknesses.** The API key is compared with `==` (`api/auth.rs:252`) and accepted as a query parameter (`:289`). Login throttling keys on `x-forwarded-for` (`:394`). The CORS origin list is hardcoded and includes two LAN addresses of this homelab (`main.rs:573-578`).

### Backend structure

- **R9. Nine files hold 45% of the backend.** `db/sqlite.rs` 6,034 lines and 189 functions, `downloader/orchestrator.rs` 5,487, `api/smart_search.rs` 3,635, `api/search.rs` 3,612, `providers/fshare/folder_cache.rs` 2,829, `api/indexer.rs` 2,687, `api/settings.rs` 2,231, `arr/client.rs` 1,742, `api/downloads.rs` 1,702. Single functions run to 839 lines (`process_task_static`), 826 (`handle_tv_search_until`), 686 (`add_download_with_metadata`) and 420 (`Db::init`).
- **R10. Layering runs backwards.** Lower layers import from the HTTP layer: `db` imports `api` (6 times), `sources` imports `api` (7), `websocket` imports `api` (10), and `downloader`, `torrent`, `torbox`, `utils`, `providers` and `arr` each import it too. The imported items are domain types and helpers that live in handler files, for example `api::downloads::DisplayRowRef`, `api::downloads::BatchSummary`, `api::settings::validate_api_key`, `api::search::TorrentInspectionSummary`. `db` also imports `stremio`, `downloader` and `torrent`.
- **R11. The service layer is mostly bypassed.** `api` references `services` 3 times, against `stremio` 70, `torrent` 56, `sources` 46 and `db` 30. Handlers in seven `api` files build or call `reqwest` directly.
- **R12. Blocking database calls run on async runtime threads.** `Db` has 107 sync and 27 async public functions. All 28 `spawn_blocking` calls are inside `db/sqlite.rs`. In `api/`, 41 call sites use sync `state.db.*` methods and 2 use the `_async` ones. The auth middleware does this on every request (`api/auth.rs:247-251`).
- **R13. Schema changes are ad hoc.** `Db::init` is a 420-line function with 46 `ALTER TABLE` statements and no version tracking. A `schema_migrations` table exists, but only in `db/acquisition.rs:106`.
- **R14. Error handling has four shapes.** 81 handlers return a bare `StatusCode`, about 30 return a `(StatusCode, ...)` tuple, there are 61 `json!` bodies in `api/`, and some handlers return HTTP 200 with `success: false`. The typed `FlasharrError` with `IntoResponse` exists but is used in 3 files; `anyhow` appears 414 times.
- **R15. No shared HTTP client or timeout policy.** 56 `reqwest::Client` construction sites, 167 literal `Duration::from_secs/millis` sites, and `www.fshare.vn` written out 76 times.
- **R16. Dead weight.** 135 compiler warnings. `tower`, `tokio-tungstenite` and `thiserror` are declared and not referenced in `src`. `tokio`'s `test-util` feature is in normal dependencies. `backend/static` is a committed, stale frontend build that the Docker build ignores. `backend/package.json` declares only `ws` (purpose not verified). There are two config examples that disagree (`config.toml.example`, `config.example.toml`) and two env examples that disagree.
- **R17. Routing is scattered and duplicated.** Routers live in `providers/fshare/folder.rs`, `providers/fshare/accounts.rs` and `torrent/qbittorrent.rs` as well as `api/`. The same router is mounted at `/api/discovery` and `/api/discover`.

### Frontend structure

- **R18. No API client.** 121 `fetch(` call sites: 79 in stores, 16 in components, 16 in routes, 10 in services. Header building is a private function inside `stores/downloads.svelte.ts:387`, and `ApiResponse<T>` is defined in that store too.
- **R19. API types live inside stores.** The only shared types file is `lib/types/tmdb.ts` at 21 lines. There are 109 `any` usages.
- **R20. Half of the component code is CSS, and half of the colours bypass the tokens.** `<style>` blocks total 18,544 of 37,610 `.svelte` lines. There are 1,125 hex and 571 `rgb()/rgba()` literals against 1,338 `var(--...)` uses. Tailwind 4 is installed and effectively unused.
- **R21. Oversized pages.** `routes/settings/+page.svelte` is 2,540 lines covering five tabs, with three near-identical Sonarr, Radarr and Prowlarr form groups (`:539-657`). `routes/+page.svelte` is 1,467, `collection/[id]` 1,237, `movie/[id]` 1,156. `tv/[id]` is already decomposed into `media/*` components and the other detail pages are not.
- **R22. Duplicates.** Two diverged local `MediaCard.svelte` files (740 and 555 lines) plus an unused one in core-ui. Byte formatters are defined five times. `TorrentDetailModal` and `TorrentDetailsModal` are different components.
- **R23. Two store styles.** Components are fully on Svelte 5 runes (0 legacy syntax). Stores are split: seven Svelte 4 store files and six rune classes, with a compatibility shim in `downloads.svelte.ts:1272-1297`.
- **R24. Unused code.** `StatCard.svelte` and `HeroSpeed.svelte` are imported nowhere. core-ui exports `MediaCard`, `MediaShelf`, `createToastStore` and text utilities that the frontend does not use.

### Build and release

- **R25. Two Dockerfiles that differ in user ID and entrypoint** (`Dockerfile` uses UID 911 and an entrypoint, `Dockerfile.production` uses UID 1000 and none), plus three compose files.
- **R26. The image built here is 204 MB against 63 MB for the previous one.** Cause not verified.

## 3. Findings that shaped the rewrite decision

These were measured after the first audit, while reviewing the target architecture.

### Abstractions that exist today

- **R27. Three abstraction traits, two of them with one implementation.** `HostHandler` (`hosts/base.rs:39`, 13 methods, implemented only by Fshare, 4 `dyn` uses), `AvailabilityProvider` (`debrid/mod.rs:77`, implemented only by TorBox) and `TaskState` (11 state structs). There is no trait for a search source or a download client.
- **R28. Source dispatch is an enum match tied to the HTTP layer.** `sources::materialize_download` (`sources/mod.rs`) takes `Arc<AppState>` and returns `axum::http::StatusCode`.
- **R29. The engine knows about TorBox by string comparison** (`downloader/orchestrator.rs:1842`, `:3319`).
- **R30. The internal engine is single-stream with `Range` resume** (`downloader/engine_simple.rs:181-308`, 313 lines, 0 tests). It is not segmented, although `HostHandler` declares segment capabilities.
- **R31. qBittorrent is tracked by polling** `/api/v2/sync/maindata` with an incremental `rid` (`torrent/instance_manager.rs:209`), minimum 2 seconds per instance. No webhook receiver for qBittorrent exists.
- **R32. Five separate broadcast channels** carry state (`main.rs:223-224`, `downloader/events.rs:86`, `torrent/instance_manager.rs:85`, `downloader/orchestrator.rs:486`). The frontend never sends over the websocket: the only `send` call is the wrapper itself (`stores/websocket.ts:161`).
- **R33. 18 tables**: `accounts`, `activity_events`, `app_sessions`, `app_users`, `downloads`, `folder_cache_items`, `folder_cache_media_index`, `folder_cache_meta`, `folder_modified_meta`, `folder_tmdb_map`, `folder_tmdb_negative_cache`, `media_episodes`, `media_items`, `qbit_instances`, `qbit_torrents`, `schema_migrations`, `settings`, `stremio_addons`.

### What is worth porting

Modules with no reference to `AppState`, `axum` or the database, which makes them portable as they are:

| Module | Lines | Tests |
|---|---|---|
| `utils/smart_tokenizer.rs` | 1,143 | 5 |
| `utils/parser.rs` | 624 | 0 |
| `utils/title_matcher.rs` (one `crate::api` import) | 492 | 0 |
| `utils/search_scoring_tests.rs` | 326 | 14 |
| `utils/unified_scorer.rs`, `batch_utils.rs`, `status_utils.rs` | 507 | 13 |
| `torrent/evidence.rs`, `info_hash.rs`, `metainfo.rs`, `state.rs` | 1,220 | 20 |
| `debrid/mod.rs`, `selection.rs`, `restart.rs` | 553 | 2 |
| `downloader/error_classifier.rs` | 422 | 6 |
| `downloader/artifact_placement.rs`, `path_builder.rs` | 480 | 5 |
| `stremio/parser.rs`, `season_discovery.rs`, `season_pack.rs` | 960 | 15 |

Provider clients that hold external-API knowledge:

| Module | Lines | Tests | Coupling to remove |
|---|---|---|---|
| `providers/fshare/host.rs` | 1,585 | 0 | 1 database reference |
| `providers/fshare/folder_cache.rs` | 2,829 | 24 | 2 database references |
| `torrent/qbittorrent.rs` | 1,535 | 24 | 3 `axum` references (it also holds a router) |
| `arr/client.rs` | 1,742 | 0 | 1 `crate::api` import |
| `torbox/client.rs` | 788 | 20 | 1 `crate::api` import; its fixtures are missing |
| `stremio/client.rs`, `service.rs`, `registry.rs` | 1,535 | 27 | 1 database reference |
| `services/tmdb_service.rs`, `tvdb_service.rs` | 689 | 6 | none |

Protocol emulation, the best-tested part: `api/indexer.rs` (2,687 lines, 51 tests, of which 33 exercise the indexer; correction from `specs/emulation.md`, 2026-11-11) and `api/sabnzbd.rs` (965 lines, 2 tests; modes `addurl`, `addfile`, `queue`, `history`, `qstatus`).

The parts with the weakest case for keeping: `downloader/orchestrator.rs` (5,487 lines, 20 tests), `api/search.rs` and `api/smart_search.rs` orchestration, `db/sqlite.rs`.

### qui (github.com/autobrr/qui), read at commit `6d95a4c`

- Go backend (1,014 `.go` files) with a React 19 and TanStack frontend. Licence GPL-2.0-or-later; Flasharr is MIT.
- Features listed in its README: multi-instance, cross-seed, automations, backups and restore, reverse proxy.
- It syncs through `autobrr/go-qbittorrent`'s `SyncManager` (maindata), and pushes updates to the UI with server-sent events (`internal/api/sse/manager.go`).
- Design records worth reading: ADR 0005 (consumers declare narrow interfaces over the sync manager), 0014 and 0043 (the server owns torrent sort and filter), 0031 (a view joins or leaves an open stream without reopening it), 0040 (every API route declares an API key permission).

