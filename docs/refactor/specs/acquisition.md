# Spec: acquisition (legacy `downloader/`)

Written in task M0-9 on 2026-11-11 from branch `v2` (legacy code at `backend-legacy/src`, unchanged from `recovery/2026-09-02`). Citations are `path:line` relative to `backend-legacy/src`; `fe:` paths are relative to `frontend/src`.

## 1. Purpose

The legacy download pipeline turns a grab (a Fshare link, a TorBox item or a torrent) into a file on disk and hands it to placement and Sonarr/Radarr import. It is one in-memory task manager, a pool of workers, a single-stream HTTP engine, a string-based error classifier, and qBittorrent watchers, all driven from `downloader/orchestrator.rs` (5,487 lines).
Placement and import confirmation are described in `placement-import.md`; this spec stops at the hand-over (rule 40).

## 2. Rules

### 2.1 States and how they are stored

| Legacy state (`downloader/task.rs:18-41`) | Set anywhere? | ARCHITECTURE §3 state | Note |
|---|---|---|---|
| `QUEUED` | yes | `Queued` | |
| `STARTING` | yes | `Resolving` | URL resolution, file-info enrichment, qBittorrent add and confirmation |
| `DOWNLOADING` | yes | `Downloading` | |
| `PAUSED` | yes | `Paused` | |
| `WAITING` | yes | `Waiting` | retry pending, or qBittorrent not confirmed yet |
| `COMPLETED` | yes | `Completed` (and an unnamed "Placing") | Legacy sets `COMPLETED` before placement (`downloader/orchestrator.rs:3580`) and also leaves it after a failed placement or import (rule 33) |
| `FAILED` | yes | `Failed` | |
| `IMPORTING` | yes | `Placing` + `Importing` | Legacy enters it after placement succeeded and while polling Sonarr/Radarr |
| `CANCELLED` | **no** | `Cancelled` | No code assigns it; a cancelled transfer ends `FAILED` (rule 20) |
| `EXTRACTING` | **no** | none | Never assigned |
| `SKIPPED` | **no** | none | Never assigned |

1. Tasks are kept in an in-memory map in `DownloadTaskManager` (`downloader/manager.rs:15-20`) and persisted to the `downloads` table with `db.save_task` at selected points only (rules 7, 13). Progress fields are written to the database only when some other change saves the task. KEEP the store-backed list; DROP the cache split (rule 51).
2. **FIX (certain).** The state machine is not used. `DownloadTask::transition_to` (`downloader/task.rs:416-428`) has no caller anywhere in the backend; every state change is a direct assignment (for example `downloader/manager.rs:146`, `downloader/orchestrator.rs:3279`, `api/downloads.rs:1103`). Invalid transitions such as `COMPLETED → IMPORTING` (`downloader/orchestrator.rs:3580` then `:3618`) happen freely.
3. **FIX (certain).** Two capability tables disagree. `DownloadState::can_pause` allows `STARTING` and `WAITING` (`downloader/task.rs:52-57`); `StartingState` does not allow pause (`downloader/state_machine.rs:87-109`). `DownloadState::can_retry` allows `SKIPPED` (`downloader/task.rs:79-84`); `SkippedState` does not (`downloader/state_machine.rs:327-347`). The API uses the `task.rs` table (`api/downloads.rs:1081`, `:1131`).
4. DROP `EXTRACTING`, `SKIPPED` and the `TaskStateFactory` singletons (`downloader/state_machine.rs:381-414`): no producer.
5. **FIX (suspected).** A database row whose state string is unknown is read back as `QUEUED` (`db/sqlite.rs:995-1008`), so a corrupt or future state silently restarts a download.

### 2.2 Transitions as the code performs them

| # | Trigger | From → to | Where | Saved to DB |
|---|---|---|---|---|
| T1 | Add (UI, Smart Grab, emulation) | none → `QUEUED` | `downloader/orchestrator.rs:972-1148` | yes, `:1116-1120` |
| T2 | Worker claims a queued task | `QUEUED → STARTING` | `downloader/orchestrator.rs:3279-3293` | yes |
| T3 | Worker claims a due waiting task | `WAITING → STARTING` | `downloader/manager.rs:338-349`, then `downloader/orchestrator.rs:3279` | yes (second step) |
| T4 | URL resolved | `STARTING → DOWNLOADING` | `downloader/orchestrator.rs:3511-3521` | **no** |
| T5 | URL resolution fails | `STARTING → FAILED` | `downloader/orchestrator.rs:3428-3443` | yes |
| T6 | Engine finished | `DOWNLOADING → COMPLETED` (memory) | `downloader/orchestrator.rs:3578-3580` | later |
| T7 | Placement placed the file | `COMPLETED → IMPORTING → COMPLETED` | `downloader/orchestrator.rs:3611-3736` | yes |
| T8 | Placement skipped or failed | stays `COMPLETED` | `downloader/orchestrator.rs:3739-3765` | yes |
| T9 | Engine error, retryable class | `DOWNLOADING → WAITING` | `downloader/orchestrator.rs:3871-4077` | yes, `:4080-4084` |
| T10 | Engine error, final | `→ FAILED` | `downloader/orchestrator.rs:4100-4143` | yes |
| T11 | User pause | `QUEUED/STARTING/DOWNLOADING/WAITING → PAUSED` | `api/downloads.rs:1069-1116` | yes |
| T12 | User resume | `PAUSED/WAITING/SKIPPED/QUEUED → QUEUED` (torrent: `→ DOWNLOADING`) | `api/downloads.rs:1119-1173` | yes |
| T13 | User retry | `WAITING/COMPLETED/FAILED/CANCELLED/SKIPPED → QUEUED` | `downloader/manager.rs:186-197` via `api/downloads.rs:1176-1203` | **no** |
| T14 | User re-download | any → `QUEUED` | `downloader/orchestrator.rs:2500-2568` | yes |
| T15 | Pause all / resume all | as T11 / T12 | `downloader/orchestrator.rs:2365-2497` | yes (batch) |
| T16 | User delete | any → row removed | `api/downloads.rs:1012-1066` | yes |
| T17 | Restart | see 2.6 | `downloader/orchestrator.rs:2142-2260` | yes |
| T18 | qBittorrent watchers | see rule 37 | `downloader/orchestrator.rs:2597-2898` | yes |

6. KEEP the meaning of T1-T16. Each becomes an event in the new `transition(state, event)`.
7. **FIX (certain).** T4 is not persisted: the database shows `STARTING` for the whole HTTP download (`downloader/orchestrator.rs:3511-3521` has no `save_task`). After a crash the row says `STARTING`, and lists read from the database show the wrong state.
8. **FIX (certain).** T13 changes only the in-memory task and saves nothing (`downloader/manager.rs:186-197`; `api/downloads.rs:1183-1187`). Failed tasks are evicted from memory 300 s after failing (`downloader/manager.rs:585-597`, `:631-643`), after which retry answers "Task not found or cannot be retried". Retry also increments `retry_count` (`downloader/manager.rs:191`) where resume resets it (`api/downloads.rs:1139`).
9. **FIX (certain).** User actions and workers overwrite each other. The API loads a copy, changes it and writes the whole task back with `update_task` (`api/downloads.rs:1102-1108`, `:1161-1165`); the worker does the same with its own copy (`downloader/orchestrator.rs:3513`, `:3579`). Whichever writes last wins. Example (suspected): a pause during `STARTING` is overwritten by the worker's `DOWNLOADING` at `:3512-3513`; the cancelled token then makes the engine fail and the task ends `FAILED` "Download cancelled" (`:3826-3844`) instead of `PAUSED`.

### 2.3 Workers, queue and concurrency

10. The number of workers is `max_concurrent` (`downloader/orchestrator.rs:580-584`), from `downloads.max_concurrent` (default 3, `config.rs:106`; `main.rs:233-234`). `DownloadConfig::default` says 2 (`downloader/config.rs:59`) but production passes the app value. KEEP a configurable limit.
11. An idle worker sleeps until notified or 2 s (`downloader/orchestrator.rs:3239-3242`). A worker whose id is at or above the current limit idles in 500 ms steps (`:3200-3206`).
12. Claim order: first any `WAITING` task whose `wait_until` has passed (or is unset), then `QUEUED` tasks sorted by priority descending, remaining bytes ascending, progress descending, creation time ascending (`downloader/manager.rs:299-413`, sort `:354-372`). `priority` is always 0 (only `DownloadTask::new` sets it, `downloader/task.rs:357`), so the effective order is smallest remaining size first, and size 0 (unknown) sorts first. KEEP the order; open question Q3.
13. A claimed task id is held in `processing_tasks` (`downloader/manager.rs:17-19`); claiming skips tasks in that set (`:314`, `:321`). The set is cleared only by `pause_task`, `pause_all`, `release_processing`, `mark_failed` and `mark_completed` (`:153-156`, `:217-222`, `:416-418`, `:450-454`, `:467-472`).
14. **FIX (certain). Pause then resume never restarts an HTTP download.** The single-task pause endpoint does not call `pause_task` (`api/downloads.rs:1102-1108`), and the worker's paused branch returns without releasing the claim (`downloader/orchestrator.rs:3797-3822`). Resume sets `QUEUED` (`api/downloads.rs:1157`), which the claim filter skips because the id is still in `processing_tasks` (`downloader/manager.rs:321`). The task sits in `QUEUED` until "Pause all" (which uses `pause_task`, `downloader/orchestrator.rs:2416`) or a restart.
15. **FIX (certain). Expired links and network errors leave a task `WAITING` forever.** Only the `Retryable` branch releases the claim (`downloader/orchestrator.rs:3958`). The `UrlRefreshNeeded` branch (`:3871-3935`) and the `SystemIssue` branch (`:4031-4077`) set `WAITING` without releasing it, so the claim filter (`downloader/manager.rs:312-314`) never picks the task again. Fshare VIP links expire and answer 403 (`downloader/error_classifier.rs:189-210`), so this hits every long Fshare download whose link expires. Resume does not help (rule 14). Inference: this matches the reported "download pipeline" failure.
16. **FIX (certain).** Workers also do slow non-download work: qBittorrent add (30 s budget, `downloader/orchestrator.rs:3086`) plus confirmation (60 s, `:3101-3106`), and Sonarr/Radarr import polling for up to 600 s (`:3647-3690`). With the default 3 workers, three finished downloads waiting for import stop all new downloads for up to 10 minutes.
17. **FIX (certain).** Lowering then raising `max_concurrent` starts duplicate workers. Lowering leaves the high-numbered workers alive and idle (`downloader/orchestrator.rs:4379-4387`, `:3200-3206`); raising spawns new workers with the same ids (`:4375-4378`), and the old ones wake too, so more downloads run than configured.
18. There is no speed limit anywhere in `downloader/` (no limiter code; `DownloadConfig` has no such field, `downloader/config.rs:23-54`).

### 2.4 The HTTP engine

19. One stream per file (`downloader/engine_simple.rs:1-4`). Client: user agent `Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36`, connect timeout 60 s, TCP keepalive 60 s, total request timeout 24 h, 10 idle connections per host (`:28-35`). KEEP single stream (REFACTOR_PLAN non-goal).
20. Data goes to `<destination>.<ext>.flasharr` and is renamed to the destination when the stream ends (`downloader/engine_simple.rs:131-148`), so Sonarr/Radarr never see a partial file. KEEP. A file without extension gets the name `<name>..flasharr` (inference from `:131-134`).
21. Resume: if the temporary file exists, the request carries `Range: bytes=<size>-` (`downloader/engine_simple.rs:193-204`). `206` appends; `200` with an existing partial file truncates and restarts from 0 (`:228-242`); total size is `existing + Content-Length` on `206`, else `Content-Length`, else 0 (`:220-225`). KEEP.
22. **FIX (suspected).** `416 Range Not Satisfiable` is treated as "file already complete" without comparing sizes (`downloader/engine_simple.rs:210-213`), and a stream that ends early without an error is accepted: the final size is never compared with the expected total (`:294-311`). A truncated or oversized partial file can be renamed as complete. Placement later rejects files under 1 MiB or without a media header (`downloader/orchestrator.rs:4666-4695`), but the task still ends `COMPLETED` (rule 33).
23. **FIX (suspected).** No idle or read timeout: a connection that stays open but stops sending data is only abandoned by the 24 h total timeout (`downloader/engine_simple.rs:33`) or a TCP keepalive failure.
24. Cancellation is checked once per received chunk (`downloader/engine_simple.rs:253-255`); the partial file is kept, so pause and resume continue from it. KEEP.
25. Any non-success status other than 416 becomes the error text `HTTP error: <status>` (`downloader/engine_simple.rs:215-217`), which the classifier parses (rule 27).
26. **FIX (suspected).** If the destination's parent cannot be created or written, the engine silently writes to `$FLASHARR_APPDATA_DIR/downloads/rescue/<file>` (`downloader/engine_simple.rs:66-113`), and `/downloads/...` paths are silently remapped to `$FLASHARR_APPDATA_DIR/downloads/...` when `/downloads` is not writable (`:155-179`). The task's destination is updated to the real path (`downloader/orchestrator.rs:3578`). A misconfigured volume therefore produces files outside the folders Sonarr/Radarr can see, with no error shown.

### 2.5 Errors, retry and backoff

27. Errors are classified from the lower-cased error text (`downloader/error_classifier.rs:43-144`). An HTTP status is first extracted from the patterns `http status `, `http error: `, `http `, `status code `, `status: ` (`:306-336`). The table below is the full policy. "Max" is compared with the task's single `retry_count`.

| Match | Legacy category | Max | Delay | Nearest ARCHITECTURE §3 class |
|---|---|---|---|---|
| 2xx | Retryable | 1 | 1 s | Transient |
| 3xx | Retryable | 3 | 2 s | Transient |
| 400 | Permanent | | | Invalid |
| 401 with "token" or "session" | UrlRefreshNeeded | 3 | 3 s | (refresh link) |
| 401 otherwise | AccountIssue | | | Auth |
| 402 | AccountIssue | | | Auth |
| 403 with "expired" or "token", or plain 403 | UrlRefreshNeeded | 3 | 3 s | (refresh link) |
| 403 with "suspended" or "banned" | AccountIssue | | | Auth |
| 404 with "file" | Permanent | | | NotFound |
| 404 otherwise, 410 | UrlRefreshNeeded | 3 | 3 s | (refresh link) |
| 408 | Retryable | 10 | 5 s | Transient |
| 429 | Retryable | 10 | 30 s | RateLimited |
| 451 | Permanent | | | Permanent |
| 500 / 502 / 503 / 504 | Retryable | 5 / 10 / 10 / 10 | 10 / 5 / 10 / 15 s | Transient |
| other 4xx | Permanent | | | Permanent |
| other 5xx | Retryable | 5 | 10 s | Transient |
| "timeout", "timed out" | Retryable | 20 | 5 s | Transient |
| "body error", "incomplete message" | Retryable | 10 | 3 s | Transient |
| "connection reset", "broken pipe" | Retryable | 10 | 3 s | Transient |
| "connection refused" | Retryable | 5 | 10 s | Transient |
| "dns", "resolve", "name resolution" | SystemIssue | 5 | 10 s | Transient |
| "no route", "network unreachable" | SystemIssue | 10 | 10 s | Transient |
| "no space", "disk full", "permission denied" | Permanent | | | Permanent |
| "ssl", "tls", "certificate" | SystemIssue | 3 | 10 s | Transient |
| anything else | Retryable | 3 | 5 s | Transient |

Sources: `downloader/error_classifier.rs:53-143` and `:147-298`; the 3 s refresh delay is `downloader/orchestrator.rs:3897`, the 10 s system delay `:4040`.

28. KEEP the classes and numbers above as the starting policy, ported into typed errors.
29. **FIX (suspected).** Classification by substring is fragile: any message containing "resolve" is treated as a DNS failure (`downloader/error_classifier.rs:90-98`), and the 403 handling is written for Fshare (`:189-210`) but applies to every host.
30. Retryable delay is the category's fixed delay, capped at `retry.max_delay_ms` = 60,000 ms (`downloader/orchestrator.rs:3948-3949`; `downloader/config.rs:100`). There is no exponential backoff: `calculate_retry_delay_static` (`downloader/orchestrator.rs:4091-4096`) has no caller. DROP the unused `RetryConfig` fields and the `retry_attempts`, `retry_backoff_base`, `retry_max_wait` settings (`downloader/config.rs:33-40`, `:76-103`; `main.rs:237-240`): nothing reads them.
31. **FIX (suspected).** One `retry_count` is shared by all categories and never reset by progress (`downloader/orchestrator.rs:3875`, `:3943`, `:4036`). Five earlier timeouts make the next 403 fail at once (max 3), and a large file that keeps making progress still fails after 20 timeouts in total.
32. **FIX (certain).** URL resolution errors are never classified or retried: any error from the host handler fails the task (`downloader/orchestrator.rs:3428-3443`), including a temporary Fshare API error or rate limit. The TorBox link renewal paths fail the same way (`:3359-3371`, `:3485-3497`).
33. **FIX (certain).** A failed placement or import still ends `COMPLETED`. Placement failure keeps `COMPLETED` with `arr_announce_error` (`downloader/orchestrator.rs:3751-3765`); import-poll timeout or error also writes `COMPLETED` (`:3693-3736`). The restart path does the opposite and keeps `IMPORTING` on timeout (`:4252-4266`).
34. Link refresh: on `UrlRefreshNeeded` the task goes `WAITING` for 3 s with the original link restored as `url`, so the next claim resolves a fresh direct link and the engine resumes the partial file with `Range` (`downloader/orchestrator.rs:3871-3901`). For TorBox direct links both URLs are cleared and the next claim calls `refresh_link_from_db` (`:3888-3891`, `:3446-3499`). KEEP the behaviour; rule 15 currently blocks it.
35. Resolution records `expires_at = now + 6 h` (`downloader/orchestrator.rs:3421-3424`, `:3477-3480`). Nothing reads `url_metadata` (no reader outside `downloader/task.rs`), so links are refreshed only after a failure, never ahead of expiry. KEEP reactive refresh; open question Q4.

### 2.6 Restart recovery

36. At start, `load_pending_tasks` loads rows in `QUEUED, PAUSED, IMPORTING, DOWNLOADING, STARTING, WAITING` (`downloader/orchestrator.rs:2150-2157`) and applies `debrid::restart::restart_decision` (`debrid/restart.rs:24-55`):

| Stored state | Execution strategy | Decision | Code |
|---|---|---|---|
| `QUEUED`, `PAUSED` | any | kept as is | `debrid/restart.rs:25-27` |
| `IMPORTING` | any | kept; import polling restarted in a background task | `debrid/restart.rs:31-33`; `downloader/orchestrator.rs:2229-2247` |
| `STARTING`, `DOWNLOADING` | `local_qb` or none, not a torrent | reset to `QUEUED`; the engine resumes the partial file | `debrid/restart.rs:52`; `downloader/orchestrator.rs:2202-2207` |
| `STARTING`, `DOWNLOADING` | `local_qb` or none, torrent | kept; left to the qBittorrent watchers (rule 37) | `downloader/orchestrator.rs:2202-2208` |
| `STARTING`, `DOWNLOADING` | `torbox_http` | kept, "for remote resume" | `debrid/restart.rs:38-51`; `downloader/orchestrator.rs:2192-2198` |
| `WAITING` with message "qBittorrent torrent is absent…" | any | reset to `QUEUED` first | `downloader/orchestrator.rs:2164-2172` |
| other `WAITING` | any | **`FAILED` "unknown restart state"** | rule 38 |

37. Torrent tasks are reconciled by two background loops, not by workers: a consumer of qBittorrent mirror events (`downloader/orchestrator.rs:2597-2785`) and a ticker every 5 s (`:2787-2898`). The ticker asks qBittorrent for each torrent task in `QUEUED/STARTING/DOWNLOADING/WAITING`, applies `managed_qbit_decision` (`:225-266`) and saves the task every tick. Details are in `torrent-debrid.md`. KEEP the rule that a restored torrent is never added twice (`:152-167`, `:5196-5236` tests).
38. **FIX (certain). Every `WAITING` task becomes `FAILED` on restart.** The state is mapped to the string `"OTHER"` (`downloader/orchestrator.rs:2173-2182`); `restart_decision` returns `Err("unknown restart state")` for it (`debrid/restart.rs:34-35`); the error branch marks the task failed (`downloader/orchestrator.rs:2209-2218`).
39. **FIX (certain).** TorBox tasks kept in `STARTING`/`DOWNLOADING` at restart are never resumed. Workers only claim `QUEUED` and `WAITING` (`downloader/manager.rs:309-321`); the `ResumeExistingRemote` decision is only logged (`downloader/orchestrator.rs:2192-2198`); nothing else picks these tasks up (no other use of `ResumeExistingRemote`).

### 2.7 Hand-over to placement and import

40. After the engine succeeds, the worker calls `move_to_arr_path` (`downloader/orchestrator.rs:3603-3608`; torrents at `:2705-2710`). Tasks created through the SABnzbd emulation (`host` `sabnzbd` or `sabnzbd-fshare`) skip placement and let Sonarr/Radarr import natively (`:1808-1810`, `:3585-3593`). Placement, the 1 MiB minimum (`:4666`), the media-header check (`:379-414`) and import confirmation are specified in `placement-import.md`.

### 2.8 Duplicate detection

41. Identity: provider id is the host in lower case, or `torrent` for qBittorrent; the item id is the Fshare item id from the URL, the torrent info hash, or the external id (`downloader/orchestrator.rs:34-50`, `:703-715`). KEEP.
42. Existing task with the same identity, checked in memory then in the database (`downloader/orchestrator.rs:717-810`), then by external provider and id (`:812-841`):
    - `FAILED` or `CANCELLED`: deleted, and the new task is created. KEEP.
    - `COMPLETED` with `force_redownload`: deleted, new task created. KEEP.
    - any other state: the add fails with "Download already exists (<STATE>)" (`:1451-1464`, `:771-774`), which the API turns into `409` by matching the text "already exists" (`api/downloads.rs:994-999`). KEEP the 409; FIX (suspected) the string match.
43. One current task per movie or episode: `save_task_replacing_current` marks any current row with the same media key (`movie:<tmdb>` or `episode:<tvdb>:<season>:<episode>`, `downloader/task.rs:329-338`) as superseded and returns it (`db/sqlite.rs:955-977`); the orchestrator then deletes the old task and removes its torrent from qBittorrent (`downloader/orchestrator.rs:1116-1130`). KEEP.
44. **FIX (suspected).** Neither replacement (rule 43), delete (`downloader/manager.rs:114-135`; `api/downloads.rs:1036-1040`) nor re-download (`downloader/orchestrator.rs:2500-2568`) cancels the old task's token, so a worker already downloading it keeps writing the file. Re-download is allowed in any state and deletes `task.destination` (`:2516-2523`), which after placement may be the library path (inference from the `Placed` outcome updating the destination, `:348-356`).
45. A TV add without show metadata is rejected with "TV download requires show metadata" (`downloader/orchestrator.rs:684-692`); TV tasks get a canonical batch id from tvdb/tmdb id and title (`:693-698`). KEEP.
46. **FIX (suspected).** `validate_download_request` (`downloader/orchestrator.rs:2264-2357`), which rejects a grab whose movie or episode already has a file in Radarr/Sonarr, has no caller. Open question Q2.
47. DROP `DuplicateDetector::handle_duplicate` (`downloader/duplicate_detector.rs:30-129`): marked "Not yet wired", no caller.

### 2.9 Progress reporting

48. The engine reports every 250 ms (`downloader/engine_simple.rs:250`, `:263`): bytes, total, speed, ETA, percentage. Speed is the average since this session started (`:264-269`), not a recent rate, so after a slowdown or a stall the shown speed and ETA change slowly. **FIX (suspected)**, relevant to "not realtime".
49. Each report spawns a separate tokio task to write the in-memory task (`downloader/orchestrator.rs:3536-3550`) and sends a `ProgressUpdate` on the `progress_tx` broadcast channel (`:3553-3562`, capacity 1000, `:486`). **FIX (suspected):** spawned writes can land out of order, so progress can step backwards.
50. Progress is not written to the database during an HTTP download (rule 7). After a restart the row shows the bytes from the last save.
51. Two channels carry task changes: `progress_tx` ("legacy, will be deprecated", `downloader/orchestrator.rs:430-431`) and an `EventBus` (`downloader/events.rs:79-120`, capacity 1000, `downloader/orchestrator.rs:489`). The in-memory cache listens to the bus (`downloader/manager.rs:547-609`). DROP the dual channels and the cache eviction timers (`downloader/manager.rs:572-597`, `:613-663`).
52. Per browser connection, the WebSocket (`websocket/mod.rs:219-453`):
    - `Created` → `TaskAdded` at once (`:279-290`).
    - `StateChanged`, `Completed`, `Failed` → `TaskUpdated` at once **and** again in the next batch (`:291-307`). **FIX (certain):** every state change is sent twice.
    - each `ProgressUpdate` → look up the full task and queue it (`:389-398`); the queue is flushed every 500 ms as one `TaskBatchUpdate` with full task objects (`:261`, `:410-428`). So each active download costs about two full-task messages per second per tab.
    - engine stats every 2 s if changed (`:258`, `:431-453`); building them runs a database count query (`downloader/orchestrator.rs:1759-1788`) per open tab every 2 s. **FIX (suspected)**, a cost of the "spamming".
    - every qBittorrent mirror upsert, for any torrent in qBittorrent, is sent unbatched after cloning all tasks (`websocket/mod.rs:354-379`). See `torrent-debrid.md`.
53. **FIX (certain).** Removals never reach the browser. The `TaskRemoved` message is only produced from an event-bus `Removed` (`websocket/mod.rs:315-324`), which no production code publishes (`TaskEvent::Removed` is only matched, never built, outside `downloader/events.rs`). `broadcast_task_removed` sends on `progress_tx` (`downloader/orchestrator.rs:2077-2090`), which the socket turns into a lookup of the deleted task that finds nothing (`websocket/mod.rs:393-397`).
54. **FIX (certain).** `broadcast_task_update` publishes `StateChanged` with `old_state` equal to `new_state` (`downloader/orchestrator.rs:2064-2070`), so subscribers cannot tell what changed.
55. **FIX (certain).** The cache's event listener ends for good the first time its receiver lags, because it loops on `while let Ok(event)` (`downloader/manager.rs:554`).
56. **FIX (suspected).** The qBittorrent mirror consumer reads all active tasks from the database for every torrent event and saves each match (`downloader/orchestrator.rs:2668-2699`, `:2761-2762`); the ticker saves every torrent task every 5 s (`:2888-2889`).

### 2.10 Where the pipeline branches on a provider by name

57. **FIX (certain), AUDIT R29.** Provider behaviour is chosen by string comparison instead of an interface:

| Place | Comparison |
|---|---|
| `downloader/orchestrator.rs:23-31`, `:980-998`, `:3882-3887` | `host == "qbittorrent"` (magnet building, identity, link reset) |
| `downloader/orchestrator.rs:40`, `:711` | `host == "qbittorrent"` → provider `torrent`; `provider_id == "fshare"` → Fshare item id parser |
| `downloader/orchestrator.rs:1804-1814` | `host == "qbittorrent"` or `download_source == "torrent"` means external torrent |
| `downloader/orchestrator.rs:1808-1810`, `:3312-3316` | `host` `sabnzbd` / `sabnzbd-fshare`; `sabnzbd-fshare` is resolved with the `fshare` handler |
| `downloader/orchestrator.rs:1841-1844` | `download_source == "torbox"` or `external_provider == "torbox"` means direct HTTP |
| `downloader/orchestrator.rs:3319-3323` | `execution_strategy == "torbox_http"`; the accompanying state check is always true because the state was set to `STARTING` at `:3279` |
| `db/sqlite.rs:852-853` | `torbox_http` tasks store the remote id in the `url` and `original_url` columns |
| `api/downloads.rs:930-937`, `:971-976` | strategy `torbox_http` when source or provider is `torbox`, else `local_qb` |
| `downloader/task.rs:462-486` | media type guessed from category substrings `movie`, `radarr`, `tv`, `sonarr` |
| `downloader/error_classifier.rs:189-210` | Fshare-specific 403 rule applied to all hosts |

58. **FIX (suspected).** The add endpoint sets `execution_strategy` and TorBox fields after `add_download_with_metadata` has already queued the task and woken the workers (`downloader/orchestrator.rs:1131-1132`; `api/downloads.rs:971-991`), so a worker can claim it before it is marked `torbox_http`, and the endpoint's later `update_task` can overwrite the worker's state.

### 2.11 Other

59. DROP `segments`, `segments_per_download` and the segment calculation (`downloader/task.rs:183-184`, `:358`; `downloader/config.rs:8-19`, `:115-153`; `api/settings.rs:864`, `:882-885`): the engine is single-stream and nothing reads them except a log line (`downloader/orchestrator.rs:4391-4393`).
60. DROP `restore_from_db` (`downloader/orchestrator.rs:4291-4333`): no caller; superseded by `load_pending_tasks`.
61. DROP the second acquisition model in `db/acquisition.rs` (tables `acquisition_plan`, `source_candidate`, `plan_selection`, `provider_transfer`, `artifact_lease` and others): its migration runs at start (`db/sqlite.rs:453`, `db/acquisition.rs:105-121`) but none of its functions is called outside that file. It is unfinished work; the new schema replaces it.
62. When a task with TMDB metadata is added, `media_items` and `media_episodes` rows are upserted (`downloader/orchestrator.rs:1048-1113`) and Sonarr/Radarr artifact management runs once per batch per process lifetime, tracked in an in-memory set (`:1150-1313`, `:453-455`). Described further in `placement-import.md`. KEEP the behaviour; the "once per process" memory is an implementation detail.
63. A filename that is empty, `unknown`, the item id or the URL tail is replaced at `STARTING` with the host's file name, and the destination rebuilt (`downloader/orchestrator.rs:1371-1386`, `:3381-3416`). If the TV title is missing at add time, it is fetched from TMDB during the add (`:884-909`), although the comment at `:843-845` says adding must not call external services. KEEP enrichment at `Resolving`.

## 3. Edge cases and error handling

64. No host handler for the task's host: the original URL is downloaded as is (`downloader/orchestrator.rs:3500-3507`). KEEP only for plain HTTP links; open question Q5.
65. TorBox without a database or without a remote id fails with a message (`downloader/orchestrator.rs:3325-3350`, `:3447-3472`). KEEP.
66. Cancel token fired while the state is not `PAUSED` ends `FAILED` "Download cancelled" (`downloader/orchestrator.rs:3826-3852`); there is no `CANCELLED` (table in 2.1). FIX (certain) when Cancelled exists.
67. `pause_all` updates the database first, then the in-memory tasks, and pauses torrents in qBittorrent; tasks not in memory are added as `PAUSED` (`downloader/orchestrator.rs:2365-2428`). `resume_all` resumes torrents with an external id in qBittorrent as `DOWNLOADING` and queues the rest, without resetting `retry_count` (`:2432-2497`), unlike single resume (`api/downloads.rs:1139`). FIX (certain), minor.
68. Import polling after restart for a task without a Sonarr/Radarr id stays `IMPORTING` with "missing Arr … id" and is never polled again (`downloader/orchestrator.rs:4165-4181`). FIX (suspected).
69. Engine `.expect` calls in production paths: HTTP client build (`downloader/engine_simple.rs:35`), qBittorrent decision and add (`downloader/orchestrator.rs:3031`, `:3091`). FIX (certain) under the new no-panic rule.
70. Delete of a torrent task fails with `502` if qBittorrent removal fails, and the task is kept (`api/downloads.rs:1019-1033`). KEEP.

## 4. External contracts

- **Download servers (engine).** `GET <direct url>`, optional `Range: bytes=<n>-`, fixed browser user agent; accepts `200`, `206`, `416`; anything else is an error (rules 19-25). No authentication header is added by the engine; host-specific authentication lives in the resolved URL or the host handler (`fshare.md`).
- **Host handlers.** `HostHandler::get_file_info` and `resolve_download_url` (`hosts/base.rs`), called at `downloader/orchestrator.rs:3383`, `:3418`. Shapes and errors are in `fshare.md`.
- **TorBox.** `sources::torbox::resume_link_from_db` with a 300 s budget (`downloader/orchestrator.rs:3351-3356`) and `refresh_link_from_db` (`:3473`). See `torrent-debrid.md`.
- **qBittorrent.** Add with a 30 s budget; confirmation by polling `get_torrent` every 2 s for at most 60 s, each call bounded to 10 s (`downloader/orchestrator.rs:297-333`, `:3086`, `:3101-3106`); a mismatched hash fails the task. See `torrent-debrid.md`.
- **Sonarr/Radarr.** Import confirmation with a 600 s budget per task (`downloader/orchestrator.rs:3647`, `:4184`). See `placement-import.md`.
- **TMDB.** Title lookup during add with the stored TMDB key (`downloader/orchestrator.rs:892-900`).
- **Rate limits.** None enforced by the pipeline itself; 429 is retried after 30 s (rule 27).

## 5. Data

- **Table `downloads`**: one row per task; columns listed in the upsert at `db/sqlite.rs:816-823`, plus `media_leaf_key`, `is_current`, `superseded_by` for the one-current-task rule (`db/sqlite.rs:963-973`). Written by `save_task` and `save_task_replacing_current`; read by `get_tasks_by_states_async`, `find_task_by_provider_item_async`, `find_task_by_external_async`, `get_task_by_id`, `get_status_counts`.
- **Activity events**: `record_activity_event` for queued, completed and failed (`downloader/orchestrator.rs:1328-1343`).
- **`media_items`, `media_episodes`**: upserted at add (rule 62).
- **qBittorrent instance table**: health read per task by the watchers (`downloader/orchestrator.rs:2688-2693`, `:2814-2819`).
- **Unused tables** created by `db/acquisition.rs` (rule 61).
- **Settings and environment**: `downloads.directory`, `downloads.max_concurrent`, `downloads.segments_per_download` (`config.rs:72-73`, `:105-107`; saved by `api/settings.rs:863-895`); `FLASHARR_SYMLINK_REAL_BASE` (`downloader/config.rs:66-68`); `FLASHARR_APPDATA_DIR` for the rescue and remap paths (`downloader/engine_simple.rs:97`, `:162`). Secret used: the TMDB API key, read with `metadata_settings::runtime_key(db, "tmdb")` (`downloader/orchestrator.rs:896`), stored in the settings table (see `settings-auth.md` for how).
- **Tests**: `orchestrator.rs` 18 (all on qBittorrent adoption, confirmation and import ordering, `:5051-5480`), `error_classifier.rs` 6, `task.rs` 4 (wire format), `progress.rs` 4, `config.rs` 4 (deprecated segments), `state_machine.rs` 3, `manager.rs` 2 (claiming), `events.rs` 1; none for `engine_simple.rs` or `duplicate_detector.rs`. Three test modules are commented out and their files are absent: `import_lifecycle_tests`, `orchestrator_error_tests`, `restart_recovery_tests` (`downloader/mod.rs:11`, `:14`, `:17`).

## 6. Open questions

Nobody is waiting to answer these; each has the answer I would choose.

- **Q1. Which tests to port.** Port the 6 classifier tests and the 18 qBittorrent lifecycle tests as behaviour tests; write new ones for pause/resume, link refresh, restart from each state and the engine (none exist). Reason: the bugs in rules 14, 15, 38 and 39 sit exactly where tests are missing.
- **Q2. Reject grabs already in the library (rule 46)?** Yes for the Flasharr UI path, as a warning the user can override; never for the Sonarr/Radarr path, where the *arr decides upgrades. Reason: the check exists but was never wired, and the automatic path must stay arr-driven (REFACTOR_PLAN §1).
- **Q3. Queue order (rule 12).** Keep "smallest remaining first" but add an age bonus so a large file cannot wait forever. Reason: legacy never sets priority, so size alone decides.
- **Q4. Refresh links before they expire (rule 35)?** No; refresh on the first 401/403/404/410 and resume with `Range`. Reason: the 6 h figure is an assumption in code comments (`downloader/error_classifier.rs:189-190`), not a documented contract, and reactive refresh works once rule 15 is fixed.
- **Q5. Unknown hosts (rule 64).** Allow only through a "direct link" resolver that applies the network guard. Reason: today any URL is fetched as is.
- **Q6. Is `COMPLETED` with a placement error a success (rule 33)?** No; it should be `Failed` at the placement step, retryable on its own. Reason: the user sees "completed" for files Sonarr never imported.
