# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Flasharr is a download manager for Fshare.vn that pretends to be a Newznab indexer and a SABnzbd download client so Sonarr and Radarr can drive it. Rust backend, SvelteKit frontend, SQLite, Docker.

The repo is mid-rewrite. `docs/refactor/ARCHITECTURE.md` is the design that the work builds toward; `docs/refactor/RESULTS.md` tracks which milestone (M0–M8) has landed, plus the defects found while merging. Current branch `v2` carries the new backend in `backend/`; `backend-legacy/` is the old backend kept unchanged as reference (2.4 GB, not built by CI, deleted in M8).

Read in this order before non-trivial work: `docs/refactor/ARCHITECTURE.md`, the ADR your change touches in `docs/refactor/adr/`, then the relevant spec in `docs/refactor/specs/`.

## How to work here

Four rules, in this order. They favour care over speed; for a one-line fix, use judgment. Long form with the working loop, gates and traps: `docs/refactor/GUIDELINE.md`.

1. **Think before you code.** Say what you are assuming. If a task can be read two ways, pick the reading the spec or ADR supports and write the choice down; if the spec contradicts itself or the task, stop and report it instead of choosing silently.
2. **Do the simplest thing that meets the task.** No option, abstraction, feature or error path the task does not need. A small task that grows past a couple of hundred lines means you misread it.
3. **Touch only what the task names.** Every changed line traces to the task. Do not tidy neighbouring code. Shared files (`bootstrap/wiring.rs`, `http/routes/mod.rs`, `http/state.rs`, `http/dto/mod.rs`) get added lines only. If you notice unrelated dead code, mention it; do not delete it.
4. **Define done as something you can run.** Every task ends with a command whose output proves it: `scripts/check-all.sh` (add `--frontend` when `frontend/` changed), a named test, a `curl`. For a bug, write the failing test first. Paste the output; "it should work" is not a result.

### Stop and ask before

- touching LXC 112 beyond the `flasharr-staging` container, or anything in production;
- changing a frozen port (`docs/refactor/adr/0008-ports.md`), adding a port, adding a dependency the task does not name, or editing a migration that is already applied;
- deleting a branch, worktree, file or data that you did not create;
- anything involving credentials (reading production secrets is never allowed);
- the production cutover (task M8-5), which needs an explicit go-ahead in that same session.

Everything else: act, and write the assumption you made into `docs/refactor/RESULTS.md`.

Where things are: `docs/refactor/ROADMAP.md` (what is done, what is next), `docs/refactor/GUIDELINE.md` (how to work), `docs/refactor/RESULTS.md` (history and defects), `docs/refactor/tasks/` (task blocks), `docs/refactor/ACCEPTANCE.md` (what each milestone must pass).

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
npm run lint       # eslint + prettier --check over the linted subtree
npm test           # vitest run; single file: npx vitest run src/lib/api/client.test.ts
npm run format
```

`core-ui/` is a separate npm package (`@media-set/core-ui`), linked by `file:../core-ui`. Run `npm ci` in `core-ui/` before `frontend/` — the frontend build needs its `node_modules` for animejs.

Repo root:

```bash
scripts/check-all.sh                   # everything CI runs (fmt, clippy, tests, API types, guard); stops at the first failure
scripts/check-all.sh --frontend        # the same plus frontend check, lint, tests and build
scripts/check-architecture.sh          # guard rails, run before each commit
scripts/check-architecture.test.sh     # self-test of the guard
scripts/generate-api-types.sh          # regenerate frontend/src/lib/api/generated/
scripts/generate-api-types.sh --check  # CI's staleness check
scripts/check-architecture.sh --write-allowlists   # only to create or shrink allowlists
```

Run the server locally: `cargo run -p flasharr-server --bin flasharr` from `backend/`, with the frontend dev server alongside. Environment: `FLASHARR_PORT` (8484), `FLASHARR_APPDATA_DIR` (`./appData`), `FLASHARR_STATIC_DIR` (`/app/static`), `FLASHARR_CORS_ORIGINS`, `FLASHARR_TRUSTED_PROXIES`, `FLASHARR_COOKIE_SECURE`, `RUST_LOG`. Parsed in `backend/crates/server/src/config.rs`.

## Architecture

### Crate graph — the compiler enforces it

```
server ──► providers ──► core
   │  ├──► engine ─────► core
   │  └──► store ──────► core
   └─────────────────────► core
```

- `flasharr-core` — domain types, port traits, app services. **No** `axum`, `reqwest`, `rusqlite`, `r2d2`, `tower`; `check-architecture.sh` greps its `Cargo.toml` for them.
- `flasharr-store` — SQLite only. SQL never leaves this crate; rows are mapped to domain types inside it. One blocking helper runs every closure off the async runtime.
- `flasharr-engine` — the internal HTTP downloader: resume, refresh, retry, progress.
- `flasharr-providers` — one module per external system (`fshare/`, later torbox, qBittorrent, Sonarr…). Modules must not import each other; shared code goes in `providers/src/common/`, including `net_guard.rs`, through which every user-supplied URL is fetched.
- `flasharr-server` — HTTP API, WebSocket feed, *arr emulation, and the composition root. Only crate that knows all the others; it constructs adapters and hands them to core services. Binary is `flasharr`.

`providers`, `engine`, `store` depend on `core` only — never on each other.

### Domain model

An **Acquisition** is one thing being fetched, regardless of who does it (replaces the legacy "download task" + qBittorrent mirror). It has a **Plan** of **Steps**, each run by an **Executor** (the internal engine or an external client like qBittorrent). `transition(state, event) -> Result<state, InvalidTransition>` in `core/domain/acquisition.rs` is one function over two enums and is tested for every pair — don't scatter state changes outside it. States: `Queued → Resolving → Downloading → Placing → Importing → Completed`, with `Failed`, `Paused`, `Waiting`, `Cancelled` beside them.

Transitions are written to the store *before* their side effect starts, so the supervisor can resume after a crash. Step failures advance the plan or end in `Waiting`/`Failed` based on `CoreError`'s class (`Transient`, `RateLimited`, `Auth`, `Unavailable`, `Invalid`/`NotFound`/`Permanent`) — see the table in ARCHITECTURE.md §3.

### Ports and plugins

Ports are traits in `backend/crates/core/src/ports/` (search, resolver, client, cache, metadata, library, health, repos, secrets, clock, files). Frozen as of M1-2; changing one needs a new ADR under `docs/refactor/adr/`. Every port has an in-memory fake in `core/src/testing/`, and app services are tested *only* against fakes.

A plugin = a provider module + a typed settings section + a descriptor. Plugins are compiled in, switched on by configuration, several instances per type allowed. `Registry` rebuilds only the instances of the section that changed. Secrets go through `SecretStore` encrypted; the API reports "set"/"not set" and never returns a value.

### HTTP and realtime

Conventions in ARCHITECTURE.md §9 and `adr/0005`: all routes under `/api`, plural resource nouns. Errors are always `{"error": {"code", "message", "details"}}` with the status carrying the kind — never `200` + `success: false`. Lists take `sort`/`filter`/`limit`/`cursor` and return `{items, total, next_cursor}`; sorting and filtering are server-side. Every route needs a session except an explicit public list, and a router-walk test fails on an unlisted public route.

Request/response types live in `server/src/http/dto/` and are exported to `frontend/src/lib/api/generated/` by ts-rs whenever the server's tests run (`TS_RS_EXPORT_DIR` in `backend/.cargo/config.toml`). CI fails if those files are stale. **After changing any DTO, run `scripts/generate-api-types.sh` and commit the output** — even a doc-comment change counts.

Realtime is one WebSocket per tab at `GET /api/ws` (`adr/0003`). The socket carries subscriptions and events only; commands stay on HTTP. Topics: `acquisition`, `torrent:<id>`, `search:<session id>`, `settings`, `provider`, `system`. Changes go out as batched deltas — one frame per topic per tick, never one frame per item, never a full list. The browser does not poll: after the first HTTP load, everything arrives as events. Reconnect resumes from the last sequence number per topic, or gets `resync`.

### Frontend

- `lib/api/client.ts` is the **only** place that calls `fetch`; `lib/api/socket.ts` the only place that opens the WebSocket. The guard script enforces both, with a shrink-only allowlist in `scripts/frontend-fetch-allowlist.txt` for legacy offenders — never add a new entry.
- State lives in rune classes named `*.svelte.ts`. Ported features carry a reducer for their events (`qbitReducer.ts`, `downloads.ts`) alongside the class.
- Routes are file-based under `src/routes/`; the static adapter builds a SPA with `index.html` fallback.
- `GET /api/capabilities` tells the UI which slices this build has; unbuilt pages render a "not in this build" state instead of fetching.
- Colours come from tokens, not literals.

### Store

SQLite via `rusqlite` + a pool. Schema changes are numbered SQL files in migrations, recorded in `schema_migrations`; no `ALTER TABLE` outside one. Tables are added by the slice that needs them — the migration/tables/slice table is ARCHITECTURE.md §10. One repository file per aggregate.

## Guard rails (CI enforces all of these)

- **2000 lines per source file** excluding tests; **400 lines per function** (clippy `too_many_lines`, threshold in `backend/clippy.toml`). Split before you hit them.
- `unsafe_code = "forbid"`; `unwrap_used`, `expect_used`, `panic` denied outside tests (workspace lints in `backend/Cargo.toml`). Return typed errors.
- Warnings fail CI (`-D warnings`).
- Frontend files over 2000 lines, and files outside `lib/api` calling `fetch`, must already be in the allowlists and may only shrink. Remove an entry once the file complies — the guard fails if a listed file is now clean or gone.
- Background tasks start only through the server's task supervisor (`bootstrap/tasks.rs`), which gives them a shutdown signal and logs their exit.
- `backend-legacy/` is reference only: never edit it, never import from it, never reference it from the new workspace (guarded).

## Conventions

- Logging is `tracing`. No `println`.
- Never log, print or commit secrets; don't read `.env` files, `/opt/flasharr` or the production database. Test fixtures have credentials, tokens, emails and private URLs replaced.
- Commit messages are conventional commits (`feat(core): …`, `fix(build): …`). Work happens on branch `v2-<task-id>` created from `v2`, because git cannot hold both `v2` and `v2/...`.
- Tests: domain by unit test, app services against port fakes, providers by contract test against sanitized fixtures in `crates/providers/tests/fixtures/<provider>/` (live tests `#[ignore]`, credentials from the environment), engine against a local HTTP server it starts itself, store against a temp database, server at router level including golden XML/JSON for the emulation.
- Staging acceptance runs are scripted per milestone (`scripts/staging/m1-acceptance.mjs`) against a staging host; they print PASS/FAIL only and keep credentials under `~/.config/flasharr-staging/`. Never push. Staging deploys (`/mnt/ssd/queen-home/claude/skills/deploy-flasharr-lxc112/deploy.sh --staging`) are pre-approved; production is never deployed from `v2` before task M8-5.
