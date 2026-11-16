# Flasharr target architecture

This is the design that the tasks build. Trait signatures and type fields here are sketches; task M1-1 and M1-2 fix the final ones, and after that a change needs a note in `adr/`.

## 1. Repository layout

```text
backend/                      Cargo workspace (new)
  Cargo.toml
  clippy.toml  rustfmt.toml
  crates/
    core/        flasharr-core        domain, ports, app services. No I/O libraries.
    store/       flasharr-store       SQLite: pool, migrations, repositories
    engine/      flasharr-engine      internal HTTP downloader
    providers/   flasharr-providers   one module per external system
    server/      flasharr-server      HTTP API, event stream, emulation, wiring; binary `flasharr`
backend-legacy/               the current backend, moved unchanged; reference only; deleted in M8
frontend/                     SvelteKit app, changed in place slice by slice
core-ui/                      UI kit
scripts/check-architecture.sh guard rails run by CI
docs/refactor/                this plan
```

## 2. Dependency rules

```text
server ──► providers ──► core
   │  ├──► engine ─────► core
   │  └──► store ──────► core
   └─────────────────────► core
```

- `flasharr-core` depends on no HTTP, database or web framework crate. Its `Cargo.toml` may not list `axum`, `reqwest`, `rusqlite`, `r2d2` or `tower`. This is how the compiler enforces the boundary.
- `providers`, `engine` and `store` depend on `core` only, never on each other or on `server`.
- Inside `providers`, a module for one external system may not import another's module. Shared helpers live in `providers/src/common/`.
- `server` is the only crate that knows all the others. It builds every adapter and hands them to the core services (the composition root).
- Nothing takes a "state of everything" parameter. A component receives exactly the ports it uses, through its constructor.

`scripts/check-architecture.sh` checks the rules that Cargo cannot: file length, cross-provider imports, forbidden crates in `core/Cargo.toml`.

## 3. Core crate

```text
core/src/
  domain/
    media.rs          MediaKind, MediaRef, EpisodeRef, Target
    locator.rs        Locator: where a release can be fetched from
    release/          Release, ReleaseCandidate, parsing, matching, scoring (ported)
    acquisition.rs    Acquisition, AcquisitionState, transition()
    plan.rs           Plan, PlanStep, Executor
    event.rs          DomainEvent
    error.rs          CoreError and its classes
  ports/              traits only (section 4)
  app/
    registry.rs       configured plugin instances, rebuilt when settings change
    search/           fan-out, grouping, ranking, search sessions
    acquisition/      service, planner, supervisor, recovery
    import/           placement, library notification, import confirmation
    library/          library views backed by Sonarr and Radarr
    discovery/        trending, discover, details
    settings/         typed settings sections and change notifications
    auth/             users, sessions, API keys
    events/           event bus
  testing/            in-memory fakes for every port
```

### Domain terms

| Term | Meaning |
|---|---|
| Release | A named, parsed thing that can be downloaded: title, season and episode coverage, resolution, source, codec, group, size |
| Candidate | A release as offered by one search source, with a locator, an optional info hash, seeders and cache status |
| Locator | Where a candidate is fetched from: a hosted file or folder, a torrent, or an item already on a debrid service |
| Acquisition | One thing Flasharr is fetching or has fetched, whichever executor does it. This replaces the legacy "download task" plus the separate qBittorrent mirror |
| Plan | The ordered list of ways to fetch an acquisition, for example TorBox cached first, then qBittorrent |
| Step | One entry of a plan, run by one executor |
| Executor | What moves the bytes: the internal engine, or an external client such as qBittorrent |
| Origin | Who asked for the acquisition: the Flasharr UI, or Sonarr or Radarr through the emulation |

### Acquisition states

```text
Queued → Resolving → Downloading → Placing → Importing → Completed
              │            │           │          │
              ├────────────┴───────────┴──────────┴──► Failed
   Downloading ⇄ Paused        Resolving/Downloading → Waiting → Queued
   any non-terminal → Cancelled
```

- `transition(state, event) -> Result<state, InvalidTransition>` is one function over two enums, tested for every pair.
- A transition is written to the store before its side effect starts. After a crash, the supervisor reads the stored state and continues from there.
- A step failure that the error class marks as "try another way" advances the plan to the next step. Any other failure ends in `Waiting` (retry later) or `Failed`.
- The legacy code has 11 states (`downloader/task.rs:18-41`). Task M1-1 maps them to these in `specs/acquisition.md`.

### Error classes

`CoreError` carries one class, which decides what the supervisor does:

| Class | Supervisor action |
|---|---|
| `Transient` | Retry with backoff |
| `RateLimited { retry_after }` | `Waiting` until the time given |
| `Auth` | Fail the step and mark the provider unhealthy; a torrent resolver with an external next step advances after marking unhealthy (ADR 0009) |
| `Unavailable` | Advance to the next plan step if there is one |
| `Invalid`, `NotFound`, `Permanent` | `Failed` |

The legacy classifier (`downloader/error_classifier.rs`) is ported into this.

## 4. Ports

A provider module implements as many of these as it can. Fshare implements `SearchSource` and `LinkResolver`. TorBox implements `CacheChecker` and `LinkResolver`.

```rust
#[async_trait]
pub trait SearchSource: Send + Sync {
    fn id(&self) -> SourceId;
    fn capabilities(&self) -> SearchCaps;            // movie, episode, season pack, needs ids
    async fn search(&self, q: &SearchQuery) -> Result<Vec<ReleaseCandidate>, CoreError>;
}

#[async_trait]
pub trait CacheChecker: Send + Sync {                 // debrid services
    fn id(&self) -> ProviderId;
    async fn check(&self, hashes: &[InfoHash]) -> Result<Vec<CacheStatus>, CoreError>;
}

#[async_trait]
pub trait LinkResolver: Send + Sync {                 // file hosts and debrid services
    fn id(&self) -> ProviderId;
    fn handles(&self, locator: &Locator) -> bool;
    async fn resolve(&self, locator: &Locator) -> Result<Vec<DirectLink>, CoreError>;
    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError>;
    async fn release(&self, locator: &Locator) -> Result<(), CoreError>;   // remote cleanup
}

#[async_trait]
pub trait DownloadClient: Send + Sync {               // internal engine, qBittorrent
    fn id(&self) -> ClientId;
    async fn submit(&self, job: &ClientJob) -> Result<ClientRef, CoreError>;
    async fn control(&self, item: &ClientRef, cmd: ClientCommand) -> Result<(), CoreError>;
    async fn snapshot(&self) -> Result<Vec<ClientItem>, CoreError>;
    fn events(&self) -> BoxStream<'static, ClientEvent>;
}

#[async_trait]
pub trait MetadataProvider: Send + Sync {             // TMDB, TVDB
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError>;
    async fn discover(&self, q: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError>;
    async fn resolve_ids(&self, id: ExternalId) -> Result<MediaRef, CoreError>;
}

#[async_trait]
pub trait LibraryManager: Send + Sync {               // Sonarr, Radarr
    fn kind(&self) -> LibraryKind;
    async fn lookup(&self, media: &MediaRef) -> Result<Option<LibraryItem>, CoreError>;
    async fn request_import(&self, placed: &PlacedFiles) -> Result<ImportTicket, CoreError>;
    async fn import_status(&self, ticket: &ImportTicket) -> Result<ImportStatus, CoreError>;
}

#[async_trait]
pub trait ProviderHealth: Send + Sync {               // shown in settings
    async fn check(&self) -> ProviderStatus;
}
```

Storage and infrastructure ports: `AcquisitionRepo`, `SettingsRepo`, `SecretStore`, `UserRepo`, `SessionRepo`, `PluginInstanceRepo`, `FileOps`, `Clock`, `IdGenerator`. `CatalogIndex` arrives in M3-4.

The signatures above are sketches. The frozen ones are in `backend/crates/core/src/ports/`, and `adr/0008` lists how they differ from these sketches and why.

`CatalogIndex` is a searchable index of items crawled from a source that publishes folder lists. Fshare folders use it now; it is general because you expect more file hosts. Its shape (frozen in `core/src/ports/catalog.rs`, decided in `adr/0008`):

- `upsert(&[CatalogItem])` — batch add-or-replace keyed by `(source_id, source_item_id)`.
- `remove_missing(source, keep_ids)` — after a successful crawl, drops the source's items not named; a failed source keeps its items by default (`specs/fshare.md` rule 41, FIX).
- `remove_source(source)` — deleting or disabling a source clears its items.
- `search(&CatalogQuery)` — text with optional kind, year, season and episode, limit; hits carry a relevance rank. Release names are parsed in the domain (M3-2), so the index stores raw names only.
- `has_items(source)` — existence without a search.

No media-identity lookup by provider id: the legacy `folder_tmdb_map` answered that and its `tv`-always mapping hid movie results (rule 46, FIX). The `catalog_media_index` table stores the *parsed* name's values for fast season queries, not a provider mapping.

Rules for ports:

- A port is added when the second implementation or a test fake needs it, not before.
- Every port has an in-memory fake in `core/src/testing/`, and the app services are tested only against fakes.
- A provider that cannot do something returns `Unavailable`; it does not add a method that only it implements.

## 5. Plugins and configuration

- A plugin is a provider module plus a typed settings section. Plugins are compiled in and switched on by configuration. Nothing is loaded at runtime.
- Each plugin type can have several configured instances (two qBittorrent servers, two Stremio add-ons). An instance has an id, a settings struct and its secrets.
- `Registry` holds the live instances behind each port. When a settings section changes, the registry rebuilds only the instances of that plugin.
- Secrets (passwords, API keys, add-on URLs with tokens) are stored encrypted through `SecretStore` and never returned by the API. The API returns "set" or "not set".
- Adding a new plugin touches: one new folder in `providers/`, one settings struct, one line in the server's wiring, one settings form in the frontend.

## 6. Search

- A search is a session with an id. The service fans out to every enabled `SearchSource` with a per-source timeout, an overall deadline and a concurrency cap.
- The session emits events on topic `search:<session id>`: `source_started`, `candidates`, `cache_updated`, `source_finished`, `source_failed`, `done`.
- Candidates are grouped by release identity (same info hash, or same hosted file), then by what they cover (movie, episode, season pack). A group lists every source that offers it.
- Ordering is stable while results arrive: a group keeps its position once shown; new groups are inserted by rank, and the client marks them as new. Final ranks are sent with `done`.
- Sources return raw candidates. Parsing, matching and scoring happen once, in `core/domain/release`.
- For torrent candidates the service asks every `CacheChecker` in one batch and emits `cache_updated`.
- Grabbing a candidate sends its id back to the server. Download URLs that contain provider API keys never reach the browser.
- The Newznab emulation runs the same search and waits for `done` or its deadline.

## 7. Acquisition

1. The service receives a candidate (or a raw link) and an origin.
2. The planner builds the plan. Hosted file: engine through the host's `LinkResolver`. Torrent cached on a debrid service: engine through that service's `LinkResolver`, then qBittorrent as the next step. Torrent not cached: qBittorrent.
3. The supervisor runs the current step by calling its `DownloadClient`, and follows `ClientEvent`s. Progress stays in memory and is flushed to the store on a timer and on every state change.
4. After the download: placement (hardlink, symlink or move into the library path), then, if a library manager owns the media, an import request and confirmation. Each is a stored step that can be retried alone.
5. On startup the supervisor asks every client for its snapshot and reconciles each unfinished acquisition.

Polling and hints: the qBittorrent adapter polls `sync/maindata` (R31) with an interval that shortens while it has active items. A webhook or a UI action can ask for an immediate poll. A hint never changes state by itself.

## 8. Events and the realtime feed

Decision D2: WebSocket. Recorded with what it was checked against in `adr/0003`.

- One `EventBus`. Every event has a topic and a sequence number within that topic.
- The server exposes the bus over one WebSocket per browser tab, `GET /api/ws`. The upgrade request must carry a valid session and an allowed `Origin`.
- The socket carries subscriptions and events only. Commands (grab, pause, delete, change a setting) stay on HTTP, so they keep typed errors and are tested like every other route.
- Client messages: `subscribe {topic, after?}`, `unsubscribe {topic}`, `view {topic, query}` (the window of rows a table is showing; used from M6), `pong`.
- Topics: `acquisition`, `torrent:<instance id>`, `search:<session id>`, `settings`, `provider`, `system`. The server sends nothing for a topic that socket did not subscribe to.
- On `subscribe` with `after`, the server replays from that sequence number if it still can. Otherwise it sends `resync` for the topic, and the client reloads that list over HTTP once.
- No polling from the browser. After the first load of a list, every change arrives as an event.
- Changes are sent as batched deltas: one frame per tick per topic, carrying every item that changed. Never one frame per item, and never a full list. State changes are sent at once; progress is batched on a tick that is a setting (default 500 ms).
- The server pings. A client that misses pings reconnects with backoff and resubscribes with its last sequence number per topic.
- A slow client never blocks publishers: its queue is bounded, and overflowing it becomes a `resync`.

## 9. HTTP API conventions

- All routes under `/api`, resource-oriented, plural nouns: `/api/acquisitions`, `/api/searches`, `/api/torrents`, `/api/settings/{section}`.
- Emulation routes keep the paths Sonarr and Radarr expect; `specs/emulation.md` lists them.
- Every route requires a session, except an explicit public list (health, login, setup while no user exists). Emulation routes require the API key. A test walks the router and fails on an unlisted public route.
- Errors: the HTTP status says what kind, and the body is always `{"error": {"code": "...", "message": "...", "details": {...}}}`. No `200` with `success: false`.
- Lists accept `sort`, `filter`, `limit`, `cursor` and return `{"items": [...], "total": n, "next_cursor": "..."}`. Sorting and filtering happen on the server.
- Request and response types live in `server/src/http/dto/`. TypeScript types are generated from them into `frontend/src/lib/api/generated/` (`adr/0004`), and CI fails if the generated files are stale.
- Handlers are thin: parse, call one app service, map the result. No handler builds a `reqwest` client or runs SQL.

## 10. Store

- SQLite through `rusqlite` with a connection pool. All access goes through one helper that runs the closure on a blocking thread, so no database call runs on an async runtime thread (R12).
- Schema changes are numbered SQL files applied in order and recorded in `schema_migrations`. There is no `ALTER TABLE` outside a migration file.
- One repository file per aggregate. Rows are mapped to domain types inside the store; SQL does not leave the crate.
- Tables are introduced by the slice that needs them:

| Migration | Tables | Slice |
|---|---|---|
| 0001 | `users`, `sessions`, `settings`, `secrets`, `plugin_instances` (the API key is a secret, `adr/0008`) | M1 |
| 0002 | `acquisitions`, `acquisition_steps`, `acquisition_files` | M2 |
| 0003 | `catalog_sources`, `catalog_items`, `catalog_media_index` | M3 |
| 0004 | `metadata_cache` | M3 |

## 11. Frontend

- The app, its routes and its visual language stay. Each slice replaces the data layer and screens of its feature.
- `lib/api/client.ts` is the only place that calls `fetch`. `lib/api/socket.ts` is the only place that opens the WebSocket.
- One store style: rune classes in `*.svelte.ts`. A store holds server state for one feature and a reducer for its events.
- No component file over 2000 lines. Colours come from tokens.
- A `GET /api/capabilities` response tells the UI which features this build has, so pages for slices not built yet show a clear "not in this build" state on staging.

## 12. Testing

| Layer | How it is tested |
|---|---|
| Domain | Unit tests; ported legacy tests for parsing and scoring |
| App services | Against in-memory fakes of every port |
| Providers | Contract tests against recorded, sanitized fixtures in `crates/providers/tests/fixtures/<provider>/`; live tests marked `#[ignore]` that read credentials from the environment |
| Engine | Against a local HTTP server started by the test: resume, ignored `Range`, expired link, slow server |
| Store | Against a temporary database; a migration test from empty |
| Server | Router-level tests for auth, error shape and each endpoint; golden XML and JSON tests for the emulation |
| Whole system | The acceptance scenarios in `ACCEPTANCE.md`, run on staging at the end of each slice |

## 13. Guard rails

- File limit 2000 lines and function limit 400 lines, excluding tests, enforced in CI.
- `unsafe` forbidden. `unwrap`, `expect` and `panic` denied outside tests.
- Warnings fail CI.
- A background task is started only through the server's task supervisor, which gives it a shutdown signal and logs its exit.
- User-supplied URLs fetched by the server go through one guard in `providers/src/common/net_guard.rs` (ported from `sources/torrent.rs:172-296`).
