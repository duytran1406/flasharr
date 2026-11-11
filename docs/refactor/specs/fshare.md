# Spec: Fshare (legacy behaviour)

Task M0-9. Describes what the legacy code does, not what the new code should do. Citations are `path:line` under `backend-legacy/src`; `fe:` paths are under `frontend/src`. Tags: `KEEP` (default), `FIX` (wrong, unfinished or contradictory; `certain` or `suspected`), `DROP` (with reason).

## 1. Purpose

Fshare is the primary file host. The legacy code logs in to an Fshare account, turns a `fshare.vn/file/<code>` page link into a short-lived direct download link for the engine, and reports account rank.
It also crawls user-listed public Fshare folders into a local SQLite FTS5 index, the "folder cache". That index is the only way Fshare is searched: there is no live Fshare search call (`providers/fshare/compatibility.rs:44-51`).
Season search plans full seasons from the same index.

Mapping to ARCHITECTURE section 3 terms, for orientation only:

| Legacy | New term |
|---|---|
| `HostHandler` for Fshare (`hosts/base.rs:39-84`, `providers/fshare/host.rs:1231`) | `LinkResolver` plus `ProviderHealth` |
| `Locator` / `parse_locator` (`providers/fshare/compatibility.rs:7-38`) | `Locator` (hosted file) |
| Folder cache (`providers/fshare/folder_cache.rs`) | `CatalogIndex` and its crawler |
| Folder-cache search (`providers/fshare/search.rs:89-147`) | a `SearchSource` over `CatalogIndex` |

## 2. Rules

### 2.1 Registration and HTTP clients

1. The Fshare handler is registered unconditionally at startup, with or without credentials (`hosts/mod.rs:23-26`, `providers/fshare/mod.rs:31-35`). KEEP.
2. Three HTTP clients. A shared client with a desktop Chrome user agent, 10 idle connections per host and a 300 s timeout (`hosts/mod.rs:12-21`). An "API2" client with user agent `okhttp/3.6.0`, no redirects, 15 s (`providers/fshare/host.rs:164-171`). A web client with no redirects, no cookie store and 15 s (`providers/fshare/host.rs:176-183`); its comment says an automatic cookie jar produced duplicate cookies that Fshare rejected with 400. KEEP.
3. A URL is "Fshare" for the handler registry if it merely contains `fshare.vn` (`providers/fshare/host.rs:1237-1239`). FIX `certain`: this is looser than `parse_locator` (rule 2.6.1); the two acceptance rules disagree.

### 2.2 Credentials and login

4. Credentials are read on every login: settings `fshare_email` and `fshare_password` from the database, else the config file's `[fshare] email/password` (`providers/fshare/host.rs:205-219`). KEEP the lookup; see section 5 for storage.
5. "Never log in if the session is still good": a cached API session is reused without a network check while it was validated less than 5 minutes ago (`providers/fshare/host.rs:61-69`, `:232-255`). KEEP.
6. After 5 minutes the session is revalidated: `GET https://api.fshare.vn/api/user/get` with cookie `session_id`, 5 s; on any failure `POST https://download.fsharegroup.site/api/user/get`, 5 s, which must return HTTP 200 and `code == 200` (`providers/fshare/host.rs:258-314`). KEEP.
7. Logins are serialised by a mutex with a re-check inside the lock. Then the session saved in the database (`fshare_session`) is tried and validated; an invalid saved session is deleted (`providers/fshare/host.rs:317-394`, `:1130-1151`). KEEP.
8. Login back-off: before logging in, wait 0 s, 5 s, 10 s, 30 s or 60 s after the last attempt for 0, 1, 2, 3 or 4+ consecutive failures. The caller sleeps; it does not fail fast (`providers/fshare/host.rs:94-121`, `:319-328`). KEEP the schedule. FIX `certain`: one login cascade can count as two or three failures, because `perform_api_login` (`:501`), `perform_api2_login` (`:628`) and the web fallback (`:475`) each call `record_failure`.
9. Login cascade (`providers/fshare/host.rs:397-482`):
   - Tier 1, the primary API `download.fsharegroup.site`, runs only when `prefer_api2` is false (`:409`). `prefer_api2` defaults to true through env `FSHARE_PREFER_API2` (`config.rs:55-61`). The code comments call the primary API "currently down" (`providers/fshare/host.rs:4`, `config.rs:50`); not verified.
   - From tier 1 the code falls to tier 2 only if the error text contains `timed out`, `ECONNREFUSED`, `connect`, `dns` or `request failed` (`providers/fshare/host.rs:414-421`). Any other error, including a wrong password, stops the cascade. FIX `suspected`: classifying errors by substring is fragile.
   - Tier 2, `api.fshare.vn` with an app key. Any failure falls through to tier 3 (`:437-446`).
   - Tier 3, the web form login. On success the handler stores a synthetic API session (`session_id = "web-session"`) so that callers proceed (`:461-468`).
   KEEP the three tiers and their order.
10. Tier 1 request: `POST /api/user/login` with JSON `{user_email, password}`, 10 s. Success needs `code == 200` and returns `session_id` and `token`. `account_type` and `expire_vip` from the response are cached as rank and validity (`providers/fshare/host.rs:485-564`). KEEP.
11. Tier 2 request: `POST https://api.fshare.vn/api/user/login` with JSON `{app_key, user_email, password}`. A 301, 302 or 307 is followed once by hand as another POST. Success needs `code == 200` with `session_id` and `token`. Rank is then fetched through `user/get` (`providers/fshare/host.rs:568-681`). KEEP. FIX `suspected`: the app key is a constant compiled into the source (`providers/fshare/host.rs:19-21`), so it cannot be changed without a new build; the comment names a third-party project as its origin.
12. Tier 3, the web login (`providers/fshare/host.rs:723-864`):
    - `GET https://www.fshare.vn/site/login`, then read the CSRF token from `<meta name="csrf-token" content="…">` (`:686-696`) and the `Set-Cookie` values (`:699-707`).
    - `POST` the form `_csrf-app`, `LoginForm[email]`, `LoginForm[password]`, `LoginForm[rememberMe]=1` with those cookies and a `Referer` header (`:752-772`).
    - 302 or 301 means success. A 200 whose body contains `LoginForm[email]` or `form-signup` means wrong credentials. Any other 200 is treated as success; any other status is an error (`:790-807`).
    - Then `GET /account/profile`: 200 confirms the session and refreshes the CSRF token, 302 rejects it (`:810-854`).
    KEEP.
13. If the profile check of rule 12 fails to send, the web login is still reported as a success (`providers/fshare/host.rs:856-863`). FIX `suspected`: the login is reported as working without confirmation.
14. The web session (cookies and CSRF token) is kept in memory and in setting `fshare_web_session`, and revalidated through `/account/profile` after 10 minutes (`providers/fshare/host.rs:52-59`, `:867-941`). KEEP.
15. Cookies are merged by name, newest value wins (`providers/fshare/host.rs:710-720`). KEEP.
16. The web login logs the first 60 characters of the session cookie string at INFO level (`providers/fshare/host.rs:778-786`). FIX `certain`: session cookies reach the logs.
17. `logout` clears only the in-memory API session (`providers/fshare/host.rs:1579-1584`). It does not clear the in-memory web session, the saved `fshare_session` or the saved `fshare_web_session`. FIX `certain`, with two consequences:
    - After an account is replaced (`providers/fshare/accounts.rs:140`, `api/setup/handlers.rs:489-498`), the next login finds the old account's saved session, validates it and reuses it (`providers/fshare/host.rs:366-387`). The "verified" message for the new account can describe the old one.
    - Once a web session exists, "web mode" (rule 23) stays on after logout, because `is_web_session_mode` returns true when the API session is empty and a web session is present (`providers/fshare/host.rs:1118-1127`). Downloads then use the old cookies.
18. The setup wizard has its own login, separate from the handler (`api/setup/handlers.rs:92-290`):
    - It tries only tier 1 (`:100`), then the web form (`:177`, `:247`). It never tries `api.fshare.vn`, the tier the handler uses by default.
    - If tier 1 answers with something that is not JSON, setup fails with "Failed to parse API response" and does not fall back (`:140`).
    - On success it saves the credentials (`:115`, `:268`); the handler then logs in again on first use.
    FIX `certain`: the two login paths differ, and the setup path depends on the API the code calls "currently down".

### 2.3 Account status

19. Rank: from login, "VIP" if `account_type` contains `vip` or `premium` (`providers/fshare/host.rs:537-554`). From `user/get`, additionally if `level == "3"` (`:1201-1204`). Validity comes from `expire_vip`, as a string or a number (`:547-551`, `:1207-1210`). Both are cached in settings `fshare_rank` and `fshare_valid_until`. KEEP. FIX `suspected`: the two rank rules differ.
20. `AccountStatus.can_download` is always true (`providers/fshare/host.rs:1221`). `traffic_left` holds the JSON text of `traffic_used` (`:1226`). FIX `certain`: the name is wrong, the value is serialised JSON (for example `null`), and there is no quota or expiry check.
21. Account status is checked only from the accounts screen (`providers/fshare/accounts.rs:147`, `:255`), never before a download. KEEP, as observed behaviour.
22. One account only. Adding an account replaces the stored one (`providers/fshare/accounts.rs:101-173`). Listing reads cached values without a network call and always reports `quota_used: 0`, `quota_total: 0`, `is_active: true` (`:68-99`). Removing clears the four settings and the config file's credentials (`:176-232`) and reports success with `persisted: false` (`:230`). Refresh runs a live status check (`:235-275`). KEEP single-account as legacy behaviour; FIX `certain` for the fixed quota zeros and `persisted: false` on success.

### 2.4 Resolving a download link

23. Order of attempts in `resolve_download_url` (`providers/fshare/host.rs:1301-1556`):
    1. A URL containing `/dl/` or `download.fshare` is treated as an already-direct link and checked with `HEAD`. If valid it is returned with a 1-hour expiry; otherwise the call fails with "Premium link expired, use original_url to re-resolve" (`:1307-1337`).
    2. In web mode (rule 17), resolve through the web (`:1342-1345`).
    3. If the circuit breaker is open, resolve through the web (`:1348-1352`).
    4. Get a valid session (rules 5-9). If it is the synthetic web session, resolve through the web (`:1354-1360`).
    5. `POST https://api.fshare.vn/api/session/download` with JSON `{token, url}`, cookie `session_id`, 15 s; follow one redirect by hand; read `location` (`:1376-1451`).
    6. On any failure there, `POST https://download.fsharegroup.site/int/get` with `{session_id, token, url, password: ""}`, 15 s. A transport error falls back to the web; a JSON `error` field or `code != 200` is an error; otherwise read `location` or `url` (`:1480-1544`).
    KEEP the order.
24. The web resolve (`providers/fshare/host.rs:947-1115`):
    - Take the file code from the path after `/file/`, and an optional `des` query value (`:953-968`).
    - `GET` the file page for a CSRF token scoped to that file, falling back to the session's token (`:979-1004`).
    - `POST https://www.fshare.vn/download/get` as form `_csrf-app, linkcode, ushare=, withFcode5=0, password=` plus `des` if present, with `X-Requested-With: XMLHttpRequest`, `Origin` and `Referer`, 30 s (`:1009-1036`).
    - Read the direct link from a 3xx `Location` header; else from JSON key `url`, `location`, `download` or `link`; else from the first `https://download…` substring in the HTML (`:1042-1105`).
    KEEP.
25. Every resolved link is given an expiry of 6 hours after resolution (`providers/fshare/host.rs:1055`, `:1082`, `:1102`, `:1449`, `:1554`). The pipeline sets the same 6 hours (`downloader/orchestrator.rs:3420-3424`). An HTTP 403 while downloading is classified as an expired link and re-resolved, at most 3 times (`downloader/error_classifier.rs:189-210`). KEEP. The 6 hours are the code's assumption; not verified against Fshare.
26. Password-protected files are not supported: the password field is always empty (`providers/fshare/host.rs:1010`, `:1367`). KEEP as a limitation; see open question 4.
27. A failure on `api.fshare.vn` of any kind (expired session, missing file, quota) is not inspected. The code goes on to the primary API and then the web, and the final error is the last tier's, for example "No download URL found in /download/get response" (`providers/fshare/host.rs:1461-1466`, `:1107-1114`). The session is not invalidated. FIX `suspected`, inference: an expired API session or a missing file ends up looking like a web-scraping failure, and the error classifier cannot tell "file gone" from "try again". If tier-1 is down, an expired API session can push the handler into web mode until restart (rules 17 and 23).
28. The circuit breaker opens after a weighted failure count of 5, waits 60 s, then lets requests through half-open and closes after 2 successes (`hosts/circuit_breaker.rs:37-39`). A success while closed resets the count. Only the primary `/int/get` step records failures (`providers/fshare/host.rs:1499-1543`); the `api.fshare.vn` step records successes only (`:1440`). KEEP the thresholds. DROP `record_failure_weighted` and its weights (`hosts/circuit_breaker.rs:10-20`, `:133`): nothing calls it.
29. File information: `GET https://www.fshare.vn/api/v3/files/folder?linkcode=<code>` without login. Reads `current.name` and `current.size` (a number or a string); `status == 404` means not found (`providers/fshare/host.rs:1241-1294`). The pipeline calls it when the task has no size or a placeholder filename (`downloader/orchestrator.rs:3381-3415`). KEEP.
30. Adding a download never calls Fshare ("keep queueing cold"). The filename defaults to the link code until a worker resolves it (`downloader/orchestrator.rs:843-858`). KEEP. Duplicates are detected by link code (`downloader/orchestrator.rs:711-712`, `providers/fshare/mod.rs:27-29`); see `specs/acquisition.md`.
31. A resolve failure fails the task with "URL resolution failed" (`downloader/orchestrator.rs:3426-3443`). Retries are covered by `specs/acquisition.md`.
32. The trait methods `refresh_download_url`, `validate_download_url`, `supports_resume`, `supports_multi_segment` (true, up to 8 segments), the pre- and post-download hooks, `has_valid_session` and `list_handlers` have no callers (`providers/fshare/host.rs:1558-1577`, `:222-228`, `hosts/registry.rs:41`). DROP: unused, and the engine is single-stream (AUDIT R30).

### 2.5 Folder sources and the folder cache

33. Sources come from two settings: `folder_sources_gist_url`, a remote HTTPS text file, and `folder_sources_imported_list`, text pasted through `POST /api/folder-source/import` (`providers/fshare/folder_cache.rs:362-377`, `providers/fshare/folder.rs:502-540`).
    - The format is one Fshare folder or file URL per line, with `#` comments and an optional `?token=` (repo-root `fshare_folder_list.txt` is an example; no code reads that file).
    - Limits: 1 MiB, 10,000 lines. Only `https://fshare.vn` or `https://www.fshare.vn` `/folder/<code>` or `/file/<code>`, alphanumeric codes, no query parameter other than `token`. Duplicates are removed by code (`providers/fshare/folder_cache.rs:1450-1521`).
    KEEP.
34. The remote list URL must be HTTPS without credentials and at most 2,048 characters (`providers/fshare/folder.rs:55-68`). It is fetched without redirects, 30 s (`providers/fshare/folder_cache.rs:380-413`). No private-address guard. FIX `suspected`: any HTTPS host is fetched; compare the SSRF guard in `sources/torrent.rs:172-296`.
35. `POST /api/folder-source/scan` parses the remote list as a JSON array of `{category, label, folder_url}` (`providers/fshare/folder.rs:304-334`). Sync and the settings screen treat it as line text (rule 33; `fe:routes/settings/+page.svelte:979`). FIX `certain`: the formats contradict, so `/scan` returns no sources for a text list. The frontend never calls `/scan`. Its parsers and folder-code extraction duplicate the folder cache's (`providers/fshare/folder.rs:588-801` and `providers/fshare/folder_cache.rs:1433-1448`, `:1707-1880`). DROP `/scan` and the duplicate parsers.
36. When sync runs:
    - At startup if the last sync is more than 24 h old or the cache is empty, as a full sync (`main.rs:597`, `providers/fshare/folder_cache.rs:291-340`).
    - Daily at 01:00 local time in "only changed" mode (`main.rs:151-165`, `:599-611`).
    - On demand through `POST /api/folder-source/sync`, full.
    - For one subtree through `POST /api/folder-source/refresh`.
    One sync at a time: a second request is refused or reported as already running (`providers/fshare/folder_cache.rs:230-288`). KEEP.
37. The crawl (`providers/fshare/folder_cache.rs:649-982`):
    - Sources are crawled 10 at a time (`:470-492`), with at most 12 HTTP requests in flight (`:384`), or 6 for a subtree refresh (`:1012`).
    - Breadth-first to depth 5 (`:683-688`, `:20`). 50 items per page, at most 200 pages per folder, 100 ms between pages (`:22-26`, `:871-879`).
    - `GET https://www.fshare.vn/api/v3/files/folder` with `linkcode`, `sort=type`, `page`, `per-page`, and `token` if present (`:1641-1704`). The response is parsed as JSON if it starts with `{` or `[`, else as XML (`:1707-1714`).
    - An item is a folder if `type == "0"`, its path contains `/folder/`, or its mimetype is `application/vnd.fshare-folder` (`:768-770`).
    - A file source is fetched as a single item (`:1573-1639`).
    KEEP.
38. Retries per request: up to 7 attempts on HTTP 429, 500, 502, 503 or 504 and on transport errors. Back-off starts at 500 ms, doubles to at most 30 s, with ±1/3 jitter. Any other status fails at once (`providers/fshare/folder_cache.rs:1663-1703`). The semaphore permit is held while sleeping (`:1648`). KEEP the schedule. FIX `suspected`: holding the permit during back-off stalls other folders.
39. Folder and file names are parsed with `FilenameParser` into title, year, season, episode, series flag and quality (`providers/fshare/folder_cache.rs:783`, `:826`). Directories are stored as items too (`:794-816`). KEEP.
40. Applying a sync:
    - Duplicate link codes across sources are merged, last source in list order wins (`providers/fshare/folder_cache.rs:494-539`).
    - The whole cache is replaced in one transaction, only if the diff against the previous snapshot is non-empty (`:555-564`, `db/sqlite.rs:4898-4938`).
    - A sync that produced zero items keeps the old cache (`:518-523`).
    - Metadata is written to `folder_cache_meta`: `last_sync`, `sync_generation` + 1, `total_items`, `last_diff_*`, `last_sync_report` (`:583-626`).
    KEEP.
41. A failed source is meant to keep its previous items (`providers/fshare/folder_cache.rs:957-979`). The previous items are loaded only in "only changed" mode (`:452-458`). FIX `certain`: in a full sync (startup, the sync button) a source with one failed request loses all of its items from the cache, even though the report says "retained previous snapshot". Inference: this can make Fshare results disappear from search after a sync.
42. A folder page that parses to zero items, for example an HTML error page with status 200, ends that folder as empty instead of failing it (`providers/fshare/folder_cache.rs:717`, `:763-765`). FIX `suspected`: its items are dropped silently.
43. "Only changed" mode skips a folder whose highest `modified` value on page 1 equals the stored one (`providers/fshare/folder_cache.rs:718-761`). FIX `suspected`, two problems:
    - Only page 1 is compared.
    - At the first unchanged folder, every retained item of the whole source is added back (`retained_items.drain(..)`, `:728`). Items deleted from other folders of that source can survive.
44. Subtree refresh: re-crawl one folder (it must be a folder URL) and replace the rows below that root in one transaction. Its TMDB mappings are removed and re-mapped (`providers/fshare/folder_cache.rs:984-1100`, `db/sqlite.rs:4991-5070`). A failed or empty refresh keeps the cache. KEEP.
45. TMDB mapping after each sync (`providers/fshare/folder_cache.rs:1104-1222`):
    - Candidates are items whose parsed title passes `is_likely_content_title` (`:1336-1406`), one per distinct title.
    - Search TMDB for `"<title> <year>"` and take the first result's id and poster, without checking title or year (`:1155-1168`). Wait 260 ms between titles (`:1203`).
    - Misses are cached for 7 days (`:28`, `:1211`); transport errors are not cached.
    KEEP the negative cache. FIX `suspected`: taking the first result can map to the wrong title.
46. The TMDB media type is `movie` only when the source category is `movie`, else `tv` (`providers/fshare/folder_cache.rs:1319-1325`). Sync gives every source the category `auto` (`:424`), and subtree refresh inherits it (`:989-993`). So every mapping is looked up and stored as `tv`. FIX `certain`. Inference about the effect: Smart Search rejects a folder-cache item whose mapped media type or TMDB id differs from the target (`api/smart_search.rs:66-97`), and a file inherits its parent folder's mapping (`db/sqlite.rs:5094-5108`). That can hide Fshare movie results; not confirmed at runtime.
47. The sync status is stored in the database as `sync_status = "syncing"` during a sync and set to `idle` afterwards (`providers/fshare/folder_cache.rs:235-243`). If the process stops mid-sync, nothing resets it at startup. Until the next sync the status reports "syncing" (`:1302-1303`), and Smart Search's cache version string includes it (`api/smart_search.rs:325-349`). FIX `certain`.
48. A failed sync stores only the generic text "Cache index could not be refreshed." in `last_error`. The real errors are kept in memory only (`providers/fshare/folder_cache.rs:188-211`). FIX `suspected`: after a restart nobody can see why the last sync failed.

### 2.6 Search over the folder cache

49. Search runs FTS5 over `linkcode, name, title, category, label, parent_linkcode` with the `unicode61` tokenizer (`db/sqlite.rs:536-541`):
    - Each whitespace-separated word keeps only its alphanumeric characters and becomes a quoted prefix term; all terms must match (`db/sqlite.rs:5079-5091`).
    - Results are ordered by FTS rank, with the item's TMDB mapping or else its parent's (`db/sqlite.rs:5094-5108`).
    - Rows that fail to map are dropped silently (`:5143-5146`).
    KEEP.
50. Query variants: for `SxxEyy` in the query, also try `S01E02`, `S1E2`, `S01 E02`, `S1 E2`, `Season 1 Episode 2`, `Episode 2` and `E02` (`providers/fshare/folder_cache.rs:1882-1936`). KEEP. FIX `suspected`: the last two variants drop the season and can match another season's episode, unless the caller filters by season (Smart Search does, `api/smart_search.rs:98-109`).
51. `search_folder_cache` keeps only files whose names pass `is_media_file`, deduplicates by link code, assigns score 0 and stops at `limit` (`providers/fshare/search.rs:89-147`).
    - `is_media_file` accepts 19 video and archive extensions, and names without a dot (`providers/fshare/search.rs:6-19`).
    - `is_safe_search_result` rejects 13 executable extensions (`:22-44`).
    KEEP. FIX `suspected`: a name like `Movie.2025.1080p.x265` has no real extension, so its "extension" is `x265` and it is rejected.
52. Callers set their own limits and deadlines (`specs/search.md` covers them):
    - Smart Search runs the variant queries until a deadline and filters by identity (`api/smart_search.rs:166-230`).
    - Manual search uses limit 500 (`api/search.rs:711`), the Newznab emulation goes through `api/search_pipeline.rs` (`api/indexer.rs:1166`), and discovery uses 100 or 5 (`api/discovery.rs:214`, `:437`, `services/discovery_service.rs:397`).
    - `GET /api/folder-source/search` defaults to 50 and caps at 200 (`providers/fshare/folder.rs:162-164`, `:369`).
    KEEP.
53. Season search, `POST /api/folder-source/search-season` (`providers/fshare/folder.rs:392-483`, `providers/fshare/season_search.rs:121-221`):
    - Required inputs: title, year, season and a target episode list or range (1-999).
    - The TMDB-mapped folders of the series are a fast path (`providers/fshare/season_search.rs:128-140`, media type `tv`, `:240`).
    - Then folder queries `"<t> Season n"`, `"<t> Snn"`, `"<t> <year> Season n"` and `"<t>"` for the title and each alias (`:68-84`), all descendants of the hits (`db/sqlite.rs` `folder_cache_descendants_batch`), and a per-episode fallback `"<t> SnnEmm"` with siblings of each hit (`providers/fshare/season_search.rs:175-193`).
    - A file whose name holds more than one `E<digits>` marker is ambiguous and covers nothing (`:295-343`).
    - The result is `Complete` only with no errors, no missing and no ambiguous episodes, else `Degraded` (`:200-204`).
    - Up to 256 results are cached in memory per process, keyed by the inputs and the sync generation (`providers/fshare/folder.rs:423-482`).
    KEEP the algorithm. Facts: no frontend or backend code calls this route; Smart Search builds seasons differently (`specs/search.md`).
54. The ambiguity check counts any `E` followed by digits anywhere in the name, including inside release-group names (`providers/fshare/season_search.rs:326-343`). FIX `suspected`: an episode can be marked ambiguous wrongly.

### 2.7 Other entry points

55. Queueing a download from a search result requires a canonical Fshare file or folder URL with no query string (`sources/fshare.rs:5-31`, `providers/fshare/compatibility.rs:13-38`). The web resolver expects an optional `des` query value (rule 24) and the folder crawler a `token` (rule 33). FIX `suspected`: a link carrying `des` or `token` is rejected at queue time, so the `des` handling in the resolver may be unreachable on this path.
56. The Fshare source sets `execution_strategy` to `LocalQb`, the value meaning "not TorBox" (`sources/fshare.rs:25`, `sources/model.rs:14-17`). FIX `certain`: an Fshare download is labelled as a local qBittorrent job; see `specs/torrent-debrid.md`.
57. Fake NZB for Sonarr/Radarr: `encode_fake_nzb` and `decode_fake_nzb` carry the Fshare URL and metadata (`providers/fshare/compatibility.rs:145-235`; exact format in `specs/emulation.md`). The Fshare URL is inserted without XML escaping, while the metadata is escaped (`:148`, `:174`). FIX `suspected`, minor.
58. Health:
    - `fshare` reports Healthy whenever the handler is registered, which is always (`api/health.rs:147-161`). FIX `certain`: it says nothing about credentials or login.
    - `fshare_ping` requests `https://www.fshare.vn/` up to 3 times, 5 s each, retrying 429 and 5xx (`api/health.rs:222-290`). KEEP.
59. `GET /api/providers` returns a fixed list naming Fshare with capabilities `accounts, folder, download` (`providers/mod.rs:19-23`). DROP: the new plugin registry replaces it.

## 3. Edge cases and error handling

| # | Case | Legacy behaviour | Tag |
|---|---|---|---|
| E1 | No credentials | Login fails "FShare credentials not configured"; health still Healthy (`providers/fshare/host.rs:400-402`, rule 58) | KEEP / FIX |
| E2 | Rate limiter active | Request sleeps up to 60 s inside the caller (rule 8) | KEEP |
| E3 | File not found (`get_file_info`) | `status == 404` in the body becomes "File not found (404)"; the pipeline only logs it (`providers/fshare/host.rs:1276-1278`, `downloader/orchestrator.rs:3408-3413`) | KEEP |
| E4 | Direct link expired mid-download | 403 → re-resolve, at most 3 times (rule 25) | KEEP |
| E5 | Shared client without a per-request timeout | `get_file_info` and the `HEAD` checks can wait the client default of 300 s (`hosts/mod.rs:17`, `providers/fshare/host.rs:1257-1263`, `:1311`) | FIX `suspected` |
| E6 | `/download/get` returns neither a redirect, JSON nor a link | Error "No download URL found…"; the body is not logged, only the JSON keys (`providers/fshare/host.rs:1065-1068`, `:1107-1114`) | KEEP |
| E7 | Folder source API error mid-crawl in `/scan` | Returns the items so far but `total_items: 0` (`providers/fshare/folder.rs:875-882`) | FIX `certain` (DROP with `/scan`) |
| E8 | Depth over 5 | Recorded as an error; the crawl continues (`providers/fshare/folder_cache.rs:683-688`) | KEEP |
| E9 | More than 200 pages | Stops with a warning (`providers/fshare/folder_cache.rs:875-878`) | KEEP |
| E10 | Panics outside tests | `expect` on the season cache lock, URL parsing and the progress lock (`providers/fshare/folder.rs:445`, `:477`, `providers/fshare/folder_cache.rs:1479`, `:1512`, `:192`) | FIX `certain` (new lints deny it) |
| E11 | Concurrent sync requests | The second is refused or reported as already running, 409 for refresh (`providers/fshare/folder.rs:556-569`) | KEEP |
| E12 | TMDB transport error during mapping | Error recorded, no negative cache entry (`providers/fshare/folder_cache.rs:1192-1194`) | KEEP |

## 4. External contracts

Only what the code sends and reads. Host names are as in the code.

| # | Call | Sent | Read | Timeout | Citation |
|---|---|---|---|---|---|
| X1 | `POST download.fsharegroup.site/api/user/login` | JSON `user_email, password` | `code`, `session_id`, `token`, `account_type`, `expire_vip`, `msg` | 10 s | `providers/fshare/host.rs:488-493`, `api/setup/handlers.rs:100` |
| X2 | `POST download.fsharegroup.site/api/user/get` | JSON `session_id` | `code`; for status also the X5 fields | 5 s | `providers/fshare/host.rs:292`, `:1181` |
| X3 | `POST download.fsharegroup.site/int/get` | JSON `session_id, token, url, password` | `error`, `code`, `location` or `url` | 15 s | `providers/fshare/host.rs:1481-1544` |
| X4 | `POST api.fshare.vn/api/user/login` | JSON `app_key, user_email, password`; UA `okhttp/3.6.0` | `code`, `session_id`, `token`; 3xx is followed by hand | 15 s | `providers/fshare/host.rs:571-640` |
| X5 | `GET api.fshare.vn/api/user/get` | Cookie `session_id` | HTTP 200; `email`, `account_type`, `level`, `expire_vip`, `traffic_used` | 5 s | `providers/fshare/host.rs:262-268`, `:1161-1210` |
| X6 | `POST api.fshare.vn/api/session/download` | JSON `token, url`; cookie `session_id` | `location`; 3xx is followed by hand | 15 s | `providers/fshare/host.rs:1381-1451` |
| X7 | `GET` / `POST www.fshare.vn/site/login` | Form, rule 12 | CSRF meta tag, `Set-Cookie`, 302/200 | 15 s | `providers/fshare/host.rs:731-807` |
| X8 | `GET www.fshare.vn/account/profile` | Cookies | 200 valid, 302 invalid | 15 s | `providers/fshare/host.rs:810-888` |
| X9 | `GET` file page, `POST www.fshare.vn/download/get` | Form, rule 24 | 3xx `Location`, or JSON `url/location/download/link`, or an HTML link | 30 s | `providers/fshare/host.rs:979-1105` |
| X10 | `GET www.fshare.vn/api/v3/files/folder` | `linkcode`, `sort=type`, `page`, `per-page`, `token` | JSON `items[]` with `linkcode, name, id, type, size, mimetype, path, modified`, and `_links.next`; or XML with the same tags; for a file, `current.*` and `status` | 15 s | `providers/fshare/folder_cache.rs:1573-1880`, `providers/fshare/host.rs:1257-1285` |
| X11 | `HEAD <direct link>` | none | 2xx means valid | 300 s (client default) | `providers/fshare/host.rs:1311` |
| X12 | `GET www.fshare.vn/` | none | 2xx or 3xx means up | 5 s × 3 | `api/health.rs:245` |
| X13 | `GET <remote source list>` | none | text, at most 1 MiB | 30 s | `providers/fshare/folder_cache.rs:389-413` |

Error codes the code recognises: only `code == 200` as success (X1-X5); a JSON `error` field (X3); `status == 404` (X10). No Fshare-specific error code is mapped. Rate limits: none are read from Fshare. The client side limits itself through rules 8, 28, 37, 38 and 45.

## 5. Data

Settings keys in table `settings`. All values are stored in plaintext (AUDIT R7).

| Key | Holds | Secret | Written at |
|---|---|---|---|
| `fshare_email` | account email | personal data | `providers/fshare/accounts.rs:116-121`, `db/sqlite.rs:3163-3175` |
| `fshare_password` | account password | yes | same |
| `fshare_rank`, `fshare_valid_until` | cached rank and VIP expiry | no | `providers/fshare/host.rs:553-554`, `:668-670`; `providers/fshare/accounts.rs:151-154` |
| `fshare_session` | JSON with API `session_id` and `token` | yes | `providers/fshare/host.rs:1130-1151` |
| `fshare_web_session` | JSON with web cookies and CSRF token | yes | `providers/fshare/host.rs:456-459`, `:936-939` |
| `folder_sources_gist_url` | remote source-list URL | may be private | `providers/fshare/folder.rs:257` |
| `folder_sources_imported_list` | pasted source list; may contain folder `token`s | may be private | `providers/fshare/folder.rs:518-520` |

The config file `[fshare]` section holds `email`, `password` (plaintext secret), `session_id` (never set, only cleared, `providers/fshare/accounts.rs:214`) and `prefer_api2` (`config.rs:45-53`). Env `FSHARE_PREFER_API2` (`config.rs:55-61`). Config `fshare_cache_ttl_secs` has no reader (`config.rs:29-30`, `:39`): DROP.

Folder-cache tables (`db/sqlite.rs:519-571`): `folder_cache_items` (one row per file or folder, keyed by `linkcode`, numbers stored as text), `folder_cache` (FTS5 external-content index with insert, delete and update triggers), `folder_cache_meta` (key/value: `last_sync`, `sync_status`, `sync_generation`, `total_items`, `last_diff_added/removed/changed`, `last_sync_report`, `last_outcome`, `last_error`), `folder_tmdb_map` (linkcode → TMDB id, media type, poster), `folder_tmdb_negative_cache`, `folder_modified_meta` (folder → last `modified`), `folder_cache_media_index` (normalized title, season, episode per item, for the season planner). Task field `fshare_code` survives as a legacy wire field (`downloader/task.rs:213`).

Routes (all JSON; auth and the full route list are in `specs/api-frontend-map.md`):
- `/api/accounts`, and the same router at `/api/providers/fshare/accounts` plus `/validate`, an alias of add (`main.rs:515-516`, `providers/fshare/accounts.rs:15-25`).
- `/api/providers/fshare/{status,setup}` and `/api/setup/fshare` (`providers/mod.rs:11-17`, `api/setup/mod.rs:14`).
- `/api/folder-source/{config,scan,search,search-season,sync,import,refresh,status}` (`main.rs:522`, `providers/fshare/folder.rs:22-33`).
- The frontend calls `/api/accounts`, `/api/setup/fshare` and `folder-source` `config`, `import`, `sync`, `refresh` and `status` (`fe:lib/stores/account.svelte.ts:29`, `fe:lib/stores/setup.svelte.ts:82`, `fe:lib/stores/system.ts:916-950`, `fe:routes/settings/+page.svelte:346`, `:494`, `:511`). It never calls `scan`, `search` or `search-season`.

Tests: 39 in this area. `compatibility.rs` 3 (fake NZB wire format), `folder.rs` 6 (source-URL validation, folder code, XML parsing), `folder_cache.rs` 24 (FTS search, cache replacement, subtree refresh, diff, negative cache, source-list normalisation, query variants; one live test is `#[ignore]` and contains real folder URLs with tokens), `search.rs` 2, `season_search.rs` 4. `host.rs`, `accounts.rs` and the circuit breaker have none. `api/health.rs` has 2 for the ping helpers.

## 6. Open questions

Each with the answer I would choose and why. Nobody is waiting to answer them.

1. **Is `download.fsharegroup.site` still worth calling?** The code says it is down (`providers/fshare/host.rs:4`) and skips it for login by default, but still uses it for revalidation, resolve fallback and setup. My choice: drop it unless the staging check in M2-9 shows it answering, because every path that depends on it fails or falls through slowly.
2. **Keep the web-scraping login and resolver?** They depend on page markup (`csrf-token` meta, form field names). My choice: keep them as the last tier, behind the same error classification as the API, because they are the only path when the API rejects an account (`providers/fshare/host.rs:440`).
3. **Where should the app key live?** My choice: plugin settings with the current value as default, stored as a secret, so it can be rotated without a build. Not verified whether Fshare rotates it.
4. **Password-protected files:** unsupported today (rule 26). My choice: leave unsupported until a user needs it; the form has the field, so it is a small addition later.
5. **Several accounts:** the legacy code supports one (rule 22); the frontend has a switch-account modal (`fe:lib/components/SwitchAccountModal.svelte:127`). My choice: one plugin instance per account, as the plugin registry allows, with the engine choosing an account per acquisition, because quota is per account.
6. **How long is a direct link valid?** The code assumes 6 h (rule 25). My choice: keep 6 h as a setting and rely on the 403 refresh, because the real limit is not documented in the code.
7. **Should a failed folder source keep its old items in a full sync?** The code intends it and fails to (rule 41). My choice: yes, always, because a temporary Fshare error should not empty search results.
8. **TMDB mapping of folder items:** first-result mapping with media type always `tv` (rules 45-46). My choice: map with the year and media type from the parsed name and verify the title, because the mapping filters search results.
9. **Is the season planner (rule 53) worth porting, given nothing calls it?** My choice: port its algorithm and its 4 tests as the Fshare season-pack path of the new search, because it is the only code that covers missing and ambiguous episodes explicitly.
