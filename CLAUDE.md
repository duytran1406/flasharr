# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) and AI engineering agents when working in this repository.

## What this is

**Flasharr v3.0.0 (Final Form)** is a self-contained, single-binary / single-container media acquisition engine, multi-segment HTTP + native BitTorrent downloader, and embedded \*arr library suite built with a 5-crate hexagonal Rust workspace, Svelte 5 (SvelteKit static SPA + `@media-set/core-ui`), and `STRICT` SQLite in Docker.

Zero external Sonarr, Radarr, Prowlarr, Bazarr, Unpackerr, or qBittorrent containers are required:
- **Dual Embedded Downloaders:** `1..16`-worker segmented HTTP Range engine (`FSRG` `.segrecord` crash-resume) for Fshare VIP, TorBox cached debrid, and direct HTTP/DDL hosting (`http_host`) + embedded `librqbit` v9.1.0 native BitTorrent (`bt.rs`).
- **Embedded Radarr-lite & Sonarr-lite:** 15-table `STRICT` SQLite catalog (`0006_embedded_arr.sql`), in-process `EmbeddedLibraryManager` (`Movie` + `Series`), `Fshare VIP -> TorBox -> Direct HTTP -> Native BitTorrent` automated priority, `Vietnamese VIP Preferred` (`VietDub`/`VietSub`/DV/HDR) quality profiles & safe upgrades, 5 supervised `TaskSupervisor` automation loops, 1-click legacy Sonarr/Radarr migrator (`/api/library/migrate/arr*`), and existing-disk library scanner (`/api/library/scan`).
- **Embedded Prowlarr-lite & 5 Public Trackers:** Direct Torznab/Newznab/RSS (`torznab`), Fshare 6,178-folder FTS5 catalog (`fshare_folder_list.txt`), Stremio addons, `Nyaa`, `SubsPlease`, `YTS`, `EZTV`, `1337x` (`x1337`), and optional Prowlarr sync.
- **Post-Download Pipeline:** Pure-Rust Unpackerr-lite (`.zip` + stored RAR4/RAR5 extraction), `<1 ms` zero-`ffprobe` `MediaProbe` (MKV `EBML` & MP4 `ISO-BMFF` track verification + executable guard), Bazarr-lite (`vi` + `en` `.srt`/`.ass` subtitles via `OpenSubtitles`, `Subdl`, and zero-key `Podnapisi`), and targeted Jellyfin/Emby media-server refresh webhooks.
- **M10 Authentication (`ADR-0015`):** `FLASHARR_AUTH_MODE` supporting `builtin` (`flasharr_session` cookie + header API keys), `trusted_proxy` (CIDR-verified Authelia/Authentik `Remote-User` SSO), and `hybrid`.

> **Deleted Legacy Subsystems (Enforced by CI):** `backend-legacy/`, external `backend/crates/providers/src/arr`, loopback emulation (`backend/crates/server/src/emulation`), and `backend/crates/server/src/http/routes/library.rs` were hard-deleted in Milestone 4. `scripts/check-architecture.sh` (`check_deleted_subsystems`) fails immediately if any of them reappear.

Read in this order before non-trivial work: `docs/refactor/ARCHITECTURE.md`, the ADR your change touches in `docs/refactor/adr/`, `docs/api-reference.md`, and `docs/websocket-protocol.md`.

## How to work here

Four rules, in this order. They favour care over speed; for a one-line fix, use judgment.

1. **Think before you code.** Say what you are assuming. If a task can be read two ways, pick the reading the spec or ADR supports and write the choice down; if the spec contradicts itself or the task, stop and report it instead of choosing silently.
2. **Do the simplest thing that meets the task.** No option, abstraction, feature or error path the task does not need. A small task that grows past a couple of hundred lines means you misread it.
3. **Touch only what the task names.** Every changed line traces to the task. Do not tidy neighbouring code. Shared files (`bootstrap/wiring.rs`, `http/routes/mod.rs`, `http/state.rs`, `http/dto/mod.rs`) get added lines only. If you notice unrelated dead code, mention it; do not delete it.
4. **Define done as something you can run.** Every task ends with a command whose output proves it: `scripts/check-all.sh` (add `--frontend` when `frontend/` or `core-ui/` changed), a named test, or `node scripts/e2e/final-form-e2e.mjs`. For a bug, write the failing test first. Paste the output; "it should work" is not a result.

### Stop and ask before

- touching any production host, container, or database;
- changing a frozen port (`docs/refactor/adr/0008-ports.md`), adding a port, adding a dependency the task does not name, or editing an already-numbered SQL migration;
- deleting a branch, worktree, file or data that you did not create;
- anything involving live credentials (reading production secrets or `.env` files is never allowed).

## Commands

Backend, from `backend/`:

```bash
cargo build --workspace
cargo test --workspace
cargo test -p flasharr-store                       # one crate
cargo test -p flasharr-core --test release_parsing # one integration test file
cargo test -p flasharr-engine transfer::resume     # filter by test path
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --check
```

Frontend, from `frontend/`:

```bash
npm run dev        # vite dev, proxies /api and /api/ws to localhost:8484
npm run build
npm run check      # svelte-check
npm run lint       # eslint + prettier --check
npm test           # vitest run; single file: npx vitest run src/lib/api/client.test.ts
npm run format
```

`core-ui/` is a separate npm package (`@media-set/core-ui`), linked by `file:../core-ui`. Run `npm ci` in `core-ui/` before `frontend/` — the frontend build needs its `node_modules` for `animejs`.

Repo root quality & E2E gates:

```bash
scripts/check-all.sh                   # backend fmt, clippy, tests, ts-rs check, architecture guard
scripts/check-all.sh --frontend        # the same plus frontend check, lint, build, and vitest
scripts/check-architecture.sh          # boundary & deleted-subsystem guards, run before each commit
scripts/check-architecture.test.sh     # self-test of check-architecture.sh
scripts/generate-api-types.sh          # regenerate frontend/src/lib/api/generated/
scripts/generate-api-types.sh --check  # CI's ts-rs staleness check
scripts/check-architecture.sh --write-allowlists   # only to shrink allowlists, never to grow them
node scripts/e2e/final-form-e2e.mjs    # live compiled-binary HTTP + /api/ws + filesystem E2E suite
```

Codebase intelligence (`.codemaps/` Graphify & CocoIndex CLIs, when present locally):

```bash
.codemaps/graphify/update_graph.sh
.codemaps/graphify/query_graph.py stats
.codemaps/graphify/query_graph.py callers fetch_checked --depth 2

.codemaps/cocoindex/update_index.sh
.codemaps/cocoindex/query_map.py routes --branch current --subsystem backend
.codemaps/cocoindex/query_map.py search "EmbeddedLibraryManager" --subsystem backend
```

Run the server locally: `cargo run -p flasharr-server --bin flasharr` from `backend/`, with the frontend dev server alongside. Environment variables parsed in `backend/crates/server/src/config.rs` and `http/proxy_auth.rs`:
- `FLASHARR_PORT` (`8484`)
- `FLASHARR_APPDATA_DIR` (`./appData`)
- `FLASHARR_STATIC_DIR` (`/app/static`)
- `FLASHARR_AUTH_MODE` (`builtin` | `trusted_proxy` | `hybrid`, default `builtin`)
- `FLASHARR_PROXY_USER_HEADER` (`Remote-User`)
- `FLASHARR_TRUSTED_PROXIES` (comma-separated IPv4/IPv6 addresses or CIDRs; empty fails closed)
- `FLASHARR_CORS_ORIGINS` (comma-separated `http(s)://host[:port]` origins)
- `FLASHARR_COOKIE_SECURE` (`false`)
- `RUST_LOG` (`flasharr=info,tower_http=info`)

## Architecture

### 5-Crate workspace graph — enforced by Cargo and `check-architecture.sh`

```text
server ──► providers ──► core
   │  ├──► engine ─────► core
   │  └──► store ──────► core
   └───────────────────► core
```

- `flasharr-core` — domain types (`Acquisition`, `transition()`, `Plan`, `Locator`, `MediaRef`, `CoreError`, `media_probe`, `release/parse.rs::smart_parse`), frozen port traits (`ports/*`, including `LibraryManager`, `LibraryAdmin`, `SubtitleProvider`, `SearchSource`, `LinkResolver`, `DownloadClient`), app services (`acquisition`, `embedded_arr` [Radarr-lite & Sonarr-lite `EmbeddedLibraryManager`, quality/edition profile judge, disk `scanner`, 5-loop `EmbeddedArrScheduler`], `subtitles` [Bazarr-lite `SubtitleService`], `import`, `search`, `library`, `discovery`, `settings`, `plugins`, `registry`, `auth`, `events`), and in-memory fakes (`testing/*`). **No** `axum`, `reqwest`, `rusqlite`, `r2d2`, `tower`.
- `flasharr-store` — SQLite WAL pool (`pool.rs`) with a single off-runtime blocking helper, numbered `STRICT` SQL migrations (`0001_init.sql`..`0006_embedded_arr.sql`, including the 15-table embedded \*arr schema), AES-256-GCM `SecretKey` (`crypto.rs`), and per-aggregate repositories (`SqliteAcquisitionRepo`, `SqliteEmbeddedLibraryRepo`, `SqliteCatalogIndex`, `SqliteCatalogSourceRepo`, `SqlitePluginInstanceRepo`, `SqliteSettingsRepo`, `SqliteSecretStore`, `SqliteMetadataCache`, `SqliteUserRepo`, `SqliteSessionRepo`). SQL never leaves this crate.
- `flasharr-engine` — unified internal `DownloadClient`: queue/concurrency `scheduler.rs`, retry/refresh `runner.rs`, `1..16`-worker segmented HTTP Range downloader (`segment/*` with `FSRG` `<file>.segrecord` binary crash-resume), token-bucket `SpeedLimiter`, sliding-window progress/ETA, and embedded `librqbit` v9.1.0 native BitTorrent (`bt.rs`).
- `flasharr-providers` — isolated external adapters implementing `flasharr-core` ports: `fshare/` (VIP API/web login, link resolver, folder crawler, FTS5 search), `torbox/` (cached debrid check + resolver), `http_host/` (direct HTTP/DDL link resolver), `torznab/` (direct Torznab/Newznab XML & RSS), `prowlarr/`, `stremio/`, `trackers_anime/` (`nyaa`, `subsplease`), `trackers_general/` (`yts`, `eztv`, `x1337`), `subtitles/` (`opensubtitles`, `subdl`, `podnapisi`), `mediaserver/` (`jellyfin`, `emby`), `arr_migrate/` (1-click Sonarr v3 / Radarr v3 library importer), `tmdb/`, and `tvdb/`. Provider modules must never import each other; shared helpers live in `providers/src/common/`, including `net_guard.rs` (`fetch_checked` DNS-pinned SSRF guard).
- `flasharr-server` — binary `flasharr`, composition root (`bootstrap/wiring.rs` + `embedded_arr_wiring.rs`), `TaskSupervisor` (`bootstrap/tasks.rs`), in-memory log ring buffer (`bootstrap/log_buffer.rs`), `/api/*` HTTP router (`http/mod.rs` + `http/routes/mod.rs`), M10 authentication (`http/proxy_auth.rs` + `http/auth_layer.rs`), `ts-rs` DTOs (`http/dto/*`), multiplexed `/api/ws` delta feed (`http/ws/*`), and filesystem placement + pure-Rust Unpackerr-lite extraction (`infra/{fileops,unpack,placement_config}.rs`).

`providers`, `engine`, and `store` depend on `core` only — never on each other.

### Domain model & embedded automation

An **Acquisition** represents any transfer (`HostedFile`, `HostedFolder`, `Torrent`, `DebridItem`) executing a multi-step **Plan** (`Fshare VIP -> TorBox -> Direct HTTP -> Native BitTorrent`). `transition(state, event) -> Result<state, InvalidTransition>` in `core/src/domain/acquisition.rs` is the sole state machine function across `Queued → Resolving → Downloading → Placing → Importing → Completed` (plus `Paused`, `Waiting`, `Failed`, `Cancelled`). Transitions are persisted before side effects start so `Supervisor` resumes cleanly after crashes. Native BitTorrent acquisitions discover single-file and multi-file outputs and always use `Hardlink`/`Copy` placement (never `Move`) so seeding stays intact.

`EmbeddedArrScheduler` runs 5 supervised tasks under `TaskSupervisor`:
- `embedded-arr-gates` (60s delay-profile release gates),
- `embedded-arr-rss` (15m Torznab/Anime RSS poll + instant Fshare `catalog-sync` FTS5 delta hook),
- `embedded-arr-wanted` (30m staggered missing & cutoff-unmet search),
- `embedded-arr-events` (zero-poll `EventBus` failure blocklisting, immediate next-release failover, and post-import Bazarr-lite subtitle + Jellyfin/Emby notification hooks),
- `embedded-arr-refresh` (12h metadata & 24h disk verification).

### Ports and plugins

Ports in `backend/crates/core/src/ports/` are frozen (`adr/0008-ports.md`); changing one requires a new ADR. Every port has an in-memory fake in `core/src/testing/`, and core app services are unit-tested exclusively against fakes.

Plugins are compiled in and configured dynamically via `/api/plugin-instances`; `Registry` hot-rebuilds only the modified instance without restarting the server. Secrets are encrypted via `SecretStore` (AES-256-GCM) and reported on the wire strictly as `{ "name": "...", "set": true | false }`.

### HTTP, auth, and realtime (`/api/ws`)

All REST endpoints live under `/api` (see `docs/api-reference.md` for all 121 routes, including `/api/acquisitions*`, `/api/library/*`, `/api/library/migrate/arr*`, `/api/library/scan`, `/api/arr/*`, `/api/subtitles/*`, `/api/system/{logs,storage}`, `/api/searches*`, `/api/catalog/*`, `/api/discovery/*`, `/api/settings/*`, `/api/plugins*`, `/api/plugin-instances*`, `/api/auth/*`, and `/api/setup*`).
- Errors always return `{"error": {"code", "message", "details?"}}` with a matching HTTP status (`http/error.rs`). Unknown `/api/*` paths always return `404` JSON, never SPA HTML.
- Every route requires authentication via `require_session` except the exact 5 entries in `PUBLIC_ROUTES` (`GET /api/health`, `GET /api/capabilities`, `POST /api/auth/login`, `GET /api/setup/status`, `POST /api/setup`), enforced by a router-walk test.
- API keys are accepted exclusively via headers (`X-Api-Key` or `Authorization: Bearer`) — never via `?apikey=` query strings. M10 proxy headers (`Remote-User` / `FLASHARR_PROXY_USER_HEADER`) are trusted only when `FLASHARR_AUTH_MODE` is `trusted_proxy` or `hybrid` and the direct TCP peer IP matches `FLASHARR_TRUSTED_PROXIES`.
- Request/response DTOs in `server/src/http/dto/` export TypeScript types to `frontend/src/lib/api/generated/` via `ts-rs`. **After changing any DTO (even a doc comment), run `scripts/generate-api-types.sh` and commit the generated files.**

Realtime uses a single multiplexed WebSocket per tab at `GET /api/ws` (`docs/websocket-protocol.md`, `adr/0003`). Client frames: `subscribe` (`{topic, after?}`), `unsubscribe`, `pong`. Server frames: `subscribed` (`{topic, latest}`), `events` (`{topic, latest, items: [{seq, event}]}` batched every 500ms, coalesced to newest per item except additive search deltas), `resync` (`{topic}`), `ping` (15s heartbeat, 2 misses close), and `error`. Topics: `acquisition`, `search:<id>`, `settings`, `provider`, `system`. The browser never polls on intervals or focus events after initial load.

### Frontend

- `frontend/src/lib/api/client.ts` is the **only** file allowed to call `fetch(` (`scripts/frontend-fetch-allowlist.txt` is empty and must stay at `0`).
- `frontend/src/lib/api/socket.ts` (`realtime()`) is the **only** place that opens a WebSocket.
- State lives in Svelte 5 rune modules (`*.svelte.ts`) and reactive stores under `frontend/src/lib/stores/`.
- Static SPA routes under `frontend/src/routes/` cover `/`, `/discover`, `/library`, `/library/series/[id]`, `/calendar`, `/downloads`, `/search`, `/movie/[id]`, `/tv/[id]`, `/collection/[id]`, `/arr/{queue,wanted,history,blocklist,tasks,settings}`, `/settings`, and `/setup`.
- Visual styling uses `--cui-*` **Cyber-Dark Elite** tokens from `core-ui/styles/tokens.css` (dark-only; use `color-mix(in srgb, var(--cui-*) N%, transparent)` for alpha — never invalid `var(--cui-*) XX` hex concatenation).

## Guard rails (CI enforces all 7 architecture rules + compiler lints)

`scripts/check-architecture.sh` and Cargo workspace lints enforce:
1. **Rust file & function size:** ≤ **2,000 lines** per non-test `.rs` file; ≤ **400 lines** per function (`clippy::too_many_lines` in `backend/clippy.toml`).
2. **Frontend file size:** ≤ **2,000 lines** per `.svelte`/`.ts` file (`scripts/frontend-size-allowlist.txt` may only shrink, never grow).
3. **Pure `flasharr-core`:** `backend/crates/core/Cargo.toml` must never depend on `axum`, `reqwest`, `rusqlite`, `r2d2`, or `tower`.
4. **Provider isolation:** No module under `backend/crates/providers/src/<provider>/` may import another provider module.
5. **No legacy references:** Zero occurrences of `backend_legacy` or `backend-legacy` anywhere in `backend/crates/`.
6. **Single `fetch(` gateway:** Zero `fetch(` calls outside `frontend/src/lib/api/` (`scripts/frontend-fetch-allowlist.txt` has 0 entries).
7. **Deleted-subsystem guard (`check_deleted_subsystems`):** Fails immediately if `backend-legacy`, `backend/crates/providers/src/arr`, `backend/crates/server/src/emulation`, or `backend/crates/server/src/http/routes/library.rs` exist.
- **Rust safety & warnings:** `unsafe_code = "forbid"`; `unwrap_used`, `expect_used`, and `panic` denied outside tests (`backend/Cargo.toml`); `-D warnings` across all workspace targets.
- **Supervised tasks:** Background tasks start exclusively through `TaskSupervisor` (`bootstrap/tasks.rs`).

## Conventions

- Logging uses `tracing` (captured into the `/api/system/logs` ring buffer and stdout). Never use `println!`.
- Never log, print, or commit secrets; URLs and magnet links in API/WS error messages are scrubbed via `scrub_message`. Sanitize all provider test fixtures under `backend/crates/providers/tests/fixtures/`.
- Commit messages follow Conventional Commits (`feat(core): …`, `fix(ui): …`, `docs: …`).
- Tests: domain by unit tests, core app services against port fakes, providers by contract tests against sanitized fixtures (live tests `#[ignore]`), engine against ephemeral local HTTP servers, store against temp SQLite DBs, server at router level (`tower::ServiceExt::oneshot`), and full-stack binary verification via `node scripts/e2e/final-form-e2e.mjs`.
