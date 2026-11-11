# Spec: Newznab and SABnzbd emulation (legacy behaviour)

Written in task M0-9 from the legacy code on branch `v2` (2026-11-11). Citations are `path:line` under `backend-legacy/src` unless marked otherwise. Nothing here was run against a real Sonarr or Radarr; the wire shapes are what the code emits.

## 1. Purpose

Flasharr presents itself to Sonarr and Radarr as a Newznab indexer (search returns RSS items whose download link is a fake NZB) and as a SABnzbd download client (the fake NZB is uploaded back, decoded, and turned into a download task).
The fake NZB is the only carrier between the two halves: it holds an Fshare file URL or a torrent info hash plus media ids.
Queue and history calls let Sonarr and Radarr follow the task and find the finished file.

## 2. Rules

### 2.1 Routes and authentication

| # | Rule | Source | Tag |
|---|---|---|---|
| E1 | The Newznab router has two GET routes: `/` (all `t=` functions) and `/download` (fake NZB). It is mounted twice: at `/newznab/api` and at `/api/indexer`. Only GET is routed. | `api/indexer.rs:21-25`, `main.rs:558-560` | KEEP |
| E2 | The SABnzbd router has GET and POST on `/` and `/api`, mounted at `/sabnzbd`, plus a fallback for any other path under `/sabnzbd` that dispatches by the `mode` query parameter as a GET would (so a multipart POST to an unknown sub-path is not treated as an upload). | `api/sabnzbd.rs:18-36`, `main.rs:545-551` | KEEP (paths); FIX `suspected` (fallback ignores POST bodies) |
| E3 | Both routers sit behind `indexer_auth_middleware`: the request passes if the `X-Api-Key` header, or else the `apikey` query parameter, equals the stored setting `indexer_api_key` (both non-empty); or if the request carries a valid browser session. Otherwise HTTP 401 with an empty body. | `api/auth.rs:277-298`, `api/auth.rs:247-254`, `main.rs:561-564` | KEEP |
| E4 | One key serves both protocols: the indexer key is also the SABnzbd key. | `main.rs:545-551`, `main.rs:556-564` | KEEP |
| E5 | The key comparison is a plain string equality. | `api/auth.rs:253` | FIX `suspected`: not constant-time |
| E6 | The 401 from the middleware has no XML or JSON body, so a Newznab client gets no `<error>` document and a SABnzbd client gets no `{"status": false}`. | `api/auth.rs:298` | FIX `suspected` |
| E7 | For `t=search`, `t=tvsearch` and `t=movie` the handler checks the key a second time, reading only the `apikey` query parameter. A request authenticated by header or by session passes the middleware and then gets HTTP 401 with Newznab error XML. `t=caps` has no second check. | `api/indexer.rs:157-204` | FIX `certain`: two checks disagree |

### 2.2 Newznab: request handling

| # | Rule | Source | Tag |
|---|---|---|---|
| E8 | Parameters parsed: `t` (required), `apikey`, `q`, `season` (u32), `ep` (u32), `tmdbid`, `imdbid`, `tvdbid`, `cat`. Unknown parameters are ignored. `offset` and `limit` are not parsed. | `api/indexer.rs:31-70` | KEEP (set); FIX for E19 |
| E9 | Supported `t` values: `caps`, `search`, `tvsearch`, `movie`. Any other value returns HTTP 400 with error XML "Unknown function". | `api/indexer.rs:155-208` | KEEP |
| E10 | Every response has `Content-Type: application/xml; charset=utf-8`, and the body is trimmed of leading and trailing whitespace. | `api/indexer.rs:211-221` | KEEP |
| E11 | `cat` is parsed and never used: results are not filtered by the requested categories. | `api/indexer.rs:66-69` | FIX `suspected` |
| E12 | `t=search` with an empty or missing `q` returns an empty feed (HTTP 200), not an error. | `api/indexer.rs:934-937` | KEEP |
| E13 | `t=search` searches only the Fshare folder cache (up to 100 rows) and caches the result list for 5 minutes under `search:<q>` (capacity 1,000 keys). | `api/indexer.rs:940-951`, `api/indexer.rs:77-88`, `api/indexer.rs:1165-1171` | KEEP |
| E14 | `t=search` items use the raw Fshare URL (`https://www.fshare.vn/file/<code>`) as `<link>` and enclosure URL, not the fake-NZB endpoint. A client that grabs such an item fetches an Fshare web page instead of an NZB. | `api/indexer.rs:1173-1180` | FIX `certain` (inconsistent with E20) |
| E15 | `t=tvsearch` uses `q` as the title. If `q` is empty, it uses the TVDB official name of `tvdbid` (when `tvdbid` parses as an integer), else the literal `phim`. `tvdbid` is passed on as the TV identity; no TVDB-to-TMDB conversion happens. | `api/indexer.rs:958-977` | KEEP; FIX `suspected` for `phim` |
| E16 | `t=tvsearch` intent: `season` and `ep` both given gives TargetEpisode; only `season` gives Season; neither gives Season with season 1. | `api/indexer.rs:989-1017` | FIX `suspected`: a request with no season searches season 1 only |
| E17 | `t=movie` takes `tmdbid` directly; if absent, converts `imdbid` (adding a `tt` prefix when missing) through TMDB `find`. Conversion failure is logged and the search continues without an id. Title is `q`; if `q` is absent it is empty when an id exists, else `phim`. Year is never sent. | `api/indexer.rs:1066-1094`, `api/indexer.rs:354-375` | KEEP |
| E18 | TV and movie searches run the Smart Search orchestrator in-process (`execute_typed`) and wait for its full response before writing any XML. | `api/indexer.rs:1038-1039`, `api/indexer.rs:1139-1140` | KEEP (protocol needs one response) |
| E19 | Paging is not implemented: the response always says `offset="0"` and `total` equal to the number of items returned, and every item is returned, although caps announces `limits max="100" default="100"`. | `api/indexer.rs:1317-1320`, `api/indexer.rs:313` | FIX `suspected` |
| E20 | Quality pre-filter: the settings `sonarr_quality_profile_id` (TV) and `radarr_quality_profile_id` (movies) map assumed default profile ids to allowed resolutions (2: 480p/576p; 3: 720p; 4: 1080p; 5: 2160p; 6: 720p/1080p; other: no filter). Rows whose detected resolution is not allowed are dropped; rows with no detected resolution pass. | `api/indexer.rs:380-399`, `api/indexer.rs:1030-1036`, `api/indexer.rs:1130-1136` | DROP: you decided Sonarr/Radarr pick the release; the code itself notes the profile ids are guessed (`api/indexer.rs:379`) |

### 2.3 Newznab: which candidates become items

| # | Rule | Source | Tag |
|---|---|---|---|
| E21 | From `groups`, every file is an item except rows whose `result_source` is `torrent` or `torbox`. | `api/indexer.rs:429-437` | FIX `certain`: contradicts the decision that Sonarr/Radarr choose from candidates of all sources |
| E22 | TorBox-cached rows are relabelled `result_source = "debrid"` (`sources/search.rs:34-36`, `:112-116`, `:136-140`). E21 does not exclude `debrid`, so such a row would be emitted as an Fshare item whose file code is the last `/`-segment of its URL before any `?`. For a magnet URL that is the string `magnet:`, which then passes the Fshare URL check (`providers/fshare/compatibility.rs:13-38`) and fails only at download. | `api/indexer.rs:432-437`, `api/indexer.rs:843-849` | FIX `suspected`: not reproduced; depends on whether cached rows reach `groups` in this call path |
| E23 | From `seasons[].packages` (torrent season packs), each package with a valid 40-hex info hash becomes one item with guid `torrent://<lowercase hash>`. Invalid hashes are skipped silently. | `api/indexer.rs:476-508`, `api/indexer.rs:853-857` | KEEP |
| E24 | From `seasons[].episodes_grouped`, each non-torrent file becomes an item tagged with that group's own episode number, not the episode the client asked for. | `api/indexer.rs:509-559` | KEEP |
| E25 | Fshare items get guid `fshare://<file code>`. | `api/indexer.rs:455`, `api/indexer.rs:543` | KEEP |
| E26 | Every item's `pubDate` is the time of the response. | `api/indexer.rs:468`, `:505`, `:556`, `:1177` | KEEP |

### 2.4 Newznab: title synthesis

The item title is rewritten so Sonarr and Radarr can parse it (`synthesize_title`, `api/indexer.rs:757-840`).

| # | Rule | Source | Tag |
|---|---|---|---|
| E27 | With a TMDB title: remove `:`, `?`, `!`, `,`, trim, spaces to dots. Then append the year if known, then `S<ss>E<ee>` or `S<ss>` when a season is known, then resolution, source, `HDR`, `DV`, video codec, audio codec, then the element `-FShare`, all joined by `.`, then `.` and the original extension (default `mkv`). Example shape: `Test.Series.2008.S01E03.1080p.WEB-DL.-FShare.mkv`. | `api/indexer.rs:767-839` | KEEP (shape); see E29, E30 |
| E28 | Without a TMDB title: a movie or an episode returns the raw file name unchanged; a season pack gets the prefix `Unknown`, so its title is `Unknown.S01...`. | `api/indexer.rs:774-778` | FIX `suspected`: `Unknown` gives the client no series name |
| E29 | TV searches never fetch a TMDB title, because `tvsearch` passes `tmdb_id = None` into the converter (E15). So TV episode titles are always raw Fshare file names, and TV season-pack titles always start with `Unknown`. Only movies get synthesized titles. | `api/indexer.rs:1041-1046`, `api/indexer.rs:419-423` | FIX `certain` (code path); effect on matching not verified |
| E30 | When the file has no detected resolution, one is invented from size: 10 GB or more is `2160p`, 2 GB or more is `1080p`, 300 MB or more is `720p`. | `api/indexer.rs:795-805` | FIX `suspected`: can mislabel quality, which Sonarr/Radarr use to choose |
| E31 | The group tag `-FShare` is appended to torrent season-pack titles too. | `api/indexer.rs:483-489`, `api/indexer.rs:832` | FIX `suspected` |
| E32 | TMDB title and year come from `GET https://api.themoviedb.org/3/{tv|movie}/{id}?api_key=...` (`name`/`first_air_date` for TV, `title`/`release_date` for movies). Cached 24 hours, 2,048 keys, keyed by a hash of the TMDB key, media type and id. Only successful lookups are cached. | `api/indexer.rs:664-749` | KEEP |

### 2.5 Newznab: categories

| # | Rule | Source | Tag |
|---|---|---|---|
| E33 | Category from the file name, priority anime > TV > movie. Anime: any of `[n]`, ` - n `, `ep n`, `batch`, `complete`, `全集`, the words `anime` or `アニメ`, or `[` and `]` together with 1080p/720p/2160p. TV: `SxxEyy`, `NxNN`, `season|episode|tập|tap` followed by a number, `season.N`. UHD if the name contains `2160p`, `4k`, `uhd` or `2k`. Result 5045 or 5040 for anime and TV, 2045 or 2040 for movies. | `api/indexer.rs:1185-1254` | KEEP with FIX below |
| E34 | Heuristic false positives visible in the patterns: `[Group] Movie [1080p]` counts as anime (TV); a name containing a frame size such as `1920x1080` matches the `NxNN` TV pattern; `2k` counts as UHD. | `api/indexer.rs:1195`, `api/indexer.rs:1220-1222`, `api/indexer.rs:1231` | FIX `suspected` |

### 2.6 Newznab: the download link and the fake NZB

| # | Rule | Source | Tag |
|---|---|---|---|
| E35 | Fshare item link: `http://<Host header>/newznab/api/download?fcode=<code>&apikey=<key>` then, when known, `&tmdb_id=`, `&tvdb_id=`, `&title=` (URL-encoded), `&media_type=`, `&season=`, `&episode=`. Only `title` is URL-encoded. `cat` is never added. | `api/indexer.rs:892-930` | KEEP (fields) |
| E36 | Torrent item link: `http://<Host>/newznab/api/download?info_hash=<hash>&filename=<encoded file name>&apikey=<key>` then the same optional fields, without `episode`. | `api/indexer.rs:859-890` | KEEP (fields) |
| E37 | The scheme is always `http`, and the host is taken from the request's `Host` header (default `localhost:8484`). Forwarded headers are ignored. | `api/indexer.rs:136-139`, `:871`, `:904` | FIX `certain`: wrong behind a TLS reverse proxy |
| E38 | The indexer key is embedded in every link, so it is stored in the client's history. The protocol needs the client to fetch the link. | `api/indexer.rs:871`, `:907` | KEEP |
| E39 | `/download`: exactly one of `fcode` (non-empty) or `info_hash` must be given, else HTTP 400 `text/plain` "invalid acquisition source". The Fshare URL is rebuilt as `https://www.fshare.vn/file/<fcode>`. A hash that is not 40 hex characters is passed through as given and rejected by the encoder. | `api/indexer.rs:252-268` | KEEP |
| E40 | The NZB title is `filename` if given, else `title`: the package file name for torrents, the show or movie title from the query for Fshare. | `api/indexer.rs:278` | FIX `suspected` (see E52) |
| E41 | Success: HTTP 200, `Content-Type: application/x-nzb`, `Content-Disposition: attachment; filename="<fcode or lowercase hash>.nzb"`. | `api/indexer.rs:297-305` | KEEP |
| E42 | Fake NZB byte format (pinned by a fixture test): XML declaration; `<nzb xmlns="http://www.newznab.com/DTD/2010/nzb">`; a `<head>` holding `<meta type="...">` lines indented 8 spaces in the order `fshare_url` or `torrent_info_hash`, then `tmdb_id`, `tvdb_id`, `title`, `media_type`, `season`, `episode`, `category` (absent fields omitted); one `<file poster="Flasharr" date="1706534400" subject="Fshare_Download|Torrent_Download">` holding group `alt.binaries.test` and one segment `bytes="1" number="1"` with text `fake`. | `providers/fshare/compatibility.rs:145-190`, fixture `:242-278` | KEEP |
| E43 | Encoding: optional values are XML-escaped; the Fshare URL is written unescaped but must pass the Fshare URL check (https, host `fshare.vn` or `www.fshare.vn`, `/file/<id>` or `/folder/<id>`, no query, fragment or credentials); a hash is normalized to lowercase 40 hex. | `providers/fshare/compatibility.rs:13-38`, `:139-158` | KEEP |
| E44 | Decoding: exactly one source meta (one valid Fshare URL and no hash, or one valid hash and no URL), else rejected. Other metas take their first occurrence; `season` and `episode` that do not parse as u32 become absent. | `providers/fshare/compatibility.rs:192-235` | KEEP |

### 2.7 SABnzbd: modes

| # | Rule | Source | Tag |
|---|---|---|---|
| E45 | Parameters: `mode` (default `queue`), `output`, `apikey`, `name`, `nzbname`, `cat`, `priority`, `nzo_id`. `output` and `priority` are ignored; every answer is JSON. | `api/sabnzbd.rs:43-55`, `:88` | KEEP |
| E46 | Modes: `addurl`, `addfile`, `queue`, `qstatus` (same as `queue`), `fullstatus`, `history`, `version`, `get_config`, `pause`, `resume`, `delete`. An unknown mode returns HTTP 200 `{"status": false, "error": "Unknown mode"}`. | `api/sabnzbd.rs:92-116` | KEEP |
| E47 | `addfile` by GET returns HTTP 200 `{"status": false, "error": "addfile mode requires POST with multipart data"}`; by POST without a multipart body, HTTP 400 with `{"status": false, "error": "addfile requires multipart data"}`. Every other POST is handled like a GET. | `api/sabnzbd.rs:94-101`, `:134-192` | KEEP |
| E48 | `addfile`: reads the first multipart field named `name` or `nzbfile`, decodes it as a fake NZB (E44), and fails with HTTP 400 (empty body) if decoding fails or no such field exists. | `api/sabnzbd.rs:285-302`, `:372-373` | KEEP |
| E49 | `addfile` media type: the NZB's `media_type`, else `tv` if a season is present, else `movie`. TV requires a season and a TVDB or TMDB id; otherwise HTTP 400. | `api/sabnzbd.rs:313-330` | KEEP |
| E50 | `addfile` title and year: from the local `media_items` table when the TMDB id is known there; else for TV the NZB title; else for a movie with a TMDB id, a TMDB lookup (E32); else the NZB title. | `api/sabnzbd.rs:246-267`, `:319-325` | KEEP |
| E51 | `addfile` queues: an Fshare source with host `sabnzbd-fshare`, source `fshare`, no file name; a torrent source as a magnet `magnet:?xt=urn:btih:<hash>&dn=<NZB title>` (no trackers) with host `qbittorrent`, source `torrent`, and the hash as both info hash and external id. Category: the NZB's `category`, else `cat`, else `other`. Response `{"status": true, "nzo_ids": ["<task uuid>"]}`. | `api/sabnzbd.rs:204-226`, `:353-369`, `sources/torrent.rs:12-20` | KEEP (shape); FIX `suspected` (magnet without trackers) |
| E52 | For a TV torrent season pack, E40 and E50 make the series title of the task the package file name (for example `Show.S01.mkv`). | `api/sabnzbd.rs:255-256`, `api/indexer.rs:278` | FIX `suspected` |
| E53 | A torrent grab from Sonarr/Radarr is always queued for qBittorrent (`host = "qbittorrent"`). This spec did not trace whether the orchestrator then checks TorBox for that host; see `specs/torrent-debrid.md`. | `api/sabnzbd.rs:217-224` | KEEP pending that spec |
| E54 | `addurl`: `name` is the URL, `nzbname` the file name (default `download`), `cat` the category (default `other`). A category starting with `tv` (any case) is rejected with HTTP 400. Otherwise the URL is queued as an Fshare download without checking that it is an Fshare URL. | `api/sabnzbd.rs:396-425` | FIX `certain`: unvalidated URL; a fake-NZB link sent here would be queued as if it were an Fshare file |
| E55 | `version` returns `{"version": "3.5.0"}`. | `api/sabnzbd.rs:777-781` | KEEP |
| E56 | `get_config` returns a fixed document: version `3.5.0`, `paused` false, categories `tv`, `movies` and `*` with empty `dir`, `misc.complete_dir` `/data/flasharr-download`, `misc.download_dir` `/data/flasharr-download/incomplete`. | `api/sabnzbd.rs:788-825` | FIX `certain`: hard-coded deployment paths |
| E57 | `pause`, `resume` and `delete` act on `nzo_id` when it parses as a UUID and always return `{"status": true}`, also for a missing, invalid or unknown id. | `api/sabnzbd.rs:828-879` | FIX `certain` |
| E58 | `delete` removes the task from the in-memory map and deletes the file at its destination. It does not cancel a running transfer, does not remove the database row, and does nothing for tasks already evicted from memory (completed and failed tasks are evicted after 5 minutes). Because `history` reads the database, a deleted item keeps appearing there. | `downloader/manager.rs:107-135`, `downloader/manager.rs:572-596`, `api/sabnzbd.rs:569-578` | FIX `certain` (no DB delete, no cancel); `suspected` that it can delete a file already moved into the library |

### 2.8 SABnzbd: queue

| # | Rule | Source | Tag |
|---|---|---|---|
| E59 | `queue` and `qstatus` list in-memory tasks in states Queued, Starting, Downloading, Waiting, Extracting. Paused tasks are left out, so the `Paused` mapping is unreachable and a paused task disappears from both queue and history. | `api/sabnzbd.rs:436-468` | FIX `certain` |
| E60 | Status mapping: Downloading and Starting to `Downloading`; Extracting to `Extracting`; Queued and Waiting to `Queued`. | `api/sabnzbd.rs:463-468` | KEEP |
| E61 | Slot JSON: `nzo_id` (task UUID), `filename`, `percentage` (integer), `mb` and `mbleft` (strings, MiB with two decimals), `status`, `timeleft` (`H:MM:SS`, `0:00:00` when speed is 0). There is no category field in a slot. | `api/sabnzbd.rs:57-66`, `:470-478` | KEEP; open question Q3 |
| E62 | Queue JSON: `{"queue": {"paused": false, "status": "Idle"|"Downloading", "noofslots", "slots", "speed": "<x.xx> MB/s", "size": "<x.xx> MB", "sizeleft": "<x.xx> MB"}}`. `paused` is always false; `status` is `Downloading` whenever there is any slot. `mbleft` is derived from percentage and size, not from bytes. | `api/sabnzbd.rs:449-491` | KEEP |
| E63 | `fullstatus` returns the same slots under `{"status": {"state", "paused", "noofslots", "slots", "speed", "size", "sizeleft"}}`. The code is a copy of `queue`. | `api/sabnzbd.rs:496-559` | KEEP shape; DROP the duplicate code |

### 2.9 SABnzbd: history

| # | Rule | Source | Tag |
|---|---|---|---|
| E64 | `history` reads tasks in states COMPLETED, FAILED, CANCELLED and IMPORTING from the database (not memory), on every call, with no limit or paging. A database error yields an empty list. | `api/sabnzbd.rs:569-578` | KEEP (source); FIX `suspected` (unbounded) |
| E65 | Status mapping: Completed and Importing to `Completed`; Failed and Cancelled to `Failed`. | `api/sabnzbd.rs:618-623` | KEEP |
| E66 | Batches: a task with a `batch_id` is shown only when every task of that batch is Completed or Importing and its file exists. Otherwise every task of the batch is hidden, including failed ones, so the client never learns that a batch failed. | `api/sabnzbd.rs:580-634` | FIX `certain` |
| E67 | Path mapping for the client, by prefix: `/appData/downloads/` to `/data/flasharr-download/`; `/data/flasharr-download/` and `/data/media/` unchanged; `/downloads/` to `/data/flasharr-download/`; any other prefix: the item is hidden with a warning. An empty destination hides the item. | `api/sabnzbd.rs:636-675` | FIX `certain`: hard-coded paths; ignores `FLASHARR_SYMLINK_REAL_BASE`, which the repo-root `docker-compose.yml:24` sets |
| E68 | A Completed item is shown only if its file exists. A Completed item whose destination contains `/data/media/` is hidden 15 minutes after completion, or at once if it has no completion time. Failed items have no age limit. | `api/sabnzbd.rs:677-708` | KEEP (existence); FIX `suspected` (failed items forever) |
| E69 | `storage` is the mapped file path for host `sabnzbd-fshare`, else the parent directory of the mapped path. | `api/sabnzbd.rs:710-717` | FIX `suspected`: two meanings for one field |
| E70 | `name`: from the TMDB title (`&` to `and`, keep letters, digits, spaces and `-`, spaces to dots) plus `.SxxEyy.WEB-DL` when both season and episode are known, else `.<year>.WEB-DL` (year from `media_items`) or `.WEB-DL`. Without a TMDB title, the file name without extension. | `api/sabnzbd.rs:719-755` | FIX `suspected`: the source is always `WEB-DL`, and a season pack (season, no episode) gets the movie form without `Sxx` |
| E71 | Slot JSON: `nzo_id`, `name`, `category`, `path`, `storage`, `status`, `fail_message` (task error or empty). Response `{"history": {"slots": [...]}}`. | `api/sabnzbd.rs:68-77`, `:757-773` | KEEP; open question Q3 |

## 3. Edge cases and error handling

| # | Case | Behaviour | Source | Tag |
|---|---|---|---|---|
| X1 | Missing `t` | Rejected by the query extractor with HTTP 400 and a plain-text body, not Newznab XML | `api/indexer.rs:34`, `:129` | FIX `suspected` |
| X2 | Error XML | `<?xml ...?>` then `<error code="100" description="<message>" />`. The message is not escaped. Code `100` is used for both "Invalid API key" (HTTP 401) and "Unknown function" (HTTP 400) | `api/indexer.rs:1445-1451`, `:164-207` | FIX `suspected` (see Q1) |
| X3 | TMDB, TVDB unavailable | Title and id lookups return none and the search continues with less data. Each lookup builds a new HTTP client with no timeout configured, so a stalled TMDB call stalls the indexer response | `api/indexer.rs:339`, `:355`, `:616`, `:694` | FIX `suspected` |
| X4 | Smart Search slow | No deadline in the emulation layer; the response waits for the orchestrator (E18) | `api/indexer.rs:1038-1039` | Defer to `specs/search.md` |
| X5 | NZB for a source that fails validation | HTTP 400 `invalid acquisition source`; pinned by a test with `../invalid?token=secret` | `api/indexer.rs:286-294`, test `:1520` | KEEP |
| X6 | `addfile` read errors | Multipart read failure HTTP 400, field read failure HTTP 500, queue failure HTTP 500; all with empty bodies | `api/sabnzbd.rs:285-297`, `:171` | FIX `suspected` (no JSON error) |
| X7 | Mutating Flasharr while a client polls | Queue reads memory, history reads the database: a task can briefly be in neither (evicted from memory but not yet in a history state) or in both | `api/sabnzbd.rs:430`, `:569-578` | FIX `suspected` |
| X8 | Logging | Request and response summaries log neither the API key nor URLs and file names (tests pin it) | `api/indexer.rs:94-123`, `api/sabnzbd.rs:376-393` | KEEP |

## 4. External contracts

**Inbound (what Sonarr and Radarr call).** Paths and shapes are in section 2. Every inbound call needs the key (E3). The capabilities document, exactly as emitted (`api/indexer.rs:309-331`):

```xml
<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <server title="Fshare Indexer" version="1.0" />
  <limits max="100" default="100" />
  <searching>
    <search available="yes" supportedParams="q" />
    <tv-search available="yes" supportedParams="q,season,ep,tvdbid" />
    <movie-search available="yes" supportedParams="q,tmdbid,imdbid" />
  </searching>
  <categories>
    <category id="2000" name="Movies">
      <subcat id="2040" name="Movies/HD" />
      <subcat id="2045" name="Movies/UHD" />
    </category>
    <category id="5000" name="TV">
      <subcat id="5040" name="TV/HD" />
      <subcat id="5045" name="TV/UHD" />
    </category>
  </categories>
</caps>
```

Search feed (`api/indexer.rs:1257-1442`), written with quick-xml, so text and attribute values are escaped:

- Root `<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:newznab="http://www.newznab.com/DTD/2010/feeds/attributes/" xmlns:torznab="http://torznab.com/schemas/2015/feed">`.
- `<channel>` with `<title>Fshare Indexer</title>`, `<description>` (`No results found` or `Fshare search results`), `<newznab:response offset="0" total="<n>"/>`.
- Per item, in this order: `<title>`, `<guid isPermaLink="false">`, `<link>`, `<size>` (bytes), `<pubDate>` (RFC 2822), `<enclosure url="<link>" length="<size>" type="application/x-nzb"/>`, `<newznab:attr name="guid" value="<guid>"/>`, `<newznab:attr name="category" value="<subcat>"/>`, `<newznab:attr name="category" value="5000|2000"/>` (5000 when the subcategory is 5000-5999, else 2000), `<newznab:attr name="size" value="<bytes>"/>`.
- No other attributes are emitted: no `tvdbid`, `imdb`, `season`, `episode`, `grabs`, `usenetdate`.

**Outbound.**

| Call | Request | Parsed | Source |
|---|---|---|---|
| TMDB find by IMDb id | `GET https://api.themoviedb.org/3/find/<tt id>?api_key=<key>&external_source=imdb_id` | `movie_results[0].id` | `api/indexer.rs:364-374` |
| TMDB details | `GET https://api.themoviedb.org/3/{tv|movie}/<id>?api_key=<key>` | see E32 | `api/indexer.rs:617-621`, `:695-699` |
| TVDB official name | through `tvdb_service.get_tv_enrichment(id)` | `official_name` | `api/indexer.rs:969-974` |
| Smart Search | in-process `orchestrator::execute_typed` | `groups`, `seasons` | `api/indexer.rs:1038`, `:1139` |
| Folder cache | in-process `search_pipeline::search_folder_cache(..., 100)` | name, fcode, url, size | `api/indexer.rs:1165-1171` |
| Download queue | `download_orchestrator.add_download_with_metadata(...)` (20 positional arguments) and `add_download(...)` | task id | `api/sabnzbd.rs:144-171`, `:416-420` |

No rate limiting exists in either emulation. The TMDB caches (E32) were added because batch grabs hit TMDB's rate limit, according to the comment at `api/indexer.rs:583-591`.

## 5. Data

| Item | Kind | Read or written | Source |
|---|---|---|---|
| `indexer_api_key` | Secret, setting in the `settings` table, compared as stored (plain text) | Read on every emulation call | `api/auth.rs:250` |
| `sonarr_quality_profile_id`, `radarr_quality_profile_id` | Settings | Read on TV and movie searches | `api/indexer.rs:1032`, `:1132` |
| TMDB API key | Secret, held by `tmdb_service` (see `specs/settings-auth.md`) | Read for lookups | `api/indexer.rs:1057`, `:1071` |
| Download tasks | In-memory task map (queue, pause, resume, delete) and the tasks table by state and batch id (history) | Read; written by the queue calls | `api/sabnzbd.rs:430`, `:569-588` |
| `media_items` | Table | Read for title and year | `api/sabnzbd.rs:250-254`, `:739-742` |
| Process caches | Indexer search 5 min (1,000 keys); TMDB title 24 h (2,048); TMDB title and year 24 h (2,048) | Memory only, lost on restart | `api/indexer.rs:77-88`, `:596-601`, `:673-678` |

Dead code: `api/sabnzbd_helpers.rs` (11 lines) is not declared in `api/mod.rs`, so it is not compiled (DROP). `tvdb_to_tmdb` (`api/indexer.rs:338-351`) has no caller (DROP).

## 6. Tests

`api/indexer.rs` has 51 tests, `api/sabnzbd.rs` 2, `providers/fshare/compatibility.rs` 3. **Only 33 of the 51 exercise the indexer**; the earlier plan's "51 indexer tests" overstates what can be ported as golden tests.

| Group | Tests | Port as |
|---|---|---|
| Category detection (10) | `test_determine_category_movies_hd`, `_movies_uhd`, `_tv_hd`, `_tv_uhd`, `_edge_cases`, `test_indexer_result_category_assignment`, `test_category_detection_comprehensive`, `test_alternative_episode_formats`, `test_anime_detection`, `test_season_word_patterns` | Unit tests of the category rule; add the false positives of E34 |
| XML shape (4) | `test_handle_caps_xml_structure`, `test_generate_error_xml`, `test_generate_search_xml_empty`, `test_generate_search_xml_with_items` | Golden documents. Today they assert substrings only |
| Links and fake NZB (8) | `nzb_download_rejects_incompatible_fcode_without_panicking`, `test_generate_nzb_url_embeds_all_tv_metadata`, `_embeds_movie_metadata`, `_without_tmdb_metadata`, `test_extract_file_id_from_fshare_url`, `torrent_nzb_uses_validated_download_name`, `season_package_projection_is_once_and_torrent_rows_stay_filtered`, `torrent_season_nzb_preserves_hash_identity_and_season_only_metadata` | Round-trip tests from search result to link to NZB to `addfile` |
| Title synthesis (6) | `season_title_is_parseable_without_tmdb_and_never_invents_episode_zero`, `test_synthesize_title_tv_episode_full_metadata`, `_strips_punctuation_from_tmdb_title`, `_without_tmdb_falls_back_to_filename`, `_infers_resolution_from_file_size`, `_movie_no_season_episode` | Unit tests, after deciding E28 to E31 |
| Quality filter (2) | `test_profile_id_to_allowed_resolutions`, `test_resolution_allowed_unknown_resolution_always_passes` | Drop with E20 |
| Log hygiene (2) | `indexer_response_summary_never_contains_xml_secrets`, `indexer_request_summary_never_contains_api_key` | Keep the intent |
| Source-text check (1) | `indexer_smart_search_bridge_uses_typed_response_without_body_roundtrip` (asserts on the text of two source files) | Drop |
| Exercise no production code (10) | `test_nzb_metadata_tags_for_tv_episode`, `test_nzb_metadata_tags_for_movie` (build the expected string inline and assert on it), `test_import_poll_timeout_error_message_format`, `test_import_poll_timeout_is_10_minutes`, `test_arr_announce_error_persisted_on_timeout`, `test_arr_announced_true_clears_error_on_success`, `test_arr_announce_error_set_on_poll_error` (set fields by hand), `test_parent_category_tv_range`, `test_parent_category_movie_range` (inline copy of the rule), `test_backfill_timeout_error_message_format` | Drop; tag FIX `certain`: they cannot fail |
| Belong to the downloader (8) | `test_download_state_transitions_importing_path`, `test_download_state_completed_allows_retry_and_delete`, `test_download_state_failed_allows_retry`, `test_media_type_detection_tv_episode_with_season_episode`, `_tv_series_with_batch_id`, `_movie_from_category`, `_radarr_category`, `test_task_id_is_valid_uuid` | Move to `specs/acquisition.md` scope |
| SABnzbd (2) | `addurl_log_summary_never_contains_user_url_or_filename`, `multipart_torrent_nzb_reaches_add_download_with_metadata_unchanged` | Keep both |
| Fake NZB (3) | `legacy_fshare_nzb_full_wire_fixture_is_byte_stable`, `legacy_fshare_nzb_keeps_exact_subject_wire_format`, `fake_nzb_accepts_exactly_one_validated_acquisition_source` | Keep; the byte fixture is the best golden test in this area |

Not tested at all: the JSON of `queue`, `fullstatus`, `history`, `get_config` and `version`; pause, resume and delete; the history path mapping and batch hold; the auth middleware on these routes; `tvsearch` and `movie` end to end; IMDb conversion.

## 7. Open questions

Each with the answer I would choose. Nobody is waiting to answer them; M5-3 and M5-4 must check the SABnzbd and Newznab documentation and a real Sonarr and Radarr before relying on any of them.

| # | Question | My answer and why |
|---|---|---|
| Q1 | What do Newznab error codes mean, and is `100` right for "Unknown function"? | Use the code table from the Newznab API documentation. The legacy code uses `100` for two unrelated errors, so at least one is wrong |
| Q2 | Which calls do Sonarr and Radarr make to remove an item from queue or history? The code handles only `mode=delete` with `nzo_id`; `queue` and `history` ignore `name` and every other parameter | Capture real requests in M5-6 and implement exactly those. Until then assume removals do not reach Flasharr, which would explain items that keep reappearing in history |
| Q3 | Do Sonarr and Radarr need fields the slots lack (category in queue slots; size, timestamps or storage conventions in history)? | Copy the field list from the SABnzbd API documentation for the modes in E46, and verify with captured responses from a real SABnzbd if one is available |
| Q4 | Does a client send the indexer key by header or by query parameter? | Accept both everywhere, once, in the middleware (E7) |
| Q5 | Should `t=tvsearch` without a season search everything rather than season 1, and should an empty query search for `phim`? | No and no: return the newest items for that series, or an empty feed for an empty query. `phim` ("film") looks like a way to make the client's indexer test pass, which an empty valid feed also does (E12) |
| Q6 | Is it right that only movies get synthesized titles (E29)? | No. Use the same title source for TV as for movies, so TV and movie items are built the same way |
| Q7 | Should the history `name` claim `WEB-DL` (E70)? | Use the release title the client grabbed, so its parsing matches what it chose |
| Q8 | Should a torrent grab from Sonarr/Radarr go to TorBox first (E53)? | Yes, it is the "fastest way" rule you decided; confirm against `specs/torrent-debrid.md` |
