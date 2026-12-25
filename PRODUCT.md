# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users
A self-hoster or household running a home media server. They may use Fshare.vn VIP or
TorBox and watch through Jellyfin, Emby or a direct media player. They want to manage
movies, series and anime without maintaining separate Sonarr, Radarr, Prowlarr, Bazarr,
Unpackerr and qBittorrent containers. They're comfortable with API keys, paths and CIDRs.
They need to set up or migrate a library on desktop and check a queue from a phone in
the evening.

## Product Purpose
Flasharr v3.0.0 combines media discovery, HTTP and BitTorrent downloads, and an embedded
\*arr library suite in one container. Search the Fshare catalog, configured indexers and
public trackers, then choose a release or explicitly opt into automatic grabs. Follow a
transfer through verification and import, check subtitle availability and see what needs
attention without switching tools.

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
- Existing Sonarr v3 / Radarr v3 users can preview and migrate their libraries
  (`/api/library/migrate/arr`) or adopt existing `/movies` and `/tv` folders directly from
  disk (`/api/library/scan`).
- Provider credentials (Fshare VIP, TorBox, TMDB, TVDB, OpenSubtitles, Subdl, Torznab,
  Prowlarr, Jellyfin, Emby) are configured in Settings and stored encrypted with AES-256-GCM;
  show whether a credential is set without revealing it. Distinguish this from a newly
  issued Flasharr API key, shown once for copying.
- Media lives on disk behind a download root plus movie and series library roots (on a shared
  mount so native BitTorrent placement uses instant, seed-safe hardlinks).
- Design for dark rooms and evening use. The UI is dark-only.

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
- The server owns queue and library state. Background grabs (including RSS, wanted
  searches and failover) require `LibrarySettings.auto_grab_enabled`. Monitoring a
  title alone does not enable automatic downloads.
- Distinguish a filtered view or a page of results from the total library or queue.
- Every `/api/*` route requires authentication (session cookie, header API key, or
  CIDR-verified M10 proxy header) except the 5 explicit public bootstrap/health routes.

## Brand Commitments
- Name: **Flasharr**. Voice: direct, technical, calm. State the fact and the next action.
- **Flasharr Obsidian** is the dark-only v3 design language across desktop and mobile.
  Its four dark surfaces, cyan-on-steel actions, glass edges and Neotriad wordmark
  come from `core-ui` on `origin/main` (`b535d0c`). Let artwork lead browsing and
  title pages. Keep fields opaque and operational rows aligned for comparison.
- **Lucian UX/UI** sets the interaction standard. A press responds immediately, a marker
  follows selection, and confirmation waits for the result. Preserve keyboard and touch
  access and the same state information with motion reduced. Use Flasharr colors and type,
  not a second theme. See the [visual contract](DESIGN.md) and [interaction guide](docs/DESIGN_LANGUAGE.md).

## Evidence on Hand
- [Product routes](frontend/src/routes): Dashboard (`/`), Discover (`/discover`),
  Library (`/library`, `/library/series/[id]`), Calendar (`/calendar`), Downloads
  (`/downloads`), Smart Search (`/search`), title and collection details
  (`/movie/[id]`, `/tv/[id]`, `/collection/[id]`), Library Ops (`/arr/queue`,
  `/arr/wanted`, `/arr/history`, `/arr/blocklist`, `/arr/tasks`,
  `/arr/settings`), [Settings sections](frontend/src/lib/components/settings/settingsTabs.ts)
  (`/settings`), migration (`/settings?tab=migration`) and onboarding (`/setup`).
- Token source of truth: [core-ui](core-ui/styles/tokens.css).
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
6. **Automation is opt-in.** Default background auto-grab to off. Leave monitoring and
   search on add unchecked on new entries. Keep manual search, single-title grabs and
   Smart Grab available.

## Accessibility & Inclusion
Make the queue, dialogs and menus usable by keyboard. Keep focus visible, touch targets at least
44px, body text contrast at least 4.5:1 and respect `prefers-reduced-motion`.
