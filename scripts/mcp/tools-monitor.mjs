/**
 * Extended read-only monitoring & subsystem debugging tools for Flasharr MCP:
 *   - `flasharr_health_monitor`: unified live health monitor & incident triage
 *   - `flasharr_dubbing_debug`: Dubarr V2 BFF debugger (`/api/dubbing/*`)
 *   - `flasharr_config_inspect`: runtime settings, Fshare catalog sync, and subtitles
 */

import {
  analyzeAcquisitions,
  buildHealthIncidents,
  summarizeDubbingReviewItems,
  summarizeLogPatterns,
} from './diagnostics.mjs';

const SETTINGS_SECTIONS = ['general', 'downloads', 'library', 'dubbing', 'outside_lists'];

function isSafeSegment(raw) {
  if (typeof raw !== 'string') return false;
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 256) return false;
  if (trimmed.includes('..')) return false;
  return !/[/\\?#%\s\x00-\x1f]/.test(trimmed);
}

function sleep(ms) {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, ms);
    timer.unref?.();
  });
}

export function createMonitorTools(client, { jsonToolResult, clampInt, formatApiFailure }) {
  return [
    // 13. flasharr_health_monitor
    {
      name: 'flasharr_health_monitor',
      description:
        'Unified read-only live health monitor & incident triage dashboard for Flasharr v3. ' +
        'Correlates /api/health latency, /api/system/doctor (optional live=true active probes), storage, ' +
        'provider statuses, download slot utilization & suspected stalls (with optional two-point sample_window_ms byte-delta verification), ' +
        'grouped error clusters, WARN/ERROR log hotspots, Fshare catalog sync, embedded *arr health/tasks, ' +
        'and Dubarr V2 status into a single ranked incidents[] report.',
      annotations: {
        title: 'Flasharr Unified Health Monitor & Triage',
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
          live: {
            type: 'boolean',
            description:
              'When true, runs active live probes via GET /api/system/doctor?live=true (plugins + Dubarr V2). Default: false.',
          },
          sample_window_ms: {
            type: 'integer',
            minimum: 0,
            maximum: 10000,
            description:
              'Optional byte-delta verification window in milliseconds (0..10000). When >= 500 and downloads are active, re-samples after waiting to confirm 0-byte stalls.',
          },
          stall_threshold_secs: {
            type: 'integer',
            minimum: 15,
            maximum: 3600,
            description: 'Idle duration threshold in seconds for suspected stalls (default: 90).',
          },
          log_limit: {
            type: 'integer',
            minimum: 10,
            maximum: 500,
            description: 'Number of recent log entries to scan for WARN/ERROR hotspots (default: 200).',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const live = Boolean(args.live);
        const sampleWindowMs = clampInt(args.sample_window_ms, 0, 0, 10_000);
        const stallThresholdSecs = clampInt(args.stall_threshold_secs, 90, 15, 3600);
        const logLimit = clampInt(args.log_limit, 200, 10, 500);

        const [
          healthRes,
          capsRes,
          doctorRes,
          storageRes,
          providersRes,
          dlSettingsRes,
          acqRes,
          logsRes,
          catalogRes,
          arrHealthRes,
          arrTasksRes,
        ] = await Promise.all([
          client.request('GET', '/api/health', { baseUrl, includeAuth: false }),
          client.request('GET', '/api/capabilities', { baseUrl, includeAuth: false }),
          client.request('GET', '/api/system/doctor', {
            baseUrl,
            query: live ? { live: 'true' } : undefined,
            timeoutMs: live ? 22_000 : 15_000,
          }),
          client.request('GET', '/api/system/storage', { baseUrl }),
          client.request('GET', '/api/providers/status', { baseUrl }),
          client.request('GET', '/api/settings/downloads', { baseUrl }),
          client.request('GET', '/api/acquisitions', {
            baseUrl,
            query: {
              state: 'downloading,waiting,resolving,failed,placing,importing',
              limit: 200,
            },
          }),
          client.request('GET', '/api/system/logs', {
            baseUrl,
            query: { level: 'WARN', limit: logLimit },
          }),
          client.request('GET', '/api/catalog/sync-status', { baseUrl }),
          client.request('GET', '/api/arr/health', { baseUrl }),
          client.request('GET', '/api/arr/tasks', { baseUrl }),
        ]);

        const features = Array.isArray(capsRes.json?.features) ? capsRes.json.features : [];
        let dubbingSummary = null;
        if (features.includes('dubbing')) {
          const [dubCfgRes, dubHealthRes] = await Promise.all([
            client.request('GET', '/api/dubbing/settings', { baseUrl }),
            client.request('GET', '/api/dubbing/health', { baseUrl }),
          ]);
          if (dubCfgRes.ok && dubCfgRes.json) {
            dubbingSummary = {
              enabled: Boolean(dubCfgRes.json.enabled),
              url: dubCfgRes.json.url ?? null,
              api_key_set: Boolean(dubCfgRes.json.api_key_set),
              healthy: dubHealthRes.ok ? true : dubHealthRes.status === 401 ? null : false,
              health_status: dubHealthRes.status,
              detail: dubHealthRes.ok
                ? null
                : formatApiFailure(dubHealthRes, client, baseUrl),
              latency_ms: dubHealthRes.durationMs ?? null,
            };
          } else if (dubCfgRes.status !== 401) {
            dubbingSummary = {
              enabled: null,
              error: formatApiFailure(dubCfgRes, client, baseUrl),
            };
          }
        }

        const authMissing =
          doctorRes.status === 401 &&
          providersRes.status === 401 &&
          acqRes.status === 401;

        const initialAcqItems = acqRes.ok && Array.isArray(acqRes.json?.items)
          ? acqRes.json.items
          : [];
        let acqItems = initialAcqItems;
        let deltaById = null;
        let sampleWindow = null;

        const initialDownloading = initialAcqItems.filter((item) => item.state === 'downloading');
        if (sampleWindowMs >= 500 && initialDownloading.length > 0 && acqRes.ok) {
          const firstBytes = new Map(
            initialDownloading.map((item) => [
              String(item.id),
              Number(item.progress?.done_bytes ?? 0),
            ]),
          );
          await sleep(sampleWindowMs);
          const secondRes = await client.request('GET', '/api/acquisitions', {
            baseUrl,
            query: { state: 'downloading', limit: 200 },
          });
          if (secondRes.ok && Array.isArray(secondRes.json?.items)) {
            deltaById = new Map();
            let movingInWindow = 0;
            let zeroDeltaInWindow = 0;
            for (const item of secondRes.json.items) {
              const id = String(item.id);
              if (!firstBytes.has(id)) continue;
              const delta = Number(item.progress?.done_bytes ?? 0) - firstBytes.get(id);
              deltaById.set(id, delta);
              if (delta > 0) movingInWindow += 1;
              else zeroDeltaInWindow += 1;
            }
            const byId = new Map(secondRes.json.items.map((item) => [String(item.id), item]));
            acqItems = initialAcqItems.map((item) => byId.get(String(item.id)) || item);
            sampleWindow = {
              ms: sampleWindowMs,
              sampled_items: deltaById.size,
              moving_in_window: movingInWindow,
              zero_delta_in_window: zeroDeltaInWindow,
            };
          }
        }

        const maxConcurrent = dlSettingsRes.ok
          ? Number(dlSettingsRes.json?.max_concurrent ?? 0) || null
          : null;
        const acquisitionsAnalysis = acqRes.ok
          ? analyzeAcquisitions(acqItems, {
              stallThresholdSecs,
              maxConcurrent,
              deltaById,
            })
          : null;

        const logEntries = logsRes.ok && Array.isArray(logsRes.json) ? logsRes.json : [];
        const logHotspots = logsRes.ok ? summarizeLogPatterns(logEntries, 12) : null;

        const triage = buildHealthIncidents({
          target: baseUrl,
          health: healthRes.ok ? healthRes.json : { error: formatApiFailure(healthRes, client, baseUrl) },
          healthLatencyMs: healthRes.durationMs ?? null,
          doctor: doctorRes.ok ? doctorRes.json : null,
          storage: storageRes.ok ? storageRes.json : null,
          providers: providersRes.ok ? providersRes.json : null,
          acquisitionsAnalysis,
          logHotspots,
          catalogSync: catalogRes.ok ? catalogRes.json : null,
          arrHealth: arrHealthRes.ok ? arrHealthRes.json : null,
          arrTasks: arrTasksRes.ok ? arrTasksRes.json : null,
          dubbing: dubbingSummary,
        });

        const payload = {
          target: baseUrl,
          checked_at_ms: Date.now(),
          live_probe_used: live,
          overall_status: triage.overall_status,
          incident_count: triage.incidents.length,
          incidents: triage.incidents,
          health: healthRes.ok ? healthRes.json : { error: formatApiFailure(healthRes, client, baseUrl) },
          latency_ms: {
            health: healthRes.durationMs ?? null,
            doctor: doctorRes.durationMs ?? null,
            acquisitions: acqRes.durationMs ?? null,
            logs: logsRes.durationMs ?? null,
            dubbing_health: dubbingSummary?.latency_ms ?? null,
          },
          auth_note: authMissing
            ? 'Public /api/health succeeded, but authenticated telemetry returned HTTP 401. Configure FLASHARR_MCP_API_KEY (X-Api-Key header) for full triage.'
            : null,
          doctor_summary: doctorRes.ok ? doctorRes.json?.summary ?? null : null,
          acquisitions: acquisitionsAnalysis,
          sample_window: sampleWindow,
          log_hotspots: logHotspots,
          catalog_sync: catalogRes.ok ? catalogRes.json : null,
          dubbing: dubbingSummary,
        };

        return jsonToolResult(payload, !healthRes.ok);
      },
    },

    // 14. flasharr_dubbing_debug
    {
      name: 'flasharr_dubbing_debug',
      description:
        'Read-only debugger for Flasharr Dubarr V2 BFF (/api/dubbing/*): inspects sanitized settings ' +
        '(never plaintext DUBBING_API_KEY), service health/credits, batches, batch details, job cues & summarized ' +
        'review exceptions (UNKNOWN/ambiguous/overlap/cps), voice catalog, and scope roster/mappings/glossary/casting profiles.',
      annotations: {
        title: 'Flasharr Dubarr V2 Debugger',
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
            enum: ['overview', 'batches', 'batch_detail', 'job_cues', 'voices', 'roster'],
            description: 'Facet to inspect (default: "overview").',
          },
          batch_id: {
            type: 'string',
            description: 'Required when view="batch_detail".',
          },
          job_id: {
            type: 'string',
            description: 'Required when view="job_cues".',
          },
          scope_key: {
            type: 'string',
            description: 'Required when view="roster" (e.g. "series:tmdb:12345").',
          },
          status: {
            type: 'string',
            description: 'Optional batch status filter when view="batches".',
          },
          provider: {
            type: 'string',
            description: 'Optional voice provider filter when view="voices".',
          },
          q: {
            type: 'string',
            description: 'Optional search query when view="voices".',
          },
          language: {
            type: 'string',
            description: 'Optional language filter when view="voices".',
          },
          limit: {
            type: 'integer',
            minimum: 1,
            maximum: 200,
            description: 'Maximum items returned in list views (default: 50).',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const view = args.view || 'overview';
        const limit = clampInt(args.limit, 50, 1, 200);

        if (view === 'overview') {
          const [settingsRes, healthRes, batchesRes] = await Promise.all([
            client.request('GET', '/api/dubbing/settings', { baseUrl }),
            client.request('GET', '/api/dubbing/health', { baseUrl }),
            client.request('GET', '/api/dubbing/batches', { baseUrl, query: { limit: 20 } }),
          ]);
          if (settingsRes.status === 401) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(settingsRes, client, baseUrl) },
              true,
            );
          }
          return jsonToolResult({
            target: baseUrl,
            view,
            settings: settingsRes.ok
              ? settingsRes.json
              : { error: formatApiFailure(settingsRes, client, baseUrl) },
            health: healthRes.ok
              ? healthRes.json
              : { error: formatApiFailure(healthRes, client, baseUrl) },
            health_latency_ms: healthRes.durationMs ?? null,
            recent_batches: batchesRes.ok
              ? batchesRes.json
              : { error: formatApiFailure(batchesRes, client, baseUrl) },
          });
        }

        if (view === 'batches') {
          const res = await client.request('GET', '/api/dubbing/batches', {
            baseUrl,
            query: { status: args.status, limit },
          });
          if (!res.ok) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(res, client, baseUrl) },
              true,
            );
          }
          return jsonToolResult({ target: baseUrl, view, batches: res.json });
        }

        if (view === 'batch_detail') {
          const batchId = String(args.batch_id ?? '').trim();
          if (!isSafeSegment(batchId)) {
            return jsonToolResult(
              { error: 'Valid batch_id segment is required when view="batch_detail".' },
              true,
            );
          }
          const res = await client.request(
            'GET',
            `/api/dubbing/batches/${encodeURIComponent(batchId)}`,
            { baseUrl },
          );
          if (!res.ok) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(res, client, baseUrl) },
              true,
            );
          }
          return jsonToolResult({ target: baseUrl, view, batch_id: batchId, batch: res.json });
        }

        if (view === 'job_cues') {
          const jobId = String(args.job_id ?? '').trim();
          if (!isSafeSegment(jobId)) {
            return jsonToolResult(
              { error: 'Valid job_id segment is required when view="job_cues".' },
              true,
            );
          }
          const [cuesRes, reviewRes] = await Promise.all([
            client.request('GET', `/api/dubbing/jobs/${encodeURIComponent(jobId)}/cues`, {
              baseUrl,
            }),
            client.request('GET', `/api/dubbing/jobs/${encodeURIComponent(jobId)}/review-items`, {
              baseUrl,
            }),
          ]);
          if (!cuesRes.ok && !reviewRes.ok) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(cuesRes, client, baseUrl) },
              true,
            );
          }
          const reviewItems = reviewRes.ok
            ? Array.isArray(reviewRes.json)
              ? reviewRes.json
              : Array.isArray(reviewRes.json?.items)
                ? reviewRes.json.items
                : []
            : [];
          const cueItems = cuesRes.ok
            ? Array.isArray(cuesRes.json)
              ? cuesRes.json
              : Array.isArray(cuesRes.json?.cues)
                ? cuesRes.json.cues
                : Array.isArray(cuesRes.json?.items)
                  ? cuesRes.json.items
                  : []
            : [];
          return jsonToolResult({
            target: baseUrl,
            view,
            job_id: jobId,
            cue_count: cueItems.length,
            cues_sample: cueItems.slice(0, limit),
            review_summary: reviewRes.ok ? summarizeDubbingReviewItems(reviewItems) : null,
            review_items_sample: reviewRes.ok ? reviewItems.slice(0, limit) : [],
            cues_error: cuesRes.ok ? null : formatApiFailure(cuesRes, client, baseUrl),
            review_error: reviewRes.ok ? null : formatApiFailure(reviewRes, client, baseUrl),
          });
        }

        if (view === 'voices') {
          const res = await client.request('GET', '/api/dubbing/voices', {
            baseUrl,
            query: {
              provider: args.provider,
              q: args.q,
              language: args.language,
              page_size: limit,
            },
          });
          if (!res.ok) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(res, client, baseUrl) },
              true,
            );
          }
          return jsonToolResult({ target: baseUrl, view, voices: res.json });
        }

        if (view === 'roster') {
          const scopeKey = String(args.scope_key ?? '').trim();
          if (!isSafeSegment(scopeKey)) {
            return jsonToolResult(
              { error: 'Valid scope_key segment is required when view="roster".' },
              true,
            );
          }
          const enc = encodeURIComponent(scopeKey);
          const [rosterRes, mappingRes, glossaryRes, castingRes] = await Promise.all([
            client.request('GET', `/api/dubbing/rosters/${enc}`, { baseUrl }),
            client.request('GET', `/api/dubbing/voice-mappings/${enc}`, { baseUrl }),
            client.request('GET', `/api/dubbing/glossaries/${enc}`, { baseUrl }),
            client.request('GET', `/api/dubbing/casting-profiles/${enc}`, { baseUrl }),
          ]);
          return jsonToolResult({
            target: baseUrl,
            view,
            scope_key: scopeKey,
            roster: rosterRes.ok
              ? rosterRes.json
              : { error: formatApiFailure(rosterRes, client, baseUrl) },
            voice_mappings: mappingRes.ok
              ? mappingRes.json
              : { error: formatApiFailure(mappingRes, client, baseUrl) },
            glossary: glossaryRes.ok
              ? glossaryRes.json
              : { error: formatApiFailure(glossaryRes, client, baseUrl) },
            casting_profile: castingRes.ok
              ? castingRes.json
              : { error: formatApiFailure(castingRes, client, baseUrl) },
          });
        }

        return jsonToolResult({ error: `Unsupported dubbing debug view "${view}".` }, true);
      },
    },

    // 15. flasharr_config_inspect
    {
      name: 'flasharr_config_inspect',
      description:
        'Read-only inspector for Flasharr runtime settings (/api/settings/{general,downloads,library,dubbing,outside_lists}), ' +
        'Fshare catalog sync status & sources (/api/catalog/sync-status, /api/catalog/sources), ' +
        'and per-file subtitle/audio track inspection (/api/subtitles/file/:file_id).',
      annotations: {
        title: 'Flasharr Config, Catalog & Subtitles Inspector',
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
            enum: ['settings', 'catalog', 'subtitles'],
            description: 'Facet to inspect (default: "settings").',
          },
          section: {
            type: 'string',
            enum: ['all', ...SETTINGS_SECTIONS],
            description: 'Settings section filter when view="settings" (default: "all").',
          },
          file_id: {
            type: 'integer',
            description: 'Required positive integer file ID when view="subtitles".',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const baseUrl = client.normalizeBaseUrl(args.base_url);
        const view = args.view || 'settings';

        if (view === 'settings') {
          const requested = args.section && args.section !== 'all'
            ? [String(args.section)]
            : SETTINGS_SECTIONS;
          const entries = await Promise.all(
            requested.map(async (section) => ({
              section,
              res: await client.request('GET', `/api/settings/${encodeURIComponent(section)}`, {
                baseUrl,
              }),
            })),
          );
          if (entries.every((e) => e.res.status === 401)) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(entries[0].res, client, baseUrl) },
              true,
            );
          }
          const sections = {};
          for (const { section, res } of entries) {
            sections[section] = res.ok
              ? res.json
              : { error: formatApiFailure(res, client, baseUrl) };
          }
          return jsonToolResult({ target: baseUrl, view, sections });
        }

        if (view === 'catalog') {
          const [syncRes, sourcesRes] = await Promise.all([
            client.request('GET', '/api/catalog/sync-status', { baseUrl }),
            client.request('GET', '/api/catalog/sources', { baseUrl }),
          ]);
          if (!syncRes.ok && !sourcesRes.ok) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(syncRes, client, baseUrl) },
              true,
            );
          }
          return jsonToolResult({
            target: baseUrl,
            view,
            sync_status: syncRes.ok
              ? syncRes.json
              : { error: formatApiFailure(syncRes, client, baseUrl) },
            sources: sourcesRes.ok
              ? sourcesRes.json
              : { error: formatApiFailure(sourcesRes, client, baseUrl) },
          });
        }

        if (view === 'subtitles') {
          const fileId = Number(args.file_id);
          if (!Number.isInteger(fileId) || fileId <= 0) {
            return jsonToolResult(
              { error: 'file_id (positive integer) is required when view="subtitles".' },
              true,
            );
          }
          const res = await client.request(
            'GET',
            `/api/subtitles/file/${encodeURIComponent(String(fileId))}`,
            { baseUrl },
          );
          if (!res.ok) {
            return jsonToolResult(
              { target: baseUrl, error: formatApiFailure(res, client, baseUrl) },
              true,
            );
          }
          return jsonToolResult({ target: baseUrl, view, file_id: fileId, tracks: res.json });
        }

        return jsonToolResult({ error: `Unsupported config inspect view "${view}".` }, true);
      },
    },
  ];
}
