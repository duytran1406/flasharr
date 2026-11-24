# 0018. Unified self-managed downloader (M11)

## Context

Flasharr's acquisition engine runs HTTP downloads itself but delegates torrents to an
external qBittorrent instance. This splits the acquisition experience: Flasharr-driven
downloads appear alongside user-managed torrents on the Download page, and Flasharr
cannot download without a configured external client. The engine study for M11
(`tasks/M11-unified-downloader.md`) compared gopeed (Go, MIT) and Ghost-Downloader-3
(Python/PyQt, GPL-3.0) and chose to grow `flasharr-engine` into a single self-managed
downloader with segmented HTTP and native BitTorrent.

## Decision

1. **One downloader.** `flasharr-engine` executes both HTTP and torrent payloads:
   `Engine::accepts` covers `JobPayload::Links` and `JobPayload::Torrent`. The planner
   stops targeting qBittorrent; no `Executor::External` path is created for
   Flasharr-driven downloads. qBittorrent is demoted to (a) a one-shot, flag-gated
   migration reader that imports matching torrent *records* (state, size, timestamps —
   never data) into acquisitions and (b) an optional external-client plugin for
   user-managed torrents, served by the existing torrents page slice.
2. **Segmented HTTP, engine-internal.** Multi-connection range downloads with
   slow-start connection growth, dynamic split / steal-half rebalancing, `set_len`
   pre-allocation, and `If-Range` validation on resume. Segment state is crash-recovery
   data owned by the executor: a binary sidecar `<final>.segrecord`
   (`"FSRG" u32 | total u64 | N × (start, position, end) u64 LE`) beside the `.part`,
   rewritten atomically on the progress tick, deleted on finalize. **Sidecar absence
   means complete**; sidecar absent with `.part` present falls back to the legacy
   append-resume, so in-flight downloads survive the deploy. Probe-gated: segmented
   mode only when the server honours ranges, the size is known, and the resolver marks
   the URL reusable. Anything else degrades to the existing single-stream path — worst
   case "no faster than today", never data loss.
3. **Native BitTorrent via rqbit.** New dependency `librqbit` (pure Rust BT client, Apache-2.0; `rqbit` on crates.io is its binary facade),
   added to the engine crate as a library: one shared `Session` per process under the
   task supervisor. rqbit's own piece storage is the primary resume data; the engine
   persists only `{info_hash, selected_files, staging_dir, progress}`. If the T-B1
   spike shows rqbit unsuitable, the named fallback is libtorrent bindings; the
   decision is made at the spike gate and recorded, not silently.
4. **Frozen ports.** No `DownloadClient`, `AcquisitionRepo` or `LinkResolver` method
   signature changes. One additive change under 0008's own allowance ("adding a field
   to a data struct does not"): `Executor::Engine` in `core/domain/plan.rs` gains
   `#[serde(default)] transport: Transport` (`Http | NativeTorrent`), so every stored
   `plan_json` shape still loads (back-compat test mandatory). This record amends
   0008's freeze scope to cover that additive change explicitly.
5. **No SQLite migration.** Segment positions live only in the sidecar, which dies
   with its file and survives store/path mismatches; aggregate progress already has
   store columns. rqbit owns piece state on disk.
6. **Domain untouched.** `transition()`, acquisition states and error classes are
   unchanged. Segmentation and BT live inside one Downloading step, invisible to the
   domain. Segment failures map through the existing `Failure` → `CoreError` class →
   supervisor table; new mappings are fatal io errnos (ENOSPC/EDQUOT/EROFS/EIO) →
   `Permanent`, and validator mismatch on resume → `Transient` with
   discard-and-restart.

### Licence

gopeed (MIT) and Ghost-Downloader-3 (GPL-3.0) are studied for design ideas only. No
code is translated or copied from either. The sidecar record layout and the segment
table are specified independently in this record.

## Consequences

- The Download page shows every acquisition — HTTP and native-BT together.

### Amendment (2026-11-24, session `uitest`, branch `v2-remove-qbittorrent`)

Decision 1 is overridden by user directive: qBittorrent is removed entirely rather
than kept as a migration source and optional external-client plugin. The `/torrents`
route, the `providers::qbittorrent` module (including `migration.rs` and the
`FLASHARR_MIGRATE_QBITTORRENT` flag), the `/api/torrents` HTTP surface, the
`torrent:<id>` WebSocket topic, the view machinery, and the frontend `qbitStore`
/ `qbitReducer` / `torrents.svelte` stores and their UI are deleted. Native BT via
librqbit is unaffected — torrents flow through acquisitions as `Locator::Torrent`
and render on `/downloads` like any other source. `POST /api/acquisitions` gained
magnet-URI detection in `locator_for_url` so pasted magnets route through the native
engine without needing the search-session grab path. The migration path is waived:
in-flight qBittorrent transfers stay in qBittorrent; Flasharr's native BT starts
fresh. Recorded in `RESULTS.md` under session `uitest`.
- New `DownloadSettings` fields, serde-defaulted: `segments_per_file: u8` (4, range
  1–16), `max_reassign_kib: u32` (512), `auto_speed_up: bool` (false). ts-rs output
  regenerated after the DTO change.
- rqbit is the only new external dependency of M11; segmentation uses the engine's
  existing tokio + reqwest.
- Risks carried to staging acceptance (T-E): Fshare CDN concurrency, one-time signed
  links burned by probing (resolved by resolve-body reuse), rqbit maturity. Defaults
  (`segments_per_file > 1`, native BT) ship only after the staging script passes.
- Deferred to ROADMAP: `auto_speed_up` activation, per-provider segment defaults,
  YouTube/Bilibili resolver plugins (the HLS journal design is the future blueprint),
  seeding.
