# Spec: torrent sources, TorBox (debrid) and qBittorrent

Behaviour of the legacy code on branch `recovery/2026-09-02`, written in task M0-9 on 2026-11-11.
Citations are `path:line` relative to `backend-legacy/src`; `fe:` paths are relative to `frontend/src`.
Tags: `KEEP` (default), `FIX` (with `certain` or `suspected`), `DROP` (with reason).

## 1. Purpose

Torrent releases come from Prowlarr (and Stremio add-ons, covered in `stremio.md`). Before a grab, the TorBox debrid
service is asked whether a release is cached; a cached release is fetched over HTTP by the internal engine, anything
else is handed to a qBittorrent instance, which Flasharr mirrors by polling and shows live in the UI.

## 2. Rules

### 2.1 Prowlarr and torrent sources

| # | Rule | Source | Tag |
|---|---|---|---|
| P1 | Prowlarr base URL defaults to `http://localhost:9696`; the API key must pass `validate_api_key`; `prowlarr_limit` caps the request limit; `prowlarr_categories` is passed through | `api/search.rs:1966-1999` | KEEP (no LAN default for public release) |
| P2 | Three search shapes: aggregate `GET /api/v1/search?query&type=search&limit[&categories]`; native `GET /api/v1/search` with `type`, `tmdbId`, `imdbId`, `tvdbId`, `season`, `episode`; per-indexer Newznab `GET /api/v1/indexer/{id}/newznab?t&q&limit&tmdbid&imdbid&tvdbid&season&ep&cat` | `api/search.rs:2020-2095`, `api/search.rs:1457-1497` | KEEP |
| P3 | Indexer list `GET /api/v1/indexer`, keeping only `enable == true` and `protocol == torrent` | `api/search.rs:2001-2018` | KEEP |
| P4 | The API key is sent as header `X-Api-Key`, never in the search URL | `api/search.rs:2128-2141` | KEEP |
| P5 | Response bodies are capped at 4 MiB and must be UTF-8 | `api/search.rs:2097-2126` | KEEP |
| P6 | A body that is not JSON is parsed as Torznab XML (`enclosure url` or `link`, `torznab:attr` size/seeders) | `api/search.rs:2143-2160`, `api/search.rs:2350` | KEEP |
| P7 | JSON item → candidate: url = `magnetUrl` ∨ `downloadUrl`/`link` ∨ `guid` if it looks like a direct torrent link; items without a url are discarded and counted; info hash from `infoHash`/`infohash`/`info_hash`/`torrentInfoHash`/`hash`, else extracted from magnet, download url, guid | `api/search.rs:2217-2252` | KEEP |
| P8 | Every non-empty result url is replaced by an opaque `download_ref` (random UUID); the raw url (which can contain the Prowlarr API key) is kept server-side in `torrent_download_refs` | `api/search.rs:2165-2178` | KEEP (this is the "opaque reference" rule ARCHITECTURE section 6 asks for) |
| P9 | `torrent_download_refs`: capacity 50,000, TTL 30 min | `main.rs:19`, `main.rs:423-426` | KEEP |
| P10 | A reference can arrive as `download_ref` or as url `prowlarr-ref://<id>`; an expired reference falls back to a magnet built from the info hash | `sources/torrent.rs:110-121`, `sources/torrent.rs:146-162` | KEEP |
| P11 | `prepare_prowlarr_fetch`: a relative url is joined to the Prowlarr base; for a url on the Prowlarr origin the key is appended as query `apikey=` (header `X-Api-Key` only if the url cannot be parsed) | `sources/torrent.rs:64-104` | KEEP for fetching; see FIX P17 for where the keyed url ends up |
| P12 | A torrent counts as an "upload-style" url (needs fetching) if not a magnet and it contains `apikey=`, `/download?`, `download.php?id=` or `.torrent` | `sources/torrent.rs:22-29` | KEEP |
| P13 | Grab of a torrent (`materialize`): hash = supplied valid 40-hex hash ∨ btih in the url ∨ hash derived by downloading the `.torrent`; the queue url is a magnet built from the hash when known, else the raw url | `sources/torrent.rs:627-673` | KEEP |
| P14 | Search-time enrichment downloads `.torrent` files through references to derive missing hashes and inspect file lists (season-pack evidence); derived hashes are cached 24 h (2,000 entries) | `sources/torrent.rs:583-613`, `api/search.rs:532-560`, `main.rs:427-430` | KEEP (details in `search.md`) |
| P15 | `.torrent` parsing is bounded: 10 MiB input, depth 128, 10,000 files, 100,000 nodes; unsafe path components rejected | `torrent/metainfo.rs:1-4`, `torrent/metainfo.rs:145-249` | KEEP |
| P16 | Info hash helpers accept hex and base32 btih and hash the exact `info` dict slice | `torrent/info_hash.rs:12-58` | KEEP |
| P17 | If the hash cannot be derived and the url is not a magnet, the queue url is the keyed Prowlarr url, which is stored on the task and handed to qBittorrent | `sources/torrent.rs:646-657`, `sources/torrent.rs:155-160` | FIX suspected: the Prowlarr key is persisted in `downloads.url`; the UI redacts it (`api/downloads.rs:28-50`) but the DB and qBittorrent hold it |

**SSRF guard for fetching `.torrent` urls** (to be ported to `providers/src/common/net_guard.rs`):

| # | Rule | Source | Tag |
|---|---|---|---|
| S1 | Only `http`/`https`; host required; DNS resolved first and every address checked; the connection is pinned to the checked addresses (`resolve_to_addrs`) | `sources/torrent.rs:375-412`, `sources/torrent.rs:313-326` | KEEP |
| S2 | Blocked: private, loopback, link-local, multicast, unspecified, broadcast, `0/8`, `100.64/10`; IPv6 loopback, multicast, unspecified, `fc00::/7`, `fe80::/10`, IPv4-mapped | `sources/torrent.rs:168-193` | KEEP; FIX suspected: `198.18.0.0/15`, `240.0.0.0/4` and IPv6 prefixes that embed IPv4 (`64:ff9b::/96`, `2002::/16`) are not checked |
| S3 | Exception: the first request may go to a private address only if it is on the configured Prowlarr origin | `sources/torrent.rs:85-87`, `sources/torrent.rs:106-108`, `sources/torrent.rs:392-402` | KEEP |
| S4 | Redirects followed manually, at most 4; target must be http(s), no userinfo; a magnet redirect target yields the hash directly | `sources/torrent.rs:422-462`, `sources/torrent.rs:549-551`, `sources/torrent.rs:202-224` | KEEP |
| S5 | Same-origin hops keep credentials and DNS pin; cross-origin hops only when allowed, only https, `apikey` stripped from the query, re-resolved and re-checked | `sources/torrent.rs:225-250`, `sources/torrent.rs:284-311` | KEEP |
| S6 | Body ≤ 10 MiB (checked on `Content-Length` and while streaming); content type, if present, must be `application/x-bittorrent` or `application/octet-stream`; whole fetch ≤ 15 s | `sources/torrent.rs:164-166`, `sources/torrent.rs:328-345`, `sources/torrent.rs:469-484` | KEEP |
| S7 | Transport errors are formatted with the reqwest error, whose text includes the request url (reqwest 0.11.27 `src/error.rs:206`), and that url can carry `apikey=` after a same-origin hop | `sources/torrent.rs:436-438` | FIX suspected: key can reach the error returned to the browser |

### 2.2 TorBox and debrid

| # | Rule | Source | Tag |
|---|---|---|---|
| T1 | Settings: `torbox_enabled` (default false), `torbox_api_key`, `torbox_cache_timeout_secs` (default 3, clamped 1-10), `torbox_show_cached_as_source` (default true) | `api/settings.rs:1610-1654` | KEEP |
| T2 | The API base is fixed to `https://api.torbox.app/v1/api`; the stored `torbox_base_url` is ignored by the client and normalised away | `torbox/client.rs:9`, `torbox/client.rs:97-103`, `api/settings.rs:1674-1684` | DROP the setting (it has no effect) |
| T3 | Auth: `Authorization: Bearer <key>` on every call except `requestdl`, which takes the key as query `token` | `torbox/client.rs:135-139`, `torbox/client.rs:374-384` | KEEP the API contract; see FIX T20 |
| T4 | Cache check: `POST /torrents/checkcached` JSON `{"hashes": [...]}` with hashes trimmed, lower-cased, deduplicated; no batch limit | `torbox/client.rs:126-154`, `torbox/client.rs:418-425` | KEEP; FIX suspected: unbounded batch (see Open question 2) |
| T5 | Cache response `data` may be an object keyed by hash (value `true`, `false` or an object) or an array of objects; `true` becomes a hit with no size and no files | `torbox/client.rs:467-506` | KEEP |
| T6 | A hit is "usable" if it has a size or a file with a size; otherwise `GET /torrents/torrentinfo?hash&timeout=30&use_cache_lookup=true` is called (concurrency 4, each limited to `cache_timeout_secs`) | `sources/torbox.rs:8`, `sources/torbox.rs:78-121`, `sources/torbox.rs:264-266`, `torbox/client.rs:156-181` | KEEP |
| T7 | Search-time lookup runs only when TorBox is enabled and `show_cached_as_source`; results cached in memory 30 s (hits and misses; incomplete entries not cached) | `sources/torbox.rs:179-253`, `main.rs:431-434` | KEEP |
| T8 | Lookup outcome is "complete" or "degraded" (`Partial` = timed out, `Unavailable` = failed or bad key); a degraded lookup still returns the hits it has | `sources/torbox.rs:11-47`, `sources/torbox.rs:123-177` | KEEP (maps to `cache_updated` per group in ARCHITECTURE section 6) |
| T9 | A cached search row becomes source `debrid`, provider `torbox`, keeps the original provider and indexer as `origin_*`, and takes name/size from the TorBox file when one is resolved | `sources/search.rs:34-40`, `sources/search.rs:70-118`, `sources/torbox.rs:268-284` | KEEP |
| T10 | Grab with strategy `torbox_http` (or source/provider `torbox`) goes to `sources::torbox::materialize`, synchronously inside `POST /api/downloads` | `sources/mod.rs:24-27`, `api/downloads.rs:915-944` | FIX suspected: a multi-second remote workflow runs inside the HTTP request; ARCHITECTURE section 7 moves it into the acquisition steps |
| T11 | materialize: hash required → cache check again (≤ `cache_timeout_secs`) → miss is an error → `POST /torrents/createtorrent` multipart `magnet` (`magnet:?xt=urn:btih:<hash>&dn=flasharr`) → `torrent_id` read as a float → poll `GET /torrents/mylist?id&files=true` every 1 s | `sources/torbox.rs:318-370`, `torbox/client.rs:250-300`, `torbox/client.rs:183-217` | KEEP the sequence |
| T12 | Ready = state `cached`, or `completed` with `download_finished`; and `download_present`; and a non-empty manifest whose files all have a size and a name. Terminal states: `error`, `reported missing`, `incomplete`, `expired` | `torbox/client.rs:64-82` | KEEP |
| T13 | Readiness deadline = `cache_timeout_secs` (default 3 s) | `sources/torbox.rs:361-370` | FIX suspected: the cache-check timeout is reused as the readiness deadline; a cached torrent that takes longer than 1-10 s to show a complete manifest fails the grab. Likely contributor to "TorBox path broken" |
| T14 | File selection (`select_files`): `file_idx` is an index into TorBox's manifest; its id must be unique; if `source_filename` is given it must equal the path or its basename. Else exact path match on `source_filename`. Else every `selected_episodes` entry must match exactly one file by `SxxEyy` or `NxEE` with word boundaries. Zero-size picks fail. Errors: `InvalidInput`, `Missing`, `Ambiguous`, `ZeroSize` | `debrid/selection.rs:55-177` | KEEP the rules; see FIX T15, T16 |
| T15 | The frontend sends `source_filename = behaviorHints.filename ?? name`; for a Prowlarr row that is the release title, and the row keeps it unless a TorBox file was resolved for it | `fe:lib/components/smart-search/resultUtils.ts:404`, `api/search.rs:2283`, `sources/torbox.rs:268-284` | FIX suspected: a release title (usually without extension or folder) rarely equals a manifest path, so selection returns `Missing` and the grab fails |
| T16 | `file_idx` from a Stremio stream is the torrent's file order, but it is applied to TorBox's manifest order | `debrid/selection.rs:61-64` | FIX suspected: if the orders differ, the filename check fails the grab or the wrong file is picked |
| T17 | More than one selected file is refused: "TorBox multi-file acquisition is not representable" | `sources/torbox.rs:399-404` | FIX certain: season packs with several episodes cannot go through TorBox |
| T18 | The task stores `external_id = torbox:<torrent_id>:<file_id>`, `execution_strategy = torbox_http`, `torbox_remote_state`, selected file ids and artifacts; host `torbox` | `sources/torbox.rs:418-431`, `api/downloads.rs:970-984` | KEEP the information, not the string format |
| T19 | The download link from materialize is not used: at dispatch a fresh link is requested (`requestdl`), assumed valid 6 h, and the engine downloads it | `downloader/orchestrator.rs:3446-3495`, `downloader/orchestrator.rs:3319-3370` | KEEP fresh link per attempt; the 6 h validity is an assumption in code, not from TorBox |
| T20 | `requestdl` puts the key in the url; on a transport error reqwest's message includes the url (reqwest 0.11.27 `src/error.rs:206`), and that message is returned to the browser (`TorBox link failed: …`) or stored as the task error | `torbox/client.rs:336-368`, `sources/torbox.rs:408-415`, `downloader/orchestrator.rs:3486-3489` | FIX certain: API key leak on network failure |
| T21 | `GET /api/downloads/:id` requests a new TorBox link on every call | `api/downloads.rs:766-770` | FIX certain: remote side effect on a read |
| T22 | Remote cleanup exists (`POST /torrents/controltorrent` `{"torrent_id","operation":"delete"}`) but `cleanup` and `cleanup_from_db` have no callers; deleting a TorBox task skips remote work; a materialize failure after `createtorrent` leaves the remote item | `torbox/client.rs:302-330`, `sources/torbox.rs:442-448`, `sources/torbox.rs:493-497`, `api/downloads.rs:1018-1034` | FIX certain: TorBox items accumulate |
| T23 | Renewal and restart build their own client with `reqwest::Client::new()` (no timeout) from DB settings | `sources/torbox.rs:450-491` | FIX suspected: calls can hang |
| T24 | Auth errors (401/403) → "TorBox authentication failed"; 429 → "rate limited; retry after <Retry-After>" (GET calls only); non-success → HTTP status; `success:false` → `detail`, with `error` code kept for `mylist` | `torbox/client.rs:219-244`, `torbox/client.rs:448-465` | KEEP; map to `Auth`, `RateLimited`, `Unavailable` classes |
| T25 | Profile for settings display: `GET /user/me?settings=false`, keeping only email, plan, subscription and expiry | `torbox/client.rs:52-61`, `torbox/client.rs:114-124` | KEEP |
| T26 | `largest_media_file` (11 video extensions, else largest file) is display-only; acquisition needs exact selection | `torbox/client.rs:389-416`, `sources/torbox.rs:281-283` | KEEP |

### 2.3 Fallback between TorBox and qBittorrent

| # | Rule | Source | Tag |
|---|---|---|---|
| F1 | There is no automatic fallback. A TorBox failure returns HTTP 409 `{"error":"torbox_resolution_failed","message","fallback":{"kind":"choose_qbittorrent","label":"Download with qBittorrent instead","info_hash"}}` | `sources/model.rs:155-189` | FIX: the survey asks for automatic fallback (REFACTOR_PLAN section 1); ARCHITECTURE section 7 plans it |
| F2 | Only `TorboxAddDownloadModal` reads the fallback and re-posts with `source: torrent`, `provider: qbittorrent`, the hash and the selected instance | `fe:lib/components/torbox/TorboxAddDownloadModal.svelte:68-72`, `fe:lib/components/torbox/TorboxAddDownloadModal.svelte:88-105` | KEEP the user choice |
| F3 | Smart Search and Smart Grab send `strategy: torbox_http` for cached rows but go through the downloads store, which shows `data.error` as a toast and drops `fallback` | `fe:lib/components/smart-search/resultUtils.ts:390-410`, `fe:lib/components/smart-grab/smartGrabUtils.ts:541`, `fe:lib/stores/downloads.svelte.ts:833` | FIX certain: from the main search screens a TorBox failure is a dead end ("torbox_resolution_failed" toast, no qBittorrent option) |
| F4 | Default strategy when the request omits it: `torbox_http` if source or provider is `torbox`, else `local_qb` | `api/downloads.rs:930-937` | KEEP the intent |
| F5 | Source/provider must agree, except source `torrent` with provider `stremio` or `prowlarr`; `debrid` is not a known source | `sources/model.rs:58-101` | FIX suspected: a `debrid` row grabbed with `local_qb` (`fe:lib/components/smart-search/resultUtils.ts:396-408`) is rejected with "source and provider must agree"; today unreachable because rows become `debrid` only when cached (`fe:lib/components/smart-search/resultUtils.ts:148`) |
| F6 | `ExecutionStrategy::for_availability` maps cached → TorBox, partially cached/not cached/unknown → qBittorrent | `sources/model.rs:19-37` | KEEP the mapping; DROP the functions (no callers) |
| F7 | Restart decisions: QUEUED/PAUSED preserved; COMPLETED/FAILED terminal; IMPORTING resumes import confirmation; STARTING/DOWNLOADING with `torbox_http`: remote id required, remote `ready`/`completed` → refresh link, `queued`/`cached`/`downloading`/`processing`/none → poll existing; other remote states and strategies are errors (task FAILED); `local_qb` or none → reset to QUEUED unless it is an external torrent | `debrid/restart.rs:24-55`, `downloader/orchestrator.rs:2183-2219` | KEEP (port as a pure function, M4-6) |
| F8 | Restored TorBox tasks stay in STARTING/DOWNLOADING, but workers claim only QUEUED and due WAITING tasks | `downloader/orchestrator.rs:2193-2198`, `downloader/manager.rs:309-321` | FIX suspected: the resume branch at `downloader/orchestrator.rs:3319` may never run for a restored task, leaving it stuck; `acquisition.md` should confirm |

### 2.4 qBittorrent

| # | Rule | Source | Tag |
|---|---|---|---|
| Q1 | Instances live in `qbit_instances` (url, username, password, enabled, default category, save path, poll interval default 2, last rid, sync health `healthy`/`stale`/`disconnected`, versions, last error) | `db/sqlite.rs:587-606` | KEEP the model (decision D1: many instances) |
| Q2 | A second configuration exists in settings (`qbittorrent_enabled`, `_url` default `http://localhost:8080`, `_username` default `admin`, `_password`, `_category`, `_save_path`, `_poll_interval_secs` default 5); it is copied once into instance `default` and remains a fallback client | `main.rs:331-360`, `db/sqlite.rs:699-712`, `downloader/orchestrator.rs:1867-1872` | FIX certain: two sources of truth; later edits to one do not reach the other |
| Q3 | Passwords are stored in plaintext (`qbit_instances.password`, setting `qbittorrent_password`) | `db/sqlite.rs:592`, `main.rs:349-353` | FIX certain (AUDIT R7) |
| Q4 | Client: 15 s timeout per request; base url must start with `http://` or `https://` | `torrent/qbittorrent.rs:291-300`, `torrent/qbittorrent.rs:931-939` | KEEP |
| Q5 | Login: `POST /api/v2/auth/login` form `username`,`password`; success is 204, or 200 with body `Ok.`; the cookie `SID` or `QBT_SID*` is kept; body containing "banned" → IP banned error | `torrent/qbittorrent.rs:910-929`, `torrent/qbittorrent.rs:1024-1057` | KEEP |
| Q6 | One cached cookie per client behind a mutex, so concurrent requests share one login; on 401/403 the cookie is cleared (only if unchanged) and the request retried once; a file upload is not retried | `torrent/qbittorrent.rs:874-908`, `torrent/qbittorrent.rs:510-516` | KEEP |
| Q7 | Pause tries `torrents/pause` then `torrents/stop` on HTTP 404; resume tries `resume` then `start` | `torrent/qbittorrent.rs:553-571` | KEEP (supports both Web API generations) |
| Q8 | Add by url or magnet: form `urls` plus `category` and `savepath` (request values, else the instance defaults), `tags`, and booleans; qBittorrent fetches the url itself. The returned hash is only the btih of the input | `torrent/qbittorrent.rs:420-454`, `torrent/qbittorrent.rs:523-544`, `torrent/qbittorrent.rs:1075-1081` | KEEP add; FIX see Q10 |
| Q9 | Add by file: multipart `torrents` (≤ 10 MiB, must parse, name sanitised), hash computed from the file | `torrent/qbittorrent.rs:198-242`, `torrent/qbittorrent.rs:435-521` | KEEP |
| Q10 | The pipeline adds with `client.add_torrent(input)` (no tag) where input is a magnet when a hash is known, else the raw url; with no hash, qBittorrent accepts the torrent and the task then FAILS ("did not return a resolvable hash") | `downloader/orchestrator.rs:23-32`, `downloader/orchestrator.rs:3085-3091`, `downloader/orchestrator.rs:3152-3163` | FIX certain: orphan torrent in qBittorrent. Also: Flasharr's items are not tagged, only categorised by the instance default |
| Q11 | After add: confirm by `torrents/info?hashes=` within 60 s (10 s per call, 2 s between); add itself limited to 30 s | `downloader/orchestrator.rs:297-344`, `downloader/orchestrator.rs:3098-3105` | KEEP |
| Q12 | Before adding, an existing torrent with the task's hash is adopted instead of added again; a restored task whose torrent is absent waits instead of re-adding | `downloader/orchestrator.rs:2939-3070` | KEEP (restart without duplicates) |
| Q13 | `torrents/info` returns an empty list on HTTP error or unparsable JSON | `torrent/qbittorrent.rs:822-852` | FIX certain: an error looks like "torrent absent" to `get_torrent` callers |
| Q14 | Sync: one background loop ticks every 1 s and polls each enabled instance whose interval (min 2 s) is due, one after another; `sync/maindata?rid=<last_rid>`, 3 attempts (250 ms, 500 ms back-off); at process start a full sync from `rid=0` with a 15 s limit per instance | `torrent/instance_manager.rs:142-194`, `torrent/instance_manager.rs:196-236`, `torrent/instance_manager.rs:10-12` | KEEP rid handling; FIX suspected: one slow instance delays all others |
| Q15 | Every poll also calls `app/version`, `app/webapiVersion` and `transfer/info`, and writes the delta to `qbit_torrents` (`apply_qbit_sync`) | `torrent/instance_manager.rs:238-278`, `db/sqlite.rs:2560` | FIX suspected: three extra requests and a DB write per poll; versions change rarely |
| Q16 | Sync failure marks the instance `stale` with an error kind; the event sent out is a generic "qBittorrent sync failed" | `torrent/instance_manager.rs:14-40`, `torrent/instance_manager.rs:223-235`, `torrent/instance_manager.rs:296-301` | KEEP (no secret in events) |
| Q17 | Events (broadcast, capacity 1000): `QBIT_TORRENT_UPSERT` per changed torrent, `QBIT_TORRENT_REMOVED`, `QBIT_TRANSFER_INFO`, `QBIT_ERROR`, `QBIT_HEARTBEAT` | `torrent/instance_manager.rs:51-96` | KEEP the content, not the transport |
| Q18 | The WebSocket forwards each qBittorrent event to each socket as its own message, for every torrent of the instance (not only Flasharr's), cloning all tasks per upsert; lagged events are skipped with no resync. Download progress, by contrast, is batched every 500 ms | `websocket/mod.rs:224`, `websocket/mod.rs:354-386`, `websocket/mod.rs:261` | FIX suspected: explains updates that feel "spamming" (bursts per poll) and "not realtime" (dropped events never repaired) |
| Q19 | The mirror consumer, for every upsert event, loads all active tasks from the DB and updates the matching one; state mapping by `classify_qbit`; completion starts placement and import | `downloader/orchestrator.rs:2597-2790` | KEEP behaviour; FIX suspected: one DB query per torrent event |
| Q20 | `torrents_removed` fails every active task (including IMPORTING) of that hash: "Torrent was removed from qBittorrent" | `downloader/orchestrator.rs:2622-2656` | FIX suspected: removal after completion (for example by the library manager or a ratio rule) during import fails a good download |
| Q21 | State mapping (`classify_qbit`): unhealthy sync → STARTING/STALE; `error`,`missingFiles` → FAILED; `pausedDL`,`stoppedDL` → PAUSED; complete and `completed`,`uploading`,`stalledUP`,`pausedUP`,`stoppedUP`,`forcedUP` → COMPLETED (SEEDING if uploading); `downloading`/`forcedDL` with evidence of transfer → DOWNLOADING; `metaDL`,`checkingDL`,`checkingResumeData`,`allocating`,`moving` → STARTING; `queuedDL`,`stalledDL`, idle `downloading` → QUEUED; anything else → STARTING/UNKNOWN | `torrent/state.rs:21-86` | KEEP; FIX suspected: complete torrents in `queuedUP` or `checkingUP` (both listed in the qBittorrent WebUI API 4.1 wiki) fall to STARTING/UNKNOWN, so completion may not be detected |
| Q22 | Other client calls used by the torrents page: categories, tags, preferences get/set, `torrents/properties` style detail by hash, delete (with files flag), recheck, reannounce, setCategory, setTags/addTags/removeTags, filePrio (0,1,6,7), limits, share limits (−1 or ≥0), queue priority, rename torrent/file/folder, setLocation, addPeers, banPeers, createTorrent | `torrent/qbittorrent.rs:372-418`, `torrent/qbittorrent.rs:573-751`, `torrent/qbittorrent.rs:941-972`, `torrent/qbittorrent.rs:1092-1170` | KEEP for M6 |
| Q23 | qBittorrent routes for the UI are in `api/qbittorrent.rs` (38 routes; mapped in `api-frontend-map.md`) | `api/qbittorrent.rs:808`, `api/qbittorrent.rs:886`, `api/qbittorrent.rs:1231` | — |

### 2.5 Duplicated and dead code

| Area | Finding | Source | Tag |
|---|---|---|---|
| `debrid/mod.rs` | `AvailabilityService` (batching, per-status TTL, retries, circuit breaker), `CachePolicy` and `AvailabilityProvider` have no callers; `debrid/torbox.rs` is compiled only outside tests and has no callers. The live cache path is `sources/torbox.rs` with no breaker or retry | `debrid/mod.rs:76-245`, `debrid/mod.rs:4-5`, `debrid/torbox.rs:6-45` | DROP the code; KEEP the design (batching, TTL per status, breaker) for M4-1 |
| `debrid/mod.rs` vs `sources/torbox.rs` | Two hash normalisers and two cache layers for the same lookup | `debrid/mod.rs:247-258`, `sources/torbox.rs:191-195`, `torbox/client.rs:418-425` | DROP duplicates |
| `torbox/` vs `sources/torbox.rs` | Not duplicates: `torbox/client.rs` is the HTTP client, `sources/torbox.rs` the workflow on top | — | KEEP split (client vs resolver) |
| `torrent/normalize.rs` | Whole module unused (re-exports marked `#[allow(unused_imports)]`); an older copy of `sources/torrent.rs` plus its own TorBox resolver with a "fallback for upstream errors" rule | `torrent/mod.rs:6-11`, `torrent/normalize.rs:222-295` | DROP |
| `torrent/qbittorrent.rs` | `find_hash_by_source`, `find_new_hash`, `list_hashes`, `fetch_torrent_bytes` unused; `should_upload_torrent` used only by tests and duplicates `is_upload_torrent_url`; a second, unvalidated `extract_btih` | `torrent/qbittorrent.rs:456-483`, `torrent/qbittorrent.rs:789-816`, `torrent/qbittorrent.rs:1075-1090` | DROP |
| `sources/model.rs` | `for_availability` and `for_debrid_availability` unused; two `Availability` enums | `sources/model.rs:4-37`, `debrid/mod.rs:12-18` | DROP |

### 2.6 Path from "grab a torrent result" to "file downloaded"

1. Search marks rows cached (T7-T9). Frontend chooses strategy from `availability` (F3).
2. `POST /api/downloads` → `materialize_download` (`sources/mod.rs:14-43`).
3. Cached: T11 → T13 (3 s readiness) → T14/T15/T16 selection → T17 single file → T20 link. Any failure: 409 (F1), shown as a plain error toast in Smart Search (F3), remote item left behind (T22).
4. Not cached: P13 hash/magnet → task QUEUED → worker adds (Q10, Q11) → mirror (Q14-Q19) → completion → placement and import (`placement-import.md`).
5. The API saves its copy of the new task after the orchestrator already queued it, overwriting any state a worker set meanwhile (`api/downloads.rs:970-993`). FIX suspected: race, to confirm in `acquisition.md`.

## 3. Edge cases and error handling

| # | Case | Behaviour | Source | Tag |
|---|---|---|---|---|
| E1 | Reference expired, hash known | magnet from hash | `sources/torrent.rs:146-162` | KEEP |
| E2 | Reference expired, no hash | 400 "url, download_ref, or info_hash is required" | `sources/torrent.rs:161` | KEEP |
| E3 | Supplied hash invalid | ignored, derivation runs | `sources/torrent.rs:123-128` | KEEP |
| E4 | Stremio as a download source | 400 "stremio is discovery state, not a download source" | `sources/mod.rs:38-41` | KEEP |
| E5 | TorBox disabled or bad key at grab | 409 with fallback | `sources/torbox.rs:329-332` | KEEP (becomes `Unavailable` → next plan step) |
| E6 | TorBox cache check times out at search | rows not marked cached; source state "partial" | `sources/torbox.rs:168-171`, `api/smart_search/orchestrator.rs:551-570` | KEEP |
| E7 | TorBox `createtorrent` without `torrent_id` (for example a queued, uncached add) | error, 409 | `torbox/client.rs:290-299` | KEEP |
| E8 | TorBox terminal remote state while polling | error naming the state | `torbox/client.rs:204-207` | KEEP |
| E9 | qBittorrent instance chosen in the request is disabled or missing | 400 "Selected qBittorrent instance is unavailable" | `api/downloads.rs:897-911` | KEEP |
| E10 | qBittorrent login with no SID cookie | error "login returned no SID cookie" | `torrent/qbittorrent.rs:1056` | KEEP |
| E11 | Broadcast channel lagged (orchestrator or WebSocket) | events skipped, no resync | `downloader/orchestrator.rs:2661`, `websocket/mod.rs:381-383` | FIX suspected (see Q18) |

## 4. External contracts

Only what the code sends and parses. Rate limits and quotas are not visible in the code except where noted.

**Prowlarr** (header `X-Api-Key`): `GET /api/v1/system/status` (settings test, `api/settings.rs:1321`); `GET /api/v1/indexer`; `GET /api/v1/search`; `GET /api/v1/indexer/{id}/newznab`; indexer download urls fetched as in S1-S6. Timeouts: shared client 15 s (`main.rs:403-411`), `.torrent` fetch 15 s.

**TorBox** (base `https://api.torbox.app/v1/api`, bearer key; envelope `{success, error, detail, data}`):

| Call | Sent | Parsed |
|---|---|---|
| `GET /user/me?settings=false` | — | `data.email, plan, is_subscribed, premium_expires_at` |
| `POST /torrents/checkcached` | JSON `{hashes}` | `data` as object or array of `{hash, name, size, files[{id,name,size,mimetype}]}` or booleans |
| `GET /torrents/torrentinfo?hash&timeout=30&use_cache_lookup=true` | — | same hit shape; hash injected if absent |
| `POST /torrents/createtorrent` | multipart `magnet` | `data.torrent_id` (number) |
| `GET /torrents/mylist?id&files=true` | — | `data` object or one-element array: `id, download_state, download_finished, download_present, files` |
| `GET /torrents/requestdl?token&torrent_id&file_id` | key in query; file ids start at 0 | `data` = url string |
| `POST /torrents/controltorrent` | JSON `{torrent_id, operation:"delete"}` | envelope |

Status handling: 401/403 auth, 429 with `Retry-After` (GET only), other non-2xx → error. Timeouts: shared client 15 s; DB-built clients none (T23).

**qBittorrent Web API v2** (cookie `SID`/`QBT_SID*`): `auth/login`; `app/version`, `app/webapiVersion`, `app/preferences`, `app/setPreferences`; `sync/maindata?rid`; `transfer/info`, `transfer/banPeers`; `torrents/info?hashes`, `add`, `pause|stop`, `resume|start`, `delete`, `recheck`, `reannounce`, `setCategory`, `setTags`, `addTags`, `removeTags`, `categories`, `tags`, `filePrio`, `setDownloadLimit`, `setUploadLimit`, `setShareLimits`, `topPrio|increasePrio|decreasePrio|bottomPrio`, `rename`, `renameFile`, `renameFolder`, `setLocation`, `addPeers`, `createTorrent`, plus per-hash detail paths through `torrent_value` (`torrent/qbittorrent.rs:395-418`). Timeout 15 s per request.

## 5. Data

| Store | Fields | Source |
|---|---|---|
| Settings | `prowlarr_enabled`, `prowlarr_url`, `prowlarr_api_key` (secret, plaintext), `prowlarr_limit`, `prowlarr_categories`; `torbox_enabled`, `torbox_api_key` (secret, plaintext), `torbox_base_url` (ignored), `torbox_cache_timeout_secs`, `torbox_show_cached_as_source`; `qbittorrent_*` (password secret, plaintext) | `api/settings.rs:1610-1672`, `api/settings.rs:1783-1786`, `main.rs:331-360` |
| `downloads` columns used | `url`, `original_url`, `host`, `download_source`, `external_provider`, `external_id`, `external_instance_id`, `info_hash`, `execution_strategy`, `torbox_remote_state`, `torbox_remote_completed_at`, `selected_remote_file_ids`, `selected_artifacts`, `selected_episodes`, `file_idx`, `source_filename` | `db/sqlite.rs:270-300`, `api/downloads.rs:970-984` |
| `qbit_instances`, `qbit_torrents` | instance config and sync state; mirror of every torrent | `db/sqlite.rs:587-640`, `db/sqlite.rs:2560` |
| In memory | `torrent_download_refs` (30 min), `torrent_info_hashes` (24 h), `torbox_cache_hits` (30 s) | `main.rs:423-434` |

Tests in this area: `sources/torrent.rs` 26, `sources/torbox.rs` 7, `torbox/client.rs` 20 (4 need fixture `tests/fixtures/torbox/phase9c_cached_file_zero.json`, missing, AUDIT R1), `debrid/selection.rs` 2, `torrent/qbittorrent.rs` 24, `torrent/normalize.rs` 8 (dead module), `torrent/evidence.rs` 6, `torrent/metainfo.rs` 7, `torrent/info_hash.rs` 5, `torrent/instance_manager.rs` 4, `torrent/state.rs` 2. `debrid/mod.rs`, `debrid/restart.rs`, `sources/model.rs` have none.

## 6. Open questions

Each with the answer I would choose.

1. **How long may TorBox take to make a cached torrent ready?** Not in the code. Answer: make the readiness wait its own setting (for example 60 s) and run it as an acquisition step, not inside the HTTP request.
2. **Does `checkcached` limit the number of hashes per call?** Not in the code. Answer: batch (the unused `CachePolicy.batch_size` suggests the authors expected a limit) and check the TorBox documentation in M4-1.
3. **Does TorBox's manifest order match the torrent's file order?** Not in the code. Answer: never select by index alone; select by path from the torrent's metainfo when available, else by episode pattern.
4. **Should Flasharr tag its torrents in qBittorrent?** Today it relies on the instance default category and stored hashes. Answer: yes, a tag plus a category, as M4-3 plans, so the torrent manager and Flasharr's own items can be told apart.
5. **Should removal of a completed torrent during import fail the acquisition?** Answer: no; once the payload is placed, removal in qBittorrent should only be recorded.
6. **Which `download_state` values can TorBox return?** The code knows `cached`, `completed`, `queued`, `downloading`, `processing`, `ready`, `error`, `reported missing`, `incomplete`, `expired`. Answer: treat unknown states as "not ready yet" until the deadline, not as a failure.
7. **Should the qBittorrent sync loop be one task per instance?** Answer: yes (M4-3), so a slow instance cannot delay others, with versions fetched on connect only.
