# Spec: search results screen (v2 design)

Task M3-9a, main session, 2026-11-14. Inputs: the results bugs in `BUGS.md` (§3.1),
the legacy `fe:lib/components/smart-search/*` (12 files) and `smart-grab/*` (7 files),
the user's three survey complaints (confusing grouping and order; results that arrive
slowly or all at once; layout and visuals), `ARCHITECTURE` sections 6, 8 and 11, and
`ACCEPTANCE.md` A-M3-1 to A-M3-7.

This is a design spec, not a legacy record: it defines what M3-9b builds. Where it
touches the API shape it states the assumption it makes about M3-7/M3-8; those tasks
own the events and DTOs and may adjust names, not meaning.

A clickable mock of this dialog (movie, episode, season; desktop and phone width)
ships beside this spec as an artifact linked from `RESULTS.md`.

## 1. The dialog is a session view

The dialog opens on `POST /api/searches` and shows one search session. It is not a
form that waits for one answer document.

- While open, the dialog is subscribed to topic `search:<session id>`. Closing it
  calls `DELETE /api/searches/{id}` — A-M3-6: the search stops on the server.
- Every state the dialog shows — per-source status, groups, ranks — comes from
  events, never from polling. A reconnect resubscribes with the last sequence
  number and gets a replay or `resync` (ARCHITECTURE §8).
- The dialog has three regions, top to bottom: **status**, **controls**, **results**.
  On phone width they stack; the results list takes the remaining height and scrolls
  inside itself.

### Why

B-SRCH-01/B-SRCH-02: the legacy dialog showed one document after every source
finished or the 30–45 s deadline; what arrived before the deadline was thrown away.
A session with events is the architecture's answer (§6) and matches the user's
"arrive slowly or all at once" complaint directly.

## 2. Status region: per-source, live

One row per configured source, each with its own state. This replaces the legacy
single "searching…" line and the `<details>` diagnostics dump.

| State | Shown as |
|---|---|
| queued | grey dot, name |
| searching | pulsing cyan dot, name, elapsed mm:ss ticking |
| done | green dot, name, `N results` |
| failed | red dot, name, one-line reason (timeout names the wait: `timed out after 20 s`) |
| timed out | as failed, reason from the per-source timeout |

- Rows appear as sources start (`source_started`), not all at once on open.
- `done`/`failed` rows stay visible until the session ends; the user can still see
  why a source is empty.
- The whole session shows one line at the bottom of the region: `Searching… 3 of 5
  sources answered` while running, `Search finished · 47 results in 8 groups` on
  `done`. Nothing is discarded on the overall deadline (B-SRCH-02): at the deadline
  the server emits `done` with whatever arrived.

### Why

A-M3-1 (each source shows its own status) and A-M3-2 (a slow source is shown as
timed out with its name, the others' results usable). The legacy dialog's
"Source diagnostics" `<details>` hid this behind a collapsed element nobody opened.

## 3. Results region: groups, not files

The list shows **release groups** — one row per release identity — never raw files
or provider rows.

- A group row shows: the parsed name (title, year), badges, and per-source chips.
- Badges, in a fixed order: resolution (quality), size, seeders or cache state,
  language (VIE/SUB), HDR/DV. Badges come from the parser tokens (B-SRCH-20), not
  from substring guesses on the name.
- Source chips: one per source that offers this release — `FSHARE`, `PROWLARR`,
  `STREMIO`, `TORBOX · cached` — placed at the row's end. A release found by three
  sources is one row with three chips (B-SRCH-13), and cache state lives on the
  TorBox chip (`cache_updated` repaints it).
- The rank is visible in the row's attributes, not as a `#1` number: the strongest
  attribute leads. No rank column.

- Movie search: a flat list of groups.
- Episode search: a flat list of groups; a season pack that covers the episode is
  a group row labelled `SEASON PACK · covers S01E02`, not a separate list
  (B-SRCH-10, B-SRCH-11).
- Season search: groups first — season packs and per-episode files grouped by
  release identity — then a **coverage strip**: one chip per episode of the season,
  green when the group above covers it (A-M3-4). The strip is read-only summary;
  picking a group is the action.

### Why

The user's first complaint: confusing grouping and order. The legacy UI had two
lists the UI merged again (`packages` and episode files), "one-episode packages"
(B-SRCH-11), and packs dropped when they had no episode number (B-SRCH-10). One
grouped list per release identity is the architecture's model (§6) and is stable
while results arrive.

## 4. Order: stable, server-owned, explained

- The server sends the order; the browser never re-sorts (B-SRCH-09). The client
  applies insert positions from `order.rs` events.
- A group shown on screen keeps its position. New groups insert by rank; the client
  marks them `new` for a few seconds (a cyan left edge fading out) so arrival is
  visible without motion (A-M3-3).
- Final ranks arrive with `done`; rows do not jump — the final order equals the
  arrival order's stable sort, and the visible attributes (quality, size, seeders,
  cache) explain the order.

### Why

A-M3-3 and B-SRCH-09. Legacy order was overridden three times, equal groups came
out of a `HashMap` in random order, and the frontend sorted again. The user sees
"stably while results arrive" only if neither side re-sorts.

## 5. Controls: filter and sort, minimal

- **Source filter**: a chip per source (`All · Fshare · Prowlarr · Stremio · TorBox`)
  with live counts. Selecting a chip filters the list client-side to groups whose
  source set intersects it; counts update as events arrive.
- **Sort**: `Best` (the server order) is default. Alternatives: `Size`, `Seeders`,
  `Cache`. Client-side re-sort of the current groups only; it never changes the
  insert order the server owns — a new arrival still inserts by server rank, and
  the chosen sort is applied on top.
- No quality-group tabs, no `best` filter mode, no intent tabs. Those were legacy
  sorting layers (B-SRCH-09) and the user found them confusing.

### Why

The user's complaint about layout and visuals named "too many controls doing the
same thing". Two controls with clear jobs.

## 6. Row anatomy

```
┌──────────────────────────────────────────────────────────────┐
│ Movie.Name.2026.2160p.WEB-DL.DDP5.1.Atmos.x265  [2160p][x265] │
│ 42.1 GB · 128 seeders · Exact match                          │
│                              [FSHARE] [PROWLARR] [TORBOX ✓]  │
│                                             [ Details ] [ Get ] │
└──────────────────────────────────────────────────────────────┘
```

Desktop: name + quality badges on line one, signals on line two, source chips right,
actions right. Phone: name and badges wrap; signals and chips become one wrapped
row; `Get` becomes a full-width button under the row.

- `Get` sends `POST /api/searches/{id}/grab` with the candidate id. The response is
  the created acquisition; the row shows `Sent to downloads` inline and the dialog
  does not navigate away (A-M3-5).
- `Details` expands the row in place: every source offer of this release (name,
  indexer, size, seeders, cache), and for a season pack the covered episodes.
- The browser never receives a download URL containing a provider key — a grab
  refers to the candidate id; chips carry no URLs (A-M3-5).

### Why

One row per group with its sources visible replaces the legacy two-list merge and
the rename-after-grouping artefact (B-SRCH-22's class of bug). A-M3-5 requires the
"an acquisition was created" acknowledgement without leaving the dialog.

## 7. What the store does (M3-9b contract)

`lib/stores/search.svelte.ts` + `search.reducer.ts`:

- Opens the session, subscribes, applies events through a pure reducer
  (`source_started`, `candidates`, `cache_updated`, `source_finished`,
  `source_failed`, `done`), closes the session when the dialog closes.
- The reducer owns: source status map, group list with stable insert positions,
  `new` flags with expiry, coverage strips, grab outcomes.
- Pure helpers kept from legacy `resultUtils.ts`: `formatResultSize`, badge
  derivation **only** where the server does not send the parsed tokens. Grouping
  and ranking are the server's job and are **not** ported.
- Every event kind has a reducer test; ordering stability across interleaved
  arrivals is tested by interleaving two event streams.

### Why

M3-9b's task block names these files; this section fixes their boundary so the
build task does not re-decide it.

## 8. Visual language

The app's Cyber-Dark tokens (`core-ui/styles/tokens.css`) unchanged: cyan accent
`--cui-primary`, mono face for signals and counts, sharp corners, glass rows.
Arrival is the cyan left edge, not motion. Per-source states use the score colours
(`--cui-success`, `--cui-danger`) only as dots and chips, never as row backgrounds.

### Why

The complaint "layout and visuals" was about density and inconsistency, not about
the palette; keeping the existing token set keeps the dialog native to the app and
leaves the visual review to the mock.

## 9. Design choices and reasons (for the user's review)

| Choice | Reason |
|---|---|
| Session view with per-source status rows | A-M3-1, A-M3-2; the all-or-nothing answer is the top-ranked observed bug (B-SRCH-01/02) |
| One flat group list per release identity | A-M3-3; kills the two-list merge, the one-episode package and the dropped packs at once |
| Source chips on the row, not tabs | B-SRCH-13: one group listing every source; the filter chips do the tab job without a second list |
| Coverage strip in season search only | A-M3-4: per-episode coverage is season information; movie/episode lists stay flat |
| Server-owned order, client-marked arrivals | B-SRCH-09 and the architecture's stable-insert rule (§6) |
| Grab acknowledges inline | A-M3-5: "the dialog says an acquisition was created" without navigation |
| Two controls (source filter, sort) | The user's complaint named control overload; each remaining control has one job |
| No rank numbers | The order is explained by visible attributes (A-M3-3), not by an opaque integer |
| Progressive arrival, nothing discarded | A-M3-1, B-SRCH-02 |
| Badge values from parser tokens | B-SRCH-20 (the `dv` substring bug) |
