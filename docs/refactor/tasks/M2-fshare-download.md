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
| M2-2 | (folded into M2-1 at kickoff) | | |
| M2-3 | Download engine | Top | M1-2 |
| M2-4 | Acquisition store | Mid | M1-3 |
| M2-5 | Acquisition service and supervisor | Top | M2-3, M2-4 |
| M2-6 | Placement | Mid | M2-5 |
| M2-7 | Acquisitions API | Mid | M2-5 |
| M2-8 | Downloads screens | Mid | M2-7 |
| M2-9 | Staging check | Cheap, main session | all |

M2-1, M2-3 and M2-4 run in parallel. M2-1 sets the layout that every later provider adapter copies.

**Kickoff changes (2026-11-12, M2-0):** M2-2 is folded into M2-1, because an Fshare account is now a plugin instance edited with M1's generic form and endpoints. The engine's job names its resolver through a new `ClientJob` field. The engine keeps no database; after a restart, recovery resubmits and the engine resumes from the `.part` file. Progress travels inside `ClientEvent::Changed`. B-ACQ-20 moves to M5 (it needs Radarr). B-ACQ-07 and B-ACQ-21 are already met by M1-1's transition test and the workspace lints.

---

### M2-1. Fshare plugin: client, sessions, link resolver, health
- **Read:** `specs/fshare.md`; `adr/0007`, `adr/0008`; ARCHITECTURE sections 4, 5 and 12; legacy `providers/fshare/host.rs` (1,585 lines, 0 tests), `compatibility.rs`, `accounts.rs`. The plugin registry and the demo plugin (`server/src/bootstrap/demo_plugin.rs`) show how a plugin is described and registered.
- **Create:** `providers/src/common/{mod,http,net_guard}.rs`; `providers/src/fshare/{mod,client,session,models,errors,links,resolver,health,descriptor}.rs`; `providers/tests/fixtures/fshare/*.json`; `providers/tests/fshare_contract.rs`. **Change:** one registration line in `server/src/bootstrap/wiring.rs`.
- **Do:**
  - `common/http.rs`: one function that builds a `reqwest::Client` from a named profile (timeouts, redirect policy, user agent). All providers use it. Timeouts are named constants. Credentials and auth headers are never sent across a redirect to another host.
  - The plugin `fshare`: one instance per account. Fields: `email`, `password` (secret), `app_key` (advanced; default today's value from the spec). Implements `LinkResolver` for hosted-file locators of Fshare and `ProviderHealth` from the account call; the health message carries the account type, VIP expiry and quota when Fshare reports them.
  - `client.rs`: one method per Fshare endpoint in the spec, returning typed models. `session.rs`: login, session reuse and re-login on expiry; one login at a time per instance; a back-off counter that rises by one per failed login. Sessions belong to an instance and are dropped when the instance's credentials change.
  - `links.rs`: one parser for file and folder links, with and without `des` or `token`, used at paste time and at resolve time.
  - `errors.rs`: map every Fshare error code in the spec to a `CoreError` class, keeping the cause in the message (bug B-FSH-05).
  - Fixtures: recorded responses with email, tokens and session ids replaced; if none is available, build them from the legacy response structs and mark the file as reconstructed.
- **Tests:** contract test per endpoint from fixtures; session expiry then re-login; each error code maps to the right class; a test server that never answers makes every request end within its timeout. One live test marked `#[ignore]` reading credentials from the environment.
- **Do not:** port folder crawling or search (M3). Never log a cookie, token or session value.
- **Must pass** (`ACCEPTANCE.md` part B): B-SEC-07, B-SEC-11, B-FSH-04, B-FSH-06 (the plugin test uses the same login code as downloads), B-FSH-07, B-FSH-09, B-FSH-10, B-FSH-12, B-FSH-20; B-FSH-11 at the staging check.

### M2-2. Folded into M2-1
Fshare accounts are plugin instances (M1-12). No separate settings routes.

### M2-3. Download engine
- **Read:** `specs/acquisition.md` (engine, retries, progress); ARCHITECTURE sections 4 and 7; AUDIT R30; legacy `downloader/engine_simple.rs`, `error_classifier.rs`, `progress.rs`.
- **Create:** `engine/src/{lib,client,job,transfer,resume,retry,progress,limits,content,settings}.rs`; `engine/tests/{common/server.rs,transfer.rs}`. **Change:** `core/src/ports/client.rs` (add `resolver: Option<ProviderId>` to `ClientJob`; a field addition, allowed by `adr/0008`) and the fake.
- **Do:**
  - Implements `DownloadClient` for `JobPayload::Links`. The engine is built with a function that returns the `LinkResolver` for a `ProviderId` (the registry provides it in wiring), so it can refresh links.
  - `transfer.rs`: single-stream download with a `Range` header when a partial file exists. If the server answers 200 to a range request, restart from zero. A `416` or a stream that ends early never counts as complete. Write to a `.part` file and rename on completion. Verify the final size against the expected size when known.
  - `content.rs`: after the transfer, reject a file whose first bytes show text, HTML or JSON instead of video (fixtures: MKV, MP4, AVI, TS accepted).
  - `retry.rs`: port the legacy classifier's rules into `CoreError` classes with its 6 tests, without string matching on words such as "resolve". Backoff numbers come from the spec and are named constants. An idle stream is retried with `Range` within an idle timeout.
  - On an expired or rejected link, call `LinkResolver::refresh` and continue from the current offset.
  - No database: `snapshot` lists the jobs in memory. After a restart the supervisor resubmits, and `submit` resumes from an existing `.part` file.
  - `control`: pause, resume and cancel through a cancellation token per job. A cancelled job stops before anything is removed.
  - `settings.rs`: settings section `downloads` registered with the settings service: download root, concurrency (1 to 10; 0 and negatives rejected), optional speed limit. A change applies to new jobs without a restart; lowering concurrency never runs more than the new limit.
  - `progress.rs`: one `ClientEvent::Changed` per job at most once per second, computed once per interval however many sockets listen. Speed is measured over the last few seconds and falls to near zero within 3 s of a stall. Progress never decreases.
  - An unwritable destination fails with an error naming the folder.
- **Tests:** against a local test server: full download; resume after cancel; server ignores `Range`; `416`; early end of stream; link expires mid-transfer and is refreshed; server stalls and the engine retries; size mismatch fails; content check; concurrency limit holds while changed.
- **Do not:** add segmented downloads (non-goal).
- **Must pass** (`ACCEPTANCE.md` part B): B-ACQ-11, B-ACQ-12, B-ACQ-13, B-ACQ-14, B-ACQ-15, B-IMP-11, B-RT-05, B-RT-12, B-RT-13, B-SEC-21; B-SEC-13 at the staging check.

### M2-4. Acquisition store
- **Read:** ARCHITECTURE sections 3 and 10; `core/src/ports/repos.rs` (`AcquisitionRepo` is frozen); the in-memory fake in `core/src/testing/acquisitions.rs` (the store must behave the same).
- **Create:** `store/migrations/0002_acquisitions.sql`; `store/src/repos/acquisitions.rs`. **Change:** `core/src/domain/acquisition.rs` to add `progress: Option<Progress>` to `Acquisition` (a field addition), and the fakes that build acquisitions.
- **Do:** table `acquisitions` with the locator, plan and last error as JSON columns, the dedupe key (`Locator::dedupe_key`) indexed, and progress columns; table `acquisition_files` for the files of each acquisition (name, size, path), used by placement. Implement `AcquisitionRepo`: compare-and-set on the state, so two writers cannot both win; list with filter, newest first, opaque cursor stable under inserts; `find_active_by_locator`. A row whose state is unknown is reported, not read as queued.
- **Tests:** compare-and-set rejects a stale writer; list filtering; cursor paging stable under inserts; an unknown state is an error with the row id.
- **Must pass** (`ACCEPTANCE.md` part B): B-ACQ-08 (store half), B-ACQ-18.

### M2-5. Acquisition service and supervisor
- **Read:** `specs/acquisition.md`; ARCHITECTURE section 7; legacy `downloader/duplicate_detector.rs`, `debrid/restart.rs`.
- **Create:** `core/src/app/acquisition/{mod,service,planner,supervisor,recovery,dedupe,progress}.rs`.
- **Do:**
  - `service.rs`: create from a locator and an origin; control (pause, resume, cancel, retry, retry placement, remove); queries.
  - `planner.rs`: for now, a hosted file gives one step through the engine with the resolver whose `handles()` accepts the locator. The planner takes its inputs through ports so M4 can extend it.
  - `supervisor.rs`: one loop that reacts to commands, client events and timers. For each change: compute `transition()`, write it with compare-and-set, then perform the side effect, then publish the event. Failures follow the table in ARCHITECTURE section 3. Waiting for an import never holds a download slot.
  - `recovery.rs`: on start, load unfinished acquisitions, take each client's snapshot, and decide per item: continue, resubmit, or fail. `Waiting` stays waiting. Use the rules the spec marks `KEEP`.
  - `dedupe.rs`: the duplicate rules from the spec, keyed by `Locator::dedupe_key`.
  - The media kind comes from the request, never from category text. Progress is held in memory and flushed every few seconds and on each state change.
- **Tests, all against fakes:** happy path; pause and resume; rate limit goes to `Waiting` and returns; transient error retries then fails after the limit; resolver fails twice then succeeds; crash between "state written" and "side effect done" recovers without a duplicate submit; duplicate request is rejected or merged as the spec says; cancel during every state; a running download deleted stops before files are removed; a failed acquisition retried 10 minutes later is queued.
- **Do not:** write any provider name in this module. If a decision needs to know the provider, it is missing from a port.
- **Must pass** (`ACCEPTANCE.md` part B): B-ACQ-03, B-ACQ-05, B-ACQ-06, B-ACQ-08, B-ACQ-09, B-ACQ-10, B-ACQ-16, B-ACQ-17, B-IMP-07.

### M2-6. Placement
- **Read:** `specs/placement-import.md`; legacy `downloader/artifact_placement.rs` (5 tests), `path_builder.rs`.
- **Create:** `core/src/app/import/{mod,placement,naming}.rs`; `server/src/infra/fileops.rs` (the `FileOps` implementation).
- **Do:** port the naming and folder rules and the 5 tests. Placement is a stored step: plan the moves, write the plan, perform them, record the result. It is safe to run twice. The download root and the "real base" used for symlinks are settings (legacy `FLASHARR_SYMLINK_REAL_BASE`).
- **Tests:** naming table from the spec; rerun after a partial placement completes it; a path that would leave the configured roots is rejected.
- **Must pass** (`ACCEPTANCE.md` part B): B-IMP-04, B-IMP-05, B-IMP-06, B-IMP-12.

### M2-7. Acquisitions API
- **Read:** ARCHITECTURE section 9; `adr/0005`.
- **Create:** `server/src/http/routes/acquisitions.rs`; `server/src/http/dto/acquisitions.rs`.
- **Do:** `GET /api/acquisitions` (sort, filter, limit, cursor), `GET /api/acquisitions/{id}`, `POST /api/acquisitions` (from a link), `POST /api/acquisitions/{id}/{pause|resume|cancel|retry}`, `DELETE /api/acquisitions/{id}`, `POST /api/acquisitions/batch` for the same actions on many. Events on topic `acquisition` are the existing `AcquisitionChanged` (state and progress) and `AcquisitionRemoved`; a client that sees an unknown id fetches that row. Add `acquisitions` to capabilities.
- **Tests:** each endpoint; batch partial failure returns per-item results with the right status; auth.

### M2-8. Downloads screens
- **Read:** `specs/api-frontend-map.md` (downloads page); legacy store `lib/stores/downloads.svelte.ts` (1,342 lines), `components/downloads/*` (7 files, 4,542 lines).
- **Create:** `lib/stores/acquisitions.svelte.ts`, `lib/stores/acquisitions.reducer.ts` with tests, `lib/components/downloads/view-model.ts`. **Change:** `routes/downloads/+page.svelte`, `components/downloads/*`, `components/add-download/*`. **Delete:** `lib/stores/downloads.svelte.ts`, `lib/stores/downloads.ts` when nothing imports them.
- **Do:** the store loads a page over HTTP and applies events through a pure reducer; on `resync` it reloads. Sorting and filtering are sent to the server. The table and the mobile view both render from `view-model.ts`, so row logic exists once. Split any component over 500 lines by visible section. The add-download dialog accepts an Fshare link.
- **Tests:** reducer tests for each event and for resync.
- **Must pass** (`ACCEPTANCE.md` part B): B-RT-04, B-RT-11, B-RT-13 (subscriber side).
- **Verify:** on a local run with the real backend: add, pause, resume, cancel, remove, batch actions.

### M2-9. Staging check
- **Main session (decisions D3 and D13).** Deploy to staging. Run the M2 scenarios with small real files, including a container restart mid-download. Test D3: log in to the same Fshare account from staging while production is logged in, and record whether either session is dropped. If production's session is dropped, stop using the account on staging and test against the fake host until cutover. Record results in `RESULTS.md`.

