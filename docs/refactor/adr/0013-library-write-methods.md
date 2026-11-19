# 0013. Library write methods on `LibraryManager`, and a `LibraryAdmin` port

## Context

ADR 0010 added four read methods to `LibraryManager` and closed with an explicit
scope line:

> "The library API is read-only. Adding a movie or series to Sonarr/Radarr is
> not part of M5 and has no method here."

The user's requirement is now the opposite: Flasharr must control Sonarr and
Radarr from its own UI to the same depth the *arr apps control themselves —
add a title, edit it, delete it with or without its files, manage seasons,
profiles, root folders, tags, collections, the queue and the blocklist.

Two facts make this a larger surface than ADR 0010's:

1. **Neither version ever had most of it.** An audit of
   `backend-legacy/src/arr/client.rs` against
   `backend/crates/providers/src/arr/client.rs` shows the legacy had add-series,
   add-movie, root-folder listing, wanted/missing, queue list, queue delete and
   rescan-by-id. It never had delete-title, edit-title, profile CRUD, tag CRUD
   or collection writes. So this is not a port job; it is new work against the
   Sonarr and Radarr v3 APIs, read from each project's `openapi.json`.

2. **The v3 surface is large and partly dangerous.** Sonarr's spec alone has
   ~180 operations. A few are irreversible (`POST /api/v3/system/shutdown`,
   `POST /api/v3/system/restart`, `POST /api/v3/system/backup/restore/{id}`,
   `DELETE /api/v3/system/backup/{id}`). Two are circular for Flasharr
   (`/api/v3/indexer` and `/api/v3/downloadclient` CRUD — Flasharr *is* the
   indexer and the download client). Building all of it would be months of work
   for capability nobody asked for.

The alternative — a second port (`LibraryWriter`) for everything — was rejected.
ADR 0010 already rejected the read split because every implementation would
implement both traits from one client and the registry would build two objects
from one settings section. That reasoning holds for per-title writes.

## Decision

The surface is split by **what the operation acts on**, not by read versus write.

### `LibraryManager` gains per-title writes

One method per *arr operation on a single series or movie. Each maps to exactly
one v3 call, named in the table.

| Method | Sonarr v3 | Radarr v3 | Why |
|---|---|---|---|
| `add(&self, media, options) -> Result<LibraryItem, _>` | `GET /api/v3/series/lookup?term=tvdb:{id}` then `POST /api/v3/series` | `GET /api/v3/movie/lookup/tmdb?tmdbId={id}` then `POST /api/v3/movie` | A-M7-3's request flow, and the only write the legacy had |
| `update(&self, library_id, patch) -> Result<LibraryItem, _>` | `PUT /api/v3/series/{id}` | `PUT /api/v3/movie/{id}` | Edit monitored, quality profile, path (`moveFiles`), tags |
| `remove(&self, library_id, options) -> Result<(), _>` | `DELETE /api/v3/series/{id}?deleteFiles=&addImportListExclusion=` | `DELETE /api/v3/movie/{id}?deleteFiles=&addImportListExclusion=` | Delete a title, with or without its files |
| `bulk_update(&self, ids, patch) -> Result<usize, _>` | `PUT /api/v3/series/editor` | `PUT /api/v3/movie/editor` | Multi-select edit in the library grid |
| `bulk_remove(&self, ids, options) -> Result<usize, _>` | `DELETE /api/v3/series/editor` | `DELETE /api/v3/movie/editor` | Multi-select delete |
| `set_monitored(&self, scope) -> Result<usize, _>` | `PUT /api/v3/episode/monitor`, `POST /api/v3/seasonpass` | `PUT /api/v3/movie/editor` (`monitored`) | Season/episode monitoring, Radarr has no seasons |
| `search(&self, media, target) -> Result<CommandTicket, _>` | `POST /api/v3/command` `SeriesSearch` / `SeasonSearch` / `EpisodeSearch` | `POST /api/v3/command` `MoviesSearch` | "Search now" from a detail page |
| `refresh(&self, library_id) -> Result<CommandTicket, _>` | `POST /api/v3/command` `RefreshSeries` | `POST /api/v3/command` `RefreshMovie` | Re-read metadata from the indexer |
| `rename(&self, scope) -> Result<CommandTicket, _>` | `POST /api/v3/command` `RenameSeries` / `RenameFiles` | `POST /api/v3/command` `RenameMovie` | Apply the naming config to existing files |
| `import_files(&self, library_id, options) -> Result<Vec<ImportedFile>, _>` | `GET /api/v3/manualimport?seriesId=…` then `POST /api/v3/manualimport` | `GET /api/v3/manualimport?movieId=…` then `POST /api/v3/manualimport` | Manual import of unmatched downloaded files; two-step like `add`: list candidates, then apply the chosen mapping |
| `remove_file(&self, library_id, file_id) -> Result<(), _>` | `DELETE /api/v3/episodefile/{id}` | `DELETE /api/v3/moviefile/{id}` | Delete a single episode or movie file |

New structs in the same module: `AddOptions` (root folder, quality profile,
monitored, tags, season folder, search-on-add), `LibraryPatch` (all-optional
fields, so a caller sends only what it changes), `RemoveOptions`
(`delete_files`, `add_import_list_exclusion`), `MonitorScope`
(series / season / episode ids + monitored flag), `CommandTicket` (the *arr
command id, so the caller can poll `GET /api/v3/command/{id}`),
`ImportOptions` (the folder or download to scan and the chosen file
mappings) and `ImportedFile` (the file a manual import linked). `run_task`
takes a plain task-name string validated against `tasks()`, not an enum.

Field additions to existing structs stay exempt, per ADR 0008's data-struct rule.
**New methods** are what needs this record.

### A new `LibraryAdmin` port for instance-level operations

Per-instance state is not per-title, and mixing it into `LibraryManager` would
give every caller a method it must not use. `LibraryAdmin` is implemented by the
same object as `LibraryManager` and handed over by the same registry entry.

| Family | Methods | Sonarr v3 | Radarr v3 |
|---|---|---|---|
| Queue | `queue`, `remove_from_queue`, `grab`, `clear_blocklist` | `GET /api/v3/queue`, `DELETE /api/v3/queue/{id}`, `POST /api/v3/queue/grab/{id}`, `DELETE /api/v3/blocklist/bulk` | same |
| History | `history`, `resolve_failed_import` | `GET /api/v3/history`, `POST /api/v3/history/failed/{id}` | same |
| Blocklist | `blocklist`, `remove_blocklist` | `GET /api/v3/blocklist`, `DELETE /api/v3/blocklist/{id}` | `GET /api/v3/blocklist`, `DELETE /api/v3/blocklist/{id}` |
| Wanted | `missing`, `cutoff`, `search_missing` | `GET /api/v3/wanted/missing`, `GET /api/v3/wanted/cutoff`, `POST /api/v3/command` `MissingEpisodeSearch` / `CutoffUnmetEpisodeSearch` | same reads; commands `MissingMoviesSearch` / `CutoffUnmetMoviesSearch` |
| Root folders | `root_folders`, `add_root_folder`, `remove_root_folder` | `GET/POST /api/v3/rootfolder`, `DELETE /api/v3/rootfolder/{id}` | same |
| Profiles | `quality_profiles`, `save_quality_profile`, `delete_quality_profile`, `delay_profiles`, `save_delay_profile`, `delete_delay_profile` | `GET/POST /api/v3/qualityprofile`, `GET/PUT/DELETE /api/v3/qualityprofile/{id}`, `GET/POST /api/v3/delayprofile`, … | same (no `delayprofile` reorder on Radarr) |
| Tags | `tags`, `add_tag`, `rename_tag`, `remove_tag` | `GET/POST /api/v3/tag`, `PUT/DELETE /api/v3/tag/{id}` | same |
| Collections | `collections`, `update_collection`, `bulk_update_collections` | — | `GET /api/v3/collection`, `PUT /api/v3/collection/{id}`, `PUT /api/v3/collection` |
| Instance | `disk_space`, `health`, `status`, `tasks`, `run_task` | `GET /api/v3/diskspace`, `/health`, `/system/status`, `/system/task`, `POST /api/v3/command` with the task's `taskName` | same |

`save_*` takes the whole resource and does `POST` when the id is new and `PUT`
when it exists, so the caller does not branch. `search_missing` sends the
app's missing/cutoff search command (`MissingEpisodeSearch` /
`CutoffUnmetEpisodeSearch` on Sonarr, `MissingMoviesSearch` /
`CutoffUnmetMoviesSearch` on Radarr). `run_task` takes the `taskName` that
`tasks()` reports for the chosen scheduled task and posts it as a command —
no hardcoded task enum, so a task the app adds later still works. Only tasks
that `tasks()` lists are reachable; shutdown, restart and backup restore are
not scheduled tasks and stay out of scope.

### Explicitly out of scope

These stay out of the port and out of the UI. Each is a deliberate omission,
not an oversight:

- **Irreversible instance control** — `system/shutdown`, `system/restart`,
  `system/backup/restore/*`, `system/backup` delete. A Flasharr page that can
  reboot Sonarr is a page that can take the user's library offline by accident.
- **Indexer and download-client CRUD** — circular. Flasharr is the indexer and
  the download client; managing them from inside Flasharr is a settings page for
  Flasharr itself, which already exists.
- **Notification and metadata-provider credentials** — these hold secrets, and
  ADR 0006 puts every secret in `SecretStore`. Proxying another app's
  credentials through Flasharr's store adds a second copy to protect for no gain.
- **Import lists** — deprecated in Sonarr's own spec, and a discovery feature
  rather than a library-management one.
- **`/api/v3/parse`, log files, localization, system routes** — diagnostics that
  belong to the *arr app's own UI.

If one of these is wanted later, it needs its own record; the omission here is
not a precedent for adding it quietly.

### Write endpoints and authorisation

Every new route sits under `/api` and requires a session, like the rest of the
HTTP API (ADR 0005, `adr/0005`). Destructive operations (delete a title,
delete files, remove a root folder, bulk edit) take an explicit confirmation in
the UI and are never reachable from a single click on a card. The router-walk
test from M1-6 must keep passing with no new public route.

## Consequences

- `SonarrManager` and `RadarrManager` implement the new methods;
  `FakeLibraryManager` in `core/src/testing/` implements them too, answering from
  fields the test sets, and gains a `FakeLibraryAdmin`.
- `providers/src/arr/http.rs` gains `put_json` and `delete` helpers. Only these
  two are added; no generic request builder.
- `providers/src/arr/models.rs` grows the request/response structs for each new
  call. They are private to the provider; only the domain structs above cross
  the port.
- A method that the *arr app does not have is a compile error in the
  implementation, not a runtime `NotImplemented` — Radarr has no episodes and
  returns an empty list, as ADR 0010 already decided.
- The M7 exit criteria gain a write surface: add, edit, delete, monitor,
  queue, profile, root-folder and tag operations must round-trip against the
  user's real Sonarr and Radarr on staging before M7 is closed.
- M8-2's security review covers the new routes under items 1 (every route
  needs a session) and 4 (no operation may act outside the configured
  libraries); a delete that removes files is checked explicitly.

## Checked against

- Sonarr `openapi.json` and Radarr `openapi.json` from each project's `develop`
  branch, read in full; every endpoint in the original tables exists in the
  spec. The Radarr spec has no `/api/v3/releasedelayprofile`; the real path is
  `/api/v3/delayprofile`. Bulk movie operations are `/api/v3/movie/editor`, not
  `/api/v3/movie/bulk`.
- The 2026-11-19 additions (`import_files`, `remove_file`, `search_missing`,
  `run_task`) come from the M5/M7 merge and its parity-gap analysis.
  `remove_file` reuses an endpoint family already checked above. The
  `/api/v3/manualimport` shape behind `import_files` and the exact command
  names behind `search_missing` and `run_task` are confirmed against both
  apps' `openapi.json` and command source in M7-9 before implementation.
- `docs/refactor/tasks/M7-discovery-library.md` (tasks M7-8 to M7-13),
  `docs/refactor/ACCEPTANCE.md` (A-M7-5 to A-M7-10).
- `backend-legacy/src/arr/client.rs` and `backend-legacy/src/api/arr.rs`, for
  which operations the legacy had and which are new.
- `adr/0008-ports.md` (port freeze), `adr/0010-library-read-methods.md` (the
  read-only scope line this record supersedes), `adr/0005-api-conventions.md`
  (routes and authorisation), `adr/0006-settings-and-secrets.md` (secrets).