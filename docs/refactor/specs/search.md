# Spec: search (legacy behaviour)

Written in task M0-9 on 2026-11-11 from `backend-legacy/src` on branch `v2`. Citations are `path:line` relative to `backend-legacy/src`; `fe:` paths are relative to `frontend/src`. The Fshare folder cache, the Prowlarr download-reference store, TorBox, Stremio and the Newznab emulation have their own specs; this one stops where search calls them.

## 1. Purpose

Search turns "this movie / this episode / this season" (or free text) into a list of downloadable releases from Fshare's folder cache, Prowlarr, and Stremio add-ons, marked when TorBox already has them cached.
It resolves the media's identity (TMDB, TVDB, Sonarr), builds queries, fans out with deadlines, parses and scores release names, dedupes, groups and orders.
The frontend uses only `POST /api/search/smart`. The Newznab emulation runs the same code path.

Legacy terms against ARCHITECTURE section 3: a result row (`SearchResult`, `MultiSearchResult`, `ProviderSearchResult`, `SmartSearchResult`, `CanonicalSearchResult`) is a `ReleaseCandidate`; `download_ref`, `info_hash`, `url` and `file_idx` together are its `Locator`; the request intent is a `Target` on a `MediaRef`.

## 2. Rules

### 2.1 Endpoints and admission

1. `/api/search` is mounted outside the protected router: no login needed. `main.rs:540`. **FIX** (certain): AUDIT R5; anyone on the network can run searches with the stored Prowlarr, TMDB and TorBox credentials.
2. Routes: `GET /` and `GET /enhanced` (Fshare folder search), `GET /multi` (Fshare + Prowlarr free text), `POST /smart` (Smart Search). `api/search.rs:58`. `/`, `/enhanced` and `/multi` have no caller in the frontend or the backend (only `fe:lib/components/SmartSearchModal.svelte:115` and `fe:lib/components/smart-search/resultUtils.ts:6` call `/smart`). **DROP** (`/`, `/enhanced`, `/multi`): unused. **KEEP** (`/smart`).
3. All four routes share one semaphore of 4 permits; a fifth concurrent request gets `429 {"error":"search_busy"}` with `Retry-After: 1` at once, without queueing. `api/search.rs:19-38`, `:48-56`. **KEEP** the bound; the Newznab emulation calls the search service directly (`api/indexer.rs:1039`, `:1140`) and is not counted.
4. A Smart Search request is answered with one JSON document after every source has finished or the deadline passed. Nothing is sent before that. `api/smart_search/orchestrator.rs:656-770`, `:772-786`. **FIX** (certain): this is why results "arrive slowly or all at once"; the wait is up to 30 s, or 45 s for a season.

### 2.2 Request and intents

5. Smart Search body with `mode` is the explicit contract: `mode=season` needs `season` and must not have `episode`; `mode=target` needs `kind=movie`, or `kind=episode` with `season` and `episode`. `title` (or `seriesTitle`) is required, at most 256 characters. `tmdbId`/`tmdb_id`, `tvdbId`/`tvdb_id`, `year` are optional and may be numbers or strings. `api/smart_search/types.rs:274-353`, `:396-416`. **KEEP**.
6. Without `mode` the legacy contract applies: any `type` other than `"tv"` is a movie; `tv` with season and episode is an episode; `tv` with season only is a season; `tv` without season is a 400. The response gets `Deprecation: true` and `X-Flasharr-SmartSearch-Compat: legacy`. `api/smart_search/types.rs:355-393`; `api/smart_search/orchestrator.rs:776-785`. **DROP**: the frontend sends `mode` (`fe:lib/components/SmartSearchModal.svelte:115-130`); the Newznab emulation builds its intent in code.
7. Three intents: `Season`, `TargetMovie`, `TargetEpisode` (`api/smart_search/types.rs:22-44`). A fourth, free text, exists only for torrents (`TorrentSearchIntent::FreeText`, `api/search.rs:1278-1295`) and is used by `/multi` and by a TV request with neither season nor episode (`api/smart_search.rs:1986-1999`). **KEEP** the three; **DROP** free text with `/multi`.
8. Validation errors are `400 {"error":"<message>"}`. `api/smart_search/types.rs:197-205`. **KEEP** the checks; the error shape changes with the new API conventions.

### 2.3 Identity and enrichment (before any source is queried)

9. A TV intent without `tmdbId` resolves one from the title through TMDB before anything else, bounded by the overall deadline. `api/smart_search/orchestrator.rs:628-654`. **KEEP**.
10. TV handler, in sequence: TMDB id from title if still missing (`api/smart_search.rs:1681`), TVDB id from TMDB external ids (`:1697`), an episode index from TVDB, falling back to Sonarr (`:1727-1731`), TVDB enrichment (`:1760`), TMDB enrichment (`:1775`), then IMDb id from TMDB (`:1970`). Only then do the sources start (`:2010`). **FIX** (certain): up to six remote calls run one after another before any source query starts; each is bounded only by the overall deadline and the 15 s client timeout (`main.rs:403`).
11. Movie handler: TMDB enrichment (`api/smart_search.rs:1168`), then IMDb id (`:1262`), then sources (`:1285`). Same **FIX** as rule 10, two calls.
12. Sonarr fallback for the episode index fetches every series from Sonarr, then the episodes of the matching one, on every search that lacks a TVDB index. `api/smart_search.rs:1617-1638`. **FIX** (suspected): cost grows with the library.
13. The episode index numbers TVDB episodes 1..n in (season, episode) order, ignoring season 0, and that position is the "absolute" number. `api/smart_search.rs:1500-1523`. **KEEP**; tested by `tvdb_absolute_mapping_uses_inferred_flat_season_only`.
14. Enrichment yields: official title, original name, VN titles, original-language titles (by country of the original language, `api/smart_search.rs:2497-2512`), US titles, and `all_aliases` (all of those plus other countries). Builders: `api/smart_search.rs:2517`, `:2603`, `:2644`, `:2704`. TVDB is primary for TV; TMDB fills gaps (`:2603`). **KEEP**.
15. The enrichment is cached 24 h per id (`main.rs:397-400`) even when it failed: the TV path caches the request-title fallback (`api/smart_search.rs:1794-1815`), and the movie path caches whatever `get_movie_enrichment` returns, which is an empty default when TMDB fails (`api/smart_search.rs:1176`; `services/tmdb_service.rs:288-296`). **FIX** (certain): one TMDB/TVDB outage removes VN and alias queries for that title for a day.

### 2.4 Query building

16. Movie Fshare queries, deduped case-insensitively: core title + year, core title, each VN title with and without diacritics, original-language titles, original name, US titles that differ from the official one. `api/smart_search.rs:1196-1243`. **KEEP**.
17. TV Fshare queries: `"{core} {year} S{ss}E{ee}"` (or `Season {s}`); then for the request title, the official title and every alias: `S{ss}E{ee}`, `E{ee}`, and `E{absolute}`; for a season `Season {s}` and `S{ss}`; for a season search also `E{absolute}` for every episode of the season; then VN, original-language, original-name and US titles. `api/smart_search.rs:1866-1940`. **KEEP**.
18. Each Fshare query is expanded into spelling variants (`S01E02`, `S1E2`, `S01 E02`, `Season 1 Episode 2`, `Episode 2`, `E02`, ...) by `providers/fshare/folder_cache.rs:1882`; variants are deduped and capped at 32 jobs in total. `api/smart_search.rs:111-127`. **KEEP**; the variant list belongs to `specs/fshare.md`.
19. Per-query Fshare limit is 20, or 200 for a season search or when variants exist. `api/smart_search.rs:35-55`. **KEEP**.
20. Prowlarr identity lanes use the raw request title as `query`. The alias list for the text fallback is: raw title, official title, then the Fshare queries, at most 8. `api/smart_search.rs:539-554`, `:693-711`. **KEEP**.
21. Stremio needs an IMDb id: a movie query, or a series query only when season and episode are both known. A season search uses the separate season plan (rule 52). `api/smart_search.rs:1269-1271`, `:1976-1985`. **KEEP**.

### 2.5 Fan-out and deadlines

22. Overall deadline: 30 s for movie and episode, 45 s for season. `api/smart_search/orchestrator.rs:660-665`. **KEEP** as an upper bound.

| Work | Concurrency | Bound | Cite |
|---|---|---|---|
| Fshare folder-cache queries | 4 at a time, max 32 jobs | overall deadline; unfinished jobs → state `partial` | `api/smart_search.rs:134-164`, `:565-576` |
| Prowlarr, all lanes | 4 at a time, max 15 lane jobs + 1 text job | `min(overall, now + 20 s)`; 10 s per job | `api/smart_search.rs:694-695`; `api/search.rs:1831`, `:1847`, `:1952` |
| Prowlarr alias fallback | one at a time, stops at first non-empty, ≤ 8, total plan < 16 | 10 s each, Prowlarr deadline | `api/search.rs:1853-1880` |
| Prowlarr download-ref → info hash | 3 | Prowlarr deadline | `api/search.rs:1142-1229` |
| `.torrent` inspection | 3, top 10 by seeders | overall deadline | `api/search.rs:462-645`; `api/smart_search.rs:777` |
| Stremio add-ons | in `stremio/` | overall deadline | `api/smart_search.rs:712` |
| Season plan (Stremio, season only) | parallel to everything above | abandoned at the overall deadline | `api/smart_search/orchestrator.rs:399-427`, `:686` |
| TorBox cache check | after everything else | what is left of the overall deadline | `api/smart_search/orchestrator.rs:714` |

23. Fshare and the torrent branch (Prowlarr and Stremio in parallel) run in parallel. `api/smart_search.rs:1285`, `:715`, `:2010`. **KEEP**.
24. The whole handler (movie or TV) is one future raced against the overall deadline. If it has not returned by then, everything it found is discarded and the response is empty, with only `fshare: partial, "Smart Search request timed out"`; the other source states are lost. `api/smart_search/orchestrator.rs:399-427`, `:686-693`, `:591-626`. The handler's inner steps use the same deadline, so they end at the deadline and the race is close. **FIX** (certain that results are discarded; suspected that it happens in practice).
25. TorBox gets only the time left after the handler, often none. `api/smart_search/orchestrator.rs:714`. **FIX** (suspected): the cache status the user wants is the step most likely to be cut.
26. A failed source never fails the request. Each source reports a state: `ok`, `partial`, `unavailable`, `disabled`, `no_results`, and for the season plan `identity_unavailable`, `registry_unavailable`, `no_targets`. `api/smart_search.rs:556-635`, `:493-510`; `api/smart_search/orchestrator.rs:107-121`. **KEEP**.
27. Torrent state: `unavailable` if no Prowlarr request succeeded, `partial` if some failed or timed out, else `ok`, with counts in `telemetry`. `api/smart_search.rs:873-904`. **KEEP**.

### 2.6 Prowlarr search

28. Prowlarr is searched only when `prowlarr_enabled` is true and `prowlarr_api_key` is non-empty. `api/smart_search.rs:678-692`, `:518-533`. **KEEP**.
29. Indexers come from `GET /api/v1/indexer`, keeping those with `enable` and protocol `torrent`. `api/search.rs:2001-2018`. **KEEP**.
30. Lanes: movie → `type=movie` with tmdb and imdb ids; season → `type=tvsearch` with tvdb, imdb, season; episode → two lanes, the episode lane and the season lane (so season packs are found); free text → `type=search`. `api/search.rs:1396-1455`. An indexer gets a lane only if it lists parameters for that type and supports `season`/`ep` when used; ids it does not support are removed. `api/search.rs:1909-1931`. **KEEP**.
31. Every (lane, indexer) pair sends the same request to Prowlarr's aggregate `GET /api/v1/search` (no indexer filter): the indexer argument is ignored. `api/search.rs:1944-1956`, `:2047-2075`. With N indexers this is N identical requests, each searching all indexers, deduped afterwards. **FIX** (certain): wasted requests and a likely cause of slow torrent search. The per-indexer Newznab path that would use the indexer exists but is never called. `api/search.rs:2077-2095`.
32. A free-text job `type=search&query=<raw title>` is always added beside the identity lanes. `api/search.rs:1840-1845`. **KEEP**.
33. Text aliases run only when no indexer supports the lanes or every lane returned nothing. `api/search.rs:1849-1880`. **KEEP**.
34. Free-text intent: queries one after another (≤ 8, 10 s each), stops at the first query with results. `api/search.rs:1756-1784`, `:1672-1712`. **KEEP** for the Newznab emulation's text search, if it uses this; it does not call it today.
35. Limit per request: `min(requested, prowlarr_limit)`, requested is 100 for Smart Search (`api/smart_search.rs:2483-2488`); categories from `prowlarr_categories`. `api/search.rs:1966-2000`. **KEEP**.
36. Responses over 4 MiB are rejected, declared or streamed. `api/search.rs:2097-2119`. **KEEP**.
37. Every result's raw download URL is replaced by a random `download_ref` (UUID) held in `torrent_download_refs` for 30 min; the browser never sees the URL. `api/search.rs:2160-2177`; `main.rs:423-426`. **KEEP**; details in `specs/torrent-debrid.md`.
38. Results without an info hash have it resolved from their download reference (3 at a time, cached 24 h in `torrent_info_hashes`); a row with neither hash nor reference is dropped. `api/search.rs:1142-1229`; `main.rs:427-430`. **KEEP**.

### 2.7 Release-name parsing

39. Every name goes through `smart_parse` (tokenize, classify, context fixes, title boundary, media type). `utils/smart_tokenizer.rs:692`, `:933`. **KEEP**; ported with its tests.
40. A second parser, `FilenameParser`, is used by the folder-cache indexer, the duplicate detector and `extract_core_title`, and has its own quality score with different weights (VietSub +10 against +80; a +5 bit-depth bonus). `utils/parser.rs:107-180` against `utils/smart_tokenizer.rs:108-195`. The folder-cache identity filter (rule 44) uses season, episode and year from this parser, while scoring uses `smart_parse`. **FIX** (certain): two parsers can disagree about the same file.
41. Prowlarr `media_type` is `tv` when the parsed name is a show **or the query contains both the letters `s` and `e`**. `api/search.rs:2294`, `:2406`. **FIX** (certain): almost any English title is labelled `tv`.
42. Badges: `dolby_vision` is any name containing `dv` (so `DVDRip` counts), `hdr` any name containing `hdr`. `utils/title_matcher.rs:485-492`. **FIX** (certain): wrong badges; the parser's own `dolby_vision` flag (in `quality_attrs`) can disagree.

### 2.8 Matching and scoring

43. Title similarity (`utils/title_matcher.rs:219-349`): franchise conflict list → 0, invalid (`:9-114`, `:196-210`); equal normalized core titles → 1.0 `exact`; all keywords present → `0.95 − 0.02 × extra words`, floor 0.75, `all_keywords`; ≥ 70 % of keywords and ≥ 2 in common → `ratio × 0.85`, valid, `keyword_overlap`; otherwise `ratio × 0.5`, invalid. A valid match against an alias scores 1.0, `alias`. Vietnamese diacritics are folded first (`:454-483`). **KEEP**.
44. Fshare folder items are rejected when a known tmdb id, media type, year (±1), season or episode conflicts; unknown values pass. `api/smart_search.rs:74-109`. **KEEP**.
45. Match score (`utils/unified_scorer.rs:5-55`): similarity × 0.70 (movie) or × 0.85 (TV); movie year +0.20 same, +0.15 ±1, +0.08 ±2; TV +0.05 same year; +0.10 if an alias appears in the name; capped at 1.0. Valid at ≥ 0.65 movie, ≥ 0.55 TV (`:58-64`). **KEEP**.
46. Movie filter: similarity valid, match score valid, year within ±1, and names containing `s01e`, `s02e`, `s03e`, ` season ` or ` episode ` need ≥ 0.80. Only the top 100 by match score are evaluated. `api/smart_search.rs:1317-1388`. **KEEP**; the hard-coded `s01e`–`s03e` is **FIX** (certain): S04 and later are not caught.
47. TV filter: for an episode, the parsed (absolute-mapped) season and episode must equal the request, and a name without both is rejected; for a season, the parsed season must match and archives (`.rar`, `.zip`) and episode 0 are rejected. Then similarity valid and match score ≥ 0.55. All results are evaluated. `api/smart_search.rs:2079-2148`, `:1586-1609`. **KEEP**; see rule 53 for what this does to packs.
48. Quality score (`utils/smart_tokenizer.rs:108-151`): source × resolution table from Remux 2160p 180 down to CAM 10, default 20; an unknown source counts as WEBRip. Custom score (`:153-187`): Dolby Vision +50 else HDR +30; VietDub +100 else VietSub +80; x265/HEVC +10; Atmos 15, TrueHD 12, DTS-HD 10, DD+ 5. `total_score` = sum; `normalized_score` = total / 300. **KEEP**.
49. Inspection score for Prowlarr rows whose `.torrent` was read: +1000 when the files prove the target (episode present; season: more than one episode, all of the target season; movie: classified as a movie), −250 when they prove otherwise, 0 when not inspected or free text. `api/search.rs:1297-1345`. **KEEP**.
50. `/` and `/enhanced` use a different score: matched keywords × 10 + similarity × 50 + quality + 5 × size in GiB (max 10), −100 if similarity < 0.3 or the season differs. `api/search.rs:716-727`. **DROP** with the routes.

### 2.9 Dedupe

51. Several dedupe keys exist: Prowlarr across lanes by info hash, else lowercase name + size (`api/search.rs:1500-1513`); Smart Search pool by `CanonicalSearchResult::dedupe_key`: `torrent:hash:<hash>:<file_idx>`, else `<source>:ref:<download_ref>`, else source + indexer + title + size (`sources/search.rs:244-262`; `api/smart_search.rs:418-428`); Fshare by link code (`api/smart_search.rs:186-194`); Fshare rows fail canonical validation and fall back to `invalid:<fcode>` (`sources/search.rs:229-242`). When the same torrent comes from Prowlarr and Stremio, the Prowlarr row is kept because it carries a download reference. `api/smart_search.rs:856-864`. **KEEP** the hash-and-file identity and the Prowlarr preference; the number of separate keys is noted in section 2.13.

### 2.10 Grouping and ordering

52. Movie: rows are sorted by `smart_result_order` (inspection score, then match type `alias` < `exact` < `fuzzy`/`keyword_overlap`/`tv_match` < other, then seeders, then quality total, then name and hash; `api/smart_search.rs:1064-1079`), then grouped by quality name `"<Source>-<Resolution>"` (`utils/smart_tokenizer.rs:98-106`). Groups are ordered by their best quality total, files inside by quality total. `utils/title_matcher.rs:423-444`. **FIX** (certain):
    - the grouping re-sorts by quality, so the inspection and match-type order survives only as a tie-break;
    - groups come from a `HashMap`, so groups with the same best score come out in a random order on each request;
    - movie match types are `exact`, `high_confidence`, `valid` (`api/smart_search.rs:1401-1407`), so the last two share the lowest rank;
    - seeders rank above quality, and Fshare rows have no seeders;
    - the frontend sorts again with the same rule (`fe:lib/components/smart-search/resultUtils.ts:215-235`).
    All of this matches the user's complaint about confusing order.
53. TV: rows are sorted by `smart_result_order`, then put into season → episode buckets by parsed (absolute-mapped) numbers. A row with no episode number is dropped. Episodes beyond the canonical season length and episodes with a future TMDB air date are dropped; episodes without TMDB data are kept. Files inside an episode are re-sorted by quality total only. Seasons and episodes are sorted by number. `api/smart_search.rs:2239-2426`. **FIX** (certain): a season pack named without an episode number (`Show.S01.1080p`) is rejected for an episode search (rule 47) and dropped for a season search, even when inspection proved it covers the target (rule 49).
54. Season search adds the Stremio season plan: for every aired episode of the season, all add-ons are queried (`stremio/`); streams whose filename parses to that season and an episode become rows, merged into the episode buckets. The plan treats every aired episode as missing and monitored (hard-coded). `api/smart_search/orchestrator.rs:210-392`, `:123-164`, `:695-708`. **KEEP** the plan; the hard-coded `monitored`/`missing` at `:251-252` is **FIX** (suspected): it never consults the library.
55. After TorBox, every row with an info hash in a season response, for episode searches too, is moved out of its episode into `season.packages`, one package per (hash, add-on, binge group), listing the episodes and file indexes it covers. `api/smart_search/orchestrator.rs:166-208`, `:727-740`. **FIX** (suspected): a single-episode torrent becomes a one-episode "package"; Fshare files and torrents end up in two separate lists that the UI merges again (`fe:lib/components/smart-search/resultUtils.ts:273-291`).
56. `total_found` is recomputed after each step; for seasons it is packages + files. `api/smart_search/orchestrator.rs:697-740`; `api/smart_search/aggregator.rs:41-91`. **KEEP**.
57. Leftover debug code logs every file name containing "Bộ Bộ" on every TV search. `api/smart_search.rs:2067-2076`, `:2226-2235`. **FIX** (certain): dead debug code.

### 2.11 TorBox cache marks (boundary)

58. After grouping, the info hashes of all rows are checked against TorBox in one call; a hit renames the row to TorBox's file name, sets `provider: "torbox"`, `result_source: "debrid"`, `cached: true`, and keeps the original provider and indexer in `origin_*`. `api/smart_search/orchestrator.rs:461-536`; `sources/search.rs:94-120`, `:156-170`. The check is skipped when TorBox is disabled or "show cached as source" is off. `sources/torbox.rs:179-190`. **KEEP**; the rename after grouping means a row's name can differ from the one its quality group was computed from (**FIX**, suspected).

### 2.12 Caching

| Cache | Key | Size, TTL | Cite | Tag |
|---|---|---|---|---|
| `search_cache` (whole responses) | intent + ids + folder-cache version + Prowlarr/TorBox/Stremio config fingerprint | 100, 10 min | `main.rs:392-395`; `api/smart_search.rs:1126-1139`, `:1707-1725`, `:326-416` | **FIX** (certain): read on every search, but the only writers (`handle_movie_search`, `handle_tv_search`, `api/smart_search.rs:1091`, `:1640`) have no callers, and Smart Search passes `cache_eligible = false`, so it never hits. Invalidated by `api/metadata_settings.rs:203` |
| `tmdb_cache` (enrichment) | tmdb id, or `tvdb:`/`tmdb:` id | 500, 24 h | `main.rs:397-400` | **KEEP**, with rule 15 |
| `.torrent` inspection | hash + size + schema version | 500, 30 min; failures not cached | `api/search.rs:649-662`, `:603-605` | **KEEP** |
| download reference → info hash | download ref | 2,000, 24 h | `main.rs:427-430` | **KEEP** |
| download reference → raw URL | UUID | 50,000, 30 min | `main.rs:19`, `:423-426` | **KEEP** |
| TorBox hits | hash | 10,000, 30 s | `main.rs:431-434` | see `specs/torrent-debrid.md` |

### 2.13 Overlap between `api/search.rs` and `sources/search.rs`

`sources/search.rs` does not search. It holds the canonical row (validation, dedupe key) and TorBox cache marking, used by both `/multi` and Smart Search. The duplication is elsewhere:

| Responsibility | Locations |
|---|---|
| Fshare folder search | `providers/fshare/search.rs:89` (sequential, used by `/enhanced`) and `api/smart_search.rs:201-252` (4 parallel, identity filter) |
| Result row type | `SearchResult` and `MultiSearchResult` (`api/search.rs:89`, `:151`), `ProviderSearchResult` (`providers/fshare/search.rs:47`), `SmartSearchResult` (`utils/title_matcher.rs:361`), `CanonicalSearchResult` (`sources/search.rs:193`) |
| Dedupe key | rule 51: four implementations |
| Release scoring | `/enhanced` formula (rule 50), `calculate_match_score` (rule 45), two quality tables (rule 40) |
| Ordering | `smart_result_order`, `group_by_quality`, frontend `rankReleases` (rule 52) |
| TorBox marking | `/multi` via `enrich_canonical_search_results` (`sources/search.rs:172-186`, own 10 s bound), Smart Search via `apply_final_torbox_hits` (`api/smart_search/orchestrator.rs:485-504`); both end in `apply_canonical_cache_hits` |
| Prowlarr entry points | `search_prowlarr`, `search_prowlarr_queries`, `_queries_until`, `search_prowlarr_intent`, `inspect_prowlarr_results`, `search_prowlarr_newznab` (`api/search.rs:1602-1745`, `:673-686`, `:2077`) and `search_torrents_for_queries` (`api/smart_search.rs:646`) have no non-test caller. **DROP** |

## 3. Edge cases and error handling

1. Prowlarr body that is JSON but not an array: zero results, `unexpected_shape` in telemetry. `api/search.rs:2202-2210`. **KEEP**.
2. Prowlarr body that is not JSON is parsed as Torznab XML with regular expressions. `api/search.rs:2161-2165`, `:2341-2457`. **KEEP** the fallback; the regex parser is **FIX** (suspected): it handles only five entities and one attribute order.
3. A Prowlarr item without magnet, download URL or a GUID that looks like a `.torrent` link is discarded and counted. `api/search.rs:2221-2227`, `:2459-2462`. **KEEP**.
4. Inspection failures are sorted into 22 classes for logs and telemetry and never shown to the user; rows not inspected before the deadline get `status: "timeout"`. `api/search.rs:259-336`, `:620-643`. **KEEP**.
5. `/multi` reports Fshare as `ok` even when its search timed out. `api/search.rs:939-956`. **DROP** with the route.
6. `/multi` runs Fshare (including TMDB lookups for up to 100 rows, 4 at a time) before Prowlarr starts. `api/search.rs:939-946`, `:965`, `:813-897`. **DROP** with the route.
7. Executable extensions (`exe`, `apk`, `bat`, `msi`, `js`, ...) are removed from every source. `providers/fshare/search.rs:22-44`. **KEEP**.
8. Fshare rows must have a media extension; the list includes `rar`, `zip`, `7z`, and a name without a dot passes. `providers/fshare/search.rs:6-20`. Movie search keeps archives; TV season search rejects them (rule 47). **FIX** (suspected): inconsistent.
9. TMDB season details for the episode names are fetched in parallel; if the deadline passes, all of them are dropped, not only the late ones. `api/smart_search.rs:2280-2296`. **KEEP**; minor.
10. An empty response is not an error: `total_found: 0` with source states. **KEEP**.

## 4. External contracts (as the code uses them)

| System | Call | Notes |
|---|---|---|
| Prowlarr | `GET {prowlarr_url}/api/v1/indexer`, header `X-Api-Key` | fields read: `id`, `name`, `enable`, `protocol`, `capabilities.searchParams`, `tvSearchParams`, `movieSearchParams` (`api/search.rs:1356-1376`) |
| Prowlarr | `GET {prowlarr_url}/api/v1/search?query&type&limit[&tmdbId][&imdbId][&tvdbId][&season][&episode][&categories]` | item fields read: `title`, `magnetUrl`/`magneturl`/`magnet`, `downloadUrl`/`downloadurl`/`link`, `guid`, `size`, `seeders`, `leechers`/`peers`, `infoHash`/`infohash`/`info_hash`/`torrentInfoHash`/`hash`, `indexer` (`api/search.rs:2197-2315`) |
| Prowlarr | `GET {prowlarr_url}/api/v1/indexer/{id}/newznab?t&q&limit&...` | built but unused (rule 31) |
| TMDB (only `/enhanced`) | `GET https://api.themoviedb.org/3/search/collection`, `/3/collection/{id}`, `/3/search/{movie,tv}` with `api_key` and year in the query string; images from `image.tmdb.org/t/p/w500` and `/original` | `api/search.rs:813-897`, `:2479-2517`; **DROP** with the route |
| TMDB, TVDB | through `services/tmdb_service.rs` (`get_movie_enrichment` `:288`, `get_tv_enrichment` `:194`, external ids `:327`, `:337`, `get_season_details` `:189`, `resolve_tv_title_id` `:348`) and `services/tvdb_service.rs` (`get_tv_enrichment` `:168`, series episodes) | contracts belong to the metadata spec |
| Sonarr | `get_all_series`, `get_episodes` through the arr client | `api/smart_search.rs:1617-1638` |
| Fshare | none at search time: the folder cache is a local table (`providers/fshare/folder_cache.rs:1225-1231`) | see `specs/fshare.md` |
| Stremio, TorBox | `StremioService::search_until`, `search_season_exhaustive`; `sources::torbox::cached_hits_until` | see `specs/stremio.md`, `specs/torrent-debrid.md` |

All outbound calls share one `reqwest` client: 15 s timeout, 20 idle connections per host, and a browser `User-Agent` (`main.rs:402-411`).

## 5. Data

- Settings read: `prowlarr_enabled`, `prowlarr_url` (default `http://localhost:9696`), `prowlarr_api_key` (secret, settings table; never logged here), `prowlarr_limit`, `prowlarr_categories`, `torrent_search_generation`; TorBox settings through `load_torbox_settings_public` (`enabled`, `show_cached_as_source`, `api_key` secret, `base_url`); the TMDB key through `tmdb_service.api_key()` (secret). `api/search.rs:1966-2000`; `api/smart_search.rs:353-416`.
- Folder-cache metadata read for the cache key: row count, `last_sync`, `sync_status`, `sync_generation`. `api/smart_search.rs:326-351`. These are synchronous database calls on the async runtime (AUDIT R12).
- Stremio add-on rows (id, enabled, order, encrypted config URL) are hashed into the cache key. `api/smart_search.rs:378-397`.
- Search writes nothing to the database. It writes only the in-memory caches of section 2.12.

## 6. Tests

| File | Tests | What they pin down |
|---|---|---|
| `api/search.rs` | 38 | admission limit; 4 MiB bound; deadline scheduler (order, cap, typed timeouts); Prowlarr JSON parsing and hash sources; lane planning and Newznab URL shape; inspection (top 10, concurrency 3, caching, failure classes, secret-free counts, deadline marking); inspection scoring per intent |
| `api/smart_search.rs` | 31 | folder identity filter; folder fan-out (cap 4, deadline, order, cancellation); source states; cache eligibility; Prowlarr query priority and fallback; telemetry without secrets; Stremio health; dedupe across sources; `smart_result_order` permutation invariance; TVDB absolute mapping |
| `api/smart_search/orchestrator.rs` | 14 | branch racing; deadline response; final TorBox marking and failure handling; season states; season merge and package keys |
| `api/smart_search/types.rs` | 5 | request validation |
| `api/smart_search/aggregator.rs` | 3 | `seasonPlan` key, explicit mode/kind, other seasons removed |
| `sources/search.rs` | 9 | cache marking keeps provenance and file; canonical validation; dedupe across sources |
| `utils/search_scoring_tests.rs` | 14 | real-title regressions (Scarlet Heart, Doraemon, FNAF, District 9, year tolerance, movie against TV-style names) |
| `utils/smart_tokenizer.rs` | 5 | parsing of reported filenames |
| `utils/unified_scorer.rs` | 4 | year weighting |
| `utils/title_matcher.rs`, `utils/parser.rs` | 0 | none |

Counts are `#[test]` and `#[tokio::test]` attributes. Whether they pass was not checked: the legacy suite does not compile (AUDIT R1). `utils/batch_utils.rs` and `utils/status_utils.rs` are download helpers, not search, and are left to `specs/acquisition.md`.

## 7. Open questions

1. **Should a verified season pack satisfy an episode search?** Today it is rejected by name (rule 53). I would accept it when inspection proves the target episode, and show which file will be taken, because the code already computes that evidence and the episode lane exists to find packs.
2. **Should Prowlarr be queried per indexer?** I would use the aggregate endpoint once per lane with Prowlarr's own indexer filter, because the per-pair loop (rule 31) only multiplies identical requests. Whether `/api/v1/search` accepts an indexer filter was not checked here; verify in Prowlarr's API documentation.
3. **One ordering or two?** I would rank once on the server and have the client only filter, because three sorts (rule 52) are the visible cause of the confusing order.
4. **Should "show cached as source" disable the TorBox check?** I would always check when TorBox is configured and let the setting only affect display, because the cache status is what decides the fastest path. This belongs to `specs/torrent-debrid.md`.
5. **Should search depend on Sonarr at all?** Only as the episode-index fallback (rule 12). I would keep it, bounded, because TVDB is sometimes missing; but cache the index per series.
6. **Is the 30/45 s budget right?** I would keep the overall bound and stream results as each source finishes, because the bound is not the problem; waiting for all sources is.
