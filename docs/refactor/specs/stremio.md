# Spec: Stremio add-ons (current behaviour)

Task M0-9, written 2026-11-11. Citations are `path:line` relative to `backend-legacy/src`; `fe:` means `frontend/src`. Tags: `KEEP` (the new code behaves the same), `FIX` (wrong or unfinished; `certain` or `suspected`), `DROP` (not carried over, with the reason).

## 1. Purpose

The user installs Stremio add-ons by URL. For a movie, an episode or a whole season with a known IMDb id, Flasharr asks every enabled add-on for its streams and keeps only those that carry a BitTorrent info hash, as torrent search results.
Stremio is a discovery source only. A grabbed Stremio result is downloaded through the torrent path (`torrent-debrid.md`).

| File | Lines | Role |
|---|---|---|
| `stremio/parser.rs` | 237 | Install URL normalisation, manifest and stream parsing, hint sanitising |
| `stremio/client.rs` | 545 | HTTPS client with address guard, redirect and size limits |
| `stremio/registry.rs` | 278 | Encryption of install URLs (and of TMDB/TVDB keys), key file |
| `stremio/service.rs` | 712 | Fan-out to add-ons with deadlines and limits; season search waves |
| `stremio/season_pack.rs` | 369 | Season plan: group episode files into packs and select |
| `stremio/season_discovery.rs` | 354 | Seed selection (used) and a budgeted discovery algorithm (unused) |
| `api/settings.rs:44-306` | | Add-on settings routes |
| `api/smart_search.rs:938-1027`, `api/smart_search/orchestrator.rs:13-86, 210-392` | | Callers in Smart Search |

## 2. Rules

### 2.1 Installing and managing add-ons

1. An install URL may be `https://…` or `stremio://…`; `stremio://` is rewritten to `https://`. Any other scheme is refused with 400 "HTTPS required" (`stremio/parser.rs:67-79`). KEEP
2. A URL with a user name, a password or no host is refused (`stremio/parser.rs:80-82`). KEEP
3. The path is normalised to end in `/manifest.json`, the fragment is removed and the query string is kept (`stremio/parser.rs:83-87`). KEEP
4. Installing is two calls: preview fetches and validates the manifest and returns it without saving; import fetches it again, validates, encrypts the URL and stores the add-on, returning 201 (`api/settings.rs:72-108`; `fe:lib/components/settings/StremioAddonsSettings.svelte:65,82`). KEEP
5. Manifest validation: `id` and `name` are non-empty, at most 128 characters and free of control characters; `resources` contains `"stream"` as a string or as an object whose `name` is `"stream"`; `types` contains `movie` or `series`. Otherwise 400 "addon must provide movie or series streams" (`api/settings.rs:276-298`). KEEP
6. Stored text is bounded: version 64 characters, description 1,000 (`api/settings.rs:86-87, 261-263`). The logo URL is kept only if it is at most 2,048 bytes and passes the same address guard as requests (rule 25) (`api/settings.rs:265-274`). KEEP
7. Stored stream types are the manifest `types` filtered to `movie` and `series` (`api/settings.rs:116-120`). An add-on is asked only for media types it lists. Rows stored before the `capabilities_known` column existed have unknown types and are asked for both (`stremio/registry.rs:41-46`; `db/sqlite.rs:2929-2932`). KEEP
8. The add-on's identity is the manifest `id`. Installing a second add-on with the same id is refused with 409 "addon already installed" (`db/sqlite.rs:2949-2955`; `api/settings.rs:140-142`). KEEP, see open question 1.
9. At most 16 add-ons; the next import gets 409 "stremio addon limit reached" (`db/sqlite.rs:19, 2956-2960`; `api/settings.rs:143-145`). KEEP
10. A new add-on is enabled and placed last: `sort_order` is the current maximum plus one, inside an immediate transaction (`db/sqlite.rs:2948, 2961-2965`; `api/settings.rs:129-130`). KEEP
11. `credential_present` is true when the URL path has more than one segment, that is anything before `manifest.json` (`api/settings.rs:90, 128`). It is a guess shown in the UI, not a check. KEEP
12. The API returns id, name, version, description, logo, origin (scheme, host and port), `credential_present`, enabled, sort order and stream types. It never returns the install URL (`stremio/registry.rs:21-33`; `api/settings.rs:148-160`). KEEP
13. Refreshing one add-on decrypts its URL, fetches and validates the manifest again, refuses with 502 "addon manifest identity changed" if the id differs, and updates name, version, description, logo and stream types. Enabled flag, order and URL are kept (`api/settings.rs:162-178, 194-224`). KEEP
14. "Refresh all" refreshes add-ons one after another and returns 502 at the first failure; the remaining add-ons are not refreshed (`api/settings.rs:180-192`). FIX certain: one unreachable add-on blocks the others. The current screen refreshes one add-on per call (`fe:lib/components/settings/StremioAddonsSettings.svelte:118`), which hides this.
15. Enable or disable: 204, or 404 for an unknown id (`api/settings.rs:226-237`). KEEP
16. Reordering takes the full list of ids. A missing, extra or repeated id gives 400 "ids must exactly match registry"; the new order is written in one transaction (`db/sqlite.rs:3029-3049`; `api/settings.rs:238-249`). KEEP
17. Delete: 204, or 404 for an unknown id (`api/settings.rs:250-260`; `db/sqlite.rs:3051-3057`). KEEP
18. Every add-on fetch failure in these routes becomes 502 "addon_unavailable", and every internal failure 500 "internal_error". The error itself is discarded without a log line (`api/settings.rs:299-306`). FIX certain: the failure class (DNS, address rejected, timeout, redirect, too large, parse) is lost, so neither the user nor the log says why an install failed.
19. Routes, under the settings router (`api/settings.rs:44-55`) and called by the frontend as `/api/settings/stremio/addons…` (`fe:lib/components/settings/StremioAddonsSettings.svelte:48`): `GET` and `POST /addons`, `POST /addons/preview`, `POST /addons/refresh`, `PUT /addons/reorder`, `PUT /addons/:id/enabled`, `POST` and `DELETE /addons/:id`. Authentication is covered by `settings-auth.md`. KEEP the operations; paths may change.

### 2.2 Secret storage

20. The install URL is encrypted with AES-256-GCM using a random 12-byte nonce and stored as hex of nonce followed by ciphertext in `stremio_addons.encrypted_config_url` (`stremio/registry.rs:68-74, 89-108`; `api/settings.rs:133`). KEEP the protection; the new store is `adr/0006`.
21. The key is read from the environment variable `FLASHARR_ADDON_CONFIG_KEY` (64 hex characters) if set. Otherwise from `<appdata>/data/stremio-addon.key`, created on first use with 32 random bytes written as hex, mode 0600, with a create-or-reread step that is safe against two processes creating it at once (`stremio/registry.rs:52-57, 111-149`). DROP: replaced by the single key of `adr/0006`; the fresh start means no stored value has to be read.
22. The same key also encrypts the TMDB and TVDB API keys, stored in the settings keys `metadata_{provider}_api_key_encrypted` with the scope prefix `metadata:{provider}:api-key`; decrypting with the wrong scope fails (`stremio/registry.rs:75-88`; `api/metadata_settings.rs:77-83, 94-110`). KEEP the scoping idea; the keys themselves belong to `settings-auth.md`.
23. The key is read from disk again on every search and every settings call (`api/smart_search.rs:952`; `api/smart_search/orchestrator.rs:264`; `api/settings.rs:105, 173, 183`). DROP: the new design loads the key once.
24. The decrypted URL is used only for the outgoing request and is never returned or logged (`stremio/service.rs:134-147`). KEEP

### 2.3 HTTP client and address guard

25. Requests go only to `https` URLs without user information, whose host is not `localhost` and, if an IP literal, is public (`stremio/client.rs:124-138`). KEEP
26. The host is resolved first. If there is no address, or any address is not public, the request is refused (`address_rejected`). The HTTP client is then pinned to exactly those addresses, so the connection cannot be redirected by a second DNS answer (`stremio/client.rs:155-166, 186-221, 254-259`). KEEP
27. "Public" excludes, for IPv4: 0/8, 10/8, 100.64/10, 127/8, 169.254/16, 172.16/12, 192.0.0/24, 192.0.2/24, 192.88.99/24, 192.168/16, 198.18/15, 198.51.100/24, 203.0.113/24, 224/4, 240/4. For IPv6 only 2000::/3 is allowed, minus 2001::/32, 2001:2::/48, 2001:10::/28, 2001:20::/28 and 2001:db8::/32. IPv4-mapped IPv6 addresses are checked as IPv4 (`stremio/client.rs:269-316`). KEEP; ARCHITECTURE section 13 asks for one shared guard, so this list must be reconciled with the one in `sources/torrent.rs:172-296` (`torrent-debrid.md`).
28. Redirects are not followed; a 3xx answer is the failure `redirect` (`stremio/client.rs:168-170, 208`). KEEP
29. Each request times out after 10 seconds (`stremio/client.rs:110, 209`). KEEP
30. A response body over 1 MiB is refused, by `Content-Length` and while reading (`stremio/client.rs:12, 172-183`). KEEP
31. Failure classes: `dns`, `address_rejected`, `connect`, `timeout`, `status_4xx`, `status_429`, `status_5xx`, `redirect`, `response_too_large`, `response_read`, `response_parse`, `invalid_url`, `other` (`stremio/client.rs:18-37, 62-84`). `tls` and `invalid_stream` exist but no production code produces them; only a test fake does (`stremio/service.rs:590`). KEEP the classes in use; DROP `tls` and `invalid_stream`.
32. Pinned clients are cached, at most 32, oldest evicted first (`stremio/client.rs:13, 213-217`). A new client object is created for every search and every settings call (`stremio/service.rs:100-106`; `api/settings.rs:77, 99, 174, 184`), so the cache only lives for one search. KEEP

### 2.4 Requests to an add-on

33. Manifest: `GET` the install URL, parse JSON. Fields read: `id`, `name`, `version`, `description`, `logo`, `resources`, `types`. Everything else is ignored (`stremio/client.rs:226-229`; `stremio/parser.rs:4-19`). KEEP
34. Streams: the install URL with `manifest.json` and any trailing `/` removed from the path, then `/stream/{type}/{id}.json`, keeping the query string. A movie uses `movie/{imdb}`, an episode `series/{imdb}:{season}:{episode}` (`stremio/client.rs:230-252`; tested at `stremio/client.rs:414-442`). KEEP
35. Only IMDb ids are used, taken from TMDB external ids: movie (`api/smart_search.rs:1260-1271`), episode (`api/smart_search.rs:1969-1985`), season (`api/smart_search/orchestrator.rs:221-228`). Without an IMDb id, Stremio is skipped and reported as "unavailable" with "Stremio identity unavailable" (`api/smart_search.rs:943-951, 518-532`). KEEP
36. Free-text search never asks Stremio (`api/search.rs:913-920`). KEEP
37. The manifest's `idPrefixes` and per-resource types are not read, so every add-on whose stored types match is asked with an IMDb id (`stremio/parser.rs:4-19`; `api/settings.rs:282-290`). FIX suspected: an add-on that declares other id kinds is still asked. Whether any installed add-on is affected is not known.

### 2.5 Parsing streams

38. The response is `{"streams": [...]}`; a missing `streams` field means no streams. Invalid JSON is `response_parse` (`stremio/parser.rs:51-55, 90-91`; `stremio/client.rs:250-251`). KEEP
39. A stream is kept only if `infoHash`, lowercased, is 40 hexadecimal or 32 base32 characters (`stremio/parser.rs:43-49, 95-97`). Streams with only a `url` are dropped. KEEP
40. A base32 hash stays base32 and is not converted to hexadecimal (`stremio/parser.rs:96-98`). FIX suspected: the same torrent in hex from one add-on and base32 from another becomes two season-plan packs (`api/smart_search/orchestrator.rs:299-305`; `stremio/season_pack.rs:120-125`). The search dedupe does normalise it (`sources/search.rs:234-237`; `torrent/info_hash.rs:12-30`).
41. `fileIdx` is kept as given (`stremio/parser.rs:99`). Its meaning for file selection is in `torrent-debrid.md` (`debrid/selection.rs:191-212`). KEEP
42. `sources` (the stream's tracker list) is dropped (`stremio/parser.rs:26-27, 100`). KEEP, see open question 2.
43. Of `behaviorHints`, only these survive: `filename` and `bingeGroup` when they are strings of at most 256 bytes, without control characters, and not containing `://`, `magnet:`, `token=`, `key=`, `password=` or `credential` (case-insensitive); and `videoSize` up to 2^50 (`stremio/parser.rs:107-140`). KEEP
44. The stream's `name`, `title` and `description` are not read (`stremio/parser.rs:56-65`). A result's name is `behaviorHints.filename`, or the literal "Stremio stream" (`api/smart_search.rs:986-991`; `api/smart_search/orchestrator.rs:16-21`). FIX suspected: results without a filename all appear as "Stremio stream" and cannot be parsed for quality, season or episode. This fits the user's complaint about confusing results. See open question 3.
45. Size is `videoSize` or 0; seeders and leechers are empty; score is 0 (`api/smart_search.rs:992-1009`). KEEP, noting that seed counts cannot be used to rank these rows.

### 2.6 Asking the add-ons for one search

46. Add-ons are read from the database ordered by `sort_order`, then id, and filtered to enabled add-ons that support the media type (`db/sqlite.rs:2916`; `stremio/service.rs:118-127, 309-312`). KEEP
47. At most 4 add-ons are asked at once per search (`stremio/service.rs:17, 318-326`). KEEP
48. At most 2 requests run at once per add-on id, across the whole process (`stremio/service.rs:22, 25-43, 133`). KEEP
49. Each add-on has 10 seconds (`stremio/service.rs:20, 322`). The whole fan-out has 12 seconds, or less if the caller's deadline is sooner (`stremio/service.rs:21, 128-130, 331-336`). KEEP
50. Waiting for the per-add-on slot of rule 48 happens inside the 10-second limit of rule 49 (`stremio/service.rs:318-324` wrapping `:133`). FIX suspected: in season search (rule 63) six episode searches compete for two slots per add-on, so later episodes can time out while waiting, not because the add-on is slow.
51. Each add-on gets a status: `healthy`; `degraded` with a failure class; or `timeout`. Add-ons still running at the overall deadline are reported as `timeout` with elapsed time equal to the deadline, and anything they return later is lost (`stremio/service.rs:341-354, 360-397`). KEEP
52. Results are ordered by add-on order, then in the order the add-on returned them. The service does not remove duplicates (`stremio/service.rs:355-356`). KEEP
53. A database error makes the whole Stremio part "unavailable" with "Stremio search unavailable" (`stremio/service.rs:122-127`; `api/smart_search.rs:970-977`). KEEP
54. There is no cache of manifests or stream responses and no retry anywhere in `stremio/`. KEEP
55. Summary state per search: no add-ons → `unavailable` "Stremio has no available addons"; none healthy → `unavailable`; some failed → `partial`; none failed and no results → `no_results`; otherwise `ok` (`api/smart_search.rs:493-510`). KEEP
56. The add-on list sent to the UI is capped at 64 entries, with ids and names cut to 128 characters; a failure class is shown only for unhealthy add-ons. Telemetry counts add-ons per health and per failure class (`api/smart_search.rs:444-491`). KEEP

### 2.7 Inside Smart Search (the boundary with `search.md`)

57. Stremio and Prowlarr run at the same time, but their results are joined before anything is returned, so Stremio rows wait for Prowlarr, which may take up to 20 seconds (`api/smart_search.rs:694-715`). FIX suspected, cross-reference `search.md`: results held back until the slowest source finishes is part of "results arrive slowly or all at once".
58. The IMDb id is looked up from TMDB, and awaited, before the torrent search starts (`api/smart_search.rs:1260-1272, 1969-1975`). KEEP
59. Merging: Prowlarr rows first, then Stremio rows whose dedupe key has not been seen (`api/smart_search.rs:819-864`). For a row with a hash the key is `torrent:hash:{hash}:{fileIdx}` (`sources/search.rs:244-249`). Prowlarr rows are built without a file index (`api/search.rs:2277` in `parse_prowlarr_json_items_with_diagnostics`, `:2389` in `parse_torznab_item`) while Stremio rows usually carry one. FIX suspected: the same torrent then gets two keys and is listed twice, against the intent stated in the comment at `api/smart_search.rs:858-859`.
60. A Stremio row carries `result_source: "torrent"`, `provider: "stremio"`, an empty `url`, no `download_ref`, the info hash, `fileIdx` and the sanitised hints (`api/smart_search.rs:992-1015`). On grab, source `torrent` with provider `stremio` is dispatched as a torrent (`sources/model.rs:63-79`); the kind `stremio` on its own is refused as "discovery state, not a download source" (`sources/mod.rs:38-41`). The torrent path builds a magnet from the hash and the file name (`sources/torrent.rs:12-20, 657`). KEEP; the rest is in `torrent-debrid.md`.

### 2.8 Season search

61. For a season search, the season plan runs next to the regular TV search (`api/smart_search/orchestrator.rs:660-686`). Targets are the TMDB season's episodes with an air date on or before today; every target is marked monitored and missing (`api/smart_search/orchestrator.rs:229-260`). KEEP, see open question 4.
62. The first wave asks for the first, middle and last target episode (`stremio/season_discovery.rs:57-66`; `stremio/service.rs:164`). KEEP
63. Each wave asks for up to 6 episodes at once, each as a full search of rule 46 to 56 (`stremio/service.rs:19, 170-181, 273-287`). KEEP
64. An episode counts as covered by a release (add-on, hash, binge group) only if one of its streams has a `fileIdx` and a filename that parses to this season and that episode. A release that maps one episode to two files, or one file to two episodes, is ambiguous and excluded as a whole (`stremio/service.rs:218-271`; parser at `api/smart_search/orchestrator.rs:81-86`). KEEP
65. The next wave takes up to 6 targets that are neither covered nor asked yet; the search stops when all are covered or none is left. There is no overall deadline, and a failed search counts as empty (`stremio/service.rs:156, 178, 184-197`). FIX suspected: each wave can take 12 seconds, so a season of n episodes can take 12 × (1 + ⌈(n − 3) / 6⌉) seconds (inference by arithmetic; 24 episodes give 60 seconds) against a season budget of 45 seconds (`api/smart_search/orchestrator.rs:660-665`). A plan that misses the budget is discarded and reported as `AddonUnavailable` (`api/smart_search/orchestrator.rs:686-689`), which misstates the cause.
66. Season candidates are built from every streamed item with a parsed episode, without duplicates per (add-on, hash, binge group, episode, file index). The flags `identity_match`, `mapping_match`, `provider_allowed` and `quality_language_match` are always true, `cached` is always false, `quality_score` is always 0 and size is `videoSize` (`api/smart_search/orchestrator.rs:285-329`). FIX certain: with these constant inputs, pack ranking (`stremio/season_pack.rs:151-159`) reduces to episodes covered, then consistency, then the smaller pack first. Quality is never considered.
67. `manifest_position` is the item's index in the combined result list of one episode search, not a file position in the torrent (`api/smart_search/orchestrator.rs:293, 318`). It is copied into the plan and read by nothing (`stremio/season_pack.rs:42-46`; no reader under `fe:`). DROP
68. Only the "consistent" mode is used (`api/smart_search/orchestrator.rs:345-350`): it selects every episode file of the top-ranked pack; episodes outside that pack stay unselected and coverage is `partial` (`stremio/season_pack.rs:184-188, 211-219`). Pack identity includes the add-on id, so one torrent from two add-ons is two packs (`stremio/season_pack.rs:120-125`). Any conflict inside a pack cancels all selections and sets coverage `ambiguous` (`stremio/season_pack.rs:138-145, 162, 211-212`). KEEP, see open question 5.
69. The "fast" and "manual" plan modes are used only by tests (`stremio/season_pack.rs:164-208`; the only production caller passes `Consistent` at `api/smart_search/orchestrator.rs:348`). DROP as unused code.
70. `season_discovery::discover` (request budget, manifest inspector, stop reasons) has no production caller; only `representative_seeds` is used (`stremio/season_discovery.rs:72-187`; `stremio/service.rs:164`). DROP as unused code.
71. The plan's `discovery_status` is "complete" only if every target was covered and no add-on was unhealthy in any wave; otherwise "degraded" (`api/smart_search/orchestrator.rs:351-354`). KEEP
72. The season result shown in the UI lists, per TMDB episode that has files, the episode's name, overview, air date and still, with its files; the `packages` list is empty (`api/smart_search/orchestrator.rs:361-381`). KEEP

## 3. Edge cases and error handling

1. The hex decoder slices the string by byte position, so a key containing a non-ASCII character can panic instead of returning an error (`stremio/registry.rs:161-169`). FIX certain; the input is the operator's key file or environment variable.
2. If an add-on's URL cannot be decrypted during a search, that add-on is reported `degraded` with class `invalid_url`, and nothing is logged (`stremio/service.rs:135-147`). KEEP the soft failure; the class misdescribes the cause.
3. `stremio://` is detected on the parsed scheme but removed from the raw input with a case-sensitive prefix match (`stremio/parser.rs:69-75`). `STREMIO://host/…` therefore produces a malformed `https://` URL and is refused. FIX suspected (edge case).
4. A manifest without `id` or `name` fails to parse and gives 502 (`stremio/parser.rs:6-8`; `api/settings.rs:81, 303-306`). KEEP
5. With no add-ons installed, a search succeeds with no rows and the state "Stremio has no available addons" (`stremio/service.rs:569-574`; `api/smart_search.rs:504`). KEEP
6. The telemetry code calls `unwrap` outside tests when turning enum values into strings (`api/smart_search.rs:475-486`). Inference: it cannot fail for these enums. DROP the pattern; the new code denies `unwrap` outside tests.
7. The add-on logo is loaded by the browser straight from the add-on's host, with `referrerpolicy="no-referrer"` (`fe:lib/components/settings/StremioAddonsSettings.svelte:255-256`). KEEP
8. A failed episode search in season mode is silently treated as empty (`stremio/service.rs:178`), so the coverage numbers do not show that a wave failed. KEEP the soft failure; the add-on health counts of rule 71 still show it.

## 4. External contracts

Only what the code shows. Nothing here was checked against Stremio documentation.

| Call | Request | Response fields read | Limits |
|---|---|---|---|
| Manifest | `GET {install URL}` ending in `/manifest.json`, query kept | `id`, `name` (required); `version`, `description`, `logo`, `resources`, `types` (optional) | HTTPS only, public addresses, no redirects, 10 s, 1 MiB |
| Movie streams | `GET {base}/stream/movie/{imdb}.json` | `streams[].infoHash`, `fileIdx`, `sources`, `behaviorHints.filename`, `.bingeGroup`, `.videoSize` | Same; 2 per add-on at once; 10 s per add-on, 12 s per search |
| Episode streams | `GET {base}/stream/series/{imdb}:{season}:{episode}.json` | Same | Same |

No authentication header is sent. Whatever credentials an add-on needs are part of its install URL path or query (rule 11).

## 5. Data

Table `stremio_addons` (`db/sqlite.rs:475-492`):

| Column | Meaning |
|---|---|
| `id` (primary key) | Manifest id |
| `name`, `version`, `description`, `logo` | From the manifest, bounded (rule 6) |
| `origin` | Scheme, host and port of the install URL |
| `encrypted_config_url` | **Secret:** the install URL, which can carry the add-on's configuration and tokens in its path or query. Encrypted (rule 20) |
| `credential_present` | Rule 11 |
| `enabled`, `sort_order` (unique index) | Rules 10, 15, 16 |
| `stream_types` (JSON), `capabilities_known` | Rule 7 |
| `created_at`, `updated_at` | Unix seconds |

Other secrets and settings: the key of rule 21 (environment variable `FLASHARR_ADDON_CONFIG_KEY` or the file `<appdata>/data/stremio-addon.key`; `<appdata>` from `FLASHARR_APPDATA_DIR`, `config.rs:130-132`), and the TMDB and TVDB keys of rule 22. Stremio itself has no settings keys.

## 6. Open questions

Each with the answer I would choose. Nobody is waiting to answer them.

1. **Same add-on twice?** Rule 8 refuses a second install with the same manifest id, so the same add-on cannot be installed with two configurations. Answer: allow it, because the identity of an installed add-on should be the installation, not the manifest id.
2. **Trackers.** Rule 42 drops the stream's tracker list, and the magnet is built from the hash and file name alone (rule 60). Inference, not checked: a magnet without trackers depends on DHT and peer exchange to find peers. Answer: keep trackers out of API responses but keep them on the server and add them to the magnet.
3. **Release names.** Rule 44 ignores `name` and `title`. What the user's add-ons put in those fields is not known from the code. Answer: when `filename` is missing, use `title` after the same sanitising as rule 43, then check on staging with the real add-ons.
4. **Which episodes a season search targets.** Rule 61 targets every aired episode, whatever the library holds. Answer: keep it for the UI path, where the user picks each time; Sonarr's own search decides for the automatic path.
5. **Gaps in the season plan.** Rule 68 leaves episodes outside the best pack unselected. Answer: show the gaps per episode and let the user pick another file, which matches "I pick each time".
6. **Limit of 16 add-ons** (rule 9). Answer: keep a limit; 16 is enough.
7. Whether `fileIdx` reaches qBittorrent and TorBox when a Stremio row is grabbed is answered in `torrent-debrid.md`.

## Appendix: tests

| File | Tests | What they cover |
|---|---|---|
| `stremio/client.rs` | 8 | Failure classes (429, 5xx, redirect, timeout, parse, too large); pinned-client cache; manifest, movie and series paths against a local server; chunked oversize; private resolved addresses; scheme and user-info refusal; mixed DNS answers; pinned addresses passed through (`:352-545`) |
| `stremio/parser.rs` | 6 | `stremio://` normalisation; optional logo; only hash streams survive; hint bounds and unknown fields; tokens and URLs never serialised; hex and base32 hashes (`:145-236`) |
| `stremio/registry.rs` | 6 | Capability filter; encryption round trip; tampered, wrong-key and malformed ciphertext; bad keys; scoped secrets; key file created once and reused (`:192-277`) |
| `stremio/service.rs` | 13 | Coverage evidence and conflicts; per-add-on limit; episode scheduler order; empty registry; soft failure and order; overall deadline; concurrency cap of 4; provenance on results (`:462-712`) |
| `stremio/season_pack.rs` | 5 | Pack grouping; distinct add-on ids; ambiguity; manual mode; target filters and gates (`:275-369`) |
| `stremio/season_discovery.rs` | 4 | Seed choice; the unused `discover` (rule 70) (`:287-354`) |
| `db/sqlite.rs` | 4 | CRUD and reorder; limit; concurrent inserts; legacy capability rows (`:3943, 3981, 4000, 4040`) |
| `api/smart_search/orchestrator.rs` | several of its 14 | Episode parsing from file names (`:1127-1131`); Stremio rows and source state (`:1051, 1092`) |

Two tests assert nothing about the code. `synthetic_51_by_4_benchmark_reports_exact_calls_and_waves` compares literal numbers after one real assertion (`stremio/service.rs:468-473`), and `nine_episode_season_uses_seed_wave_plus_one_fill_wave` checks arithmetic on a constant (`stremio/service.rs:494-497`). FIX certain: neither test exercises the wave scheduling it names. Port the real assertions; do not port these.
