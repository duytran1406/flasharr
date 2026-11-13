# M3. Search

**Goal:** one search over Fshare, Prowlarr and Stremio add-ons whose results arrive per source, are grouped by release, keep a stable order, and can be grabbed.

**Exit criteria, on staging:**
- Searching a movie or an episode shows each source's status, and results appear as each source answers.
- The same release offered by several sources is one group with source badges.
- Rows already on screen do not jump when more results arrive.
- Grabbing an Fshare result creates an acquisition that completes (M2 path).
- Every M3 scenario in `ACCEPTANCE.md` passes, including the results-screen bugs from `BUGS.md`.

| ID | Task | Tier | Depends on | Lane |
|---|---|---|---|---|
| M3-0 | Kickoff | Top | M2 | |
| M3-1 | TMDB and TVDB adapters | Mid | M1-2 | adapter |
| M3-2 | Release parsing and scoring | Mid | M1-1 | |
| M3-3 | Fshare search source | Mid | M2-1, M3-2 | |
| M3-4 | Catalog index and Fshare folder crawler | Top, then Mid | M2-1, M1-3 | |
| M3-5 | Prowlarr source | Mid | M1-2, M3-2 | adapter |
| M3-6 | Stremio add-on source | Mid | M1-2, M3-2 | adapter |
| M3-7 | Search service | Top | M3-2 | |
| M3-8 | Search API | Mid | M3-7 | |
| M3-9a | Results screen design | Top, main session | M0-8 | |
| M3-9b | Results screen build | Mid | M3-8, M3-9a | |
| M3-10 | Staging check | Cheap, main session | all | |

Tasks in the adapter lane may start as soon as M1-2 is accepted. They follow the folder layout, fixture rules and test style that M2-1 set.

**Kickoff changes (2026-11-13, M3-0), checked against `v2` after M2-7:**

- Every M3 scenario now has a "Must pass" line. Before this, only M3-1 had one.
- `core/src/domain/release/` already exists with `model.rs` (`Release`, `ReleaseCandidate`, `Coverage`, `Resolution`, `CacheState`). M3-2 adds the parser, tokenizer, matcher and scorer beside it and exports them from `mod.rs`; it does not redefine those types.
- `providers/src/common/net_guard.rs` already exists (198 lines) with `is_disallowed_ip`, `check_resolved` and `plan_redirect`, ported in M2-1. M3-5 fills the remaining tests and the resolving fetch wrapper; it does not create the file.
- `Topic::Search { search: SearchId }` already exists in `core/src/domain/event.rs`, and `SearchSource`, `SearchQuery`, `SearchCaps` and `RawCandidate` are frozen ports (`adr/0008`). No port change is needed for M3.
- `MetadataProvider`, `CacheChecker` and `LibraryPort` are frozen. B-SRCH-07 ("Sonarr's series list is fetched at most once") reads through `LibraryPort`; it needs no new port.
- Legacy test counts, counted: `search_scoring_tests.rs` 14, `fshare/search.rs` 2 (the block said 6), `fshare/season_search.rs` 4, `fshare/folder_cache.rs` 24, `fshare/folder.rs` 6, `sources/torrent.rs` 26, `api/tmdb.rs` 26, `stremio/*` 42. M3-3 ports 6 search tests including the four in `season_search.rs`.
- `folder_cache.rs` holds a `std::sync::Mutex` over `SyncProgress` and drops it before any await; the `tokio::sync::Mutex` at line 35 is the async one and is correct. The check M3-4 asks for is therefore already answered: there is no lock held across an await to fix.
- A-M2-6 (picking files from an Fshare folder link) moves to M3-4: a folder link is search-and-crawl only until the catalog exists.

---

### M3-1. TMDB and TVDB adapters
- **Read:** legacy `services/tmdb_service.rs`, `services/tvdb_service.rs`, `api/tmdb.rs` (26 tests), `api/discovery.rs`, `services/discovery_service.rs`, `metadata/ids.rs`; `specs/search.md` (id conversion).
- **Create:** `providers/src/tmdb/{mod,client,models,mapper,settings}.rs`, `providers/src/tvdb/{mod,client,models,settings}.rs`, fixtures and contract tests; `store/migrations/0004_metadata_cache.sql`, `store/src/repos/metadata_cache.rs`.
- **Do:** implement `MetadataProvider`: details with alternative titles and external ids, seasons and episodes, id resolution (TVDB or IMDb to TMDB), trending, discover with filters, title search. API keys are secrets. Responses are cached in `metadata_cache` with an expiry per kind. Port the tests in `api/tmdb.rs` that test mapping.
- **Do not:** build the image proxy here; it is a server route in M7-1.
- **Must pass** (`ACCEPTANCE.md` part B): B-SEC-15.

### M3-2. Release parsing and scoring
- **Read:** `specs/search.md` (scoring); AUDIT section 3 "What is worth porting".
- **Port from legacy:** `utils/parser.rs`, `smart_tokenizer.rs`, `title_matcher.rs`, `unified_scorer.rs`, `batch_utils.rs`, `status_utils.rs`, `search_scoring_tests.rs`, `torrent/evidence.rs`, the pure parts of `torrent/normalize.rs`, `stremio/parser.rs`.
- **Create:** `core/src/domain/release/{parse,tokens,quality,episodes,title_match,score,evidence,identity}.rs` and test files beside them.
- **Do:** move the logic unchanged, split so no file passes 500 lines (`smart_tokenizer.rs` is 1,143). Remove the one `crate::api` import in `title_matcher.rs` by moving the type it needs into the domain. Port every test (at least 55 across these files). `identity.rs` defines when two candidates are the same release: same info hash, or same hosted file id.
- **Rule:** behaviour changes only where `specs/search.md` marks a rule `FIX`. List each in the report.
- **Verify:** the ported tests pass with the same assertions.
- **Must pass** (`ACCEPTANCE.md` part B): B-SRCH-12, B-SRCH-13 (identity half), B-SRCH-17, B-SRCH-18, B-SRCH-19.

### M3-3. Fshare search source
- **Read:** `specs/fshare.md` (search, season search); legacy `providers/fshare/search.rs`, `season_search.rs`.
- **Create:** `providers/src/fshare/{search,season_search}.rs`, fixtures, tests.
- **Do:** implement `SearchSource` using the Fshare API search. Return raw candidates with hosted-file or hosted-folder locators. Port the 6 legacy tests. No ranking in the provider.
- **Must pass** (`ACCEPTANCE.md` part B): B-FSH-18 (the query and name fixtures; the parsing half is M3-2's).

### M3-4. Catalog index and Fshare folder crawler
- **Read:** `specs/fshare.md` (folder cache); ARCHITECTURE section 4 (`CatalogIndex`); legacy `providers/fshare/folder_cache.rs` (2,829 lines, 24 tests), `folder.rs` (1,205), `fshare_folder_list.txt` in the repo root.
- **Part A, Top:** design `CatalogIndex` (add a source, upsert a batch of items, mark a crawl complete, query by media and by text, remove a source) and the schema for `store/migrations/0003_catalog.sql`. Write it into ARCHITECTURE section 4 and get it reviewed.
- **Part B, Mid. Create:** `store/src/repos/catalog.rs`; `providers/src/fshare/folders/{mod,crawler,sync,model,source}.rs`; `server/src/http/routes/catalog.rs`.
- **Do:** the crawler walks configured Fshare folders with a concurrency limit and incremental re-crawl as the spec describes, and writes through `CatalogIndex`. `source.rs` implements `SearchSource` by querying the index. Sync runs as a supervised background task and on demand. Endpoints to list, add, remove and re-sync folder sources. Replace the 41 `println!` calls of the legacy file with `tracing`. Port the tests that still apply.
- **Check and report:** whether the legacy code holds a `std::sync::Mutex` across an await (`folder_cache.rs:36`, `folder.rs:20`); the new code must not.
- **Must pass** (`ACCEPTANCE.md` part B): A-M2-6 (folder link: choose files, each becomes an acquisition), B-FSH-01, B-FSH-13, B-FSH-14, B-FSH-15, B-FSH-16, B-FSH-17; B-FSH-02, B-FSH-03 at the staging check (M3-10).

### M3-5. Prowlarr source
- **Read:** `specs/torrent-debrid.md` (Prowlarr, download references, SSRF); legacy `api/search.rs` (`search_prowlarr_intent_until`, `enrich_prowlarr_candidates`), `sources/torrent.rs` (26 tests).
- **Create:** `providers/src/prowlarr/{mod,client,models,source,download_ref,settings}.rs`, fixtures, tests; fill in `providers/src/common/net_guard.rs` from legacy `sources/torrent.rs:172-296` with its tests.
- **Do:** implement `SearchSource`. Candidates carry a torrent locator with the info hash when known. A download URL containing the Prowlarr API key is kept on the server behind an opaque reference; the candidate carries only the reference. Fetching a `.torrent` goes through `net_guard` (no private or loopback addresses unless the configured Prowlarr host itself, redirects pinned).
- **Tests:** contract tests; the guard's tests; a test that no serialized candidate contains the API key.
- **Must pass** (`ACCEPTANCE.md` part B): B-SRCH-04, B-SRCH-23, B-SEC-06, B-SEC-12; B-SRCH-03 at the staging check (M3-10).

### M3-6. Stremio add-on source
- **Read:** `specs/stremio.md`; legacy `stremio/*` (2,504 lines, 42 tests).
- **Create:** `providers/src/stremio/{mod,client,manifest,streams,season,source,settings}.rs`, fixtures, tests.
- **Do:** implement `SearchSource` over each configured add-on instance. Add-on URLs can contain tokens, so they are secrets. Add-on URLs are user-supplied and go through `net_guard`. Port the tests. Stream title parsing lives in the domain (M3-2); this module only maps add-on responses to raw candidates.
- **Must pass** (`ACCEPTANCE.md` part B): B-SRCH-16, B-SRCH-25, B-SRCH-27; B-SRCH-26 at the staging check (M3-10).

### M3-7. Search service
- **Read:** `specs/search.md`; ARCHITECTURE section 6; `ACCEPTANCE.md` (M3 scenarios).
- **Create:** `core/src/app/search/{mod,service,session,intent,fanout,group,rank,order,refs}.rs`.
- **Do:**
  - `intent.rs`: movie, episode, season, series, free text. Builds one `SearchQuery` per source from media details and alternative titles.
  - `fanout.rs`: run every enabled source with a per-source timeout, an overall deadline and a concurrency cap. A failing source produces `source_failed` and does not stop the others. Dropping the session cancels outstanding calls.
  - `group.rs`: group candidates by `identity`, then by coverage (movie, episode, season pack).
  - `rank.rs`: score groups with the domain scorer.
  - `order.rs`: the stable-order rule in ARCHITECTURE section 6, as a pure function from (current list, new groups) to (insert positions), with tests.
  - `session.rs`: a session keeps its results for a short time so that a grab can refer to a candidate id, and so the Newznab emulation can reuse it.
  - `refs.rs`: the opaque download references.
- **Tests, against fake sources:** one slow source does not delay the others; a failing source; cancel; deadline; duplicate release from three sources becomes one group; ordering is stable across arrivals; final ranks.
- **Do not:** name a provider in this module.
- **Must pass** (`ACCEPTANCE.md` part B): B-SRCH-02, B-SRCH-05, B-SRCH-06, B-SRCH-07, B-SRCH-09, B-SRCH-11, B-SRCH-13 (grouping half), B-SRCH-15. Scenarios A-M3-1 to A-M3-6 (part A) are proven here against fake sources and again on staging (M3-10).

### M3-8. Search API
- **Create:** `server/src/http/routes/searches.rs`, `server/src/http/dto/searches.rs`.
- **Do:** `POST /api/searches` returns a session id. The session's events are published on topic `search:<id>` and reach the browser over the WebSocket of M1-7; a late subscriber gets a replay of what has already arrived. `DELETE /api/searches/{id}` cancels. `POST /api/searches/{id}/grab` with a candidate id creates an acquisition and returns it. A session that has no subscriber for a grace period is cancelled. Add `search` to capabilities.
- **Tests:** replay for a late subscriber; grab of an unknown candidate is 404; a session nobody subscribes to is cancelled after the grace period.
- **Must pass** (`ACCEPTANCE.md` part B): B-SRCH-02 (the session half: per-source state reaches the browser). A-M3-6 (closing the dialog stops the search on the server).

### M3-9a. Results screen design
- **Main session (decision D10: no design session with the user).** Inputs: the results bugs in `BUGS.md`; the current `components/smart-search/*` (12 files) and `components/smart-grab/*` (7 files); the user's three complaints from the survey: confusing grouping and order, results that arrive slowly or all at once, and layout and visuals.
- **Deliver:** `docs/refactor/specs/search-results-screen.md` and a clickable mock of the search dialog for a movie, an episode and a season, on desktop and phone width, showing: per-source status, progressive arrival, groups with source badges, sort and filter controls, what a row contains, and the grab action. Record each design choice with its reason, so the user can review them after shipping.

### M3-9b. Results screen build
- **Read:** the agreed mock; `specs/api-frontend-map.md`.
- **Create:** `lib/stores/search.svelte.ts`, `lib/stores/search.reducer.ts` with tests, `lib/components/search/*` (each under 300 lines). **Delete:** `components/smart-search/*`, `components/smart-grab/*`, `lib/stores/smartGrab.ts` and the wrapper `components/SmartGrabModal.svelte` when nothing imports them.
- **Do:** the store opens a session, applies events through a pure reducer, and closes the session when the dialog closes. Keep the pure helpers of `resultUtils.ts` and `smartGrabUtils.ts` only where the server does not now do the work; grouping and ranking are the server's job.
- **Tests:** reducer tests for each event, including stable ordering and `cache_updated`.
- **Must pass** (`ACCEPTANCE.md` part A): A-M3-1, A-M3-3, A-M3-5 (the dialog says an acquisition was created).

### M3-10. Staging check
- **Main session.** Run the M3 scenarios. Compare result counts for five titles against production, read-only through its open search routes, and explain every difference in `RESULTS.md`.
- **Must pass on staging:** A-M3-1 to A-M3-7, B-SRCH-03, B-SRCH-26, B-FSH-02, B-FSH-03.

