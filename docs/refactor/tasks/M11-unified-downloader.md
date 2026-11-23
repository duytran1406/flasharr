# M11 — Unified self-managed downloader

Status: planned. Design synthesized from a multi-agent study of the current engine,
the qBittorrent path, the domain/store constraints, gopeed (GopeedLab/gopeed, Go, MIT)
and Ghost-Downloader-3 (xiaoyouchr, Python/PyQt, GPL-3.0).

## 1. Goal

One self-managed downloader inside Flasharr that executes everything itself:

- **Direct HTTP** (Fshare links): segmented, multi-connection, resumable — inside
  `flasharr-engine`.
- **Torrents / magnets**: executed **natively** by Flasharr via an embedded BT engine
  (librqbit, pure Rust, Apache-2.0) — no more shelling out to an external qBittorrent instance
  for Flasharr-driven downloads.

Flasharr's own Download page shows only items Flasharr downloaded. qBittorrent stops
being a download path and becomes (a) a legacy migration source for in-flight/finished
records and (b) an optional external-client plugin for user-managed torrents, kept out
of the acquisitions/downloads UI.

Non-goals (stated so they cannot be cited as precedent): embedded JS extension engine
(gopeed-style goja); seeding as a first-class feature; NNTP/Usenet; proxy-per-task.

## 2. Prior-art takeaways (what we borrow, ideas only)

From **gopeed** (primary template — its HTTP fetcher is strictly stronger than ghost's):

1. Two-layer state machines: flat orchestrator scheduling states
   (`running/wait/pause/error/done`) layered under the domain state machine; protocol
   internals are encapsulated in the executor and never exposed. Flasharr already has
   this shape (Acquisition states + engine internals); keep it.
2. **`store()/restore()` snapshot contract**: resume state is protocol-private and
   serialized as opaque data; the orchestrator never knows chunk internals.
3. **Slow-start connection growth** (1 → 2 → 4 → … capped at max) and
   **always-dynamic split of the connection with most remaining work** +
   steal-half work stealing on completion — no fixed chunk table, no chunk queue.
4. **`If-Range`/strong-ETag validator** captured at resolve time, carried on every
   resume Range request; a 200 response on resume is detected and handled (restart),
   never silently merged.
5. **`size_known` authority flag**: "HTTP-confirmed size" vs display hint; resume
   decisions depend on it.
6. **Resolve-phase body reuse + prefetch temp file** for one-time signed URLs (Fshare!):
   the resolver's GET response body is kept open and consumed as the first stream, so a
   one-time link is never burned by a separate probe.
7. **`Stats{Snapshot(durable), Runtime(transient)}`**: durable resume snapshot written
   only when changed; transient telemetry (per-connection speed) feeds WS deltas only.
8. **`run_generation` guard**: monotonic counter checked before applying any async
   completion/error callback — kills stale-callback-after-pause/retry races.
9. **Checksum verify → full re-download** on mismatch (md5/sha1/sha256 when the
   provider supplies one).
10. **HLS journal design** (plan fingerprint hash over segments/keys/IVs, atomic
    tmp+rename, discard-on-mismatch, per-task staging dir) — the blueprint for the
    future YouTube/Bilibili resolver plugins (segmented DASH/HLS streams).

From **ghost-downloader-3**:

- The fixed-layout binary sidecar record (`(start, position, end)` triples, rewritten
  on a 1 s tick) — cheap crash-safe resume journal. We use it for the HTTP path.
- The **auto-speed-up feedback loop** (add connections only if measured throughput
  actually rose) — shipped default-off behind a setting.

**Licence rule**: both are studied for design only. gopeed is MIT, ghost is GPL-3.0 —
no code is translated or copied from either; recorded in the ADR.

## 3. Architecture after M11

```
                 ┌──────────────── flasharr-engine (the one downloader) ───────────────┐
 Acquisition ─►  │  http.rs    segmented multi-connection HTTP executor                 │
 Plan/Steps      │  bt.rs      rqbit-backed torrent executor (native BT)                │
                 │  segment/   probe, workers, rebalance, sidecar record, validators    │
                 │  job.rs / resume.rs / retry.rs / runner.rs / progress.rs (existing)  │
                 └──────────────────────────────────────────────────────────────────────┘
                        providers/fshare (resolver)     providers/qbittorrent
                        (link → JobPayload::Links)      (legacy migration + optional
                                                         external-client plugin only)
```

- **No new crate.** All work lands in `flasharr-engine` + `flasharr-core` types +
  wiring. `providers::qbittorrent` slims to what the torrents UI slice and migration
  need.
- **Engine::accepts** covers `JobPayload::Links` and `JobPayload::Torrent` — planner,
  supervisor, recovery, client_events see exactly one client. No `Executor::External`
  path is created for Flasharr-driven downloads.
- **Domain unchanged**: `transition()`, states, error classes untouched. Segmentation
  and BT are inside one Downloading step, invisible to the domain. Store-before-side-
  effect holds; segment/piece positions are crash-recovery data owned by the executor,
  never domain state, never the store.
- **Ports**: no `DownloadClient`/`AcquisitionRepo`/`LinkResolver` signature changes.
  Additive only: `Executor::Engine` gains serde-defaulted `transport: Transport`
  (`Http | NativeTorrent`); back-compat test proves every stored `plan_json` shape
  still loads. Covered by ADR-0018 (amends ADR-0008's freeze for additive changes).

### 3.1 HTTP executor (segmented)

- **Mode gate**: probe (`bytes=0-0`, fallback `Range: 0-1`, then Content-Length) →
  segmented mode iff range-ok AND size known AND resolver marked the URL reusable.
  Otherwise the existing single-stream `attempt()` path, kept verbatim as the
  degraded mode. Worst case is "no faster than today", never data loss.
- **One-time links**: resolve-body reuse. The resolver's response body is consumed as
  the primary stream (prefetch to temp file while the download is queued), probe only
  when the resolver marks the URL multi-use. If-Range validator captured at resolve.
- **Workers**: slow-start growth 1→2→4→… capped at `segments_per_file` (default 4,
  range 1–16); dynamic split of the connection with most remaining work (min 512 KiB
  remainder); steal-half on completion. Each worker opens its own file handle and
  writes at absolute offsets into the pre-allocated (`set_len`) `.part`.
- **Persistence**: sidecar `<final>.segrecord` beside the `.part`:
  `"FSRG" u32 | total u64 | N × (start, position, end) u64 LE`, rewritten atomically
  (seek 0, write, flush, truncate) on the existing 1 s tick, deleted on finalize;
  **absence = complete**. Sidecar absent + `.part` present = legacy append-resume, so
  in-flight downloads survive deploy. On resume: re-probe, validate each record and
  the If-Range validator; any disagreement → discard, truncate, restart.
- **Errors**: new mappings only — fatal io errnos (ENOSPC/EDQUOT/EROFS/EIO) →
  `Permanent`; Content-Range/validator mismatch on resume → `Transient` with
  discard-and-restart. Everything else flows through the existing `Failure` →
  `action_for()` → `CoreError` class → supervisor table (ARCHITECTURE §3).
- **Limits**: one global speed limiter token bucket, enforced inside each worker's
  write loop (`limiter.take(chunk)`).

### 3.2 Torrent executor (native BT)

- **New dependency (named by this task, so allowed): `librqbit`** (pure Rust BT
  client, Apache-2.0; T-B1 corrected the plan's rqbit/MIT note). Used as a library: one shared `Session` per process, started through the task
  supervisor with the engine's shutdown signal. If rqbit proves unsuitable during T-B1
  spike, the fallback is libtorrent bindings (named alternative) — decide at the
  spike gate, not silently mid-task.
- Magnet/torrent resolve: add with data download disabled → wait for metadata → build
  the plan (file selection via existing settings; default all files) → download into
  the engine's download_root staging dir → **placement** (copy/move selected files,
  content-sniff existing path) on completion — same Placing/Importing steps as HTTP.
- Resume: rqbit's own piece storage is the primary data; engine persists only
  `{info_hash, selected_files, staging_dir, progress}` — piece state is never
  duplicated into Flasharr's sidecar/store.
- Progress: pull-based tick (existing 1 s runner pattern) sampling rqbit's session
  stats; deltas go out on the existing `acquisition` WS topic. `Stats{Snapshot,
  Runtime}` split applies (telemetry never persisted).
- Auth/redirect handling: ADR-0009's auth-fallback semantics apply to torrent
  resolvers the same way they do today.

### 3.3 qBittorrent demotion

- `providers::qbittorrent` keeps: descriptor/settings, connection health (dashboard
  integrations tile), torrent listing/pollers for the existing torrents UI slice, and
  a **one-shot migration reader**.
- It stops being a planner target: planner emits `Executor::Engine` for both HTTP and
  torrent payloads.
- **Migration (T-M)**: on first boot after the cutover flag, for each qBittorrent
  torrent that corresponds to a Flasharr acquisition (matched by category/tag), import
  its record as a completed/failed acquisition row (state, size, timestamps) — records
  only, no data movement; in-flight qBittorrent downloads are allowed to finish in
  qBittorrent and are then imported the same way. ADR-0009's auth-fallback path is
  respected during migration reads.
- User-managed torrents (added directly to qBittorrent, never Flasharr acquisitions)
  stay visible only on the torrents page, clearly separated from Flasharr downloads.
- After migration completes the qBittorrent instance is no longer required; the
  plugin degrades to "not configured" without affecting Flasharr downloads.

### 3.4 Frontend

- Download page: acquisitions only. Default `sourceFilter` = Flasharr-sourced;
  qBittorrent rows are removed from `buildDisplayRows` merging (torrents page remains
  the place for external-client rows).
- Torrent detail: file/piece progress from the acquisition WS topic (engine-provided),
  replacing the qBittorrent `sync/maindata` shapes on the acquisition path; the
  torrents page keeps its own shapes.
- New `DownloadSettings` fields (serde-defaulted): `segments_per_file: u8` (4),
  `max_reassign_kib: u32` (512), `auto_speed_up: bool` (false), plus existing BT
  settings (file selection defaults). `scripts/generate-api-types.sh` after any DTO
  change.

## 4. Tasks

Each task: branch `v2-m11-<t>` from `v2`, gate = command whose output proves it,
assumptions recorded in `docs/refactor/RESULTS.md`.

- **T-A0 — ADR + scaffolding.** Write `adr/0018-unified-downloader.md` (amends 0008
  freeze scope for additive changes; sidecar-over-SQLite rationale; rqbit dependency;
  native BT in scope, seeding out; licence note; qBittorrent demotion). Task block
  this file. `segment/` module skeleton: `Segment`, `SegmentTable`, sidecar record
  round-trip + unit tests (absent = complete; stale = restart). Gate:
  `cargo test -p flasharr-engine`.
- **T-A1 — probe + pre-allocation, still single-stream.** `segment/probe.rs`,
  `set_len` pre-alloc, mode enum on `FileTarget`; 206/200/416 rules unchanged;
  one-time-link rule (no probe when resolver says single-use). Extend
  `tests/transfer.rs`. Gate: `cargo test -p flasharr-engine`.
- **T-A2 — multi-connection.** Workers, slow-start, dynamic split/steal, sidecar
  flushed on the 1 s tick, deleted on finalize. Tests-first: range server asserts
  concurrent ranges tile `[0,size)` with no gap/overlap; kill-mid-stream restart
  matches fixture hash; slow-connection rebalance completes; 200-on-range degrades;
  If-Range change-on-resume restarts cleanly. Gate:
  `cargo test -p flasharr-engine transfer::segment`.
- **T-A3 — errors, limits, link refresh.** ENOSPC-class → Permanent; per-connection
  resolver refresh with size-match validation (server rotates URLs mid-download);
  global limiter under N workers; `run_generation` guard on async callbacks; checksum
  verify when the provider supplies a hash. Gate: full engine suite.
- **T-B1 — rqbit spike.** Add `rqbit` to the engine crate (named dependency); minimal
  magnet → metadata → download-to-staging integration test against a local seeder
  (rqbit's own test helpers). **Gate/decision point:** metadata round-trip +
  controlled shutdown + resume-from-piece-storage all pass, else fall back to
  libtorrent bindings with a written rationale. Gate:
  `cargo test -p flasharr-engine bt::spike` (then integrated or reverted).
- **T-B2 — torrent executor.** `bt.rs` behind the same executor shape: resolve
  (metadata) → plan (file selection) → download → placement; `Engine::accepts` gains
  Torrent; `Executor::Engine.transport` field + serde back-compat test for every
  stored plan shape; planner emits Engine for torrent payloads; progress tick + WS
  deltas; ADR-0009 auth-fallback tests ported. Gate: `cargo test --workspace`,
  `scripts/check-architecture.sh`.
- **T-C — qBittorrent demotion + migration.** Planner stops targeting qBittorrent;
  migration reader imports matching torrent records (one-shot, flag-gated, records
  only); torrents UI slice and health checks preserved; `providers::qbittorrent`
  slimmed (mirror/pollers retained only where still consumed). Gate: workspace tests
  + new migration test (fixture qBittorrent state → expected acquisition rows).
- **T-D — frontend.** Download page acquisitions-only (filter default + drop torrent
  merge); torrent detail off `sync/maindata` on the acquisition path; settings page
  gains the new fields. Gate: `npm run check && npm test && npm run build`, then
  `scripts/check-all.sh --frontend`.
- **T-E — staging acceptance.** `scripts/staging/m11-unified-downloader-acceptance.mjs`
  (pre-approved for staging only, PASS/FAIL only): (1) large Fshare file completes
  with ≥2 concurrent connections observed; (2) kill flasharr mid-download, restart,
  resumes from sidecar and completes with matching hash; (3) magnet completes natively
  end-to-end without qBittorrent reachable; (4) download page shows no qBittorrent
  rows; (5) torrents page + dashboard integration health still render.
  **Gate: PASS on flasharr-staging before `segments_per_file > 1` or native BT ships
  as default.**

Deferred to ROADMAP: `auto_speed_up` activation (after Fshare throttling measured on
staging); per-provider segment defaults; YouTube/Bilibili resolver plugins using the
HLS journal design (§2.10); seeding.

## 5. Test strategy (repo conventions)

- Domain: no state-machine changes → mandatory serde back-compat test on old
  `plan_json` shapes only.
- Engine: integration tests against local servers the engine starts (range-capable,
  range-refusing, URL-rotating, throttled) + local seeder for BT.
- Providers: contract tests against sanitized fixtures, unchanged.
- Store: unchanged — prove with existing suite (no migration in M11).
- Server: router-level acquisition flow through the single client; migration reader
  tested with fixtures; `check-architecture.sh` clean.
- Frontend: vitest for the downloads filter/store changes; `npm run check`.
- Final proof per task: `scripts/check-all.sh --frontend` output pasted into
  `docs/refactor/RESULTS.md`.

## 6. Risks

- **Fshare CDN concurrency** — the mode gate makes the downside "no faster than
  today". Retire in T-E-1 before defaults flip.
- **One-time links burned by probing** — resolved by resolve-body reuse + resolver
  reuse marking (T-A1). This is the sharpest correctness risk; test it first.
- **rqbit maturity for Flasharr's needs** — T-B1 is an explicit decision gate with a
  named fallback, not a sunk cost.
- **qBittorrent migration edge cases** (unmatched categories, hardlinks, renaming) —
  records-only import, flag-gated, rerunnable; data is never moved or deleted.
- **Guard rails**: split `segment/`/`bt.rs` into submodules from the start; no
  unwrap/panic; all spawned workers/tickers/Session go through the task supervisor.
