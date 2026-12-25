# Flasharr MCP Server (`scripts/mcp/flasharr-mcp.mjs`)

Zero-dependency Node 20/22 **Model Context Protocol (MCP)** Stdio server for **Flasharr v3**, combining live runtime diagnostics against any Flasharr URL with offline full-stack Rust + Svelte 5 vibecoding guardrails.

## Why Standalone Stdio (vs. In-Binary `/api/mcp`)

- **Stays online during compilation errors & server restarts:** Offline contract, design-token, and fast guardrail checks keep working while `cargo build` is broken or the local binary is stopped.
- **Zero production attack surface:** No agent endpoint is exposed on internet/LAN-facing Flasharr containers, and every live tool accepts a per-call `base_url` override to switch between local dev (`http://127.0.0.1:8484`) and remote staging (`http://192.168.1.112:8686`).

---

## Configuration

### 1. Antigravity (`~/.gemini/config/mcp_config.json`)

```json
{
  "mcpServers": {
    "flasharr": {
      "command": "/usr/local/bin/node",
      "args": [
        "/home/queen/agent-workspace/flasharr/scripts/mcp/flasharr-mcp.mjs"
      ],
      "env": {
        "FLASHARR_MCP_URL": "http://192.168.1.112:8686",
        "FLASHARR_MCP_API_KEY": "<your-x-api-key>",
        "FLASHARR_MCP_REPO_ROOT": "/home/queen/agent-workspace/flasharr",
        "FLASHARR_MCP_ALLOW_ACTIONS": "false",
        "FLASHARR_MCP_PROTECTED_HOSTS": "192.168.1.112:8484"
      }
    }
  }
}
```

### 2. Project Local Config (`.mcp.json` — gitignored)

Copy `.mcp.example.json` to `.mcp.json` and set `FLASHARR_MCP_URL` and `FLASHARR_MCP_API_KEY` (generated in Flasharr **Settings -> Account -> API Key**). API keys are sent strictly via the `X-Api-Key` header (`ADR-0015`), never in query strings.

---

## Available MCP Tools (15)

### Live Read-Only Health Monitoring & Diagnostics (Enabled by Default)
1. **`flasharr_health_monitor`** — Unified incident triage report correlating `/api/health` latency, `/api/system/doctor` (optional `live: true`), storage, providers, download slot utilization & suspected stalls (with optional two-point `sample_window_ms` byte-delta check), error clusters, `WARN/ERROR` log hotspots, catalog sync, embedded `*arr` health/tasks, and Dubarr V2 health into ranked `incidents[]`.
2. **`flasharr_doctor`** — Queries `/api/health`, `/api/capabilities`, `/api/setup/status`, `/api/system/doctor` (supports `live: true` active probes), and `/api/system/storage`, plus `latency_ms` and compact `triage` (unhealthy providers, Dubarr V2, catalog sync). Gracefully degrades to public checks when unauthenticated.
3. **`flasharr_logs_query`** — Queries the in-memory `tracing` ring buffer (`/api/system/logs`) with `level`, `search`, `exclude_search`, `since_minutes`, `target_prefix`, `compact`, and normalized `top_patterns` hotspot grouping.
4. **`flasharr_ws_replay`** — Connects to `GET /api/ws` over RFC 6455 (`ws://` or `wss://`, supporting custom CA bundles via `FLASHARR_MCP_TLS_CA_FILE`), subscribes to canonical topics (`acquisition`, `settings`, `provider`, `system`, `dubbing`, `search:<id>`) with `after` sequence cursor replay or `live_only: true` head streaming, optional `event_kind` filtering, answers heartbeats, and returns sequenced delta events.
5. **`flasharr_library_debug`** — Inspects embedded Radarr-lite/Sonarr-lite across both `radarr` and `sonarr` (`overview`, `movies`, `series`, `wanted`, `history_blocklist`, `profiles` + TRaSH Guides presets, `tv_resolve` for ADR-0016 TMDB↔TVDB mapping, and `incomplete_collections`, with optional `library` filter).
6. **`flasharr_search_explain`** — Explains HolyArrs P0.3 `"Why Chosen / Why Rejected"` release scoring verdicts (`GET /api/searches/:id/verdicts`) for an existing `search_id` or an ephemeral search session over `/api/searches` + `/api/ws` (supports `force_refresh`, `only_rejected`, and reports warm `cache_status`; blocked on `FLASHARR_MCP_PROTECTED_HOSTS`).
7. **`flasharr_acquisitions_inspect`** — Inspects multi-segment HTTP & BitTorrent transfers (`/api/acquisitions`) with `cursor`, `only_problems`, `stall_threshold_secs`, slot utilization, suspected stalls, grouped `error_clusters`, provider breakdown, and active BitTorrent seeding ratio telemetry.
8. **`flasharr_plugin_probe`** — Inspects compiled plugin descriptors & `ports` (`/api/plugins`), configured instances (`/api/plugin-instances`, boolean `{name, set}` secret states only), and live provider health (`/api/providers/status`) with optional `live_check: true`, `only_unhealthy: true`, and `health_summary`.
9. **`flasharr_dubbing_debug`** — Inspects Dubarr V2 BFF (`/api/dubbing/*`): sanitized settings (never plaintext `DUBBING_API_KEY`), health/credits, batches, batch details, job cues & summarized review exceptions (`UNKNOWN`/`ambiguous`/`overlap`/`cps`), voice catalog, and scope roster/mappings/glossary/casting profiles.
10. **`flasharr_config_inspect`** — Inspects runtime settings (`/api/settings/{general,downloads,library,dubbing,outside_lists}`), Fshare catalog sync status & sources (`/api/catalog/sync-status`, `/api/catalog/sources`), and per-file subtitle/audio tracks (`/api/subtitles/file/:file_id`).

### Offline Local-Repo Vibecoding & Guardrails (Enabled by Default)
11. **`flasharr_api_contract`** — Parses `backend/crates/server/src/http/routes/mod.rs` (all 121+ routes) and `auth_layer.rs`, reads `ts-rs` DTO definitions from `frontend/src/lib/api/generated/*.ts` (with `git show HEAD:...` fallback), and finds frontend `/api/*` call sites.
12. **`flasharr_ui_kit`** — Explores Cyber-Dark Elite `--cui-*` and `--ux-*` bridge tokens from `core-ui/styles/tokens.css`, `@media-set/core-ui` Svelte 5 component `$props()`, `anime.js` v4 transitions/actions, and CSS `color-mix` guardrails.
13. **`flasharr_check_fast`** — Runs allowlisted, strictly non-destructive repo checks (`architecture`, `ts_bindings` via ephemeral `TS_RS_EXPORT_DIR` diff without mutating working-tree files, `frontend_check`, `frontend_lint`, `cargo_check` workspace or single crate) via `execFile` with bounded timeouts.
14. **`flasharr_ui_probe`** — Maps `frontend/src/routes/` and lints all Svelte/TS/CSS files across `frontend/src/` and `core-ui/` for direct `fetch(`, raw `new WebSocket(`, light-mode leaks, and invalid `var(--*)` hex-alpha concatenation, with optional live HTTP SPA shell & `/api/*` JSON 404 verification.

### Gated Safe Actions (Disabled by Default)
15. **`flasharr_safe_action`** — Requires `FLASHARR_MCP_ALLOW_ACTIONS=true` and rejects any host in `FLASHARR_MCP_PROTECTED_HOSTS` (default `192.168.1.112:8484`). Allowlists only non-destructive operational triggers (`run_task`, `catalog_sync`, `library_sync`, `library_scan`, `pause_acquisition`, `resume_acquisition`, `retry_acquisition`, `retry_placement`, `retry_file_import`, `batch_retry_acquisitions`, `test_plugin_instance`, `test_alert_channel`).

---

## Verification

```bash
node scripts/mcp/flasharr-mcp.mjs --self-test
node --test scripts/mcp/flasharr-mcp.test.mjs
scripts/check-architecture.sh
```
