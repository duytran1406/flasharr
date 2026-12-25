/**
 * Pure diagnostic & incident-triage analytics for Flasharr MCP.
 *
 * Zero I/O, zero external dependencies — operates purely on JSON payloads
 * returned by Flasharr REST APIs so every helper is fast and unit-testable.
 */

const TWO_GIB = 2 * 1024 * 1024 * 1024;
const TEN_GIB = 10 * 1024 * 1024 * 1024;

const LEVEL_RANK = {
  ERROR: 4,
  CRITICAL: 4,
  FATAL: 4,
  WARN: 3,
  WARNING: 3,
  INFO: 2,
  DEBUG: 1,
  TRACE: 0,
};

const SEVERITY_RANK = {
  critical: 3,
  warning: 2,
  info: 1,
};

/**
 * Normalizes variable tokens (UUIDs, long hex IDs, URLs, durations, byte counts,
 * standalone numbers) so repeated error storms collapse into one pattern key.
 */
export function normalizeLogMessage(message) {
  let out = String(message ?? '').trim();
  if (!out) return '';
  out = out.replace(/https?:\/\/([^/\s?#]+)[^\s"'`)]*/gi, 'https://$1/<path>');
  out = out.replace(
    /\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b/gi,
    '<uuid>',
  );
  out = out.replace(/\b[0-9a-f]{12,}\b/gi, '<id>');
  out = out.replace(/\b\d+(?:\.\d+)?\s*(?:ms|us|ns|s|m|h)\b/gi, '<dur>');
  out = out.replace(/\b\d+(?:\.\d+)?\s*(?:bytes|b|kib|mib|gib|kb|mb|gb)\b/gi, '<bytes>');
  out = out.replace(/\b\d{4,}\b/g, '<num>');
  return out;
}

/**
 * Groups log entries by `(level, target, normalized_pattern)` and ranks by
 * severity descending, then frequency descending.
 */
export function summarizeLogPatterns(entries, maxPatterns = 12) {
  if (!Array.isArray(entries) || entries.length === 0) return [];
  const groups = new Map();

  for (const entry of entries) {
    if (!entry || typeof entry !== 'object') continue;
    const level = String(entry.level || 'INFO').toUpperCase();
    const target = String(entry.target || 'unknown');
    const rawMsg = String(entry.message || '');
    const pattern = normalizeLogMessage(rawMsg);
    const key = `${level}||${target}||${pattern}`;
    const ts = typeof entry.timestamp_ms === 'number' ? entry.timestamp_ms : null;

    const existing = groups.get(key);
    if (existing) {
      existing.count += 1;
      if (ts !== null) {
        if (existing.first_seen_ms === null || ts < existing.first_seen_ms) {
          existing.first_seen_ms = ts;
        }
        if (existing.last_seen_ms === null || ts > existing.last_seen_ms) {
          existing.last_seen_ms = ts;
        }
      }
    } else {
      groups.set(key, {
        count: 1,
        level,
        target,
        pattern,
        sample_message: rawMsg.slice(0, 260),
        first_seen_ms: ts,
        last_seen_ms: ts,
      });
    }
  }

  return [...groups.values()]
    .sort((a, b) => {
      const rankDiff = (LEVEL_RANK[b.level] ?? 1) - (LEVEL_RANK[a.level] ?? 1);
      if (rankDiff !== 0) return rankDiff;
      if (b.count !== a.count) return b.count - a.count;
      return (b.last_seen_ms ?? 0) - (a.last_seen_ms ?? 0);
    })
    .slice(0, Math.max(1, maxPatterns));
}

/**
 * Computes slot utilization, suspected stalls, grouped error clusters, and
 * provider breakdowns across a list of `AcquisitionDto` records.
 */
export function analyzeAcquisitions(
  items,
  { nowMs = Date.now(), stallThresholdSecs = 90, maxConcurrent = null, deltaById = null } = {},
) {
  const list = Array.isArray(items) ? items : [];
  const stateCounts = {};
  const providerBreakdown = {};
  const errorClusters = new Map();
  const suspectedStalls = [];

  let totalSpeedBps = 0;
  let activelyMovingCount = 0;
  let queuedOrZeroSpeedCount = 0;

  for (const item of list) {
    if (!item || typeof item !== 'object') continue;
    const state = String(item.state || 'unknown');
    stateCounts[state] = (stateCounts[state] || 0) + 1;

    const progress = item.progress || {};
    const doneBytes = Number(progress.done_bytes ?? 0);
    const totalBytes = progress.total_bytes !== null && progress.total_bytes !== undefined
      ? Number(progress.total_bytes)
      : null;
    const speedBps = Number(progress.bytes_per_sec ?? 0);
    const percent = progress.percent ?? (totalBytes && totalBytes > 0
      ? Math.round((doneBytes / totalBytes) * 1000) / 10
      : null);

    if (state === 'downloading') {
      totalSpeedBps += speedBps;
      if (speedBps > 0) {
        activelyMovingCount += 1;
      } else {
        queuedOrZeroSpeedCount += 1;
      }

      const updatedAtMs = Number(item.updated_at ?? 0);
      const idleSecs = updatedAtMs > 0 ? Math.max(0, Math.floor((nowMs - updatedAtMs) / 1000)) : 0;
      const deltaBytes = deltaById && deltaById.has(String(item.id))
        ? deltaById.get(String(item.id))
        : null;

      const confirmedZeroDelta = deltaBytes === 0;
      const idlePastThreshold = updatedAtMs > 0 && idleSecs >= stallThresholdSecs;
      if (doneBytes > 0 && speedBps === 0 && (confirmedZeroDelta || idlePastThreshold)) {
        suspectedStalls.push({
          id: String(item.id),
          title: String(item.title || ''),
          provider_label: item.provider_label ?? null,
          transport: item.transport ?? null,
          done_bytes: doneBytes,
          total_bytes: totalBytes,
          percent,
          idle_secs: idleSecs,
          delta_bytes: deltaBytes,
          error: item.error ?? null,
        });
      }
    }

    const providerKey = String(item.provider_label || item.transport || 'unknown');
    if (!providerBreakdown[providerKey]) {
      providerBreakdown[providerKey] = {
        total: 0,
        downloading: 0,
        failed: 0,
        waiting: 0,
        speed_bps: 0,
      };
    }
    const pb = providerBreakdown[providerKey];
    pb.total += 1;
    if (state === 'downloading') {
      pb.downloading += 1;
      pb.speed_bps += speedBps;
    } else if (state === 'failed') {
      pb.failed += 1;
    } else if (state === 'waiting') {
      pb.waiting += 1;
    }

    if (item.error && typeof item.error === 'object') {
      const errorClass = String(item.error.class || 'unknown');
      const errorMsg = String(item.error.message || '');
      const pattern = normalizeLogMessage(errorMsg);
      const clusterKey = `${errorClass}||${pattern}`;
      let cluster = errorClusters.get(clusterKey);
      if (!cluster) {
        cluster = {
          error_class: errorClass,
          pattern,
          sample_message: errorMsg.slice(0, 260),
          count: 0,
          states: new Set(),
          providers: new Set(),
          sample_ids: [],
          sample_titles: [],
        };
        errorClusters.set(clusterKey, cluster);
      }
      cluster.count += 1;
      cluster.states.add(state);
      if (item.provider_label) cluster.providers.add(String(item.provider_label));
      if (cluster.sample_ids.length < 5) cluster.sample_ids.push(String(item.id));
      if (cluster.sample_titles.length < 5) {
        cluster.sample_titles.push(String(item.title || '').slice(0, 80));
      }
    }
  }

  suspectedStalls.sort((a, b) => b.idle_secs - a.idle_secs);

  const formattedClusters = [...errorClusters.values()]
    .map((c) => ({
      error_class: c.error_class,
      pattern: c.pattern,
      sample_message: c.sample_message,
      count: c.count,
      states: [...c.states].sort(),
      providers: [...c.providers].sort(),
      sample_ids: c.sample_ids,
      sample_titles: c.sample_titles,
    }))
    .sort((a, b) => b.count - a.count)
    .slice(0, 15);

  const hasValidLimit =
    typeof maxConcurrent === 'number' && Number.isFinite(maxConcurrent) && maxConcurrent > 0;
  const slotUtilization = hasValidLimit
    ? {
        moving: activelyMovingCount,
        max_concurrent: Math.trunc(maxConcurrent),
        queued_behind_slots: queuedOrZeroSpeedCount,
        all_slots_idle:
          activelyMovingCount === 0 && (stateCounts.downloading ?? 0) > 0,
      }
    : null;

  return {
    state_counts: stateCounts,
    total_speed_bps: totalSpeedBps,
    actively_moving_count: activelyMovingCount,
    queued_or_zero_speed_count: queuedOrZeroSpeedCount,
    slot_utilization: slotUtilization,
    suspected_stalls: suspectedStalls.slice(0, 20),
    error_clusters: formattedClusters,
    provider_breakdown: providerBreakdown,
  };
}

/**
 * Summarizes Dubarr V2 review exception items by reason/category.
 */
export function summarizeDubbingReviewItems(items) {
  const list = Array.isArray(items) ? items : [];
  const byReason = {};
  const sampleIds = [];

  const bump = (reason) => {
    const key = String(reason || 'unspecified').trim().toLowerCase() || 'unspecified';
    byReason[key] = (byReason[key] || 0) + 1;
  };

  for (const item of list) {
    if (!item || typeof item !== 'object') continue;
    if (sampleIds.length < 10 && (item.id !== undefined || item.cue_id !== undefined)) {
      sampleIds.push(String(item.id ?? item.cue_id));
    }
    const reasons = new Set();
    if (item.reason) reasons.add(String(item.reason));
    if (Array.isArray(item.reasons)) {
      for (const r of item.reasons) {
        if (r) reasons.add(String(r));
      }
    }
    if (item.flag) reasons.add(String(item.flag));
    if (Array.isArray(item.flags)) {
      for (const f of item.flags) {
        if (f) reasons.add(String(f));
      }
    }
    if (item.status && String(item.status).toLowerCase() !== 'ok') {
      reasons.add(String(item.status));
    }
    const speaker = String(item.speaker_id ?? item.speaker ?? '').toUpperCase();
    if (speaker === 'UNKNOWN') {
      reasons.add('unknown_speaker');
    }
    if (reasons.size === 0) {
      bump('unspecified');
    } else {
      for (const r of reasons) bump(r);
    }
  }

  return {
    total: list.length,
    by_reason: byReason,
    sample_ids: sampleIds,
  };
}

/**
 * Correlates signals from health, doctor, storage, providers, acquisitions,
 * log hotspots, catalog sync, embedded *arr, and Dubarr V2 into a ranked
 * incident list and overall status.
 */
export function buildHealthIncidents({
  target,
  health,
  healthLatencyMs = null,
  doctor = null,
  storage = null,
  providers = null,
  acquisitionsAnalysis = null,
  logHotspots = null,
  catalogSync = null,
  arrHealth = null,
  arrTasks = null,
  dubbing = null,
} = {}) {
  const incidents = [];
  const push = (severity, category, title, detail, recommendedNextTool) => {
    incidents.push({
      severity,
      category,
      title,
      detail,
      recommended_next_tool: recommendedNextTool,
    });
  };

  if (!health || health.error || health.status === 'error') {
    push(
      'critical',
      'reachability',
      'Flasharr health endpoint unreachable or unhealthy',
      health?.error || `Target ${target} did not return a healthy /api/health response.`,
      'flasharr_doctor',
    );
    return {
      overall_status: 'unreachable',
      incidents,
    };
  }

  if (typeof healthLatencyMs === 'number' && healthLatencyMs >= 2000) {
    push(
      'warning',
      'latency',
      'High /api/health latency',
      `/api/health responded in ${healthLatencyMs}ms (expected < 2000ms).`,
      'flasharr_doctor',
    );
  }

  const doctorChecks = Array.isArray(doctor?.checks) ? doctor.checks : [];
  for (const check of doctorChecks) {
    if (check.status === 'fail') {
      push(
        'critical',
        'doctor',
        check.title || check.id || 'System Doctor check failed',
        check.message || 'Check reported fail status.',
        'flasharr_doctor',
      );
    } else if (check.status === 'warn') {
      push(
        'warning',
        'doctor',
        check.title || check.id || 'System Doctor warning',
        check.message || 'Check reported warn status.',
        'flasharr_doctor',
      );
    }
  }

  if (Array.isArray(storage)) {
    for (const root of storage) {
      if (!root?.configured || !root.total_bytes) continue;
      const avail = Number(root.available_bytes ?? root.free_bytes ?? 0);
      if (avail < TWO_GIB) {
        push(
          'critical',
          'storage',
          `Critical free space on ${root.label || root.key}`,
          `${root.path} has ${(avail / (1024 ** 3)).toFixed(2)} GiB free (< 2 GiB).`,
          'flasharr_doctor',
        );
      } else if (avail < TEN_GIB) {
        push(
          'warning',
          'storage',
          `Low free space on ${root.label || root.key}`,
          `${root.path} has ${(avail / (1024 ** 3)).toFixed(2)} GiB free (< 10 GiB).`,
          'flasharr_doctor',
        );
      }
    }
  }

  if (Array.isArray(providers)) {
    const unhealthy = providers.filter(
      (p) => p && p.enabled !== false && p.last_check && p.last_check.healthy === false,
    );
    if (unhealthy.length > 0) {
      const names = unhealthy
        .slice(0, 5)
        .map((p) => `${p.name || p.plugin}: ${p.last_check.message || 'unhealthy'}`)
        .join('; ');
      push(
        'warning',
        'providers',
        `${unhealthy.length} enabled provider(s) unhealthy`,
        names,
        'flasharr_plugin_probe',
      );
    }
  }

  if (dubbing && dubbing.enabled) {
    if (dubbing.api_key_set === false) {
      push(
        'warning',
        'dubbing',
        'Dubarr V2 enabled without DUBBING_API_KEY',
        'Configure DUBBING_API_KEY in Settings -> Integrations -> Dubarr V2.',
        'flasharr_dubbing_debug',
      );
    } else if (dubbing.healthy === false) {
      push(
        'warning',
        'dubbing',
        'Dubarr V2 health check failed',
        dubbing.detail || 'Dubarr V2 service did not return a healthy response.',
        'flasharr_dubbing_debug',
      );
    }
  }

  if (acquisitionsAnalysis) {
    const stalls = acquisitionsAnalysis.suspected_stalls || [];
    if (stalls.length > 0) {
      const preview = stalls
        .slice(0, 3)
        .map((s) => `${s.id.slice(0, 8)} (${s.provider_label || 'unknown'}, idle ${s.idle_secs}s)`)
        .join(', ');
      push(
        'warning',
        'acquisitions',
        `${stalls.length} download(s) appear stalled`,
        preview,
        'flasharr_acquisitions_inspect',
      );
    } else if (acquisitionsAnalysis.slot_utilization?.all_slots_idle) {
      push(
        'warning',
        'acquisitions',
        'All download slots idle while jobs remain in downloading state',
        `${acquisitionsAnalysis.state_counts?.downloading ?? 0} item(s) show downloading at 0 B/s.`,
        'flasharr_acquisitions_inspect',
      );
    }

    const clusters = acquisitionsAnalysis.error_clusters || [];
    if (clusters.length > 0) {
      const top = clusters[0];
      push(
        'warning',
        'acquisitions',
        `Acquisition error cluster: ${top.error_class} (×${top.count})`,
        top.sample_message || top.pattern,
        'flasharr_acquisitions_inspect',
      );
    } else if ((acquisitionsAnalysis.state_counts?.failed ?? 0) > 0) {
      push(
        'warning',
        'acquisitions',
        `${acquisitionsAnalysis.state_counts.failed} acquisition(s) in failed state`,
        'Inspect failed items and retry once upstream issue is resolved.',
        'flasharr_acquisitions_inspect',
      );
    }
  }

  if (Array.isArray(logHotspots)) {
    for (const p of logHotspots) {
      if (p.level === 'ERROR' || (p.level === 'WARN' && p.count >= 5)) {
        push(
          'warning',
          'logs',
          `${p.level} log hotspot (×${p.count}): ${p.target}`,
          p.sample_message || p.pattern,
          'flasharr_logs_query',
        );
        if (incidents.filter((i) => i.category === 'logs').length >= 3) break;
      }
    }
  }

  if (catalogSync && (catalogSync.error || catalogSync.last_error)) {
    push(
      'warning',
      'catalog',
      'Fshare catalog sync reported an error',
      String(catalogSync.error || catalogSync.last_error),
      'flasharr_config_inspect',
    );
  }

  const arrItems = Array.isArray(arrHealth?.items)
    ? arrHealth.items
    : Array.isArray(arrHealth)
      ? arrHealth
      : [];
  if (arrItems.length > 0) {
    push(
      'warning',
      'library',
      `${arrItems.length} embedded *arr health issue(s)`,
      arrItems
        .slice(0, 3)
        .map((i) => i.message || i.type || 'health warning')
        .join('; '),
      'flasharr_library_debug',
    );
  }

  const taskItems = Array.isArray(arrTasks?.items)
    ? arrTasks.items
    : Array.isArray(arrTasks)
      ? arrTasks
      : [];
  const failedTasks = taskItems.filter(
    (t) => t && (t.last_error || String(t.status || '').toLowerCase() === 'failed'),
  );
  if (failedTasks.length > 0) {
    push(
      'warning',
      'library',
      `${failedTasks.length} embedded *arr task(s) failed`,
      failedTasks
        .slice(0, 3)
        .map((t) => `${t.name}: ${t.last_error || t.status}`)
        .join('; '),
      'flasharr_library_debug',
    );
  }

  incidents.sort((a, b) => (SEVERITY_RANK[b.severity] ?? 0) - (SEVERITY_RANK[a.severity] ?? 0));

  const hasCritical = incidents.some((i) => i.severity === 'critical');
  const hasWarning = incidents.some((i) => i.severity === 'warning');
  const overallStatus = hasCritical ? 'critical' : hasWarning ? 'degraded' : 'healthy';

  return {
    overall_status: overallStatus,
    incidents,
  };
}
