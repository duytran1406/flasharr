# M0. Ground rules

**Goal:** everything later tasks rely on exists: the branch, the empty workspace, CI and guard rails, a staging deploy path, recorded decisions, written specs of the current behaviour, and a bug list derived from them.

**Exit criteria:**
- Branch `v2` has an empty five-crate workspace that passes CI.
- The guard script fails a file over 500 lines and a forbidden import.
- An empty server deployed to staging reports its commit at `/api/health`, and production is untouched.
- `adr/0001` to `adr/0007` are written, each naming what it was checked against.
- `BUGS.md` and `ACCEPTANCE.md` exist, with every bug tagged `observed` or `from code`.
- All nine files in `specs/` exist.

| ID | Task | Tier | Depends on |
|---|---|---|---|
| M0-1 | Branch and move the legacy backend | Cheap | none |
| M0-2 | Workspace skeleton | Mid | M0-1 |
| M0-3 | Architecture guard script | Cheap | M0-2 |
| M0-4 | CI | Cheap | M0-3 |
| M0-5 | Build stamp and Dockerfile | Cheap | M0-2 |
| M0-6 | Staging deploy | Mid | M0-5 |
| M0-7 | Decision records | Top | none |
| M0-8 | Bug list and acceptance scenarios | Top, main session | M0-9 |
| M0-9 | Specs of the current behaviour | Mid, nine agents in parallel | M0-1 |

M0-7 and M0-9 do not depend on the scaffolding and can start at once. M0-8 follows M0-9.

M0-10 (a production patch for the open search routes) was removed: decision D5 leaves production unchanged until cutover.

---

### M0-1. Branch and move the legacy backend
- **Change:** create branch `v2` from `recovery/2026-09-02`. Run `git mv backend backend-legacy`. Add `backend-legacy/README.md` saying: reference only, not built by CI, deleted in M8.
- **Do not:** edit any legacy source file. Do not move `frontend/` or `core-ui/`.
- **Verify:** `cd backend-legacy && cargo check` still passes; `git status` shows only renames and the README.

### M0-2. Workspace skeleton
- **Read:** ARCHITECTURE sections 1, 2 and 13.
- **Create:** `backend/Cargo.toml` (workspace, shared dependency versions, workspace lints), `backend/clippy.toml`, `backend/rustfmt.toml`, and `backend/crates/{core,store,engine,providers,server}` each with `Cargo.toml` and `src/lib.rs`; `server` also has `src/main.rs` that starts an axum server with `GET /api/health`.
- **Do:**
  - Crate names `flasharr-core`, `flasharr-store`, `flasharr-engine`, `flasharr-providers`, `flasharr-server`; binary name `flasharr`.
  - Dependencies per crate exactly as ARCHITECTURE section 2 allows. Take versions from `backend-legacy/Cargo.toml`; do not upgrade anything in this task.
  - Workspace lints: forbid `unsafe_code`; deny clippy `unwrap_used`, `expect_used`, `panic`; set the function-length lint threshold to 80 and allow unwrap in tests. Check the exact lint and configuration names in the clippy documentation; if a name here is wrong, use the right one and say so.
  - Port from `FLASHARR_PORT`, default 8484; data directory from `FLASHARR_APPDATA_DIR`.
- **Verify:** `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`, `cargo run -p flasharr-server` then `curl localhost:8484/api/health`.

### M0-3. Architecture guard script
- **Read:** ARCHITECTURE sections 2 and 13.
- **Create:** `scripts/check-architecture.sh`, `scripts/check-architecture.test.sh`.
- **Do:** the script exits non-zero and names the offender when:
  1. a `.rs` file under `backend/crates/*/src` has more than 500 lines, not counting files named `tests.rs`, `*_tests.rs` or under a `tests/` directory;
  2. a `.svelte` or `.ts` file under `frontend/src` has more than 500 lines. This check starts in warning mode with an allowlist file `scripts/frontend-size-allowlist.txt` holding today's offenders, so the list can only shrink;
  3. `backend/crates/core/Cargo.toml` mentions `axum`, `reqwest`, `rusqlite`, `r2d2` or `tower`;
  4. a file under `backend/crates/providers/src/<a>/` contains `crate::<b>::` for another provider folder `<b>` other than `common`;
  5. any file under `backend/crates` contains `backend_legacy` or a path into `backend-legacy`;
  6. `fetch(` appears in `frontend/src` outside `lib/api/` (warning mode with an allowlist, as in point 2).
- **Verify:** the test script creates a temporary offending file for each rule and shows the guard failing, then passing after removal.

### M0-4. CI
- **Create:** `.github/workflows/ci.yml`.
- **Do:** run on pull requests and on pushes to `v2` and `main`. Jobs: backend (`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`), guard (`scripts/check-architecture.sh`), frontend (`npm ci` in `core-ui` and `frontend`, then `npm run check`, `npm run build`). Cache cargo and npm. `backend-legacy` is not built.
- **Do not:** change `docker-publish.yml`; it keeps publishing from `main`.
- **Verify:** the workflow file parses; if `actionlint` is installed, it passes.

### M0-5. Build stamp and Dockerfile
- **Read:** AUDIT R4, R25.
- **Create:** `backend/crates/server/build.rs`. **Change:** `Dockerfile`, `docker-compose.yml`, the health handler.
- **Do:** `build.rs` passes `VCS_REF` and `BUILD_DATE` from the environment into the binary, defaulting to `unknown`. Health returns `{"status","version","commit","built_at"}`. The Dockerfile builds the `backend/` workspace and the frontend, takes `VERSION`, `VCS_REF`, `BUILD_DATE` as build arguments in the backend stage, keeps UID 911 and the entrypoint. Delete `Dockerfile.production` on this branch.
- **Verify:** `docker build --build-arg VCS_REF=test123 -t flasharr:v2-test .`, run it, and `curl` health shows `test123`.

### M0-6. Staging deploy
- **Read:** `/mnt/ssd/queen-home/claude/skills/deploy-flasharr-lxc112/SKILL.md` and `deploy.sh`.
- **Change:** those two files (they are outside the repository).
- **Do:** add `--staging` to `deploy.sh`. In staging mode: image tag `flasharr:v2-<timestamp>-<sha>`; container name `flasharr-staging`; compose project in `/opt/flasharr-staging`; a free host port (check with `ss -ltn` on the LXC first; 8585 if free); data directory `/mnt/appdata/flasharr-staging`; its own download directory. Pass `VCS_REF` as a build argument and, after starting, compare `/api/health` `commit` with the local `git rev-parse --short HEAD`. Staging mode must never tag `flasharr:latest`, never touch the `flasharr` container, and never read or write `/mnt/appdata/flasharr`. Staging mode runs only when the checkout is on `v2` or a branch made from it. Production mode refuses to run from such a branch until cutover (M8-5), so a routine production deploy cannot ship the unfinished rewrite by accident.
- **Approval:** the user gave standing approval on 2026-11-10 to create and redeploy the staging container (decision D11). The main session runs it; subagents never touch LXC 112.
- **Verify:** production container id and image are identical before and after; staging health shows the commit.

### M0-7. Decision records
- **Read:** REFACTOR_PLAN sections 1 and 7; ARCHITECTURE; AUDIT section 3.
- **Create:** `docs/refactor/adr/0001` to `0007`, each with Context, Decision, Reasons, Consequences, and "Checked against" listing the documentation consulted.
  1. `0001-crate-boundaries.md`: the five crates and their rules.
  2. `0002-persistence.md`: rusqlite, one blocking-thread access helper, numbered SQL migrations. Compare a hand-written migrator with an existing migrations crate and pick one.
  3. `0003-realtime-transport.md`: WebSocket (decision D2, the user's choice) with the protocol of ARCHITECTURE section 8. Check against documentation: how the server framework accepts a WebSocket upgrade and reads the session cookie; that browsers send cookies and an `Origin` header on the upgrade and offer no automatic reconnect; and whether the qBittorrent Web API offers any push mechanism.
  4. `0004-api-types.md`: how Rust response types become TypeScript types. Build a ten-line spike with the chosen crate and one struct, and record the crate's version and documentation link.
  5. `0005-api-conventions.md`: error shape, list shape, auth rule, route naming.
  6. `0006-settings-and-secrets.md`: typed sections, encrypted secrets, where the key lives (key file in the data directory, overridable by an environment variable).
  7. `0007-plugin-registry.md`: configured instances, rebuild on change, decision D1.
- **Do not:** state a fact about an external tool from memory. Each such claim names where it was checked, or is marked unverified.
- **Done when:** every record is written and names what it was checked against. Nothing waits for acceptance (decision D10); the user reads them after shipping.

### M0-8. Bug list and acceptance scenarios
- **Without the user (decision D6).** Sources, in this order:
  1. The `FIX` rules and open questions in the nine specs (M0-9).
  2. The legacy tests: which fail, once the four missing fixtures are stubbed so the suite compiles.
  3. Production logs on LXC 112, read-only: error and warning lines of the `flasharr` container. Never copy a line that holds a credential, a token or a private URL; describe it instead.
  4. Read-only probing of production through the routes that need no login (AUDIT R5): searches only. Never start, pause or delete a download on production.
- **Create:** `docs/refactor/BUGS.md` (id, area, what happens, what should happen, evidence, and a confidence tag: `observed` when reproduced or seen in a log, `from code` when inferred from reading) and `docs/refactor/ACCEPTANCE.md` (scenarios in "given, when, then" form, each tagged with the milestone that must pass it).
- **Do:** every bug becomes at least one scenario. Add the baseline scenarios from the milestone table in REFACTOR_PLAN section 5. Look for the cause of what the user called updates that are "spamming and not realtime": every place the frontend requests data again on a timer or after an event.
- **Limit:** the list cannot contain a failure only the user has seen. Say so at the top of `BUGS.md`.

### M0-9. Specs of the current behaviour
Nine read-only tasks, one agent each, in parallel. Each writes one file in `docs/refactor/specs/`.

- **Format of every spec:**
  1. Purpose, in three lines.
  2. Rules: numbered, one behaviour each, with the legacy `file:line` it comes from, and a tag `KEEP`, `FIX` (the code is visibly wrong, unfinished or contradicts itself; say why, because M0-8 turns these into `BUGS.md` entries) or `DROP` (with the reason). Tag `KEEP` unless there is a stated reason.
  3. Edge cases and error handling, same format.
  4. External contracts: endpoints called, request and response shapes, error codes, rate limits, timeouts.
  5. Data: tables and settings keys it reads or writes.
  6. Open questions, each with the answer the author would choose and why. Nobody is waiting to answer them.
- **Limit:** 400 lines per spec. Reference the legacy code for detail; do not copy it.
- **Do not:** propose a design. Do not print secret values; name the kind of secret and its location.

| Spec | Legacy files to read | Must answer |
|---|---|---|
| `acquisition.md` | `downloader/*` | States and transitions; retry and backoff numbers; restart recovery; duplicate detection; error classes; progress reporting; mapping of the 11 legacy states to ARCHITECTURE section 3 |
| `placement-import.md` | `downloader/artifact_placement.rs`, `path_builder.rs`, the `move_to_arr_path` and `backfill_arr_paths` functions in `orchestrator.rs`, `arr/artifact_manager.rs`, the `poll_*_import_confirmation` functions in `arr/client.rs` | Naming and folder rules; symlink base; hardlink, symlink or move; how import is requested and confirmed; timeouts |
| `fshare.md` | `providers/fshare/*`, `hosts/*` | Login and session reuse; every endpoint; error codes; account handling; folder crawling and the folder cache; search and season search |
| `search.md` | `api/search.rs`, `api/smart_search.rs`, `api/smart_search/*`, `sources/search.rs`, `utils/*` | Intents; query building; per-source deadlines; dedupe; grouping; scoring inputs; season packs; whether `api/search.rs` and `sources/search.rs` overlap |
| `torrent-debrid.md` | `sources/torrent.rs`, `sources/torbox.rs`, `sources/model.rs`, `torbox/*`, `debrid/*`, `torrent/*` | Prowlarr download references; SSRF guards; TorBox cache check, add, file selection, link refresh, cleanup; fallback rules; qBittorrent sync; whether `torbox/`, `debrid/` and `sources/torbox.rs` overlap |
| `stremio.md` | `stremio/*` | Add-on manifest handling; stream parsing; season packs; how add-on URLs are stored |
| `emulation.md` | `api/indexer.rs`, `api/sabnzbd.rs`, `api/sabnzbd_helpers.rs`, the route mounts in `main.rs` | Exact paths; Newznab parameters, capabilities, categories and XML; id conversion; what the fake NZB carries; SABnzbd modes and their JSON; state mapping to SABnzbd statuses |
| `settings-auth.md` | `config.rs`, `api/settings.rs`, `api/metadata_settings.rs`, `api/auth.rs`, `api/setup/*`, every `std::env::var` site | Every setting key, config key and environment variable; which are secrets; session, API key and throttle rules; setup steps |
| `api-frontend-map.md` | Every `.route(` in the legacy backend; every `fetch(` in `frontend/src` | For each of the 185 routes: method, path, purpose, which frontend file calls it or "unused"; for each frontend page: stores and endpoints it uses |

- **Verify:** each rule cites a legacy location that exists (`grep` a sample of ten per spec).
