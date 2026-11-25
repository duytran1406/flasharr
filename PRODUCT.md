# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users
A single self-hoster — one person (or a household) running their own media server. They
already run Sonarr, Radarr or Prowlarr, keep a Fshare.vn premium account, and watch
through a media player. They are technically comfortable (they read API keys and URLs)
but they are not a UI specialist: they want the queue to be legible at a glance and the
setup to finish without guessing. They check the app from a desktop browser most of the
time and from a phone in the evening.

## Product Purpose
Flasharr turns Fshare.vn links and torrents into a unified download queue that *arr apps
can drive: it presents itself as a Newznab indexer and a SABnzbd client, so Sonarr and
Radarr can push releases to it exactly as they would to any other backend. It also browses
media (via metadata providers) and shows what Sonarr and Radarr already hold, so the user
can find, queue and inspect a title without switching tools. Success means: an *arr
request lands in Flasharr, downloads at line speed, imports into the library, and the user
sees the whole thing in one queue with no surprises.

## Positioning
One queue for every acquisition source. Other tools mirror one downloader or one indexer;
Flasharr owns the acquisition (one `Acquisition` with a plan of steps), so a single Fshare
link, a torrent, a debrid-cached file and an *arr-triggered request all share one state
machine, one progress model and one history.

## Operating Context
- Sonarr / Radarr / Prowlarr run on the same LAN (e.g. `192.168.1.x`) and talk to Flasharr
  over its HTTP API; Flasharr talks back to them for library reads and imports.
- Fshare.vn account credentials and TorBox/Stremio credentials are entered in Settings and
  stored encrypted; the API never returns a secret value, only "set" / "not set".
- Metadata keys (TMDB, TVDB) are entered in Settings → General.
- Media lives on disk behind a download root plus one or more library roots.
- The browser is dark-room viewing (evening / home theatre) — the UI is dark-only.

## Capabilities and Constraints
- Slices are compiled in and reported by `GET /api/capabilities` (`auth`, `settings`,
  `plugins`, `acquisitions`, `catalog`, `search`, `library`, `discovery`); a page whose
  slice is missing renders "not in this build" instead of fetching.
- Realtime is one WebSocket per tab; the browser does not poll after the first load.
- Library and discovery read through the plugin registry **live**, so an integration
  configured after boot appears on the next request (no restart).
- Queue state is server-owned: a transition is persisted before its side effect starts.
- Lists are server-side sorted/filtered and return `{items, total, next_cursor}`.
- Every route needs a session except the explicit public list.

## Brand Commitments
- Name: **Flasharr**. Voice: direct, technical, calm; states the fact and the next action.
- Visual identity is pinned by the existing build and is binding: cyber sci-fi / "Cyber-Dark
  Elite" — near-black surfaces, cyan `#00f3ff` primary, mint `#00ffa3` success, violet
  `#7000ff` accent, gold `#ffb700` premium, layered glass panels, halftone polka-dot
  texture, sharp corners on structural chrome, Outfit headings / Inter body / JetBrains
  Mono for labels and numerals.
- Dark-only. No light theme, no theme toggle.
- The user explicitly chose to keep this world on 2026-11-24 rather than adopt a new palette.

## Evidence on Hand
- Real product screens in `frontend/src/routes/` (dashboard, discover, library, calendar,
  downloads, settings, setup, search, movie/tv/collection detail).
- Token source of truth: `core-ui/styles/tokens.css`; design rules: `docs/DESIGN_LANGUAGE.md`.
- No marketing site, testimonials, pricing or benchmark claims exist and none may be
  invented.

## Product Principles
1. **One queue, one truth.** Never show two overlapping progress models; every acquisition
   source converges on the same states and the same history.
2. **Server owns state.** The UI renders what the server says; it never optimistically
   invents queue state.
3. **Integrations are configuration, not builds.** Adding a key or a URL must take effect
   without a redeploy or a restart.
4. **Density with calm.** The queue is information-dense, but one heading, one status line
   and one primary action keep each surface readable.
5. **Failures name the fix.** Every error states what broke and what to do next.

## Accessibility & Inclusion
Keyboard-first operation for the queue and menus (focus ring on `--cui-primary`, 44px
minimum targets), `prefers-reduced-motion` respected throughout, and text contrast kept at
body 4.5:1 on the dark glass surfaces.
