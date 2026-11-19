# M5. Sonarr and Radarr

**State (2026-11-19): merged into M7 by user direction.** M5-1 (arr client) and M5-5 (library read API/store) are done and form M7's read foundation. The inbound half below (M5-2 to M5-4, M5-6) shipped; A-M5-1/2/7 pass on staging. A-M5-3 (grab PASS / import FAIL), A-M5-4, A-M5-5 and A-M5-6 are **skipped by user direction**, not failed — the goal is the outbound library path, now M7. See `tasks/M7-discovery-library.md` and the 2026-11-19 entry in `RESULTS.md`.

**Goal:** both ways of working with Sonarr and Radarr. Outbound: Flasharr reads the library and gets finished downloads imported. Inbound: Sonarr and Radarr search and grab through Flasharr as if it were a Newznab indexer and a SABnzbd client.

**Exit criteria, on staging with your real Sonarr and Radarr:**
- A manual grab in Flasharr for a monitored episode ends as "imported" after Sonarr confirms it.
- Sonarr's indexer test and download client test against staging pass.
- An automatic search in Sonarr returns candidates from every source; Sonarr picks one; Flasharr fetches it the fastest way; Sonarr imports it.
- The same for a movie in Radarr.
- The ported indexer tests pass.
- Every M5 scenario in `ACCEPTANCE.md` passes.

| ID | Task | Tier | Depends on | Lane |
|---|---|---|---|---|
| M5-0 | Kickoff | Top | M4 | |
| M5-1 | Sonarr and Radarr client | Mid | M1-2 | adapter |
| M5-2 | Import request and confirmation | Mid | M2-6, M5-1 | |
| M5-3 | Newznab emulation | Top | M3-7, M4-5 | |
| M5-4 | SABnzbd emulation | Mid | M4-6, M5-3 | |
| M5-5 | Library API and store | Mid | M5-1 | |
| M5-6 | Staging check with real Sonarr and Radarr | Top, main session | all | |

---

### M5-1. Sonarr and Radarr client
- **Read:** `specs/placement-import.md`; legacy `arr/client.rs` (1,742 lines, 0 tests), `arr/artifact_manager.rs`, `api/arr.rs`.
- **Create:** `providers/src/arr/{mod,http,sonarr,radarr,models,settings,health}.rs`, fixtures, contract tests.
- **Do:** shared HTTP in `http.rs`; one file each for Sonarr and Radarr implementing `LibraryManager`: look up a series or movie by ids, list library items, list the calendar, read queue and history, request an import of placed files, and report import status. Fixtures are recorded from the user's servers with the API key, host names and library paths replaced; ask the user to run the recording commands.
- **Check and report:** the three legacy `poll_*_import_confirmation` functions (97 to 113 lines each) look alike; this was not verified. Compare them and say whether one implementation covers all three.
- **Tests:** contract tests for every call; this module had none before.
- **Must pass** (`ACCEPTANCE.md` part B): B-SEC-17.

### M5-2. Import request and confirmation
- **Read:** `specs/placement-import.md` (import); ARCHITECTURE section 7.
- **Create:** `core/src/app/import/{confirm,service}.rs`; `server/src/http/routes/hooks.rs`.
- **Do:** after placement, if a library manager owns the media, the acquisition enters `Importing`: request the import, then check status on a timer until imported, rejected or timed out. Each check is a stored step. `POST /api/hooks/library` accepts a notification from Sonarr or Radarr and only triggers an immediate check; it never changes state itself. Timeouts come from the spec.
- **Tests, against a fake library manager:** imported; rejected with a reason shown to the user; timeout; restart while importing; a hook speeds up confirmation.

### M5-3. Newznab emulation
- **Read:** `specs/emulation.md`; legacy `api/indexer.rs` (2,687 lines, 51 tests, of which 33 exercise the indexer; `specs/emulation.md` section 6 lists them by group); AUDIT R3 (some tests read source text and cannot be ported as they are).
- **Create:** `server/src/emulation/newznab/{mod,params,caps,ids,search,categories,xml,nzb,auth}.rs` and `tests/` beside them with golden XML files.
- **Do:**
  - Mount at the paths in the spec. Authenticate with the API key, in constant time.
  - `caps.rs`: the capabilities document, byte-compatible with the legacy output.
  - `search.rs`: turn `tvsearch`, `movie` and `search` requests into a search intent, run `SearchService` until `done` or the deadline, and include candidates from every source (decision: Sonarr and Radarr pick the release).
  - `ids.rs`: TVDB and IMDb to TMDB through `MetadataProvider`.
  - `xml.rs`: one item per candidate; title synthesis, category and size rules from the spec.
  - `nzb.rs`: the download link returns a small NZB-shaped document that carries only an opaque candidate reference, which M5-4 reads back. The reference must stay valid after the search session expires, so it is stored.
  - Port the legacy tests as golden tests: same request, same XML. For each test that asserted on source text, write a behavioural test or list it as dropped with the reason.
- **Tests:** golden tests; a request with a wrong key is rejected; a search where one source fails still returns the others.
- **Do not:** change element names, attribute names or category numbers. Sonarr and Radarr parse them.

### M5-4. SABnzbd emulation
- **Read:** `specs/emulation.md`; legacy `api/sabnzbd.rs` (965 lines, 2 tests), `api/sabnzbd_helpers.rs`.
- **Create:** `server/src/emulation/sabnzbd/{mod,params,add,queue,history,status,auth}.rs`, golden JSON tests.
- **Do:** the modes in the spec (`addurl`, `addfile`, `queue`, `history`, `qstatus`, and any other the spec lists). `addfile` reads the candidate reference from the uploaded document and creates an acquisition with origin Sonarr or Radarr; the planner then picks the fastest path. `queue` and `history` are projections of acquisitions with that origin, with states mapped to SABnzbd status strings per the spec. Deleting from the queue cancels the acquisition.
- **Tests:** golden JSON for each mode; an unknown reference gives the error shape SABnzbd clients expect; state mapping table.

### M5-5. Library API and store
- **Read:** `specs/api-frontend-map.md` (library, calendar); legacy `api/arr.rs`, `api/media.rs`, `services/library_sync_service.rs`.
- **Create:** `core/src/app/library/{mod,service}.rs`; `server/src/http/routes/library.rs`; DTOs; `lib/stores/library.svelte.ts`. **Delete:** `lib/stores/arr.ts` when nothing imports it.
- **Do:** endpoints for library movies and series, one series with seasons and episodes and their status, and the calendar. Read through `LibraryManager` with a short cache. For each item, include whether Flasharr has an acquisition in progress for it. Add `library` to capabilities. The pages themselves are rebuilt in M7.

### M5-6. Staging check with real Sonarr and Radarr
- **Main session. Decisions D4 and D13 apply.**
- **Do:** in Sonarr and Radarr, add staging as a second indexer and a second download client, restricted by a tag to one test series and one test movie, so normal automation keeps using production. Run the M5 scenarios: indexer test, client test, interactive search, automatic search, grab, import, a failed grab, and removal from the queue. Record in `RESULTS.md`, including the XML and JSON that Sonarr and Radarr rejected, if any.
- **Afterwards:** leave the tag restriction in place until cutover.
