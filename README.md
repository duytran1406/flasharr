<a id="readme-top"></a>

<!-- PROJECT SHIELDS -->
<div align="center">

<a href="https://github.com/duytran1406/flasharr/graphs/contributors"><img src="https://img.shields.io/github/contributors/duytran1406/flasharr.svg?style=for-the-badge" alt="Contributors"></a>
<a href="https://github.com/duytran1406/flasharr/network/members"><img src="https://img.shields.io/github/forks/duytran1406/flasharr.svg?style=for-the-badge" alt="Forks"></a>
<a href="https://github.com/duytran1406/flasharr/stargazers"><img src="https://img.shields.io/github/stars/duytran1406/flasharr.svg?style=for-the-badge" alt="Stargazers"></a>
<a href="https://github.com/duytran1406/flasharr/issues"><img src="https://img.shields.io/github/issues/duytran1406/flasharr.svg?style=for-the-badge" alt="Issues"></a>
<a href="https://github.com/duytran1406/flasharr/blob/main/LICENSE"><img src="https://img.shields.io/github/license/duytran1406/flasharr.svg?style=for-the-badge" alt="MIT License"></a>

</div>

<!-- PROJECT LOGO -->
<br />
<div align="center">
  <a href="https://github.com/duytran1406/flasharr">
    <img src="docs/images/logo.png" alt="Flasharr Logo" width="120" height="120">
  </a>

  <h1>Flasharr v3.0.0 — Final Form</h1>

  <p>
    <strong>100% self-contained, single-container Rust + Svelte 5 media acquisition, multi-segment HTTP &amp; BitTorrent downloader, and embedded *arr library suite</strong>
    <br />
    Zero external Sonarr, Radarr, Prowlarr, Bazarr, Unpackerr, or qBittorrent containers required
    <br />
    <br />
    <a href="#quick-start-single-container"><strong>🚀 Quick Start »</strong></a>
    ·
    <a href="docs/api-reference.md">API Reference</a>
    ·
    <a href="docs/websocket-protocol.md">WebSocket Protocol</a>
    ·
    <a href="https://github.com/duytran1406/flasharr/issues/new?labels=bug&template=bug-report.md">Report Bug</a>
  </p>
</div>

<!-- TABLE OF CONTENTS -->
<details>
  <summary><strong>Table of Contents</strong></summary>
  <ol>
    <li><a href="#overview">Overview</a></li>
    <li><a href="#embedded-final-form-architecture">Embedded Final Form Architecture</a></li>
    <li><a href="#built-with">Built With</a></li>
    <li><a href="#quick-start-single-container">Quick Start (Single Container)</a></li>
    <li><a href="#configuration--environment-variables">Configuration &amp; Environment Variables</a></li>
    <li><a href="#migrating-from-sonarr--radarr-or-existing-disks">Migrating from Sonarr / Radarr or Existing Disks</a></li>
    <li><a href="#development--verification">Development &amp; Verification</a></li>
    <li><a href="#documentation">Documentation</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#-buy-me-a-coffee">Buy Me a Coffee</a></li>
  </ol>
</details>

---

## Overview

**Flasharr v3.0.0 (Final Form)** collapses an entire 7-container home-media stack into **one pure-Rust binary (`flasharr`) and one Svelte 5 Cyber-Dark Elite web UI inside a single Docker container**.

Instead of gluing together external Sonarr, Radarr, Prowlarr, Bazarr, Unpackerr, and qBittorrent services over fragile loopback shims, Flasharr runs the entire acquisition, library, indexing, extraction, stream-probing, and subtitle pipeline natively in-process:

- ⚡ **Line-Speed Multi-Segment HTTP + Native BitTorrent:** 1..16 Range workers with `FSRG` `.segrecord` crash-resume for Fshare VIP, TorBox cached debrid, and direct HTTP/DDL hosting — paired with embedded `librqbit` v9.1.0 BitTorrent.
- 🎬 **Embedded Radarr-lite & Sonarr-lite:** 15-table `STRICT` SQLite catalog with automated **`Fshare VIP → TorBox → Direct HTTP → Native BitTorrent`** acquisition priority, `Vietnamese VIP Preferred` (`VietDub`/`VietSub`/DV/HDR) quality profiles, safe edition upgrades, and 5 background `TaskSupervisor` automation loops.
- 🔎 **Embedded Prowlarr-lite & 5 Public Trackers:** Direct Torznab/Newznab/RSS feeds, a 6,178-folder Fshare FTS5 catalog, Stremio addons, built-in `Nyaa`, `SubsPlease`, `YTS`, `EZTV`, and `1337x` adapters, plus optional Prowlarr sync.
- 📦 **Embedded Unpackerr-lite, Zero-`ffprobe` MediaProbe & Bazarr-lite (`VI`/`EN`):** Pure-Rust `.zip` and stored RAR4/RAR5 extraction, `<1 ms` Matroska (`EBML`) & MP4 (`ISO-BMFF`) track header verification, and automatic Vietnamese + English `.srt`/`.ass` sidecar subtitle fetching.
- 🔐 **Jellyfin / Emby Refresh & M10 Reverse-Proxy SSO:** Non-destructive downstream media-server notifications and CIDR-verified Authelia / Authentik `Remote-User` SSO alongside local sessions and header API keys.
- 🪶 **Tiny Footprint, Zero Polling:** ~30 MB idle RAM, single multiplexed `/api/ws` delta socket per browser tab with sequence-numbered replay.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Embedded Final Form Architecture

```text
┌───────────────────────────────────────────────────────────────────────────────┐
│                         Flasharr Single Container (:8484)                     │
│                                                                               │
│  ┌─────────────────────────────────────────────────────────────────────────┐  │
│  │  Svelte 5 Cyber-Dark Elite SPA  (/app/static) + Multiplexed /api/ws     │  │
│  └───────────────────────────────────┬─────────────────────────────────────┘  │
│                                      ▼                                        │
│  ┌─────────────────────────────────────────────────────────────────────────┐  │
│  │  Embedded Prowlarr-lite & Search Fan-Out                                │  │
│  │  • Fshare 6,178-Folder FTS5 Catalog   • Direct Torznab / Newznab / RSS  │  │
│  │  • Nyaa · SubsPlease · YTS · EZTV · 1337x   • Stremio · Optional Prowlarr│ │
│  └───────────────────────────────────┬─────────────────────────────────────┘  │
│                                      ▼                                        │
│  ┌─────────────────────────────────────────────────────────────────────────┐  │
│  │  Embedded Radarr-lite & Sonarr-lite (15 STRICT SQLite Tables)           │  │
│  │  • Priority: Fshare VIP -> TorBox Debrid -> Direct HTTP -> BitTorrent   │  │
│  │  • Quality Judge: VietDub / VietSub / DV / HDR10+ / AV1 / HEVC / Atmos  │  │
│  │  • 5 TaskSupervisor Loops + 1-Click *arr Migrator + Disk Folder Scanner │  │
│  └───────────────────────────────────┬─────────────────────────────────────┘  │
│                                      ▼                                        │
│  ┌───────────────────────────────────┬─────────────────────────────────────┐  │
│  │  Segmented HTTP Engine (1..16x)   │  Native BitTorrent Engine           │  │
│  │  • Fshare VIP · TorBox · HTTP/DDL │  • Embedded librqbit v9.1.0         │  │
│  │  • FSRG .segrecord crash-resume   │  • Seed-safe Hardlink / Copy import │  │
│  └─────────────────┬─────────────────┴──────────────────┬──────────────────┘  │
│                    └─────────────────┬──────────────────┘                     │
│                                      ▼                                        │
│  ┌─────────────────────────────────────────────────────────────────────────┐  │
│  │  Post-Download Pipeline                                                 │  │
│  │  1. Unpackerr-lite (.zip + stored RAR4/RAR5, zip-bomb & CRC32 guards)   │  │
│  │  2. Zero-ffprobe MediaProbe (<1 ms MKV EBML & MP4 ISO-BMFF track check) │  │
│  │  3. Library Placement & Safe Upgrade Swap (/movies, /tv)                │  │
│  │  4. Bazarr-lite VI/EN Subtitles (OpenSubtitles, Subdl, zero-key Podnapisi)│
│  │  5. Jellyfin / Emby Targeted Refresh Webhooks (path_from -> path_to)    │  │
│  └─────────────────────────────────────────────────────────────────────────┘  │
└───────────────────────────────────────────────────────────────────────────────┘
```

### 1. Dual Embedded Download Engines (`flasharr-engine`)

- **Multi-Segment HTTP Range Engine:** Fetches files across `1..16` concurrent HTTP `Range` workers with dynamic work-stealing range splits (`max_reassign_kib`), token-bucket bandwidth throttling (`speed_limit_kib`), and sliding-window `eta_seconds`. Progress is checkpointed to an `FSRG` binary `<file>.segrecord` sidecar so interrupted transfers resume cleanly across container restarts. Powers **Fshare VIP**, **TorBox cached debrid**, and **direct HTTP/DDL hosting** (`http_host`).
- **Embedded Native BitTorrent (`librqbit` v9.1.0):** Downloads magnets and `.torrent` payloads in pure Rust without external qBittorrent or aria2 processes. Completed single-file and multi-file torrents perform automatic output discovery and use seed-safe **`Hardlink` or `Copy`** placement (never destructive `Move` on active torrents).

### 2. Embedded Radarr-lite & Sonarr-lite (`flasharr-core` + `flasharr-store`)

- **15-Table `STRICT` SQLite Catalog (`0006_embedded_arr.sql`):** Stores root folders, quality profiles, delay profiles, tags, TMDB collections, movies, series, seasons, episode records, media files, wanted jobs, RSS deduplication keys, release history, blocklist entries, and subtitle records in WAL mode.
- **Deterministic Source & Edition Judge:** Enforces **`Fshare VIP → TorBox Cached Debrid → Direct HTTP → Native BitTorrent`** fallback plans while maintaining a single best edition per movie or episode. Ships seeded with `Standard 1080p`, `Ultra-HD 4K`, and **`Vietnamese VIP Preferred`** (`VietDub` `+100`, `VietSub` `+80`, Dolby Vision `+50`, `HDR10+` `+35`, `HDR` `+30`, Atmos `+15`, `AV1`/`HEVC` `+10`), cutoff gating, and atomic upgrade file replacement.
- **5 Supervised Background Automation Loops (`TaskSupervisor`):**
  1. `embedded-arr-gates` (`60s`) — evaluates delay-profile hold timers and dispatches ready grabs.
  2. `embedded-arr-rss` (`15m` + instant Fshare `catalog-sync` FTS5 delta hook) — matches newly indexed Fshare files and Torznab/Anime RSS items against monitored titles immediately.
  3. `embedded-arr-wanted` (`30m`) — runs staggered missing and cutoff-unmet searches with retry backoff.
  4. `embedded-arr-events` (zero-poll `EventBus` subscriber) — handles acquisition failure blocklisting, immediate next-candidate failover, and post-import subtitle + media-server triggers.
  5. `embedded-arr-refresh` (`12h` / `24h`) — refreshes TMDB/TVDB metadata, upcoming air dates, and on-disk file presence.
- **1-Click Legacy \*arr Migration & Disk Scanner:** Import live Sonarr v3 / Radarr v3 libraries (`POST /api/library/migrate/arr/preview` and `POST /api/library/migrate/arr`) with container path remapping, or adopt existing `/movies` and `/tv` trees directly from disk (`POST /api/library/scan`).

### 3. Embedded Prowlarr-lite & 5 Zero-Prowlarr Public Trackers (`flasharr-providers`)

- **Direct Torznab / Newznab & RSS (`torznab`):** Queries standard XML/RSS indexers directly with per-host rate pacing, circuit-breaking, and DNS-pinned SSRF protection (`net_guard::fetch_checked`).
- **Fshare 6,178-Folder FTS5 Catalog (`fshare-catalog`):** Ships with the curated `fshare_folder_list.txt` bundle (`6,178` folders), nightly incremental crawling, manual `.txt`/URL batch import, and sub-millisecond SQLite FTS5 search.
- **5 Built-in Public Trackers:** Zero-Prowlarr adapters for **`Nyaa`** (`nyaa`), **`SubsPlease`** (`subsplease`), **`YTS`** (`yts`), **`EZTV`** (`eztv`), and **`1337x`** (`x1337`), alongside **Stremio** addons (`stremio`) and optional **Prowlarr** server sync (`prowlarr`).

### 4. Embedded Unpackerr-lite, Zero-`ffprobe` MediaProbe & Bazarr-lite (`VI`/`EN` Subtitles)

- **Unpackerr-lite (`server/src/infra/unpack.rs`):** Pure-Rust pre-placement extraction of `.zip`, stored RAR4, and multi-volume stored RAR5 archives into `<dir>/.unpacked/` with zip-slip path validation, 100 GiB / 100:1 zip-bomb quotas, disguised-executable rejection, IEEE CRC32 checks, and idempotent `.complete` markers.
- **Zero-`ffprobe` MediaProbe (`core/src/domain/media_probe`):** `<1 ms` pure-Rust Matroska (`EBML`) and MP4 (`ISO-BMFF`) header parser that extracts video codec/resolution/HDR hints, audio codecs/channels/languages, and embedded subtitle tracks while rejecting fake or executable payloads (`MZ`/`ELF`/Mach-O/script headers).
- **Bazarr-lite (`VI`/`EN` Subtitles):** Checks `MediaProbe` embedded tracks first (skipping external downloads when required `vi` or `en` tracks are already muxed in) and automatically or interactively searches, scores, and writes `.vi.srt` / `.en.srt` / `.ass` sidecars via **`OpenSubtitles`**, **`Subdl`**, and zero-key **`Podnapisi`**.

### 5. Downstream Jellyfin / Emby Refresh & M10 Trusted Reverse-Proxy SSO

- **Jellyfin & Emby Notifiers (`jellyfin`, `emby`):** Sends targeted, non-destructive `/Library/Media/Updated` and `/Items/{id}/Refresh` webhooks after imports and upgrades with configurable `path_from → path_to` volume translation.
- **M10 Authentication & Authelia SSO (`ADR-0015`):** Supports `FLASHARR_AUTH_MODE=builtin` (default local `flasharr_session` cookie + `X-Api-Key` / `Authorization: Bearer` headers), `trusted_proxy` (CIDR-verified `Remote-User` or custom `FLASHARR_PROXY_USER_HEADER`), and `hybrid` (accepting both SSO and local credentials/API keys). Fail-closed zero-spoof checks validate the direct TCP peer IP against `FLASHARR_TRUSTED_PROXIES` and never trust `X-Forwarded-For` for peer identity.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Built With

[![Rust][Rust-badge]][Rust-url]
[![SvelteKit][Svelte-badge]][Svelte-url]
[![SQLite][SQLite-badge]][SQLite-url]
[![Docker][Docker-badge]][Docker-url]
[![TypeScript][TypeScript-badge]][TypeScript-url]

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Quick Start (Single Container)

Flasharr runs as **one container** with persistent `/appData` state and a unified `/data` volume (`/data/downloads`, `/data/movies`, `/data/tv`). No external \*arr or torrent client containers are needed.

### Docker Compose (`docker-compose.yml`)

```yaml
services:
  flasharr:
    image: ghcr.io/duytran1406/flasharr:latest
    container_name: flasharr
    restart: unless-stopped
    ports:
      - "8484:8484"
    volumes:
      - ./appData:/appData
      - ./data:/data
    environment:
      - FLASHARR_APPDATA_DIR=/appData
      - FLASHARR_PORT=8484
      - FLASHARR_AUTH_MODE=builtin
      - PUID=911
      - PGID=911
      - UMASK=002
      - RUST_LOG=info,tower_http=info
```

Start the stack:

```bash
docker compose up -d
```

Open `http://localhost:8484` and complete the **Setup Wizard**:
1. Create your administrator account (and save the one-time API key if you automate Flasharr externally).
2. Add your **Fshare VIP** account, optional **TorBox** key, and **TMDB / TVDB** metadata keys (or enable built-in public trackers & zero-key Podnapisi subtitles).
3. Point your Download Root (`/data/downloads`) and Library Roots (`/data/movies` and `/data/tv`) on the shared `/data` mount so native BitTorrent hardlinks are instant and zero-copy.
4. Optionally load the bundled **6,178-folder Fshare catalog** in **Settings → Sources**.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Configuration & Environment Variables

| Variable | Default | Description |
| --- | --- | --- |
| `FLASHARR_PORT` | `8484` | TCP port the HTTP + WebSocket server listens on (`1..=65535`) |
| `FLASHARR_APPDATA_DIR` | `/appData` (`./appData` local) | Persistent directory for SQLite WAL DB, AES-256-GCM secret key, and logs |
| `FLASHARR_STATIC_DIR` | `/app/static` | Path to compiled SvelteKit SPA static assets |
| `FLASHARR_AUTH_MODE` | `builtin` | `builtin` (cookie + API key), `trusted_proxy` (SSO header only), or `hybrid` (both) |
| `FLASHARR_PROXY_USER_HEADER` | `Remote-User` | Reverse-proxy username header trusted in `trusted_proxy` / `hybrid` mode |
| `FLASHARR_TRUSTED_PROXIES` | *(empty — fail-closed)* | Comma-separated IPv4/IPv6 addresses or CIDRs (e.g. `172.18.0.0/16,::1/128`) |
| `FLASHARR_CORS_ORIGINS` | *(empty — same-origin)* | Comma-separated `http(s)://host[:port]` origins allowed cross-site API & WS access |
| `FLASHARR_COOKIE_SECURE` | `false` | Force `Secure` attribute on `flasharr_session` cookies over plain HTTP |
| `PUID` / `PGID` | `911` / `911` | Container runtime user and group ID applied by `docker-entrypoint.sh` |
| `UMASK` | `002` | File creation mask for group-writable media directories |
| `FLASHARR_RUN_AS_ROOT` | `false` | Skip `gosu` privilege drop on locked-down hosts |
| `RUST_LOG` | `flasharr=info,tower_http=info` | Structured `tracing` filter expression |

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Migrating from Sonarr / Radarr or Existing Disks

Already have an existing media library or running \*arr containers?

1. **1-Click Sonarr / Radarr Migration (`Settings → Migration`):**
   Enter your legacy Sonarr v3 or Radarr v3 URL, API key, and optional container-to-Flasharr path mapping (`from → to`). Preview counts dry-run first (`POST /api/library/migrate/arr/preview`), then import root folders, quality profiles, monitored movies/series/episodes, and linked files in one click (`POST /api/library/migrate/arr`) — after which you can shut down your old Sonarr/Radarr containers.
2. **Existing-Disk Folder Adoption (`Settings → Migration` / `Arr Settings`):**
   Point Flasharr at existing `/media/movies` and `/media/tv` directories and trigger a disk scan (`POST /api/library/scan`). Flasharr parses release names, probes container headers via `MediaProbe`, links existing `.srt`/`.ass` sidecars, and adopts matched titles automatically.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Development & Verification

### Workspace Layout

- `backend/` — 5-crate hexagonal Cargo workspace (`flasharr-core`, `flasharr-store`, `flasharr-engine`, `flasharr-providers`, `flasharr-server`).
- `core-ui/` — `@media-set/core-ui` shared **Cyber-Dark Elite** design tokens (`tokens.css`) and primitives.
- `frontend/` — Svelte 5 + SvelteKit static SPA (`client.ts` sole HTTP gateway, `socket.ts` sole `/api/ws` gateway, `generated/` `ts-rs` bindings).
- `scripts/` — CI quality gate (`check-all.sh`), architecture boundary guard (`check-architecture.sh`), `ts-rs` codegen (`generate-api-types.sh`), and live binary E2E suite (`e2e/final-form-e2e.mjs`).

### Local Setup & Quality Gates

```bash
# 1. Install shared UI kit & frontend dependencies once
(cd core-ui && npm ci) && (cd frontend && npm ci)

# 2. Run the full CI gate (rustfmt, clippy -D warnings, cargo test, ts-rs check,
#    architecture guard, svelte-check, eslint/prettier, frontend build, vitest)
scripts/check-all.sh --frontend

# 3. Run architecture & deleted-subsystem boundary guards standalone
scripts/check-architecture.sh
scripts/check-architecture.test.sh

# 4. Regenerate TypeScript DTO bindings after editing backend/crates/server/src/http/dto/*
scripts/generate-api-types.sh

# 5. Run the live compiled-binary Final Form E2E suite (HTTP + /api/ws + filesystem)
node scripts/e2e/final-form-e2e.mjs
```

### Running Locally in Dev Mode

```bash
# Terminal 1: start the Rust server on :8484
cd backend && cargo run -p flasharr-server --bin flasharr

# Terminal 2: start Vite dev server (proxies /api and /api/ws to localhost:8484)
cd frontend && npm run dev
```

### Codebase Intelligence (`.codemaps/` Graphify & CocoIndex CLIs)

When working with local `.codemaps/` architectural graphs and Tree-sitter FTS5 indexes:

```bash
# Refresh Graphify AST + Leiden knowledge graph and query callers / crate DAG / hubs
.codemaps/graphify/update_graph.sh
.codemaps/graphify/query_graph.py stats
.codemaps/graphify/query_graph.py crates
.codemaps/graphify/query_graph.py callers fetch_checked --depth 2

# Refresh CocoIndex Tree-sitter + SQLite FTS5 map and query routes / symbols / chunks
.codemaps/cocoindex/update_index.sh
.codemaps/cocoindex/query_map.py stats
.codemaps/cocoindex/query_map.py routes --branch current --subsystem backend
.codemaps/cocoindex/query_map.py search "EmbeddedLibraryManager" --subsystem backend
```

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Documentation

| Document | Description |
| --- | --- |
| 🔧 [API Reference](docs/api-reference.md) | Complete `/api/*` REST reference, M10 auth modes, and error codes |
| 📡 [WebSocket Protocol](docs/websocket-protocol.md) | Multiplexed `/api/ws` topic, sequence replay, `resync`, and event schemas |
| 🧭 [CLAUDE.md](CLAUDE.md) | Developer architecture guide, 5-crate boundaries, and CI guard rails |
| 🎨 [PRODUCT.md](PRODUCT.md) | Product positioning, capabilities, and Cyber-Dark Elite brand commitments |

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## Contributing

Contributions are welcome!

1. Fork the repository
2. Create a feature branch (`git checkout -b feat/amazing-feature`)
3. Run `scripts/check-all.sh --frontend` and ensure zero warnings or guard violations
4. Commit using [Conventional Commits](https://www.conventionalcommits.org/) (`feat(core): ...`, `fix(ui): ...`, `docs: ...`)
5. Open a Pull Request

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## License

Distributed under the MIT License. See [LICENSE](LICENSE) for more information.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

---

## ☕ Buy Me a Coffee

If you find Flasharr useful, consider buying me a coffee! Scan the QR code below:

<div align="center">
  <img src="docs/images/buy-me-a-coffee.png" alt="Buy me a Coffee QR Code" width="250">
  <br />
  <sub>Thank you for your support! 🙏</sub>
</div>

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<!-- MARKDOWN LINKS & IMAGES -->

[Rust-badge]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[Rust-url]: https://www.rust-lang.org/
[Svelte-badge]: https://img.shields.io/badge/Svelte_5-FF3E00?style=for-the-badge&logo=svelte&logoColor=white
[Svelte-url]: https://svelte.dev/
[SQLite-badge]: https://img.shields.io/badge/SQLite-003B57?style=for-the-badge&logo=sqlite&logoColor=white
[SQLite-url]: https://www.sqlite.org/
[Docker-badge]: https://img.shields.io/badge/Docker-2496ED?style=for-the-badge&logo=docker&logoColor=white
[Docker-url]: https://www.docker.com/
[TypeScript-badge]: https://img.shields.io/badge/TypeScript-3178C6?style=for-the-badge&logo=typescript&logoColor=white
[TypeScript-url]: https://www.typescriptlang.org/
