# 0008. Ports, as frozen in M1-2

## Context
Task M1-2 turns the port sketches of ARCHITECTURE section 4 into traits in `backend/crates/core/src/ports/`. After this, the adapter lane builds against them in parallel, so their method signatures must hold. The user chose not to review them (decision D10); the main session reviewed them against the nine specs.

## Decision
The traits in `core/src/ports/` are frozen as committed on 2026-11-12. Changing a method signature needs a new decision record. Adding a field to a data struct defined there does not.

Differences from the ARCHITECTURE sketch, and why:

| Port | Change | Reason |
|---|---|---|
| `SearchSource::search` | Returns `RawCandidate`, not `ReleaseCandidate` | ARCHITECTURE section 6 says parsing and scoring happen once, in the core. `specs/search.md` found two parsers with different weights; one parse step prevents that |
| `LinkResolver::resolve` | Returns `ResolveOutcome::Ready(links)` or `Pending { retry_after }` | A debrid service needs time to prepare a cached torrent. The legacy code gave it the 1-10 s cache-check timeout and then failed (`specs/torrent-debrid.md` T13). An explicit "not yet" keeps waiting out of the error classes |
| `LinkResolver::resolve`, `release` | Calling `resolve` again continues the same remote item; `release` is idempotent | The legacy code never removed TorBox items (`specs/torrent-debrid.md`) and could create duplicates on retry |
| `CacheChecker` | Adds `max_batch()` | The service batches hashes; the limit differs per service and is not known from memory |
| `DownloadClient` | Adds `accepts(payload)`; `submit` is idempotent per acquisition | The planner picks a client by what it accepts, without naming qBittorrent (M4-6). Idempotent submit makes restart recovery safe |
| `MetadataProvider::resolve_ids` | Takes `(MediaKind, &ExternalIds)` and returns `ExternalIds` | `specs/emulation.md`: TV searches from Sonarr carried no TMDB id, so results could not be named. Mapping all known ids at once covers TVDB→TMDB and IMDb→TMDB |
| `LibraryManager::lookup` | `Ok(None)` only when the manager answered "not found"; any failure is an error | `specs/placement-import.md`: a failed lookup was read as "not found" and triggered an automatic add |
| `LibraryManager::import_status` | An upgrade counts as imported only when the new file replaced the old | `specs/placement-import.md`: upgrades were never imported because "a file exists" passed the check |
| `AcquisitionRepo::save_if_state` | Compare-and-set on the stored state | `specs/acquisition.md` rule 9: user actions and workers overwrote each other |
| `UserRepo::create_first` | Fails if any user exists | Two setup requests racing must not both create an administrator |
| `SecretStore` | A value that cannot be decrypted reads as `None` | Record 0006: losing the key must not crash the server |
| `IdGenerator`, `Clock` | Added | Deterministic tests of app services |
| `FileOps::place` | One method with a `LinkKind` | Placement chooses hardlink, symlink, copy or move by configuration |

Not added now, though the sketch lists them:

- `CatalogIndex`: no implementation or fake needs it before M3-4, which adds it with its own record.
- `EventBus`: the bus is a concrete type in `core/src/app/events` (M1-7) and is itself testable; a trait would have one implementation.
- `ApiKeyRepo`: the emulation API key must be shown to the user to paste into Sonarr and Radarr, so it is a secret in the `SecretStore` (scope `auth`, name `api_key`) and compared in constant time. Table `api_keys` is dropped from migration 0001.

## Consequences
- Every port gets an in-memory fake in `core/src/testing/`, compiled for tests and behind the `testing` feature for other crates.

## `CatalogIndex` (added 2026-11-13, M3-4 part A)

Added under this record's own allowance (the record reserved it for M3-4). The port lives in `core/src/ports/catalog.rs` with the in-memory fake in `core/src/testing/catalog.rs`:

| Method | Decision | Why |
|---|---|---|
| `upsert(&[CatalogItem])` | Batch upsert keyed by `(source_id, source_item_id)` | The crawler writes page-sized batches; a whole-sync replace is the caller's `remove_missing` call, not a second write mode |
| `remove_missing(source, keep_ids)` | Drops a source's items not named in `keep_ids` | The "full sync keeps a failed source's old items" rule (`specs/fshare.md` rule 41, FIX): the crawler says what to keep after a successful crawl, so a failed source keeps its items by default |
| `remove_source(source)` | Clears a source entirely | Deleting or disabling a source must remove its results from search |
| `search(&CatalogQuery)` | Text query with optional kind/year/season/episode and a limit; returns hits with a rank | The `SearchSource` for a file host is a read of this port (M3-3). Release-name parsing stays in the domain (M3-2), so the index stores only raw names |
| `has_items(source)` | Existence check | The crawler's first crawl and the settings UI both ask "is this source usable" without a full search |

Deliberately absent: a media-identity query by TMDB id (`folder_tmdb_map` in the legacy schema). The legacy mapping stored media type and TMDB id per item, and its `tv`-always bug hid movie results (rule 46, FIX). The new index answers `kind`/`year`/`season`/`episode` from the parsed name, not a stored mapping; if a later milestone needs id-based lookup it is a new port method with its own record. The media index columns still exist in the store (`catalog_media_index`) for fast season queries; they hold the parsed values, not a provider mapping.

Schema (migration `0003_catalog.sql`, M3-4 part B): `catalog_sources` (source id and state), `catalog_items` (the upsert target, FTS5 over `name`), `catalog_media_index` (parsed title, year, season, episode per item, for the season planner).
- Adapters return `RawCandidate` and never parse release names themselves.

## Checked against
- `specs/search.md`, `specs/torrent-debrid.md`, `specs/emulation.md`, `specs/placement-import.md`, `specs/acquisition.md`, `specs/settings-auth.md`, as cited above.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test -p flasharr-core` pass with the traits in place.

## Field additions since the freeze

Allowed by this record without a new one; listed so nobody has to diff for them.

| Date | Type | Field | Why |
|---|---|---|---|
| 2026-11-12 | `ClientJob` | `resolver: Option<ProviderId>` | The engine refreshes expired links through the resolver that issued them (M2-3) |
| 2026-11-12 | `ClientItemState::Errored` | `class: ErrorClass` | The supervisor tells "wait and retry" from "fail" without parsing messages (M2-3) |
| 2026-11-12 | `Acquisition` | `progress: Option<Progress>` | Lists show progress without a second query (M2-4) |
| 2026-11-12 | `Acquisition` | `files: Vec<AcquisitionFile>` | Placement records where each file went (M2-6); stored in `acquisition_files` |
| 2026-11-13 | `FileOps` | methods `is_placed(source, target, kind)` and `confined(root, path)` | Placement must be safe to run twice (recognise its own symlink, hard link, copy or move after a crash) and must refuse a library folder that is a symlink leading outside the root (legacy `artifact_placement.rs` did both on the real filesystem; the port could express neither). Required, not defaulted: a default `false` would silently break idempotency in a new implementation. Only `RealFileOps` and `FakeFileOps` implement the port (M2-6) |
| 2026-11-13 | `LinkKind` | `Serialize`, `Deserialize` (snake_case) | The `library` settings section stores the chosen kind |

Known gap: `DirectLink` does not carry the locator it came from, so the Fshare resolver keeps a bounded in-memory map for `refresh`. After a restart the supervisor resolves again from the acquisition's locator. Adding a `source` field would remove the map; it was not needed for M2.
