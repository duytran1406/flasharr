# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users
A single self-hoster — one person (or a household) running their own home media server. They
keep a Fshare.vn VIP account (and optionally a TorBox debrid account), watch through Jellyfin,
Emby, or a direct media player, and want automated movie, series, and anime management
without maintaining a sprawling stack of separate Sonarr, Radarr, Prowlarr, Bazarr, Unpackerr,
and qBittorrent containers. They are technically comfortable (they read API keys, paths, and
CIDRs) and want setup, migration from legacy \*arr installs, and daily queue monitoring to be
legible at a glance from a desktop browser or a phone in the evening.

## Product Purpose
Flasharr v3.0.0 is a self-contained media acquisition engine, multi-segment HTTP & native BitTorrent
downloader, and embedded \*arr library suite in a single container. It discovers movies and
series, searches Fshare's 6,178-folder FTS5 catalog alongside direct Torznab/RSS feeds,
Stremio addons, and 5 built-in public trackers (`Nyaa`, `SubsPlease`, `YTS`, `EZTV`, `1337x`),
downloads the best edition at line speed (`Fshare VIP → TorBox → Direct HTTP → Native
BitTorrent`), unpacks archives, verifies container stream headers without `ffprobe`, places
files into `/movies` and `/tv`, fetches Vietnamese and English subtitles, and notifies
Jellyfin or Emby. Success means: a monitored title or manual grab downloads at full speed,
passes stream verification, lands cleanly in the library with `vi`/`en` subtitles, and shows
its entire lifecycle in one unified queue with zero external \*arr containers.

## Positioning
One container, one queue, one library truth. Traditional setups split discovery, indexing,
downloading, unpacking, library organization, and subtitle fetching across six or seven
services glued together by emulation shims. Flasharr owns the entire lifecycle natively:
every Fshare link, cached debrid item, direct HTTP file, torrent, and automated wanted grab
shares one `Acquisition` state machine, one `STRICT` SQLite catalog, one quality/edition
judge (`Vietnamese VIP Preferred` with `VietDub`/`VietSub`/DV/HDR scoring), and one history.

## Operating Context
- Runs as a single Docker container on a home server or NAS (`:8484`), optionally fronted by
  a trusted reverse proxy with Authelia / Authentik SSO (`FLASHARR_AUTH_MODE`: `builtin`,
  `trusted_proxy`, or `hybrid` with CIDR-verified `Remote-User` headers).
- Existing Sonarr v3 / Radarr v3 users can migrate their libraries in one click
  (`/api/library/migrate/arr`) or adopt existing `/movies` and `/tv` folders directly from
  disk (`/api/library/scan`).
- Provider credentials (Fshare VIP, TorBox, TMDB, TVDB, OpenSubtitles, Subdl, Torznab,
  Prowlarr, Jellyfin, Emby) are configured in Settings and stored encrypted with AES-256-GCM;
  the API never returns secret values, only `"set"` / `"not set"`. Zero-key sources (5 public
  trackers and Podnapisi subtitles) work out of the box.
- Media lives on disk behind a download root plus movie and series library roots (on a shared
  mount so native BitTorrent placement uses instant, seed-safe hardlinks).
- The browser is dark-room viewing (evening / home theatre) — the UI is dark-only.

## Capabilities and Constraints
- Slices are compiled in and reported by `GET /api/capabilities` (`auth`, `settings`,
  `plugins`, `acquisitions`, `catalog`, `search`, `library`, `discovery`); a page whose
  slice is missing renders "not in this build" instead of fetching.
- Realtime is one multiplexed WebSocket per tab (`GET /api/ws` across `acquisition`,
  `search:<id>`, `settings`, `provider`, `system` with sequence replay and `resync`); the
  browser never polls after the initial HTTP load.
- Indexers, resolvers, subtitle providers, metadata providers, and Jellyfin/Emby notifiers
  read through the plugin registry **live**, so an integration configured after boot takes
  effect immediately with no container restart.
- Queue and library state are server-owned: every `Acquisition` state transition is persisted
  before its side effect starts, and 5 background `TaskSupervisor` loops drive automated
  delay gates, RSS + Fshare delta grabs, wanted searches, failover, and metadata refresh.
- Lists are server-side sorted/filtered and paginated (`{items, next_cursor}` or `{items, total}`).
- Every `/api/*` route requires authentication (session cookie, header API key, or
  CIDR-verified M10 proxy header) except the 5 explicit public bootstrap/health routes.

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
- 18 real product screens in `frontend/src/routes/`: dashboard (`/`), discover (`/discover`),
  library (`/library`, `/library/series/[id]`), calendar (`/calendar`), downloads
  (`/downloads`), interactive search (`/search`), media details with probed stream badges and
  `vi`/`en` subtitle controls (`/movie/[id]`, `/tv/[id]`, `/collection/[id]`), embedded \*arr
  operations (`/arr/queue`, `/arr/wanted`, `/arr/history`, `/arr/blocklist`, `/arr/tasks`,
  `/arr/settings`), multi-tab settings including Migration, Indexers, Subtitles, Media
  Servers, and M10 Security (`/settings`), and onboarding (`/setup`).
- Token source of truth: `core-ui/styles/tokens.css`; design rules: `docs/DESIGN_LANGUAGE.md`.
- No marketing site, testimonials, pricing or unverified benchmark claims exist and none may
  be invented.

## Product Principles
1. **One queue, one truth.** Never show two overlapping progress models; every acquisition
   source converges on the same states and the same history.
2. **Server owns state.** The UI renders what the server says; it never optimistically
   invents queue state or polls behind the socket's back.
3. **Integrations are configuration, not builds.** Adding a key, tracker, subtitle provider,
   or media server URL takes effect without a redeploy or container restart.
4. **Density with calm.** Queue, library, and stream badges are information-dense, but one
   heading, one status line, and one primary action keep each surface readable.
5. **Failures name the fix.** Every error states what broke and what to do next.

## Accessibility & Inclusion
Keyboard-first operation for the queue, modals, and menus (focus ring on `--cui-primary`, 44px
minimum targets), `prefers-reduced-motion` respected throughout, and text contrast kept at
body 4.5:1 on the dark glass surfaces.
