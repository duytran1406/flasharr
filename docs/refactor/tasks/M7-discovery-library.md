# M7. Discovery and library

**Goal:** the browsing pages work on the new API and are made of small components: home, discover, movie, TV, collection, library and calendar.

**Exit criteria, on staging:**
- Home shows trending and new releases; discover filters work.
- Movie, TV and collection pages show details, what is in the library, and what is downloading, and open the search dialog.
- Library and calendar pages show Sonarr and Radarr data.
- There is one `MediaCard` component.
- No page or component in these areas is over 500 lines.
- Every M7 scenario in `ACCEPTANCE.md` passes.

| ID | Task | Tier | Depends on |
|---|---|---|---|
| M7-0 | Kickoff | Top | M5 |
| M7-1 | Discovery API | Mid | M3-1, M5-5 |
| M7-2 | One media card | Top | M1-9 |
| M7-3 | Home page | Mid | M7-1, M7-2 |
| M7-4 | Discover page and filter bar | Mid | M7-1, M7-2 |
| M7-5 | Movie, TV and collection pages | Mid, one agent per page | M7-1, M7-2 |
| M7-6 | Library and calendar pages | Mid | M5-5, M7-2 |
| M7-7 | Staging check | Cheap, main session | all |

M7-1 and M7-2 can start as soon as their dependencies are met, in parallel with M5 and M6.

---

### M7-1. Discovery API
- **Read:** `specs/api-frontend-map.md` (home, discover, detail pages); legacy `api/discovery.rs`, `api/tmdb.rs`, `services/discovery_service.rs`.
- **Create:** `core/src/app/discovery/{mod,service}.rs`; `server/src/http/routes/{discovery,media,images}.rs`; DTOs.
- **Do:** endpoints for trending, popular, new releases, discover with filters, title search, movie details, series details with seasons and episodes, collection details, and related titles. Each item carries its library status (from `LibraryManager`) and acquisition status. `images.rs` proxies TMDB images with a size allowlist and a path check, and sets cache headers. One mount only: the legacy double mount at `/api/discovery` and `/api/discover` (AUDIT R17) is not repeated. Add `discovery` to capabilities.
- **Tests:** each endpoint against fake metadata and library ports; the image route rejects a path outside the allowlist.

### M7-2. One media card
- **Read:** AUDIT R22; `components/MediaCard.svelte` (740 lines; used by the library page and `dashboard/RecentlyAdded.svelte`), `components/cards/MediaCard.svelte` (555 lines; used by `DiscoverResultsGrid`, `RelatedMediaSection`, the movie page), core-ui `MediaCard.svelte` (94 lines; unused).
- **Create:** `lib/components/media-card/{MediaCard,MediaCardPoster,MediaCardBadges,MediaCardActions}.svelte`, `media-card.types.ts`.
- **Do:** list the props and the visual states of both local cards in the report. Define one component with variants that covers them. Show the variants to the user before migrating callers. Then migrate each caller and delete both old files. Colours and spacing come from tokens.
- **Depends on decision D8** for whether the core-ui card is deleted or becomes the home of the new one.

### M7-3. Home page
- **Change:** `routes/+page.svelte` (1,467 lines: 217 script, 291 markup, 960 style), `components/dashboard/*`.
- **Create:** `lib/stores/home.svelte.ts`; section components under `components/dashboard/`.
- **Do:** split by visible section; each section loads through the store from the discovery and acquisitions APIs. Replace `stores/system.ts` usage; map what `system.ts` (1,010 lines) provides first and list which parts are still needed. Delete what is not.

### M7-4. Discover page and filter bar
- **Change:** `routes/discover/+page.svelte`, `components/DiscoverFilterBar.svelte` (1,144 lines), `components/discover/*`.
- **Do:** the filter bar becomes a folder of small components with one filter-state object that serializes to the URL query. Results page through the discovery API.

### M7-5. Movie, TV and collection pages
- **One agent per page:** `routes/movie/[id]` (1,156 lines), `routes/collection/[id]` (1,237), `routes/library/series/[id]` (668), and `routes/tv/[id]` (580, already decomposed) to repoint.
- **Model:** the TV page and `components/media/{TVDetailHero,TVActionPanel,TVEpisodeList,RelatedMediaSection}.svelte`.
- **Do:** give each page a hero, an action panel and content sections as components; load through one store per page; use `$app/state` (the series page still uses `$app/stores`). The action panel opens the search dialog from M3 with the right intent. Decide with the user whether `library/series/[id]` and `tv/[id]` should be one page, since both show a series.

### M7-6. Library and calendar pages
- **Change:** `routes/library/+page.svelte`, `routes/calendar/+page.svelte`, `components/library/*`, `components/calendar/*`.
- **Do:** repoint to `lib/stores/library.svelte.ts` (M5-5). Server-side sort and filter for the library list.

### M7-7. Staging check
- **Main session.** Run the M7 scenarios. Compare the data behind each page with production's, read-only through its open discovery routes, and list every difference in `RESULTS.md` as intended or a defect.
