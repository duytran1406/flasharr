# User-Centric HolyArrs & Arr Suite Adoption Blueprint (`Flasharr v3`)

> **Status:** Authoritative UX & Product Specification for Parallel Implementation  
> **Scope:** `/settings` (Track A), `/arr/*` Library Ops & Media Rules (Track B), Smart Search Release Verdicts & Media Detail Controls (Track C)  
> **Visual & Copy Contract:** [`DESIGN.md`](../DESIGN.md) · [`docs/DESIGN_LANGUAGE.md`](./DESIGN_LANGUAGE.md) · Plain-English Dual-Clarity Vocabulary (Everyday Self-Hoster + Sonarr/Radarr Veteran)  
> **Backend Constraint:** 100% end-to-end against **existing** `flasharr-server` routes and `ts-rs` DTOs in `frontend/src/lib/api/generated/` — zero backend schema or endpoint changes required.

---

## 1. Executive Diagnosis: Why Raw Feature Adoption Felt Hard to Use

Flasharr v3's backend already implements an elite embedded automation stack (21-rung quality & custom-format scorer, 1-click TRaSH Guides sync, TMDB/Trakt/MDBList watchlist sync, native HTTP Range + `librqbit` BitTorrent seeding lifecycle, outbound Discord/Telegram/ntfy/Webhook push alerts, actionable System Doctor, and explainable release verdicts). However, the initial UI adoption mirrored **database tables and wire DTOs** rather than **a human user's mental model**:

1. **Split-Brain Settings Architecture (`/settings` vs `/arr/settings`):**
   - Users face **two competing places** to configure Movie & TV root folders: `/settings?tab=download` (`MOVIES LIBRARY ROOT` / `TV SERIES LIBRARY ROOT` via `/api/settings/library`) vs `/arr/settings` (`ROOT FOLDERS` via `/api/arr/config/root-folders`), with no explanation of how download placement defaults relate to embedded library roots.
   - Users looking for **Quality Profiles, TRaSH Guides, Watchlists, or Push Notifications** cannot tell whether to look in `/settings` or `/arr/settings`.
   - `GeneralTab.svelte` (`1,810` lines / `52 KB`) stacks System Doctor, M10 CIDR Reverse-Proxy SSO diagnostics, Metadata API keys, Storage meters, and Runtime telemetry into one dense scroll wall, while burying **Push Notifications** at the bottom of `?tab=integrations` and splitting release discovery across two overlapping tabs (`Sources` vs `Indexers`) without orienting guidance.
2. **Disconnected & Unguided Media Rules (`/arr/settings`):**
   - Quality profile editing and TRaSH Guides syncing sit in **two separate cards with independent profile selectors**: editing a profile in `QualityProfileEditor` does not live-sync with `TrashGuidesSyncPanel`, `min_custom_score` / `cutoff_custom_score` thresholds are hidden, and power users have no clean `"Advanced Rule JSON"` disclosure.
   - `OutsideListsPanel.svelte` silently hardcodes `root_folder_id` (`rootFolders[0]`), `quality_profile_id` (`profiles[0]`), and `sync_interval_hours` (`6h`) with **no dropdowns**, no Edit or Pause/Enable controls (`PUT /api/arr/lists/:id` exists in `$lib/api/p0` as `updateOutsideList`!), and no human-readable last-sync relative timestamp.
   - `DelayProfileEditor.svelte` asks for raw `delay_seconds` and defaults to `'usenet'` instead of explaining protocol hold windows in human minutes (`Fshare VIP / Instant Debrid` vs `BitTorrent`).
3. **Developer-Centric Library Ops Tables (`/arr/wanted`, `/arr/queue`, `/arr/history`, `/arr/blocklist`, `/arr/tasks`):**
   - Row components (`WantedRow`, `QueueRow`, `HistoryRow`, `BlocklistRow`, `TaskRow`) are `47–213`-line stubs (or bypassed by inline tables) that expose raw wire tokens (`"radarr"`, `"sonarr"`, `download_folder_imported`, `7200s` ETA), omit plain-English explanations (e.g., what `"Mark Failed"` actually does in Sonarr/Radarr: *blocklists the bad release and searches for a replacement*), and lack a shared in-page **Library Ops Sub-Navigation & Pipeline Strip**.
4. **Opaque Search Verdicts & Passive Media Detail Controls (`smart-search/**` & `media/**`):**
   - `SmartSearchReleaseRow.svelte` renders terse `ELIGIBLE · 245 PTS` / `REJECTED` pills and raw `source_tier.replace(/_/g, ' ')` strings (`FSHARE VIP`, `NATIVE TORRENT`) without distinguishing **Recommended** vs **Quality Upgrade** vs **Eligible** vs **Rejected**, without an interactive score breakdown popover/drawer, and without clear manual force-grab override cues on rejected rows.
   - `TVActionPanel.svelte` and `TVEpisodeList.svelte` display passive static text (`Monitored: Yes/No`), tiny textless `12px` check/cancel icons (violating WCAG state-not-by-color/icon-alone), and `36px` icon buttons with **no Season Search button**, **no interactive Monitored toggle**, and **no Quality Profile switcher** — even though `PATCH /api/library/series/:id`, `PUT /api/library/series/:id/monitor`, and `POST /api/library/series/:id/search` already exist!

---

## 2. The "Dual-Clarity" Vocabulary Principle (Bridging HolyArrs + Arr Suite)

- **Original Arr Suite (`Sonarr v4`, `Radarr v5`, `Prowlarr`, `Bazarr`, `Overseerr`)** uses domain jargon (`Cutoff Unmet`, `Custom Formats`, `Root Folder`, `Delay Profile`, `Import Lists`, `Monitored`, `Blocklist`) that power users know by muscle memory, but newcomers find cryptic.
- **HolyArrs (`v1.4.4`)** went to the opposite extreme (`check-words.mjs`), banning `Monitored`, `Wanted`, `Cutoff`, `Quality Profile`, `Root Folder`, and `Blocklist` in favor of coined phrases (`Keep up to date`, `Good enough at`, `Quality Rules`, `Outside lists`, `Turned down`) — which makes veterans hunt for familiar features.

**Flasharr's User-Centric Synthesis — Dual-Clarity Naming:**  
Pair **plain, action-oriented human language** in headings, controls, and helper copy with the **recognized Arr Suite term** in badges or subtitles so **both** first-time self-hosters and migrating Sonarr/Radarr veterans understand every screen in 3 seconds:

| Raw Wire / Jargon | HolyArrs Term | Flasharr User-Centric Label & Plain-English Copy |
| --- | --- | --- |
| `radarr` / `sonarr` | Movies / Shows | **`Movies`** / **`TV Series`** (never render raw `"radarr"` or `"sonarr"` in table badges!) |
| `Monitored: true/false` | Keep up to date | **`Auto-Grab (Monitored)`** — *"Automatically download missing releases and quality upgrades as they come out."* |
| `Cutoff` / `cutoff_quality` | Good enough at | **`Upgrade Until (Cutoff)`** — *"Flasharr keeps upgrading existing files until they reach this quality target, then stops."* |
| `Wanted: Cutoff Unmet` | Find a better copy | **`Quality Upgrades` (`Cutoff Unmet`)** — *"Watchable on disk today, watching for a higher-scored edition."* |
| `Wanted: Missing` | Missing | **`Missing from Disk`** — *"Monitored movies and aired episodes that have no file on disk yet."* |
| `Quality Profile` + `rules_json` | Quality Rules & Traits | **`Quality Profiles & Format Scoring`** — *"Allowed resolutions, Upgrade-Until target, language/HDR point boosts, and TRaSH rules."* |
| `TRaSH Sync` | TRaSH Guides scores | **`1-Click TRaSH Guides Rule Packs`** — *"Import battle-tested community scoring rules to boost top streaming/Blu-ray releases and block CAMs, ads, or fake 4K."* |
| `Outside Lists` | Outside lists | **`Watchlist Auto-Sync (Import Lists)`** — *"Automatically add movies or shows from your TMDB, Trakt, or MDBList watchlists on a schedule."* |
| `Root Folders` | Library folders | **`Library Folders (Root Folders)`** — *"Where finished Movies and TV Series live permanently on disk for Jellyfin, Emby, or Plex."* |
| `Delay Profiles` (`delay_seconds`) | Wait for a better release | **`Release Hold & Protocol Priority (Delay Rules)`** — *"Wait N minutes on torrents so instant Fshare VIP or Debrid releases have a chance to appear first."* |
| `Blocklist` | Turned down | **`Blocked Releases (Blocklist)`** — *"Bad or failed releases Flasharr will skip in future automatic searches. Unblock any item to allow it again."* |
| `Mark Failed` (History) | Add to Turned down & search again | **`Block & Search Again`** (`Mark Failed`) — *"Marks this import as bad, adds the release to your Blocklist, and searches for another copy."* |
| `seed_ratio_limit` / `seed_time_minutes` | Seeding goals | **`Post-Import Seeding Goals & Staging Cleanup`** — *"Keep torrents seeding in the background after library import until ratio or time is met, then auto-delete the temporary staging copy."* |
| `st_dev` Hardlink check | Hardlink check | **`Instant Hardlinks & Volume Layout`** — *"Checks whether Downloads and Library Folders share one Docker mount so imports take 0s and use zero extra disk space."* |
| `sqlite-wal-fs` (`statfs`) | Config folder check | **`Database Storage Safety`** — *"Verifies Flasharr's SQLite database sits on local SSD/disk rather than NFS/SMB network shares that can corrupt locks."* |

---

## 3. Feature-by-Feature Mental Model & End-to-End API Mapping

Every UI workflow below maps directly onto **live backend endpoints** in `backend/crates/server/src/http/routes/`:

### 3.1 Quality Profiles, Custom Formats & 1-Click TRaSH Guides (`Track B`)
- **Arr / HolyArrs Mental Model:** In Radarr/Sonarr, users had to edit Quality Profiles in one page, create Custom Format regex JSONs in another, and run external `Recyclarr` CLI to sync TRaSH Guides. HolyArrs unified this into one screen: *1) Pick starter preset -> 2) Toggle allowed resolutions & "Upgrade Until" target -> 3) Adjust human trait sliders/boosts (`VietDub`, `VietSub`, `Dolby Vision`, `HDR10+`, `Atmos`, `AV1/HEVC`) -> 4) Click 1-click TRaSH pack to merge community rules -> 5) Inspect raw rules only if desired.*
- **Flasharr End-to-End API Contract:**
  - List/Save/Delete base profile & allowed rungs:
    - `GET /api/arr/config/quality-profiles?library=radarr|sonarr` -> `QualityProfileDto[]` (`{ id, name, items }`)
    - `POST /api/arr/config/quality-profiles?library=radarr|sonarr` -> `QualityProfileDto` (`id: 0` creates; `id > 0` updates)
    - `DELETE /api/arr/config/quality-profiles/:id?library=radarr|sonarr`
  - Read/Write structured scoring rules (`cutoff_quality`, `upgrade_allowed`, `min_custom_score`, `cutoff_custom_score`, 8 format weights, `custom_formats` array):
    - `GET /api/arr/config/quality-profiles/:id/rules` (`fetchProfileScoringRules(id)` in `$lib/api/p0`) -> `ProfileScoringRulesDto`
    - `PUT /api/arr/config/quality-profiles/:id/rules` (`saveProfileScoringRules(id, dto)` in `$lib/api/p0`) -> `ProfileScoringRulesDto`
  - 1-Click TRaSH Guides Packs & Remote Custom Format URL Import:
    - `GET /api/arr/config/trash-guides/presets` (`fetchTrashPresets()` in `$lib/api/p0`) -> `TrashGuidePackDto[]` (`hd-bluray-web`, `uhd-bluray-web`, `anime-bd-dual-audio`, `unwanted-lq-guard`)
    - `POST /api/arr/config/quality-profiles/:id/trash-sync` (`syncTrashPreset(id, { pack_id, remote_url, score_override })` in `$lib/api/p0`) -> `TrashSyncResponseDto`
- **Critical UX Improvement:** Selecting a profile in `ProfileEditor.svelte` MUST drive `TrashGuidesSyncPanel.svelte` (shared `selectedProfileId` or integrated workflow) so applying a TRaSH pack immediately refreshes the active profile's format rule pills without selecting the profile twice in two separate dropdowns! Provide **4 human-centric 1-click starter templates** (`Vietnamese VIP Preferred`, `Ultra-HD 4K HDR`, `1080p High Quality WEB/Blu-ray`, `Compact Space-Saver x265/AV1`) and tuck raw `ProfileScoringRulesDto` JSON inspection/copy behind a collapsed `<details>` labeled **`Advanced Scoring JSON`**.

### 3.2 Media Management, Library Folders, Disk Adoption & Delay Rules (`Track A` + `Track B`)
- **Arr / HolyArrs Mental Model:** Users distinguish **where active downloads stage temporarily** (`/downloads` in Download Config) from **where finished Movies & TV Shows live permanently** (`/media/movies`, `/media/tv` in Library Folders), plus **how files move between them** (`Hardlink` so torrents keep seeding with zero duplicate disk usage).
- **Resolving the `/settings` vs `/arr/settings` Root Folder Confusion:**
  - In **Track A (`DownloadTab.svelte`)**: Rename `"FOLDERS & LIBRARY PLACEMENT"` to **`Download Staging & File Placement Strategy`**. Put **Download Staging Folder** (`/downloads`) and **Placement Strategy** (`Hardlink (Recommended — Zero Extra Space & Seeding-Safe)`, `Move`, `Copy`, `Symlink`) front and center, and frame `Default Movies Placement Path` & `Default TV Placement Path` clearly as default fallback placement folders, paired with an explicit callout link to **`Library Ops -> Profiles, Lists & Folders (/arr/settings)`** for managing multiple Movie/TV Library Folders and scanning existing files on disk.
  - In **Track B (`RootFolderEditor.svelte` + `/arr/settings`)**: Present **`Library Folders & Existing-Disk Adoption`** with visual free/used disk capacity bars (`/api/arr/disk-space`), low-space warnings (`< 10 GiB`), 1-click **`Scan Folder for Existing Media`** (`POST /api/library/scan`), and plain-English container path hints (`Use the path inside the container, e.g. /data/media/movies`).
  - In **Track B (`DelayProfileEditor.svelte`)**: Replace raw `delay_seconds` and `'usenet'` defaults with **minutes presets** (`0 min · Grab Immediately`, `15 min`, `30 min`, `60 min`, `2 hours`, or custom minutes converted to `delay_seconds`) and protocol priority (`Fshare VIP & Instant Debrid First` `debrid_direct`, `Direct HTTP` `direct_http`, `BitTorrent` `torrent`) with plain copy: *"Hold torrent fallbacks for N minutes so instant Fshare VIP or cached Debrid releases can win first. Instant VIP/Debrid matches grab immediately without waiting."*

### 3.3 Watchlist Auto-Sync (`TMDB`, `Trakt`, `MDBList`) & Calendar `.ics` (`Track B` + `Track A`)
- **Arr / HolyArrs Mental Model:** A user adds a movie to Trakt/IMDb/TMDB on their phone during lunch; Flasharr syncs the watchlist every N hours, puts new titles into the chosen Library Folder with the chosen Quality Profile, and starts searching automatically. Meanwhile, subscribing to the `.ics` Calendar URL shows upcoming episode airings and movie releases in Apple/Google Calendar.
- **Flasharr End-to-End API Contract:**
  - `GET /api/arr/lists` (`fetchOutsideLists()`), `POST /api/arr/lists` (`createOutsideList()`), `PUT /api/arr/lists/:id` (`updateOutsideList()`), `DELETE /api/arr/lists/:id` (`deleteOutsideList()`), `POST /api/arr/lists/:id/sync` (`syncOutsideListNow()`).
  - `GET /api/discovery/calendar/feed-token` (`fetchCalendarFeedToken()` in `$lib/api/p0`) -> `{ token, ics_path }` (full URL: `${window.location.origin}${res.ics_path}`).
- **Critical UX Fixes in `OutsideListsPanel.svelte`:**
  1. Show explicit **`Save to Library Folder`** (`root_folder_id` `<select>` populated from `rootFolders`) and **`Quality Profile`** (`quality_profile_id` `<select>` populated from `profiles`) selectors, plus **`Sync Every`** (`sync_interval_hours`: `6h`, `12h`, `24h`, `72h`, `Weekly (168h)`), **`Monitor Scope`** (`all` = *"Monitor all episodes/releases"*, `none` = *"Add unmonitored"*), and **`Search immediately when added`** (`search_on_add`).
  2. Provide provider-specific clickable format examples & key guidance:
     - **TMDB List (`tmdb_list`):** *"Public TMDB list ID or URL — e.g. `8291401` or `https://www.themoviedb.org/list/8291401` (uses your configured TMDB key)."*
     - **Trakt List (`trakt_list`):** *"Trakt watchlist or custom list — e.g. `username/watchlist` or `username/lists/sci-fi`. Requires a Trakt App Client ID (stored encrypted)."*
     - **MDBList (`mdblist`):** *"Public MDBList slug or URL — e.g. `username/top-movies` or `https://mdblist.com/lists/user/list`. Optional API key for private lists."*
  3. On each saved watchlist card, show: **Enabled / Paused toggle** (via `updateOutsideList`), **Edit** inline drawer/form, **Target Folder + Profile chips**, **Relative Last Sync** (*"Synced 14m ago · +3 added"* or *"Not synced yet"*), plain-English error banner if `last_error` is present, and 1-click **`Sync Now`**.
  4. Surface a **`Calendar iCal Feed (.ics)`** subscription card in **Track A (`IntegrationsTab.svelte`)** using `fetchCalendarFeedToken()` so users looking for Sonarr/Radarr's iCal feed in Settings find a 1-click **"Copy Calendar `.ics` Link"** button alongside a link to `/calendar`!

### 3.4 Accounts, Sources, Indexers & BitTorrent Seeding Lifecycle (`Track A`)
- **Arr / HolyArrs Mental Model:**
  - **Accounts (`?tab=accounts`):** High-speed VIP/Debrid credentials (`Fshare VIP`, `TorBox Debrid`) that power Tier-1 (`+45 pts`) and Tier-2 (`+30 pts`) instant downloads.
  - **Sources vs Indexers (`?tab=sources` vs `?tab=indexers`):** Users get confused unless each tab states its role clearly at the top and cross-links its sibling:
    - **`Sources`** = *Catalogs, Stremio Addons & Indexer Bridges* (`6,178+`-folder Fshare FTS5 Catalog, Stremio Addons like Torrentio/MediaFusion, and Prowlarr multi-indexer sync).
    - **`Indexers`** = *Direct Torrent Trackers & Feeds* (1-click built-in public trackers `1337x`, `Nyaa`, `YTS`, `EZTV`, `SubsPlease`, custom `Torznab / Newznab / RSS` feeds for private trackers, and `Direct HTTP` hosts).
  - **BitTorrent Seeding Lifecycle (`?tab=download`, `DownloadTab.svelte`):** Private tracker users need hit-and-run protection (`Seed Ratio` e.g. `1.0x–2.0x` or `Seed Time` e.g. `48h / 2880m`), while public tracker users often want `0.0x / Stop on Import` or `1.0x`. Both want **`Auto-delete staging copy when seeding finishes`** (`cleanup_staging_on_seed_stop: true`) explained reassuringly: *"Deletes only the temporary download copy in `/downloads` after seeding ends. Your imported movie/episode in `/media` stays untouched."* Add 1-click seeding quick-presets (`Stop After Import (0x)` for pure public/DDL users, `1.0x Community Standard`, `Private Tracker Safe (1.5x or 48h)`).

### 3.5 Outbound Push Notifications & Actionable System Doctor (`Track A`)
- **Outbound Push Alerts (`Discord`, `Telegram`, `ntfy`, `Webhook`):**
  - Endpoints: `GET /api/plugins`, `GET /api/plugin-instances`, `POST /api/plugin-instances`, `PUT /api/plugin-instances/:id`, `DELETE /api/plugin-instances/:id`, and `POST /api/alerts/:id/test` (`sendAlertTest(id)` in `$lib/api/p0`).
  - Each alert instance stores boolean settings in `instance.settings`: `on_grab`, `on_import`, `on_upgrade`, `on_failure`, `on_provider_degraded`.
  - **UX Upgrade:** In `AlertChannelsPanel.svelte`, display **visible event trigger pills** on every configured alert row (`On Grab`, `On Import`, `On Upgrade`, `On Failure`, `Health Alert` — or a warning badge `"No events selected"` if all 5 booleans are false!), show live health status from `statuses[inst.id]`, promote `AlertChannelsPanel` to the **top** of `IntegrationsTab.svelte` (`mode="integrations"`), and add a **Notifications & Integrations Quick-Status Card** inside `GeneralTab.svelte` so users never miss push alerts!
- **Actionable System Doctor (`GET /api/system/doctor` -> `SystemDoctorPanel.svelte`):**
  - Translate technical check IDs (`sqlite-wal-fs`, `hardlink-topology`, `root-downloads`, `root-movies`, `root-series`, `bt-staging-hygiene`, `providers-metadata`, `providers-acquisition`, `providers-health`) into **Impact-First Human Cards**:
    - Show **What was checked**, **Why it matters** (e.g., for `hardlink-topology`: *"Why it matters: Separate Docker volumes force slow full-disk copies and use 2× disk space while seeding"*), **Recommended Fix** with 1-click `Copy Fix`, and **direct action links** (e.g. `Open Download Config`, `Open Library Folders`, `Open Accounts`) where applicable!
  - **DESIGN.md Guardrail Fix:** Remove `border-left: 3px solid var(--c)` in `SystemDoctorPanel.svelte` (`DESIGN.md` explicitly forbids one-sided left borders as severity markers!). Instead, tint the card surface and full `1px` border using `color-mix(in srgb, var(--status-color) 10%, var(--cui-surface-2))` and `1px solid color-mix(in srgb, var(--status-color) 38%, var(--cui-glass-border))`.

### 3.6 Library Operations (`/arr/*` — 6 Unified Operational Views, `Track B`)
- **Arr / HolyArrs Mental Model:** Users visit Library Ops to answer 6 operational questions in one connected workflow:
  1. **`Missing & Upgrades` (`/arr/wanted`):** *What is Flasharr still hunting for?* (`Missing from Disk` vs `Quality Upgrades / Cutoff Unmet`, with 1-click `Choose Release` Smart Search & `Auto-Search All`).
  2. **`Active Queue` (`/arr/queue`):** *What is downloading, holding for a delay window, or importing right now?* (Live `/api/ws` progress, human ETA `12m 30s`, `Grab Now (Skip Hold)` for held items, `Remove`, `Sweep Finished/Stale`).
  3. **`Import History` (`/arr/history`):** *What did Flasharr grab, import, upgrade, or fail recently?* (Human event badges: `Grabbed`, `Imported`, `Upgraded`, `Import Failed` — never snake_case — plus `Block & Search Again` with clear tooltip/confirmation).
  4. **`Blocked Releases` (`/arr/blocklist`):** *Which releases were skipped/blocked after a failure, and how do I allow one again?* (`Unblock` single row, bulk `Unblock Selected`, two-step confirm on `Clear All Blocklist`).
  5. **`Scheduled Tasks` (`/arr/tasks`):** *When did background jobs last run, when is the next run, and can I trigger one right now?* (Human job cards/rows with relative `"Ran 4m ago"` + exact timestamp hover/subline + `"Next in 11m"` + `Run Now`).
  6. **`Profiles, Lists & Folders` (`/arr/settings`):** *What rules decide where files go, which quality wins, and which external watchlists sync in?*

### 3.7 Explainable Release Verdicts & Media Detail Controls (`Track C`)
- **Explainable Release Verdicts (`SmartSearchReleaseRow.svelte` + `resultUtils.ts`):**
  - Input DTO: `ReleaseVerdictDto` (`{ accepted: boolean, total_score: number, quality_rung: string | null, source_tier: string, matched_traits: TraitScoreDto[], rejection_reasons: string[] }`).
  - **User-Centric Presentation:**
    1. **Clear Verdict Status Badge** (never just raw `ELIGIBLE`):
       - Rank `#1` accepted row (or highest-scoring accepted row): **`★ Recommended · {score} pts`** (`--cui-secondary` mint tint).
       - Accepted row with upgrade/positive custom formats: **`Eligible · {score} pts`** (`--cui-primary` cyan tint).
       - Rejected row (`!verdict.accepted`): **`Not Recommended`** / **`Blocked by Profile`** (`--cui-danger` tint) paired with the primary plain-English reason right on the pill strip (e.g., *"Quality CAM not allowed"*, *"Blocklisted release"*, *"Cutoff already met (BluRay-1080p)"*).
    2. **Delivery Speed & Source Tier Badge** (immediately answers *"Will this download at full speed right now?"*):
       - `fshare_vip` -> **`⚡ Fshare VIP Direct`** (`--cui-gold`)
       - `cached_debrid` -> **`⚡ Instant Debrid Cache`** (`--cui-secondary`)
       - `direct_http` -> **`Direct HTTP`** (`--cui-primary`)
       - `native_torrent` -> **`BitTorrent · {N} seeders`** (or `BitTorrent P2P` when seeders unknown; flag `< 3` seeders as `Low Seeders`).
    3. **Interactive `"Why this score?"` Expandable Breakdown Drawer/Popover** inside `SmartSearchReleaseRow.svelte`:
       - Clicking the verdict pill or a compact `Why?` / score breakdown toggle expands an accessible inline breakdown (`aria-expanded`) listing every `TraitScoreDto` (`+170 4K WEB-DL`, `+100 VietDub`, `+50 Dolby Vision`, `+45 Fshare VIP Direct`, `-150 x265 HD Penalty`) or every plain-English `rejection_reasons` item.
    4. **Power-User Manual Override on Rejected Releases:**
       - In Sonarr/Radarr Interactive Search, power users can still force-grab a rejected release when they know better. Change the primary action button on rejected rows from generic `"Get"` to **`Force Grab`** (`variant="ghost"` or subtle warning cue with `title="Overrides profile rejection and downloads this release anyway"`) while keeping **`Grab`** on accepted rows!
- **User-Centric TV Series Controls (`TVActionPanel.svelte`, `TVDetailHero.svelte`, `TVEpisodeList.svelte`):**
  - When `inLibrary && librarySeries` is present on `/tv/[id]`, **upgrade passive metadata into live Arr controls** using existing `$lib/api/client` endpoints (`GET /api/library/series/:id`, `GET /api/arr/config/quality-profiles?library=sonarr`, `PATCH /api/library/series/:id`, `PUT /api/library/series/:id/monitor`, `POST /api/library/series/:id/search`):
    - **`TVActionPanel.svelte`:**
      - Interactive **`Auto-Grab (Monitored)`** toggle switch (`PUT /api/library/series/${librarySeries.id}/monitor` with `{ scope: 'series', season: null, episode: null, monitored: next }`) + plain-English helper subtitle (*"Automatically grabs new aired episodes and quality upgrades"*).
      - Interactive **`Quality Profile`** selector (`GET /api/arr/config/quality-profiles?library=sonarr` + `PATCH /api/library/series/${librarySeries.id}` `{ quality_profile_id }`) + **`Library Folder`** readout (`librarySeries.path` or `seriesDetail.series.root_folder_path`) with a quick link to `/arr/settings`.
      - **`Auto-Search Missing`** button (`POST /api/library/series/${librarySeries.id}/search` `{ target: 'title' }`) alongside **`Choose Release (Smart Search)`** (`onSmartSearch`).
    - **`TVDetailHero.svelte`:**
      - Show a clear monitoring & library status pill strip (`Auto-Grab On` / `Paused (Unmonitored)`, episode completion `12 / 12 episodes ready (100%)` or `8 / 10 on disk · 2 missing`, total disk size).
    - **`TVEpisodeList.svelte`:**
      - Add a **`Search Season {selectedSeason}`** button (`min-height: 44px` / `36px` desktop control) right in the Season header bar (calling `ui.openSmartSearch` in `'season'` mode for `tv` + `selectedSeason`!) so users can grab whole season packs in one click!
      - Replace textless `12px` check/cancel icons on episodes with **accessible text+icon status badges** (`Ready` / `In Library`, `Missing`, `Airs {date}`) and upgrade the `36px` magnifying glass button into a `>= 44px`-touch-friendly **`Find Release`** button!

---

## 4. Information Architecture & Cross-Navigation Map

```mermaid
flowchart LR
  subgraph SETTINGS["/settings — Infrastructure, Accounts, Engines & Alerts"]
    S_GEN["General: Doctor, Metadata Keys, Security & Quick Bridges"]
    S_ACC["Accounts: Fshare VIP & TorBox Debrid"]
    S_DL["Download Config: HTTP Engine, BT Seeding Goals & Staging"]
    S_SRC["Sources: Fshare Catalog, Stremio Addons & Prowlarr"]
    S_IDX["Indexers: Public Trackers & Torznab / RSS"]
    S_INT["Integrations: Push Alerts, Jellyfin/Emby, Subtitles & .ics"]
    S_LOG["Logs: Live Service & Engine Logs"]
  end

  subgraph LIBOPS["/arr/* — Library Operations & Media Rules"]
    A_WNT["/arr/wanted: Missing & Quality Upgrades"]
    A_QUE["/arr/queue: Active Queue & Delay Holds"]
    A_HIS["/arr/history: Import & Upgrade History"]
    A_BLK["/arr/blocklist: Blocked Releases"]
    A_TSK["/arr/tasks: Scheduled Automation Jobs"]
    A_SET["/arr/settings: Quality Profiles, TRaSH, Watchlists & Library Folders"]
  end

  subgraph MEDIA["Smart Search & /tv/[id] Detail"]
    M_VER["SmartSearchReleaseRow: Verdict Pill, Speed Tier & Score Breakdown"]
    M_TV["TVActionPanel & TVEpisodeList: Auto-Grab, Profile & Season Search"]
  end

  S_GEN <-->|"Bridge Card: Media Profiles, TRaSH & Watchlists"| A_SET
  S_DL <-->|"Library Folders & Disk Scanner"| A_SET
  S_SRC <-->|"Sibling Guide Banner"| S_IDX
  A_WNT -->|"Choose Release"| M_VER
  M_TV -->|"Manage Profiles & Folders"| A_SET
```

---

## 5. Mandatory Architecture, CSS & Testing Guardrails (ALL 3 TRACKS)

Every author (`@settings-ux-author`, `@library-ops-author`, `@smart-verdict-author`) MUST obey these hard CI checks enforced by `npm run check`, `npm run lint`, `npx vitest run`, and `./scripts/check-architecture.sh`:

1. **Strict File Line Cap (`< 2,000` lines):** Every `.svelte` and `.ts` file MUST stay strictly under `2,000` lines (`check-architecture.sh`). Extract focused subcomponents or pure `.ts` helpers inside your owned directory whenever a file exceeds ~900–1,200 lines.
2. **Zero Raw `fetch(` Calls:** Never write `fetch(` outside `frontend/src/lib/api/`. Always use `api` / `get` / `post` / `put` / `del` from `$lib/api/client`, helpers in `$lib/api/p0`, or existing stores (`$lib/stores/arr-admin.svelte`, `$lib/stores/arr`, `$lib/stores/plugins.svelte`, `$lib/stores/system`).
3. **Zero CSS Hex-Alpha Concatenations (`cssTokens.test.ts`):** NEVER write `var(--cui-primary) 1a` or `var(--cui-primary)08`. Always write `color-mix(in srgb, var(--cui-primary) 10%, transparent)`.
4. **Dark-Only Cyber-Dark Elite Contract (`DESIGN.md` & `cssTokens.test.ts`):**
   - Zero `[data-theme="light"]` or `@media (prefers-color-scheme: light)` rules.
   - Zero raw `#rrggbb` / `rgba(...)` literals for UI surfaces/text — use `--cui-*` tokens (`--cui-surface-0..3`, `--cui-glass`, `--cui-glass-heavy`, `--cui-glass-border`, `--cui-text-primary/secondary/tertiary`, `--cui-primary`, `--cui-secondary`, `--cui-gold`, `--cui-danger`).
   - **No one-sided left border severity markers** (`border-left: 3px solid ...` is banned by `DESIGN.md`); tint the container background and full border via `color-mix(in srgb, ...)`.
   - Respect `@media (prefers-reduced-motion: reduce)` on all transitions/animations.
5. **Zero Background Polling (`noPolling.test.ts`):** NEVER add `setInterval(`, `window.addEventListener('focus', ...)`, or `document.addEventListener('visibilitychange', ...)` in any page or component! Use `/api/ws` `realtime()` subscriptions or explicit user-triggered `Refresh` buttons.
6. **Parallel Compilation Safety Between Track A & Track B:**
   - `@settings-ux-author` MUST NOT delete or break the exported props/types (`MediaScope`, default component exports) of `frontend/src/lib/components/settings/QualityProfileEditor.svelte` or `ArrAuxSettingsPanels.svelte` while Track B migrates `routes/arr/settings/+page.svelte` onto `lib/components/arr/*` components.
7. **Accessibility & Copywriting (`better-writing` / `better-accessibility`):**
   - Verb-first action buttons (`Save Seeding Rules`, `Send Test Alert`, `Sync Now`, `Unblock Release`, `Search Season 1`), never `OK` / `Yes` / `No` or exclamation marks in errors.
   - Every error names what failed and how to fix it.
   - Every interactive icon button has an explicit `aria-label` and comfortable hit target.

---

## 6. Track-by-Track Implementation Blueprints

---

### Track A — `@settings-ux-author`
**Owned Paths (STRICT):**
- `frontend/src/routes/settings/**`
- `frontend/src/lib/components/settings/**`

#### A1. `GeneralTab.svelte` Decomposition & Cognitive Relief (`lib/components/settings/tabs/GeneralTab.svelte`)
Split the 1,810-line `GeneralTab.svelte` into clean, scannable subcomponents under `lib/components/settings/` (keeping `GeneralTab.svelte` `< 700` lines and keep the single shell header tab bar in `routes/settings/+page.svelte` — **never** add a second settings sidebar!):
1. **`SystemDoctorPanel.svelte` (Top Full-Width Preflight Health):**
   - Map `check.id` (`sqlite-wal-fs`, `hardlink-topology`, `root-downloads`, `root-movies`, `root-series`, `bt-staging-hygiene`, `providers-metadata`, `providers-acquisition`, `providers-health`) to plain-English **"Why this matters"** impact explanations (e.g., *"Instant zero-space hardlinks active"* vs *"Separate mounts force slow 2× disk copies"*).
   - Add context-aware quick-jump buttons on non-OK checks (e.g., jump to `?tab=download` for `hardlink-topology` / `bt-staging-hygiene` / `root-downloads`, `?tab=accounts` for `providers-acquisition`, `/arr/settings` for `root-movies` / `root-series`).
   - Replace `.u072-row` `border-left: 3px solid var(--c)` with full-border + surface `color-mix` severity tinting per `DESIGN.md`.
   - Humanize the active BitTorrent seeding strip: explain *"Completed downloads currently seeding in background before automatic staging cleanup"*.
2. **`MediaMetadataCard.svelte` + `LibraryRulesBridgeCard.svelte` (2-Column Row):**
   - **Metadata Providers (`TMDB` & `TheTVDB`):** Explain *why* each is used (*"TMDB powers Discover posters, ratings, collections, and YouTube trailers; TheTVDB powers canonical TV episode numbering"*), show clear connection badges (`Connected`, `Key Needed`, `Unreachable`), and keep 1-click `Edit Key` + `Test` modal.
   - **Media Rules, Quality Profiles & Watchlists Bridge Card (Solves the #1 Split-Brain Pain Point!):** A dedicated, unmistakable navigation card explaining: *"Looking for Radarr / Sonarr Quality Profiles, 1-Click TRaSH Guides, Watchlist Auto-Sync (TMDB / Trakt / MDBList), Library Root Folders, or Delay Rules?"* with direct deep-link action pills to `/arr/settings` (`Quality Profiles & TRaSH`, `Watchlist Auto-Sync`, `Library Folders & Disk Scan`) and `/arr/wanted` (`Library Ops Queue & Wanted`). Also include a quick link to `?tab=integrations` for **Push Notifications (`Discord`, `Telegram`, `ntfy`, `Webhook`) & Calendar `.ics`**.
3. **`SecurityAccessCard.svelte` (Extracted from `GeneralTab.svelte`):**
   - Clean, calm summary of current sign-in session, `Change Password`, and `Rotate API Key` (explaining header-only `X-Api-Key` / `Authorization: Bearer` security).
   - Keep M10 Reverse-Proxy SSO CIDR diagnostics collapsed inside a clean `<details>` disclosure by default (auto-open only when `proxyFailClosed` is true) so solo self-hosters aren't hit with CIDR walls.
4. **Compact Runtime & Setup Wizard Footer Strip:**
   - Server online status, build version, live `/api/ws` badge, and 1-click shortcuts to `Import / Scan Existing Library` (`/setup?reconfigure=1&step=4`) and `Re-run Setup Wizard`.

#### A2. `DownloadTab.svelte` — Seeding Lifecycle, Placement & Progressive Disclosure
- **Card 1 (`HTTP & VIP Segmented Engine`):** Keep the intuitive `1–10` concurrent downloads slider visible; move expert tuning (`Segments per File 1–16`, `Tail Reassign Threshold KiB`, `Auto Speed-Up Slow Tail Segments`) into a clean `<details>` **`Advanced Segment Tuning`** disclosure with plain-English defaults summary (`Default: 4–8 segments · Auto tail-split`).
- **Card 2 (`BitTorrent Post-Import Seeding & Cleanup`):**
  - Add 3 1-click seeding preset chips above the inputs:
    - **`Stop on Import (0.0×)`** — *"Best for public trackers when you don't want background seeding."* (`ratio: 0`, `time: 0`, `cleanup: true`)
    - **`Community 1.0× (Default)`** — *"Seeds until uploaded bytes match file size, then cleans staging."* (`ratio: 1.0`, `time: 0`, `cleanup: true`)
    - **`Private Tracker Safe (1.5× / 48h)`** — *"Prevents Hit-and-Run warnings on private Torznab trackers."* (`ratio: 1.5`, `time: 2880`, `cleanup: true`)
  - Show human duration helper next to `Max Seed Time (Minutes)` (e.g. `2880 min = 48 hours`, `0 = no time cap`).
  - Make **`Auto-clean temporary staging folder when seeding finishes`** crystal clear: *"Once seeding reaches your ratio or time goal, Flasharr removes the temporary download copy in `/downloads` while keeping your imported movie/episode in `/media`."*
- **Card 3 (`Download Staging & File Placement Strategy`):**
  - Clearly explain **`Hardlink (Recommended)`**: *"Instant 0-second import with zero duplicate disk usage while torrents keep seeding. Requires `/downloads` and `/media` to share one parent Docker mount (checked by System Doctor)."*
  - Clarify how `Movies Placement Root` & `TV Series Placement Root` work alongside `/arr/settings`, with a direct link to `/arr/settings` (`Manage Library Folders & Scan Existing Disk`).

#### A3. `SourcesTab.svelte`, `IntegrationsTab.svelte`, `AlertChannelsPanel.svelte` & `AccountsTab.svelte`
- **Clarify `Sources` vs `Indexers` Mental Model:**
  - Add a compact orientation header with a 1-click tab-jump link at the top of `SourcesTab.svelte` (*"Aggregated catalogs, Stremio stream addons, and Prowlarr sync. Looking for built-in public torrent trackers or direct Torznab/RSS feeds? Switch to Indexers →"*) and a matching reciprocal link at the top of `IntegrationCards.svelte` when `mode === 'indexers'` (*"Direct built-in trackers and custom Torznab/RSS feeds. Looking for Fshare 6,178-folder catalog, Stremio addons, or Prowlarr? Switch to Sources →"*).
- **Upgrade `AlertChannelsPanel.svelte` & Promote to Top of `IntegrationsTab.svelte`:**
  - Render `AlertChannelsPanel` **first** in `IntegrationsTab.svelte` (`mode === 'integrations'`) so users opening Integrations immediately see **Push Notifications (`Discord`, `Telegram`, `ntfy`, `Webhook`)** followed by **Calendar `.ics` Feed**, **Media Servers (`Jellyfin`, `Emby`)**, and **Subtitle Providers (`OpenSubtitles`, `SubDL`, `Podnapisi`)**.
  - On each configured alert instance in `AlertChannelsPanel.svelte`, read `inst.settings` (`on_grab`, `on_import`, `on_upgrade`, `on_failure`, `on_provider_degraded`) and display **human-readable active trigger pills** (`On Grab`, `On Import`, `On Upgrade`, `On Failure`, `Health Degraded`) — or a `warning` badge `"No triggers enabled — click Edit"` if none are enabled!
- **Add `CalendarFeedCard` inside `IntegrationsTab.svelte` (or subcomponent in `lib/components/settings/`):**
  - Call `fetchCalendarFeedToken()` from `$lib/api/p0` on demand (or mount) to show the read-only `.ics` subscription URL (`${window.location.origin}${ics_path}`) with 1-click **`Copy iCal (.ics) URL`** for Apple Calendar, Google Calendar, or Outlook, plus an `Open Calendar` (`/calendar`) link.
- **Keep `QualityProfileEditor.svelte` & `ArrAuxSettingsPanels.svelte` Intact:** Do not delete them or break their exported types/props (`MediaScope`).
- **Unit Tests:** Keep `pluginForm.test.ts`, `stremioAddonHelpers.test.ts`, and `__tests__/migration.test.ts` green; add unit tests for any new Doctor/Alert/Seeding helper functions.

---

### Track B — `@library-ops-author`
**Owned Paths (STRICT):**
- `frontend/src/routes/arr/**`
- `frontend/src/lib/components/arr/**`

#### B1. Unified `LibraryOpsNav.svelte` Sub-Navigation & Context Strip (`lib/components/arr/LibraryOpsNav.svelte`)
Create a shared, accessible sub-navigation & workflow orientation strip mounted at the top of **all 6 `/arr/*` routes** (`wanted`, `queue`, `history`, `blocklist`, `tasks`, `settings`):
- Renders the 6 operational views as a sleek Cyber-Dark pill bar (`aria-label="Library Operations views"` with `aria-current="page"` on the active route):
  1. **`Missing & Upgrades`** (`/arr/wanted`) — live count badge when loaded
  2. **`Active Queue`** (`/arr/queue`) — live count badge when loaded
  3. **`Import History`** (`/arr/history`)
  4. **`Blocked Releases`** (`/arr/blocklist`)
  5. **`Scheduled Tasks`** (`/arr/tasks`)
  6. **`Profiles, Lists & Folders`** (`/arr/settings`)
- Right-hand cross-link button: **`Download Engine, Indexers & Alerts`** -> `/settings` so users always see how Library Rules (`/arr/settings`) connect to Infrastructure Settings (`/settings`).

#### B2. `/arr/settings` Overhaul — Human-Centric Media Profiles, TRaSH, Watchlists, Folders & Delay Rules
Refactor `routes/arr/settings/+page.svelte` to compose clean, self-contained components from `lib/components/arr/` (keeping every file `< 1,200` lines and removing the cross-directory dependency on `lib/components/settings/`):
1. **`ProfileEditor.svelte` + `TrashGuidesSyncPanel.svelte` (Coordinated Quality & Scoring Workflow):**
   - **No raw `rules_json` wall by default!** Load both `QualityProfileDto[]` (`GET /api/arr/config/quality-profiles?library=...`) and `ProfileScoringRulesDto` (`fetchProfileScoringRules(selectedProfileId)` from `$lib/api/p0`) for the selected profile, and pass `selectedProfileId` + `onRulesUpdated` directly into `TrashGuidesSyncPanel.svelte` so **both panels stay 100% synchronized on one active profile!**
   - **1-Click Starter Presets** when creating or resetting a profile:
     - **`Vietnamese VIP Preferred`** (`720p–2160p`, Upgrade Until `BluRay-2160p`, `VietDub +100`, `VietSub +80`, `DV +50`, `HDR10+ +35`, `Atmos +15`)
     - **`4K UHD HDR / Remux`** (`1080p–2160p`, Upgrade Until `Remux-2160p`, `DV +50`, `HDR10+ +35`, `Atmos +25`, `HEVC/AV1 +15`)
     - **`1080p High-Quality WEB & Blu-ray`** (`720p–1080p`, Upgrade Until `BluRay-1080p`, `DV/HDR +20`, `Atmos +15`)
     - **`Space-Saver Modern Codec (HEVC / AV1)`** (`720p–1080p`, Upgrade Until `WEB-DL-1080p`, `AV1 +45`, `HEVC +35`)
   - **Visual Quality Ladder & "Upgrade Until (Cutoff)" Selector:** Group the 21 rungs into clear human tiers (`4K Ultra-HD 2160p`, `Full-HD 1080p`, `HD 720p`, and collapsed `SD / Legacy 480p & Cam`), let users toggle allowed qualities with 1-click tier toggles, toggle **`Keep upgrading automatically`** (`upgrade_allowed`), and pick **`Upgrade Until (Cutoff)`** (`cutoff_quality`) with a plain-English live summary sentence: *"Flasharr will accept 720p–2160p releases, prefer Vietnamese & HDR editions, and stop upgrading once a file reaches BluRay-2160p."*
   - **Plain-English Format & Language Boosts + Score Thresholds:** Visual point controls for `Vietnamese Dub (Thuyết Minh / Lồng Tiếng)`, `Vietnamese Subtitles (Phụ Đề)`, `Dolby Vision`, `HDR10+`, `HDR10`, `Dolby Atmos`, `AV1`, `HEVC / x265`, plus `Minimum Score to Accept` (`min_custom_score`) and optional `Stop Upgrading at Score` (`cutoff_custom_score`). Save both `POST /api/arr/config/quality-profiles` and `PUT /api/arr/config/quality-profiles/:id/rules` (`saveProfileScoringRules`).
   - **Guided `TrashGuidesSyncPanel.svelte`:** Show what each built-in TRaSH pack boosts (`+pts` green chips) and blocks (`-10000` red veto chips) **before** the user clicks **`Apply Rule Pack`**, allow previewing the rules in a pack, allow removing individual synced `custom_formats` chips, keep the optional remote TRaSH GitHub JSON URL importer inside a tidy `"Import Custom TRaSH JSON URL"` row, and provide a collapsed `<details>` **`Advanced Scoring JSON (Read / Copy)`** disclosure for power users.
2. **`RootFolderEditor.svelte`:**
   - Clean Movie vs TV Series Library Folder cards showing path, free/total disk space progress bar (warning tint `< 10 GiB`), 1-click **`Scan Folder`** (`POST /api/library/scan`), **`Remove`** with clear feedback, and container-path guidance + cross-link to `/settings?tab=download` for Download Staging & Hardlink strategy.
3. **`OutsideListsPanel.svelte` (Watchlist Auto-Sync — `TMDB`, `Trakt`, `MDBList`):**
   - Full guided form with **Provider cards/pills** (`TMDB List`, `Trakt Watchlist / List`, `MDBList`), clickable example placeholders, **`Save to Library Folder`** (`root_folder_id` `<select>`), **`Quality Profile`** (`quality_profile_id` `<select>`), **`Check Every`** (`sync_interval_hours`: `6h`, `12h`, `24h`, `72h`, `168h`), **`Monitor Added Titles`** (`monitor_scope`: `'all'` vs `'none'`), **`Search immediately on add`** (`search_on_add`), and encrypted API key / Trakt Client ID input.
   - Support **editing & pausing/enabling** existing lists via `updateOutsideList(id, payload)` from `$lib/api/p0`, relative last-sync timestamp (*"Synced 10m ago · +2 added"*), clear error callout when `last_error` is set, and 1-click **`Sync Now`**.
4. **`DelayProfileEditor.svelte`, `TagEditor.svelte` & `CollectionEditor.svelte`:**
   - **`DelayProfileEditor.svelte`:** Human hold-time presets in **minutes** (`0m Instant`, `15m`, `30m`, `60m`, `120m` + custom minutes -> `delay_seconds`), protocol priority (`Fshare VIP & Instant Debrid` `debrid_direct`, `Direct HTTP` `direct_http`, `BitTorrent` `torrent`), and clear explanation of how hold rules prevent grabbing slow P2P torrents minutes before a VIP/Debrid upload lands.
   - **`TagEditor.svelte`:** Explain how tags organize Movies & Series (inline add, rename, delete).
   - **`CollectionEditor.svelte` (Movies scope):** Explain TMDB Franchise Collections and how they power the `"Finish the Collection"` discovery shelf, with clean title/TMDB link & movie count display (tuck raw movie ID editing behind an advanced edit disclosure).

#### B3. Rich Operational Rows & Views (`wanted`, `queue`, `history`, `blocklist`, `tasks`)
Upgrade `WantedRow.svelte`, `QueueRow.svelte`, `HistoryRow.svelte`, `BlocklistRow.svelte`, `TaskRow.svelte` (and wire the 5 route pages to use them or shared helpers in `lib/components/arr/`):
- **Never render raw `"radarr"` / `"sonarr"`** — always show **`Movie`** / **`TV Series`** badges with `movie` / `live_tv` icons.
- **`WantedRow.svelte` & `/arr/wanted`:** Show poster/monogram, parsed Series + `SxxEyy` episode badge, Quality Profile chip, `Missing from Disk` vs `Quality Upgrade (Cutoff Unmet)` badge, link to `/movie/{tmdbId}` or `/library/series/{id}`, 1-click **`Choose Release`** (opens Smart Search modal), and page-level **`Auto-Search All Missing` / `Auto-Search All Upgrades`** (`admin.triggerWantedSearch(tab === 'cutoff')`) with clear explanation that staggered background searches run automatically.
- **`QueueRow.svelte` & `/arr/queue`:** Humanize status (`Downloading`, `Resolving Link`, `Holding for Better Quality`, `Importing to Library`, `Paused`, `Failed`), format size & remaining (`1.4 GiB left of 4.2 GiB`), format ETA cleanly (`4m 12s`, `1h 05m`, or `Delay hold`), show **`Grab Now`** (`onGrab`) primarily on held/waiting items with tooltip *"Bypass hold timer and start downloading now"*, and **`Remove`** (`onRemove`).
- **`HistoryRow.svelte` & `/arr/history`:** Humanize `event_type` (`grabbed` -> `Grabbed`, `download_folder_imported` / `imported` -> `Imported to Library`, `upgraded` -> `Upgraded Quality`, `download_failed` / `failed` -> `Failed`), format `quality` badge and `downloaded` detail cleanly, and label the failover action **`Block & Search Again`** (`onMarkFailed`) with tooltip *"Blocklists this bad release and triggers a replacement search"*.
- **`BlocklistRow.svelte` & `/arr/blocklist`:** Clear release title (wrapping cleanly on mobile/narrow viewports or expandable so full release names are reachable), `Movie` / `TV Series` badge, quality pill, **`Unblock`** (`icon="lock_open"`) button, and a two-step inline/modal confirmation before `Clear All` so users don't wipe their entire blocklist by accident!
- **`TaskRow.svelte` & `/arr/tasks`:** Use `EMBEDDED_AUTOMATION_JOBS` metadata so every job displays its plain-English title, scope badge, what-it-does summary, human cadence (`Every 15 minutes`), relative `"Last ran 5m ago"` + exact timestamp subtitle, `"Next in 10m"`, and **`Run Now`** button with loading state.
- **Unit Tests:** Keep all existing `wantedHelpers.test.ts` tests passing and add unit tests for new humanizers/formatters (`formatEventLabel`, `formatEta`, `delayMinutesToSeconds`, profile rule preset builders).

---

### Track C — `@smart-verdict-author`
**Owned Paths (STRICT):**
- `frontend/src/lib/components/smart-search/**`
- `frontend/src/lib/components/media/**`

#### C1. Explainable Release Verdicts & Delivery Speed Clarity (`lib/components/smart-search/**`)
1. **Verdict & Speed-Tier Explanation Helpers (`resultUtils.ts` or new `verdictHelpers.ts` imported by `SmartSearchReleaseRow.svelte`):**
   - Build pure, unit-tested helpers over `RawSearchResult` + `ReleaseVerdictDto`:
     - **`classifyDeliveryTier(file, verdict)`**:
       - `fshare_vip` or `resultSource(file) === 'fshare'` -> `{ tier: 'fshare-vip', badge: '⚡ Fshare VIP Direct', hint: 'Downloads immediately at full VIP speed via 16× HTTP streams', tone: 'gold' }`
       - `cached_debrid` or instant debrid cache -> `{ tier: 'instant-debrid', badge: '⚡ Instant Debrid Cache', hint: 'Already cached on Debrid — starts immediately over direct HTTP', tone: 'mint' }`
       - `direct_http` -> `{ tier: 'direct-http', badge: 'Direct HTTP', hint: 'Direct HTTP stream without P2P swarm wait', tone: 'cyan' }`
       - `native_torrent` / torrent -> `{ tier: 'torrent', badge: seeders != null ? \`Torrent · \${seeders} seeders\` : 'Torrent P2P', hint: seeders != null && seeders < 3 ? 'Low seeders — download may stall' : 'Downloads via embedded BitTorrent peer swarm', tone: seeders != null && seeders < 3 ? 'warn' : 'purple' }`
     - **`summarizeVerdict(file, verdict, rank)`**:
       - Distinguishes **`Recommended`** (accepted & `rank === 1`), **`Quality Upgrade`** (accepted & `matched_traits` or reasons indicate upgrade/high custom score), **`Matches Profile`** (accepted), and **`Rejected`** (`!verdict.accepted`), returning `{ label, scoreText, primaryReason, positives, negatives, rejections }`.
     - **`humanizeRejectionReason(raw)`**: Ensures every backend rejection string (`Cutoff already met (...)`, `Quality CAM not allowed by profile`, `Custom score ... below minimum ...`, `Size below bitrate floor (...)`, `Blocklisted (...)`) reads cleanly in plain English without cryptic internal keys like `btih:...` dominating the badge.
2. **`SmartSearchReleaseRow.svelte` Overhaul:**
   - **Row Top & Filename:** Full release name accessible (allow clean multi-line wrap or click-to-expand in the breakdown drawer so truncated release titles are 100% readable on desktop and touch!).
   - **Primary Verdict & Delivery Strip:**
     - **Delivery Speed Pill** (`⚡ Fshare VIP Direct` / `⚡ Instant Debrid Cache` / `Torrent · 42 seeders`) so non-technical users immediately spot which release starts at full speed right now.
     - **Arr / TRaSH Verdict Pill:** `★ Recommended · 275 pts` / `Matches Profile · 190 pts` / `Rejected · Below Cutoff` (never raw `source_tier` underscores!).
     - Top 3–4 positive/negative trait pills (`+100 VietDub`, `+50 Dolby Vision`, `-150 x265 HD`) or primary plain-English rejection chip.
     - **`Why?` / `Score Breakdown` Toggle Button** (`aria-expanded={breakdownOpen}`) whenever `verdict` has `matched_traits.length > 0 || rejection_reasons.length > 0`.
   - **Expandable Verdict Breakdown Panel:**
     - Shows detected **Quality Rung** (`verdict.quality_rung`), **Delivery Tier**, itemized **Point Contributions** (`+170 WEB-DL-2160p`, `+100 VietDub`, `+45 Fshare VIP`, etc. summing to `verdict.total_score`), and any **Profile Rejection Rules** with plain-English explanation.
   - **Clear Action Hierarchy (Normal Grab vs Power-User Override):**
     - Accepted / unjudged single-file release: Primary **`Grab`** button (`icon="download"`).
     - Rejected single-file release (`isRejected`): Secondary/ghost **`Force Grab`** button (`icon="warning_amber"` or `"download"`, `title="Overrides profile rejection and grabs this release anyway"`) so power users retain Sonarr/Radarr manual override control with explicit intent!
3. **`SmartSearchHeader.svelte` & `SmartSearchSourceTabs.svelte` Polish:**
   - In `SmartSearchHeader.svelte`, clarify `Smart Grab` with a helpful `title` / subtitle cue (*"Auto-pick the highest-scored release"*), and ensure loading copy reads naturally (*"Searching VIP catalogs, Debrid cache & indexers…"*).
   - In `SmartSearchSourceTabs.svelte`, label `"Prowlarr"` / `"torrent"` diagnostics accurately as **`Trackers & Indexers`** (since results come from built-in trackers, Torznab, and Prowlarr, not only Prowlarr!) and keep the `⚡ Instant` Debrid cache summary crisp and jargon-free.

#### C2. User-Centric Arr Controls on TV Detail (`lib/components/media/**`)
> **Prop Compatibility Rule:** Because `frontend/src/routes/tv/[id]/+page.svelte` is outside Track C's file ownership, **preserve all existing required props** on `TVActionPanel.svelte`, `TVDetailHero.svelte`, and `TVEpisodeList.svelte`! Any new props MUST be optional, and live library mutations inside `TVActionPanel.svelte` / `TVEpisodeList.svelte` use `$lib/api/client` (`api.get`, `api.put`, `api.patch`, `api.post`), `$lib/stores/ui.svelte` (`ui.openSmartSearch`), and `$lib/stores/toasts` directly.

1. **`TVActionPanel.svelte` — Live Arr Monitoring, Profile & Search Controls:**
   - When `inLibrary && librarySeries` is non-null:
     - Fetch `GET /api/arr/config/quality-profiles?library=sonarr` (`QualityProfileDto[]`) and `GET /api/library/series/${librarySeries.id}` (`SeriesDetailDto`) once per `librarySeries.id` via `$lib/api/client` (zero timers/polling!).
     - Render an **Embedded Library Controls** section right inside the sidebar action card:
       - **`Auto-Grab (Monitored)` Interactive Toggle:** Calls `PUT /api/library/series/${librarySeries.id}/monitor` with `{ scope: 'series', season: null, episode: null, monitored: !isMonitored }`. Shows plain-English helper text: *"On: automatically downloads new episodes and upgrades"* vs *"Paused: keeps existing files, skips automatic searches"*.
       - **`Quality Profile` Selector:** `<select>` showing the series' active profile (`seriesDetail.series.quality_profile` matched against `QualityProfileDto[]`), saving changes via `PATCH /api/library/series/${librarySeries.id}` (`{ quality_profile_id: nextId }`) with toast confirmation.
       - **`Library Folder` Readout:** Shows `seriesDetail.series.root_folder_path || librarySeries.path` with a link to `Manage Profiles & Folders` (`/arr/settings`).
       - **Clear Dual Search Buttons:**
         - **`Choose Release (Smart Search)`** (calls `onSmartSearch` — interactive search with explainable verdicts)
         - **`Auto-Search Missing`** (calls `POST /api/library/series/${librarySeries.id}/search` with `{ target: 'title' }` — triggers background embedded search for missing episodes).
   - When `!inLibrary && !loading`:
     - Make **`Add to Library`** prominent and explain below it in 1 short sentence: *"Adds this series to your library so Flasharr tracks and downloads episodes automatically."*
   - Replace robotic headers `"Broadcast Intelligence"` / `"Intelligence Scores"` / `"Library Data"` with clean, human section labels: **`Broadcast Details`**, **`Ratings`**, **`Library Status`**.
2. **`TVDetailHero.svelte` — Plain-English Library Progress Strip:**
   - Make the bottom library progress strip speak human status:
     - When `libraryProgress.acquired >= libraryProgress.total && libraryProgress.total > 0`: **`All {total} episodes on disk`** (`--cui-secondary` mint accent) + disk size.
     - When partial: **`{acquired} of {total} episodes on disk · {total - acquired} missing`** + disk size.
3. **`TVEpisodeList.svelte` — 1-Click Season Search & Accessible Episode Statuses:**
   - **Season Header Controls:** Alongside the `<select>` Season picker, add a **`Search Season {selectedSeason}`** button (`Button` `size="sm"` `variant="secondary"` `icon="manage_search"`) when `tv && selectedSeason` is active! Clicking it calls `ui.openSmartSearch({ tmdbId: String(tv.id || ''), tvdbId: tv.external_ids?.tvdb_id ? String(tv.external_ids.tvdb_id) : undefined, imdbId: tv.external_ids?.imdb_id ?? undefined, type: 'tv', title: tv.name, year: tv.first_air_date ? tv.first_air_date.slice(0, 4) : undefined, season: selectedSeason }, { mode: 'season', context: { source: 'tv-season-header', tmdbId: tv.id || undefined } })`.
   - **Episode Status Badges (Fix WCAG Icon-Only Defect):**
     - `getEpisodeAcquisition(...) === true`: `<Badge variant="success" size="xs">On Disk</Badge>`
     - `getEpisodeAcquisition(...) === false` (and released): `<Badge variant="warning" size="xs">Missing</Badge>` (never a red `cancel` X that looks like a crash!)
     - Unreleased (`!isReleased(episode)`): `<Badge variant="default" size="xs">Airs {formattedDate}</Badge>`
   - **Episode Search Action:** Upgrade `.icon-btn-tiny` (`36px`) to an accessible `min-height: var(--cui-touch-min, 44px)` button with visible label **`Find Release`** (or icon + label on desktop, `>= 44px` hit box on mobile) and explicit `aria-label={`Find release for Season ${episode.season_number} Episode ${episode.episode_number}: ${episode.name}`}`.
4. **Unit Tests (`resultUtils.test.ts`):**
   - Keep all existing tests in `resultUtils.test.ts` green and add thorough unit tests for `classifyDeliveryTier`, `summarizeVerdict`, and `humanizeRejectionReason` covering `fshare_vip`, `cached_debrid`, `native_torrent` (high vs low seeders), accepted `#1` recommended vs secondary eligible, and multi-reason rejected releases.

---

## 7. Verification Checklist for Authors & `@ux-verifier`

Before posting `[done]`, each author MUST verify:

1. `cd /home/queen/agent-workspace/flasharr/frontend && npm run check` -> **0 errors, 0 warnings**
2. `cd /home/queen/agent-workspace/flasharr/frontend && npm run lint` -> **0 errors**
3. `cd /home/queen/agent-workspace/flasharr/frontend && npx vitest run` -> **100% test suites passing** (including `cssTokens.test.ts`, `noPolling.test.ts`, `wantedHelpers.test.ts`, `resultUtils.test.ts`, `pluginForm.test.ts`)
4. `cd /home/queen/agent-workspace/flasharr && ./scripts/check-architecture.sh` -> **clean exit 0** (every file `< 2,000` lines, `0` raw `fetch(`)
5. **Human Sanity Walkthrough:**
   - Can a brand-new user open `/settings` and immediately understand system health, how to fix a Docker hardlink mount warning, where Push Notifications live, how BitTorrent seeding & auto-cleanup work, and how to jump to Quality Profiles & Watchlists?
   - Can a user open `/arr/settings` and set up a 4K or VietDub Quality Profile, apply a 1-click TRaSH pack, and add a Trakt/TMDB Watchlist to a specific Library Folder & Profile **without touching raw JSON**?
   - Can a user open `/arr/wanted`, `/arr/queue`, `/arr/history`, `/arr/blocklist`, and `/arr/tasks` without seeing raw `"radarr"`/`"sonarr"`/`snake_case` tokens, and jump between all 6 Library Ops views from one unified navigation bar?
   - Can a user run Smart Search or open `/tv/[id]` and see *which* release downloads instantly (`Fshare VIP` / `Instant Debrid`), *why* a release got `+275 pts` or was rejected, force-grab if needed, toggle `Auto-Grab (Monitored)`, switch `Quality Profile`, and search an entire TV Season in one click?

---

## 8. Preserved Playwright E2E & Accessibility DOM Contracts (`e2e/02..06`)

While overhauling layout, plain-English subtitles, and user-centric workflows, each author MUST preserve these existing DOM hooks asserted by `frontend/e2e/02..06*.spec.ts` (and ensure **zero duplicate HTML `id` attributes**, **zero nameless buttons/inputs**, and **WCAG AA contrast** on `--cui-*` surfaces):

- **Track A (`@settings-ux-author`):**
  - **General (`#settings-tabpanel-general`):** `.doctor-panel` (`border-radius: 12px`, heading containing `ACTIONABLE SYSTEM DOCTOR`, `.u072-row`, `Run Probes` button, `.u238-banner`); auth card containing `AUTHENTICATION & TRUSTED REVERSE-PROXY SSO`, `MODE: BUILTIN`, `LOCAL SESSION`, `SET · HASHED`; runtime strip `.settings-sync-strip` containing `Connected` and `/api/ws`.
  - **Download (`#settings-tabpanel-download`):** `.bento-download`, `#b-dl-seed-ratio`, `#b-dl-seed-time`, `#b-dl-seed-cleanup`, `label[for="b-dl-seed-cleanup"]`, `APPLY ENGINE` save button, and visible `saved` confirmation text.
  - **Sources (`#settings-tabpanel-sources`):** `FSHARE CATALOG SOURCES`, `LOAD BUNDLED FSHARE FOLDER LIST` button, `.catalog-feedback.success`, `.stats-strip .stat-cell .stat-value`.
  - **Indexers (`#settings-tabpanel-indexers`):** `Public Trackers`, `Quick Enable All Defaults` button, `.plugin-card` (`<h4>Nyaa</h4>`, `Active (1)`, `.instance-row`).
  - **Integrations (`#settings-tabpanel-integrations`):** `Embedded Radarr-lite & Sonarr-lite` text, `.alerts-card` (`OUTBOUND PUSH NOTIFICATIONS`, `Discord Webhook`, `Telegram Bot`, `ntfy Push`, `Generic JSON Webhook`, `Add Generic...` button, `{N} CONFIGURED` badge).
  - **Logs (`#settings-tabpanel-logs`):** `#server-logs-heading` (`SERVER LOGS`), `.storage-strip .storage-tile` (`[role="progressbar"]`, `MOUNTED`), `.log-row`.
- **Track B (`@library-ops-author`):**
  - **Route landmarks & deck tags:** `.ops-page` on `/arr/wanted` (`Wanted: Missing & Cutoff Unmet`), `/arr/queue` (`Automation Queue` + `.ws-pill.live` `WS LIVE`), `/arr/history` (`Release & Upgrade History`), `/arr/blocklist` (`Release Blocklist`), `/arr/tasks` (`Automation Tasks`, `.ops-deck` `5 Supervised Jobs`, `tbody tr` containing `Library Disk Rescan` with `Run Now` button and `.ts-sub.executed`).
  - **`/arr/settings` (`.arr-settings-hub`):**
    - `.priority-banner` (`Automated Acquisition Priority Pipeline` with 4 `.priority-step .step-title` items: `Fshare VIP`, `TorBox`, `Direct HTTP`, `Native BitTorrent`).
    - Scope tabs `role="tab"` matching `/Movies · Radarr-Lite/i` and `/TV Series · Sonarr-Lite/i`.
    - Root folders & disk scan: `#new-root-folder-input`, `ADD ROOT FOLDER` button, `.root-list`, `#disk-scan-scope`, `Scan Existing Disk Folders` button, `data-testid="disk-scan-report"` with `.scan-stat` (`.stat-val` + `.stat-lbl`: `MOVIES ADOPTED`, `SERIES ADOPTED`, `EPISODES LINKED`, `FILES PROBED`, `.VI / .EN SUBS LINKED`).
    - Quality profiles & TRaSH: `.qp-card` (showing `Vietnamese VIP Preferred`), `.trash-card` (`1-CLICK TRASH GUIDES CUSTOM-FORMAT SCORE SYNC`, `.pack-tile`, `1-Click Sync Pack` button, `.rule-chip`).
    - Watchlists: `.lists-card`, inputs with `aria-label="Watchlist label"`, `aria-label="Watchlist provider"` (`option value="trakt"`), `aria-label="Watchlist ID or URL"`, `aria-label="Trakt Client ID"`, `Add Watchlist` button, `.list-row` (`KEY SET`, `Remove` button), `{N} LISTS` badge.
- **Track C (`@smart-verdict-author`):**
  - **`/tv/[id]` components:** `h1.detail-title` and `.detail-hero` in `TVDetailHero.svelte`; `.detail-sidebar` containing `IN LIBRARY` and `Files & Subtitles` link in `TVActionPanel.svelte`; `.episodes-list` and `<select aria-label="Select season">` in `TVEpisodeList.svelte`.

