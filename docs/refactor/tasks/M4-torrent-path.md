# M4. Torrent path

**Goal:** a torrent result is fetched the fastest way: through TorBox and the internal engine if it is cached, otherwise through qBittorrent, with automatic fallback and live progress in the same downloads list.

**Exit criteria, on staging:**
- Torrent results show whether they are cached on TorBox.
- Grabbing a cached torrent downloads over HTTP without touching qBittorrent.
- Grabbing an uncached torrent adds it to qBittorrent, and its progress shows in the downloads list.
- If the TorBox step fails, the acquisition continues through qBittorrent without user action, and the UI shows that it fell back.
- Restarting the container during either path continues the acquisition.
- Every M4 scenario in `ACCEPTANCE.md` passes.

| ID | Task | Tier | Depends on | Lane |
|---|---|---|---|---|
| M4-0 | Kickoff | Top | M3 | |
| M4-1 | TorBox adapter | Mid | M1-2 | adapter |
| M4-2 | qBittorrent client | Mid | M1-2 | adapter |
| M4-3 | qBittorrent sync and download client | Top | M4-2 | |
| M4-4 | Torrent metainfo helpers | Cheap | M1-1 | adapter |
| M4-5 | Cache status in search | Mid | M3-7, M4-1 | |
| M4-6 | Planner and fallback | Top | M2-5, M4-1, M4-3 | |
| M4-7 | Screens: cached badge, torrent acquisitions | Mid | M4-5, M4-6 | |
| M4-8 | Staging check | Cheap, main session | all | |

TorBox and qBittorrent are configured through the plugin instance endpoints and the Integrations tab built in M1-12 and M1-10. Each adapter here adds a descriptor and one registration line.

---

### M4-1. TorBox adapter
- **Read:** `specs/torrent-debrid.md` (TorBox); legacy `torbox/client.rs` (788 lines, 20 tests; its fixtures are missing, AUDIT R1), `debrid/mod.rs`, `debrid/selection.rs`, `debrid/restart.rs`, `debrid/torbox.rs`, `sources/torbox.rs`.
- **Create:** `providers/src/torbox/{mod,client,models,cache,resolver,selection,settings,health}.rs`, fixtures, contract tests.
- **Do:**
  - `cache.rs` implements `CacheChecker`: batch lookup with the batching and caching policy from the spec (legacy `debrid/mod.rs` `CachePolicy`).
  - `resolver.rs` implements `LinkResolver` for torrent locators: add the torrent to TorBox, wait until its files are ready, pick files with the rules in `selection.rs` (port its 2 tests), return direct links, refresh links, and `release` removes the remote item.
  - Errors map to classes: not cached or TorBox down is `Unavailable` (so the plan moves on), bad key is `Auth`, quota is `RateLimited`.
  - Fixtures: recreate the four missing fixtures from the legacy tests' assertions and mark them reconstructed, unless the user supplies the originals.
- **Tests:** the 20 legacy client tests against fixtures; class mapping.

### M4-2. qBittorrent client
- **Read:** `specs/torrent-debrid.md` (qBittorrent); legacy `torrent/qbittorrent.rs` (1,535 lines, 24 tests; it also contains a router, which is not ported here), `torrent/state.rs`.
- **Create:** `providers/src/qbittorrent/{mod,client,auth,models,state,settings,health}.rs`, fixtures, tests.
- **Do:** typed methods for the Web API calls the spec lists: login and cookie reuse, version, `sync/maindata`, torrent list, properties, files, trackers, add by magnet or file, pause, resume, delete, recheck, reannounce, categories, tags, limits. `state.rs` maps qBittorrent states to domain states (port its tests). Port the 24 client tests that are not about routing.
- **Do not:** add polling here (M4-3).

### M4-3. qBittorrent sync and download client
- **Read:** ARCHITECTURE section 7; AUDIT R31; legacy `torrent/instance_manager.rs` (408 lines, 4 tests); `adr/0007`; qui ADR 0005 in AUDIT section 3 as a design reference.
- **Create:** `providers/src/qbittorrent/{sync,mirror,download_client}.rs`.
- **Do:**
  - `sync.rs`: one supervised task per configured instance polling `sync/maindata` with the incremental `rid`. A full sync on start and after an error. The interval is short while the instance has active torrents or a subscribed viewer and long otherwise; both values are settings with a floor of 2 seconds. A `poke()` method triggers an immediate poll.
  - `mirror.rs`: the in-memory state of one instance, updated from each delta, readable through a narrow interface (get by hash, iterate, counts, transfer info).
  - `download_client.rs` implements `DownloadClient`: `submit` adds the torrent with a category and a tag that identify Flasharr's items, `events` yields changes for those items only, `snapshot` lists them.
  - Publish instance health and transfer info on topic `torrent`.
- **Tests:** against a fake HTTP qBittorrent: delta application; `rid` reset; reconnect after failure; interval switching; `poke`.

### M4-4. Torrent metainfo helpers
- **Port from legacy:** `torrent/metainfo.rs` (7 tests) into `core/src/domain/release/metainfo.rs`. `torrent/info_hash.rs` was ported in M1-1.
- **Do:** move unchanged with tests. Parsing a `.torrent` file must not panic on any input; add a test with truncated input.

### M4-5. Cache status in search
- **Read:** ARCHITECTURE section 6; legacy `sources/search.rs` (`CacheEnrichRow`, 9 tests).
- **Change:** `core/src/app/search/{fanout,session}.rs`. **Create:** `core/src/app/search/cache.rs`.
- **Do:** as torrent candidates arrive, collect their info hashes and ask every configured `CacheChecker` in batches; emit `cache_updated` with the status per group. A slow or failing checker never delays candidates. Results are cached for a short time.
- **Tests:** against fakes: batching; checker failure; late cache result updates an existing group without moving it.

### M4-6. Planner and fallback
- **Read:** ARCHITECTURE sections 3 and 7; `specs/torrent-debrid.md` (fallback); legacy `debrid/restart.rs`, `sources/model.rs` (`TorboxFallback`, `ExecutionStrategy`).
- **Change:** `core/src/app/acquisition/{planner,supervisor,recovery}.rs`.
- **Do:**
  - Planner: torrent cached on a debrid service gives steps [debrid resolver through the engine, qBittorrent]; torrent not cached gives [qBittorrent]; hosted file gives [engine]. If the origin is the UI and the user chose a specific path, the plan has that path first.
  - Supervisor: a step failing with class `Unavailable` advances to the next step and publishes an `updated` event that says which step failed and why. When a debrid step is abandoned, call `LinkResolver::release` to clean up the remote item.
  - Recovery: port the decisions of `debrid/restart.rs` (preserve, resume the existing remote item, reset to queued) as a pure function with tests.
- **Tests, against fakes:** cached path; uncached path; TorBox fails mid-download then qBittorrent completes; both fail; restart in each step; remote cleanup is called exactly once.
- **Do not:** name TorBox or qBittorrent in the core. The planner works with "a cache checker said yes" and "a download client that accepts torrents".

### M4-7. Screens: cached badge, torrent acquisitions
- **Change:** `lib/components/search/*`, `lib/components/downloads/*`, `lib/stores/search.reducer.ts`.
- **Do:** show cache status on torrent groups and update it on `cache_updated`. In the downloads list, show which step an acquisition is on and a clear note when it fell back. When the user grabs a torrent group, let them choose the path (TorBox or qBittorrent) if both are possible, with the cached path preselected. Delete `components/torbox/*` when replaced.
- **Tests:** reducer tests for `cache_updated` and for the step and fallback fields.

### M4-8. Staging check
- **Main session (decision D13).** Run the M4 scenarios with real TorBox and qBittorrent. Use the qBittorrent category `flasharr-staging` and remove the test torrents afterwards. Force a fallback by using an invalid TorBox key for one run. Record in `RESULTS.md`.

