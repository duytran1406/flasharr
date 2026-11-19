# Spec: Torrent Manager (M6)

Written in task M6-1 on 2026-11-18. This spec defines the qBittorrent manager UI and its supporting backend query engine for Flasharr milestone M6.

## License boundary

qBittorrent, qui, Flood, and autobrr are GPL-licensed. Flasharr is MIT. This spec borrows interaction patterns and layout ideas from those projects; every line of code written for M6 must be original. Copying CSS, templates, string tables, or logic from a GPL project makes Flasharr a derivative work and forces whole-work GPL distribution. Arms-length HTTP calls to qBittorrent's Web API v2 create no derivative work.

## 1. Scope

M6 builds a native torrent manager that lists, filters, sorts, and acts on every torrent in every configured qBittorrent instance. It replaces the legacy `frontend/src/lib/components/torrents/` tree (20 files, 4906 lines) and the legacy `api/qbittorrent.rs` routes (38 endpoints). The manager is a read/write view over qBittorrent's own state; Flasharr does not replicate torrent metadata into its store beyond what the acquisition system already tracks.

**Non-goals (explicitly out of scope for M6):**

- Per-torrent speed limit overrides
- Saved filter presets
- Virtual/debrid view in the torrent list (cached-vs-uncached stays on the acquisitions row)
- Keyboard shortcuts
- Cross-seed, automations, backups, indexer search, RSS, torrent creator
- Sequential download / first-last-piece flags
- Scheduled tasks, stats dashboard, premium themes, reverse-proxy mode
- Any new port trait (M6 uses the existing provider Mirror directly via server composition; no `TorrentMirror` port will be added)

## 2. Features

| Feature | Status | Reason | Source reference |
|---|---|---|---|
| List all torrents across instances | In | Core requirement; replaces legacy table | Task block M6 exit criteria |
| Server-side sort and filter | In | Thousands of rows; ADR 0005 §5 | ARCHITECTURE §9 |
| Facet sidebar with live counts | In | Fast navigation without text queries | qBittorrent, Flood pattern |
| Text filter with field selector | In | Name/path/hash search | qBittorrent pattern |
| Virtualized table (~20-row overscan) | In | Performance at scale | qBittorrent, qui pattern |
| Bulk actions (pause, resume, delete, recheck, category, tags) | In | Exit criteria | Task block M6 |
| Inspector (general, files, trackers, peers) | In | Exit criteria | Task block M6 |
| Add by magnet URI | In | Exit criteria | Task block M6 |
| Add by .torrent file upload | In | Exit criteria | Task block M6 |
| Add by paste from clipboard | In | Touch-friendly | Flood pattern |
| Add by drag-drop onto page | In | Touch-friendly | Flood pattern |
| Multi-instance via facet filter | In | No top-bar switcher; one unified list | Design decision |
| Per-instance transfer info | In | Global speeds and connection status per instance | qBittorrent pattern |
| Realtime deltas via WebSocket | In | ADR 0003; no polling | ARCHITECTURE §8 |
| Soft-delete confirmation for "delete with files" | In | Prevent accidental data loss | qbit_manage pattern |
| Toast feedback on action outcomes | In | User confirmation | autobrr, qui pattern |
| Bottom-sheet inspector on mobile | In | Single-column layout | qui/vaul pattern |
| Touch targets >= 44px | In | Accessibility | WCAG 2.5.5 |
| Per-torrent speed limit override | Out | Decision D10 |
| Saved filter presets | Out | Decision D10 |
| Virtual/debrid view in torrent list | Out | Decision D10; stays on acquisitions |
| Keyboard shortcuts | Out | Decision D10 |
| Cross-seed, automations, backups | Out | Non-goal |
| New TorrentMirror port | Out | Kickoff correction; use provider Mirror directly |

## 3. Data model

### 3.1 Backend: `TorrentRow`

The UI consumes a `TorrentRow` type defined in `core/src/app/torrents/mod.rs`. This is **not** the provider's raw `Torrent` struct (`providers/src/qbittorrent/models.rs`) and **not** the port's lean `ClientItem` (`core/src/ports/client.rs`). `TorrentRow` is a richer, UI-oriented projection that carries every column, filter facet, and sort key the manager needs.

```text
TorrentRow {
    instance_id: ClientId          // which qBittorrent instance
    hash: String                   // lower-case info hash v1 (stable ID)
    name: String
    size: i64                      // bytes
    progress: f64                  // 0.0 .. 1.0
    dlspeed: i64                   // bytes/s
    upspeed: i64                   // bytes/s
    eta: i64                       // seconds, -1 = unknown
    state: TorrentState            // enum, see below
    category: String               // empty = uncategorized
    tags: Vec<String>              // split from comma-separated source
    save_path: String
    content_path: String
    downloaded: i64                // bytes
    amount_left: i64               // bytes
    num_seeds: i64                 // connected seeds
    num_leechs: i64                // connected leeches
    added_on: i64                  // unix timestamp
    completion_on: i64             // unix timestamp, -1 = incomplete
    tracker_host: String           // primary tracker hostname, for facet
    uploaded: i64                  // bytes uploaded this session (see 3.4)
}
```

**Two fields are not in the provider's current `Torrent` struct** (`providers/src/qbittorrent/models.rs`):

| Field | Problem | Resolution |
|---|---|---|
| `uploaded` | Not deserialised today, so Ratio cannot be computed | Add `uploaded` to `Torrent` and `TorrentPatch` (qBittorrent's `torrents/info` and `sync/maindata` both send it). Provider models are not a frozen port, so this is a plain addition. |
| `tracker_host` | `torrents/info` carries no tracker; each torrent's trackers need `GET /api/v2/torrents/trackers?hash=`. | The mirror keeps a `tracker_host` per row, fetched on first appearance and refreshed on a slow timer (default 10 min) inside the existing sync task. See open question 1. |

Ratio is `uploaded / max(size * progress, 1)`. Do not use the existing `downloaded` field for it: that is bytes downloaded in the current session and resets on restart, so a ratio built from it would swing wildly.

`TorrentState` is an enum mapping qBittorrent's state strings to a closed set:

| Variant | qBittorrent states | Display label |
|---|---|---|
| `Downloading` | `downloading`, `forcedDL` | Downloading |
| `Uploading` | `uploading`, `forcedUP` | Seeding |
| `StalledDl` | `stalledDL` | Waiting for peers |
| `StalledUp` | `stalledUP` | Seeding stalled |
| `Paused` | `pausedDL`, `pausedUP` | Paused |
| `Checking` | `checkingDL`, `checkingUP`, `checkingResumeData` | Checking |
| `Queued` | `queuedDL`, `queuedUP` | Queued |
| `Metadata` | `metaDL` | Waiting for metadata |
| `Moving` | `moving` | Moving |
| `Missing` | `missingFiles` | Missing files |
| `Error` | `error` | Error |
| `Completed` | derived: progress >= 1.0 and state is Uploading/StalledUp | Complete |

The mapping function lives in `core/src/app/torrents/mod.rs` and is unit-tested against every known qBittorrent state string.

### 3.2 Frontend: TypeScript types

Generated from the Rust DTOs by `scripts/generate-api-types.sh` into `frontend/src/lib/api/generated/`. The frontend never defines its own torrent shape; it imports the generated `TorrentRowDto` and aliases it locally if needed. The reducer in `lib/stores/torrents.reducer.ts` operates on this generated type.

### 3.3 Relationship to existing types

| Type | Crate | Purpose | M6 usage |
|---|---|---|---|
| `Torrent` | providers | Raw qBittorrent API response | Input to `TorrentRow` projection |
| `TorrentPatch` | providers | Delta from `sync/maindata` | Applied to mirror, then projected |
| `ClientItem` | core/ports | Lean port type for acquisition supervisor | Not used by M6 UI directly |
| `TorrentRow` | core/app/torrents | UI projection with all columns/facets | Served by `/api/torrents` |
| `SyncData` | providers | Full/delta sync envelope | Consumed by mirror, not exposed |

## 4. Columns

| Column | Key | Default visible | Resizable | Type | Comparator notes |
|---|---|---|---|---|---|
| Name | `name` | Yes | Yes | String | Case-insensitive locale compare |
| State | `state` | Yes | No | Enum | Ordinal by variant rank |
| Size | `size` | Yes | Yes | Bytes | Numeric i64 |
| Progress | `progress` | Yes | No | Percent | Numeric f64, displayed as bar + % |
| DL Speed | `dlspeed` | Yes | Yes | Speed | Numeric i64 bytes/s; hidden when 0 and state != Downloading |
| UL Speed | `upspeed` | Yes | Yes | Speed | Numeric i64 bytes/s |
| ETA | `eta` | Yes | Yes | Duration | Numeric i64 seconds; -1 sorts last |
| Seeds | `num_seeds` | No | No | Numeric | Integer |
| Leeches | `num_leechs` | No | No | Numeric | Integer |
| Ratio | derived `downloaded / size` | No | No | Float | Computed server-side; NaN sorts last |
| Added | `added_on` | No | Yes | Timestamp | Unix epoch descending |
| Completed | `completion_on` | No | Yes | Timestamp | Unix epoch descending; -1 sorts last |
| Category | `category` | No | Yes | String | Case-insensitive |
| Tags | `tags` | No | Yes | StringSet | Lexicographic on sorted join |
| Save Path | `save_path` | No | Yes | String | Case-insensitive |
| Tracker | `tracker_host` | No | Yes | String | Hostname only |
| Instance | `instance_id` | Yes (multi-instance) | No | String | Only shown when >1 instance configured |

**Default sort:** `added_on` descending. Tie-break: `hash` ascending (stable across delta refreshes so rows do not shuffle).

**Type-aware comparators:** All numeric columns use integer or float comparison. Size, speed, and duration columns never use natural/string sort. The server-side sort in `core/src/app/torrents/sort.rs` implements typed comparators; the frontend relies on server order and does not re-sort.

## 5. Filter model

### 5.1 Facets

| Facet | Type | Composition | Source |
|---|---|---|---|
| State | Multi-select enum | OR within facet | `TorrentState` variants |
| Category | Multi-select string | OR within facet | Distinct categories across all rows |
| Tag | Multi-select string | OR within facet | Distinct tags across all rows |
| Tracker | Multi-select hostname | OR within facet | Distinct `tracker_host` values |
| Instance | Multi-select `ClientId` | OR within facet | Configured instances |
| Text | Single string + field selector | AND with other facets | See below |

**Composition rule:** AND across facets, OR within a multi-select facet. Example: `(state=Downloading OR state=StalledDl) AND (category="movies") AND (text="1080p" in name)`.

### 5.2 Text field selector

| Field | Key | Notes |
|---|---|---|
| Name | `name` | Default; substring match, case-insensitive |
| Save Path | `save_path` | Substring match |
| InfoHash v1 | `hash` | Exact or prefix match |
| InfoHash v2 | `hash_v2` | Reserved; qBittorrent v5+ only; no-op if unavailable |

Text matching is substring for `name` and `save_path`, prefix-or-exact for hash fields. The field selector defaults to `name`.

### 5.3 Facet counts

Facet counts are computed server-side in `core/src/app/torrents/facets.rs` as pure functions over the filtered row iterator. Counts reflect the current filter *excluding* the facet being counted (so selecting a state still shows counts for other states). The response includes counts alongside the items.

## 6. Sort model

Every column in section 4 is sortable. Sort parameters follow ADR 0005: `?sort=key&order=asc|desc`.

**Tie-break:** Every sort appends `hash asc` as secondary key. This ensures deterministic ordering across delta refreshes — rows never shuffle position when unrelated fields change. The tie-break also makes the cursor stable (section 16.2).

**Default:** `added_on desc, hash asc`.

**Implementation:** `core/src/app/torrents/sort.rs` contains one comparator per column key, dispatched by a match on the sort key string. Comparators are branchless where possible (numeric subtraction for integers, `f64::total_cmp` for floats).

**Sort key type:** `SortKey` is an enum (`Name`, `State`, `Size`, `Progress`, `DlSpeed`, `UlSpeed`, `Eta`, `Seeds`, `Leeches`, `Ratio`, `AddedOn`, `CompletedOn`, `Category`, `Tags`, `SavePath`, `Tracker`, `Instance`) with `as_str()`/`from_str()` for the query string. Unknown key: `400 bad_request`, never a silent default — a typo must not reorder the user's table invisibly.

## 7. Bulk actions

| Action | Endpoint | State-prune rule | Confirmation |
|---|---|---|---|
| Pause | `POST /api/torrents/actions` `{action: "pause", hashes: [...]}` | Only rows where `state` allows pause (not already paused, not missing) | None |
| Resume | `POST /api/torrents/actions` `{action: "resume", hashes: [...]}` | Only rows where `state` allows resume (paused or queued) | None |
| Delete without files | `POST /api/torrents/actions` `{action: "delete", hashes: [...], delete_files: false}` | All states | Confirm dialog: "Remove N torrents?" |
| Delete with files | `POST /api/torrents/actions` `{action: "delete", hashes: [...], delete_files: true}` | All states | Confirm dialog: "Delete N torrents AND their files? This cannot be undone." Red warning styling. |
| Recheck | `POST /api/torrents/actions` `{action: "recheck", hashes: [...]}` | All states except `Checking` | None |
| Set category | `POST /api/torrents/actions` `{action: "set_category", hashes: [...], category: "..."}` | All states | None; category picker inline |
| Set tags | `POST /api/torrents/actions` `{action: "set_tags", hashes: [...], tags: [...]}` | All states | None; tag picker inline |

**Selection modes:**

- Explicit hash list: `hashes: ["abc", "def"]`
- Filter-based: `filter: {...}` (the current filter object); server resolves matching hashes at call time. Enables "select all matching" without loading every row client-side.

**State pruning:** The server silently skips rows whose state does not permit the action. The response reports `{applied: N, skipped: M}` so the toast can say "Paused 5 of 7 selected". Skipped rows are not errors.

**Post-action sync:** After executing the action against qBittorrent, the handler calls `poke()` on the sync task so the next delta arrives quickly rather than waiting for the poll interval.

## 8. Inspector tabs

| Tab | Data | Subscription | Lazy-gate |
|---|---|---|---|
| General | Properties: total size, downloaded, uploaded, ratio, share limits, created date, comment, piece map (downsampled to <=160 cells) | `torrent:<instance>:<hash>` subscribed on open, unsubscribed on close | Loaded on tab select; cached per session |
| Files | Flat file tree with priority (Ignored/Normal/High/Maximum/Mixed), size, progress, availability | Same topic | Loaded on tab select; tri-state priority rollup from children |
| Trackers | Tracker URL, status, message, seeders, leeches, tier | Same topic | Loaded on tab select |
| Peers | IP, country, client, progress, DL/UL speed, flags, relevance | Same topic | Loaded on tab select; peer list refreshed on tick while tab active |

**Lazy-gate rule:** The inspector subscribes to `torrent:<instance>:<hash>` only while open. Closing the inspector sends `unsubscribe`. Switching tabs does not resubscribe (same topic). Opening a different torrent unsubscribes the old topic and subscribes the new one.

**File tree model:** Flat nodeMap keyed by row index. Tri-state priority rollup computed bottom-up: if all children share one priority, parent shows that priority; otherwise `Mixed`. Priority enum matches libtorrent: `Ignored(0)`, `Normal(1)`, `High(6)`, `Maximum(7)`. Changing a parent's priority applies to all descendants.

## 9. Add flow

| Method | Trigger | Behavior |
|---|---|---|
| Magnet URI paste | Paste into add dialog input | Auto-detect `magnet:?` prefix; validate hash present |
| .torrent file upload | File picker in add dialog | `multipart/form-data` to `POST /api/torrents`; max 10 MiB |
| Clipboard paste | Ctrl+V / Cmd+V on add dialog | If clipboard contains magnet URI, populate input |
| Drag-drop | Drop `.torrent` file anywhere on torrents page | Opens add dialog pre-filled; visual drop zone highlight |

**Add dialog fields:** Category (dropdown), Tags (multi-input), Save Path (text, optional override), Start Paused (toggle), Skip Hash Check (toggle).

**Response:** `201 Created` with the new torrent's hash. Toast: "Added <name>". On error: `400`/`422` with error details; toast shows message.

## 10. Multi-instance

Multiple qBittorrent instances appear as a single unified list. There is no top-bar instance switcher.

- **Instance facet:** When more than one instance is configured, the `Instance` facet appears in the sidebar. Selecting one or more instances filters the list. Selecting none shows all.
- **Per-instance transfer info:** The sidebar header shows aggregate global DL/UL speeds. Expanding an instance facet group reveals that instance's transfer info (global speeds, connection status, free disk space) fetched from `/api/v2/transfer/info`.
- **Column visibility:** The `Instance` column auto-shows when >1 instance is configured; hidden otherwise.
- **Realtime topics:** Each instance publishes on its own `torrent:<instance_id>` topic. The list view subscribes to all configured instances; the inspector subscribes to one.

## 11. Realtime

Per ADR 0003 and ARCHITECTURE section 8:

- **Topic:** `torrent:<instance_id>` per qBittorrent instance.
- **List view subscription:** Client sends `view {topic: "torrent:<instance_id>", query: {...}}` with the current filter/sort/window. Server sends only rows matching that window, plus facet count deltas and total count changes.
- **Delta format:** Batched per tick (default 500ms). One frame per topic per tick. Frame carries `{changed: [TorrentRow...], removed: [hash...], facets: {...}, total: N}`.
- **Removals are first-class:** A removed torrent appears in `removed: [hash]`, not as absence from the next snapshot. The client removes these from its local state explicitly.
- **No polling:** After the initial `GET /api/torrents` load, all updates arrive via WebSocket. The browser never polls.
- **Query change:** Changing filter/sort sends a new `view` message without reopening the socket. Server recomputes the window and sends a full replacement frame for that view.
- **Inspector detail topic:** `torrent:<instance_id>:<hash>` subscribed on inspector open, unsubscribed on close. Carries properties, files, trackers, peers deltas.
- **Reconnection:** Client reconnects with backoff and resubscribes with last sequence number. Server replays or sends `resync`; on `resync`, client reloads via HTTP.

## 12. Layout

### 12.1 Desktop (>= 1024px)

Three-region layout:

```
+------------------+---------------------------+------------------+
| Facet Sidebar    | Torrent Table             | Inspector Drawer |
| (240px fixed)    | (flex, virtualized)       | (slide-over,     |
|                  |                           |  400px, optional)|
| - State counts   | - Toolbar: text filter,   |                  |
| - Category list  |   bulk actions            | - Tabbed panels  |
| - Tag list       | - Virtual table           | - Lazy-loaded    |
| - Tracker list   | - Pagination/cursor       |                  |
| - Instance list  |                           |                  |
+------------------+---------------------------+------------------+
```

- Facet sidebar: collapsible sections, live counts as clickable filter links.
- Inspector: slide-over drawer from right edge, opened by clicking a row. Does not push table content. Close button and Escape key dismiss.
- Table: sticky header, virtualized body with ~20-row overscan above and below viewport. Absolute `top` positioning. Debounced ResizeObserver recalculates row height.

### 12.2 Tablet (768px - 1023px)

- Facet sidebar collapses to icon rail (48px) with tooltip labels.
- Inspector becomes full-width overlay.
- Fewer default-visible columns.

### 12.3 Phone (< 768px)

- Single-column layout. No sidebar.
- Filter access via toolbar button opening a bottom sheet.
- Inspector: bottom sheet (vaul pattern), draggable, snap points at 50% and 100% height.
- Table: simplified card list or reduced-column table. Touch targets >= 44px.
- Add: full-screen modal.

### 12.4 Breakpoint scale

| Breakpoint | Width | Layout |
|---|---|---|
| Phone | < 768px | Single column, bottom sheets |
| Tablet | 768px - 1023px | Collapsed sidebar, overlay inspector |
| Desktop | >= 1024px | Three-region |

## 13. Accessibility

- **Color tokens:** All colors reference CSS custom properties defined in the theme. No literal hex/rgb values in components. State badges use semantic tokens (`--color-success`, `--color-warning`, `--color-danger`, `--color-muted`).
- **Focus order:** Toolbar -> facet sidebar -> table -> inspector (when open). Focus trap in modals and bottom sheets. Escape closes overlays and returns focus to trigger element.
- **ARIA:** Table uses `role="grid"` with `aria-rowcount` set to total (not visible count). Rows use `aria-selected` for selection state. Bulk action bar uses `role="toolbar"` with `aria-label="Bulk actions"`. Facet links use `aria-pressed` for active filters. Inspector tabs follow WAI-ARIA tabs pattern with `role="tablist"`, `role="tab"`, `role="tabpanel"`, arrow key navigation.
- **Screen reader state descriptions:** State badge text is descriptive ("Downloading, 45% complete" not just "Downloading"). Progress conveyed via `aria-valuenow`, `aria-valuemin`, `aria-valuemax` on progress bars.
- **Touch targets:** Minimum 44x44px for all interactive elements on touch devices. Row tap target spans full row width.
- **Reduced motion:** Animations (drawer slide, toast entrance) respect `prefers-reduced-motion`.

## 14. Non-goals and rejected patterns

These patterns were evaluated and explicitly rejected for M6. Future readers should not reintroduce them without revisiting the rationale.

| Pattern | Why rejected |
|---|---|
| Client-side `rid` merge and resync polling | ADR 0003 per-topic WS deltas replace this. The server owns the rid; the client receives processed deltas. |
| 1.5s maindata polling with per-tab timers | Server polls qBittorrent; browser receives WS events. Multiple tabs do not multiply polls. |
| Hidden-page timer kept alive | Drop the socket subscription instead. Background tabs unsubscribe; foreground resubscribes. |
| Context-menu-only bulk actions | No touch support, poor discoverability. Bulk action toolbar always visible when selection exists. |
| Fixed-ID DOM inspector with manual escapeHtml/innerHTML | Sanitization hazard. Svelte's built-in escaping handles all user content. Inspector uses component composition, not raw HTML injection. |
| Natural sort on numeric columns | Wrong order for size/speed/duration. Type-aware comparators only (section 4). |
| 22/26px row heights, 16px min drag width | Too cramped for touch. Minimum row height 44px on touch devices; desktop rows 36-40px with adequate padding. |
| Top-bar instance switcher | Unified list with instance facet is simpler and avoids state synchronization between switcher and list. |
| Separate route for inspector | Slide-over drawer (desktop) and bottom sheet (mobile) keep context. No URL change, no back-button confusion. |
| Per-row subscription to WS topic | One topic per instance, filtered server-side by view query. Per-row subscriptions would explode topic count. |
| Optimistic UI updates before server confirmation | Actions can fail (qBittorrent unreachable, state conflict). Wait for server response, show toast on success/failure. |

## 15. HTTP API surface

All routes require a session (`adr/0005`). Response types live in `server/src/http/dto/torrents.rs`; TypeScript generated into `frontend/src/lib/api/generated/`.

### 15.1 List

`GET /api/torrents`

Query parameters:

| Param | Type | Default | Notes |
|---|---|---|---|
| `sort` | `SortKey` enum | `added_on` | Rejected with `400 bad_request` if unknown |
| `order` | `asc` \| `desc` | `desc` | |
| `limit` | u32 | 50 | Hard cap 200 (`MAX_LIMIT` in core) |
| `offset` | u32 | 0 | Offset into the filtered and sorted set; the UI derives it from its page number |
| `state` | repeated | any | OR within |
| `category` | repeated | any | OR within |
| `tag` | repeated | any | OR within |
| `tracker` | repeated | any | OR within |
| `instance` | repeated | any | `ClientId` string |
| `text` | string | empty | Combined with `text_field` |
| `text_field` | `name` \| `save_path` \| `hash` \| `hash_v2` | `name` | |

Response body:

```text
{
    items: [TorrentRow, ...],
    total: number,             // count of rows matching the filter, before limit
    next_cursor: string | null,
    facets: {
        states:    [{value, count}, ...],
        categories:[{value, count}, ...],
        tags:      [{value, count}, ...],
        trackers:  [{value, count}, ...],
        instances: [{value, count, healthy, dl_speed, ul_speed, connection_status}, ...]
    }
}
```

`instances[].healthy` and transfer speeds come from each instance's `Mirror::last_health` and `last_transfer` — they are already in memory, so the list endpoint adds no qBittorrent call.

### 15.2 Detail

`GET /api/torrents/{instance}/{hash}` returns `TorrentRow` plus properties fields (comment, creation_date, piece_size, piece_count, share limits).

Sub-resources:

| Route | Body |
|---|---|
| `GET /api/torrents/{instance}/{hash}/files` | `[{index, name, size, progress, priority, availability, is_seed}]` |
| `GET /api/torrents/{instance}/{hash}/trackers` | `[{url, status, msg, tier, num_peers, num_seeds, num_leeches, num_downloaded}]` |
| `GET /api/torrents/{instance}/{hash}/peers` | `[{ip, port, country, country_code, client, progress, dl_speed, up_speed, downloaded, uploaded, relevance, flags}]` |

Each sub-resource hits qBittorrent directly (`torrents/files`, `torrents/trackers`, `sync/torrentPeers`) and is not mirrored. Cache lifetime: one request per open tab per poll interval (5 s default). Concurrent requests for the same `(instance, hash, sub)` coalesce on one in-flight future in the server.

### 15.3 Bulk actions

`POST /api/torrents/actions`

```text
{
    action: "pause" | "resume" | "delete" | "recheck" | "set_category" | "set_tags"
        | "set_location" | "force_reannounce" | "force_start" | "toggle_sequential",
    // exactly one of:
    hashes: [string, ...],
    filter: { ...same fields as GET query... },
    // action-specific:
    delete_files?: boolean,          // for "delete"
    category?: string,               // for "set_category"
    tags?: [string, ...],            // for "set_tags" (replaces, not appends)
    location?: string                // for "set_location" (future; OUT for M6)
}
```

Response:

```text
{
    applied: number,
    skipped: [{hash, reason}, ...],  // reason is a stable code: "wrong_state", "not_found", "instance_unreachable"
    errors:  [{hash, code, message}, ...]
}
```

State-prune rules per action (section 7) produce `skipped`; qBittorrent failures produce `errors`. A response with any `errors` returns `207 Multi-Status`; all-applied returns `200`; zero applied and all errors returns `502 unavailable` (or `503` if transient).

### 15.4 Add

`POST /api/torrents` — `multipart/form-data`

Parts:

| Part | Required | Type | Notes |
|---|---|---|---|
| `source` | yes | text | `magnet:<uri>` or a tag name for file upload |
| `file` | if source is upload | binary | `.torrent`, max 10 MiB |
| `instance` | no | text | `ClientId`; defaults to first configured |
| `category` | no | text | |
| `tags` | no | comma-separated text | |
| `save_path` | no | text | Overrides instance default |
| `paused` | no | `true`/`false` | |
| `skip_checking` | no | `true`/`false` | |
| `root_folder` | no | `true`/`false` | Create top-level folder from torrent name |

Response: `201 {hash, name}`. On `409 conflict` the torrent already exists; body returns the existing row.

### 15.5 Category and tag management

| Route | Purpose |
|---|---|
| `GET /api/torrents/categories?instance=...` | `{name, savePath}` pairs from qBittorrent |
| `POST /api/torrents/categories` | `{name, savePath}` create |
| `PUT /api/torrents/categories/{name}` | edit `savePath` |
| `DELETE /api/torrents/categories/{name}` | remove |
| `GET /api/torrents/tags?instance=...` | `[string, ...]` |
| `POST /api/torrents/tags` | `{tags: [string]}` create |
| `DELETE /api/torrents/tags/{name}` | remove |

### 15.6 Instances

`GET /api/torrents/instances` returns `[{id, name, healthy, message, dl_speed, ul_speed, connection_status, free_disk_space, api_version}]`. Used by the settings page and the sidebar.

### 15.7 Capabilities

`GET /api/capabilities` gains `torrents: true` when at least one qBittorrent instance is configured and reachable at startup. The frontend's torrents route renders the "not in this build" state when the flag is absent.

## 16. Wire and cursor protocol

### 16.1 WebSocket frames

Client -> server:

```text
{type: "view", topic: "torrent:<instance_id>", query: {sort, order, limit, ...filter...}, seq: number}
{type: "subscribe",   topic: "torrent:<instance_id>:<hash>"}
{type: "unsubscribe", topic: "torrent:<instance_id>:<hash>"}
```

Server -> client (one frame per topic per tick):

```text
{
    topic: "torrent:<instance_id>",
    seq: number,
    data: {
        changed:  [TorrentRow, ...],     // rows that entered or moved inside the window, or whose fields changed
        removed:  [string, ...],          // hashes that left the window (filter mismatch, deletion, or instance removal)
        facets:   {...partial update...}, // only facets whose counts changed
        total:    number,                 // new total when changed
        reset:    boolean                 // true = replace the whole window (query changed, or resync)
    }
}
```

When `reset: true`, the client discards its current window and replaces it with `changed`. When `reset: false`, the client merges `changed` (upsert by hash) and deletes `removed`.

### 16.2 Cursor stability

The cursor is a base64-encoded tuple `(sort_value, hash)`. Because the tie-break is `hash asc`, two adjacent pages never overlap and never skip a row, even if the underlying data changed between page fetches — provided the sort key value is stable. Fields that move every tick (`dlspeed`, `upspeed`, `progress`, `eta`) are still valid sort keys, but the cursor is recomputed per request; clients re-requesting page N after a delta refresh will get a consistent-but-possibly-shifted window. This is documented in the UI as a known behaviour for live-progress sorts; the default sort (`added_on`) is stable.

### 16.3 Query-change semantics

Changing any filter/sort field sends a new `view` message. The server replies with a `reset: true` frame on the same topic. The client does **not** unsubscribe/resubscribe; the topic stays open. The old window is forgotten server-side when the new `view` arrives.

## 17. Backend architecture

### 17.1 Module layout

```
core/src/app/torrents/
    mod.rs        TorrentRow, TorrentState, map_state()
    query.rs      Query struct (filter + sort + window); execute() over an iterator
    filter.rs     Filter predicate; composition helpers
    sort.rs       SortKey enum, typed comparators, stable sort with tie-break
    facets.rs     compute_facets(rows, filter) -> Facets; per-facet exclusion
    window.rs     Cursor encode/decode, page slice
```

All five modules are pure functions over `Iterator<Item = &TorrentRow>`. No I/O, no `async`, no `reqwest`. They are tested in isolation with generated row fixtures.

### 17.2 Server composition

`server/src/http/routes/torrents/mod.rs` builds a per-request pipeline:

1. Collect rows from every configured instance's `Mirror` (one `RwLock<HashMap<String, Torrent>>` per instance). Read lock held only long enough to clone the rows into a `Vec<TorrentRow>`. Project each raw `Torrent` into `TorrentRow` (split tags, derive `tracker_host` from mirror's tracker map, compute ratio).
2. Pass through `query::execute()`, which returns `(window, total, facets)`.
3. Serialize.

No `TorrentMirror` port. The server reaches into the provider's `Mirror` directly through the `Arc<Mirror>` held by the composition root. This is the kickoff correction noted in section 1.

### 17.3 Action pipeline

```
POST /api/torrents/actions
    -> routes/torrents/actions.rs  (parse, validate)
    -> app/torrents/actions.rs   (resolve filter -> hashes OR accept explicit hashes; per-hash dispatch)
    -> providers::qbittorrent::Client  (pause/resume/delete/recheck/setCategory/setTags per instance)
    -> Mirror::poke()              (trigger immediate sync/maindata fetch)
    -> response with applied/skipped/errors
```

`poke()` signals the sync task via a oneshot channel; the next `maindata` delta will flow through the mirror and out as `torrent:<id>` events. Typical latency: poll interval (default 2 s) minus time since last poll.

### 17.4 Tracker host resolution

The mirror tracks `tracker_host` per hash. On first appearance of a hash, the sync task calls `GET /api/v2/torrents/trackers?hash=<hash>` for that torrent and stores the hostname of the first working tracker (status != "Not contacted"). The value is re-fetched every 10 min or on a tracker change detected in `sync/maindata`'s `trackers` field (if qBittorrent exposes it). Missing tracker info renders as "unknown" in the facet; it does not block the list.

Batched: up to 10 concurrent tracker fetches per instance, queued behind a semaphore. An instance with 5000 new torrents resolves trackers over ~10 s on first sync; subsequent syncs are O(changes).

## 18. Store

M6 writes **nothing** to SQLite. The mirror is in-memory; tracker-host cache lives in memory with an optional restart-rebuild from qBittorrent on startup. Facets are computed per request. This is intentional: the torrent manager is a live view over qBittorrent's own database, and mirroring its state into Flasharr's store would introduce a consistency story M6 does not need.

If M6 later needs persisted data (saved filter presets — OUT today; per-torrent notes — OUT today), they go in a new migration adding a `torrent_notes(instance, hash, note)` table. Until then, no migration is added.

## 19. Tests

### 19.1 Backend

| Crate | File | Tests |
|---|---|---|
| `flasharr-core` | `app/torrents/mod.rs` | `map_state` against every known qBittorrent state string; unknown string -> `Error` |
| `flasharr-core` | `app/torrents/filter.rs` | Table tests: single facet, multi-select OR, cross-facet AND, empty filter matches all, text substring, text prefix for hash, case-insensitive name match |
| `flasharr-core` | `app/torrents/sort.rs` | Every `SortKey` ascending and descending; tie-break on hash; stable across re-sort; unknown key rejected |
| `flasharr-core` | `app/torrents/facets.rs` | Counts reflect filter excluding the counted facet; empty facet value; mixed tags across rows |
| `flasharr-core` | `app/torrents/window.rs` | Cursor roundtrip; first page; middle page; last page returns null cursor; empty result |
| `flasharr-core` | `app/torrents/query.rs` | Integration of filter + sort + window matches manual expectation |
| `flasharr-core` | `app/torrents/bench.rs` | 20,000 generated rows: filter+sort+window+facets completes in < 15 ms on CI hardware; asserts the bound |
| `flasharr-server` | `http/routes/torrents/*.rs` | Each endpoint against a fake mirror and fake client; `applied/skipped/errors` accounting; cursor pagination; unknown sort key -> `400`; bulk action with filter resolves at call time |
| `flasharr-server` | `http/routes/torrents/actions.rs` | `poke()` is called after a successful action; not called after total failure |
| `flasharr-providers` | `qbittorrent/models.rs` | New `uploaded` field deserialises; missing field does not fail |

### 19.2 Frontend

| File | Tests |
|---|---|
| `lib/stores/torrents.reducer.test.ts` | Upsert by hash, removal by hash, reset frame replaces state, facet partial merge, selection survives delta, tri-state checkbox computation |
| `lib/components/torrents/table/VirtualTable.test.ts` | 10,000 rows mount; rendered DOM nodes <= visible + 2*overscan; scroll emits view update; resize recalculates |
| `lib/components/torrents/filters/FacetSidebar.test.ts` | Counts render; click toggles filter; aria-pressed updates |
| `lib/components/torrents/inspector/Inspector.test.ts` | Open subscribes topic; close unsubscribes; switching hash swaps subscription; file-tree priority rollup |
| `lib/components/torrents/add/AddDialog.test.ts` | Magnet detection; file upload multipart shape; drag-drop sets file |

### 19.3 Router-walk extension

The existing router-walk test (ADR 0005) gains the new torrent routes and confirms none are in `PUBLIC_ROUTES`.

## 20. Open questions

1. **Tracker host refresh cadence.** 10 min is a starting value. If the sync task's `maindata` response includes per-torrent tracker changes (it does not, per qBittorrent's published API), the refresh can be event-driven. Until verified against a real qBittorrent 4.x/5.x instance in M6-6, the 10 min timer stands. If it proves expensive (many tracker fetches sustained), raise to 30 min.

2. **InfoHash v2 support.** qBittorrent 5.x adds v2 hashes. The `hash_v2` text field is reserved in section 5.2 but the current provider model has no `infohash_v2` field. M6 ships v1 only; adding v2 is a provider-model addition, not a core change, and belongs in a follow-up once a v2-capable qBittorrent is on staging.

3. **Selection persistence across filter changes.** The spec treats selection as a set of hashes. When the user changes the filter, rows that no longer match disappear from view but stay in the selection set. If the user then runs a bulk action, it applies to the full selection including hidden rows. This matches qBittorrent's behaviour and is the simpler rule; the alternative (clear selection on filter change) surprises users who filtered to inspect, then acted. Revisit if user testing shows confusion.

4. **Instance reachability during bulk action.** If one of three instances is unreachable when a bulk action spans all three, the action applies to the reachable two and reports the third's hashes under `errors` with `instance_unreachable`. The spec does not retry. A "retry failed" button on the toast is a follow-up.

5. **Peer list refresh while the peers tab is open.** The spec says "refreshed on tick while tab active" but does not fix the tick. 3 s is the starting value, configurable per-session. The peer endpoint returns a few hundred rows at most; polling it every 3 s per open inspector is acceptable. If many inspectors are open across tabs, the server coalesces concurrent requests (section 15.2).

6. **Delete-with-files semantics.** qBittorrent's `deleteFiles` flag deletes the content at `save_path`/`content_path`. For torrents whose content path points outside the instance's default save directory (manual move), the flag still deletes where the files are. The confirmation dialog (section 7) must show the `content_path` to the user so they know what is at risk. M6 does not implement a recycle-bin; `qbit_manage`'s soft-delete is noted as a future direction only.

7. **Multi-select tag picker behaviour.** `set_tags` replaces all tags on the selection with the provided set. An "append tags" variant is OUT for M6; users who need to add one tag to many torrents do it in two steps (read current tags, submit the union). Revisit if requested.
