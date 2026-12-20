# DebridUI Architectural Synthesis & Flasharr Adoption Blueprint

- **Reference Upstream:** [`viperadnan-git/debridui`](https://github.com/viperadnan-git/debridui) (Next.js App Router, TypeScript, Tailwind/shadcn, Drizzle/PostgreSQL, Cloudflare CORS Worker)
- **Target Architecture:** Flasharr v3.0.0+ (Rust 5-crate hexagonal single binary + embedded segmented HTTP & `librqbit` engine + SQLite WAL + Svelte 5 Cyber-Dark Elite `--cui-*` + zero-poll `/api/ws`)
- **Status:** P0 Active Adoption (v3.0.0) · P1/P2 Architectural Roadmap

> [!IMPORTANT]
> **Clean-Room & License Boundary (`GPL-3.0` Study Only):** Like `Ghost-Downloader-3` in [ADR-0018](refactor/adr/0018-unified-downloader.md), `viperadnan-git/debridui` is licensed under `GPL-3.0` and is studied strictly for protocol conventions, UX workflows, and ecosystem interoperability. Zero code is copied or translated. All Flasharr implementations are clean-room Rust (`flasharr-core`, `flasharr-providers`, `flasharr-server`) and Svelte 5 (`@media-set/core-ui` `--cui-*` design tokens).

---

## 1. Executive Summary

`viperadnan-git/debridui` is a modern, power-user web client for managing multi-debrid cloud accounts, browsing media catalogs, resolving Stremio addon streams, and handing off playback to external media players. Its standout strength is **frictionless clarity**: users paste any Stremio manifest URL, immediately see rich addon metadata and `/configure` links, browse clean stream rows with instant-cached `⚡` badges instead of raw multi-line scraper noise, verify infohash cache status before adding magnets, and manage multiple Debrid accounts from one unified surface.

Flasharr solves a complementary, deeper problem: **automated library acquisition, local NAS organization, Vietnamese Fshare VIP high-speed downloading, and embedded Sonarr/Radarr lifecycle management**. By synthesizing DebridUI's best Stremio and Debrid UX patterns into Flasharr's server-side Rust + Svelte 5 stack, Flasharr gains DebridUI's stream/addon polish while retaining critical architectural advantages that browser-only clients cannot match:

| Capability Dimension | DebridUI (`viperadnan-git/debridui`) | Flasharr (`v3.0.0` + DebridUI Adoption) |
| :--- | :--- | :--- |
| **Addon & Debrid Network Path** | Browser-side `fetch` routed through a required Cloudflare Worker CORS proxy (`proxy.worker.js` / `NEXT_PUBLIC_CORS_PROXY_URL`). | Server-side Rust `reqwest` with DNS-pinned SSRF protection (`net_guard`), strict size/timeout bounds, and **zero CORS proxy requirement**. |
| **Addon Secret Hygiene** | Full `addon.url` (including embedded Debrid API keys in URL path segments) is stored in Postgres and returned to the browser for client-side fetches and clipboard sharing. | Full `install_url` is encrypted at rest (`secrets.install_url`, ADR-0006) and **never returned to the browser**; UI receives sanitized `transport_host`, `has_custom_config`, and safe `{origin}/configure` links. |
| **Primary End-State** | Ephemeral streaming to external desktop/mobile players (`vlc://`, `iina://`, `infuse://`, `mpv://`, `intent://`) or manual browser download. | Automated acquisition via `flasharr-engine` (1..16-segment HTTP range downloader + native `librqbit`), atomic library import/hardlinking, embedded *arr monitoring, and Bazarr-style subtitle pipelines. |
| **Priority Chain** | `Cached Debrid Stream -> Uncached Debrid Cloud Download` (`selectBestSource` / `bestFirst`). | `Fshare VIP Direct -> Debrid Instant Cache (TorBox / Unrestricted HTTP) -> Direct HTTP -> Native BitTorrent`. |
| **Realtime Transport** | TanStack Query polling (`refreshInterval = 5000` for Real-Debrid, incremental `counter` sync for AllDebrid). | Zero-poll single multiplexed `/api/ws` push stream (`noPolling.test.ts` invariant). |

---

## 2. What DebridUI Does Exceptionally Well (5-Pillar Teardown)

### 2.1 Pillar 1 — Stremio Addon Lifecycle, Manifest Inspection & Configuration

In DebridUI (`src/lib/addons/{types,client}.ts`, `src/app/(auth)/(app)/addons/_components/*`, `src/features/addons/components/addon-card.tsx`), Stremio addons are treated as first-class, richly inspected capabilities rather than opaque URLs:

1. **Full Stremio v3 Manifest Modeling (`AddonManifest`):**
   - Reads `id`, `name`, `version`, `description`, `logo`, `types`, `catalogs`, and `behaviorHints` (`adult`, `p2p`, `configurable`, `configurationRequired`).
   - Polymorphic `resources` handling: Stremio v3 manifests express `resources` as a mixed array of plain strings (`"stream"`, `"catalog"`, `"subtitles"`, `"meta"`) **or** descriptor objects (`{ name: "stream", types: ["movie", "series"], idPrefixes: ["tt", "kitsu:"] }`). DebridUI's `hasResource(manifest, name)` normalizes both representations cleanly.
2. **Frictionless Input & URL Normalization:**
   - `AddonClient` trims `/manifest.json` and trailing slashes to establish a canonical `baseUrl`, then appends `/manifest.json`, `/stream/movie/{imdbId}.json`, `/stream/series/{imdbId}:{season}:{episode}.json`, or `/catalog/{type}/{catalogId}/{extra}.json`.
   - Inline **Clipboard Paste / Clear** button inside the monospace URL input (`add-addon-section.tsx`), 1-click curated presets, duplicate detection before save, and optimistic `order` persistence with `↑` / `↓` priority controls and `X of Y addon(s) enabled` summary counters.
3. **Actionable Addon Cards & `/configure` Launch:**
   - Each card renders a `40×40` rounded logo container (`object-contain` with puzzle icon fallback), real manifest `name` + `v{version}`, 2-line clamped `description` (`line-clamp-2`), an `Enabled/Disabled` switch, priority arrows, and—whenever `manifest.behaviorHints?.configurable` is `true`—a 1-click **Configure (`Settings ↗`)** external link to `{baseUrl}/configure`.

#### Root-Cause Gap Fixed in Flasharr v3.0.0
Prior to v3.0.0's DebridUI adoption, Flasharr's `StremioAddonsSettings.svelte` validated pasted URLs strictly for `https://.../manifest.json` (rejecting `stremio://` links on the client even though `providers::stremio::manifest::parse_install_url` supported them), called `POST /api/plugins/stremio/test` (which only returned `HealthCheckDto`), saved `originFromUrl(url)` (e.g., `"https://torrentio.strem.fun"`) as the addon's display name, and left `version`, `description`, `logo`, `resources`, and `configurable` unpopulated (`vlatest` / `"No description provided."`).

---

### 2.2 Pillar 2 — Stream Resolution, Instant-Cache Detection & Noise Reduction

Community Stremio addons (Torrentio, Comet, MediaFusion, StremThru, Jackettio, Debridio, Annatar) pack dense technical telemetry into `stream.name`, `stream.title`, and `stream.description`. DebridUI (`src/lib/addons/parser.ts`, `src/features/media/components/sources.tsx`, `src/features/media/utils/source-selector.ts`) distills this chaos into clean visual hierarchy:

1. **Instant-Cache vs Uncached Classification:**
   - DebridUI detects instant Debrid availability via `CACHED_NAME_REGEX = /instant|\+|✅|⚡/i` on `stream.name` and `CACHED_DESC_REGEX = /✅|⚡/` on `stream.description`.
   - Across the Stremio Debrid ecosystem, addons emit two distinct semantic states:
     - **Instant Debrid Cached (`instant`):** `[RD+]`, `[TB+]`, `[AD+]`, `[PM+]`, `[DL+]`, `[ED+]`, `[OC+]`, `⚡`, `⚡+`, `✅`, `Instant` — file is already stored on the Debrid CDN and resolves immediately to high-speed HTTP.
     - **Uncached Download-to-Debrid (`download`):** `[RD download]`, `[TB download]`, `[AD download]`, `[PM download]`, bare `[RD]`/`[TB]`/`[AD]` without `+`/`⚡`, `⏳`, `📥` — Debrid provider must fetch the torrent into cloud storage before serving HTTP.
2. **Structured Quality & Resolution Ladders:**
   - Ordered resolution priority: `2160p / 4K` > `1440p` > `1080p` > `720p` > `480p` > `360p`.
   - Ordered source-quality regex ladder: `BluRay REMUX` > `BluRay` > `WEB-DL` > `WEBRip` > `HDTV` > `DVDRip` > `HDRip` > `SCR` > `TC` > `TS` > `CAM`.
   - Size extraction prioritizes `behaviorHints.videoSize` (exact bytes) before falling back to regex extraction (`/\b\d+(?:\.\d+)?\s*(?:[KMGT]i?)?B\b/gi`) from `description` or `name`.
   - InfoHash extraction (`extractHash`) checks `stream.infoHash` first, then falls back to extracting a 40-char hex BTIH from `behaviorHints.bingeGroup` (handling TorBox addon hints formatted as `"torbox|<40-hex-hash>"`).
3. **Multi-Line Emoji Telemetry in Stremio Streams:**
   - Real-world addons format `title`/`description` as multi-line strings:
     ```text
     Dune.Part.Two.2024.2160p.UHD.BluRay.REMUX.DV.HDR10+.TrueHD.7.1.Atmos-GROUP
     👤 142  💾 64.8 GB  ⚙️ 1337x
     🇬🇧 English / 🇻🇳 Tieng Viet (VietSub)
     ```
   - Parsing out `cleanTitle` (line 1 release name), `extractedSeeders` (`👤 142`), `extractedIndexer` (`⚙️ 1337x` / `TorrentGalaxy` / `Nyaa`), video/HDR/codec badges (`4K`, `DV`, `HDR10+`, `REMUX`, `HEVC`, `AV1`, `Atmos`, `TrueHD`, `DTS-HD`), and Vietnamese audio/subtitle markers (`🇻🇳`, `VietDub`, `VietSub`, `Thuyết Minh`/`TM`, `Lồng Tiếng`/`LT`) replaces noisy multi-line emoji blocks with scannable single-line rows and structured pills.
4. **Two-Mode Source Presentation & Pinned Selection (`sources.tsx`):**
   - **`bestFirst` Comparator:** Always sorts `isCached` first, then highest `SourceQuality` rung, then largest verified file size.
   - **Quick-Play Tier Picker (`SimpleSources`) vs Full List (`SourceRow`):** Groups variants into `4K` / `1080p` / `720p` / `Other` tiers with a `⚡` indicator on tiers that have instant-cached streams, and **pins** the initial best selection (`useRef`) so a slower addon arriving 3 seconds later never swaps the target under the user's cursor as they click!
   - **Degraded Addon Transparency:** Renders a subtle `Unreachable: <addon names>` footer strip whenever individual addons time out or fail, never blocking results from healthy addons.

---

### 2.3 Pillar 3 — Multi-Debrid Provider Abstraction & StremThru Ecosystem

DebridUI natively integrates five Debrid providers behind an abstract `BaseClient` (`src/lib/debrid/{base,types,torbox,realdebrid,alldebrid,premiumize,debrid-link}.ts`) with per-account sliding-window `RateLimiter` queues and explicit capability flags:

| Provider | DebridUI `cacheCheckMode` | Link Lifecycle & Rate Limits | Notable Provider Capabilities & Quirks |
| :--- | :--- | :--- | :--- |
| **TorBox** (`api.torbox.app`) | **`native`** (`POST /torrents/checkcached`) | Persistent torrents + `/torrents/requestdl` CDN links; supports torrents, Usenet, and web hosters. | Maps numeric plans (`1: Essential`, `2: Pro`, `3: Standard`), tracks `airlocked` items exempt from inactivity cleanup, and exposes native torrent search (`TorBoxSearchResult`). |
| **Real-Debrid** (`api.real-debrid.com/rest/1.0`) | **`probe`** *(public `instantAvailability` removed late 2024)* | `250 req/min` sliding window; write calls (add magnet/torrent/link) **must be serialized** to avoid `429` bursts; `AUTH_ERROR_CODES = {8..15}`. | Dominant cached swarm size globally; `/unrestrict/link` unlocks both hoster links and completed torrent file links into multi-chunk CDN URLs. |
| **AllDebrid** (`api.alldebrid.com/v4.1`) | **`probe`** *(public instant endpoint removed late 2024)* | `supportsEphemeralLinks = true`, `refreshInterval = false`; `/magnet/status` supports incremental live-mode sync (`counter` + `fullsync`). | Instant link unrestricting without polluting cloud history unless explicitly saved. |
| **Premiumize** (`premiumize.me/api`) | **`native`** (`/cache/check`) | Fair-use points telemetry (`limit_used`, `space_used`, `premium_until`). | Native `/transfer/directdl` returns per-file stream URLs immediately for cached torrents without creating a transfer job. |
| **Debrid-Link** (`debrid-link.com/api/v2`) | **`probe`** | Unified seedbox + hoster downloader with folder-aware file nodes. | Clean REST v2 pagination and streaming transcode metadata. |

#### How StremThru Complements Multi-Debrid Clients
In the modern Stremio + Debrid ecosystem, **StremThru** (`MunifTanjim/stremthru`) acts as a self-hostable or community-hosted (e.g., ElfHosted / TorBox) middleware layer across four modules:
- **StremThru Torz:** Queries crowdsourced torrent/cache databases (including Debrid Media Manager / DMM hashlists) with the user's TorBox, Real-Debrid, AllDebrid, Premiumize, or Debrid-Link token—restoring **instant `[RD+]` / `[AD+]` / `[TB+]` cache badges** without triggering `probe`-mode magnet mutations on Real-Debrid/AllDebrid accounts!
- **StremThru Wrap:** Wraps pure-P2P Stremio torrent addons and injects Debrid cache resolution + unified sorting across multiple Debrid accounts simultaneously.
- **StremThru Store:** Exposes the user's private Debrid cloud storage (TorBox, Real-Debrid, AllDebrid, Premiumize, Debrid-Link, PikPak) as a browsable Stremio catalog and stream source.
- **StremThru Proxy:** Multiplexes HTTP byte-range streams from one server IP to prevent Debrid multi-IP account bans when household devices + NAS downloaders run concurrently.

---

### 2.4 Pillar 4 — Unified Cloud File Explorer, Link Unrestrictor & Pre-Add Cache Check

1. **Normalized Folder Tree (`src/lib/debrid/tree.ts`):**
   - Every Debrid API returns multi-file torrents differently (flat `/` paths in Real-Debrid/TorBox vs nested `{ n, e }` nodes in AllDebrid). DebridUI's pure `buildTree(files: FlatFile[]): DebridNode[]` normalizes flat relative paths into a discriminated union (`DebridFileNode | DebridFolderNode`), dropping empty pre-unrestricted IDs so one tree-view explorer (`file-explorer.tsx`) supports batch selection, search, sort, copy-links, and inline preview across all providers.
2. **Pre-Commit Cache Check Drawer (`cache-check-panel.tsx` & `use-cache-check.ts`):**
   - Users paste multiple magnet links or drop `.torrent` files (parsed locally into BTIH hashes so private `.torrent` payloads aren't uploaded just to check availability).
   - `useCacheCheck` runs as a **non-persisted mutation** (deliberately avoiding IndexedDB query-cache persistence so user infohashes aren't written to browser disk).
   - For **`native`** providers (TorBox, Premiumize), cache lookup runs automatically on paste and pre-selects cached items. For **`probe`** providers (Real-Debrid, AllDebrid), it explains why checking mutates the account (adds & removes a trackerless magnet) and waits for explicit user confirmation.
3. **Dedicated Hoster Link Unrestrictor (`src/features/links/components/add-links-form.tsx`):**
   - Multi-line monospace composer with floating Clipboard Paste / Clear buttons, live link counter (`Add N links`), and per-link status tracking.

---

### 2.5 Pillar 5 — Stremio Catalog Discovery & External Player Handoff

1. **Viewport-Lazy Addon Catalogs (`addon-catalogs.tsx`):**
   - Installed addons that declare `catalog` resources automatically populate a `"From Your Addons"` discovery section on the dashboard and `/discover/addon/[slug]`.
   - Uses a **single shared `IntersectionObserver`** (`rootMargin: "100% 0px"`) across all catalog rows so addons are only queried as the user scrolls near them, converting Stremio `CatalogMeta` items into standard `MediaCard` shelves (`catalogMetasToMediaItems`).
2. **Platform-Aware External Player Dispatch (`src/lib/media/player.ts`):**
   - Uses `navigator.userAgentData` Client Hints (with UA fallback so Android tablets in desktop mode still resolve as Android) to generate deep links for **VLC** (`vlc://` on desktop, `intent://...#Intent;package=org.videolan.vlc;S.title=...;end` on Android), **IINA**, **Infuse**, **MPV**, **PotPlayer**, **Kodi**, and **MX Player**.

---

## 3. Target Flasharr Architecture Integration

```mermaid
flowchart LR
    subgraph Sources["Discovery & Stream Sources"]
        SA["Stremio Addons\n(Torrentio, Comet, MediaFusion,\nStremThru Torz/Wrap, Jackettio)"]
        IDX["Torznab / Prowlarr /\nGeneral Trackers"]
        FS_SRC["Fshare Search"]
    end

    subgraph Providers["flasharr-providers (Hexagonal Ports)"]
        ST_P["stremio::StremioSource\n(Manifest v3 + Stream Meta +\nEncrypted install_url)"]
        TB_P["torbox::{TorBoxCache, TorBoxResolver}\n(Batch checkcached + LinkResolver)"]
        HH_P["http_host::HttpHostResolver\n(Direct HTTP + /unrestrict/link\nRD / AD / StremThru Bridge)"]
        FS_P["fshare::FshareResolver\n(VIP Direct Hosting)"]
    end

    subgraph Engine["flasharr-engine (Single-Binary Execution)"]
        SEG["Segmented HTTP Downloader\n(1..16 Workers + .segrecord)"]
        BT["Native BitTorrent\n(librqbit Session)"]
    end

    subgraph UI["Svelte 5 Cyber-Dark Elite UI"]
        ADDON_UI["StremioAddonsSettings.svelte\n(Manifest Preview, Sync,\nCapability Pills, /configure)"]
        SRCH_UI["Search & SmartSearchModal\n(debridStreamParser.ts:\n⚡ Instant Badges & Clean Titles)"]
        ACCT_UI["AccountsTab & DebridQuickResolveCard\n(Priority Telemetry + 1-Click Resolve)"]
    end

    SA --> ST_P
    ST_P --> SRCH_UI
    IDX --> SRCH_UI
    FS_SRC --> SRCH_UI
    ADDON_UI <--> ST_P
    ACCT_UI <--> TB_P
    ACCT_UI <--> HH_P
    ACCT_UI <--> FS_P

    SRCH_UI --> FS_P --> SEG
    SRCH_UI --> TB_P --> SEG
    SRCH_UI --> HH_P --> SEG
    SRCH_UI --> BT
```

### Why Flasharr's Hybrid Model Outperforms Browser-Only Clients
1. **Zero CORS Proxy Attack Surface:** DebridUI requires deploying a public or self-hosted Cloudflare Worker (`proxy.worker.js`) because browsers block cross-origin addon/Debrid calls. Flasharr executes all Stremio manifest/stream fetches and Debrid API calls inside `flasharr-providers` with `net_guard` DNS pinning, private-IP blocking, 1 MiB response caps, and 10s deadlines.
2. **Zero API-Key Leakage to Browser Clients:** Stremio Debrid addons embed user Debrid tokens directly inside the URL path (`https://torrentio.strem.fun/torbox=<SECRET_KEY>/manifest.json`). Flasharr encrypts `install_url` inside `secrets.install_url` (AES-256-GCM, ADR-0006), exposes only `transport_host` + boolean `has_custom_config` (`credential_present(&url)`), and launches `{origin}/configure` without ever echoing stored secret segments over `/api/*`.
3. **1..16-Worker Multi-Segment Acceleration for Every Debrid Link:** Once `TorBoxResolver` or `HttpHostResolver` (`/unrestrict/link`) resolves a `DirectLink` marked `reusable: true` (verified via `HEAD` / `Range: bytes=0-0`), `flasharr-engine` saturates gigabit NAS connections using dynamic split/steal-half segmented HTTP with crash-safe `.segrecord` resume sidecars.

---

## 4. Phased Adoption Matrix: P0 (v3.0.0 Now) vs P1 / P2 Roadmap

### 4.1 P0 — Active Adoption in Flasharr v3.0.0

| P0 Slice | Flasharr Modules | Adopted DebridUI Capability |
| :--- | :--- | :--- |
| **P0.1 Rich Stremio Manifest Preview, Persistence & Legacy Sync** | `backend/crates/providers/src/stremio/{manifest,settings,descriptor,streams,source}.rs`, `backend/crates/server/src/http/{dto,routes}/plugins.rs` | Full Stremio v3 manifest extraction (`id`, `name`, `version`, `description`, `logo`, `background`, string+object `resources`, `types`, merged `idPrefixes`, `catalog_count`, `behaviorHints.{configurable, configurationRequired}`); `POST /api/plugins/stremio/manifest` SSRF-guarded preview accepting `stremio://` & `https://`; `POST /api/plugin-instances/:id/stremio-sync` to backfill live metadata onto legacy origin-named addons without exposing secret URL paths. |
| **P0.2 DebridUI-Inspired Stremio Addons Control Surface** | `frontend/src/lib/components/settings/{StremioAddonsSettings.svelte,stremioAddonHelpers.ts}` | Client+server `stremio://` normalization, rich pre-install manifest preview modal with `configurationRequired` advisory, curated presets (`Torrentio`, `Comet`, `MediaFusion`, `StremThru`, `Jackettio`), auto-sync of legacy metadata-less instances on mount (one-shot, zero polling), capability pills (`Resources`, `Media Types`, `ID Prefixes`, `Debrid Configured` vs `Configure Debrid ↗`), latency health test, and safe `{origin}/configure` launcher. |
| **P0.3 Stremio & Debrid Stream Parser & Instant Badges** | `frontend/src/lib/components/debrid/debridStreamParser.ts`, `SearchResultRow.svelte`, `SmartSearchResults.svelte`, `SmartSearchSourceTabs.svelte`, `resultUtils.ts` | Pure `parseDebridStreamMeta(rawTitle, sourceHint)` extracting `cleanTitle` (stripped of multi-line emoji noise), `debridProvider` (`TorBox`, `Real-Debrid`, `AllDebrid`, `Premiumize`, `Debrid-Link`, `EasyDebrid`, `Offcloud`), `debridCacheState` (`instant` vs `download` vs `unknown`), `extractedIndexer`, `extractedSeeders`, and structured quality/HDR/audio/Vietnamese tags (`4K`, `DV`, `HDR10+`, `REMUX`, `Atmos`, `VietDub`, `VietSub`), surfaced as crisp `⚡ {Provider} Instant` / `☁️ {Provider} Cloud` badges in `/search` and `SmartSearchModal`. |
| **P0.4 Debrid Control Hub & Quick-Resolve Launcher** | `frontend/src/lib/components/settings/tabs/AccountsTab.svelte`, `DebridQuickResolveCard.svelte`, `TorboxDetailModal.svelte`, `TorboxAddDownloadModal.svelte` | Clear Debrid account telemetry (plan tier, expiry, latency, role in `Fshare VIP -> Debrid Instant Cache -> Direct HTTP -> BitTorrent`), multi-debrid ecosystem guidance (native TorBox + Real-Debrid/AllDebrid/Premiumize/StremThru via Stremio addons & `http_host` unrestrict bridges), `DebridQuickResolveCard` 1-click launcher for `Add Download` / Stremio Addons / Direct HTTP Unrestrict, and clean parsed quality/cache tags in TorBox modals. |

---

### 4.2 P1 — High-ROI Architectural Extensions (v3.1–v3.2)

#### P1.1 Direct URL Stream Resolution in `StremioSource` (Debrid-Proxied Addon Streams)
- **Why:** Currently `providers::stremio::streams::parse_streams` filters exclusively for `infoHash` (`valid_btih`) and drops URL-only streams (`{"url": "https://..."}`). However, when Torrentio, Comet, MediaFusion, or **StremThru** are configured with a Debrid API key, many streams omit `infoHash` (or provide both `url` and `behaviorHints.bingeGroup: "torbox|<hash>"`) and return a pre-authenticated HTTPS resolve URL.
- **Flasharr Design:**
  1. Extend `streams.rs` `extract_hash` to fall back to a 40-hex BTIH in `behaviorHints.bingeGroup` when `infoHash` is absent (matching DebridUI `parser.ts:467-484`), immediately recovering `Locator::Torrent` compatibility for TorBox/Comet streams.
  2. For pure HTTPS `stream.url` candidates without an infohash, emit `Locator::HostedFile { url: SensitiveUrl }` wrapped in an **opaque server-side `stream_ref` UUID** (mirroring `prowlarr-ref://<uuid>` in `specs/torrent-debrid.md` P8, 30-min TTL) so addon-embedded Debrid tokens in `stream.url` never leak to the browser, while `HttpHostResolver` + `flasharr-engine` download the stream across 1..16 HTTP segments!

#### P1.2 First-Class `stremthru`, `real_debrid`, and `alldebrid` Provider Plugins (`flasharr-providers`)
- **Why:** Today `http_host` already supports Real-Debrid/AllDebrid `/unrestrict/link` for direct hoster URLs, while `torbox` handles `CacheChecker + LinkResolver` for `Locator::Torrent`. Adding dedicated `PluginDescriptor` implementations closes the magnet-to-HTTP loop for non-TorBox Debrid users:
  - **`stremthru` Plugin (`CacheChecker` + `LinkResolver`):** Connects to a self-hosted or ElfHosted StremThru instance (`/v0/store/...`) with `{ store_name, store_token }`. Provides **`native`-style batch cache checking** (backed by StremThru's crowdsourced DMM/magnet cache DB—zero `probe` account mutation on Real-Debrid/AllDebrid!) and instant magnet -> direct CDN link resolution across Real-Debrid, AllDebrid, TorBox, Premiumize, and Debrid-Link through one adapter.
  - **`real_debrid` Plugin (`LinkResolver`):** Implements serialized magnet upload (`POST /rest/1.0/torrents/addMagnet` -> `selectFiles` -> `/unrestrict/link`) behind a per-account `tokio::sync::Mutex` + `250 req/min` token bucket (matching DebridUI `realdebrid.ts:763`) and handles both `Locator::Torrent` and `Locator::HostedFile` without registering `CacheChecker` (respecting RD's removal of `instantAvailability`).
  - **`alldebrid` Plugin (`LinkResolver`):** Implements v4.1 `/magnet/upload` + `/link/unlock` with `supports_ephemeral_links` cleanup semantics.

#### P1.3 Pre-Grab Batch Cache-Check Drawer in `AddDownloadModal`
- **Why:** DebridUI's `CacheCheckPanel` prevents users from blindly queueing dead/uncached magnets.
- **Flasharr Design:** Add `POST /api/debrid/cache-check` (`{ hashes: Vec<String> }`, capped at 100 normalized 40-hex hashes) fanning out across all enabled `PortKind::CacheChecker` instances (TorBox, StremThru, Premiumize). In Flasharr's `AddDownloadModal.svelte`, parse pasted magnets and dropped `.torrent` files client-side into BTIH hashes, display `⚡ Instant on TorBox` vs `BitTorrent Fallback` badges per item, and default-select instant-cached items for 1-click batch queueing.

#### P1.4 Quality- & Cache-Aware Season-Pack Ranking + Multi-File Debrid Acquisitions
- **Why:** Resolves `specs/stremio.md` rule 66 (where season-pack candidates had `cached = false` and `quality_score = 0`) and `specs/torrent-debrid.md` T17 (single-file TorBox grab restriction).
- **Flasharr Design:** Feed parsed quality rungs + `CacheChecker` hits into `stremio/season.rs` pack scoring (`bestFirst`: cached pack > quality score > episode coverage > pack consistency), and allow `TorBoxResolver::links_for` to emit multiple episode `DirectLink` items into an acquisition batch (`ADR-0017`).

---

### 4.3 P2 — Strategic Ecosystem Expansion (v3.3+)

#### P2.1 Read-Only Stremio Catalog Discovery Shelves (`/discover` & Dashboard)
- **Inspired by:** DebridUI `AddonCatalogs` (`src/app/(auth)/(app)/dashboard/_components/addon-catalogs.tsx`).
- **Flasharr Design:** When an installed Stremio addon declares `catalog` resources (`catalog_count > 0`), expose `GET /api/discovery/stremio-catalogs` and `GET /api/discovery/stremio-catalogs/:instance_id/:kind/:catalog_id` (server-side SSRF-guarded fetch, 15-min in-memory TTL cache). Render lazy-loaded shelves on `/discover` using a Svelte 5 `use:inViewport` `IntersectionObserver` action (zero polling), linking items directly into Flasharr's Media Detail & `SmartSearchModal` acquisition flow alongside `outside_lists` (`ADR-0020`).

#### P2.2 Unified Debrid Cloud Vault Explorer & 1-Click Library Import
- **Inspired by:** DebridUI `buildTree` (`src/lib/debrid/tree.ts`) and `/files` explorer.
- **Flasharr Design:** Introduce a read/manage **Debrid Cloud** sub-view under `/downloads` (or `/cloud`) backed by an optional `PortKind::CloudExplorer` trait (`list_items`, `delete_item`, `resolve_node_link`), normalizing flat TorBox/Real-Debrid/StremThru file paths into a collapsible folder tree (`DebridNode`) with TorBox `airlocked` badges and a **1-Click "Import to NAS Library"** button that pulls an already-downloaded cloud file through `flasharr-engine` straight into the embedded *arr movie/series folder.

#### P2.3 Instant Preview / External Media Player Handoff (`vlc://`, `iina://`, `infuse://`, `mpv://`)
- **Inspired by:** DebridUI `src/lib/media/player.ts` and `SimpleSources` pinned quality picker.
- **Flasharr Design:** On cached Debrid rows in `SmartSearchModal` and `TorboxDetailModal`, offer a secondary **"Preview in Player ↗"** action (`POST /api/debrid/preview-link` returning an ephemeral unrestricted CDN URL to an authenticated session) with Client-Hints OS detection (`vlc://`, Android `intent://`, `iina://`, `infuse://`, `mpv://`) so users can spot-check audio/Vietnamese subtitle tracks (`VietDub`/`VietSub`) in 2 seconds before committing 60 GB of NAS disk space.

---

## 5. Security, Performance & Design Invariants Checklist

Every P0, P1, and P2 adoption slice from DebridUI must uphold Flasharr's non-negotiable engineering guardrails:

1. **Encrypted Addon & Debrid Secrets (`ADR-0006`):** Never return raw `install_url` strings, Debrid API keys, or unredacted addon stream URLs containing path tokens to the frontend. Always sanitize to `origin`/`transport_host` + boolean `has_custom_config`, or wrap ephemeral download URLs in server-side opaque references.
2. **Unified SSRF Guard (`providers::common::net_guard`):** All server-side manifest previews, stream queries, catalog fetches, and `/unrestrict/link` calls must resolve DNS first, reject private/loopback/link-local/CGNAT addresses (unless explicitly scoped by `SsrfPolicy::AllowOrigin`), pin `reqwest` to verified socket addresses, enforce response byte caps, and refuse HTML bodies when probing binary media links.
3. **Zero Polling & Single Multiplexed WebSocket (`ADR-0003`):** Do not copy DebridUI's `refreshInterval = 5000` TanStack Query polling. All acquisition state transitions, health updates, and settings changes flow exclusively over `/api/ws`, and one-shot manifest syncs run strictly on user action or initial legacy-instance hydration.
4. **Cyber-Dark Elite Token Discipline:** All Svelte 5 surfaces (`StremioAddonsSettings.svelte`, `SearchResultRow.svelte`, `SmartSearchModal`, `AccountsTab.svelte`, `DebridQuickResolveCard.svelte`) must use `--cui-*` CSS variables with `color-mix(in srgb, var(--cui-*) N%, transparent)` (never hex-alpha concatenation) and responsive `min-width: 0` / `overflow-wrap: anywhere` layouts from `360px` mobile to `1920px` desktop.
