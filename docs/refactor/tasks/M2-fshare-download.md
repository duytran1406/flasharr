# M2. Fshare download

**Goal:** the new acquisition pipeline and download engine, proven end to end with the simplest source: an Fshare link pasted by the user.

**Exit criteria, on staging:**
- Paste an Fshare file link; the file downloads and ends at the expected path.
- Pause and resume work. Restarting the container mid-download resumes from the bytes already on disk.
- An expired direct link is refreshed without failing the download.
- A wrong Fshare password shows a clear error in the UI and marks the provider unhealthy.
- Every M2 scenario in `ACCEPTANCE.md` passes.

| ID | Task | Tier | Depends on |
|---|---|---|---|
| M2-0 | Kickoff | Top | M1 |
| M2-1 | Fshare client and link resolver | Mid | M1-2 |
| M2-2 | Fshare accounts and settings | Cheap | M2-1, M1-4 |
| M2-3 | Download engine | Top | M1-2 |
| M2-4 | Acquisition store | Mid | M1-3 |
| M2-5 | Acquisition service and supervisor | Top | M2-3, M2-4 |
| M2-6 | Placement | Mid | M2-5 |
| M2-7 | Acquisitions API | Mid | M2-5 |
| M2-8 | Downloads screens | Mid | M2-7 |
| M2-9 | Staging check | Cheap, main session | all |

M2-1, M2-3 and M2-4 run in parallel. M2-1 sets the layout that every later provider adapter copies.

---

### M2-1. Fshare client and link resolver
- **Read:** `specs/fshare.md`; ARCHITECTURE sections 4 and 12; legacy `providers/fshare/host.rs` (1,585 lines, 0 tests), `compatibility.rs`.
- **Create:** `providers/src/common/{mod,http,net_guard}.rs`; `providers/src/fshare/{mod,client,session,models,errors,resolver,health}.rs`; `providers/tests/fixtures/fshare/*.json`; `providers/tests/fshare_contract.rs`.
- **Do:**
  - `common/http.rs`: one function that builds a `reqwest::Client` from a named profile (timeouts, redirect policy, user agent). All providers use it. Timeouts are named constants.
  - `client.rs`: one method per Fshare endpoint in the spec, returning typed models. The app key comes from the settings section, not from source (it is hardcoded at legacy `providers/fshare/host.rs:21`); keep the current value as the default in the settings struct.
  - `session.rs`: login, session reuse and re-login on session expiry, as the spec describes. One login at a time.
  - `errors.rs`: map every Fshare error code in the spec to a `CoreError` class.
  - `resolver.rs`: implements `LinkResolver` for hosted-file locators. `health.rs` implements `ProviderHealth` from the account status call.
  - Fixtures: recorded responses with email, tokens and session ids replaced. If no recording is available, build them from the legacy response structs and mark the file as reconstructed.
- **Tests:** contract test per endpoint from fixtures; session expiry then re-login; each error code maps to the right class. One live test marked `#[ignore]` reading credentials from the environment.
- **Do not:** port folder crawling or search here (M3).
- **Must pass** (`ACCEPTANCE.md` part B): B-SEC-11 (in `providers/src/common/http.rs`: never forward credentials across a redirect).

### M2-2. Fshare accounts and settings
- **Read:** `specs/fshare.md` (accounts); legacy `providers/fshare/accounts.rs`.
- **Create:** `providers/src/fshare/settings.rs`; `server/src/http/routes/providers_fshare.rs`; DTOs.
- **Do:** settings section with accounts (email in settings, password in the secret store), the active account, and the app key. Endpoints to list, add, remove, switch and test an account. Responses never contain a password.
- **Tests:** add, switch, remove; the test endpoint reports health; secrets never appear in a response body.

### M2-3. Download engine
- **Read:** `specs/acquisition.md` (engine, retries, progress); ARCHITECTURE sections 4 and 7; AUDIT R30; legacy `downloader/engine_simple.rs`, `error_classifier.rs`, `progress.rs`.
- **Create:** `engine/src/{lib,client,job,transfer,resume,retry,progress,limits}.rs`; `engine/tests/{common/server.rs,transfer.rs}`.
- **Do:**
  - Implements `DownloadClient`. A job is a list of direct links plus target paths and a `LinkResolver` handle for refresh.
  - `transfer.rs`: single-stream download with a `Range` header when a partial file exists. If the server answers 200 to a range request, restart from zero. Write to a `.part` file and rename on completion. Verify the final size against the expected size when known.
  - `retry.rs`: port the legacy classifier's rules into `CoreError` classes with its 6 tests. Backoff numbers come from the spec and are named constants.
  - On an expired or rejected link, call `LinkResolver::refresh` and continue from the current offset.
  - `control`: pause, resume and cancel through a cancellation token per job. `snapshot` lists jobs with bytes done.
  - `limits.rs`: a global concurrency limit and an optional speed limit from settings.
  - `progress.rs`: emits `ClientEvent::Progress` at most once per second per job.
- **Tests:** against a local test server: full download; resume after cancel; server ignores `Range`; link expires mid-transfer and is refreshed; server drops the connection and the engine retries; size mismatch fails; concurrency limit holds.
- **Do not:** add segmented downloads (non-goal).
- **Must pass** (`ACCEPTANCE.md` part B): B-SEC-13, B-SEC-21.

### M2-4. Acquisition store
- **Read:** ARCHITECTURE sections 3 and 10.
- **Create:** `store/migrations/0002_acquisitions.sql`; `store/src/repos/acquisitions.rs`.
- **Do:** tables `acquisitions`, `acquisition_steps`, `acquisition_files`. `AcquisitionRepo`: insert; load; update state with an expected previous state (compare-and-set, so two writers cannot both win); record step results; list with sort, filter, limit and cursor; list unfinished.
- **Tests:** compare-and-set rejects a stale writer; list sorting and filtering; cursor paging is stable under inserts.

### M2-5. Acquisition service and supervisor
- **Read:** `specs/acquisition.md`; ARCHITECTURE section 7; legacy `downloader/duplicate_detector.rs`, `debrid/restart.rs`.
- **Create:** `core/src/app/acquisition/{mod,service,planner,supervisor,recovery,dedupe,progress}.rs`.
- **Do:**
  - `service.rs`: create from a locator and an origin; control (pause, resume, cancel, retry, remove); queries.
  - `planner.rs`: for now, hosted file gives one step through the engine. The planner takes its inputs through ports so M4 can extend it.
  - `supervisor.rs`: one loop that reacts to commands, client events and timers. For each change: compute `transition()`, write it with compare-and-set, then perform the side effect, then publish the event. Failures follow the table in ARCHITECTURE section 3.
  - `recovery.rs`: on start, load unfinished acquisitions, take each client's snapshot, and decide per item: continue, resubmit, or fail. Use the rules the spec marks `KEEP`.
  - `dedupe.rs`: the duplicate rules from the spec.
  - Progress is held in memory and flushed every few seconds and on each state change.
- **Tests, all against fakes:** happy path; pause and resume; rate limit goes to `Waiting` and returns; transient error retries then fails after the limit; crash between "state written" and "side effect done" recovers without a duplicate submit; duplicate request is rejected or merged as the spec says; cancel during every state.
- **Do not:** write any provider name in this module. If a decision needs to know the provider, it is missing from a port.

### M2-6. Placement
- **Read:** `specs/placement-import.md`; legacy `downloader/artifact_placement.rs` (5 tests), `path_builder.rs`.
- **Create:** `core/src/app/import/{mod,placement,naming}.rs`; `server/src/infra/fileops.rs` (the `FileOps` implementation).
- **Do:** port the naming and folder rules and the 5 tests. Placement is a stored step: plan the moves, write the plan, perform them, record the result. It is safe to run twice. The download root and the "real base" used for symlinks are settings (legacy `FLASHARR_SYMLINK_REAL_BASE`).
- **Tests:** naming table from the spec; rerun after a partial placement completes it; a path that would leave the configured roots is rejected.

### M2-7. Acquisitions API
- **Read:** ARCHITECTURE section 9; `adr/0005`.
- **Create:** `server/src/http/routes/acquisitions.rs`; `server/src/http/dto/acquisitions.rs`.
- **Do:** `GET /api/acquisitions` (sort, filter, limit, cursor), `GET /api/acquisitions/{id}`, `POST /api/acquisitions` (from a link), `POST /api/acquisitions/{id}/{pause|resume|cancel|retry}`, `DELETE /api/acquisitions/{id}`, `POST /api/acquisitions/batch` for the same actions on many. Events on topic `acquisition`: `created`, `updated`, `progress`, `removed`. Add `acquisitions` to capabilities.
- **Tests:** each endpoint; batch partial failure returns per-item results with the right status; auth.

### M2-8. Downloads screens
- **Read:** `specs/api-frontend-map.md` (downloads page); legacy store `lib/stores/downloads.svelte.ts` (1,342 lines), `components/downloads/*` (7 files, 4,542 lines).
- **Create:** `lib/stores/acquisitions.svelte.ts`, `lib/stores/acquisitions.reducer.ts` with tests, `lib/components/downloads/view-model.ts`. **Change:** `routes/downloads/+page.svelte`, `components/downloads/*`, `components/add-download/*`. **Delete:** `lib/stores/downloads.svelte.ts`, `lib/stores/downloads.ts` when nothing imports them.
- **Do:** the store loads a page over HTTP and applies events through a pure reducer; on `resync` it reloads. Sorting and filtering are sent to the server. The table and the mobile view both render from `view-model.ts`, so row logic exists once. Split any component over 500 lines by visible section. The add-download dialog accepts an Fshare link.
- **Tests:** reducer tests for each event and for resync.
- **Verify:** on a local run with the real backend: add, pause, resume, cancel, remove, batch actions.

### M2-9. Staging check
- **Main session (decisions D3 and D13).** Deploy to staging. Run the M2 scenarios with small real files, including a container restart mid-download. Test D3: log in to the same Fshare account from staging while production is logged in, and record whether either session is dropped. If production's session is dropped, stop using the account on staging and test against the fake host until cutover. Record results in `RESULTS.md`.

