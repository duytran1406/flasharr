# Bug list

Task M0-8, written 2026-11-11 without the user (decision D6). Sources: the `FIX` rules and open questions of the nine specs in `specs/`, the AUDIT findings that describe user-visible or security defects, and `evidence/2026-11-11-production-and-tests.md` (29 hours of production logs, three read-only searches against production, the legacy test run). **Limitation:** nobody showed a failure live, so this list cannot contain a failure that only the user has seen, and the causes of what the user experiences are partly inferred. The user will try the new version after it ships; anything they find then is added here with the tag `observed`.

**Confidence.** `observed`: seen in production logs or the read-only probes. `certain`: from code, unambiguous. `suspected`: from code, needs a runtime check before anyone relies on it.

**Severity.** `high`: loses data, blocks a main path, leaks a secret, or contradicts a user decision. `medium`: wrong or degraded behaviour with a workaround. `low`: cosmetic, rare, or only matters for a public release.

**Milestone** (column MS): the slice that must not reproduce the bug. Its scenario in `ACCEPTANCE.md` Part B, or the Part A scenario it maps to, is run in that slice's staging check.

**Citations.** `search r24` is rule 24 of `specs/search.md`; `search e2` its edge case 2. The other specs are named `acq` (acquisition), `place` (placement-import), `fshare`, `torrent` (torrent-debrid, ids P/S/T/F/Q/E), `stremio`, `emu` (emulation, ids E/X), `settings` (settings-auth, ids R/E) and `map` (api-frontend-map, by section and item). `evidence §…` is a section of the evidence file. `AUDIT Rn` is a finding in `AUDIT.md`. Legacy paths are under `backend-legacy/src`; `fe:` paths under `frontend/src`.

## 1. What explains the user's complaints

Ordered by how much each bug likely contributes. Where the link between a bug and the complaint is not shown by evidence, the line says "inference".

### (a) Search returns nothing, is slow, and arrives all at once

- **B-EMU-02** Every one of the 189 searches Sonarr and Radarr sent in 29 hours got zero results (observed).
- **B-SRCH-03** Prowlarr requests time out in every search: 20,001 ms median, 0 results in 187 of 189 (observed). Prowlarr itself answers in under a millisecond; whether its indexers are slow was not measured.
- **B-SRCH-04** Every (lane, indexer) pair sends the same aggregate Prowlarr request, up to 15 identical requests per search (certain). Inference: a likely contributor to B-SRCH-03.
- **B-SRCH-01** The search answer is one document sent after every source finishes or the 30/45 s deadline passes; Stremio rows wait for Prowlarr (certain; 20.7 to 30.0 s observed).
- **B-SRCH-02** When the overall deadline wins the race, everything found is thrown away (observed in the movie probe: 30 s, zero results, only the Fshare state left).
- **B-EMU-01** Torrent candidates are removed before Sonarr and Radarr see them. **Conflicts with decision** "Sonarr/Radarr pick from candidates of all sources".
- **B-FSH-03** Every folder-cache title is mapped as TV, and Smart Search drops cache items whose mapped type or id differs from the target. Inference: hides Fshare movie results.
- **B-FSH-01** A full folder sync can empty a source after one failed request, and about 10% of sources fail every sync (B-FSH-02, observed).
- **B-SRCH-12** Stremio streams without a filename cannot be parsed for season or episode. Inference: may explain 28 healthy add-on calls covering zero episodes in the season probe.
- **B-SRCH-05** Up to six metadata calls run one after another before any source starts.
- **B-EMU-03** TV results reach Sonarr with raw file names or titles starting with `Unknown` (observed: `TMDB: None None` in all 189 log lines).

### (b) Results are confusingly grouped and ordered

- **B-SRCH-09** Three sorts override each other; equal groups come out of a hash map in random order; seeders outrank quality although Fshare rows have none.
- **B-SRCH-10** Season packs without an episode number are dropped from episode and season searches, even when inspection proved they cover the target.
- **B-SRCH-11** Single-episode torrents become one-episode "packages", and Fshare files and torrents land in two lists that the UI merges again.
- **B-SRCH-13** The same torrent can be listed twice (Prowlarr and Stremio rows get different dedupe keys).
- **B-SRCH-12** Stremio rows without a filename all appear as "Stremio stream".
- **B-SRCH-17** Season-pack ranking ignores quality: its inputs are constants.
- **B-SRCH-18**, **B-SRCH-19**, **B-SRCH-20** Two parsers with different quality weights, a wrong `tv` label on most Prowlarr rows, and a Dolby Vision badge on every `DVDRip`.

### (c) Updates feel spamming and not realtime

Nothing was observed live; which of these dominates is inference.

- **B-RT-01** qBittorrent changes go out as one message per torrent, for every torrent of the instance, and each makes every socket re-read all tasks.
- **B-RT-02** A lagging socket drops messages and never resyncs, so the screen stays stale until a reload.
- **B-RT-08** The client stops reconnecting after about 9.5 minutes; the page then never updates again.
- **B-RT-03** Every state change is sent twice, and progress arrives through two channels.
- **B-RT-09**, **B-RT-10** Every focus or tab switch sends four requests including a live probe of three services; a slow health check runs every 30 s per tab and is aborted at 8 s.
- **B-RT-11** Events trigger full reloads of lists the socket already updated.
- **B-RT-04** Removed downloads never disappear without a reload.
- **B-RT-12**, **B-RT-13** Speed is an average since the session started, and progress can step backwards.
- **B-RT-07** Every message is logged in the browser console.

### (d) Download pipeline failures

- **B-ACQ-02** An expired link or a network error leaves the download `WAITING` forever. Every long Fshare download whose link expires is hit.
- **B-ACQ-01** Pause then resume never restarts an HTTP download.
- **B-ACQ-03** Every `WAITING` download becomes `FAILED` on restart.
- **B-ACQ-05** Workers wait up to 10 minutes for imports inside their slot; three finished downloads stop the queue.
- **B-ACQ-16** A temporary error while resolving a link fails the download at once.
- **B-ACQ-08** User actions and workers overwrite each other; a pause can end as `FAILED`.
- **B-ACQ-06** A failed placement or import is shown as `COMPLETED`.
- **B-ACQ-12** A truncated download can be accepted as complete.
- **B-FSH-05** Fshare errors lose their cause and end as "No download URL found".
- **B-FSH-04** After replacing the Fshare account, the old account's session is reused.
- **B-IMP-01** An upgrade of a file the library already has is never imported.

### (e) Torrent and TorBox path failures

- **B-TOR-01** From the main search screens a TorBox failure is a dead end: a toast, no qBittorrent option. **Conflicts with decision** "automatic fallback from TorBox cached to qBittorrent".
- **B-TOR-02** TorBox gets 1 to 10 s (default 3 s) to make a cached torrent ready.
- **B-TOR-03** Prowlarr rows send the release title as the file to pick, which rarely matches a TorBox path.
- **B-TOR-05** Grabs that need more than one file (season packs) are refused.
- **B-ACQ-04** TorBox downloads in progress at a restart are never resumed.
- **B-EMU-19** Torrents grabbed by Sonarr or Radarr always go to qBittorrent. **Conflicts with decision** "Flasharr fetches it the fastest way".
- **B-TOR-04** Stremio file indexes are applied to TorBox's file order.
- **B-TOR-12** Two TorBox base URLs that can disagree.
- **B-TOR-08** TorBox items are never removed remotely.
- **B-IMP-02** A torrent whose placement failed is never retried.
- **B-TOR-13** A `.torrent` grab without a known hash leaves an orphan torrent in qBittorrent.

## 2. The 15 bugs with the highest user impact

| # | ID | Bug | Confidence |
|---|---|---|---|
| 1 | B-EMU-02 | Sonarr and Radarr get zero results from every search | observed |
| 2 | B-SRCH-03 | Prowlarr requests time out in every search | observed |
| 3 | B-SRCH-01 | Results arrive only after every source finishes | certain |
| 4 | B-SRCH-02 | Results found before the deadline are thrown away | observed |
| 5 | B-EMU-01 | Torrent candidates never reach Sonarr and Radarr (conflicts with decision) | certain |
| 6 | B-ACQ-02 | Expired link leaves the download waiting forever | certain |
| 7 | B-ACQ-01 | Pause then resume never restarts | certain |
| 8 | B-ACQ-03 | Waiting downloads become failed on restart | certain |
| 9 | B-TOR-01 | No qBittorrent fallback from the main search screens (conflicts with decision) | certain |
| 10 | B-TOR-02 | TorBox readiness wait of 3 s fails cached grabs | suspected |
| 11 | B-SRCH-09 | Result order is random and overridden three times | certain |
| 12 | B-FSH-01 | A full sync can empty folder sources | certain |
| 13 | B-RT-02 | Dropped realtime messages are never repaired | certain |
| 14 | B-RT-01 | qBittorrent updates flood every tab, one message per torrent | certain |
| 15 | B-IMP-01 | Upgrades are never imported | certain |

The worst security defects are B-SEC-01 (open search routes), B-SEC-03 (plaintext secrets), B-SEC-05 (TorBox key in error messages) and B-SEC-07 (Fshare session cookie in the log).

## 3. Full list

Format: **title.** what happens. *Should:* what should happen.

### 3.1 Search and results (SRCH)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-SRCH-01 | **All-or-nothing answer.** Smart Search answers once, after every source finished or the deadline (30 s, 45 s for a season) passed; the frontend reads nothing earlier; Stremio rows wait for Prowlarr. *Should:* each source's results reach the screen as soon as that source answers. | search r4; stremio r57; map 3.4-12; `api/smart_search/orchestrator.rs:656-770`; `fe:lib/components/SmartSearchModal.svelte:115-147`; evidence §Probes (20.7-30.0 s) | observed | high | M3 |
| B-SRCH-02 | **Deadline discards results.** The handler races the overall deadline; if the deadline wins, everything found is dropped and only `fshare: partial "Smart Search request timed out"` remains. *Should:* what arrived before the deadline is kept and every source reports its own state. | search r24; `api/smart_search/orchestrator.rs:399-427`, `:591-626`; evidence §Probes (movie: 30.0 s, 0 results, no torrent or Stremio state) | observed | high | M3 |
| B-SRCH-03 | **Prowlarr always times out.** 8 of 8 and 7 of 7 requests timed out in the probes; `prowlarr_discovery` took 20,001 ms median and mapped 0 results in 187 of 189 logged searches. Prowlarr answers `/ping` in under 1 ms; indexer speed not measured. *Should:* Prowlarr results arrive when its indexers answer, and a timeout names the source and how long it waited. | evidence §Searches, §Probes; search r31 | observed | high | M3 |
| B-SRCH-04 | **Duplicate Prowlarr requests.** Every (lane, indexer) pair sends the same aggregate `GET /api/v1/search`; the indexer argument is ignored; the per-indexer path is never called. *Should:* one request per lane, or one per indexer that really targets it. | search r31; `api/search.rs:1944-1956`, `:2047-2075` | certain | high | M3 |
| B-SRCH-05 | **Sequential setup before sources start.** Up to six TMDB, TVDB or Sonarr calls run one after another (two for movies). *Should:* sources start at once; metadata lookups run in parallel and are bounded. | search r10, r11; `api/smart_search.rs:1681-1970` | certain | medium | M3 |
| B-SRCH-06 | **Failed enrichment cached for 24 h.** A TMDB or TVDB outage removes alias and Vietnamese queries for that title for a day. *Should:* failures are not cached, or only briefly. | search r15; `api/smart_search.rs:1794-1815`, `:1176` | certain | medium | M3 |
| B-SRCH-07 | **Sonarr library fetched per search.** Every search without a TVDB index fetches every series from Sonarr. *Should:* the episode index is cached per series. | search r12; `api/smart_search.rs:1617-1638` | suspected | low | M3 |
| B-SRCH-08 | **TorBox check gets leftover time.** The cache check runs after the handler with whatever time is left, often none. *Should:* cache status is requested as torrent candidates arrive and never waits for other sources. | search r25; `api/smart_search/orchestrator.rs:714` | suspected | medium | M4 |
| B-SRCH-09 | **Confusing, unstable order.** `smart_result_order` is overridden by `group_by_quality`, groups come from a `HashMap` (equal scores in random order), seeders rank above quality although Fshare has none, two movie match types share the lowest rank, and the frontend sorts again. *Should:* one ranking on the server, stable while results arrive, explained by visible attributes. | search r52, open question 3; `utils/title_matcher.rs:423-444`; `fe:lib/components/smart-search/resultUtils.ts:215-235` | certain | high | M3 |
| B-SRCH-10 | **Season packs dropped.** A pack named without an episode number is rejected for an episode search and dropped from a season search, even when inspection proved it covers the target. *Should:* a verified pack is offered, labelled as a pack, with the file that will be taken. | search r47, r53, open question 1; `api/smart_search.rs:2100-2104`, `:2258-2262` | certain | high | M3 |
| B-SRCH-11 | **Packages and two result lists.** Every row with an info hash moves into `season.packages`, so a single-episode torrent becomes a one-episode package; Fshare files and torrents end in two lists the UI merges. *Should:* one grouped list; a pack is a pack only when it covers several episodes. | search r55; `api/smart_search/orchestrator.rs:166-208`; `fe:lib/components/smart-search/resultUtils.ts:273-291` | suspected | medium | M3 |
| B-SRCH-12 | **Stremio rows without a name.** `name`, `title` and `description` of a stream are never read; without `behaviorHints.filename` the row is "Stremio stream" and cannot be parsed for quality, season or episode. *Should:* the best available name is used and parsed. | stremio r44, open question 3; `stremio/parser.rs:56-65`; `api/smart_search.rs:986-991` | suspected | medium | M3 |
| B-SRCH-13 | **Same torrent listed twice.** The dedupe key includes the file index, which Prowlarr rows lack and Stremio rows have. *Should:* one group per info hash, listing every source. | stremio r59; `sources/search.rs:244-249`; `api/search.rs:2277` | suspected | medium | M3 |
| B-SRCH-14 | **Base32 hashes not normalised in the season plan.** One torrent seen in hex and base32 becomes two packs. *Should:* hashes are normalised before grouping. | stremio r40; `stremio/parser.rs:96-98` | suspected | low | M3 |
| B-SRCH-15 | **Season search overruns its budget.** Stremio waves have no overall deadline (a 24-episode season can need about 60 s against 45 s); the overrun drops the whole plan and is reported as `AddonUnavailable`. *Should:* the season search respects its deadline and reports a timeout as a timeout. | stremio r65; `stremio/service.rs:156`, `:184-197`; `api/smart_search/orchestrator.rs:660-665` | suspected | medium | M3 |
| B-SRCH-16 | **Queueing counts against the add-on deadline.** Waiting for a per-add-on slot happens inside the 10 s limit, so later episodes time out while waiting. *Should:* the deadline covers the request only. | stremio r50; `stremio/service.rs:318-324` | suspected | medium | M3 |
| B-SRCH-17 | **Pack ranking ignores quality.** The pack candidates' gates are hard-coded true, `cached` false and `quality_score` 0. *Should:* packs are ranked with real quality and cache inputs. | stremio r66; `api/smart_search/orchestrator.rs:285-329` | certain | medium | M3 |
| B-SRCH-18 | **Two parsers disagree.** `FilenameParser` and `smart_parse` score quality with different weights; the folder identity filter uses one, scoring the other. *Should:* one parser. | search r40; `utils/parser.rs:107-180`; `utils/smart_tokenizer.rs:108-195` | certain | medium | M3 |
| B-SRCH-19 | **Wrong `tv` label.** A Prowlarr row is `tv` when the query contains the letters `s` and `e`. *Should:* media type from the parsed name and the request. | search r41; `api/search.rs:2294` | certain | medium | M3 |
| B-SRCH-20 | **Wrong badges.** Any name containing `dv` (for example `DVDRip`) gets Dolby Vision. *Should:* badges from the parser's tokens. | search r42; `utils/title_matcher.rs:485-492` | certain | low | M3 |
| B-SRCH-21 | **Movie filter misses S04+.** Only `s01e` to `s03e` mark a name as an episode in movie search. *Should:* any `SxxEyy`. | search r46; `api/smart_search.rs:1317-1388` | certain | low | M3 |
| B-SRCH-22 | **Rename after grouping.** A TorBox hit renames the row after its quality group was computed. *Should:* names are settled before grouping, or the group is recomputed. | search r58; `api/smart_search/orchestrator.rs:461-536` | suspected | low | M4 |
| B-SRCH-23 | **Fragile Torznab parsing.** Non-JSON Prowlarr bodies are parsed with regular expressions handling five entities and one attribute order. *Should:* an XML parser. | search e2; `api/search.rs:2341-2457` | suspected | low | M3 |
| B-SRCH-24 | **Inconsistent file-type rules.** Archives pass movie search but fail TV season search; a name like `Movie.2025.1080p.x265` is rejected because `x265` is taken as its extension. *Should:* one rule for all intents. | search e8; fshare r51; `providers/fshare/search.rs:6-20` | suspected | low | M3 |
| B-SRCH-25 | **Season plan ignores the library.** Every aired episode is treated as missing and monitored. *Should:* the library state is used when available. | search r54; `api/smart_search/orchestrator.rs:251-252` | suspected | low | M3 |
| B-SRCH-26 | **Stremio add-on management.** "Refresh all" stops at the first unreachable add-on; install errors are discarded without a log line, so nobody learns why an install failed. *Should:* each add-on is refreshed independently; the failure class is shown and logged. | stremio r14, r18; `api/settings.rs:180-192`, `:299-306` | certain | medium | M3 |
| B-SRCH-27 | **Add-on id kinds ignored.** `idPrefixes` are not read; every add-on is asked with an IMDb id. *Should:* only add-ons that accept the id kind are asked. | stremio r37; `stremio/parser.rs:4-19` | suspected | low | M3 |

### 3.2 Sonarr/Radarr emulation (EMU)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-EMU-01 | **Torrent candidates removed.** Every row whose `result_source` is `torrent` or `torbox` is dropped; only Fshare files and torrent season packs remain. **Conflicts with decision.** *Should:* Sonarr and Radarr receive candidates of every enabled source. | emu E21; `api/indexer.rs:429-437` | certain | high | M5 |
| B-EMU-02 | **Zero results for every search.** 191 Newznab requests in 29 h; all 189 searches got 0 results and 0 quality groups. Causes combine B-SRCH-01 to 04, B-EMU-01, B-FSH-01 and B-FSH-03 (inference). *Should:* searches for available titles return results. | evidence §Searches; `api/indexer.rs:564-571` | observed | high | M5 |
| B-EMU-03 | **TV titles never synthesized.** `tvsearch` passes no TMDB id, so episode items carry raw Fshare file names and season packs start with `Unknown`. *Should:* TV items are named from the series title like movies. | emu E28, E29, Q6; `api/indexer.rs:1041-1046`, `:774-778`; evidence §Searches (`TMDB: None None` in 189 of 189) | observed | high | M5 |
| B-EMU-04 | **TorBox-cached rows can leak as broken Fshare items.** Cached rows become `debrid`, which E21 does not exclude; the file code of a magnet is `magnet:`, which passes validation and fails at download. *Should:* every item carries a reference to a real candidate. | emu E22; `api/indexer.rs:432-437`, `:843-849` | suspected | medium | M5 |
| B-EMU-05 | **`t=search` links to the Fshare web page.** Items use the raw Fshare URL as link and enclosure instead of the fake-NZB endpoint. *Should:* every function returns grabbable links. | emu E14; `api/indexer.rs:1173-1180` | certain | medium | M5 |
| B-EMU-06 | **Odd `tvsearch` defaults.** No season searches season 1 only; an empty query searches the word `phim`. *Should:* no season means the whole series; an empty query returns an empty valid feed. | emu E15, E16, Q5; `api/indexer.rs:958-977`, `:989-1017` | suspected | medium | M5 |
| B-EMU-07 | **`cat`, `offset` and `limit` ignored.** Results are not filtered by category and paging is not implemented, although caps announce limits. *Should:* both work as caps announce. | emu E8, E11, E19; `api/indexer.rs:66-69`, `:1317-1320` | suspected | low | M5 |
| B-EMU-08 | **Invented and wrong quality signals.** A missing resolution is invented from size; anime and TV heuristics misfire (`[Group] Movie [1080p]`, `1920x1080`); `-FShare` is appended to torrent packs. Sonarr and Radarr choose by these. *Should:* unknown stays unknown; tags reflect the real source. | emu E30, E31, E34; `api/indexer.rs:795-805`, `:1195`, `:483-489` | suspected | medium | M5 |
| B-EMU-09 | **Links always `http://<Host>`.** Forwarded headers are ignored, so links break behind a TLS reverse proxy. *Should:* a configured public URL or forwarded headers from trusted proxies. | emu E37; `api/indexer.rs:871`, `:904` | certain | medium | M5 |
| B-EMU-10 | **API key checked twice.** Search modes re-check only the `apikey` query parameter, so a request authenticated by header or session gets 401. *Should:* one check in the middleware, header or parameter. | emu E7, Q4; settings R46; `api/indexer.rs:157-204` | certain | medium | M5 |
| B-EMU-11 | **Errors in the wrong shape.** The middleware's 401 has no Newznab XML or SABnzbd JSON body; a missing `t` gives plain text; code `100` means two things and the message is not escaped; `addfile` failures have empty bodies. *Should:* protocol-correct error documents. | emu E6, X1, X2, X6, Q1; `api/auth.rs:298`; `api/indexer.rs:1445-1451` | suspected | low | M5 |
| B-EMU-12 | **Paused downloads vanish.** `queue` lists only some in-memory states; a paused task is in neither queue nor history. *Should:* paused items stay in the queue as paused. | emu E59; `api/sabnzbd.rs:436-468` | certain | high | M5 |
| B-EMU-13 | **Failed batches hidden.** A batch with any unfinished or failed task is hidden entirely, failures included. *Should:* each item is reported; failures reach history. | emu E66; `api/sabnzbd.rs:580-634` | certain | high | M5 |
| B-EMU-14 | **Delete does not delete.** `delete` removes neither the database row nor the running transfer, and pause, resume and delete always answer `{"status": true}`, even for unknown ids. Deleted items reappear in history. *Should:* removal stops the download, removes the item and reports failures. | emu E57, E58, Q2; `api/sabnzbd.rs:828-879`; `downloader/manager.rs:107-135` | certain | high | M5 |
| B-EMU-15 | **Hard-coded paths.** History path mapping and `get_config` hard-code `/data/flasharr-download` and ignore `FLASHARR_SYMLINK_REAL_BASE`; items under other prefixes are hidden. *Should:* paths come from configuration. | emu E56, E67; `api/sabnzbd.rs:636-675`, `:788-825` | certain | medium | M5 |
| B-EMU-16 | **`addurl` queues any URL as Fshare.** No check that it is an Fshare URL; a fake-NZB link sent here is queued as an Fshare file. *Should:* only supported references are accepted. | emu E54; `api/sabnzbd.rs:396-425` | certain | medium | M5 |
| B-EMU-17 | **History grows forever.** Failed items never age out and `history` has no limit or paging. *Should:* bounded and paged. | emu E64, E68; `api/sabnzbd.rs:569-578`, `:677-708` | suspected | low | M5 |
| B-EMU-18 | **History names and storage misleading.** `name` always claims `WEB-DL`; a season pack gets the movie form; a TV pack's series title becomes the package file name; `storage` has two meanings. *Should:* the release title the client grabbed, and one meaning per field. | emu E40, E52, E69, E70, Q7; `api/sabnzbd.rs:719-755` | suspected | medium | M5 |
| B-EMU-19 | **Sonarr/Radarr torrent grabs skip TorBox.** `addfile` queues every torrent for qBittorrent; the TorBox strategy is only set by the UI's add endpoint. **Conflicts with decision** "fastest way". *Should:* the planner tries a cached debrid copy first. | emu E53, Q8; acq r57; `api/sabnzbd.rs:217-224`; `api/downloads.rs:930-937` | suspected | high | M5 |
| B-EMU-20 | **Magnets without trackers.** Torrent grabs are queued as a magnet with only the hash and name. *Should:* the stored `.torrent` or the original magnet with its trackers is used. | emu E51; `api/sabnzbd.rs:204-226` | suspected | medium | M5 |
| B-EMU-21 | **Queue and history from different stores.** An item can briefly be in neither or in both. *Should:* one source of truth. | emu X7; `api/sabnzbd.rs:430`, `:569-578` | suspected | low | M5 |
| B-EMU-22 | **Indexer lookups without timeout.** TMDB and TVDB lookups in the indexer build clients with no timeout; a stalled call stalls the response to Sonarr. *Should:* bounded lookups. | emu X3; `api/indexer.rs:339`, `:616` | suspected | medium | M5 |
| B-EMU-23 | **Fake NZB not escaped.** The Fshare URL is inserted into the NZB without XML escaping. *Should:* escaped. | fshare r57; `providers/fshare/compatibility.rs:148` | suspected | low | M5 |

### 3.3 Acquisition and engine (ACQ)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-ACQ-01 | **Pause then resume never restarts.** Single pause does not release the worker's claim; resume sets `QUEUED`, which the claim filter skips until "Pause all" or a restart. *Should:* resume continues from the partial file. | acq r14; `api/downloads.rs:1102-1108`; `downloader/manager.rs:321` | certain | high | M2 |
| B-ACQ-02 | **`WAITING` forever after an expired link or network error.** Only the `Retryable` branch releases the claim; `UrlRefreshNeeded` and `SystemIssue` do not. Fshare links expire with 403. *Should:* a new link is fetched and the download resumes. | acq r15; `downloader/orchestrator.rs:3871-3935`, `:4031-4077` | certain | high | M2 |
| B-ACQ-03 | **`WAITING` becomes `FAILED` on restart.** The state is mapped to `OTHER`, which the restart decision rejects. *Should:* a waiting download is waiting again after a restart. | acq r38; `downloader/orchestrator.rs:2173-2182`; `debrid/restart.rs:34-35` | certain | high | M2 |
| B-ACQ-04 | **TorBox downloads not resumed after restart.** Tasks kept in `STARTING`/`DOWNLOADING` are never claimed again; the resume decision is only logged. *Should:* every unfinished acquisition is reconciled on start. | acq r39; torrent F8; `downloader/manager.rs:309-321`; `downloader/orchestrator.rs:2192-2198` | certain | high | M4 |
| B-ACQ-05 | **Workers blocked by imports and torrent adds.** A worker waits up to 600 s for Sonarr/Radarr import and up to 90 s for qBittorrent add and confirmation; three finished downloads stop all new downloads for up to 10 minutes. *Should:* import and torrent tracking run outside download slots. | acq r16; place r41; `downloader/orchestrator.rs:3644-3690`, `:3086-3106` | certain | high | M2 |
| B-ACQ-06 | **Failed placement or import shown as `COMPLETED`.** The engine path writes `COMPLETED` on placement failure and import timeout; the torrent path keeps `IMPORTING`. *Should:* the failing step is shown and retryable on its own. | acq r33, Q6; place r49; `downloader/orchestrator.rs:3693-3765`, `:4252-4266` | certain | high | M2 |
| B-ACQ-07 | **State machine unused.** No caller uses `transition_to`; invalid transitions (`COMPLETED → IMPORTING`) happen; two capability tables disagree on pause and retry. *Should:* one transition function that rejects invalid moves. | acq r2, r3; `downloader/task.rs:416-428`, `:52-57`; `downloader/state_machine.rs:87-109` | certain | medium | M2 |
| B-ACQ-08 | **User actions and workers overwrite each other.** API and worker each write whole task copies; last write wins. A pause during `STARTING` can end `FAILED` "Download cancelled"; the add endpoint sets the TorBox strategy after the task is already claimable. *Should:* state changes are compare-and-set. | acq r9, r58; torrent e5; `api/downloads.rs:1102-1108`, `:970-993`; `downloader/orchestrator.rs:3512-3513` | certain | high | M2 |
| B-ACQ-09 | **Retry lost after five minutes.** Retry changes memory only; failed tasks are evicted after 300 s, then retry answers "not found"; retry and resume treat `retry_count` differently. *Should:* retry works on any failed acquisition, from the store. | acq r8, r67; `downloader/manager.rs:186-197`, `:585-597` | certain | medium | M2 |
| B-ACQ-10 | **Stored state wrong during download.** The database shows `STARTING` for the whole HTTP download and no progress; lists read from it are wrong after a crash. *Should:* state changes are stored at once and progress on a timer. | acq r7, r50; `downloader/orchestrator.rs:3511-3521` | certain | medium | M2 |
| B-ACQ-11 | **Duplicate workers.** Lowering then raising `max_concurrent` starts workers with existing ids; more downloads run than configured. *Should:* concurrency changes take effect exactly. | acq r17; `downloader/orchestrator.rs:4375-4387` | certain | medium | M2 |
| B-ACQ-12 | **Truncated file accepted.** `416` is taken as complete without a size check, and a stream that ends early is accepted. *Should:* the final size is checked against the expected size. | acq r22; `downloader/engine_simple.rs:210-213`, `:294-311` | suspected | high | M2 |
| B-ACQ-13 | **No idle timeout.** A connection that stops sending is abandoned only after 24 h. *Should:* a read timeout triggers a retry with resume. | acq r23; `downloader/engine_simple.rs:33` | suspected | medium | M2 |
| B-ACQ-14 | **Silent rescue folder.** An unwritable destination makes the engine write to `appData/downloads/rescue/`, invisible to Sonarr/Radarr, with no error. *Should:* fail with a clear error naming the folder. | acq r26; place r60; `downloader/engine_simple.rs:66-113`, `:155-179` | suspected | medium | M2 |
| B-ACQ-15 | **Fragile error classification.** Substring matching ("resolve" means DNS), the Fshare 403 rule applies to every host, and one `retry_count` for all error kinds is never reset by progress. *Should:* typed error classes per provider; retries reset on progress. | acq r29, r31; `downloader/error_classifier.rs:90-98`, `:189-210` | suspected | medium | M2 |
| B-ACQ-16 | **Link resolution errors not retried.** Any error from the host handler, including a temporary Fshare API error or rate limit, fails the task; TorBox link renewal fails the same way. *Should:* transient and rate-limit errors are retried with back-off. | acq r32; `downloader/orchestrator.rs:3428-3443`, `:3359-3371` | certain | high | M2 |
| B-ACQ-17 | **Old worker keeps writing.** Replace, delete and re-download do not cancel the running worker; re-download deletes `destination`, which after placement can be the library file. *Should:* cancel first; never delete library files. | acq r44; `downloader/manager.rs:114-135`; `downloader/orchestrator.rs:2500-2568` | suspected | high | M2 |
| B-ACQ-18 | **Unknown stored state restarts a download.** An unknown state string is read back as `QUEUED`. *Should:* refuse and report. | acq r5; `db/sqlite.rs:995-1008` | suspected | low | M2 |
| B-ACQ-19 | **No cancelled state.** Cancelling ends `FAILED` "Download cancelled". *Should:* `Cancelled`. | acq r66; `downloader/orchestrator.rs:3826-3852` | certain | low | M2 |
| B-ACQ-20 | **Library check never wired.** The check that rejects a grab already in the library has no caller. *Should:* a warning the user can override on the UI path; never on the Sonarr/Radarr path. | acq r46, Q2; `downloader/orchestrator.rs:2264-2357` | certain | low | M2 |
| B-ACQ-21 | **Panics in production paths.** `.expect` on HTTP client build, qBittorrent add and Fshare locks. *Should:* typed errors. | acq r69; fshare E10; stremio e1; `downloader/engine_simple.rs:35` | certain | low | M2 |

### 3.4 Placement and import (IMP)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-IMP-01 | **Upgrades never imported.** An existing library file counts as "already imported"; the new file stays in the download folder and confirmation succeeds at once. *Should:* an upgrade is placed and imported. | place r38, r45, open question 4; `downloader/orchestrator.rs:4837-4910`; `arr/client.rs:1053-1069` | certain | high | M5 |
| B-IMP-02 | **Failed torrent placement never retried.** The task sits in `IMPORTING`; the sync loop skips it and a restart only polls confirmation. *Should:* placement is a stored step that is retried. | place r50, r54; `downloader/orchestrator.rs:2695-2699`, `:2199-2201` | certain | high | M4 |
| B-IMP-03 | **Wrong or unwanted library additions.** A failed lookup (outage, bad key) counts as "not found" and triggers an add with quality profile 1; a TVDB lookup without a match adds the first search result; two code paths choose profile and root differently. *Should:* errors are errors; only an exact match is added, with the configured profile. | place r18, r19, r21; `arr/client.rs:425-427`, `:291-295`; `downloader/orchestrator.rs:4453-4485` | certain | high | M5 |
| B-IMP-04 | **Four path mappings, hard-coded prefixes.** Path mapping is implemented four ways with different rules; `/data/media/`, `/data/flasharr-download/`, `/data/downloads/` are hard-coded; torrent sources are re-rooted under Flasharr's base. *Should:* one mapping from configuration. | place r26, r27, r28; emu E67; `downloader/orchestrator.rs:4594-4636`, `:1406-1430` | certain | high | M2 |
| B-IMP-05 | **Unsanitised title in paths.** A `/` in a title creates a subdirectory. *Should:* titles are sanitised like folder names. | place r7; `downloader/orchestrator.rs:913-925` | certain | medium | M2 |
| B-IMP-06 | **Folder loses `(Year)`.** Rebuilding the destination after a better file name drops the year. *Should:* the folder chosen at creation is kept. | place r8; `downloader/orchestrator.rs:3393-3398` | suspected | low | M2 |
| B-IMP-07 | **Media type from category text.** An uncategorised TV task without season and episode is a movie. *Should:* media type comes from the request. | place r14; acq r57; `downloader/task.rs:462-485` | suspected | low | M2 |
| B-IMP-08 | **Rescans and their failures.** N placed files send N identical rescans; a failed rescan is ignored after a move but fails a torrent symlink. *Should:* one rescan per item, same reaction on both paths. | place r34, r40; `downloader/orchestrator.rs:4733-4751` | certain | low | M5 |
| B-IMP-09 | **Confirmation cannot tell.** No title fallback exists despite the comment; a TV task without an episode number can only time out; `hasFile` is true for an item that already had a file. *Should:* confirmation identifies this download's import. | place r44, r45; `arr/client.rs:816`, `:914-916` | certain | medium | M5 |
| B-IMP-10 | **Sonarr/Radarr client without timeout.** One hung request blocks a confirmation poll and, on the engine path, a download worker without limit. *Should:* every call is bounded. | place r64; `arr/client.rs:209` | certain | high | M5 |
| B-IMP-11 | **Content sniff accepts any file starting with `G`.** A single `0x47` byte passes as MPEG-TS. *Should:* a real container check. | place r30; `downloader/orchestrator.rs:397` | suspected | low | M2 |
| B-IMP-12 | **One extra video fails a season pack.** A pack with one unlabelled extra video without an episode number fails entirely. *Should:* the extra file is skipped and reported. | place r33 | suspected | medium | M2 |
| B-IMP-13 | **Series added, then TV task skipped.** A TV task without a season is skipped after the series may already have been added. *Should:* validate before adding. | place r32; `downloader/orchestrator.rs:4705-4720` | suspected | low | M5 |
| B-IMP-14 | **Backfill repeats itself.** A backfill scan starts no confirmation, so the task is picked again, including SABnzbd tasks Sonarr imports on its own. *Should:* each scan is tracked. | place r58; `downloader/orchestrator.rs:1724-1741` | suspected | low | M5 |
| B-IMP-15 | **Multi-file torrent source path.** The content sniff reads the torrent's directory, fails, and placement uses a stale destination. *Should:* multi-file torrents are placed file by file. | place r61; `downloader/orchestrator.rs:1948-1967` | suspected | medium | M4 |
| B-IMP-16 | **Import stuck without a Sonarr/Radarr id.** After a restart such a task stays `IMPORTING` forever. *Should:* it fails with a clear reason or the id is looked up. | acq r68; place r54; `downloader/orchestrator.rs:4165-4181` | suspected | medium | M5 |
| B-IMP-17 | **Removal after completion fails a good download.** Any `torrents_removed` event fails every active task of that hash, also during import. *Should:* once placed, removal is only recorded. | torrent Q20, open question 5; `downloader/orchestrator.rs:2622-2656` | suspected | medium | M4 |

### 3.5 Torrent, TorBox and qBittorrent (TOR)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-TOR-01 | **No fallback from the main screens.** Smart Search and Smart Grab send `torbox_http`; a 409 `torbox_resolution_failed` becomes a toast and the fallback offer is dropped. There is no automatic fallback anywhere. **Conflicts with decision.** *Should:* the acquisition continues through qBittorrent and the list says why. | torrent F1, F3; `fe:lib/stores/downloads.svelte.ts:833`; `sources/model.rs:155-189` | certain | high | M4 |
| B-TOR-02 | **Readiness wait of 1 to 10 s.** The cache-check timeout (default 3 s) is reused as the deadline for a cached torrent to become ready. *Should:* its own, longer wait, run as an acquisition step. | torrent T13, open question 1; `sources/torbox.rs:361-370` | suspected | high | M4 |
| B-TOR-03 | **Release title used as the file to pick.** For Prowlarr rows the frontend sends the release title as `source_filename`, which rarely equals a TorBox path, so selection fails with `Missing`. *Should:* select by path from the torrent's metadata, else by episode pattern. | torrent T15; `fe:lib/components/smart-search/resultUtils.ts:404`; `debrid/selection.rs:55-177` | suspected | high | M4 |
| B-TOR-04 | **Stremio file index on TorBox order.** `fileIdx` is the torrent's file order but is applied to TorBox's manifest order. *Should:* never select by index alone. | torrent T16, open question 3; `debrid/selection.rs:61-64` | suspected | medium | M4 |
| B-TOR-05 | **Multi-file grabs refused.** "TorBox multi-file acquisition is not representable"; season packs cannot go through TorBox. *Should:* several files per acquisition. | torrent T17; `sources/torbox.rs:399-404` | certain | high | M4 |
| B-TOR-06 | **Read with a side effect.** `GET /api/downloads/:id` requests a new TorBox link on every call. *Should:* reads never call providers. | torrent T21; `api/downloads.rs:766-770` | certain | medium | M4 |
| B-TOR-07 | **TorBox workflow inside the HTTP request.** Add, wait and link run synchronously in `POST /api/downloads`. *Should:* the request creates the acquisition; the steps run in the background. | torrent T10; `api/downloads.rs:915-944` | suspected | medium | M4 |
| B-TOR-08 | **Remote TorBox items never removed.** `cleanup` has no caller; deleting a TorBox task skips remote work; a failure after `createtorrent` leaves the remote item. *Should:* removed exactly once when finished or abandoned. | torrent T22; `sources/torbox.rs:442-448`; `api/downloads.rs:1018-1034` | certain | medium | M4 |
| B-TOR-09 | **TorBox calls without timeout.** Renewal and restart build clients with no timeout. *Should:* bounded. | torrent T23; `sources/torbox.rs:450-491` | suspected | medium | M4 |
| B-TOR-10 | **Unbounded cache-check batch.** `checkcached` is sent all hashes at once. *Should:* batched per TorBox's documented limit. | torrent T4, open question 2; `torbox/client.rs:126-154` | suspected | low | M4 |
| B-TOR-11 | **Two TorBox base URLs.** One path reads the stored base URL raw, the settings loader always returns a constant; they disagree for missing or old values. *Should:* one setting. | settings R29; `sources/torbox.rs:461-463`; `api/settings.rs:1681-1684` | suspected | medium | M4 |
| B-TOR-12 | **Orphan torrents.** A `.torrent` URL without a known hash is accepted by qBittorrent, then the task fails, leaving the torrent behind. *Should:* the hash is read from the metainfo before adding, or the torrent is found by tag. | torrent Q10; `downloader/orchestrator.rs:3152-3163` | certain | medium | M4 |
| B-TOR-13 | **Flasharr's torrents not tagged.** Only the instance default category marks them. *Should:* a tag plus a category. | torrent Q10, open question 4; `downloader/orchestrator.rs:3085-3091` | certain | low | M4 |
| B-TOR-14 | **qBittorrent errors look like "absent".** `torrents/info` returns an empty list on HTTP or JSON errors. *Should:* errors are errors. | torrent Q13; `torrent/qbittorrent.rs:822-852` | certain | medium | M4 |
| B-TOR-15 | **One slow instance delays the others.** One loop polls instances one after another. *Should:* one task per instance. | torrent Q14, open question 7; `torrent/instance_manager.rs:142-194` | suspected | medium | M4 |
| B-TOR-16 | **Wasteful polling.** Every poll also calls two version endpoints and `transfer/info` and writes to the database; the mirror consumer queries all active tasks per torrent event; a ticker saves every torrent task every 5 s. *Should:* versions on connect; changes applied in memory. | torrent Q15, Q19; acq r56; `torrent/instance_manager.rs:238-278`; `downloader/orchestrator.rs:2668-2699` | suspected | medium | M4 |
| B-TOR-17 | **qBittorrent configured twice.** Settings keys and instance rows are two sources of truth; edits to one do not reach the other. *Should:* plugin instances only. | torrent Q2; settings R13; `main.rs:331-360`; `api/settings.rs:1702-1764` | certain | medium | M4 |
| B-TOR-18 | **qBittorrent connection drops.** 51 sync retries with `error_kind=connection` in 29 h; each succeeded at the next attempt. Cause not known (qBittorrent runs behind a VPN container). *Should:* transient drops are retried quietly and persistent ones show in health. | evidence §qBittorrent; `torrent/instance_manager.rs:209` | observed | low | M4 |

### 3.6 Fshare (FSH)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-FSH-01 | **Full sync empties failed sources.** Previous items are loaded only in "only changed" mode, so in a full sync (start-up, sync button) a source with one failed request loses all items, while the log says "retained previous snapshot". *Should:* a failed source always keeps its items. | fshare r41, open question 7; `providers/fshare/folder_cache.rs:452-458`, `:957-979`; evidence §Folder cache (615 and 564 failed sources per run) | certain | high | M3 |
| B-FSH-02 | **A tenth of folder sources fail every sync.** About 430 HTTP 404 and 125 "retry budget exhausted" per two runs, out of 6,178 sources; a run takes 24 minutes. *Should:* dead sources are reported and can be pruned; the sync is faster. | evidence §Folder cache; fshare r38 | observed | medium | M3 |
| B-FSH-03 | **Every title mapped as TV, first result taken.** Sync gives every source category `auto`, so every TMDB mapping is stored as `tv`; the first TMDB result is taken without checking title or year. Smart Search drops cache items whose mapped type or id differs from the target; inference: hides Fshare movie results. *Should:* media type and year from the parsed name, title verified. | fshare r45, r46, open question 8; `providers/fshare/folder_cache.rs:424`, `:1319-1325`; `api/smart_search.rs:66-97` | certain | high | M3 |
| B-FSH-04 | **Logout leaves sessions.** Only the in-memory API session is cleared; after replacing the account the old account's saved session is reused, and web mode stays on with old cookies. *Should:* logout and account changes clear every session. | fshare r17; `providers/fshare/host.rs:1579-1584`, `:366-387` | certain | high | M2 |
| B-FSH-05 | **Error causes lost.** A failure on `api.fshare.vn` is not inspected; the cascade falls through and ends as "No download URL found", without invalidating the session. *Should:* expired session, missing file and quota are named and handled. | fshare r27; `providers/fshare/host.rs:1461-1466`, `:1107-1114` | suspected | high | M2 |
| B-FSH-06 | **Setup login differs from the handler.** The wizard tries only the host the code calls down, then the web form, and fails on non-JSON without falling back. *Should:* one login path. | fshare r18; settings R64; `api/setup/handlers.rs:99-140` | certain | medium | M2 |
| B-FSH-07 | **Login back-off over-counts.** One cascade records two or three failures. *Should:* one failure per attempt. | fshare r8; `providers/fshare/host.rs:475`, `:501`, `:628` | certain | low | M2 |
| B-FSH-08 | **Cascade decided by error text.** Falling to the next tier depends on substrings. *Should:* typed errors. | fshare r9; `providers/fshare/host.rs:414-421` | suspected | low | M2 |
| B-FSH-09 | **App key compiled in.** It cannot change without a build. *Should:* a plugin setting with today's value as default. | fshare r11, open question 3; `providers/fshare/host.rs:19-21` | suspected | low | M2 |
| B-FSH-10 | **Web login reported without confirmation.** A failed profile check still reports success. *Should:* success only when confirmed. | fshare r13; `providers/fshare/host.rs:856-863` | suspected | low | M2 |
| B-FSH-11 | **Account status is fiction.** `can_download` is always true; `traffic_left` holds serialised JSON; listing always shows zero quota and active; the two rank rules differ. *Should:* real quota, expiry and rank. | fshare r19, r20, r22; `providers/fshare/host.rs:1221-1226`; `providers/fshare/accounts.rs:68-99` | certain | medium | M2 |
| B-FSH-12 | **Link acceptance rules disagree.** The registry accepts any URL containing `fshare.vn`, the locator is stricter, and links with `des` or `token` are rejected at queue time. *Should:* one parser. | fshare r3, r55; `providers/fshare/host.rs:1237-1239`; `sources/fshare.rs:5-31` | suspected | low | M2 |
| B-FSH-13 | **Back-off holds the semaphore.** Retry sleeps keep the permit and stall other folders. *Should:* release while waiting. | fshare r38; `providers/fshare/folder_cache.rs:1648`, `:1663-1703` | suspected | medium | M3 |
| B-FSH-14 | **HTML error page empties a folder.** A page that parses to zero items ends the folder as empty. *Should:* treated as a failure. | fshare r42; `providers/fshare/folder_cache.rs:717`, `:763-765` | suspected | medium | M3 |
| B-FSH-15 | **"Only changed" mode misses changes.** Only page 1 is compared, and at the first unchanged folder every retained item of the source is added back, so deleted items survive. *Should:* change detection per folder. | fshare r43; `providers/fshare/folder_cache.rs:718-761` | suspected | medium | M3 |
| B-FSH-16 | **Sync status stuck at "syncing".** A crash mid-sync is never reset. *Should:* reset on start. | fshare r47; `providers/fshare/folder_cache.rs:235-243` | certain | low | M3 |
| B-FSH-17 | **Sync errors not kept.** Only a generic `last_error` is stored. *Should:* the real errors are stored. | fshare r48; `providers/fshare/folder_cache.rs:188-211` | suspected | low | M3 |
| B-FSH-18 | **Query variants drop the season.** `Episode 2` and `E02` can match another season unless the caller filters. *Should:* variants keep the season. | fshare r50; `providers/fshare/folder_cache.rs:1882-1936` | suspected | low | M3 |
| B-FSH-19 | **Ambiguity check reads group names.** Any `E` plus digits counts, also inside release-group names. *Should:* only episode tokens. | fshare r54; `providers/fshare/season_search.rs:326-343` | suspected | low | M3 |
| B-FSH-20 | **Requests without timeout.** File info and `HEAD` checks use the client default of 300 s. *Should:* bounded per request. | fshare E5; `hosts/mod.rs:17` | suspected | medium | M2 |

### 3.7 Realtime and UI (RT)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-RT-01 | **One message per torrent.** Every poll emits an upsert per changed torrent of the instance (not only Flasharr's), each socket forwards it at once and re-reads all tasks for it. *Should:* batched deltas per tick, only for subscribed views. | map 3.4-1, 3.4-2; torrent Q18; `torrent/instance_manager.rs:261-266`; `websocket/mod.rs:354-379` | certain | high | M1 |
| B-RT-02 | **Dropped messages never repaired.** A lagging receiver skips messages with no resync; the downloads cache listener even stops for good on its first lag. *Should:* a gap triggers a resync of that topic. | map 3.4-3; torrent E11; acq r55; `websocket/mod.rs:327-331`, `:381-383`; `downloader/manager.rs:554` | certain | high | M1 |
| B-RT-03 | **Duplicate messages.** Every state change is sent at once and again in the next batch; progress comes through two channels, each triggering a task lookup per socket. *Should:* one event per change. | acq r52; map 3.4-4; `websocket/mod.rs:291-307`, `:309-314`, `:389-398` | certain | medium | M1 |
| B-RT-04 | **Removals never reach the browser.** No code publishes the removal event. *Should:* removals are events. | acq r53; `websocket/mod.rs:315-324` | certain | high | M2 |
| B-RT-05 | **Stats query per tab every 2 s.** Engine stats run a database count per open tab. *Should:* computed once, published on change. | acq r52; `downloader/orchestrator.rs:1759-1788` | suspected | low | M2 |
| B-RT-06 | **Instance metadata frozen per socket.** Instances added after a socket connected appear without metadata. *Should:* metadata changes are events. | map 3.4-5; `websocket/mod.rs:229-230` | suspected | low | M6 |
| B-RT-07 | **Console flooded.** The client logs every message by default; heartbeats log "No handlers registered". *Should:* no logging by default. | map 3.4-6; `fe:lib/stores/websocket.ts:78`, `:184` | certain | low | M1 |
| B-RT-08 | **Reconnection gives up.** After 10 attempts (about 9.5 minutes) the client stops for good. *Should:* reconnect with capped back-off forever and resync. | map 3.4-7; `fe:lib/stores/websocket.ts:76-77`, `:235-246` | certain | high | M1 |
| B-RT-09 | **Focus sends live probes.** Every focus or tab switch sends four requests, one probing Sonarr, Radarr and Prowlarr. *Should:* no requests on focus beyond a resync when the socket was down. | map 3.4-8; `fe:lib/stores/system.ts:604-620`; `api/settings.rs:649-660` | certain | medium | M1 |
| B-RT-10 | **Slow health check from every tab.** Sequential live checks every 30 s per tab, aborted by the browser at 8 s. *Should:* checks run on the server on their own schedule and publish results. | map 3.4-9; `fe:lib/components/StatusChecker.svelte:124`, `:157`; `api/health.rs:47-53` | suspected | medium | M1 |
| B-RT-11 | **Events cause full reloads.** N added tasks cause N batch reloads; each removal fetches the Sonarr/Radarr library live; each torrent action reloads the whole list. *Should:* events update the stores. | map 3.4-11, 3.3; `fe:lib/stores/downloads.svelte.ts:1179` | certain | medium | M2 |
| B-RT-12 | **Speed is a session average.** Speed and ETA react slowly to slowdowns and stalls. *Should:* a recent rate. | acq r48; `downloader/engine_simple.rs:264-269` | suspected | medium | M2 |
| B-RT-13 | **Progress can step backwards.** Each report spawns its own write task, which can land out of order. *Should:* ordered updates. | acq r49; `downloader/orchestrator.rs:3536-3550` | suspected | medium | M2 |
| B-RT-14 | **Unknown API paths answer HTML 200.** Only one literal path returns a JSON 404; everything else gets `index.html`, so a wrong path shows as a JSON parse error. *Should:* JSON 404 for every unknown `/api/` path. | map 6-1; settings E18; `main.rs:569-570` | certain | medium | M1 |
| B-RT-15 | **Fixed integration URLs.** Settings show `http://flasharr:8484/...` and `http://0.0.0.0:8484/newznab`. *Should:* built from the configured public URL. | map 6-5; settings R5; `fe:lib/components/settings/IntegrationCards.svelte:85` | certain | medium | M5 |

### 3.8 Settings, auth and security (SEC)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-SEC-01 | **Routes open without login.** Search, TMDB and discovery routes need no session; `/api/health/status` is public and calls Sonarr, Radarr and Fshare on every request. Production keeps this until cutover (decision D5). *Should:* only health, login and first-run setup are public. | AUDIT R5; settings R51; search r1; map 6-2; `main.rs:540-543`, `:531` | certain | high | M1 |
| B-SEC-02 | **Setup routes and the indexer key.** Setup routes are open until the first user exists; one returns the indexer key in clear and creates a new one on any read error. *Should:* setup closes with the first user; keys are never returned. | AUDIT R6; settings R53, R61; `api/setup/handlers.rs:458-470` | certain | high | M1 |
| B-SEC-03 | **Secrets in plaintext.** Fshare password and sessions, qBittorrent password, Sonarr, Radarr, Prowlarr and TorBox keys are stored unencrypted. *Should:* encrypted at rest (`adr/0006`). | AUDIT R7; settings 5.2; torrent Q3; `providers/fshare/accounts.rs:118` | certain | high | M1 |
| B-SEC-04 | **Account removal writes keys to a file.** Removing the Fshare account saves the merged config, including Sonarr, Radarr, TMDB and TVDB keys, to `config.toml` in plaintext. *Should:* secrets never written to config files. | settings R12; `providers/fshare/accounts.rs:211-215` | certain | high | M1 |
| B-SEC-05 | **TorBox key in error messages.** `requestdl` carries the key in the URL; on a transport error reqwest's message includes the URL and reaches the browser or the task error. *Should:* keys never appear in errors. | torrent T20; `torbox/client.rs:374-384`; `downloader/orchestrator.rs:3486-3489` | certain | high | M4 |
| B-SEC-06 | **Prowlarr key stored and sent on.** A keyed Prowlarr URL can be stored in `downloads.url`, handed to qBittorrent and included in error text. *Should:* download references are opaque; keys stay server-side. | torrent P17, S7; `sources/torrent.rs:646-657`, `:436-438` | suspected | medium | M3 |
| B-SEC-07 | **Session cookie in the log.** The Fshare web login logs the first 60 characters of the session cookie at INFO. *Should:* never. | fshare r16; `providers/fshare/host.rs:778-786` | certain | high | M2 |
| B-SEC-08 | **Login throttle shared and spoofable.** The client identity is `X-Forwarded-For` or `unknown`: eight failures from anyone lock every direct client out, and a changing header is never throttled. *Should:* the socket address unless a trusted proxy is configured. | settings R48; AUDIT R8; `api/auth.rs:392-400` | certain | medium | M1 |
| B-SEC-09 | **Key comparison and transport.** The API key is compared with `==` and accepted as a query parameter. *Should:* constant-time comparison; the parameter only where Sonarr/Radarr need it. | AUDIT R8; emu E5; `api/auth.rs:253` | suspected | low | M1 |
| B-SEC-10 | **Hard-coded CORS origins.** Four origins in the source, two of them LAN addresses of one deployment. *Should:* same-origin by default, configurable. | settings R52; AUDIT R8; `main.rs:572-578` | suspected | low | M1 |
| B-SEC-11 | **Setup tests forward keys.** Setup test handlers follow redirects and send the API key to any URL. *Should:* no redirects with keys, as the settings probes already do. | settings R62; `api/setup/handlers.rs:8-13`, `:316-322` | certain | medium | M2 |
| B-SEC-12 | **SSRF guard gaps.** Some reserved ranges and IPv6 prefixes embedding IPv4 are not blocked; the Fshare folder-list URL is fetched with no private-address guard. *Should:* one guard for every user-supplied URL. | torrent S2; fshare r34; `sources/torrent.rs:168-193`; `providers/fshare/folder_cache.rs:380-413` | suspected | medium | M3 |
| B-SEC-13 | **Download settings lost at restart.** Directory and concurrency saved in settings or the wizard are never read; startup uses the config file, although the answer says "saved and applied". *Should:* saved settings are what runs. | settings R9, R59; `main.rs:233-236`; `api/settings.rs:899` | certain | high | M2 |
| B-SEC-14 | **Environment and config ignored.** Nested config keys cannot be set by environment variable; `server.host` is never used to bind. *Should:* documented variables that work. | settings R4, R5; `main.rs:213`, `:628` | certain | medium | M1 |
| B-SEC-15 | **Three TMDB key fallbacks.** A key only in `config.toml` is seen by one path, not the other two; the source label is wrong. *Should:* one key source. | settings R11, R32; `api/metadata_settings.rs:266-273`; `constants.rs:2-4` | suspected | medium | M3 |
| B-SEC-16 | **Settings read and write stubs.** `GET /api/settings` returns the start-up config, not live values; `PUT` always fails "not yet implemented". *Should:* typed sections that read and write live values. | settings R15, R16; `api/settings.rs:695-735` | certain | low | M1 |
| B-SEC-17 | **Probes that cannot pass.** The settings probe replaces the URL path, so a base path never works; test and save resolve keys differently. *Should:* one probe, base paths kept. | settings E6, E7; `api/settings.rs:597`, `:1802-1811` | suspected | medium | M5 |
| B-SEC-18 | **Wizard saves without checks and half-completes.** Sonarr and Radarr are saved enabled without a probe; `complete` returns early after partial writes and reports database failures as success. *Should:* validate, then write all or nothing. | settings R63, E16; `api/setup/handlers.rs:521-532`, `:584-597` | suspected | medium | M1 |
| B-SEC-19 | **Two "setup done" tests.** Layout and wizard disagree and bounce the user. *Should:* one flag. | settings R58; `fe:routes/+layout.svelte:144-147`; `fe:routes/setup/+page.svelte:29-33` | suspected | low | M1 |
| B-SEC-20 | **Data directory resolved four ways.** Three spellings of the default. *Should:* one. | settings R14; `config.rs:132-134`; `downloader/engine_simple.rs:97-99` | suspected | low | M1 |
| B-SEC-21 | **No range check on download settings.** Concurrency and segments accept 0. *Should:* validated. | settings E11; `api/settings.rs:863-864` | suspected | low | M2 |

### 3.9 Other (OTH)

| ID | Bug | Evidence | Conf. | Sev. | MS |
|---|---|---|---|---|---|
| B-OTH-01 | **Health misreports.** Fshare is healthy whenever the handler is registered; the webhook check always says healthy and the WebSocket check always "Ready"; Prowlarr, Stremio, TorBox and qBittorrent have no entry. *Should:* each configured instance reports a real check. | fshare r58; map 3.4-10; evidence §Probes (environment checks); `api/health.rs:147-161`, `:197`, `:210-221` | observed | medium | M1 |
| B-OTH-02 | **Four error shapes.** Bare status codes, tuples, ad-hoc JSON, `200` with `success: false`; database failures returned as 400. *Should:* one error body (`adr/0005`). | AUDIT R14; settings E10; map 6-3 | certain | medium | M1 |
| B-OTH-03 | **Running build unknown.** Health reported `1.0.0` with no commit. Fixed in M0-5 for the new server. *Should:* health reports the commit. | AUDIT R4 | certain | low | M1 |

## 4. Minor

No user-visible effect. No scenario; the rewrite does not carry them over.

| ID | Item | Citation |
|---|---|---|
| B-MIN-01 | `search_cache` is read on every search and never written | search 2.12; `api/smart_search.rs:1091`, `:1640` |
| B-MIN-02 | "Bộ Bộ" debug logging on every TV search | search r57; `api/smart_search.rs:2067-2076` |
| B-MIN-03 | Dead debrid and torrent code: `AvailabilityService`, `CachePolicy`, `torrent/normalize.rs`, unused qBittorrent helpers, unused `sources/model.rs` constructors | torrent dead-code table; `debrid/mod.rs:76-245`; `torrent/mod.rs:6-11` |
| B-MIN-04 | Six Prowlarr entry points with no caller; four dedupe-key and five result-row implementations | search 2.13 |
| B-MIN-05 | `/api/folder-source/scan` expects JSON where sync reads text; never called | fshare r35, E7; `providers/fshare/folder.rs:304-334` |
| B-MIN-06 | Comments that contradict the code (import from the shared folder, "arr imported autonomously", "no key required") | place r37, r39; settings R51; `main.rs:509` |
| B-MIN-07 | Provider behaviour chosen by string comparison instead of an interface | acq r57; AUDIT R29 |
| B-MIN-08 | Tests that assert nothing, and ten indexer tests that call no production code | stremio test appendix; emu section 6 |
| B-MIN-09 | The four TorBox tests need a fixture that is missing | AUDIT R1; evidence §Tests |
| B-MIN-10 | Unused config: `[indexer]`, cache TTLs, `fshare.session_id`; Jellyfin keys written and never read | settings R6, R7, R60 |
| B-MIN-11 | `api/sabnzbd_helpers.rs` never declared; `tvdb_to_tmdb` has no caller | emu DROP rows |
| B-MIN-12 | `searchTMDB` calls a path that does not exist; it has no caller | map 5-1; `fe:lib/services/tmdb.ts:326` |
| B-MIN-13 | `StateChanged` events carry `old_state` equal to `new_state` | acq r54; `downloader/orchestrator.rs:2064-2070` |
| B-MIN-14 | An Fshare download is labelled with the qBittorrent strategy | fshare r56; `sources/fshare.rs:25` |
| B-MIN-15 | Duplicate detection turns errors into 409 by matching the text "already exists" | acq r42; `api/downloads.rs:994-999` |
| B-MIN-16 | `STREMIO://` with capitals is refused; the Stremio key decoder can panic on non-ASCII input | stremio e1, e3; `stremio/parser.rs:69-75`; `stremio/registry.rs:161-169` |
| B-MIN-17 | Duplicate route mounts (discovery twice, Newznab twice, accounts twice) | map 6-4; `main.rs:542-543`, `:559-560` |
