# M7. Discovery and library

**Goal:** Flasharr is the single outbound control surface for Sonarr and Radarr — browse media, see library state, and manage titles and instance settings from Flasharr's own UI — completing the arr integration M5 started.

**Merged with M5.** M5's outbound half is M7. M5-1 (arr client) and M5-5 (library read API/store) are done and are M7's read foundation. M5 inbound (M5-2 to M5-4, M5-6) shipped, but its acceptance scenarios A-M5-3/4/5/6 are **skipped by user direction**, not blockers; A-M5-1/2/7 remain passed and carry into M7. Inbound debugging is a non-goal.

**Final OKR**

- **O:** Flasharr becomes the daily control surface for Sonarr and Radarr: one browsing experience, full title lifecycle, manual import and file-level operations, instance management, and task/bulk-search triggers.
- **KR1 Browsing on the new API.** One `MediaCard`; home, discover, movie, TV, collection, library and calendar pages run on the new API. No page or component over 500 lines. (A-M7-1, A-M7-2, A-M7-4)
- **KR2 Library state on every item.** Each library and discovery item carries Sonarr/Radarr library state (monitored, has-file, episode fill rate, quality profile, delay profile, tags, root folder path), its **typed Flasharr acquisition state** from the `Acquisition` domain (not a boolean `downloading` flag), and in-flight download progress. Read through M5-5's `LibraryManager` API and the acquisitions store. (A-M7-2, A-M7-4)
- **KR9 Main-branch parity on browsing.** Home keeps main's widgets (NetflowStats, Account Status, Active Queue, RecentlyAdded, Mini calendar, System Health, Library Summary); the library page keeps main's tabs/filters/infinite scroll/stats/collections grid; the calendar covers **both Sonarr episodes and Radarr movie releases** (main was Sonarr-only); main's `POST /api/media/sync` manual library sync folds in as `POST /api/library/sync`.
- **KR3 Title lifecycle writes.** Add, edit, delete with or without files, bulk edit, bulk delete, season/episode monitor, search, refresh and rename. Every call names its Sonarr or Radarr v3 endpoint in the adapter and has a staging round-trip. (A-M7-3, A-M7-5, A-M7-6, A-M7-7)
- **KR4 Manual import and file-level operations.** Import unmatched downloaded files into a series or movie; delete an individual episode file or movie file. (A-M7-11, A-M7-12)
- **KR5 Instance management.** Queue, blocklist, wanted, history, root folders, quality profiles, delay profiles, tags and Radarr collections are readable and changeable under `/api/arr`. (A-M7-8, A-M7-9)
- **KR6 Task and bulk-search triggers.** Trigger a scheduled task; search all missing/cutoff titles. (A-M7-13, A-M7-14)
- **KR7 Safety.** Every write route is session-gated; every destructive UI action takes two steps and reports its outcome; the router-walk test stays unchanged. (A-M7-10)
- **KR8 Acceptance.** A-M7-1 to A-M7-14 pass on staging against real Sonarr and Radarr. A-M5-1/2/7 carry in as passed; A-M5-3/4/5/6 are marked SKIPPED by direction.
**Non-goals, recorded as not-parity by choice:** quality definitions; custom formats and release profiles; media-management and naming configuration; language profiles; backups list/create; update check, filesystem browser, iCal export and host/UI config. ADR 0013's exclusions stay out: system shutdown/restart/restore, indexer and download-client CRUD, notification and metadata credentials, import lists, diagnostics.

**Exit criteria, on staging:**
- Home shows trending and new releases; discover filters work.
- Movie, TV and collection pages show details, what is in the library, and what is downloading, and open the search dialog.
- Library and calendar pages show Sonarr and Radarr data.
- A title can be added to, edited in, and deleted from Sonarr and Radarr from Flasharr's UI, with the destructive steps behind an explicit confirmation.
- Unmatched files can be imported; individual episode and movie files can be deleted.
- Seasons and episodes can be monitored and unmonitored; queue items can be removed and grabbed; the blocklist, profiles, root folders, tags and Radarr collections can be read and changed.
- A scheduled task can be triggered and all missing/cutoff titles can be searched.
- Every library write names its Sonarr or Radarr v3 endpoint in the adapter and is covered by a staging round-trip against the real apps.
- There is one `MediaCard` component.
- No page or component in these areas is over 500 lines.
- Every M7 scenario in `ACCEPTANCE.md` passes.

| ID | Task | Tier | Depends on | Lane |
|---|---|---|---|---|
| M7-0 | Kickoff | Top | M5 | |
| M7-1 | Discovery API | Mid | M3-1, M5-5 | |
| M7-2 | One media card | Top | M1-9 | |
| M7-3 | Home page | Mid | M7-1, M7-2 | |
| M7-4 | Discover page and filter bar | Mid | M7-1, M7-2 | |
| M7-5 | Movie, TV and collection pages | Mid, one agent per page | M7-1, M7-2 | |
| M7-6 | Library and calendar pages | Mid | M5-5, M7-2 | |
| M7-8 | Library write port (ADR 0013) | Top | M5-5 | |
| M7-9 | Sonarr and Radarr write adapters | Top | M7-8 | |
| M7-10 | Library write API | Mid | M7-8, M7-9 | |
| M7-11 | Library admin API (queue, history, blocklist, wanted, tasks) | Mid | M7-8, M7-9 | |
| M7-12 | Configuration API (profiles, root folders, tags, collections) | Mid | M7-8, M7-9 | |
| M7-13 | Write UI: add, edit, delete, monitor, import | Mid | M7-10, M7-2 | |
| M7-14 | Admin UI: queue, blocklist, wanted, tasks, settings | Mid | M7-11, M7-12, M7-2 | |
| M7-7 | Staging check | Cheap, main session | all | |

M7-1 and M7-2 can start as soon as their dependencies are met, in parallel with M5 and M6. **M7-8 can start now** — it depends only on M5-5, which is done. M7-9 follows it, and M7-10/11/12 can then run in parallel with each other. M7-13 and M7-14 need M7-2 for the card components.

---

### M7-0. Kickoff
- **Do:** assign every M7 scenario in `ACCEPTANCE.md` to a task before work starts; confirm the final OKR above; record the M5 merge and the not-parity list in `RESULTS.md`.
- **Must pass:** the scenario-to-task mapping is written down.

**Scenario-to-task mapping (A-M7-1..14):**

| Scenario | Primary task | Verification |
|---|---|---|
| A-M7-1 Home and discover pages | M7-3 (home), M7-4 (discover) | staging |
| A-M7-2 Detail pages (movie/series/collection) | M7-5 | staging |
| A-M7-3 Request adds title | M7-10 (route), M7-13 (UI), M7-9 (adapter) | staging |
| A-M7-4 Calendar and library pages | M7-6 | staging |
| A-M7-5 Edit a title | M7-10, M7-13, M7-9 | staging |
| A-M7-6 Delete a title (keep/remove files) | M7-10, M7-13, M7-9 | staging |
| A-M7-7 Monitor season/episode | M7-10, M7-13, M7-9 | staging |
| A-M7-8 Queue, blocklist, wanted | M7-11 (routes), M7-14 (UI) | staging |
| A-M7-9 Profiles, root folders, tags, collections | M7-12 (routes), M7-14 (UI) | staging |
| A-M7-10 Nothing destructive without confirmation | M7-10..14 (every write route + UI dialog) | staging + router-walk test |
| A-M7-11 Manual import | M7-10 (`POST /api/library/{kind}/import`), M7-13 (ImportDialog), M7-9 (`import_files`) | staging |
| A-M7-12 File-level delete | M7-10 (`DELETE /api/library/{kind}/files/:fileId`), M7-13 (FileDeleteDialog), M7-9 (`remove_file`) | staging |
| A-M7-13 Task trigger | M7-11 (`POST /api/arr/tasks/run`), M7-14 (tasks page), M7-9 (`run_task`) | staging |
| A-M7-14 Search all wanted | M7-11 (`POST /api/arr/wanted/search`), M7-14 (wanted page action), M7-9 (`search_missing`) | staging |

**Kickoff state:** branch `v2-M7-discovery-library` forked from `v2-M6-torrent-manager` at `a6b0003`, with the docs-merge commit `d1eb006` on top. M5-5 (read port + service + `library_read.rs`) is in-tree as the read foundation; ADR 0013 additions (write methods + `LibraryAdmin`) land in M7-8. M7-1 and M7-2 start in parallel (backend + frontend disjoint); M7-8 can follow M7-1 once the discovery service exercises the read port.

### M7-1. Discovery API
- **Read:** `specs/api-frontend-map.md` (home, discover, detail pages); legacy `api/discovery.rs`, `api/tmdb.rs`, `services/discovery_service.rs`.
- **Create:** `core/src/app/discovery/{mod,service}.rs`; `server/src/http/routes/{discovery,media,images}.rs`; DTOs.
- **Do:** endpoints for trending, popular, new releases, discover with filters, title search, movie details, series details with seasons and episodes, collection details, and related titles. Each item carries its library status (from `LibraryManager`), its typed Flasharr acquisition state (from the `Acquisition` domain: `Queued`/`Resolving`/`Downloading`/`Placing`/`Importing`/`Completed`/`Failed`/`Paused`/`Waiting` — not a boolean flag), and the arr fields a detail page needs: quality profile name, delay profile, tags and root folder path. `images.rs` proxies TMDB images with a size allowlist and a path check, and sets cache headers. One mount only: the legacy double mount at `/api/discovery` and `/api/discover` (AUDIT R17) is not repeated. Add `discovery` to capabilities.
- **Do (calendar parity):** include Radarr movie releases in the calendar feed alongside Sonarr episodes. Main was Sonarr-only; M7-6 consumes this, so M7-1 must provide it.
- **Tests:** each endpoint against fake metadata and library ports; the image route rejects a path outside the allowlist; a discovery item carries both library and acquisition state in its DTO; a calendar response contains both Sonarr episodes and Radarr movie releases.

### M7-2. One media card
- **Read:** AUDIT R22; `components/MediaCard.svelte` (740 lines; used by the library page and `dashboard/RecentlyAdded.svelte`), `components/cards/MediaCard.svelte` (555 lines; used by `DiscoverResultsGrid`, `RelatedMediaSection`, the movie page), core-ui `MediaCard.svelte` (94 lines; unused).
- **Create:** `lib/components/media-card/{MediaCard,MediaCardPoster,MediaCardBadges,MediaCardActions}.svelte`, `media-card.types.ts`.
- **Do:** list the props and the visual states of both local cards in the report. Define one component with variants that covers them. Show the variants to the user before migrating callers. Then migrate each caller and delete both old files. Colours and spacing come from tokens.
- **Depends on decision D8** for whether the core-ui card is deleted or becomes the home of the new one.

### M7-3. Home page
- **Change:** `routes/+page.svelte` (1,467 lines: 217 script, 291 markup, 960 style), `components/dashboard/*`.
- **Create:** `lib/stores/home.svelte.ts`; section components under `components/dashboard/`.
- **Do:** split by visible section; each section loads through the store from the discovery and acquisitions APIs. Replace `stores/system.ts` usage; map what `system.ts` (1,010 lines) provides first and list which parts are still needed. Delete what is not.
- **Do (main parity):** the home page keeps main's widget set, rebuilt on the new APIs: NetflowStats (engine speed/peak/bytes from the WebSocket stats feed), Account Status (Fshare email/rank/VIP/expiry), Active Queue (top 5 downloads from the acquisitions list), RecentlyAdded (library items), Mini calendar (link to the calendar page). Dashboard System Health (arr online/offline) and Library Summary (counts, coverage) stay.

### M7-4. Discover page and filter bar
- **Change:** `routes/discover/+page.svelte`, `components/DiscoverFilterBar.svelte` (1,144 lines), `components/discover/*`.
- **Do:** the filter bar becomes a folder of small components with one filter-state object that serializes to the URL query. Results page through the discovery API.

### M7-5. Movie, TV and collection pages
- **One agent per page:** `routes/movie/[id]` (1,156 lines), `routes/collection/[id]` (1,237), `routes/library/series/[id]` (668), and `routes/tv/[id]` (580, already decomposed) to repoint.
- **Model:** the TV page and `components/media/{TVDetailHero,TVActionPanel,TVEpisodeList,RelatedMediaSection}.svelte`.
- **Do:** give each page a hero, an action panel and content sections as components; load through one store per page; use `$app/state` (the series page still uses `$app/stores`). The action panel opens the search dialog from M3 with the right intent. Decide with the user whether `library/series/[id]` and `tv/[id]` should be one page, since both show a series.

### M7-6. Library and calendar pages
- **Change:** `routes/library/+page.svelte`, `routes/calendar/+page.svelte`, `components/library/*`, `components/calendar/*`.
- **Do:** repoint to `lib/stores/library.svelte.ts` (M5-5). Server-side sort and filter for the library list.
- **Do (main parity):** the library page keeps main's tabs (tv/movies/collections), text search, sort, status/genre/year/rating filters, infinite scroll, stats strip and collections grid. The calendar page covers **both Sonarr episodes and Radarr movie releases** (main was Sonarr-only), with the week/month toggle and navigation main has.

### M7-8. Library write port (ADR 0013)
- **Read:** `adr/0013-library-write-methods.md`; `adr/0008-ports.md` (port freeze); `adr/0010-library-read-methods.md` (the read-only scope this supersedes); `core/src/ports/library.rs`.
- **Do:** add the per-title write methods to `LibraryManager` and the new `LibraryAdmin` trait, exactly as ADR 0013's two tables name them: `add`, `update`, `remove`, `bulk_update`, `bulk_remove`, `set_monitored`, `search`, `refresh`, `rename`, `import_files`, `remove_file` on the manager; `queue`, `remove_from_queue`, `grab`, `clear_blocklist`, `history`, `resolve_failed_import`, `blocklist`, `remove_blocklist`, `missing`, `cutoff`, `search_missing`, `root_folders`, `add_root_folder`, `remove_root_folder`, `quality_profiles`, `save_quality_profile`, `delete_quality_profile`, `delay_profiles`, `save_delay_profile`, `delete_delay_profile`, `tags`, `add_tag`, `rename_tag`, `remove_tag`, `collections`, `update_collection`, `bulk_update_collections`, `disk_space`, `health`, `status`, `tasks`, `run_task` on the admin. Add the data structs: `AddOptions`, `LibraryPatch`, `RemoveOptions`, `MonitorScope`, `CommandTicket`, `ImportOptions`, `ImportedFile`, `QueueItem`, `HistoryItem`, `BlocklistItem`, `WantedItem`, `RootFolder`, `QualityProfile`, `DelayProfile`, `Tag`, `Collection`, `DiskSpace`, `InstanceHealth`, `InstanceStatus`, `ScheduledTask`. Do not add any method ADR 0013 lists as out of scope.
- **Tests, against fakes only:** every method has a fake in `core/src/testing/`; a manager whose `kind` disagrees with a write's target is an error, not a silent no-op; a `LibraryPatch` with no fields set sends nothing.

### M7-9. Sonarr and Radarr write adapters
- **Read:** the Sonarr and Radarr v3 `openapi.json` (both in the projects' `develop` branch); `providers/src/arr/{client,http,models,sonarr,radarr,settings,status}.rs`.
- **Create:** no new files unless `models.rs` exceeds the size limit, in which case split by resource family (`models/movie.rs`, `models/series.rs`, `models/config.rs`).
- **Do:** add `put_json` and `delete` to `providers/src/arr/http.rs` — these two helpers only, no generic request builder. Implement every M7-8 method in `SonarrManager` and `RadarrManager`, each calling exactly the v3 endpoint ADR 0013's tables name. A method the app does not have (Radarr has no seasons, Sonarr has no collections) returns the documented empty/error result rather than a runtime "not implemented". Record the request and response structs in `models.rs`, private to the provider.
- **Fixtures:** record each new response from the user's own server with the API key, host name and library paths replaced; ask the user to run the recording commands. Live calls stay `#[ignore]` and read credentials from the environment.
- **Tests:** one contract test per new method against a sanitized fixture; a 400 from the app becomes `CoreError::invalid`, a 401 becomes `Auth`, a 5xx `Unavailable` — the existing error mapping, not a new one.

### M7-10. Library write API
- **Read:** `adr/0005-api-conventions.md`; `server/src/http/routes/library.rs`, `library_read.rs`; `core/src/app/library/`.
- **Do:** routes under `/api/library`: `POST /api/library/movies` and `POST /api/library/series` (add), `PATCH /api/library/{kind}/:id` (edit), `DELETE /api/library/{kind}/:id` (delete, with `delete_files`), `POST /api/library/{kind}/editor` (bulk edit), `DELETE /api/library/{kind}/editor` (bulk delete), `PUT /api/library/series/:id/monitor` (season and episode monitoring), `POST /api/library/{kind}/:id/search`, `POST /api/library/{kind}/:id/refresh`, `POST /api/library/{kind}/:id/rename`, `POST /api/library/{kind}/import` (manual import), `DELETE /api/library/{kind}/files/:fileId` (single file). Every route requires a session. A delete that removes files reports how many files it removed in the response, so the UI can say so.
- **Do not:** add a public route; the router-walk test from M1-6 must keep passing unchanged.
- **Tests:** each route at router level against a fake manager and a fake admin; a wrong `kind` is 400; an unauthenticated call is 401; a delete with `delete_files` reaches the manager's `remove` with that flag set.

### M7-11. Library admin API (queue, history, blocklist, wanted, tasks)
- **Read:** `specs/api-frontend-map.md` (queue, history, wanted); legacy `api/arr.rs` `queue`, `queue/sweep`, `missing`, `history` handlers.
- **Do:** routes under `/api/arr`: `GET /api/arr/queue`, `DELETE /api/arr/queue/:id`, `POST /api/arr/queue/grab/:id`, `POST /api/arr/queue/sweep` (the legacy bulk sweep, kept), `GET /api/arr/history`, `POST /api/arr/history/:id/failed`, `GET /api/arr/blocklist`, `DELETE /api/arr/blocklist/:id`, `DELETE /api/arr/blocklist`, `GET /api/arr/wanted/missing`, `GET /api/arr/wanted/cutoff`, `POST /api/arr/wanted/search`, `GET /api/arr/disk-space`, `GET /api/arr/health`, `GET /api/arr/status`, `GET /api/arr/tasks`, `POST /api/arr/tasks/run`. One mount only at `/api/arr`; the legacy double mounting pattern is not repeated.
- **Do (main parity):** main exposed `POST /api/media/sync`, a manual library sync trigger (media.rs:352). Fold it in as `POST /api/library/sync` — it forces a full library read from Sonarr/Radarr and cache refresh, and the UI offers it from the library page's refresh control. A queue delete and a library sync are different actions: queue delete stops one download, sync re-reads the library.
- **Do not:** expose system shutdown, restart, or backup restore — ADR 0013 puts them out of scope.
- **Tests:** each route against a fake admin; the sweep reports what it removed; a queue delete names the instance it acted on; a task run names the command it sent; a library sync reaches the manager's full read and invalidates the cache.

### M7-12. Configuration API (profiles, root folders, tags, collections)
- **Read:** `adr/0006-settings-and-secrets.md`; `specs/api-frontend-map.md` (settings); legacy `api/settings.rs` for the arr connection test only.
- **Do:** routes under `/api/arr/config`: `GET`/`POST /api/arr/root-folders`, `DELETE /api/arr/root-folders/:id`, `GET`/`POST /api/arr/quality-profiles`, `PUT`/`DELETE /api/arr/quality-profiles/:id`, `GET`/`POST /api/arr/delay-profiles`, `PUT`/`DELETE /api/arr/delay-profiles/:id`, `GET`/`POST /api/arr/tags`, `PUT`/`DELETE /api/arr/tags/:id`, `GET /api/arr/collections`, `PUT /api/arr/collections/:id`, `PUT /api/arr/collections`. A save does `POST` when the id is new and `PUT` when it exists, so the UI does not branch.
- **Do not:** proxy notification credentials, import lists, indexer or download-client CRUD — ADR 0013 keeps them out, the first for secrets and the last two because they are circular.
- **Tests:** each save round-trips through a fake admin; deleting a profile that a title still uses surfaces the app's own refusal as a readable error, not a 500.

### M7-13. Write UI: add, edit, delete, monitor, import
- **Read:** `lib/stores/library.svelte.ts`; `lib/components/media-card/*` (M7-2); `routes/movie/[id]`, `routes/tv/[id]`, `routes/library/*`.
- **Create:** `lib/stores/library-write.svelte.ts`; the dialogs under `lib/components/library/` — `AddDialog`, `EditDialog`, `DeleteDialog`, `MonitorPanel`, `ImportDialog`, `FileDeleteDialog`, `BulkActionBar`.
- **Do:** a card or detail page offers Request (add), Edit (monitoring, quality profile, root folder, tags, path with move), Search now, Refresh, Rename, Import files and Delete. Delete asks first and states whether files go with it; the answer is shown afterwards ("removed 8 episode files"). Bulk selection in the library grid offers the editor and bulk delete. A season and episode picker toggles monitoring. Import maps unmatched files onto the title; file delete removes one episode or movie file.
- **Do not:** put any of this behind a single unconfirmed click. A destructive action always takes two steps.
- **Tests:** a store test for each transition; a component test that Delete does not fire without confirmation.

### M7-14. Admin UI: queue, blocklist, wanted, tasks, settings
- **Read:** `lib/stores/qbit.svelte.ts` (the M6 pattern for a live list); `specs/api-frontend-map.md`.
- **Create:** `routes/arr/` — `queue`, `history`, `blocklist`, `wanted`, `tasks`, `settings` pages and their components under `lib/components/arr/`.
- **Do:** queue rows show state and progress with remove, grab and sweep actions; history lists events with a retry for a failed import; blocklist lists entries with remove; wanted lists missing and cutoff-unmet with a search-all action; tasks lists scheduled tasks with a run action; settings edits root folders, quality and delay profiles, tags, and Radarr collections. All of it reads through the M7-11 and M7-12 routes.
- **Do (main parity):** main's arr UI was library/calendar pages only; it had no queue/history/wanted/blocklist/tasks/settings pages, so those are new, not ports. Keep the main library page's refresh control working against `POST /api/library/sync` (M7-11) — a queue sweep and a library sync are separate buttons.
- **Tests:** a store test per page; no page or component over 500 lines.

### M7-7. Staging check
- **Main session.** Run the M7 scenarios. Compare the data behind each page with production's, read-only through its open discovery routes, and list every difference in `RESULTS.md` as intended or a defect.
