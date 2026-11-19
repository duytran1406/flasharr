# M9. Recovery UI restoration and API rewire

**Goal:** Flasharr's web UI is the recovery/2026-09-02 design (layout, pages, components, tokens), and every page functions against the v2 backend. Only the extra pages and components M7 added (`/arr/*`, `/search`, the media-card system, the library write dialogs) stay beyond the recovery surface, restyled to match it.

**Depends on:** M7 (capability parity). M8 is paused while M9 runs; the production cutover still needs its own go-ahead.

## Exit criteria

- The layout, styles, tokens, page organisation and components of the UI come from `origin/recovery/2026-09-02`; the `lucian-*` polish pass is not applied.
- No frontend file outside `lib/api/` calls `fetch(`; the guard allowlists only shrink.
- Movie, TV, collection, discover, home, library, calendar, downloads, torrents, settings, setup, smart-search and smart-grab pages load their data from v2 endpoints.
- Full detail pages show what the recovery UI showed: tagline, runtime, genres with names, keywords, ratings, external ids, collection banner, seasons and episodes.
- The downloads page keeps its batch-first layout: batch rows expand into season groups and episodes.
- `scripts/check-all.sh --frontend` is green; staging loads every route without browser errors; the user signs off on the look.

## Decisions

- ADM 0013/0015 unchanged. **ADR 0015** parks the Authelia proxy-login bridge for M10 (design only, pre-seeded users).
- **ADR 0016** extends `MediaDetails` and the discovery endpoints with the fields the recovery detail pages need, adds TMDB season details and a TV route resolver.
- **ADR 0017** adds an opaque `batch_id`/`batch_name` to `Acquisition` so the batch UI keeps stable grouping; the client generates the id, the server only stores and filters it.
- Lucian UX/UI polish (the seven selected elements and `--ux-*` token map) is **deferred past M9**, not applied here.

| ID | Task | Tier | Depends on |
|---|---|---|---|
| M9-0 | Scout recovery vs v2 diff | Cheap | M7 |
| M9-1 | Restore recovery tokens/app.css/layout shell | Cheap | M9-0 |
| M9-2 | Replace components with recovery's 103 | Cheap | M9-0 |
| M9-3 | Restore recovery stores/services | Cheap | M9-0 |
| M9-4 | Restore recovery routes | Cheap | M9-1, M9-2 |
| M9-5 | Auth bridge: session compatibility + one-time key | Cheap | M9-3 |
| M9-6 | Backend: rich media detail endpoints (ADR 0016) | Top | M9-4 |
| M9-7 | Rewire data layer to v2 API | Cheap, one agent per store | M9-5, M9-6 for detail fields |
| M9-8 | Frontend gate + staging visual smoke | Cheap, main session | M9-7 |
| M9-9 | Close M9 in RESULTS and ROADMAP | Cheap | M9-8 |

---

### M9-0. Scout recovery vs v2 diff

- **Done at `7f10bb9`.** ~100 files were already identical; 25 differed and were replaced; 35 recovery-only files were added; `lib/styles/lucian-tokens.css` was deleted.
- The nine-agent field-level audit (2026-11-20) is the contract for this task: `movie`, `tv`, `browse`, `downloads`, `smart`, `settings`, `arrlib`, `backend-media`, `backend-acq` findings.

### M9-1 .. M9-4. UI restoration

- Done at `7f10bb9` (shell, components, services, stores, routes) and `29d29fd` (auth bridge). All recovery pages, components, stores and support files are in `frontend/src`.
- The M7 additions stay: `routes/arr/*`, `routes/search`, `lib/components/arr/*`, `lib/components/search/*`, `lib/components/media-card/*`, library write dialogs, `lib/api/*`, and the v2 app stores. They are restyled only where a recovery token/component replaces a hard-coded style.

### M9-5. Auth bridge

- Done at `29d29fd`. `AuthStore` exposes both the v2 `phase` API and the recovery `session`/`submit`/`refresh`/`loading` surface. Setup stops on the phase that shows the one-time API key; `finishSetup()` enters the app after the key was seen.

### M9-6. Backend: rich media detail endpoints

- **Read:** ADR 0016 and its test plan.
- **Do:**
  1. Extend TMDB models (`Genre.name`, movie `tagline`/`runtime`/`status`/`revenue`/`budget`/`original_language`/`keywords`/`release_dates`/`belongs_to_collection`, series `tagline`/`number_of_seasons`/`number_of_episodes`/`episode_run_time`/`keywords`/`content_ratings`, fuller `Season`, new `SeasonDetails`/`Episode`) and the two `append_to_response` values.
  2. Add `TmdbClient::season_details`.
  3. Extend `MediaDetails` and every provider mapper with the new fields; providers that cannot fill a field use `None` or an empty list.
  4. Extend `DiscoveryDetailDto`/`SeasonDto`, add episode detail types and `GET /api/discovery/tv/resolve/:id`.
  5. Regenerate the frontend API types.
- **Verify:** ADR 0016 test plan items 1–6; `cargo test --workspace`; API types `--check`; guard.

### M9-7. Rewire the data layer

- **Read:** ADR 0017 and the nine-agent audit.
- **Do:** every store and page talks to v2 endpoints through `lib/api/client` only. Mapping:
  - `services/tmdb.ts` → `/api/discovery/*` and `/api/images/*`.
  - `stores/arr.ts` → `/api/library/*`, `/api/arr/*` admin, with adapter functions preserving the recovery types.
  - `stores/downloads.svelte.ts` → `/api/acquisitions`; the batch UI groups by `batch_id` (ADR 0017) and derives `BatchSummary` counters client-side; websocket events use the v2 `acquisition` topic.
  - `stores/system.ts`, `settings.ts`, `account.svelte.ts`, `setup.svelte.ts` → `/api/settings/general`, `/api/plugin-instances`, `/api/providers/status`, `/api/arr/health`; absent legacy features are explicit "not in this build" values, never calls to dead URLs.
  - `stores/qbit.svelte.ts` → `/api/torrents` and its admin actions; missing qBittorrent-specific operations keep their signatures and report that they are unavailable.
  - Smart-search/smart-grab → `/api/searches` sessions, `search:<id>` events and `/api/searches/:id/grab`; batch grouping keeps its UUID.
- **Verify:** zero `fetch(` outside `lib/api/`; guard allowlists shrink to empty; `npm run check`, `npm run lint`, `npm test`, `npm run build`; a scripted staging pass loads every route.

### M9-8. Gate + staging visual smoke

- **Main session.** One full `scripts/check-all.sh --frontend`, then deploy to staging with the pre-approved `deploy.sh --staging`. Walk each route, check the console for errors, compare the look with recovery, and check that data appears. Record the deployed hash and the exact commands/output in `RESULTS.md`.
- **Do not** touch production or LXC 112 outside `flasharr-staging`.

### M9-9. Close M9

- Update `ROADMAP.md` with the M9 row and `RESULTS.md` with the truthful closure: hash, gate output, which scenarios were visual-only, and any deferred gaps. Move the Lucian polish task to M10 or leave it explicitly parked.
