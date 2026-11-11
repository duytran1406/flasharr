# Spec: file placement and Sonarr/Radarr import (legacy behaviour)

Task M0-9. Describes the code on branch `recovery/2026-09-02`, read from `backend-legacy/src`. Citations are `path:line` relative to `backend-legacy/src`; `fe:` is relative to `frontend/src`. Tags: `KEEP` (default), `FIX` (with `certain` or `suspected`), `DROP`.

## 1. Purpose

After a download finishes, Flasharr puts the file where Sonarr or Radarr will find it, asks them to scan, and waits until they report the file as imported.
Placement runs inside the download pipeline (`specs/acquisition.md`); this spec starts where the transfer has ended and the task's `destination` holds the finished file.
Three mechanisms exist: move into the library (direct HTTP downloads), symlink into the library (torrents), and a manual backfill that asks Sonarr/Radarr to import from the download folder.

Mapping to ARCHITECTURE section 3: the legacy code has no `Placing` state. Placement runs while the task is already `Completed` (`downloader/orchestrator.rs:3580`, `:2701`). `Importing` means "waiting for Sonarr/Radarr confirmation". A finished import is again `Completed`, distinguished from "transfer done" only by `arr_announced = true` (`downloader/task.rs:288`).

## 2. Rules

### 2.1 Names and folders in the download directory (set when the task is created)

1. Download root is `downloads.directory`, default `/downloads` (`config.rs:105`). If `FLASHARR_SYMLINK_REAL_BASE` is set and the download root is `/downloads` or `{appData}/downloads` and the shared directory is writable, the shared directory replaces the download root (`main.rs:256-288`). KEEP.
2. Destination folders (`downloader/path_builder.rs:41-114`): movie `[{collection}/]{Title} ({Year})/{file}` (`:53-79`); TV `{Title} ({Year})/Season {n}/{file}`, `Season 1` when the season is unknown (`:80-104`); no metadata or other media type: `{root}/{file}` (`:105-113`). `Unknown Movie` / `Unknown Series` when the title is missing (`:62`, `:89`). KEEP.
3. Folder names are sanitised: `/ \ : * ? " < > |` become `_`, then trimmed (`downloader/path_builder.rs:133-142`). KEEP.
4. File extension is normalised: one of 17 video extensions is kept lower-cased, anything else becomes `mkv` (`downloader/path_builder.rs:119-130`, used at `downloader/orchestrator.rs:874-879`). KEEP.
5. TV file name with season and episode: `{Title} ({Year}) - S{ss}E{ee}.{ext}` or `{Title} - S{ss}E{ee}.{ext}`; the title is fetched from TMDB when missing; without a title the original name is kept (`downloader/orchestrator.rs:880-944`). KEEP.
6. Movie file name with a title: `{Title} ({Year}).{ext}` or `{Title}.{ext}` (`downloader/orchestrator.rs:946-952`). KEEP.
7. FIX certain: the title in rules 5 and 6 is not sanitised (`downloader/orchestrator.rs:913-925`, `:950-952`), unlike the folder names. A title containing `/` becomes a subdirectory when joined.
8. When the host reports a better file name later, the destination is rebuilt from `metadata_from_task`, which sets `year: None` (`downloader/orchestrator.rs:3393-3398`, `:1404`). FIX suspected: the folder then loses `(Year)` and differs from the folder chosen at creation.
9. A leading `/` in the file name is stripped before joining (`downloader/orchestrator.rs:861-863`). KEEP.

### 2.2 When placement runs

10. Engine downloads (Fshare, TorBox over HTTP): after the engine returns the final path, the task is marked `Completed`, then placement runs in the same worker (`downloader/orchestrator.rs:3569-3609`). KEEP the trigger; see rule 41.
11. Tasks created through the SABnzbd emulation (`host` is `sabnzbd` or `sabnzbd-fshare`, `downloader/orchestrator.rs:1808-1810`) skip placement; Sonarr/Radarr import them through the emulated SABnzbd history (`downloader/orchestrator.rs:3585-3593`; history paths in `specs/emulation.md`). KEEP.
12. qBittorrent torrents (`download_source == "torrent"`, `downloader/orchestrator.rs:1812-1814`): the qBittorrent sync loop runs placement when a task first reaches `Completed` with `arr_announced = false` (`downloader/orchestrator.rs:2701-2711`). qBittorrent tasks that are not torrent imports are marked announced without placement (`:2755-2759`). KEEP.
13. Placement is skipped, and the task stays `Completed` without confirmation, when Sonarr/Radarr is not configured (`downloader/orchestrator.rs:4408-4414`) or its `enabled && auto_import` is false (`:4416-4427`; `arr/client.rs:1726-1741`). KEEP.

### 2.3 Finding the Sonarr series or Radarr movie

14. Media type: season and episode set → TV episode; `batch_id` set → TV series; category containing `movie`/`radarr` → movie; `tv`/`sonarr` → TV episode; otherwise movie (`downloader/task.rs:462-485`). KEEP; FIX suspected: an uncategorised TV task without season/episode is treated as a movie.
15. TV: use the stored `arr_series_id`; otherwise look the series up by TVDB id; a TV task without TVDB id fails ("TV import requires canonical tvdb_id") (`downloader/orchestrator.rs:4430-4442`). KEEP.
16. Movie: use the stored `arr_movie_id`; otherwise look up by TMDB id; without TMDB id the task is skipped, not failed (`downloader/orchestrator.rs:4510-4517`). KEEP; the TV/movie asymmetry is deliberate in the code but undocumented.
17. Lookups load the whole library (`GET /api/v3/series`, `GET /api/v3/movie`) and search it (`arr/client.rs:407-443`, `:446-484`). KEEP the result; the cost is noted in section 3.
18. FIX certain: a lookup that gets a non-success HTTP status returns "not found" (`arr/client.rs:425-427`, `:465-467`), and "not found" makes placement add the item (rule 19). A Sonarr outage or a bad key therefore leads to add attempts.
19. If not found, placement adds the item: series with quality profile `1` and the first Sonarr root folder or `/data/media/tv` (`downloader/orchestrator.rs:4453-4485`); movie with profile `1` and the first root folder or `/data/media/movies` (`:4528-4560`). FIX certain: the add-time path uses the settings `sonarr_quality_profile_id` / `radarr_quality_profile_id` and the fallbacks `/tv` / `/movies` instead (`arr/artifact_manager.rs:124-148`, `:226-250`); the two disagree.
20. Adding uses `addOptions.searchForMissingEpisodes = false` / `searchForMovie = false`, `monitored = true`, and `seasonFolder = true` for series (`arr/client.rs:300-306`, `:372-377`). KEEP.
21. FIX certain: when the Sonarr lookup returns no entry with the wanted TVDB id, `add_series_by_tvdb` takes the first result instead (`arr/client.rs:291-295`), which can add the wrong series.
22. The library folder is read from Sonarr (`GET /api/v3/series/{id}` → `path`) or Radarr (`GET /api/v3/movie/{id}` → `path`) (`downloader/orchestrator.rs:4499-4507`, `:4574-4582`; `arr/client.rs:541-581`). KEEP.

### 2.4 Mapping container paths to shared paths

23. The source path is `task.destination`. It is used unchanged if it starts with `/data/media/` or `/data/flasharr-download/` (`downloader/orchestrator.rs:4594-4597`).
24. Otherwise, if `symlink_real_base` is set, the part after the first `/appData/downloads/` or `/downloads/` is re-rooted under it (`downloader/orchestrator.rs:4598-4632`). If neither occurs, the path is used unchanged with a warning.
25. The remapped path must exist inside Flasharr's own container, because it is checked and opened there (`downloader/orchestrator.rs:4657-4664`). In practice the shared folder has to be mounted in Flasharr at the same absolute path that Sonarr/Radarr use. KEEP as a deployment requirement; document it.
26. FIX certain: there are three mapping implementations with different rules. `move_to_arr_path` inline (`downloader/orchestrator.rs:4594-4636`); `remap_download_source`, used by backfill, which also passes `/data/downloads/` through (`:1406-1430`); `qbit_source_path`, used by backfill for torrents, which maps `/downloads` to `/data/downloads` without any setting (`:79-84`); plus the SABnzbd history mapping, which replaces `/appData/downloads/` and `/downloads/` with a hard-coded `/data/flasharr-download/` (`api/sabnzbd.rs:646-675`).
27. FIX certain (public release): the prefixes `/data/media/`, `/data/flasharr-download/`, `/data/downloads/` and the fallback roots in rule 19 are hard-coded for one homelab layout (`downloader/orchestrator.rs:1411-1413`, `:4594-4595`, `:4655`, `:1683`).
28. FIX suspected: a torrent's source is qBittorrent's own content path. Rule 24 re-roots any path containing `/downloads/` under Flasharr's direct-download base (`symlink_real_base`), which is a different folder from qBittorrent's.

### 2.5 Checks on the downloaded file

29. Skipped when the source is already under `/data/media/` (`downloader/orchestrator.rs:4655`). Otherwise the file must exist, be at least 1 MiB (`:4666-4675`) and pass a content sniff (`:4677-4696`). KEEP.
30. Content sniff (`downloader/orchestrator.rs:379-413`): accepted when the first bytes are EBML (`:385`), an ISO `ftyp` box (`:389`), `RIFF....AVI ` (`:393`), or the first byte is `0x47` (`:397`). Everything else is rejected, including HTML and JSON error pages. KEEP the intent; FIX suspected: a single `0x47` byte accepts any file that starts with `G`.
31. Torrents: only regular files with extension `mkv mp4 avi m4v ts mov` whose names do not contain `sample`, `trailer` or `extra` count as media; symlinks are skipped; a path that escapes the torrent root or contains `..` is an error (`downloader/artifact_placement.rs:4-34`, `:36-52`). The torrent source itself must not be a symlink (`:54-71`). KEEP.

### 2.6 Placement

32. TV target folder is `{series path}/Season {n}`; a TV task without a season number is skipped (`downloader/orchestrator.rs:4705-4720`). FIX suspected: by then rule 19 may already have added the series.
33. Torrents are symlinked, never moved (`downloader/orchestrator.rs:4722-4766`; `downloader/artifact_placement.rs:172-209`):
    - an explicit `file_idx` or `source_filename` selects one file; a file name must be unique (`downloader/artifact_placement.rs:73-99`);
    - a movie without explicit selection uses the largest file (`:188-193`) and keeps its file name (`:196-197`);
    - TV maps every selected file to `Season {s}/S{ss}E{ee}.{ext}` using the pattern `s(\d{1,2})[ ._-]*e(\d{1,3})` (`:101-105`, `:198-204`); a file without a match fails the whole placement (`:199-201`);
    - the symlink's parent must resolve inside the canonical library folder (`:107-118`); an existing identical symlink is accepted, any other existing target is a conflict (`:120-138`).
    KEEP. FIX suspected: a season pack containing one extra video whose name lacks `sample`/`trailer`/`extra` and an episode number fails entirely.
34. After symlinking, one Sonarr/Radarr rescan per placed file is sent (`downloader/orchestrator.rs:4733-4751`). FIX certain: N files send N identical `RescanSeries` commands. The episode numbers placed are stored in `selected_episodes` as JSON (`:4754-4760`); `destination` becomes the first symlink (`:4753`).
35. Direct downloads, in order (`downloader/orchestrator.rs:4768-4971`):
    1. source equals target: rescan only, placed (`:4770-4801`);
    2. create the target folder; failure is a placement failure (`:4803-4813`);
    3. source missing: rescan, treated as placed (`:4815-4835`);
    4. "already imported": the target folder holds a media file (any, for movies) or one whose name contains `SxxEyy` (TV); rescan, placed, file not moved (`:4837-4910`);
    5. an existing symlink at the target is removed; an existing regular file is a failure (`:4912-4925`);
    6. move the file (`downloader/artifact_placement.rs:140-170`): `rename`; across file systems (error 18), copy to a new file, `fsync`, delete the source, and remove the partial copy if copying fails. Then rescan; `destination` becomes the target (`downloader/orchestrator.rs:4933-4958`).
36. Hard links are never used. Copy is only the cross-device fallback of the move. KEEP as observed behaviour.
37. FIX certain: step 3 of rule 35 is unreachable for sources outside `/data/media/`, because rule 29 already failed them with "downloaded file not found". Its comment ("arr imported/renamed autonomously", `downloader/orchestrator.rs:4815`) describes a case that never reaches it.
38. FIX certain: step 4 of rule 35 treats an existing file as "already imported". When the download is an upgrade of a movie or episode that already has a file, the new file is never placed, and confirmation (rule 42) immediately succeeds because `hasFile` is already true. The download is silently left in the download folder.
39. FIX certain: the doc comment of `move_to_arr_path` says it requests import "from the shared download-client folder" and waits for `downloadFolderImported` (`downloader/orchestrator.rs:4397-4399`); the code moves or symlinks into the library and sends a rescan.

### 2.7 Asking Sonarr/Radarr to import

40. After placement, `POST /api/v3/command` with `{"name":"RescanSeries","seriesId":id}` or `{"name":"RescanMovie","movieId":id}` (`arr/client.rs:625-664`, `:672-711`). The `path` argument is ignored (`:625-629`). A failed rescan after a move is logged and ignored (`downloader/orchestrator.rs:4949-4951`); after a torrent symlink it fails the placement (`:4746-4750`). KEEP the command; FIX suspected: the two reactions to the same failure differ.

### 2.8 Confirming the import

41. FIX certain: for engine downloads the confirmation poll runs inside the download worker (`downloader/orchestrator.rs:3644-3690`), and workers await the whole task (`:3180-3250`). Each import holds one download slot for up to 10 minutes.
42. Polling (`arr/client.rs:819-1137`), every 8 seconds until the deadline:
    - TV with season and episode: confirmed when `GET /api/v3/episode?seriesId={id}` lists that episode with `hasFile` (`arr/client.rs:938-952`, `:1215-1229`), or when the history below matches.
    - TV with `selected_episodes` (torrents): each episode in turn with its own full timeout; stops at the first unconfirmed one (`downloader/orchestrator.rs:4190-4213`).
    - TV without episode number: history only (`arr/client.rs:841-911`).
    - Movie: confirmed when `GET /api/v3/movie/{id}` has `hasFile`, or the history matches (`arr/client.rs:1053-1069`).
    - History: `GET /api/v3/history?page=1&pageSize=50&sortKey=date&sortDirection=descending&seriesId|movieId={id}`; a record with `eventType == "downloadFolderImported"` and `downloadId` equal to the task UUID, case-insensitive (`arr/client.rs:844-877`, `:1071-1103`).
    KEEP the signals.
43. Timeout is 600 seconds, set by every caller (`downloader/orchestrator.rs:3647`, `:4184`). HTTP errors and non-success statuses during polling are logged and polling continues (`arr/client.rs:886-897`). An unparseable body counts as empty (`:858`).
44. FIX certain: the doc comment promises "title-based matching when no downloadId is stored" (`arr/client.rs:816`); no such fallback exists. Because rescans do not record Flasharr's UUID (the code says so at `arr/client.rs:914-916`), a TV task without an episode number can only time out.
45. FIX suspected: `hasFile` does not show that this download was imported; it is also true when the item already had a file (see rule 38).

### 2.9 Outcomes and states

46. Placement returns `Placed`, `Skipped` or `Failed` (`downloader/orchestrator.rs:346-367`).
47. Engine path (`downloader/orchestrator.rs:3610-3766`): `Placed` → `Importing`, poll, then `Completed` in every case; confirmed sets `arr_announced = true`, a timeout or error records `arr_announce_error` (`:3692-3731`). `Skipped` → stays `Completed`, no error. `Failed` → stays `Completed` with `arr_announce_error`.
48. Torrent path (`downloader/orchestrator.rs:2712-2753`) and restart path (`:4145-4288`): `Placed` → `Importing` and a spawned poll; confirmed → `Completed` and announced; timeout or error → stays `Importing` with the error (`:4245-4267`). `Failed` → `Importing` with `arr_announce_error`, and no poll is started (`:2748-2753`).
49. FIX certain: the two paths contradict each other. The comment "Contract 6: only mark COMPLETED once Arr import is confirmed" (`downloader/orchestrator.rs:4247`) holds for torrents but not for engine downloads, which become `Completed` after a timeout.
50. FIX certain: a torrent whose placement failed is never retried. The sync loop skips tasks already in `Importing` (`downloader/orchestrator.rs:2695-2699`), and after a restart only the confirmation poll runs (rule 54), which cannot succeed for a file that was never placed.
51. Once a task is `Importing` or `Completed`, a later transfer state from qBittorrent cannot move it back (`downloader/orchestrator.rs:52-61`), and a qBittorrent "completed" does not override a task not yet announced (`:67-77`). Tested (`:5424`, `:5444`). KEEP.
52. The UI receives `IMPORTING` and later `COMPLETED` through the progress broadcast and the event bus (`downloader/orchestrator.rs:3632-3642`, `:3769-3790`, `:4273-4286`). The frontend has an `IMPORTING` state and the fields `arr_announced`, `arr_announce_error` (`fe:lib/stores/downloads.svelte.ts:24`, `:126-127`). Whether the error is shown is covered by `specs/api-frontend-map.md`.

### 2.10 Creating the series or movie when a download is added

53. When a task is added, `ArrArtifactManager::manage_artifact` runs in a background task (`downloader/orchestrator.rs:1200-1206`): only for the first task of a batch, tracked in memory (`:1163-1185`, `:455`). It requires auto-import (`arr/artifact_manager.rs:56-66`); finds or adds the series by TVDB id, or the movie by TMDB id (`:86-189`, `:192-317`); on a Radarr `400` when adding, it looks the movie up again (`:274-303`). The id is written to all downloads with the same TMDB id (`db/sqlite.rs:3291-3340`) and merged into in-memory tasks (`downloader/orchestrator.rs:1215-1240`). KEEP the behaviour. FIX suspected: for TV the id is persisted only through the TMDB id (`arr/artifact_manager.rs:103-115`), so a TV task without a TMDB id keeps no `arr_series_id`. The same find-or-add logic exists a third time in `services/discovery_service.rs:59-110`.

### 2.11 Restart

54. On start, `load_pending_tasks` (called from `main.rs:385`) turns every `IMPORTING` task into a spawned confirmation poll (`debrid/restart.rs:31-33`; `downloader/orchestrator.rs:2199-2201`, `:2228-2247`). Placement is not repeated. A task without the Sonarr/Radarr id stays `Importing` with "missing Arr … id" (`:4165-4181`). KEEP the resume; FIX per rule 50.
55. `COMPLETED` tasks are terminal on restart (`debrid/restart.rs:28-30`), including those with an `arr_announce_error`. They are recovered only by backfill (rule 57).
56. DROP: `restore_from_db` (`downloader/orchestrator.rs:4291-4333`) resets `IMPORTING` to `QUEUED`, re-running the download. It has no caller; only `load_pending_tasks` runs.

### 2.12 Backfill

57. `POST /api/downloads/backfill?dry_run=&limit=&kind=` (`api/downloads.rs:203`, `:1663-1700`): defaults `dry_run=true`, `limit=50` clamped to 1–500, `kind` in `all|tv|movie`. It takes `COMPLETED` and `IMPORTING` tasks with `arr_announced = false` (`downloader/orchestrator.rs:1501-1538`), resolves the Sonarr/Radarr id, also by TMDB id through the whole series list (`:1573-1633`). If Sonarr/Radarr reports `hasFile` and a matching media file exists in the library folder, it marks the task announced (`:1656-1681`, `:86-122`). Otherwise it sends `DownloadedEpisodesScan` with the file path, or `DownloadedMoviesScan` with the parent folder, both with `downloadClientId` = task UUID and `importMode: "Move"` (`:1706-1722`; `arr/client.rs:714-803`). KEEP as a recovery tool.
58. FIX suspected: a backfill scan request does not start a confirmation poll or change the state (`downloader/orchestrator.rs:1724-1741`), so the task is selected again by the next backfill. It also selects SABnzbd-managed tasks (rule 11), which Sonarr imports on its own.
59. No frontend file calls the backfill route (grep for `downloads/backfill` in `frontend/src` finds nothing). It is reachable only through the API.

## 3. Edge cases and error handling

60. The engine may write somewhere other than `destination`: `/downloads` falls back to `{appData}/downloads` when not writable (`downloader/engine_simple.rs:155-176`), and an unwritable parent falls back to `{appData}/downloads/rescue/{file}` (`:95-110`). The returned path is saved as `destination` (`downloader/orchestrator.rs:3577-3578`). FIX suspected: a rescue path contains `/appData/downloads/` and is re-rooted under the shared base by rule 24, where the file does not exist, so placement fails with "downloaded file not found".
61. Torrent source: `apply_qbit_source_path` sets `destination` only to a candidate that passes the content sniff (`downloader/orchestrator.rs:1948-1967`). FIX suspected: a multi-file torrent's content path is a directory; reading a directory fails, so the sniff never accepts it, and placement relies on whatever `destination` held before (set unconditionally by `apply_qbittorrent_info`, `:1905-1912`, on another code path).
62. Partial torrent placement: symlinks made before a conflict stay; a retry accepts identical symlinks (`downloader/artifact_placement.rs:127-133`). KEEP.
63. Cross-device move: a failed copy removes the partial target and leaves the source (`downloader/artifact_placement.rs:160-165`). KEEP.
64. FIX certain: the Sonarr/Radarr HTTP client is `Client::new()` with no timeout (`arr/client.rs:209`). The poll deadline is checked only between requests, so one hung request blocks a poll, and on the engine path a download worker, without limit.
65. A Sonarr/Radarr configuration whose API key fails validation is dropped at client construction (`arr/client.rs:26-34`, `:207-213`), so placement behaves as "not configured". KEEP.
66. Episode confirmation fetches all episodes of the series every 8 seconds (`arr/client.rs:1188-1229`, `:938-942`). KEEP the signal; note the load for long series.
67. The episode pattern of rule 33 does not recognise `1x02` and takes only the first episode of `S01E01E02` (`downloader/artifact_placement.rs:101-105`). KEEP, record as a known limit.

## 4. External contracts

Authentication: header `X-Api-Key` with the Sonarr or Radarr API key from `ArrConfig.api_key` (`config.rs:84-89`); where it is stored is in `specs/settings-auth.md`. Base URL from `ArrConfig.url`, trailing `/` trimmed. No timeouts, retries or rate limits are set by the code.

| Call | Purpose | Code |
|---|---|---|
| `GET /api/v3/series` | Find series by `tvdbId` | `arr/client.rs:407-443` |
| `GET /api/v3/series/lookup?term=tvdb:{id}` then `POST /api/v3/series` | Add series | `arr/client.rs:259-332` |
| `GET /api/v3/series/{id}` | Series `path` | `arr/client.rs:541-573` |
| `GET /api/v3/rootfolder` | Root folders, first one used | `arr/client.rs:487-531` |
| `GET /api/v3/episode?seriesId={id}` | `hasFile` per episode | `arr/client.rs:1188-1229` |
| `GET /api/v3/movie` | Find movie by `tmdbId` | `arr/client.rs:446-484` |
| `GET /api/v3/movie/lookup/tmdb?tmdbId={id}` then `POST /api/v3/movie` | Add movie | `arr/client.rs:336-403` |
| `GET /api/v3/movie/{id}` | Movie `path`, `hasFile` | `arr/client.rs:575-617` |
| `POST /api/v3/command` `RescanSeries` / `RescanMovie` | Import after placement | `arr/client.rs:619-711` |
| `POST /api/v3/command` `DownloadedEpisodesScan` / `DownloadedMoviesScan` | Backfill import | `arr/client.rs:714-803` |
| `GET /api/v3/history?…&seriesId=` or `&movieId=` | `downloadFolderImported` with `downloadId` | `arr/client.rs:844-877`, `:1071-1103` |

Errors: non-success on add, path, root folder and command calls becomes an error with status and body text (`arr/client.rs:317-321`, `:388-392`, `:653-661`). Non-success on the two "exists" lookups becomes "not found" (rule 18). Radarr `400` on add is treated as "probably exists" (`arr/artifact_manager.rs:274-303`).

## 5. Data

| Item | Where | Use |
|---|---|---|
| `downloads.directory` | config, default `/downloads` (`config.rs:70-81`, `:105`) | Download root |
| `downloads.symlink_real_base` / env `FLASHARR_SYMLINK_REAL_BASE` | `config.rs:78-80`, `:108-110`; `main.rs:241-245` | Shared base for remapping (rule 24) |
| env `FLASHARR_APPDATA_DIR` | `downloader/engine_simple.rs:97`, `main.rs:252` | Rescue and fallback download folder |
| `sonarr` / `radarr` `ArrConfig {enabled, url, api_key (secret), auto_import}` | `config.rs:84-89` | Switches placement on, credentials |
| settings `sonarr_quality_profile_id`, `radarr_quality_profile_id` | `settings` table (`arr/artifact_manager.rs:126`, `:228`) | Quality profile when adding at task creation |
| `downloads.destination` | `downloader/task.rs:151` | Source before placement, library path after |
| `downloads.arr_series_id`, `arr_movie_id` | `db/sqlite.rs:229-230`; writers `:3272-3340` | Sonarr/Radarr id |
| `downloads.arr_announced`, `arr_announce_error` | `db/sqlite.rs:226`, `:232` | Import confirmed; last placement or import error |
| `downloads.file_idx`, `source_filename`, `selected_episodes` | `db/sqlite.rs:283-287` | Torrent file selection; episodes placed (JSON list of `[season, episode]`) |
| `downloads.tmdb_id`, `tvdb_id`, `tmdb_season`, `tmdb_episode`, `media_type`, `category`, `batch_id`, `download_source`, `host` | `downloader/task.rs:222-289` | Media type and identity |
| In memory: `announced_batches` | `downloader/orchestrator.rs:455`, `:553` | Batches whose series was already managed; lost on restart |

## 6. Tests that exist

| File | Tests | Covers |
|---|---|---|
| `downloader/artifact_placement.rs` | 5 (`:222-336`) | Symlink leaves source untouched; move leaves no source; season-pack filtering and mapping; selection by index and name, idempotency, conflict, symlink skipping; library parent escape |
| `downloader/orchestrator.rs` | 2 (`:5424`, `:5444`) | Status refresh cannot claim completion before import; import states do not regress |
| `downloader/path_builder.rs`, `arr/artifact_manager.rs`, `arr/client.rs`, `debrid/restart.rs` | 0 | — |

No test covers `move_to_arr_path`, the path remapping, the content sniff, the confirmation polls or backfill.

## 7. Open questions

1. Does Sonarr import a symlink named only `S01E02.mkv` inside the series folder (rule 33)? My answer: unverified; the new code should name the link `{Series} - S01E02.{ext}`, which is at least as parseable. Check on staging in M5.
2. Does the user's Sonarr use `Season {n}` as its season folder format? The code assumes it (rule 32, `downloader/orchestrator.rs:4717`). My answer: read the folder from Sonarr's episode file paths or naming settings instead of assuming; until checked, keep `Season {n}`.
3. Should a direct download be moved into the library (today) or left in the download folder for `DownloadedEpisodesScan`, so Sonarr/Radarr do the move and rename? My answer: the backfill mechanism, because it lets Sonarr/Radarr own the library and records Flasharr's id in their history, which makes confirmation exact. This is a design decision for M5, not a spec rule.
4. Is a quality upgrade (rule 38) a real use case for the user? My answer: yes for a library manager; the current code cannot do it.
5. What should happen to a torrent's symlinks when qBittorrent removes the torrent's data? Not handled anywhere in this area. My answer: out of scope for placement; record it for the qBittorrent manager (M6).
6. Is the 1 MiB minimum (rule 29) meant to reject error pages only? My answer: yes; the content sniff already does that, and the minimum can stay as a cheap first check.
