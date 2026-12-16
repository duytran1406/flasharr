# 0019. Embedded Lite *arr SQLite catalog and in-process library ports

## Context

Flasharr `v2` (`0018`) already owns release parsing and Vietnamese-aware scoring
(`flasharr_core::domain::release`), multi-source progressive search and TorBox batch
cache checks (`flasharr_core::app::search`), cached TMDB/TVDB metadata
(`0004_metadata_cache.sql`), multi-segment HTTP + embedded `librqbit` BitTorrent
execution (`flasharr-engine`), and hardlink/copy/move library placement
(`flasharr_core::app::import`).

Despite owning every step of discovery, scoring, downloading, and file placement,
Flasharr still delegated persistent catalog state, quality profiles, and wanted/RSS
timers to external Sonarr and Radarr containers. Bridging those containers required a
7-hop loopback (`providers::arr` outbound REST + `server::emulation::{newznab,sabnzbd}`
fake Usenet XML/multipart endpoints + `/api/hooks/library`, including `0012`), adding
400–600 MiB of external `.NET` runtime memory, volatile in-memory fake-NZB tokens, and
container path-remapping fragility.

Meanwhile, `flasharr_core::ports::library` (`0008`, `0010`, `0013`) already freezes the
complete `LibraryManager` (19 methods) and `LibraryAdmin` (27 methods) traits consumed
by all 59 `/api/library/*` and `/api/arr/*` HTTP routes and `ts-rs` frontend bindings.

## Decision

1. **In-process Radarr-lite and Sonarr-lite behind frozen library ports.** Two
   instances of `EmbeddedLibraryManager` (`LibraryKind::Radarr` for movies and
   `LibraryKind::Sonarr` for TV series) implement `LibraryManager` and `LibraryAdmin`
   directly inside `flasharr-core` (`app::embedded_arr`), with `cache_ttl() =
   Duration::ZERO`. No method signature on `LibraryManager` or `LibraryAdmin` changes.
2. **15-table `STRICT` SQLite schema (`0006_embedded_arr.sql`).** Persistent catalog,
   profile, scheduler, audit, and subtitle state lives in the primary `flasharr.db`
   database under `0002` rules (`STRICT` tables, UTC millisecond `INTEGER` timestamps,
   `PRAGMA foreign_keys = ON`, WAL mode):
   - Configuration & taxonomy: `library_root_folders`, `quality_profiles` (seeded with
     `Standard 1080p`, `Ultra-HD 4K`, and `Vietnamese VIP Preferred`),
     `delay_profiles` (seeded with `Fshare & Debrid Instant`), `library_tags`, and
     `library_collections`.
   - Media catalog & files: `library_movies`, `library_series`, `library_seasons`,
     `library_files` (shared movie/episode on-disk file registry carrying verified
     pure-Rust EBML/MP4 track metadata in `probed_json`), and `library_episodes`
     (supporting N-to-1 multi-episode file links).
   - Automation, audit & subtitles: `wanted_jobs` (`waiting_air_date` | `wanted` |
     `searching` | `held` | `grabbed` | `paused`), `rss_seen` (7-day deduplication
     window), `release_history`, `blocklist` (`dedupe_key` and normalized `info_hash`),
     and `library_subtitles` (sidecar `.srt`/`.ass` and verified `embedded` tracks).
3. **Hexagonal crate boundary (`0001`).** `flasharr-core` defines the pure-Rust catalog
   storage port (`EmbeddedCatalogStore`) with zero database or HTTP dependencies; all
   SQL stays inside `flasharr-store` (`SqliteEmbeddedLibraryRepo`), executing off the
   Tokio runtime via `Store::run` and `Store::tx`.
4. **Source priority & single-best-edition upgrade swap.** Candidate judging enforces
   `Fshare VIP > Cached Debrid (TorBox) > Direct HTTP > Native BitTorrent`, keeping one
   canonical best edition per movie or episode. Post-`Placement` `request_import`
   commits synchronously in SQLite (`< 1 ms`), atomically swapping `library_files`
   references and returning superseded file paths for safe unlinking only once zero
   episodes reference the old file.
5. **Deprecation and removal of loopback emulation.** Once `EmbeddedLibraryManager` and
   its `TaskSupervisor` automation loops (`gates`, `rss`, `wanted`, `failover`,
   `refresh`) are wired in `flasharr-server`, `providers::arr`,
   `server::emulation::{newznab,sabnzbd}` (superseding `0012`), and `/api/hooks/library`
   are removed, with one-shot migration handled by a dedicated Sonarr/Radarr snapshot
   importer (`providers::arr_migrate`) and existing-disk scanner.

## Reasons

- **Zero API or frontend churn:** Reusing `LibraryManager` and `LibraryAdmin` keeps all
  existing `/api/library/*` and `/api/arr/*` routes and SvelteKit views working without
  protocol shims.
- **Focused schema vs. mega-schema:** Scoping strictly to Movies, TV Series, Wanted
  jobs, History/Blocklist, and Subtitles (15 tables) avoids multi-domain table bloat
  while supporting multi-episode packs, `VietDub`/`VietSub`/DV/HDR custom weights, and
  crash-safe wanted claiming.
- **Direct engine coupling:** Because `flasharr-engine` and `Placement` run in the same
  process, imports settle immediately on placement completion without polling external
  download clients or synthetic SABnzbd queues.

## Consequences

- Fresh deployments work out-of-the-box as a single container with seeded quality and
  delay profiles and zero external `*arr` processes.
- Deleting a `quality_profiles` or `library_root_folders` row still referenced by a
  movie or series is refused at the repository boundary with an `ErrorClass::Invalid`
  error; deleting a movie or series cascades to its seasons, episodes, files, wanted
  jobs, blocklist entries, and subtitles while preserving `release_history`
  (`ON DELETE SET NULL`).
- Supersedes `0012` once Newznab/SABnzbd emulation is removed in Milestone 4.

## Checked against

- `backend/crates/core/src/ports/library.rs` (`0008`, `0010`, `0013`): all 46 trait
  methods and data types map directly onto the 15 tables in `0006_embedded_arr.sql`.
- `backend/crates/store/src/{pool.rs,migrate.rs}` (`0002`): WAL mode,
  `PRAGMA foreign_keys = ON`, SHA-256 migration checksums, and `Store::tx` immediate
  transactions verified in `cargo test -p flasharr-store`.
- `scripts/check-architecture.sh`: `flasharr-core` carries zero SQLite/HTTP dependencies
  and all Rust source files remain within size and clippy lint limits.
