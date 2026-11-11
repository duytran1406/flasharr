# Evidence for the bug list: production logs and legacy tests

Collected 2026-11-11 by the main session for task M0-8. Read-only. No raw log lines are stored here; values that could identify accounts, URLs or files were normalised before counting.

## Production logs

Source: `docker logs --since 168h flasharr` on LXC 112. The container had been up about 29 hours, so the window is roughly 2026-11-10 03:26 UTC to 2026-11-11 08:40 UTC. Production image `sha256:e410e0aa…03bf`.

| Measure | Value |
|---|---|
| Lines | 12,135 (INFO 10,841, WARN 1,233, ERROR 0) |
| WARN by module | `providers::fshare::folder_cache` 1,182; `torrent::instance_manager` 51 |

### Searches from Sonarr and Radarr (Newznab emulation)

| Measure | Value |
|---|---|
| Newznab requests | 191 (`tvsearch` 131, `movie` 58, `caps` 2), all with the API key present |
| Results returned to Sonarr/Radarr (`Converted SmartSearchResponse: N results`) | **0 in all 189 searches** |
| Quality groups in the Smart Search response handed to the Newznab layer | **0 in all 189**, so the resolution filter (`api/indexer.rs:522`) had nothing to drop |
| Resolution filter in those requests | `2160p` in 58, `1080p` in 131 |
| The same log line reports `TMDB: None None` | in all 189 lines: the title and year used to name results were not resolved (`api/indexer.rs:564-571`) |
| Prowlarr results mapped | 0 in 187 searches, 1 to 9 in 2 |
| Fshare folder cache matches for TV | 1 to 9 in 58 searches, 0 in 131 |
| `Valid results count` after filtering (TV) | **0 in all 131** |

Phase timings of Smart Search (`Smart Search phase timing`, milliseconds):

| Phase | n | p50 | p90 | max |
|---|---|---|---|---|
| `prowlarr_discovery` | 189 | 20,001 | 20,004 | 20,046 |
| `stremio` | 189 | 20,001 | 20,005 | 20,046 |
| `hash_resolution` | 189 | 0 | 0 | 2,618 |
| `inspection` | 189 | 0 | 0 | 4 |
| `torbox` (orchestrator) | 189 | 0 | 0 | 0 |
| `total` (orchestrator) | 189 | 21,040 | 21,593 | 45,000 |

Inference: Prowlarr and Stremio both end at almost exactly 20 seconds in every search, which is what a fixed 20-second deadline looks like when the source does not answer in time or the result is not collected. Every search therefore takes about 21 seconds and returns at once. The TorBox phase never runs because there are no torrent candidates. Torrent inspection totals over all searches: selected 0, inspected 0, unavailable 4.

### Fshare folder cache

| Measure | Value |
|---|---|
| Folder sources synced | 6,178 |
| Sync runs in window | 2 (03:36 to 04:09, and the daily run 18:00 to 18:24) |
| Errors per run | 615 and 564 (about 10% of sources) |
| Error kinds (both runs) | HTTP 404 Not Found about 430; "Retry budget exhausted" 125 |
| Behaviour on error | "retained previous snapshot and continued" |
| Daily run | 24,814 items from 6,178 sources in 1,456.9 s |

### qBittorrent

51 warnings `qBittorrent sync retry instance_id=default attempt=1 error_kind=connection` over the window, the last at 2026-11-11 08:26 UTC. Every retry is attempt 1, so the next attempt succeeded each time.

### Sonarr and Radarr polling

`SABnzbd API request - mode: queue` and `mode: history` were logged 2,363 times each, about one pair every 44 seconds. This is Sonarr and Radarr polling the download-client emulation, not the Flasharr UI.

## Read-only probes of production, 2026-11-11

Three searches through the open route `POST /api/search/smart` (AUDIT R5), with the body the UI sends (`fe:lib/components/SmartSearchModal.svelte:115-134`). TMDB ids were looked up through production's own `GET /api/tmdb/search`: Inception 27205, Breaking Bad 1396.

| Search | HTTP | Time | Results | Source states reported |
|---|---|---|---|---|
| Movie: Inception 2010 | 200 | 30.0 s | 0 | fshare `partial` "Smart Search request timed out"; torbox `ok` "0 cached results"; no `torrent` or `stremio` entry at all |
| Episode: Breaking Bad S01E01 | 200 | 21.6 s | 0 | fshare `unavailable` "Fshare returned no results"; torrent `unavailable` "Prowlarr did not complete 8 requests (timeout)" (planned 13, attempted 8, succeeded 0, timed out 8, truncated 5); stremio `no_results` (4 calls, all add-ons healthy); torbox `ok` "0 cached results" |
| Season: Breaking Bad season 1 | 200 | 20.7 s | 0 | fshare `unavailable`; torrent `unavailable` "Prowlarr did not complete 7 requests (timeout)" (7 of 7 timed out); stremio `no_results` "Stremio returned no season results" (28 calls, all healthy, 0 episodes covered); torbox `ok` |

Inference: Breaking Bad and Inception are among the most widely released titles, so zero results from every source points at the search pipeline or its connections, not at missing content.

Environment checks:

- `GET /api/health/status` (public) reports Sonarr, Radarr, Fshare, the database and the WebSocket as healthy and overall `degraded` because a speed-test service refuses connections. It has no entry for Prowlarr, Stremio add-ons, TorBox or qBittorrent.
- Prowlarr, qBittorrent and FlareSolverr run on LXC 112 inside the network of the `gluetun` VPN container, which publishes Prowlarr's port 9696. Flasharr runs on its own Docker network.
- `GET http://192.168.1.112:9696/ping` answered HTTP 200 in under 1 ms from VM200 and from inside the `flasharr` container. Prowlarr itself is up and reachable; whether its indexers answer searches within 20 seconds was not measured. A probe that would have read Prowlarr's URL and key from the production database inside the LXC (without printing them) and timed one search was refused by this session's permission check as a production read, and was not attempted another way. `specs/search.md` adds a code-side cause: every (lane, indexer) pair sends the same aggregate request, up to 15 identical requests per search (`api/search.rs:1944-1956`, `:2047-2075`).

## Legacy tests

Run on a scratch copy of `backend-legacy` with an empty stand-in for the missing fixture `tests/fixtures/torbox/phase9c_cached_file_zero.json` (AUDIT R1). `cargo test --no-fail-fast`, rustc 1.99.1.

| Binary | Passed | Failed | Ignored |
|---|---|---|---|
| `flasharr` (unit tests) | 522 | 4 | 1 |
| second test binary | 5 | 0 | 0 |

The four failures are exactly the four tests that read the missing fixture:

- `torbox::client::tests::cached_or_completed_requires_present_nonempty_valid_manifest`
- `torbox::client::tests::production_cached_payload_with_file_zero_is_remote_ready`
- `torbox::client::tests::ready_manifest_rejects_zero_size_empty_name_and_missing_id`
- `torbox::client::tests::torrent_info_injects_requested_hash_when_response_omits_it`

So, apart from the missing fixture, the legacy unit tests pass. The broken behaviour seen in production is not covered by any failing test.
