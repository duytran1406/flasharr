# Spec: API and frontend map (legacy)

Task M0-9. Source: branch `v2` at `168605a`; legacy code unchanged from `recovery/2026-09-02` (`1d97f27`).
Backend paths are relative to `backend-legacy/src`; frontend paths carry `fe:` and are relative to `frontend/src`.
Built with grep and ranged reads: route lines are the `.route(` declaration, fetch lines are the call site.

## Purpose

A map of every HTTP route the legacy backend mounts, who calls it, what each page loads, and how realtime updates flow.
The rewrite uses it to decide which endpoints to rebuild, which to drop, and why the UI feels "spamming and not realtime".
It describes the legacy code only; it proposes no design.

## Legend

- **Auth.** `S`: session cookie, `auth_middleware` (`api/auth.rs:233`). `P`: public, no check. `SU`: setup middleware (`api/auth.rs:260`), which is public while no user exists, always public for paths ending in `/status`, and needs a session after that. `K`: Newznab/SABnzbd middleware (`api/auth.rs:277`), which accepts the indexer API key in the `X-Api-Key` header or the `apikey` query parameter, or a session. `T`: test only, never mounted.
- **Caller.** The frontend file and line that requests the path. `ext` means Sonarr/Radarr or another external client. `unused` means no frontend file requests it.
- Mount points: `main.rs:510-563`. Router functions are mounted with `.nest`, so a route `/x` in `api/arr.rs` is served at `/api/arr/x`.

Counts: 185 `.route(` calls. Three are a fake qBittorrent server inside `#[cfg(test)]` (`torrent/qbittorrent.rs:1188`, routes `:1215`, `:1226`, `:1236`). One is a probe (`main.rs:569`). Some routers are mounted twice (see 6.4), so the number of served paths is higher than the number of declarations.

## 1. Route table

### 1.1 Health, system, realtime

| Method | Path | Declared | Purpose | Auth | Caller |
|---|---|---|---|---|---|
| GET | `/health` | `main.rs:529` | Liveness | P | unused |
| GET | `/api/health` | `main.rs:530` | Liveness | P | `fe:lib/stores/system.ts:810`; Docker `HEALTHCHECK` |
| GET | `/api/health/status` | `main.rs:531` → `api/health.rs:41` | Live checks of every dependency | P | `fe:lib/components/StatusChecker.svelte:127` (every 30 s) |
| GET | `/api/ws` | `main.rs:511` → `websocket/mod.rs:151` | WebSocket feed | S | `fe:lib/stores/websocket.ts:71` |
| ANY | `/api/does-not-exist` | `main.rs:569` | JSON 404 probe | P | unused |
| GET | `/api/kpi` | `api/kpi.rs:170` | Counters | S | unused |
| GET | `/api/stats` | `api/stats.rs:11` | Statistics | S | unused |
| GET | `/api/system/version` | `api/system.rs:17` | Version | S | unused |
| GET | `/api/system/logs` | `api/system.rs:18` | Tail of the log file | S | `fe:lib/stores/system.ts:878` |
| GET | `/api/system/activity` | `api/system.rs:19` | Activity feed | S | `fe:lib/stores/system.ts:897` |

### 1.2 Auth and setup

| Method | Path | Declared | Purpose | Auth | Caller |
|---|---|---|---|---|---|
| GET | `/api/auth/setup-status` | `api/auth.rs:61` | Whether a user exists | P | `fe:lib/stores/auth.svelte.ts:33` |
| POST | `/api/auth/setup` | `api/auth.rs:62` | Create the first user | P | `fe:lib/stores/auth.svelte.ts:47` |
| POST | `/api/auth/login` | `api/auth.rs:63` | Log in | P | `fe:lib/stores/auth.svelte.ts:47` |
| POST | `/api/auth/logout` | `api/auth.rs:64` | Log out | P | `fe:lib/stores/auth.svelte.ts:85` |
| POST | `/api/auth/change-password` | `api/auth.rs:65` | Change password (handler checks session, `:182`) | P | `fe:lib/stores/auth.svelte.ts:65` |
| GET | `/api/auth/session` | `api/auth.rs:66` | Current session | P | unused |
| GET | `/api/auth/verify` | `api/auth.rs:67` | Verify an API key | P | unused |
| GET | `/api/setup/status` | `api/setup/mod.rs:13` | Setup progress | SU | `fe:lib/stores/setup.svelte.ts:64` |
| POST | `/api/setup/fshare` | `api/setup/mod.rs:14` | Save Fshare login | SU | `fe:lib/stores/setup.svelte.ts:82` |
| POST | `/api/setup/sonarr/test` | `api/setup/mod.rs:15` | Test Sonarr | SU | `fe:lib/stores/setup.svelte.ts:117` |
| POST | `/api/setup/radarr/test` | `api/setup/mod.rs:16` | Test Radarr | SU | `fe:lib/stores/setup.svelte.ts:155` |
| POST | `/api/setup/jellyfin/test` | `api/setup/mod.rs:17` | Test Jellyfin | SU | unused (only in `testJellyfin`, `fe:lib/stores/setup.svelte.ts:193`, which nothing calls) |
| GET | `/api/setup/indexer/key` | `api/setup/mod.rs:18` | Return the indexer API key | SU | unused |
| POST | `/api/setup/complete` | `api/setup/mod.rs:19` | Finish setup | SU | `fe:lib/stores/setup.svelte.ts:264` |

### 1.3 Search, metadata, discovery (all public, AUDIT R5)

| Method | Path | Declared | Purpose | Auth | Caller |
|---|---|---|---|---|---|
| GET | `/api/search/enhanced` | `api/search.rs:60` | Older search | P | unused |
| GET | `/api/search/multi` | `api/search.rs:61` | Multi-source search | P | unused |
| GET | `/api/search` | `api/search.rs:62` | Same handler as `/enhanced` | P | unused |
| POST | `/api/search/smart` | `api/search.rs:63` → `api/smart_search.rs` | Smart Search, whole result in one response | P | `fe:lib/components/SmartSearchModal.svelte:115` |
| GET | `/api/tmdb/search` | `api/tmdb.rs:24` | TMDB search, params `q`, `media_type`, `page` (`:43`) | P | `fe:routes/discover/+page.svelte:142` |
| GET | `/api/tmdb/discover/:media_type` | `api/tmdb.rs:25` | TMDB discover with filters | P | `fe:routes/discover/+page.svelte:151` |
| GET | `/api/tmdb/movie/:id` | `api/tmdb.rs:26` | Movie details | P | `fe:lib/services/tmdb.ts:191` (movie page) |
| GET | `/api/tmdb/tv/:id` | `api/tmdb.rs:27` | Series details | P | `fe:lib/services/tmdb.ts:230` (TV page) |
| GET | `/api/tmdb/tv/resolve/:id` | `api/tmdb.rs:28` | Resolve a TV route id | P | `fe:lib/services/tmdb.ts:216` (TV page) |
| GET | `/api/tmdb/collection/:id` | `api/tmdb.rs:29` | Collection | P | `fe:lib/services/tmdb.ts:258` (collection page) |
| GET | `/api/tmdb/tv/:id/season/:season` | `api/tmdb.rs:30` | Season details | P | `fe:lib/services/tmdb.ts:244` (TV page) |
| GET | `/api/tmdb/genres/:media_type` | `api/tmdb.rs:31` | Genre list | P | unused |
| GET | `/api/tmdb/:media_type/:id/similar` | `api/tmdb.rs:32` | Similar titles | P | `fe:lib/services/tmdb.ts:341` (movie, TV pages) |
| GET | `/api/tmdb/:media_type/:id/recommendations` | `api/tmdb.rs:33` | Recommendations | P | `fe:lib/services/tmdb.ts:356` (movie, TV pages) |
| GET | `/api/tmdb/trending/:media_type/:time_window` | `api/tmdb.rs:34` | Trending | P | unused (only `getTrendingMovies`/`getTrendingTV`, `fe:lib/services/tmdb.ts:151,168`, which nothing calls) |
| GET | `/api/tmdb/image/:size/*path` | `api/tmdb.rs:35` | Image proxy | P | `fe:lib/services/tmdb.ts:273,282` (as `<img>` URLs) |
| POST | `/api/discovery/smart-search`, `/api/discover/smart-search` | `api/discovery.rs:22` | Search from discovery | P | unused |
| GET | `/api/discovery/popular-today` | `api/discovery.rs:23` | Popular today | P | `fe:routes/+page.svelte:177`, `fe:routes/discover/+page.svelte:139` |
| GET | `/api/discover/popular-today` | `api/discovery.rs:23` | Same, second mount | P | unused |
| GET | `/api/discovery/available-on-fshare`, `/api/discover/…` | `api/discovery.rs:24` | Titles found on Fshare | P | unused |
| GET | `/api/discovery/trending`, `/api/discover/trending` | `api/discovery.rs:25` | Trending | P | unused |

### 1.4 Fshare accounts, providers, folder source

| Method | Path | Declared | Purpose | Auth | Caller |
|---|---|---|---|---|---|
| GET | `/api/accounts` | `providers/fshare/accounts.rs:17` | Stored Fshare account | S | `fe:lib/stores/settings.ts:170,257` |
| POST | `/api/accounts` | `providers/fshare/accounts.rs:18` | Add or replace account | S | `fe:lib/stores/settings.ts:195`, `fe:lib/components/SwitchAccountModal.svelte:127` |
| DELETE | `/api/accounts/:email` | `providers/fshare/accounts.rs:19` | Remove account | S | `fe:lib/stores/settings.ts:218` |
| POST | `/api/accounts/:email/refresh` | `providers/fshare/accounts.rs:20` | Refresh rank and expiry | S | `fe:lib/stores/settings.ts:238` |
| GET | `/api/providers` | `providers/mod.rs:13` | Provider list | S | unused |
| GET | `/api/providers/fshare/status` | `providers/mod.rs:14` | Fshare status | S | unused |
| POST | `/api/providers/fshare/setup` | `providers/mod.rs:15` | Same handler as `/api/setup/fshare` | S | unused |
| GET, POST | `/api/providers/fshare/accounts` | `providers/fshare/accounts.rs:17-18` (mounted `providers/mod.rs:16`) | Second mount of the accounts router | S | unused |
| DELETE, POST | `/api/providers/fshare/accounts/:email`, `…/:email/refresh` | `providers/fshare/accounts.rs:19-20` | Second mount | S | unused |
| POST | `/api/providers/fshare/accounts/validate` | `providers/fshare/accounts.rs:24` | Same handler as add | S | unused |
| GET | `/api/folder-source/config` | `providers/fshare/folder.rs:24` | Folder list configuration | S | `fe:lib/stores/system.ts:916` |
| PUT | `/api/folder-source/config` | `providers/fshare/folder.rs:25` | Save it | S | `fe:lib/stores/system.ts:930` |
| POST | `/api/folder-source/scan` | `providers/fshare/folder.rs:26` | Scan folders | S | unused |
| GET | `/api/folder-source/search` | `providers/fshare/folder.rs:27` | Search the folder cache | S | unused |
| POST | `/api/folder-source/search-season` | `providers/fshare/folder.rs:28` | Season search in the cache | S | unused |
| POST | `/api/folder-source/sync` | `providers/fshare/folder.rs:29` | Start a sync | S | `fe:routes/settings/+page.svelte:494` |
| POST | `/api/folder-source/import` | `providers/fshare/folder.rs:30` | Import a folder list | S | `fe:lib/stores/system.ts:950` |
| POST | `/api/folder-source/refresh` | `providers/fshare/folder.rs:31` | Refresh a subtree | S | `fe:routes/settings/+page.svelte:511` |
| GET | `/api/folder-source/status` | `providers/fshare/folder.rs:32` | Sync status | S | `fe:routes/settings/+page.svelte:346` (every 2 s while syncing, `:741`) |

### 1.5 Sonarr/Radarr library proxy and media

| Method | Path | Declared | Purpose | Auth | Caller |
|---|---|---|---|---|---|
| GET | `/api/arr/library` | `api/arr.rs:23` | Library overview, live from Sonarr and Radarr (`:155`) | S | `fe:lib/stores/arr.ts:144` (home, settings, MediaCard, and after each `TASK_REMOVED`) |
| GET | `/api/arr/series` | `api/arr.rs:24` | All series | S | `fe:lib/stores/arr.ts:225` (library, series, TV, RecentlyAdded) |
| GET | `/api/arr/movies` | `api/arr.rs:25` | All movies | S | `fe:lib/stores/arr.ts:236` (library, movie, collection, discover, RecentlyAdded) |
| GET | `/api/arr/episodes` | `api/arr.rs:26` | Episodes of a series | S | `fe:lib/stores/arr.ts:319`, `fe:routes/library/series/[id]/+page.svelte:54` |
| GET | `/api/arr/calendar` | `api/arr.rs:28` | Calendar | S | `fe:lib/stores/arr.ts:175` (CalendarWidget, calendar page) |
| GET | `/api/arr/missing` | `api/arr.rs:29` | Wanted list | S | unused (`fetchMissing`, `fe:lib/stores/arr.ts:212`, has no caller) |
| GET | `/api/arr/storage` | `api/arr.rs:31` | Disk space | S | unused (`fetchDiskSpace`, `fe:lib/stores/arr.ts:187`, has no caller) |
| GET | `/api/arr/health` | `api/arr.rs:32` | Sonarr/Radarr status | S | `fe:lib/stores/arr.ts:202` (home) |
| GET | `/api/arr/status` | `api/arr.rs:33` | Status | S | unused |
| GET | `/api/arr/history` | `api/arr.rs:34` | History | S | `fe:lib/stores/arr.ts:247` (RecentlyAdded) |
| POST | `/api/arr/series/add` | `api/arr.rs:36` | Add series to Sonarr | S | `fe:routes/tv/[id]/+page.svelte:216` |
| POST | `/api/arr/movies/add` | `api/arr.rs:37` | Add movie to Radarr | S | `fe:routes/movie/[id]/+page.svelte:98`, `fe:routes/collection/[id]/+page.svelte:266` |
| GET | `/api/arr/queue` | `api/arr.rs:39` | Arr queue | S | unused |
| POST | `/api/arr/queue/sweep` | `api/arr.rs:40` | Clean the arr queue | S | unused |
| GET | `/api/media` | `api/media.rs:92` | Media list | S | unused |
| POST | `/api/media/smart-grab` | `api/media.rs:93` | Grab from a search plan | S | unused (Smart Grab posts to `/api/downloads`, `fe:lib/components/smart-grab/SmartGrabModal.svelte:93`) |
| GET | `/api/media/history` | `api/media.rs:94` | Media history | S | unused |
| POST | `/api/media/sync` | `api/media.rs:95` | Library sync | S | unused |
| GET | `/api/media/:tmdb_id` | `api/media.rs:96` | Media detail | S | unused |
| GET | `/api/media/:tmdb_id/episodes` | `api/media.rs:97` | Episodes | S | unused |
| GET | `/api/media/:tmdb_id/downloads` | `api/media.rs:98` | Downloads for a title | S | `fe:lib/components/SmartSearchModal.svelte:140`, `fe:routes/collection/[id]/+page.svelte:37` |

### 1.6 Downloads

| Method | Path | Declared | Purpose | Auth | Caller |
|---|---|---|---|---|---|
| GET | `/api/downloads` | `api/downloads.rs:181` | Flat paged list | S | unused (`fetchPage`, `fe:lib/stores/downloads.svelte.ts:664`, has no caller) |
| POST | `/api/downloads` | `api/downloads.rs:182` | Add a download | S | `fe:lib/stores/downloads.svelte.ts:827`; `fe:lib/components/add-download/TorboxManualAddModal.svelte:45`; `fe:lib/components/torbox/TorboxAddDownloadModal.svelte:61`; `fe:lib/components/smart-grab/SmartGrabModal.svelte:93`; `fe:lib/components/fshare/FshareAddDownloadModal.svelte:40`; `fe:lib/components/torrents/TorrentAddModal.svelte:121` |
| GET | `/api/downloads/:id` | `api/downloads.rs:183` | One task | S | unused |
| GET | `/api/downloads/:id/status` | `api/downloads.rs:184` | Task status | S | unused |
| DELETE | `/api/downloads/:id` | `api/downloads.rs:185` | Delete | S | `fe:lib/stores/downloads.svelte.ts:891` |
| POST | `/api/downloads/:id/pause` | `api/downloads.rs:186` | Pause | S | `fe:lib/stores/downloads.svelte.ts:846` |
| POST | `/api/downloads/:id/resume` | `api/downloads.rs:187` | Resume | S | `fe:lib/stores/downloads.svelte.ts:860` |
| POST | `/api/downloads/:id/retry` | `api/downloads.rs:188` | Retry | S | `fe:lib/stores/downloads.svelte.ts:915` |
| POST | `/api/downloads/:id/redownload` | `api/downloads.rs:189` | Download again | S | `fe:lib/stores/downloads.svelte.ts:929` |
| POST | `/api/downloads/pause-all` | `api/downloads.rs:190` | Pause all | S | `fe:lib/stores/downloads.svelte.ts:965` |
| POST | `/api/downloads/resume-all` | `api/downloads.rs:191` | Resume all | S | `fe:lib/stores/downloads.svelte.ts:980` |
| GET | `/api/downloads/stats` | `api/downloads.rs:192` | Engine stats | S | unused (stats arrive as `ENGINE_STATS`) |
| POST | `/api/downloads/batch/:batch_id/pause` | `api/downloads.rs:194` | Pause batch | S | `fe:lib/stores/downloads.svelte.ts:995`, `fe:routes/downloads/+page.svelte:295` |
| POST | `/api/downloads/batch/:batch_id/resume` | `api/downloads.rs:195` | Resume batch | S | `fe:lib/stores/downloads.svelte.ts:1013`, `fe:routes/downloads/+page.svelte:298` |
| DELETE | `/api/downloads/batch/:batch_id` | `api/downloads.rs:196` | Delete batch | S | `fe:routes/downloads/+page.svelte:358` (`deleteBatch`, `fe:lib/stores/downloads.svelte.ts:1031`, has no caller) |
| POST | `/api/downloads/batch/:batch_id/redownload` | `api/downloads.rs:197` | Download batch again | S | `fe:lib/stores/downloads.svelte.ts:946` |
| GET | `/api/downloads/batch/:batch_id/progress` | `api/downloads.rs:198` | Batch progress | S | unused |
| GET | `/api/downloads/batch/:batch_id/items` | `api/downloads.rs:199` | Tasks of a batch | S | `fe:lib/stores/downloads.svelte.ts:756` |
| GET | `/api/downloads/batches` | `api/downloads.rs:201` | Batch summaries, paged | S | `fe:lib/stores/downloads.svelte.ts:713` |
| POST | `/api/downloads/backfill` | `api/downloads.rs:203` | Backfill arr paths | S | unused |

### 1.7 qBittorrent instances (`api/qbittorrent.rs`, mounted at `/api/instances`)

All `S`. Paths below are relative to `/api/instances`. Store calls are in `fe:lib/stores/qbit.svelte.ts`; `post()` (`:377`) prefixes `/:id/qbit/`.

| Method | Path | Declared | Purpose | Caller |
|---|---|---|---|---|
| GET | `/` | `:25` | List instances (`?type=qbittorrent`, `:283`) | `:231` |
| POST | `/` | `:25` | Create instance | `:248` |
| GET | `/:id` | `:26` | One instance | unused |
| PUT | `/:id` | `:26` | Update instance | `:248` |
| DELETE | `/:id` | `:26` | Delete instance | `:262` |
| POST | `/:id/test` | `:32` | Test connection | `:268` |
| GET | `/:id/qbit/torrents` | `:33` | Torrent list | `:298`, `:341` |
| GET | `/:id/qbit/transfer-info` | `:34` | Speeds | `:349` |
| GET | `/:id/qbit/categories`, `/:id/qbit/tags` | `:35-36` | Labels | `:440-441` |
| GET, POST | `/:id/qbit/preferences` | `:37` | qBittorrent preferences | `:472`, `:479` |
| GET | `/:id/qbit/app-info` | `:41` | Version | unused |
| POST | `/:id/qbit/torrents/add`, `…/create`, `…/add-file` | `:42-44` | Add, create, upload | `:395`, `:387`, `:410` |
| POST | `/:id/qbit/torrents/{pause,resume,delete,recheck,reannounce}` | `:50-54` | Bulk actions | `:431` (`action()`, types `:105-117`) |
| POST | `/:id/qbit/torrents/{set-category,set-tags}` | `:55-56` | Labels | `:431` |
| POST | `/:id/qbit/torrents/{set-speed-limits,set-share-limits,set-location}` | `:57`, `:61`, `:65` | Limits, move | `:490`, `:502`, `:539` |
| POST | `/:id/qbit/torrents/queue/{top,up,down,bottom}` | `:66-69` | Queue order | `:431` |
| POST | `/:id/qbit/torrents/:hash/cross-seed` | `:70` | Copy to another instance | `:561` |
| POST | `/:id/qbit/torrents/:hash/{rename,rename-file,rename-folder}` | `:71-73` | Rename | `:519`, `:526`, `:533` |
| GET | `/:id/qbit/torrents/:hash/{properties,files,trackers,peers,piece-states}` | `:77-78`, `:83-84`, `:87` | Inspector tabs | `:452` (`detail()`) |
| POST | `/:id/qbit/torrents/:hash/files/priority` | `:79` | File priority | `:465` |
| POST | `/:id/qbit/torrents/:hash/peers/add`, `/:id/qbit/torrents/peers/ban` | `:85-86` | Peers | `:545`, `:553` |

### 1.8 Settings (`api/settings.rs`, merged with `api/metadata_settings.rs` at `api/settings.rs:43`)

All `S`, under `/api/settings`. Callers in `fe:lib/stores/system.ts` unless stated.

| Method | Path | Declared | Purpose | Caller |
|---|---|---|---|---|
| GET, PUT | `/` | `:17-18` | General settings | `fe:lib/stores/settings.ts:85` (cache-buster `?_=`), `:125` |
| GET, PUT | `/downloads` | `:19-20` | Download settings | `:301`, `:313` |
| GET | `/storage` | `:21` | Storage status | `:822` |
| GET, PUT; POST | `/sonarr`; `/sonarr/test` | `:22-24` | Sonarr | `:558` and `:361`; `:374`; `:396` |
| GET, PUT; POST | `/radarr`; `/radarr/test` | `:25-27` | Radarr | `:559` and `:414`; `:427`; `:449` |
| GET | `/integration-status` | `:28` | Live probes of Sonarr, Radarr, Prowlarr (`:649-660`) | `:516`, `:568` |
| GET | `/indexer` | `:29` | Indexer key status | `:332` |
| PUT | `/indexer` | `:30` | Update indexer settings | unused |
| POST | `/indexer/generate` | `:31` | New indexer key | `:345` |
| GET, PUT; POST | `/prowlarr`; `/prowlarr/test` | `:32-34` | Prowlarr | `:560` and `:467`; `:626`; `:642` |
| GET, PUT, DELETE; POST; GET | `/torbox`; `/torbox/test`; `/torbox/profile` | `:35-39` | TorBox | `:660`, `:684`, `:715`; `:700`; `:670` |
| GET, PUT; POST | `/qbittorrent`; `/qbittorrent/test` | `:40-42` | Single qBittorrent config | unused (`fetchQBittorrentSettings` and siblings, `:832-859`, have no caller) |
| GET, POST | `/stremio/addons` | `:44` | List, import add-on | `fe:lib/components/settings/StremioAddonsSettings.svelte:48`, `:82` |
| POST | `/stremio/addons/preview` | `:48` | Preview manifest | `fe:lib/components/settings/StremioAddonsSettings.svelte:65` |
| POST | `/stremio/addons/refresh` | `:49` | Refresh all add-ons | unused |
| PUT | `/stremio/addons/reorder` | `:50` | Reorder | `fe:lib/components/settings/StremioAddonsSettings.svelte:175` |
| PUT | `/stremio/addons/:id/enabled` | `:51` | Enable or disable | `fe:lib/components/settings/StremioAddonsSettings.svelte:152` |
| POST, DELETE | `/stremio/addons/:id` | `:52` | Refresh one, delete | `fe:lib/components/settings/StremioAddonsSettings.svelte:118`, `:193` |
| GET | `/metadata` | `api/metadata_settings.rs:16` | TMDB/TVDB key status | `:743` |
| PUT | `/metadata/:provider` | `api/metadata_settings.rs:17` | Save key | `:785` |
| POST | `/metadata/:provider/test` | `api/metadata_settings.rs:18` | Test key | `:760` |

### 1.9 Sonarr/Radarr emulation (`specs/emulation.md` has the protocol)

| Method | Path | Declared | Purpose | Auth | Caller |
|---|---|---|---|---|---|
| GET, POST | `/sabnzbd`, `/sabnzbd/api` | `api/sabnzbd.rs:20-23` | SABnzbd API | K | ext |
| any | other paths under `/sabnzbd` | `api/sabnzbd.rs:24` (fallback, `:27`) | Logs and answers unknown modes | K | ext |
| GET | `/api/indexer`, `/newznab/api` | `api/indexer.rs:23` | Newznab API | K | ext |
| GET | `/api/indexer/download`, `/newznab/api/download` | `api/indexer.rs:24` | NZB-shaped download document | K | ext |

The settings screen shows Sonarr and Radarr the URLs `http://flasharr:8484/newznab/api` and `http://flasharr:8484/sabnzbd/api` as fixed strings (`fe:lib/components/settings/IntegrationCards.svelte:85,111`).

## 2. Page table

`fe:routes/+layout.svelte` runs for every page. Shared modals are hosted there: Smart Search (`POST /api/search/smart`, `GET /api/media/:tmdb_id/downloads`) and Smart Grab (`POST /api/downloads`).

| Page | Stores and components that load data | Endpoints |
|---|---|---|
| layout (all pages) | `authStore`, `settingsStore`, `accountStore`, `downloadStore`, `qbitStore`, `systemStore`, `wsClient`; `StatusChecker` via `fe:lib/components/layout/AppViewport.svelte:92` | At start (`:144-182`): `GET /api/accounts` (start route, `:146`), WebSocket `/api/ws` (`:161`), integration refresh = `GET /api/settings/{sonarr,radarr,prowlarr,integration-status}` (`:164`), `GET /api/settings` (`:167`), `GET /api/accounts` again (`:170`), `GET /api/downloads/batches` (`:181`), `GET /api/auth/setup-status` (`:200`). Then `GET /api/health/status` every 30 s |
| `/` home (`fe:routes/+page.svelte`) | `downloadStore`, `engineStats`, arr store, `accountStore`; `CalendarWidget`, `RecentlyAdded`, `NetflowStats`, `Carousel3D` | `GET /api/arr/library`, `GET /api/arr/health` (`:163-172`), `GET /api/discovery/popular-today` (`:177`), `GET /api/arr/calendar`, `GET /api/arr/series`, `GET /api/arr/movies`, `GET /api/arr/history`; WebSocket task events |
| `/calendar` | arr store | `GET /api/arr/calendar` |
| `/discover` | arr store; `DiscoverFilterBar` | `GET /api/discovery/popular-today`, `/api/tmdb/search` or `/api/tmdb/discover/:type` (debounced 450 ms, `:246`); `GET /api/arr/movies` |
| `/movie/[id]` | tmdb service, arr store, `ui` | `GET /api/tmdb/movie/:id`, `…/similar`, `…/recommendations`, `GET /api/arr/movies`, `POST /api/arr/movies/add`; images |
| `/tv/[id]` | tmdb service, arr store, `ui` | `GET /api/tmdb/tv/resolve/:id`, `/api/tmdb/tv/:id`, `/api/tmdb/tv/:id/season/:n`, similar, recommendations, `GET /api/arr/series`, `GET /api/arr/episodes`, `POST /api/arr/series/add` |
| `/collection/[id]` | tmdb service, arr store, `ui`, `onDownloadEvent` | `GET /api/tmdb/collection/:id`, `GET /api/arr/movies`, `GET /api/media/:tmdb_id/downloads` (`:37`), `POST /api/arr/movies/add` (`:266`) |
| `/library` | arr store | `GET /api/arr/series`, `GET /api/arr/movies` |
| `/library/series/[id]` | arr store | `GET /api/arr/series`, `GET /api/arr/episodes` (`:54`) |
| `/downloads` | `downloadStore`, `qbitReducer`, `wsClient` | `GET /api/downloads/batches`, `…/batch/:id/items`, task and batch actions (1.6); WebSocket `SYNC_ALL`, `TASK_*`, `QBIT_*` |
| `/torrents` | `qbitStore`; `components/torrents/*` | `GET /api/instances` (`:53`), torrent list, transfer info, labels, inspector tabs, all 1.7 actions; WebSocket `QBIT_*` |
| `/settings` | `systemStore`, `accountStore`, `authStore`, arr store; `components/settings/*` incl. `StremioAddonsSettings` | Most of 1.8, 1.4 accounts and folder source, `POST /api/auth/change-password`, `GET /api/arr/library`, `GET /api/system/logs`, `/activity`; timers in 3.3 |
| `/setup` | `setupStore`, `ui` | `GET /api/setup/status`, `POST /api/setup/fshare`, `…/sonarr/test`, `…/radarr/test`, `…/complete` |

## 3. Realtime

### 3.1 Server to browser (`WsMessage`, `websocket/mod.rs:38-97`)

| Type | Sent | Frequency | Handled by |
|---|---|---|---|
| `SYNC_ALL` | On connect, active tasks only (`:163-186`) | Once | `fe:lib/stores/downloads.svelte.ts:1067` |
| `QBIT_SYNC_INIT` | On connect, one per instance (`:188-216`) | Once per instance | `fe:lib/stores/downloads.svelte.ts:1209`, `fe:lib/stores/qbit.svelte.ts:596` |
| `TASK_ADDED` | Event bus `Created` (`:279-290`) | Immediate | `fe:lib/stores/downloads.svelte.ts:1079` |
| `TASK_UPDATED` | `StateChanged`, `Completed`, `Failed` (`:291-308`) | Immediate | `fe:lib/stores/downloads.svelte.ts:1095` |
| `TASK_BATCH_UPDATE` | Progress, collected per task (`:309-314`, `:389-398`) | Every 500 ms if any (`:261`, `:410-428`) | `fe:lib/stores/downloads.svelte.ts:1133` |
| `TASK_REMOVED` | `Removed` (`:315-324`) | Immediate | `fe:lib/stores/downloads.svelte.ts:1165` |
| `ENGINE_STATS` | Engine stats if changed (`:431-452`) | Checked every 2 s (`:258`) | `fe:lib/stores/downloads.svelte.ts:1182` |
| `QBIT_TORRENT_UPSERT` | Each upserted torrent (`:358-368`) | One frame per changed torrent per poll | `fe:lib/stores/downloads.svelte.ts:1189`, `fe:lib/stores/qbit.svelte.ts:600` |
| `QBIT_TORRENT_REMOVED` | Each removed torrent (`:369`) | Per torrent | `fe:lib/stores/downloads.svelte.ts:1199`, `fe:lib/stores/qbit.svelte.ts:607` |
| `QBIT_TRANSFER_INFO` | After each poll (`:370`; `torrent/instance_manager.rs:273-277`) | Per poll per instance | `fe:lib/stores/qbit.svelte.ts:616` |
| `QBIT_ERROR` | Sync error (`:371`) | On error | `fe:lib/stores/qbit.svelte.ts:621` |
| `QBIT_HEARTBEAT` | After each poll (`:372`; `torrent/instance_manager.rs:279`) | Per poll per instance | no handler (only a type, `fe:lib/stores/websocket.ts:24`) |
| `INTEGRATION_SETTINGS_CHANGED` | Integration settings saved (`:339-352`) | On change | `fe:lib/stores/system.ts:604` |

The qBittorrent poll loop wakes every second and syncs each enabled instance when its interval has passed, with a floor of 2 s (`torrent/instance_manager.rs:142-165`). The database default for `poll_interval_secs` is 2 (`db/sqlite.rs:596`); the config struct default is 5 (`torrent/qbittorrent.rs:37`).

### 3.2 Browser to server

None. The server reads and ignores every text and binary frame (`websocket/mod.rs:233-253`). `send()` exists in the client (`fe:lib/stores/websocket.ts:159`) and no file calls it (AUDIT R32). There are no subscriptions: every socket receives every message type.

### 3.3 Repeated HTTP requests

| What | Trigger | Requests | Location |
|---|---|---|---|
| Health status | Every 30 s per open tab, client aborts after 8 s | `GET /api/health/status`, which runs Sonarr, Radarr, Fshare ping (up to 3 attempts, 5 s timeout each) and speed-test checks one after another | `fe:lib/components/StatusChecker.svelte:124,157`; `api/health.rs:47-53`, `:222`, `:319` |
| Integration state | Each window `focus`, each `visibilitychange` to visible, each WebSocket (re)connect, each `INTEGRATION_SETTINGS_CHANGED` | 4 requests; `integration-status` probes Sonarr, Radarr, Prowlarr live | `fe:lib/stores/system.ts:604-620`, `:553-571`; `api/settings.rs:649-660` |
| Integration status on settings page | Every 30 s while open | `GET /api/settings/integration-status` | `fe:routes/settings/+page.svelte:744` |
| Folder sync status | Every 2 s while a sync runs | `GET /api/folder-source/status` | `fe:routes/settings/+page.svelte:741` |
| Batch list | Every `TASK_ADDED` with a batch, every batch task reaching COMPLETED or FAILED, every removal of a batch task, every reconnect | `GET /api/downloads/batches` | `fe:lib/stores/downloads.svelte.ts:1090,1128,1177,1061` |
| Library overview | Every `TASK_REMOVED` | `GET /api/arr/library`, live from Sonarr and Radarr | `fe:lib/stores/downloads.svelte.ts:1179`; `api/arr.rs:155` |
| Torrent list | After add, delete, move, rename, label, queue change, filter change, and the refresh button | `GET /api/instances/:id/qbit/torrents` | `fe:lib/components/torrents/TorrentAddModal.svelte:156`, `fe:lib/components/torrents/TorrentDeleteModal.svelte:55`, `fe:lib/components/torrents/TorrentMoveModal.svelte:51`, `fe:lib/components/torrents/TorrentRenameModal.svelte:41`, `fe:lib/components/torrents/TorrentLabelsModal.svelte:56`, `fe:lib/components/torrents/TorrentQueueTable.svelte:211`, `fe:lib/components/torrents/TorrentFilterBar.svelte:46`, `fe:lib/components/torrents/TorrentHeader.svelte:82` |
| Discover results | Typing, debounced 450 ms | one search or discover request | `fe:routes/discover/+page.svelte:246` |

Other timers (`fe:lib/components/Carousel3D.svelte:68`, `fe:lib/components/ui/IntroOverlay.svelte:41,229`) request nothing.

### 3.4 Findings: why updates can feel "spamming and not realtime"

What in the code could cause the user's complaint. Whether each one is the cause has not been observed.

1. **qBittorrent changes are sent one frame per torrent, unbatched.** Every poll emits a `TorrentUpsert` per upserted torrent (`torrent/instance_manager.rs:261-266`) and each socket forwards each one at once (`websocket/mod.rs:354-379`). Inference: with many active torrents and a 2 s poll, this is a steady stream of frames per tab. FIX, certain.
2. **Each torrent frame reads every task, per socket.** `get_tasks()` runs for every `TorrentUpsert` on every connected socket (`websocket/mod.rs:360`). FIX, certain that it runs; the cost is suspected.
3. **Dropped messages are never recovered.** When a socket lags, the broadcast receiver skips messages and the loop just continues, with no resync (`websocket/mod.rs:327-331`, `:349`, `:381-383`, `:399-401`). A missed `TASK_UPDATED` or `QBIT_TORRENT_REMOVED` leaves the screen stale until a reload or reconnect. FIX, certain.
4. **The same progress arrives through two channels.** Task progress is taken from the event bus (`websocket/mod.rs:309-314`) and from the legacy progress channel (`:389-398`), and each event triggers `get_task_unified` on each socket. FIX, certain.
5. **The socket's instance metadata is frozen at connect.** `task_qbit_instances` is read once (`websocket/mod.rs:229-230`) and never refreshed, so instances added later are projected without metadata on old sockets. FIX, suspected.
6. **Every message is logged in the browser.** The client defaults to `debug: true` (`fe:lib/stores/websocket.ts:78`) and logs each message (`:184`). `QBIT_HEARTBEAT` has no handler, so it also logs "No handlers registered" after every poll. FIX, certain.
7. **Reconnection stops for good.** After 10 attempts with delays of 5 s × 1.5ⁿ (`fe:lib/stores/websocket.ts:76-77`, `:235-246`), about 9.5 minutes in total by calculation, the client stops trying and the page receives no further updates until reloaded. FIX, certain.
8. **Window focus and tab switching send live probes.** Each focus or visibility change sends 4 requests, one of which probes three external services (3.3). FIX, certain.
9. **The health check is slow and runs from every tab.** Sequential live checks behind a public route, every 30 s per tab, with a client abort at 8 s (3.3). Inference: when the checks take longer than 8 s, the status indicator never updates. FIX, suspected.
10. **Two health checks report a fixed answer.** `check_webhook` always returns healthy (`api/health.rs:210-221`). `check_websocket` counts receivers of `tx_broadcast` (`api/health.rs:197`), which nothing outside `main.rs` subscribes to (`main.rs:223` drops the only receiver), so it always says "Ready". FIX, certain.
11. **Events trigger full reloads.** A batch of N tasks added in one grab causes N `GET /api/downloads/batches`; each removed task causes a live Sonarr/Radarr library fetch; each torrent action is followed by a full torrent-list reload although the socket already delivers the change (3.3). FIX, certain.
12. **Search results arrive all at once.** Smart Search is one `POST` whose response is read only when the server has finished every source (`fe:lib/components/SmartSearchModal.svelte:115-147`). Nothing in the frontend reads a streamed response. FIX, certain.

## 4. Unused routes (candidates for DROP)

Routes that no frontend file calls and that are not emulation or setup. Each is a DROP candidate unless the rewrite needs the behaviour behind it, which the other specs decide.

- Health and system: `/health` (duplicate of `/api/health`), `/api/does-not-exist`, `/api/kpi`, `/api/stats`, `/api/system/version`.
- Auth: `GET /api/auth/session`, `GET /api/auth/verify`.
- Search: `GET /api/search`, `/api/search/enhanced`, `/api/search/multi`; all of `/api/discover/*`; `/api/discovery/smart-search`, `/api/discovery/available-on-fshare`, `/api/discovery/trending`; `/api/tmdb/genres/:media_type`, `/api/tmdb/trending/…`. Also the unmounted `router()` in `api/smart_search.rs:1059-1061` (marked `#[allow(dead_code)]`).
- Providers: all of `/api/providers/*` (duplicates of `/api/accounts` and `/api/setup/fshare`).
- Folder source: `POST /scan`, `GET /search`, `POST /search-season`. These may hold search behaviour used internally; `specs/fshare.md` decides.
- Library: `/api/arr/missing`, `/api/arr/storage`, `/api/arr/status`, `/api/arr/queue`, `/api/arr/queue/sweep`; `/api/media`, `/api/media/smart-grab`, `/api/media/history`, `/api/media/sync`, `/api/media/:tmdb_id`, `/api/media/:tmdb_id/episodes`.
- Downloads: `GET /api/downloads`, `GET /api/downloads/:id`, `/:id/status`, `/stats`, `/batch/:batch_id/progress`, `POST /backfill`.
- qBittorrent: `GET /api/instances/:id`, `GET /api/instances/:id/qbit/app-info`.
- Settings: `PUT /api/settings/indexer`, `POST /api/settings/stremio/addons/refresh`, and all of `/api/settings/qbittorrent*`, which duplicate the multi-instance `/api/instances` configuration.
- Setup: `GET /api/setup/indexer/key` (returns the indexer key without login until the first user exists, AUDIT R6) and `POST /api/setup/jellyfin/test`. Both are setup routes, but no screen calls them.

## 5. Frontend calls with no matching route

1. `searchTMDB` requests `GET /api/tmdb/search/${type}?query=…` (`fe:lib/services/tmdb.ts:326`). The backend serves `GET /api/tmdb/search` with parameters `q` and `media_type` (`api/tmdb.rs:24`, `:43`). `searchTMDB` has no caller, so this is dead code that would fail. FIX, certain.

No other frontend path or method without a matching route was found among the 121 `fetch(` sites and the `/api/tmdb/image` URLs.

## 6. Other findings

1. **An unknown `GET /api/...` path returns the app's HTML with status 200.** Only `/api/does-not-exist` answers with a JSON 404 (`main.rs:128-136`, `:569`). Everything else falls to `ServeDir::new("static").fallback(ServeFile::new("static/index.html"))` (`main.rs:570`). The tower-http 0.5.2 source says the fallback's status is not altered (`services/fs/serve_dir/mod.rs:194-199`), and non-GET requests get 405 by default (`:244-246`). A wrong path therefore shows up in the browser as a JSON parse error. FIX, certain.
2. **Public routes reach external services.** Besides AUDIT R5 (search, TMDB, discovery), `GET /api/health/status` is public and makes outbound requests to Sonarr, Radarr, Fshare and the speed-test tracker on every call (`main.rs:531`, `api/health.rs:47-53`). FIX, certain.
3. **Four error and response styles meet in the frontend.** Several helpers parse `error`, `message` or raw text (`fe:lib/stores/downloads.svelte.ts:391-395`) and check `content-type` before parsing (`fe:lib/stores/system.ts:292`). See AUDIT R14. KEEP as context only.
4. **Duplicate mounts.** Discovery at `/api/discovery` and `/api/discover` (`main.rs:542-543`); Newznab at `/api/indexer` and `/newznab/api` (`main.rs:559-560`); the accounts router at `/api/accounts` and `/api/providers/fshare/accounts` (`main.rs:515`, `providers/mod.rs:16`); the Fshare setup handler at `/api/setup/fshare` and `/api/providers/fshare/setup`; the search handler at `/api/search` and `/api/search/enhanced` (`api/search.rs:60,62`). DROP the duplicates. For Newznab, keep the path Sonarr and Radarr are configured with: the settings screen tells users `/newznab/api` (`fe:lib/components/settings/IntegrationCards.svelte:85`).
5. **The integration URLs shown to users are fixed strings.** `http://flasharr:8484/...` (`fe:lib/components/settings/IntegrationCards.svelte:85,111`) is right only for a container named `flasharr` on a shared Docker network. FIX, certain (relevant to the public release).
6. **No frontend request sends an API key.** The `apiHeaders()` helpers add only `Content-Type` (`fe:lib/stores/downloads.svelte.ts:387-389`); the browser relies on the session cookie. KEEP.

## Open questions

1. Should `/health` stay as an alias of `/api/health`? Proposed answer: no. The Docker health check uses `/api/health` (`Dockerfile`), and one liveness path is enough.
2. Do Sonarr or Radarr on the user's network use `/api/indexer` rather than `/newznab/api`? Unknown from the code. Proposed answer: serve both until M5-6 checks the user's actual indexer settings, then drop the unused one.
3. Is `/api/media/:tmdb_id/downloads` the only per-title download lookup the rewrite needs? Proposed answer: yes. The search dialog and the collection page use it to mark items already downloaded; it becomes a filter on the acquisitions list.
4. Is the single `/api/settings/qbittorrent` configuration still read by the backend (for example as a fallback when no instance exists)? Not checked here. Proposed answer: drop it from the API either way; `specs/torrent-debrid.md` says whether the backend still reads the stored keys.
