/**
 * Live Flasharr MCP Diagnostic & Safe-Action Tools.
 *
 * Connects to any live Flasharr v3 instance (local dev or remote staging) over
 * HTTP REST and `/api/ws` via `createFlasharrClient`.
 *
 * Default posture: read-only diagnostics. Mutating/task operations in
 * `flasharr_safe_action` require `FLASHARR_MCP_ALLOW_ACTIONS=true`, and ALL non-GET
 * HTTP calls reject hosts listed in `FLASHARR_MCP_PROTECTED_HOSTS` (default `192.168.1.112:8484`).
 */

import { analyzeAcquisitions, summarizeLogPatterns } from './diagnostics.mjs';
import { createMonitorTools } from './tools-monitor.mjs';

const SUPERVISED_TASKS = [
  'air_date_gates',
  'rss_sync',
  'wanted_search',
  'metadata_refresh',
  'library_rescan',
];

const SAFE_ACTIONS = [
  'run_task',
  'catalog_sync',
  'library_sync',
  'library_scan',
  'pause_acquisition',
  'resume_acquisition',
  'retry_acquisition',
  'retry_placement',
  'retry_file_import',
  'batch_retry_acquisitions',
  'test_plugin_instance',
  'test_alert_channel',
];

const CANONICAL_WS_TOPICS = new Set([
  'acquisition',
  'settings',
  'provider',
  'system',
  'dubbing',
]);

function isValidWsTopic(topic) {
  if (typeof topic !== 'string' || !topic.trim()) return false;
  if (CANONICAL_WS_TOPICS.has(topic)) return true;
  return /^search:[A-Za-z0-9._:-]+$/.test(topic);
}

function clampInt(val, fallback, min, max) {
  if (val === undefined || val === null || val === '') return fallback;
  const n = Number(val);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, Math.trunc(n)));
}

function formatApiFailure(res, client, baseUrl) {
  const code = res.json?.error?.code;
  const msg = res.json?.error?.message || res.rawText.slice(0, 300) || `HTTP ${res.status}`;
  let hint = '';
  if (res.status === 401) {
    hint = client.hasConfiguredAuth(baseUrl)
      ? ' Hint: verify FLASHARR_MCP_API_KEY (or session cookie) is valid for this Flasharr instance.'
      : ' Hint: set FLASHARR_MCP_API_KEY (sent via X-Api-Key header) in mcp_config.json / .mcp.json env.';
  } else if (res.status === 404 && code === 'not_found') {
    hint = ' Hint: verify the target instance is running Flasharr v3 with this endpoint.';
  }
  return `HTTP ${res.status}${code ? ` (${code})` : ''}: ${client.scrub(msg)}${hint}`;
}

export function createLiveTools(client) {
  function jsonToolResult(payload, isError = false) {
    const raw = typeof payload === 'string' ? payload : JSON.stringify(payload, null, 2);
    return {
      content: [
        {
          type: 'text',
          text: client.scrub(raw),
        },
      ],
      ...(isError ? { isError: true } : {}),
    };
  }

  /**
   * Fans out a per-instance `/api/arr/config/*` `GET` call across requested embedded
   * *arr libraries (`radarr` and/or `sonarr`), tagging each item with `library` and
   * falling back to an unscoped call if an older/mock endpoint ignores `?library=`.
   */
  async function fetchPerLibraryConfig(routePath, baseUrl, libraryFilter = 'all') {
    const targetLibs =
      libraryFilter === 'radarr' || libraryFilter === 'sonarr'
        ? [libraryFilter]
        : ['radarr', 'sonarr'];

    const responses = await Promise.all(
      targetLibs.map(async (lib) => ({
        library: lib,
        res: await client.request('GET', routePath, {
          baseUrl,
          query: { library: lib },
        }),
      })),
    );

    const primary = responses[0].res;
    if (!primary.ok && primary.status === 401) {
      return { ok: false, status: 401, errorRes: primary, items: [] };
    }

    const mergedByKey = new Map();
    let anyOk = false;

    for (const { library, res } of responses) {
      if (!res.ok) {
        // 503 unavailable simply means that one of radarr/sonarr isn't active on this deployment.
        continue;
      }
      anyOk = true;
      const rows = Array.isArray(res.json) ? res.json : [];
      for (const row of rows) {
        const dedupeKey =
          row && typeof row === 'object'
            ? `${row.id ?? ''}::${row.path ?? row.name ?? JSON.stringify(row)}`
            : `${library}::${String(row)}`;
        const existing = mergedByKey.get(dedupeKey);
        if (existing) {
          if (Array.isArray(existing.libraries) && !existing.libraries.includes(library)) {
            existing.libraries.push(library);
            if (existing.libraries.length > 1 && existing.library !== 'shared') {
              existing.library = 'shared';
            }
          }
          continue;
        }
        if (row && typeof row === 'object') {
          const explicitLib = Object.prototype.hasOwnProperty.call(row, 'library')
            ? row.library
            : library;
          mergedByKey.set(dedupeKey, {
            ...row,
            library: explicitLib,
            libraries: [explicitLib],
          });
        } else {
          mergedByKey.set(dedupeKey, row);
        }
      }
    }

    if (!anyOk) {
      return { ok: false, status: primary.status, errorRes: primary, items: [] };
    }
    return { ok: true, status: 200, items: [...mergedByKey.values()] };
  }

  return [
    // 1. flasharr_doctor
    {
      name: 'flasharr_doctor',
      description:
        'Runs a comprehensive read-only health & topology diagnostic against a live Flasharr instance: ' +
        'public /api/health (version, commit), /api/capabilities, /api/setup/status, and (when authenticated) ' +
        '/api/system/doctor (SQLite WAL mount safety, hardlink st_dev topology, root write permissions, free space, ' +
        'active BitTorrent seeding, plugin health) plus /api/system/storage.',
      annotations: {
        title: 'Flasharr System Doctor',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          base_url: {
            type: 'string',
            description:
              'Optional Flasharr base URL override (e.g. "http://192.168.1.112:8686" or "http://127.0.0.1:8484"). Defaults to FLASHARR_MCP_URL.',
          },
          only_issues: {
            type: 'boolean',
            description: 'When true, filters doctor checks to warn/fail items only.',
          },
          live: {
            type: 'boolean',
            description:
              'When true, passes ?live=true to /api/system/doctor to actively probe enabled plugins and Dubarr V2.',
          },
          include_runtime: {
            type: 'boolean',
            description:
              'When true (default), also summarizes provider statuses, catalog sync, and Dubarr V2 health into triage.',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const live = Boolean(args.live);
        const includeRuntime = args.include_runtime !== false;
        const [healthRes, capsRes, setupRes, doctorRes, storageRes, providersRes, catalogRes] =
          await Promise.all([
            client.request('GET', '/api/health', { baseUrl, includeAuth: false }),
            client.request('GET', '/api/capabilities', { baseUrl, includeAuth: false }),
            client.request('GET', '/api/setup/status', { baseUrl, includeAuth: false }),
            client.request('GET', '/api/system/doctor', {
              baseUrl,
              query: live ? { live: 'true' } : undefined,
              timeoutMs: live ? 22_000 : 15_000,
            }),
            client.request('GET', '/api/system/storage', { baseUrl }),
            includeRuntime
              ? client.request('GET', '/api/providers/status', { baseUrl })
              : Promise.resolve(null),
            includeRuntime
              ? client.request('GET', '/api/catalog/sync-status', { baseUrl })
              : Promise.resolve(null),
          ]);

        let dubbingTriage = null;
        let dubbingLatencyMs = null;
        const features = Array.isArray(capsRes.json?.features) ? capsRes.json.features : [];
        if (includeRuntime && features.includes('dubbing')) {
          const [dubCfgRes, dubHealthRes] = await Promise.all([
            client.request('GET', '/api/dubbing/settings', { baseUrl }),
            client.request('GET', '/api/dubbing/health', { baseUrl }),
          ]);
          dubbingLatencyMs = dubHealthRes.durationMs ?? null;
          if (dubCfgRes.ok && dubCfgRes.json) {
            dubbingTriage = {
              enabled: Boolean(dubCfgRes.json.enabled),
              url: dubCfgRes.json.url ?? null,
              api_key_set: Boolean(dubCfgRes.json.api_key_set),
              healthy: dubHealthRes.ok ? true : dubHealthRes.status === 401 ? null : false,
              health_status: dubHealthRes.status,
              detail: dubHealthRes.ok
                ? null
                : formatApiFailure(dubHealthRes, client, baseUrl),
            };
          }
        }

        const report = {
          target: baseUrl,
          health: healthRes.ok ? healthRes.json : { error: formatApiFailure(healthRes, client, baseUrl) },
          capabilities: capsRes.ok ? capsRes.json : { error: formatApiFailure(capsRes, client, baseUrl) },
          setup: setupRes.ok ? setupRes.json : { error: formatApiFailure(setupRes, client, baseUrl) },
          authenticated_diagnostics: null,
          storage: null,
          auth_note: null,
          latency_ms: {
            health: healthRes.durationMs ?? null,
            doctor: doctorRes.durationMs ?? null,
            dubbing_health: dubbingLatencyMs,
          },
          triage: null,
        };

        let degradedChecks = [];
        if (doctorRes.ok && doctorRes.json) {
          const checks = Array.isArray(doctorRes.json.checks) ? doctorRes.json.checks : [];
          degradedChecks = checks.filter((c) => c.status !== 'ok');
          report.authenticated_diagnostics = {
            ...doctorRes.json,
            checks: args.only_issues ? degradedChecks : checks,
          };
        } else if (doctorRes.status === 401) {
          report.auth_note =
            'Public endpoints succeeded, but /api/system/doctor and /api/system/storage require authentication. ' +
            'Provide FLASHARR_MCP_API_KEY (X-Api-Key header) to unlock deep filesystem, hardlink, and provider checks.';
        } else {
          report.authenticated_diagnostics = {
            error: formatApiFailure(doctorRes, client, baseUrl),
          };
        }

        if (storageRes.ok && storageRes.json) {
          report.storage = storageRes.json;
        } else if (storageRes.status !== 401) {
          report.storage = { error: formatApiFailure(storageRes, client, baseUrl) };
        }

        if (includeRuntime) {
          const unhealthyProviders =
            providersRes && providersRes.ok && Array.isArray(providersRes.json)
              ? providersRes.json
                  .filter(
                    (p) => p && p.enabled !== false && p.last_check && p.last_check.healthy === false,
                  )
                  .map((p) => ({
                    instance_id: p.instance_id,
                    plugin: p.plugin,
                    name: p.name,
                    message: p.last_check.message,
                    latency_ms: p.last_check.latency_ms ?? null,
                  }))
              : [];
          report.triage = {
            overall_status: !healthRes.ok
              ? 'unreachable'
              : doctorRes.ok
                ? doctorRes.json?.overall_status ?? 'unknown'
                : 'public_only',
            live_probe_used: live,
            degraded_checks: degradedChecks.map((c) => ({
              id: c.id,
              status: c.status,
              title: c.title,
              message: c.message,
            })),
            unhealthy_providers: unhealthyProviders,
            dubbing: dubbingTriage,
            catalog_sync: catalogRes && catalogRes.ok ? catalogRes.json : null,
          };
        }

        return jsonToolResult(report, !healthRes.ok);
      },
    },

    // 2. flasharr_logs_query
    {
      name: 'flasharr_logs_query',
      description:
        'Queries the live Flasharr in-memory tracing log ring buffer (GET /api/system/logs) with severity filtering, ' +
        'substring search, and optional Rust crate/target prefix filtering. All entries are server-side credential-scrubbed.',
      annotations: {
        title: 'Flasharr Logs Query',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          base_url: {
            type: 'string',
            description: 'Optional Flasharr base URL override.',
          },
          level: {
            type: 'string',
            enum: ['ALL', 'ERROR', 'WARN', 'INFO', 'DEBUG'],
            description: 'Minimum log severity (default: ALL).',
          },
          search: {
            type: 'string',
            description: 'Case-insensitive substring search across log messages and targets.',
          },
          target_prefix: {
            type: 'string',
            description:
              'Optional Rust tracing target prefix filter (e.g. "flasharr_engine", "flasharr_providers::fshare").',
          },
          limit: {
            type: 'integer',
            minimum: 1,
            maximum: 500,
            description: 'Maximum entries to fetch from server (1..500, default 100).',
          },
          exclude_search: {
            type: 'string',
            description: 'Optional case-insensitive substring to exclude from message/target.',
          },
          since_minutes: {
            type: 'integer',
            minimum: 1,
            maximum: 1440,
            description: 'Optional filter returning only entries newer than N minutes ago (1..1440).',
          },
          compact: {
            type: 'boolean',
            description:
              'When true, caps returned raw entries to the latest 20 while still computing counts and top_patterns across the full fetched slice.',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const level = args.level ? String(args.level).toUpperCase() : 'ALL';
        const limit = clampInt(args.limit, 100, 1, 500);
        const res = await client.request('GET', '/api/system/logs', {
          baseUrl,
          query: {
            level: level === 'ALL' ? undefined : level,
            search: args.search ? String(args.search) : undefined,
            limit,
          },
        });
        if (!res.ok) {
          return jsonToolResult(
            { target: baseUrl, error: formatApiFailure(res, client, baseUrl) },
            true,
          );
        }

        let entries = Array.isArray(res.json) ? res.json : [];
        if (args.target_prefix) {
          const prefix = String(args.target_prefix).trim().toLowerCase();
          entries = entries.filter((item) =>
            String(item.target || '')
              .toLowerCase()
              .startsWith(prefix),
          );
        }
        if (args.exclude_search) {
          const excl = String(args.exclude_search).trim().toLowerCase();
          if (excl) {
            entries = entries.filter((item) => {
              const hay = `${item.target || ''} ${item.message || ''}`.toLowerCase();
              return !hay.includes(excl);
            });
          }
        }
        if (args.since_minutes !== undefined && args.since_minutes !== null) {
          const mins = clampInt(args.since_minutes, 60, 1, 1440);
          const cutoff = Date.now() - mins * 60_000;
          entries = entries.filter(
            (item) => typeof item.timestamp_ms === 'number' && item.timestamp_ms >= cutoff,
          );
        }

        const counts = { ERROR: 0, WARN: 0, INFO: 0, DEBUG: 0, OTHER: 0 };
        for (const item of entries) {
          const lv = String(item.level || '').toUpperCase();
          if (Object.prototype.hasOwnProperty.call(counts, lv)) {
            counts[lv] += 1;
          } else {
            counts.OTHER += 1;
          }
        }

        const topPatterns = summarizeLogPatterns(entries, 12);
        const outEntries = args.compact ? entries.slice(-20) : entries;

        return jsonToolResult({
          target: baseUrl,
          returned: outEntries.length,
          matched: entries.length,
          counts,
          top_patterns: topPatterns,
          entries: outEntries,
        });
      },
    },

    // 3. flasharr_ws_replay
    {
      name: 'flasharr_ws_replay',
      description:
        'Connects to Flasharr multiplexed realtime feed (GET /api/ws), subscribes to one or more canonical topics ' +
        '("acquisition", "settings", "provider", "system", "dubbing", or "search:<id>") with sequence replay cursor (`after`, default 0) ' +
        'or live-only head mode (`live_only: true`), captures replayed + live delta batches over a bounded window, answers heartbeats, and closes cleanly.',
      annotations: {
        title: 'Flasharr WebSocket Replay & Stream Inspector',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          base_url: {
            type: 'string',
            description: 'Optional Flasharr base URL override.',
          },
          topics: {
            type: 'array',
            items: { type: 'string' },
            description:
              'Topics to subscribe to (default: ["acquisition", "provider", "settings"]). Valid: acquisition, settings, provider, system, dubbing, search:<id>.',
          },
          event_kind: {
            type: 'string',
            description:
              'Optional case-insensitive filter on `item.event.kind` inside captured event batches.',
          },
          after: {
            type: 'integer',
            minimum: 0,
            description:
              'Sequence number cursor for EventBus ring-buffer replay (default 0 to replay retained events; ignored when live_only=true).',
          },
          live_only: {
            type: 'boolean',
            description:
              'When true, omits the `after` cursor on subscribe so /api/ws streams only new live events from head.',
          },
          duration_ms: {
            type: 'integer',
            minimum: 100,
            maximum: 15000,
            description: 'Capture window in milliseconds (100..15000, default 1200).',
          },
          max_events: {
            type: 'integer',
            minimum: 1,
            maximum: 500,
            description: 'Stop early once this many sequenced event items arrive (default 50).',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const rawTopics =
          Array.isArray(args.topics) && args.topics.length > 0
            ? args.topics.map((t) => String(t).trim())
            : ['acquisition', 'provider', 'settings'];
        const topics = [...new Set(rawTopics)];

        for (const t of topics) {
          if (!isValidWsTopic(t)) {
            return jsonToolResult(
              {
                error: `Invalid WebSocket topic "${t}". Expected one of acquisition, settings, provider, system, dubbing, or search:<id>.`,
              },
              true,
            );
          }
        }

        const after = args.live_only
          ? null
          : args.after === undefined || args.after === null
            ? 0
            : clampInt(args.after, 0, 0, Number.MAX_SAFE_INTEGER);
        const durationMs = clampInt(args.duration_ms, 1200, 100, 15_000);
        const maxEvents = clampInt(args.max_events, 50, 1, 500);

        try {
          const captured = await client.collectWsEvents({
            baseUrl,
            topics,
            after,
            durationMs,
            maxEvents,
          });
          if (args.event_kind) {
            const wanted = String(args.event_kind).trim().toLowerCase();
            let filteredItems = 0;
            const filteredBatches = (captured.events || [])
              .map((batch) => {
                const items = (batch.items || []).filter(
                  (it) => String(it?.event?.kind || '').toLowerCase() === wanted,
                );
                filteredItems += items.length;
                return items.length > 0 ? { ...batch, items } : null;
              })
              .filter(Boolean);
            return jsonToolResult({
              ...captured,
              event_kind_filter: wanted,
              filtered_event_items: filteredItems,
              events: filteredBatches,
            });
          }
          return jsonToolResult(captured);
        } catch (err) {
          const hint =
            err?.status === 401
              ? ' Hint: set FLASHARR_MCP_API_KEY so /api/ws handshake passes require_session.'
              : '';
          return jsonToolResult(
            {
              target: baseUrl,
              error: `${client.scrub(err?.message || String(err))}${hint}`,
            },
            true,
          );
        }
      },
    },

    // 4. flasharr_library_debug
    {
      name: 'flasharr_library_debug',
      description:
        'Read-only debugger for Flasharr embedded Radarr-lite/Sonarr-lite catalog, automation loops, quality profiles, ' +
        'TRaSH Guides presets, incomplete collections, and ADR-0016 TVDB/TMDB ID resolution.',
      annotations: {
        title: 'Flasharr Embedded Library & *arr Debugger',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          base_url: {
            type: 'string',
            description: 'Optional Flasharr base URL override.',
          },
          view: {
            type: 'string',
            enum: [
              'overview',
              'movies',
              'series',
              'wanted',
              'history_blocklist',
              'profiles',
              'tv_resolve',
              'incomplete_collections',
            ],
            description:
              'Facet to inspect: overview (default: status/health/queue/tasks/roots/disk), movies, series, wanted, history_blocklist, profiles, tv_resolve, or incomplete_collections.',
          },
          library: {
            type: 'string',
            enum: ['all', 'radarr', 'sonarr'],
            description:
              'Optional embedded *arr library filter ("radarr" for movies, "sonarr" for series, or "all" for both; default "all").',
          },
          series_id: {
            type: 'integer',
            description: 'Optional numeric library series ID when view="series" to inspect episode breakdown.',
          },
          profile_id: {
            type: 'integer',
            description: 'Optional quality profile ID when view="profiles" to inspect full custom scoring rules.',
          },
          tv_id: {
            type: 'integer',
            description: 'Required numeric TMDB or TheTVDB ID when view="tv_resolve" (calls GET /api/discovery/tv/resolve/:id).',
          },
          search: {
            type: 'string',
            description: 'Optional case-insensitive title substring filter for movies/series/wanted.',
          },
          limit: {
            type: 'integer',
            minimum: 1,
            maximum: 200,
            description: 'Max items to return in list views (default 50).',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const view = args.view || 'overview';
        const libraryFilter =
          args.library === 'radarr' || args.library === 'sonarr' ? args.library : 'all';
        const limit = clampInt(args.limit, 50, 1, 200);
        const searchLower = args.search ? String(args.search).trim().toLowerCase() : '';

        const filterRows = (rows) => {
          if (!Array.isArray(rows)) return [];
          let filtered = rows;
          if (libraryFilter !== 'all') {
            filtered = filtered.filter(
              (r) => !r?.library || String(r.library).toLowerCase() === libraryFilter,
            );
          }
          if (searchLower) {
            filtered = filtered.filter((r) =>
              String(r?.title || r?.name || '')
                .toLowerCase()
                .includes(searchLower),
            );
          }
          return filtered.slice(0, limit);
        };

        if (view === 'overview') {
          const [statusR, healthR, queueR, tasksR, diskR, rootsMerged] = await Promise.all([
            client.request('GET', '/api/arr/status', { baseUrl }),
            client.request('GET', '/api/arr/health', { baseUrl }),
            client.request('GET', '/api/arr/queue', { baseUrl }),
            client.request('GET', '/api/arr/tasks', { baseUrl }),
            client.request('GET', '/api/arr/disk-space', { baseUrl }),
            fetchPerLibraryConfig('/api/arr/config/root-folders', baseUrl, libraryFilter),
          ]);
          if (!statusR.ok && statusR.status === 401) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(statusR, client, baseUrl) },
              true,
            );
          }
          return jsonToolResult({
            target: baseUrl,
            view,
            library: libraryFilter,
            status: statusR.ok ? statusR.json : { error: formatApiFailure(statusR, client, baseUrl) },
            health: healthR.ok ? healthR.json : { error: formatApiFailure(healthR, client, baseUrl) },
            queue: queueR.ok ? queueR.json : { error: formatApiFailure(queueR, client, baseUrl) },
            tasks: tasksR.ok ? tasksR.json : { error: formatApiFailure(tasksR, client, baseUrl) },
            disk_space: diskR.ok ? diskR.json : { error: formatApiFailure(diskR, client, baseUrl) },
            root_folders: rootsMerged.ok
              ? rootsMerged.items
              : { error: formatApiFailure(rootsMerged.errorRes, client, baseUrl) },
          });
        }

        if (view === 'movies') {
          const res = await client.request('GET', '/api/library/movies', { baseUrl });
          if (!res.ok) {
            return jsonToolResult({ target: baseUrl, error: formatApiFailure(res, client, baseUrl) }, true);
          }
          const allItems = res.json?.items || [];
          const items = filterRows(allItems);
          return jsonToolResult({
            target: baseUrl,
            view,
            total_in_library: res.json?.total ?? allItems.length,
            returned: items.length,
            items,
          });
        }

        if (view === 'series') {
          if (args.series_id !== undefined && args.series_id !== null) {
            const id = Number(args.series_id);
            if (!Number.isInteger(id) || id <= 0) {
              return jsonToolResult({ error: 'series_id must be a positive integer.' }, true);
            }
            const res = await client.request('GET', `/api/library/series/${id}`, { baseUrl });
            if (!res.ok) {
              return jsonToolResult({ target: baseUrl, error: formatApiFailure(res, client, baseUrl) }, true);
            }
            return jsonToolResult({ target: baseUrl, view: 'series_detail', detail: res.json });
          }
          const res = await client.request('GET', '/api/library/series', { baseUrl });
          if (!res.ok) {
            return jsonToolResult({ target: baseUrl, error: formatApiFailure(res, client, baseUrl) }, true);
          }
          const allItems = res.json?.items || [];
          const items = filterRows(allItems);
          return jsonToolResult({
            target: baseUrl,
            view,
            total_in_library: res.json?.total ?? allItems.length,
            returned: items.length,
            items,
          });
        }

        if (view === 'wanted') {
          const [missingR, cutoffR] = await Promise.all([
            client.request('GET', '/api/arr/wanted/missing', { baseUrl }),
            client.request('GET', '/api/arr/wanted/cutoff', { baseUrl }),
          ]);
          if (!missingR.ok) {
            return jsonToolResult({ target: baseUrl, error: formatApiFailure(missingR, client, baseUrl) }, true);
          }
          const missingAll = missingR.json?.items || [];
          const cutoffAll = cutoffR.ok ? cutoffR.json?.items || [] : [];
          return jsonToolResult({
            target: baseUrl,
            view,
            library: libraryFilter,
            missing_total: missingAll.length,
            missing: filterRows(missingAll),
            cutoff_unmet_total: cutoffAll.length,
            cutoff_unmet: filterRows(cutoffAll),
          });
        }

        if (view === 'history_blocklist') {
          const [histR, blockR] = await Promise.all([
            client.request('GET', '/api/arr/history', { baseUrl }),
            client.request('GET', '/api/arr/blocklist', { baseUrl }),
          ]);
          if (!histR.ok) {
            return jsonToolResult({ target: baseUrl, error: formatApiFailure(histR, client, baseUrl) }, true);
          }
          const histItems = histR.json?.items || [];
          const blockItems = blockR.ok ? blockR.json?.items || [] : [];
          return jsonToolResult({
            target: baseUrl,
            view,
            library: libraryFilter,
            history_total: histItems.length,
            history: filterRows(histItems),
            blocklist_total: blockItems.length,
            blocklist: filterRows(blockItems),
          });
        }

        if (view === 'profiles') {
          const [profilesMerged, presetsR, listsR] = await Promise.all([
            fetchPerLibraryConfig('/api/arr/config/quality-profiles', baseUrl, libraryFilter),
            client.request('GET', '/api/arr/config/trash-guides/presets', { baseUrl }),
            client.request('GET', '/api/arr/lists', { baseUrl }),
          ]);
          if (!profilesMerged.ok) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(profilesMerged.errorRes, client, baseUrl) },
              true,
            );
          }
          let scoringRules = null;
          if (args.profile_id !== undefined && args.profile_id !== null) {
            const pid = Number(args.profile_id);
            const rulesR = await client.request(
              'GET',
              `/api/arr/config/quality-profiles/${encodeURIComponent(String(pid))}/rules`,
              { baseUrl },
            );
            scoringRules = rulesR.ok
              ? rulesR.json
              : { error: formatApiFailure(rulesR, client, baseUrl) };
          }
          return jsonToolResult({
            target: baseUrl,
            view,
            library: libraryFilter,
            quality_profiles: profilesMerged.items,
            profile_scoring_rules: scoringRules,
            trash_guide_presets: presetsR.ok ? presetsR.json : null,
            outside_lists: listsR.ok ? listsR.json : null,
          });
        }

        if (view === 'tv_resolve') {
          const tvId = Number(args.tv_id);
          if (!Number.isInteger(tvId) || tvId <= 0) {
            return jsonToolResult(
              { error: 'tv_id (positive integer TMDB or TheTVDB ID) is required when view="tv_resolve".' },
              true,
            );
          }
          const res = await client.request('GET', `/api/discovery/tv/resolve/${tvId}`, { baseUrl });
          if (!res.ok) {
            return jsonToolResult({ target: baseUrl, error: formatApiFailure(res, client, baseUrl) }, true);
          }
          return jsonToolResult({ target: baseUrl, view, query_id: tvId, resolution: res.json });
        }

        if (view === 'incomplete_collections') {
          const res = await client.request('GET', '/api/discovery/collections/incomplete', {
            baseUrl,
          });
          if (!res.ok) {
            return jsonToolResult({ target: baseUrl, error: formatApiFailure(res, client, baseUrl) }, true);
          }
          return jsonToolResult({ target: baseUrl, view, collections: res.json });
        }

        return jsonToolResult({ error: `Unsupported library debug view "${view}".` }, true);
      },
    },

    // 5. flasharr_search_explain
    {
      name: 'flasharr_search_explain',
      description:
        'Explains "Why Chosen / Why Rejected" release scoring verdicts (HolyArrs P0.3) across indexers and Fshare/TorBox sources. ' +
        'Either inspects an active `search_id`, or runs an ephemeral search session for `title` over `/api/searches` + `/api/ws` ' +
        'and joins every candidate row with `GET /api/searches/:id/verdicts` (quality rung, source tier, VietDub/VietSub/DV/HDR/TRaSH trait scores, rejection reasons).',
      annotations: {
        title: 'Flasharr Search & Release Verdict Explainer',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: false,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          base_url: {
            type: 'string',
            description: 'Optional Flasharr base URL override.',
          },
          search_id: {
            type: 'string',
            description: 'Existing search session ID (e.g. "srch_..."). Omit to start an ephemeral diagnostic search using `title`.',
          },
          title: {
            type: 'string',
            description: 'Title query to search when `search_id` is not provided (e.g. "Inception" or "Severance").',
          },
          media_type: {
            type: 'string',
            enum: ['movie', 'series'],
            description: 'Media kind when starting a new search (default: "movie").',
          },
          year: {
            type: 'integer',
            description: 'Optional release year.',
          },
          tmdb: {
            type: 'integer',
            description: 'Optional TMDB numeric ID.',
          },
          tvdb: {
            type: 'integer',
            description: 'Optional TheTVDB numeric ID.',
          },
          imdb: {
            type: 'string',
            description: 'Optional IMDb ID (e.g. "tt1375666").',
          },
          season: {
            type: 'integer',
            description: 'Season number when media_type="series" (default 1).',
          },
          episode: {
            type: 'integer',
            description: 'Optional episode number when media_type="series" (omit for full season search).',
          },
          profile_id: {
            type: 'integer',
            description: 'Optional quality profile ID to evaluate verdicts against (defaults to library default profile).',
          },
          library: {
            type: 'string',
            enum: ['radarr', 'sonarr'],
            description: 'Library profile/blocklist namespace ("radarr" or "sonarr").',
          },
          wait_ms: {
            type: 'integer',
            minimum: 250,
            maximum: 15000,
            description: 'Max milliseconds to wait for search_done on ephemeral searches (default 4000).',
          },
          limit: {
            type: 'integer',
            minimum: 1,
            maximum: 100,
            description: 'Max candidate rows to include in response (default 25).',
          },
          keep_session: {
            type: 'boolean',
            description: 'When true, leaves an ephemeral search session open instead of cancelling it via DELETE /api/searches/:id.',
          },
          force_refresh: {
            type: 'boolean',
            description:
              'When true, bypasses Flasharr 45-minute warm search cache on POST /api/searches.',
          },
          only_rejected: {
            type: 'boolean',
            description:
              'When true, filters returned rows to candidates rejected by release scoring.',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const limit = clampInt(args.limit, 25, 1, 100);
        let searchId = args.search_id ? String(args.search_id).trim() : '';
        let createdEphemeral = false;
        let wsSummary = null;
        let cacheStatus = null;

        let statusSnapshot = null;
        let verdictsList = null;

        const fetchStatusAndVerdicts = async (sid) => {
          const mediaLibrary =
            args.library || (args.media_type === 'series' ? 'sonarr' : 'radarr');
          const [stRes, vdRes] = await Promise.all([
            client.request('GET', `/api/searches/${encodeURIComponent(sid)}`, { baseUrl }),
            client.request('GET', `/api/searches/${encodeURIComponent(sid)}/verdicts`, {
              baseUrl,
              query: {
                profile_id: args.profile_id,
                library: mediaLibrary,
              },
            }),
          ]);
          statusSnapshot = stRes;
          verdictsList = vdRes;
        };

        if (!searchId) {
          try {
            client.assertHostNotProtected(baseUrl);
          } catch (protErr) {
            return jsonToolResult(
              {
                target: baseUrl,
                allowed: false,
                code: protErr.code || 'PROTECTED_HOST',
                error: protErr.message,
              },
              true,
            );
          }

          const title = String(args.title ?? '').trim();
          if (!title) {
            return jsonToolResult(
              { error: 'Provide either an existing `search_id` or a non-empty `title` to explain.' },
              true,
            );
          }
          const mediaType = args.media_type === 'series' ? 'series' : 'movie';
          let target;
          if (mediaType === 'series') {
            const season = clampInt(args.season, 1, 0, 999);
            target =
              args.episode !== undefined && args.episode !== null
                ? { kind: 'episode', season, episode: clampInt(args.episode, 1, 1, 9999) }
                : { kind: 'season', season };
          } else {
            target = { kind: 'movie' };
          }

          const startBody = {
            media: {
              type: mediaType,
              title,
              year: args.year ?? null,
              tmdb: args.tmdb ?? null,
              tvdb: args.tvdb ?? null,
              imdb: args.imdb ?? null,
            },
            target,
            ...(args.force_refresh ? { force_refresh: true } : {}),
          };
          const startRes = await client.request('POST', '/api/searches', {
            baseUrl,
            body: startBody,
          });

          if (!startRes.ok || !startRes.json?.id) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(startRes, client, baseUrl) },
              true,
            );
          }

          searchId = String(startRes.json.id);
          if (
            startRes.json.cached !== undefined ||
            startRes.json.resumed !== undefined ||
            startRes.json.cached_age_secs !== undefined
          ) {
            cacheStatus = {
              cached: Boolean(startRes.json.cached),
              resumed: Boolean(startRes.json.resumed),
              cached_age_secs: startRes.json.cached_age_secs ?? null,
            };
          }
          createdEphemeral = true;
          const waitMs = clampInt(args.wait_ms, 4000, 250, 15_000);

          try {
            const wsState = await client.collectWsEvents({
              baseUrl,
              topics: [`search:${searchId}`],
              after: 0,
              durationMs: waitMs,
              maxEvents: 500,
              stopWhen: (_st, frame) =>
                frame.type === 'events' &&
                Array.isArray(frame.items) &&
                frame.items.some((item) => item?.event?.kind === 'search_done'),
              // Fetch status + verdicts BEFORE closing the WebSocket so watching count > 0
              // keeps partially-running sessions alive even if wait_ms timed out early.
              onBeforeClose: async () => {
                await fetchStatusAndVerdicts(searchId);
              },
            });
            wsSummary = {
              stopped_reason: wsState.stoppedReason,
              event_batches: wsState.events.length,
              total_event_items: wsState.totalEventItems,
            };
          } catch (wsErr) {
            wsSummary = { warning: client.scrub(wsErr?.message || String(wsErr)) };
            await fetchStatusAndVerdicts(searchId);
          }

          if (!args.keep_session) {
            await client
              .request('DELETE', `/api/searches/${encodeURIComponent(searchId)}`, { baseUrl })
              .catch(() => {});
          }
        } else {
          await fetchStatusAndVerdicts(searchId);
        }

        if (!statusSnapshot || !statusSnapshot.ok) {
          return jsonToolResult(
            {
              target: baseUrl,
              search_id: searchId,
              error: statusSnapshot
                ? formatApiFailure(statusSnapshot, client, baseUrl)
                : 'Failed to load search status snapshot.',
            },
            true,
          );
        }

        const verdictEntries =
          verdictsList && verdictsList.ok && Array.isArray(verdictsList.json)
            ? verdictsList.json
            : [];
        const verdictByRowId = new Map(
          verdictEntries.map((entry) => [String(entry.row_id), entry.verdict]),
        );

        const allRows = Array.isArray(statusSnapshot.json?.rows) ? statusSnapshot.json.rows : [];
        let acceptedCount = 0;
        let rejectedCount = 0;

        const explainedRows = allRows.map((row) => {
          let verdict = row.verdict || verdictByRowId.get(String(row.id)) || null;
          if (!verdict && Array.isArray(row.candidates)) {
            for (const candId of row.candidates) {
              if (verdictByRowId.has(String(candId))) {
                verdict = verdictByRowId.get(String(candId));
                break;
              }
            }
          }
          if (verdict) {
            if (verdict.accepted) acceptedCount += 1;
            else rejectedCount += 1;
          }
          return {
            ...row,
            verdict,
          };
        });

        const outputRows = args.only_rejected
          ? explainedRows.filter((row) => row.verdict && row.verdict.accepted === false)
          : explainedRows;

        return jsonToolResult({
          target: baseUrl,
          search_id: searchId,
          ephemeral_session: createdEphemeral,
          cleaned_up: createdEphemeral && !args.keep_session,
          cache_status: cacheStatus,
          state: statusSnapshot.json?.state,
          sources: statusSnapshot.json?.sources || [],
          ws_stream: wsSummary,
          summary: {
            total_rows: allRows.length,
            returned_rows: Math.min(limit, outputRows.length),
            accepted: acceptedCount,
            rejected: rejectedCount,
          },
          rows: outputRows.slice(0, limit),
          verdicts_endpoint_error:
            verdictsList && !verdictsList.ok
              ? formatApiFailure(verdictsList, client, baseUrl)
              : null,
        });
      },
    },

    // 6. flasharr_acquisitions_inspect
    {
      name: 'flasharr_acquisitions_inspect',
      description:
        'Read-only inspector for Flasharr multi-segment HTTP & native BitTorrent transfers (/api/acquisitions) ' +
        'plus active BitTorrent seeding ratio/goal telemetry from /api/system/doctor.',
      annotations: {
        title: 'Flasharr Acquisitions & Seeding Inspector',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          base_url: {
            type: 'string',
            description: 'Optional Flasharr base URL override.',
          },
          acquisition_id: {
            type: 'string',
            description: 'Specific acquisition ID (e.g. "acq_...") to inspect in detail.',
          },
          state: {
            type: 'string',
            description:
              'Comma-separated state filter when listing (e.g. "downloading,failed,waiting").',
          },
          origin: {
            type: 'string',
            enum: ['ui', 'sonarr', 'radarr'],
            description: 'Optional origin filter.',
          },
          q: {
            type: 'string',
            description: 'Case-insensitive title substring filter.',
          },
          batch: {
            type: 'string',
            description: 'Optional batch ID filter.',
          },
          limit: {
            type: 'integer',
            minimum: 1,
            maximum: 200,
            description: 'Page size (1..200, default 50).',
          },
          cursor: {
            type: 'string',
            description: 'Optional pagination cursor returned by a previous call.',
          },
          only_problems: {
            type: 'boolean',
            description:
              'When true, focuses on failed/waiting/resolving/errored items and suspected stalls.',
          },
          stall_threshold_secs: {
            type: 'integer',
            minimum: 15,
            maximum: 3600,
            description: 'Idle duration threshold in seconds for suspected stalls (default: 90).',
          },
          diagnose: {
            type: 'boolean',
            description:
              'When true (default), includes slot utilization, suspected stalls, error clusters, and provider breakdown.',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const stallThresholdSecs = clampInt(args.stall_threshold_secs, 90, 15, 3600);
        const diagnose = args.diagnose !== false;
        const [doctorRes, dlSettingsRes] = await Promise.all([
          client.request('GET', '/api/system/doctor', { baseUrl }),
          diagnose && !args.acquisition_id
            ? client.request('GET', '/api/settings/downloads', { baseUrl })
            : Promise.resolve(null),
        ]);
        const seeding = doctorRes.ok && Array.isArray(doctorRes.json?.seeding)
          ? doctorRes.json.seeding
          : [];
        const seedingById = new Map(seeding.map((s) => [String(s.acquisition_id), s]));

        if (args.acquisition_id) {
          const acqId = String(args.acquisition_id).trim();
          const res = await client.request(
            'GET',
            `/api/acquisitions/${encodeURIComponent(acqId)}`,
            { baseUrl },
          );
          if (!res.ok) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(res, client, baseUrl) },
              true,
            );
          }
          return jsonToolResult({
            target: baseUrl,
            acquisition: res.json,
            seeding: seedingById.get(acqId) || null,
          });
        }

        const limit = clampInt(args.limit, 50, 1, 200);
        const effectiveState =
          args.state ||
          (args.only_problems
            ? 'downloading,waiting,resolving,failed,placing,importing'
            : undefined);
        const res = await client.request('GET', '/api/acquisitions', {
          baseUrl,
          query: {
            state: effectiveState,
            origin: args.origin,
            q: args.q,
            batch: args.batch,
            cursor: args.cursor,
            limit,
          },
        });
        if (!res.ok) {
          return jsonToolResult(
            { target: baseUrl, error: formatApiFailure(res, client, baseUrl) },
            true,
          );
        }

        const allItems = Array.isArray(res.json?.items) ? res.json.items : [];
        const maxConcurrent =
          dlSettingsRes && dlSettingsRes.ok
            ? Number(dlSettingsRes.json?.max_concurrent ?? 0) || null
            : null;
        const diagnostics = diagnose
          ? analyzeAcquisitions(allItems, { stallThresholdSecs, maxConcurrent })
          : null;
        const stallIds = new Set(
          (diagnostics?.suspected_stalls || []).map((s) => String(s.id)),
        );
        const items = args.only_problems
          ? allItems.filter(
              (item) =>
                item.state === 'failed' ||
                item.state === 'waiting' ||
                item.state === 'resolving' ||
                Boolean(item.error) ||
                stallIds.has(String(item.id)),
            )
          : allItems;

        const stateCounts = {};
        for (const item of allItems) {
          const st = String(item.state || 'unknown');
          stateCounts[st] = (stateCounts[st] || 0) + 1;
        }

        return jsonToolResult({
          target: baseUrl,
          returned: items.length,
          next_cursor: res.json?.next_cursor ?? null,
          state_counts: stateCounts,
          active_seeding: seeding,
          ...(diagnostics ? { diagnostics } : {}),
          items,
        });
      },
    },

    // 7. flasharr_plugin_probe
    {
      name: 'flasharr_plugin_probe',
      description:
        'Read-only inspector for Flasharr compiled plugin schemas (GET /api/plugins), configured plugin instances ' +
        '(GET /api/plugin-instances, where secrets are booleans `{name, set}` only and never plaintext), and ' +
        'provider health statuses (GET /api/providers/status).',
      annotations: {
        title: 'Flasharr Plugin & Provider Health Probe',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          base_url: {
            type: 'string',
            description: 'Optional Flasharr base URL override.',
          },
          plugin: {
            type: 'string',
            description: 'Optional plugin type filter (e.g. "fshare", "torbox", "tmdb", "torznab").',
          },
          instance_id: {
            type: 'string',
            description: 'Optional specific plugin instance ID to inspect.',
          },
          include_schemas: {
            type: 'boolean',
            description: 'Include full compiled plugin field schemas from GET /api/plugins (default false unless `plugin` filter is set).',
          },
          live_check: {
            type: 'boolean',
            description:
              'When true, triggers GET /api/system/doctor?live=true before reading /api/providers/status so statuses reflect live probes.',
          },
          only_unhealthy: {
            type: 'boolean',
            description:
              'When true, filters `provider_statuses` to enabled instances whose last_check reported healthy=false.',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const includeSchemas = Boolean(args.include_schemas || args.plugin);
        const liveProbeUsed = Boolean(args.live_check);

        if (liveProbeUsed) {
          await client.request('GET', '/api/system/doctor', {
            baseUrl,
            query: { live: 'true' },
            timeoutMs: 22_000,
          });
        }

        const [pluginsR, instancesR, statusR] = await Promise.all([
          client.request('GET', '/api/plugins', { baseUrl }),
          args.instance_id
            ? client.request(
                'GET',
                `/api/plugin-instances/${encodeURIComponent(String(args.instance_id).trim())}`,
                { baseUrl },
              )
            : client.request('GET', '/api/plugin-instances', { baseUrl }),
          client.request('GET', '/api/providers/status', { baseUrl }),
        ]);

        if (!pluginsR.ok) {
          return jsonToolResult(
            { target: baseUrl, error: formatApiFailure(pluginsR, client, baseUrl) },
            true,
          );
        }

        const pluginFilter = args.plugin ? String(args.plugin).trim().toLowerCase() : '';
        const instanceFilter = args.instance_id ? String(args.instance_id).trim() : '';

        let plugins = Array.isArray(pluginsR.json) ? pluginsR.json : [];
        if (pluginFilter) {
          plugins = plugins.filter((p) =>
            String(p.plugin || p.id || p.name || '')
              .toLowerCase()
              .includes(pluginFilter),
          );
        }

        let instances = [];
        if (instancesR.ok) {
          instances = Array.isArray(instancesR.json)
            ? instancesR.json
            : instancesR.json
              ? [instancesR.json]
              : [];
        }
        if (pluginFilter) {
          instances = instances.filter((inst) =>
            String(inst.plugin || '')
              .toLowerCase()
              .includes(pluginFilter),
          );
        }

        let statuses = statusR.ok && Array.isArray(statusR.json) ? statusR.json : [];
        if (instanceFilter) {
          statuses = statuses.filter((s) => String(s.instance_id) === instanceFilter);
        } else if (pluginFilter) {
          statuses = statuses.filter((s) =>
            String(s.plugin || '')
              .toLowerCase()
              .includes(pluginFilter),
          );
        }

        const enabledStatuses = statuses.filter((s) => s && s.enabled !== false);
        const healthSummary = {
          live_probe_used: liveProbeUsed,
          total_enabled: enabledStatuses.length,
          healthy: enabledStatuses.filter((s) => s.last_check?.healthy === true).length,
          unhealthy: enabledStatuses.filter((s) => s.last_check?.healthy === false).length,
          pending: enabledStatuses.filter((s) => !s.last_check).length,
          slow_providers: enabledStatuses
            .filter((s) => Number(s.last_check?.latency_ms ?? 0) >= 2000)
            .map((s) => ({
              instance_id: s.instance_id,
              plugin: s.plugin,
              name: s.name,
              latency_ms: s.last_check.latency_ms,
            })),
        };

        if (args.only_unhealthy) {
          statuses = enabledStatuses.filter((s) => s.last_check?.healthy === false);
        }

        return jsonToolResult({
          target: baseUrl,
          available_plugin_count: plugins.length,
          health_summary: statusR.ok ? healthSummary : null,
          plugins: includeSchemas
            ? plugins
            : plugins.map((p) => ({
                plugin: p.plugin ?? p.id,
                id: p.plugin ?? p.id,
                name: p.name,
                ports: Array.isArray(p.ports)
                  ? p.ports
                  : Array.isArray(p.capabilities)
                    ? p.capabilities
                    : [],
              })),
          instances: instancesR.ok
            ? instances
            : { error: formatApiFailure(instancesR, client, baseUrl) },
          provider_statuses: statusR.ok
            ? statuses
            : { error: formatApiFailure(statusR, client, baseUrl) },
        });
      },
    },

    // 8. flasharr_safe_action (strictly opt-in gated behind FLASHARR_MCP_ALLOW_ACTIONS=true)
    {
      name: 'flasharr_safe_action',
      description:
        'Executes an allowlisted, non-destructive operational action against Flasharr (e.g. run a supervised *arr task, ' +
        'trigger catalog/library sync or disk scan, pause/resume/retry an acquisition, or run a saved plugin/alert test). ' +
        'DISABLED BY DEFAULT: requires FLASHARR_MCP_ALLOW_ACTIONS=true and never permits destructive deletes or secret mutations.',
      annotations: {
        title: 'Flasharr Gated Safe Operational Action',
        readOnlyHint: false,
        destructiveHint: false,
        idempotentHint: false,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          base_url: {
            type: 'string',
            description: 'Optional Flasharr base URL override (hosts in FLASHARR_MCP_PROTECTED_HOSTS are always blocked).',
          },
          action: {
            type: 'string',
            enum: SAFE_ACTIONS,
            description: 'Allowlisted operational action to run.',
          },
          task_name: {
            type: 'string',
            enum: SUPERVISED_TASKS,
            description: 'Supervised task name when action="run_task".',
          },
          acquisition_id: {
            type: 'string',
            description:
              'Target acquisition ID when action is pause_acquisition, resume_acquisition, retry_acquisition, retry_placement, or retry_file_import.',
          },
          file_name: {
            type: 'string',
            description:
              'Target file name when action="retry_file_import".',
          },
          acquisition_ids: {
            type: 'array',
            items: { type: 'string' },
            description:
              'Non-empty array of acquisition IDs (max 50) when action="batch_retry_acquisitions".',
          },
          instance_id: {
            type: 'string',
            description:
              'Target plugin instance ID when action is test_plugin_instance or test_alert_channel.',
          },
        },
        required: ['action'],
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        try {
          client.assertActionAllowed(baseUrl);
        } catch (gateErr) {
          return jsonToolResult(
            {
              target: baseUrl,
              action: args.action,
              allowed: false,
              code: gateErr.code || 'ACTIONS_DISABLED',
              error: gateErr.message,
            },
            true,
          );
        }

        const action = String(args.action || '');
        if (!SAFE_ACTIONS.includes(action)) {
          return jsonToolResult(
            {
              error: `Unsupported action "${action}". Allowed actions: ${SAFE_ACTIONS.join(', ')}`,
            },
            true,
          );
        }

        let res;
        if (action === 'run_task') {
          const taskName = String(args.task_name || '').trim();
          if (!SUPERVISED_TASKS.includes(taskName)) {
            return jsonToolResult(
              {
                error: `task_name is required for run_task and must be one of: ${SUPERVISED_TASKS.join(', ')}`,
              },
              true,
            );
          }
          res = await client.request('POST', '/api/arr/tasks/run', {
            baseUrl,
            body: { task_name: taskName },
          });
        } else if (action === 'catalog_sync') {
          res = await client.request('POST', '/api/catalog/sync', { baseUrl, body: {} });
        } else if (action === 'library_sync') {
          res = await client.request('POST', '/api/library/sync', { baseUrl, body: {} });
        } else if (action === 'library_scan') {
          res = await client.request('POST', '/api/library/scan', { baseUrl, body: {} });
        } else if (
          action === 'pause_acquisition' ||
          action === 'resume_acquisition' ||
          action === 'retry_acquisition' ||
          action === 'retry_placement'
        ) {
          const acqId = String(args.acquisition_id || '').trim();
          if (!acqId) {
            return jsonToolResult({ error: `acquisition_id is required for ${action}.` }, true);
          }
          const suffixMap = {
            pause_acquisition: 'pause',
            resume_acquisition: 'resume',
            retry_acquisition: 'retry',
            retry_placement: 'retry-placement',
          };
          res = await client.request(
            'POST',
            `/api/acquisitions/${encodeURIComponent(acqId)}/${suffixMap[action]}`,
            { baseUrl, body: {} },
          );
        } else if (action === 'retry_file_import') {
          const acqId = String(args.acquisition_id || '').trim();
          const fileName = String(args.file_name || '').trim();
          if (!acqId || !fileName) {
            return jsonToolResult(
              { error: 'acquisition_id and file_name are required for retry_file_import.' },
              true,
            );
          }
          res = await client.request(
            'POST',
            `/api/acquisitions/${encodeURIComponent(acqId)}/files/retry-import`,
            { baseUrl, body: { name: fileName } },
          );
        } else if (action === 'batch_retry_acquisitions') {
          const ids = Array.isArray(args.acquisition_ids)
            ? [...new Set(args.acquisition_ids.map((id) => String(id || '').trim()).filter(Boolean))]
            : [];
          if (ids.length === 0 || ids.length > 50) {
            return jsonToolResult(
              {
                error:
                  'acquisition_ids must be a non-empty array of 1..50 acquisition IDs for batch_retry_acquisitions.',
              },
              true,
            );
          }
          res = await client.request('POST', '/api/acquisitions/batch', {
            baseUrl,
            body: { action: 'retry', ids },
          });
        } else if (action === 'test_plugin_instance') {
          const instId = String(args.instance_id || '').trim();
          if (!instId) {
            return jsonToolResult(
              { error: 'instance_id is required for test_plugin_instance.' },
              true,
            );
          }
          res = await client.request(
            'POST',
            `/api/plugin-instances/${encodeURIComponent(instId)}/test`,
            { baseUrl, body: {} },
          );
        } else if (action === 'test_alert_channel') {
          const instId = String(args.instance_id || '').trim();
          if (!instId) {
            return jsonToolResult(
              { error: 'instance_id is required for test_alert_channel.' },
              true,
            );
          }
          res = await client.request('POST', `/api/alerts/${encodeURIComponent(instId)}/test`, {
            baseUrl,
            body: {},
          });
        }

        if (!res || !res.ok) {
          return jsonToolResult(
            {
              target: baseUrl,
              action,
              error: res ? formatApiFailure(res, client, baseUrl) : 'No response',
            },
            true,
          );
        }

        return jsonToolResult({
          target: baseUrl,
          action,
          status: res.status,
          result: res.json ?? res.rawText,
        });
      },
    },

    ...createMonitorTools(client, { jsonToolResult, clampInt, formatApiFailure }),
  ];
}
