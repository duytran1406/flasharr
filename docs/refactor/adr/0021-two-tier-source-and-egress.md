# ADR-0021: Two-Tier Source Contract, Split-Tunnel Egress & Transport Resilience

- **Status:** Accepted
- **Date:** 2027-01-02
- **Related:** ADR-0001 (crate boundaries), ADR-0008 (ports), ADR-0014 (search without wall-clock limit), ADR-0018 (unified downloader)

## Context

Flasharr v3 consolidates media request/discovery, embedded Sonarr-lite/Radarr-lite, indexing, HTTP/BitTorrent downloading, subtitle management, and Dubarr AI dubbing orchestration into a single Rust container. A future standalone Media Server + Player application (both backend and frontend) is planned to handle playback, streaming proxies, watch-state, and multi-user sessions.

Reviewing `moviebox-stremio-addon` highlighted several transport resilience patterns worth adopting directly inside Flasharr — without turning Flasharr into a streaming media server or coupling it to fragile scrapers.

## Decision

### 1. Strict Two-Tier Boundary

- **Flasharr (Control Plane):**
  - Owns discovery/request, embedded `*arr` library, indexers, acquisition/downloading, subtitles/Dubarr orchestration, encrypted credentials, and the Server-to-Server (S2S) source lookup & materialize contract.
  - **Explicitly excluded from Flasharr:** video/audio byte streaming proxy, RAM ring-buffer `/play|/hls|/dash`, watch-state / `playback_progress`, multi-user playback, Jellyfin `.strm` bridge, transcoding, and Stremio addon server routes.
- **Future Media Server + Player (Playback Plane):**
  - Owns playback sessions, RAM ring-buffer/HLS/DASH proxying, HMAC playback tokens, watch-state/continue watching, multi-user profiles, and client UI.

### 2. IP-Bound & Geo-Routing Matrix (V3 Non-Fshare Priority)

| Source Group | IP-Bound / Geo Behavior | Target Egress |
| :--- | :--- | :--- |
| Local Library (`/data/media`) | Filesystem read; no IP binding | N/A |
| TorBox (primary V3 Debrid) | Edge CDN region follows API caller IP | `Direct` (residential WAN IP for APAC/SG edge) |
| Generic Debrid (`http_host`: Real-Debrid/AllDebrid) | Strict IP binding; VPN IPs frequently blocked | `Direct` (same egress as Media Server) |
| Stremio Debrid Addons | Final CDN inherits Debrid IP/geo rules | `Direct` |
| Stremio HTTP/HLS Addons & Direct Scrapers | Often IP-bound + Header-bound + WAF-filtered | `Direct` |
| BitTorrent / Public Trackers (`Nyaa`, `1337x`, `YTS`, `EZTV`, `SubsPlease`) | Hide P2P IP & bypass ISP blocks | `VpnProxy` (`gluetun`) |

### 3. Split-Tunnel Egress & Transport Profiles

- **API Profile (`TransportMode::ApiH2`):** HTTP/2 persistent keep-alive with `tcp_nodelay(true)` and adaptive H2 windows for API/metadata/manifest calls.
- **Range Stream Profile (`TransportMode::RangeHttp1`):** `http1_only()` + `tcp_nodelay(true)` for parallel multi-segment HTTP Range workers in `flasharr-engine` so each worker owns an independent TCP congestion window.
- **Anti-DNS-Rebinding (`AntiRebindResolver`):** Custom `reqwest::dns::Resolve` guarding against SSRF/DNS rebinding via `is_disallowed_ip`, with explicit `DnsGuardPolicy::AllowOrigins` for homelab LAN services (Dubarr, Jellyfin, qBittorrent, Prowlarr).
- **Split-Tunnel Egress (`EgressRoute`):**
  - `EgressRoute::Direct` (default) for Debrid, Stremio, metadata, subtitles, and LAN services.
  - `EgressRoute::VpnProxy` / `EgressRoute::EnvVpnProxy` using `FLASHARR_VPN_PROXY_URL` (e.g. `http://gluetun:8888` or `socks5h://gluetun:1080`) for public trackers when configured.
  - Backward-compatible: when `FLASHARR_VPN_PROXY_URL` is unset, behavior matches existing single-egress deployments.
  - Multi-node fallback: `MaterializeRequest.egress_proxy_url` is reserved in the S2S contract for future deployments where Flasharr and Media Server reside on different WAN IPs.

### 4. Resilience & Telemetry

- Per-provider and per-host circuit breakers (`ProviderTelemetryRegistry`):
  - Trip immediately on HTTP `401`, `403`, or `429`.
  - Trip after 2 consecutive timeout/`5xx`/transport failures (default 60 s cooldown).
  - Clean `404` / empty catalog misses do NOT trip the breaker.
  - Tracks rolling `p50_ms` / `p95_ms` latency, `hit_rate`, and error counts.
- EWMA latency `HostPool` with exponential cooldown backoff (`5s / 15s / 45s / 120s`) and hedged failover for multi-mirror hosts.
- Surfaced via `GET /api/system/doctor` and authenticated `GET /api/system/telemetry` (`GET /api/health` remains strictly 4 fields for liveness).

### 5. S2S Get-Source & Materialize Contract

- Adds `Locator::Stream { url, format, is_hls, is_dash, required_headers, ip_bound }` cleanly separated from `Locator::HostedFile` and `Locator::Torrent`. Acquisition planners reject `Locator::Stream` explicitly.
- Extends `StremioSource` to emit `Locator::Stream` for non-Debrid HTTP/HLS/DASH streams (including sanitized `behaviorHints.proxyHeaders.request`).
- Adds `SourceLookupService` (pure domain/ports in `flasharr-core`, completely separate from Acquisition Smart Search so ADR-0014 remains intact):
  - `GET /api/sources/lookup` (authenticated): returns ranked `SourceDescriptor` items (`Local` with MediaProbe & sidecar subtitles, `DebridCached`, `HttpStream`, `HostedFile`) with `ip_affinity`, `ip_bound`, and opaque `materialize_id` (no raw remote secret URLs). Supports `mode=fast` (soft-grace early exit) and `mode=full`, per-key request coalescing, and short-TTL descriptor caching.
  - `POST /api/sources/materialize` (authenticated S2S): exchanges `materialize_id` or `refresh_handle` for a fresh `MaterializedSource` containing `url`, `required_headers`, `expires_at_unix`, `ip_bound`, `egress_tag`, and `refresh_handle`.

## Consequences

- Flasharr stays lean on LXC 112 (no media byte proxying or ring-buffer RAM growth).
- Existing Acquisition pipeline, Dubarr v8, Embedded `*arr`, and Jellyfin notifier remain untouched and compatible.
- The future Media Server + Player can integrate cleanly against two stable authenticated S2S endpoints from day one.
