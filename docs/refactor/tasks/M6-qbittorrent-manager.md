# M6. qBittorrent manager

**Goal:** Flasharr shows and manages every torrent in every configured qBittorrent instance, built natively and borrowing design ideas from qui. Cross-seed, automations and backups are non-goals.

**Exit criteria, on staging:**
- The torrents page lists everything in qBittorrent, including torrents Flasharr did not add, and stays responsive with your full library.
- Sorting and filtering by state, category, tag, tracker and text happen on the server.
- Bulk pause, resume, delete, recheck, set category and set tags work on a selection.
- The inspector shows general information, files, trackers and peers.
- Adding a torrent by magnet or file works.
- Every M6 scenario in `ACCEPTANCE.md` passes.

| ID | Task | Tier | Depends on |
|---|---|---|---|
| M6-0 | Kickoff | Top | M4 |
| M6-1 | Scope and screen design | Top, main session | M4 |
| M6-2 | Torrent query engine | Mid | M4-3 |
| M6-3 | Torrents API | Mid | M6-2 |
| M6-4 | Torrent event stream for open views | Mid | M6-3 |
| M6-5 | Torrents screens | Mid, two agents | M6-3, M6-1 |
| M6-6 | Staging check | Cheap, main session | all |

M6 can run in parallel with M5; they share no files.

---

### M6-1. Scope and screen design
- **Main session (decision D10: no design session with the user).** Inputs: the current torrents page (`components/torrents/*`, 20 files, 4,906 lines; legacy `api/qbittorrent.rs`, 38 routes); `specs/api-frontend-map.md`; qui's interface and the design records listed in AUDIT section 3.
- **Deliver:** `docs/refactor/specs/torrent-manager.md` with: the feature list marked in or out; the columns; the filter model; the bulk actions; the inspector tabs; how several instances are shown. A mock for desktop and phone width. Record each scope and design choice with its reason, so the user can review them after shipping.
- **Rule:** learn from qui's design; do not copy its code. It is GPL-2.0-or-later and Flasharr is MIT.

### M6-2. Torrent query engine
- **Read:** `specs/torrent-manager.md`; the `mirror.rs` interface from M4-3.
- **Create:** `core/src/app/torrents/{mod,query,filter,sort,facets}.rs`; a port `TorrentMirror` in `core/src/ports/torrents.rs` that the qBittorrent mirror implements.
- **Do:** a query is filter + sort + window. `filter.rs`: state, category, tag, tracker, instance, text over name. `sort.rs`: any column, with a stable tie-break on hash, so pages do not shuffle. `facets.rs`: counts per state, category, tag and tracker for the sidebar. All pure functions over an iterator of mirror rows.
- **Tests:** table tests for each filter and sort; a benchmark-style test over 20,000 generated rows that fails if a query takes longer than a set bound; say in the report what bound you chose and what you measured.

### M6-3. Torrents API
- **Read:** `specs/torrent-manager.md`; ARCHITECTURE section 9.
- **Create:** `server/src/http/routes/torrents/{mod,list,detail,actions,add,categories,instances}.rs`; DTOs.
- **Do:** `GET /api/torrents` (query, returns a window plus total and facets); `GET /api/torrents/{instance}/{hash}` with sub-resources for files, trackers and peers; `POST /api/torrents/actions` for bulk actions on an explicit list of hashes or on "everything matching this filter"; `POST /api/torrents` to add by magnet or uploaded file; category and tag management; transfer info per instance. Actions call the qBittorrent client and then `poke()` the sync so the change shows quickly. Add `torrents` to capabilities.
- **Tests:** each endpoint against a fake mirror and client; a bulk action on a filter resolves the selection on the server at the time of the call.

### M6-4. Torrent event stream for open views
- **Read:** ARCHITECTURE section 8; qui design record 0031 (AUDIT section 3) as a reference for the idea.
- **Create:** `core/src/app/torrents/view.rs`; changes in `server/src/http/ws/session.rs`.
- **Do:** a client sends `view {topic, query}` for the query it is displaying; the server sends changes only for rows inside that window, plus facet and total changes, on topic `torrent:<instance id>`. Changing the query sends a new `view` message without reopening the socket. Row changes are batched per tick like every other topic.
- **Tests:** a change outside the window sends no row event; changing the query switches what is sent; an unregistered view costs nothing.

### M6-5. Torrents screens
- **Read:** the agreed mock; `specs/torrent-manager.md`.
- **Agent A. Create:** `lib/stores/torrents.svelte.ts`, `lib/stores/torrents.reducer.ts` with tests, `lib/components/torrents/table/*` (virtualized table, column settings, selection, bulk action bar), `lib/components/torrents/filters/*`.
- **Agent B. Create:** `lib/components/torrents/inspector/*` (general, files, trackers, peers), `lib/components/torrents/add/*`, `lib/components/torrents/instances/*`.
- **Both:** reuse an existing component from `components/torrents/` only if it fits the new store without a compatibility layer; otherwise replace it. No file over 300 lines. **Delete:** `lib/stores/qbit.svelte.ts`, `lib/stores/qbitReducer.ts` and replaced components when nothing imports them.
- **Do:** the table renders only visible rows. Selection supports "all matching the filter" without loading every row. Phone layout per the mock.
- **Tests:** reducer tests; a component test that 10,000 rows mount without rendering more than the visible window.

### M6-6. Staging check
- **Main session (decision D13).** Run the M6 scenarios against the real qBittorrent. Measure and record: time to first rows, time to apply a filter, and browser memory with the full list. Record in `RESULTS.md`.
