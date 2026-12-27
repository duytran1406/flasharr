import {
  dubbingStatusBadge,
  type BadgeTone,
} from '@media-set/core-ui';
import type {
  DubbingBatchApproveResponse,
  DubbingBatchRecord,
  DubbingHealthResponse,
  DubbingJobDetail,
  DubbingJobRecord,
  DubbingResumeStep,
  DubbingStageLogEntry,
  DubbingVoice,
  HybridAutoFallbackInfo,
  IntroOutroDetectedWindow,
  IntroOutroWindowMs,
  JobIntroOutroInfo,
  RecommendedFallbackVoice,
} from '$lib/api/dubbing';
import type { DubbingLiveEvent, DubbingQueueFilter } from '$lib/stores/dubbing.svelte';
import { AWAITING_STATUSES, DONE_STATUSES, RUNNING_STATUSES, STEP_INDEX, formatStageLabel, normalizeStatus } from './queueHelpers';
import type { PipelineStepView } from './queueHelpers';

export interface TelemetryPoolItem {
  name: string;
  label: string;
  baseMaxUnits: number;
  dynamicMaxUnits: number;
  reservedUnits: number;
  vipWaiters: number;
  activeCount: number;
  throttled: boolean;
}

export interface TelemetryGovernorView {
  zone: 'GREEN' | 'YELLOW' | 'ORANGE' | 'RED';
  activeNonreclaimableMb: number | null;
  fileCacheMb: number | null;
  memoryHighMb: number | null;
  memoryMaxMb: number | null;
  cpuSomeAvg10: number | null;
  vramFreeMb: number | null;
  ssdFreeGb: number | null;
}

export interface TelemetryWipView {
  wipJobs: number;
  activeMixJobs: number;
  totalQueued: number;
  queuedByStatus: Record<string, number>;
}

export interface TelemetryThroughput {
  epsPerHr: number;
  cuesPerMin: number;
}

export function computeThroughputMetrics(
  batches: DubbingBatchRecord[],
  health: DubbingHealthResponse | null,
): TelemetryThroughput {
  const stats = asRecord((health as Record<string, unknown> | null)?.stats);
  const explicitEps = asNum(stats?.eps_per_hr) ?? asNum((health as Record<string, unknown> | null)?.eps_per_hr);
  const explicitCpm = asNum(stats?.cues_per_min) ?? asNum((health as Record<string, unknown> | null)?.cues_per_min);

  let completedInLastHour = 0;
  let cuesInLastHour = 0;
  const now = Date.now();
  const oneHourMs = 3_600_000;

  for (const batch of batches) {
    const jobs = Array.isArray(batch.jobs) ? batch.jobs : [];
    for (const rawJob of jobs) {
      if (!rawJob || typeof rawJob !== 'object') continue;
      const job = rawJob as Record<string, unknown>;
      const status = normalizeStatus(job.status);
      const tsRaw = typeof job.updated_at === 'string' ? job.updated_at : typeof job.created_at === 'string' ? job.created_at : null;
      const ts = tsRaw ? Date.parse(tsRaw) : NaN;
      const isRecent = Number.isFinite(ts) && now - ts <= oneHourMs;
      if (!isRecent) continue;
      if (DONE_STATUSES.has(status)) {
        completedInLastHour += 1;
        const cueCount = asNum(job.dub_cue_count) ?? asNum(job.cue_count) ?? 0;
        cuesInLastHour += Math.max(0, cueCount);
      } else if (RUNNING_STATUSES.has(status)) {
        const cueCount = asNum(job.dub_cue_count) ?? asNum(job.cue_count) ?? 0;
        const progress = asNum(job.progress) ?? 0;
        if (cueCount > 0 && progress > 0) {
          cuesInLastHour += Math.round(cueCount * Math.min(1, Math.max(0, progress)));
        }
      }
    }
  }

  return {
    epsPerHr: explicitEps != null ? Math.max(0, Number(explicitEps.toFixed(1))) : completedInLastHour,
    cuesPerMin: explicitCpm != null ? Math.max(0, Number(explicitCpm.toFixed(1))) : Number((cuesInLastHour / 60).toFixed(1)),
  };
}

export interface TelemetryView {
  gpuName: string;
  gpuFreeMb: number | null;
  gpuUsedMb: number | null;
  gpuTotalMb: number | null;
  computeDevice: string;
  ttsProviderLabel: string;
  ttsConfigured: boolean;
  defaultModel: string;
  gpuLaneJobId: string | null;
  ioLaneJobId: string | null;
  monthlyCredits: number | null;
  publisherReady: boolean;
  jellyfinReachable: boolean;
  pools: TelemetryPoolItem[];
  governor: TelemetryGovernorView | null;
  wipLedger: TelemetryWipView | null;
}

const ORDERED_POOL_SPECS: ReadonlyArray<{ key: string; label: string }> = [
  { key: 'probe_nfs', label: 'PROBE_NFS' },
  { key: 'gpu_vram', label: 'GPU_VRAM' },
  { key: 'cpu_dsp', label: 'CPU_DSP' },
  { key: 'llm_net', label: 'LLM_NET' },
  { key: 'tts_synth', label: 'TTS_SYNTH' },
  { key: 'publish_io', label: 'PUBLISH_IO' },
];

export function asRecord(val: unknown): Record<string, unknown> | null {
  return val && typeof val === 'object' && !Array.isArray(val)
    ? (val as Record<string, unknown>)
    : null;
}

export function asNum(val: unknown): number | null {
  return typeof val === 'number' && Number.isFinite(val) ? val : null;
}

export function parseStringArray(val: unknown): string[] {
  if (!Array.isArray(val)) return [];
  return val
    .filter((entry): entry is string => typeof entry === 'string')
    .map((entry) => entry.trim())
    .filter(Boolean);
}

export function parseHybridAutoFallback(val: unknown): HybridAutoFallbackInfo | null {
  const rec = asRecord(val);
  if (!rec || typeof rec.applied !== 'boolean') return null;
  const badge = typeof rec.badge === 'string' ? rec.badge.trim() : '';
  return {
    applied: rec.applied,
    strategy: typeof rec.strategy === 'string' ? rec.strategy : '',
    unknown_count: asNum(rec.unknown_count) ?? 0,
    dub_cue_count: asNum(rec.dub_cue_count) ?? 0,
    unknown_pct: asNum(rec.unknown_pct) ?? 0,
    ...(asNum(rec.threshold_pct) != null ? { threshold_pct: asNum(rec.threshold_pct)! } : {}),
    voice_id: typeof rec.voice_id === 'string' && rec.voice_id.trim() ? rec.voice_id.trim() : null,
    voice_name:
      typeof rec.voice_name === 'string' && rec.voice_name.trim() ? rec.voice_name.trim() : null,
    badge,
    ...(typeof rec.bypassed_reason === 'string' && rec.bypassed_reason.trim()
      ? { bypassed_reason: rec.bypassed_reason.trim() }
      : {}),
  };
}

export function parseRecommendedFallbackVoice(val: unknown): RecommendedFallbackVoice | null {
  const rec = asRecord(val);
  if (!rec) return null;
  const voiceId = typeof rec.voice_id === 'string' ? rec.voice_id.trim() : '';
  if (!voiceId) return null;
  return {
    voice_id: voiceId,
    voice_name:
      typeof rec.voice_name === 'string' && rec.voice_name.trim()
        ? rec.voice_name.trim()
        : voiceId,
    provider: typeof rec.provider === 'string' ? rec.provider : '',
    source: typeof rec.source === 'string' ? rec.source : '',
  };
}

export interface FallbackVoiceOption {
  voiceId: string;
  name: string;
  gender: string | null;
  recommended: boolean;
}

/**
 * Merges `recommended_fallback_candidates`, `recommended_fallback_voice`, and
 * optional extra voices from `/api/dubbing/voices`, deduplicated by `voice_id`
 * with the recommended voice placed first.
 */
export function buildFallbackVoiceOptions(
  detail: DubbingJobDetail | null,
  extraVoices: DubbingVoice[] = [],
): FallbackVoiceOption[] {
  const out: FallbackVoiceOption[] = [];
  const byId = new Map<string, FallbackVoiceOption>();
  const primaryId = detail?.recommended_fallback_voice?.voice_id?.trim() || '';

  const push = (
    voiceIdRaw: unknown,
    nameRaw: unknown,
    genderRaw: unknown,
    recommended: boolean,
  ) => {
    const voiceId = typeof voiceIdRaw === 'string' ? voiceIdRaw.trim() : '';
    if (!voiceId) return;
    const name = typeof nameRaw === 'string' && nameRaw.trim() ? nameRaw.trim() : voiceId;
    const gender = typeof genderRaw === 'string' && genderRaw.trim() ? genderRaw.trim() : null;
    const existing = byId.get(voiceId);
    if (existing) {
      if (!existing.gender && gender) existing.gender = gender;
      if (recommended) existing.recommended = true;
      if (existing.name === existing.voiceId && name !== voiceId) existing.name = name;
      return;
    }
    const entry: FallbackVoiceOption = { voiceId, name, gender, recommended };
    byId.set(voiceId, entry);
    out.push(entry);
  };

  if (primaryId) {
    push(primaryId, detail?.recommended_fallback_voice?.voice_name ?? primaryId, null, true);
  }

  const candidates = Array.isArray(detail?.recommended_fallback_candidates)
    ? detail.recommended_fallback_candidates
    : [];
  for (const cand of candidates) {
    push(cand?.voice_id, cand?.name, cand?.gender, Boolean(cand?.recommended) || cand?.voice_id === primaryId);
  }

  for (const voice of extraVoices) {
    const labels = asRecord(voice?.labels);
    push(voice?.voice_id, voice?.name, labels?.gender, voice?.voice_id === primaryId);
  }

  out.sort((a, b) => Number(b.recommended) - Number(a.recommended));
  return out;
}

/** Formats an English summary toast for `POST /api/dubbing/batches/{id}/approve`. */
export function formatBatchApproveToast(
  res: DubbingBatchApproveResponse,
  strategyLabel = 'Recommended Fallback',
): string {
  const approvedCount = Array.isArray(res.approved_job_ids) ? res.approved_job_ids.length : 0;
  const skippedCount = Array.isArray(res.skipped_jobs) ? res.skipped_jobs.length : 0;
  const approvedWord = approvedCount === 1 ? 'job' : 'jobs';
  const base = `Approved ${approvedCount} ${approvedWord} (${strategyLabel}).`;
  return skippedCount > 0 ? `${base} ${skippedCount} skipped.` : base;
}

function parseDetectedWindow(val: unknown): IntroOutroDetectedWindow | null {
  const rec = asRecord(val);
  if (!rec) return null;
  const startMs = asNum(rec.start_ms);
  const endMs = asNum(rec.end_ms);
  if (startMs == null || endMs == null) return null;
  return {
    kind: typeof rec.kind === 'string' ? rec.kind : '',
    start_ms: startMs,
    end_ms: endMs,
    source: typeof rec.source === 'string' ? rec.source : '',
    confidence: asNum(rec.confidence),
  };
}

/** Safely parses Dubarr V4.4 `intro_outro` enrichment; returns `null` for legacy jobs. */
export function parseIntroOutro(val: unknown): JobIntroOutroInfo | null {
  const rec = asRecord(val);
  if (!rec) return null;
  const policy = typeof rec.policy === 'string' && rec.policy.trim() ? rec.policy.trim() : 'dub_all';
  const skippedCues = asNum(rec.skipped_cues) ?? 0;
  const introWindow = parseDetectedWindow(rec.intro_window);
  const outroWindow = parseDetectedWindow(rec.outro_window);
  const sources = parseStringArray(rec.sources);
  return {
    policy,
    skipped_cues: Math.max(0, Math.round(skippedCues)),
    intro_window: introWindow,
    outro_window: outroWindow,
    sources,
  };
}

export function formatIntroOutroPolicy(policy: string | null | undefined): string {
  switch ((policy ?? '').trim().toLowerCase()) {
    case 'skip_intro_outro':
      return 'Skip Intro & Outro';
    case 'skip_outro_only':
      return 'Skip Outro Only';
    case 'dub_all':
    default:
      return 'Dub All';
  }
}

/** Returns a concise pill label for enriched `intro_outro` info, or `null` when nothing notable applies. */
export function formatIntroOutroBadge(info: JobIntroOutroInfo | null | undefined): string | null {
  if (!info) return null;
  const policy = (info.policy ?? 'dub_all').trim().toLowerCase();
  if (policy === 'dub_all' && info.skipped_cues === 0 && !info.intro_window && !info.outro_window) {
    return null;
  }
  const label = formatIntroOutroPolicy(policy);
  const src = Array.isArray(info.sources) && info.sources.length > 0 ? ` (${info.sources.join(', ')})` : '';
  if (info.skipped_cues > 0) {
    return `${label} · ${info.skipped_cues} skipped${src}`;
  }
  return `${label}${src}`;
}

/** Validates an optional `[start_ms, end_ms]` pair where `0 <= start_ms < end_ms`. */
export function parseWindowMsPair(
  startRaw: string,
  endRaw: string,
  label: string,
): { value: IntroOutroWindowMs | null; error: string | null } {
  const s = startRaw.trim();
  const e = endRaw.trim();
  if (!s && !e) return { value: null, error: null };
  if (!s || !e) {
    return { value: null, error: `${label}: provide both start and end values (ms).` };
  }
  const start = Number(s);
  const end = Number(e);
  if (!Number.isInteger(start) || !Number.isInteger(end)) {
    return { value: null, error: `${label}: start and end must be whole integers (ms).` };
  }
  if (start < 0 || end <= start) {
    return { value: null, error: `${label}: requires 0 <= start_ms < end_ms.` };
  }
  return { value: [start, end], error: null };
}

export function extractTelemetry(health: DubbingHealthResponse | null): TelemetryView {
  const gpu = asRecord(health?.gpu);
  const compute = asRecord(health?.compute);
  const lanes = asRecord(health?.lanes);
  const gpuLane = asRecord(lanes?.gpu_lane);
  const ioLane = asRecord(lanes?.io_lane);
  const budget = asRecord(health?.budget);
  const monthly = asRecord(health?.monthly_stats);
  const publisher = asRecord(health?.publisher);

  const gpuName =
    typeof health?.gpu === 'string'
      ? health.gpu
      : typeof gpu?.name === 'string'
        ? gpu.name
        : 'GPU';

  const freeMb = asNum(gpu?.memory_free_mb);
  const totalMb = asNum(gpu?.memory_total_mb);
  const usedMb =
    asNum(gpu?.memory_used_mb) ?? (totalMb != null && freeMb != null ? Math.max(0, totalMb - freeMb) : null);

  const ttsProviderLabel =
    typeof health?.tts_provider_label === 'string' && health.tts_provider_label.trim()
      ? health.tts_provider_label
      : typeof health?.tts_provider === 'string' && health.tts_provider.trim()
        ? health.tts_provider
        : health?.nine_router_configured
          ? '9Router'
          : 'Unconfigured';

  const ttsConfigured = Boolean(
    health?.tts_configured ?? health?.nine_router_configured ?? health?.elevenlabs_configured,
  );

  const defaultModel =
    typeof health?.default_model === 'string' && health.default_model.trim()
      ? health.default_model
      : typeof health?.elevenlabs_default_model === 'string'
        ? health.elevenlabs_default_model
        : '—';

  const gpuJob =
    typeof gpuLane?.active_job_id === 'string' && gpuLane.active_job_id.trim()
      ? gpuLane.active_job_id
      : null;
  const ioJob =
    typeof ioLane?.active_job_id === 'string' && ioLane.active_job_id.trim()
      ? ioLane.active_job_id
      : null;

  const monthlyCredits =
    asNum(budget?.credits) ?? asNum(monthly?.credits) ?? asNum(monthly?.total_credits) ?? null;

  const publisherReady = Boolean(
    health?.publisher_configured ?? publisher?.configured ?? publisher?.enabled,
  );
  const jellyfinReachable = Boolean(health?.jellyfin_reachable ?? publisher?.jellyfin_reachable);

  const rawPools = asRecord(lanes?.pools);
  const pools: TelemetryPoolItem[] = [];
  if (rawPools) {
    for (const spec of ORDERED_POOL_SPECS) {
      const entry = asRecord(rawPools[spec.key]);
      if (!entry) continue;
      const baseMaxUnits = asNum(entry.base_max_units) ?? 0;
      const dynamicMaxUnits = asNum(entry.dynamic_max_units) ?? baseMaxUnits;
      const reservedUnits = asNum(entry.reserved_units) ?? 0;
      const vipWaiters = asNum(entry.vip_waiters) ?? 0;
      const activeCount = asNum(entry.active_count) ?? 0;
      pools.push({
        name: spec.key,
        label: spec.label,
        baseMaxUnits,
        dynamicMaxUnits,
        reservedUnits,
        vipWaiters,
        activeCount,
        throttled: dynamicMaxUnits < baseMaxUnits,
      });
    }
  }

  const rawGov = asRecord(lanes?.resource_governor);
  let governor: TelemetryGovernorView | null = null;
  if (rawGov) {
    const zoneRaw = String(rawGov.zone ?? 'GREEN').trim().toUpperCase();
    const zone: TelemetryGovernorView['zone'] =
      zoneRaw === 'YELLOW' || zoneRaw === 'ORANGE' || zoneRaw === 'RED' ? zoneRaw : 'GREEN';
    const sig = asRecord(rawGov.signals) ?? {};
    governor = {
      zone,
      activeNonreclaimableMb: asNum(sig.active_nonreclaimable_mb),
      fileCacheMb: asNum(sig.file_cache_mb),
      memoryHighMb: asNum(sig.memory_high_mb),
      memoryMaxMb: asNum(sig.memory_max_mb),
      cpuSomeAvg10: asNum(sig.cpu_some_avg10),
      vramFreeMb: asNum(sig.vram_free_mb) ?? freeMb,
      ssdFreeGb: asNum(sig.ssd_free_gb),
    };
  }

  const rawWip = asRecord(lanes?.wip_ledger);
  let wipLedger: TelemetryWipView | null = null;
  if (rawWip) {
    const queuedRaw = asRecord(rawWip.queued_by_status) ?? {};
    const queuedByStatus: Record<string, number> = {};
    let totalQueued = 0;
    for (const [k, v] of Object.entries(queuedRaw)) {
      const n = asNum(v) ?? 0;
      queuedByStatus[k] = n;
      totalQueued += n;
    }
    wipLedger = {
      wipJobs: asNum(rawWip.wip_jobs) ?? 0,
      activeMixJobs: asNum(rawWip.active_mix_jobs) ?? 0,
      totalQueued,
      queuedByStatus,
    };
  }

  return {
    gpuName,
    gpuFreeMb: freeMb,
    gpuUsedMb: usedMb,
    gpuTotalMb: totalMb,
    computeDevice: typeof compute?.device === 'string' ? compute.device : '—',
    ttsProviderLabel,
    ttsConfigured,
    defaultModel,
    gpuLaneJobId: gpuJob,
    ioLaneJobId: ioJob,
    monthlyCredits,
    publisherReady,
    jellyfinReachable,
    pools,
    governor,
    wipLedger,
  };
}

export function formatCredits(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return '—';
  if (value === 0) return '0';
  return Math.round(value).toLocaleString();
}

export function formatDurationSec(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds <= 0) return '—';
  const total = Math.round(seconds);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return m > 0 ? `${m}m ${String(s).padStart(2, '0')}s` : `${s}s`;
}

export function formatMsRange(startMs?: number | null, endMs?: number | null): string {
  const fmt = (ms: number) => {
    const totalSec = Math.max(0, Math.floor(ms / 1000));
    const m = Math.floor(totalSec / 60);
    const s = totalSec % 60;
    const frac = Math.floor((ms % 1000) / 100);
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}.${frac}`;
  };
  if (startMs == null && endMs == null) return '—';
  if (startMs != null && endMs != null) return `${fmt(startMs)} – ${fmt(endMs)}`;
  return fmt(startMs ?? endMs ?? 0);
}

export interface ActivityLogLine {
  id: string;
  ts: string | null;
  timeLabel: string;
  stage: string;
  stageLabel: string;
  progressPct: number | null;
  message: string;
  tone: 'info' | 'success' | 'warning' | 'danger' | 'neutral';
}

export function formatLogTime(ts: string | null | undefined): string {
  if (!ts || !ts.trim()) return '--:--:--';
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return '--:--:--';
  const hh = String(d.getHours()).padStart(2, '0');
  const mm = String(d.getMinutes()).padStart(2, '0');
  const ss = String(d.getSeconds()).padStart(2, '0');
  return `${hh}:${mm}:${ss}`;
}

function normalizeLogPct(progress: number | null | undefined): number | null {
  if (typeof progress !== 'number' || !Number.isFinite(progress)) return null;
  return progress > 1
    ? Math.min(100, Math.max(0, Math.round(progress)))
    : Math.min(100, Math.max(0, Math.round(progress * 100)));
}

function resolveLogTone(
  stage: string,
  level: string | undefined,
): ActivityLogLine['tone'] {
  const lv = (level ?? '').trim().toLowerCase();
  const st = stage.trim().toLowerCase();
  if (lv === 'error' || st === 'failed' || st === 'cancelled' || st === 'error') return 'danger';
  if (lv === 'warn' || lv === 'warning' || AWAITING_STATUSES.has(st) || st.startsWith('needs_')) {
    return 'warning';
  }
  if (lv === 'done' || DONE_STATUSES.has(st)) return 'success';
  if (st === 'queued' || st === 'preparing' || st === 'probing') return 'neutral';
  return 'info';
}

/**
 * Merges historical Dubarr `stage_log` entries with live WS activity events,
 * deduplicating consecutive/identical `(stage, message)` pairs and capping to 250 lines.
 */
export function mergeJobActivityLog(params: {
  stageLog?: DubbingStageLogEntry[] | null;
  liveLog?: DubbingStageLogEntry[] | null;
  currentStage?: string | null;
  currentMessage?: string | null;
  currentProgress?: number | null;
  currentError?: string | null;
  currentTs?: string | null;
}): ActivityLogLine[] {
  const combined: DubbingStageLogEntry[] = [
    ...(Array.isArray(params.stageLog) ? params.stageLog : []),
    ...(Array.isArray(params.liveLog) ? params.liveLog : []),
  ];

  const curStage = (params.currentStage ?? 'queued').trim() || 'queued';
  const curTs =
    typeof params.currentTs === 'string' && params.currentTs.trim()
      ? params.currentTs.trim()
      : null;
  if (params.currentMessage && params.currentMessage.trim()) {
    combined.push({
      stage: curStage,
      progress: params.currentProgress ?? null,
      message: params.currentMessage.trim(),
      ts: curTs,
    });
  }
  if (params.currentError && params.currentError.trim()) {
    combined.push({
      stage: 'failed',
      progress: params.currentProgress ?? null,
      message: params.currentError.trim(),
      ts: curTs,
      level: 'error',
    });
  }

  const out: ActivityLogLine[] = [];
  const seen = new Set<string>();
  for (let i = 0; i < combined.length; i += 1) {
    const raw = combined[i];
    if (!raw || typeof raw !== 'object') continue;
    const stage = String(raw.stage ?? 'queued').trim().toLowerCase() || 'queued';
    const message = String(raw.message ?? '').trim();
    if (!message) continue;
    const dedupeKey = `${stage}::${message}`;
    if (seen.has(dedupeKey)) continue;
    seen.add(dedupeKey);
    const ts = typeof raw.ts === 'string' && raw.ts.trim() ? raw.ts.trim() : null;
    out.push({
      id: dedupeKey,
      ts,
      timeLabel: formatLogTime(ts),
      stage,
      stageLabel: formatStageLabel(stage),
      progressPct: normalizeLogPct(raw.progress),
      message,
      tone: resolveLogTone(stage, raw.level),
    });
  }

  if (out.length > 250) {
    return out.slice(out.length - 250);
  }
  return out;
}

export interface StepLogLineView extends ActivityLogLine {
  deltaLabel: string;
}

export interface StepLogGroup {
  step: PipelineStepView;
  lines: StepLogLineView[];
  eventCount: number;
  durationSec: number | null;
  durationLabel: string | null;
  summary: string;
  shortSummary: string;
}

export function formatDeltaMs(deltaMs: number): string {
  if (!Number.isFinite(deltaMs) || deltaMs <= 0) return '';
  if (deltaMs < 1000) return `+${Math.round(deltaMs)}ms`;
  const sec = deltaMs / 1000;
  if (sec < 60) return `+${Math.round(sec)}s`;
  const m = Math.floor(sec / 60);
  const s = Math.round(sec % 60);
  return `+${m}m${s}s`;
}

export interface StageSubtaskItem {
  name: string;
  val: string;
  state: 'done' | 'run' | 'fail' | 'warn' | 'wait';
}

function getJobOptionsRecord(job: Partial<DubbingJobDetail> | null | undefined): Record<string, unknown> {
  return asRecord(job?.options) ?? asRecord(job?.options_override) ?? {};
}

export function resolveSeparationStepBadge(
  job: Partial<DubbingJobDetail> | null | undefined,
): 'duck' | '3-stem' | '2-stem' {
  const opts = getJobOptionsRecord(job);
  const ss = asRecord(job?.stage_summary) ?? {};
  const mixMode = String(opts.mix_mode ?? ss.mix_mode ?? '').trim().toLowerCase();
  if (mixMode === 'ducking') return 'duck';
  const sepMode = String(
    ss.separation_mode_used ?? opts.separation_mode ?? '3stem_roformer_bandit',
  )
    .trim()
    .toLowerCase();
  if (sepMode.startsWith('2stem')) return '2-stem';
  if (sepMode.startsWith('3stem')) return '3-stem';
  return '3-stem';
}

export function buildPipelineStepMetrics(
  job: Partial<DubbingJobDetail> | null | undefined,
  currentIdx: number,
): string[] {
  const ss = asRecord(job?.stage_summary) ?? {};
  const vp = asRecord(ss.vocal_policy) ?? {};
  const tr = asRecord(ss.timing_report) ?? {};
  const endDev = asRecord(tr.end_deviation_ms);
  const startDev = asRecord(tr.start_deviation_ms);
  const s = normalizeStatus(job?.status);
  const isDone = DONE_STATUSES.has(s);
  const isAwaiting = AWAITING_STATUSES.has(s);
  const progRaw = asNum(job?.progress) ?? 0;
  const prog = progRaw > 1 ? progRaw / 100 : progRaw;
  const cueCount = asNum(job?.cue_count) ?? 0;
  const speakerCount = asNum(job?.speaker_count) ?? 0;
  const unknownCount = asNum(job?.unknown_count) ?? 0;
  const actualCredits = asNum(job?.actual_credits) ?? 0;
  const keepOrigCount =
    (asNum(vp.keep_original_singing) ?? 0) + (asNum(vp.keep_original_sfx) ?? 0);

  const timingMetric =
    asNum(endDev?.p50) != null
      ? `p50 ${Math.round(asNum(endDev?.p50)!)}ms`
      : asNum(startDev?.p95) != null
        ? `p95 ${Math.round(asNum(startDev?.p95)!)}ms`
        : '';

  return [
    ss.source_audio_stream_index != null ? `0:${ss.source_audio_stream_index}` : '',
    prog >= 0.15 || currentIdx > 1 || isDone ? resolveSeparationStepBadge(job) : '',
    cueCount > 0 ? `${cueCount} cues` : '',
    speakerCount > 0 ? `${speakerCount} spk` : '',
    keepOrigCount > 0 ? `${keepOrigCount} orig` : '',
    isAwaiting ? `${unknownCount} unk` : currentIdx > 5 || isDone ? 'ok' : '',
    actualCredits > 0 ? `${Math.round(actualCredits).toLocaleString()} cr` : '',
    timingMetric,
    isDone ? 'ready' : '',
  ];
}

export function buildStageSubtasks(
  stepIndex: number,
  job: Partial<DubbingJobDetail> | null | undefined,
  stepState: 'done' | 'run' | 'fail' | 'warn' | 'wait',
): StageSubtaskItem[] {
  const opts = getJobOptionsRecord(job);
  const ss = asRecord(job?.stage_summary) ?? {};
  const vp = asRecord(ss.vocal_policy) ?? {};
  const cm = asRecord(ss.character_matcher) ?? {};
  const ed = asRecord(ss.emotion_director) ?? {};
  const qc = asRecord(ss.qc_report) ?? {};
  const seedVc = asRecord(ss.seed_vc);
  const donorSummary = asRecord(ss.unknown_donor_summary);
  const progRaw = asNum(job?.progress) ?? 0;
  const prog = progRaw > 1 ? progRaw / 100 : progRaw;
  const sub = (
    name: string,
    val: string | null | undefined,
    s: StageSubtaskItem['state'] = stepState,
  ): StageSubtaskItem => ({ name, val: val || '—', state: s });
  const phaseDot = (curP: number, startP: number, doneP: number): StageSubtaskItem['state'] =>
    stepState === 'done' || curP >= doneP
      ? 'done'
      : stepState === 'fail' && curP >= startP
        ? 'fail'
        : stepState === 'run' && curP >= startP
          ? 'run'
          : 'wait';

  const sourcePath = String(job?.source_path ?? job?.canonical_path ?? '').trim();
  const outputVideo = String(job?.output_video ?? ss.output_video ?? '').trim();
  const outputMka = String(job?.output_mka ?? ss.output_mka ?? '').trim();
  const cueCount = asNum(job?.cue_count) ?? 0;
  const speakerCount = asNum(job?.speaker_count) ?? 0;
  const unknownCount = asNum(job?.unknown_count) ?? 0;
  const actualCredits = asNum(job?.actual_credits) ?? 0;

  switch (stepIndex) {
    case 0:
      return [
        sub('Source file verification', sourcePath ? sourcePath.split('/').pop() : 'pending'),
        sub(
          'Audio track selection',
          ss.source_audio_stream_index != null ? `stream 0:${ss.source_audio_stream_index}` : 'auto',
        ),
        sub('Input source', String(job?.input_source ?? 'manual').toUpperCase()),
      ];
    case 1: {
      const sepMode = String(
        ss.separation_mode_used ?? opts.separation_mode ?? '3stem_roformer_bandit',
      ).trim();
      const mixMode = String(opts.mix_mode ?? '').trim().toLowerCase();
      const sepLabel =
        mixMode === 'ducking'
          ? 'Original ducking'
          : sepMode === '3stem_roformer_bandit'
            ? '3-Stem RoFormer + BandIt'
            : sepMode === '3stem_bandit'
              ? '3-Stem DnR (BandIt Plus)'
              : 'HTDemucs 2-Stem';
      const is3Stem = sepMode.toLowerCase().startsWith('3stem');
      return [
        sub('Mix strategy', sepLabel, phaseDot(prog, 0.15, 0.34)),
        sub(
          'Vocals & stems',
          prog >= 0.34
            ? is3Stem
              ? 'Speech · Music · SFX'
              : 'Ready'
            : stepState === 'run'
              ? 'Processing chunks…'
              : '—',
          phaseDot(prog, 0.15, 0.34),
        ),
        sub(
          'GPU execution',
          'CUDA (strict)',
          stepState === 'done' ? 'done' : stepState === 'run' ? 'run' : stepState,
        ),
      ];
    }
    case 2: {
      const enableAsr = Boolean(opts.enable_asr ?? true);
      const asrPolicy = String(opts.asr_backend_policy ?? 'whisper_only');
      const whisperModel = String(opts.whisper_model ?? 'large-v3');
      return [
        sub(
          'Subtitle probe',
          enableAsr ? 'Subtitles -> ASR fallback' : 'Embedded / external only',
          phaseDot(prog, 0.35, 0.38),
        ),
        sub(
          'ASR backend / model',
          enableAsr ? `${asrPolicy} · ${whisperModel}` : 'disabled',
          phaseDot(prog, 0.38, 0.48),
        ),
        sub(
          'Extracted cues',
          cueCount > 0 ? `${cueCount} cues` : stepState === 'run' ? 'Transcribing…' : '—',
          phaseDot(prog, 0.46, 0.48),
        ),
      ];
    }
    case 3: {
      const encoderUsed = typeof cm.encoder_used === 'string' && cm.encoder_used ? cm.encoder_used : null;
      const resolvedTotal = asNum(cm.resolved_total);
      return [
        sub(
          'Speaker encoder',
          encoderUsed ?? (speakerCount > 0 ? `${speakerCount} speakers` : 'ERes2NetV2 / CUDA'),
          phaseDot(prog, 0.5, 0.55),
        ),
        sub(
          'System One / casting verify',
          prog >= 0.55 ? (prog >= 0.61 ? 'Done' : 'Verifying…') : '—',
          phaseDot(prog, 0.55, 0.61),
        ),
        sub(
          'LLM discovery & attribution',
          resolvedTotal != null ? `+${resolvedTotal} matched` : prog >= 0.61 ? 'Running…' : '—',
          phaseDot(prog, 0.61, 0.67),
        ),
      ];
    }
    case 4: {
      const io = asRecord(job?.intro_outro) ?? asRecord(ss.intro_outro);
      const ioTxt = io
        ? `${String(io.policy ?? 'dub_all')} · ${asNum(io.skipped_cues) ?? 0} skipped`
        : String(opts.intro_outro_policy ?? 'dub_all');
      const emotionOn = Boolean(opts.enable_emotion_director ?? true);
      const taggedCount = asNum(ed.tagged_count);
      const keepSing = asNum(vp.keep_original_singing) ?? 0;
      const keepSfx = asNum(vp.keep_original_sfx) ?? 0;
      return [
        sub('Translation pass', 'Single-pass parallel Vietnamese', phaseDot(prog, 0.68, 0.73)),
        sub(
          'Emotion Director (v3)',
          emotionOn ? (taggedCount != null ? `${taggedCount} tagged` : 'Enabled') : 'Disabled',
          phaseDot(prog, 0.68, 0.73),
        ),
        sub(
          'Vocal policy',
          keepSing > 0 || keepSfx > 0 ? `${keepSing} sing · ${keepSfx} sfx` : 'Standard',
          phaseDot(prog, 0.68, 0.73),
        ),
        sub('Intro / Outro', ioTxt, phaseDot(prog, 0.48, 0.5)),
      ];
    }
    case 5:
      return [
        sub('Review mode', String(opts.review_mode ?? 'exceptions_only')),
        sub('Auto-approve policy', opts.auto_approve ? 'Conditional' : 'Manual approval'),
        sub('Flagged exceptions', `${asNum(ss.review_item_count) ?? 0} items · ${unknownCount} UNKNOWN`),
      ];
    case 6: {
      const mdl = String(opts.model ?? 'eleven_v4');
      const seedConverted = asNum(seedVc?.converted_cues);
      const v5Seed =
        seedConverted != null && seedConverted > 0
          ? `Seed-VC (${seedConverted})`
          : opts.enable_seed_vc === false
            ? 'Seed-VC OFF'
            : 'Seed-VC';
      const uniqueDonors = asNum(donorSummary?.unique_donors);
      const v5Donor =
        uniqueDonors != null && uniqueDonors > 0
          ? `Per-Cluster Donor (${uniqueDonors})`
          : 'Per-Cluster Donor';
      return [
        sub('TTS model', `${mdl}${opts.dry_run ? ' (dry run)' : ''}`),
        sub('V5 Voice Engine', `${v5Seed} · ${v5Donor}`),
        sub('Credits used', actualCredits > 0 ? `${Math.round(actualCredits).toLocaleString()} cr` : '0 cr'),
      ];
    }
    case 7: {
      const warnings = Array.isArray(qc.warnings) ? qc.warnings : [];
      return [
        sub('Audio mix & ducking', String(opts.mix_mode ?? 'broadcast_v5'), phaseDot(prog, 0.91, 0.93)),
        sub(
          'Video remux',
          prog >= 0.94 ? 'Done' : prog >= 0.93 ? 'Muxing…' : '—',
          phaseDot(prog, 0.93, 0.94),
        ),
        sub('QC warnings', `${warnings.length} warnings`, phaseDot(prog, 0.94, 0.96)),
      ];
    }
    default:
      return [
        sub('Output video', outputVideo ? outputVideo.split('/').pop() : 'pending'),
        sub('Output audio', outputMka ? outputMka.split('/').pop() : 'pending'),
        sub('Final state', String(job?.status ?? 'queued')),
      ];
  }
}

export function extractV6TelemetryBadges(stageSummary: unknown): string[] {
  const ss = asRecord(stageSummary);
  if (!ss) return [];
  const v6t = asRecord(ss.v6_telemetry);
  if (!v6t) return [];
  const badges: string[] = [];
  const roformer = asRecord(v6t.roformer);
  if (roformer) {
    badges.push(`RoFormer: ${String(roformer.mode_used ?? roformer.mode_requested ?? '—')}`);
  }
  const asr = asRecord(v6t.asr_backend);
  if (asr) {
    badges.push(`ASR: ${String(asr.policy ?? '—')}/${String(asr.model_size ?? '—')}`);
  }
  const mmsFa = asRecord(v6t.mms_fa);
  if (mmsFa) {
    badges.push(`MMS_FA: ${mmsFa.active ? 'ON' : mmsFa.enabled ? 'ready' : 'OFF'}`);
  }
  const overlap = asRecord(v6t.overlap_splits);
  if (overlap) {
    badges.push(`Overlap splits: ${asNum(overlap.sub_cues) ?? 0}`);
  }
  const honorifics = asRecord(v6t.vlm_honorifics);
  if (honorifics) {
    badges.push(
      `Honorifics: ${(asNum(honorifics.cached_pairs) ?? 0) + (asNum(honorifics.new_pairs) ?? 0)} pairs`,
    );
  }
  const flashsr = asRecord(v6t.flashsr_48k);
  if (flashsr) {
    badges.push(`FlashSR 48k: ${flashsr.enabled ? 'ON' : 'OFF'}`);
  }
  const nonverbal = asRecord(v6t.nonverbal_splices);
  if (nonverbal) {
    badges.push(`Non-verbal splices: ${asNum(nonverbal.spliced) ?? 0}`);
  }
  const acoustics = asRecord(v6t.acoustic_transfer);
  if (acoustics) {
    badges.push(`Acoustics: ${asNum(acoustics.profiles) ?? 0} cues`);
  }
  const selfHeal = asRecord(v6t.self_healing_qc);
  if (selfHeal) {
    badges.push(
      `QC retakes: ${asNum(selfHeal.retaken) ?? 0}/${asNum(selfHeal.max_retakes) ?? 12}`,
    );
  }
  return badges;
}

export function groupActivityLogByStep(
  lines: ActivityLogLine[],
  steps: PipelineStepView[],
): StepLogGroup[] {
  const buckets = new Map<string, ActivityLogLine[]>();
  for (const step of steps) {
    buckets.set(step.id, []);
  }
  for (const line of lines) {
    const idx = line.stage in STEP_INDEX ? STEP_INDEX[line.stage] : 0;
    const targetStep = steps[idx] ?? steps[0];
    if (!targetStep) continue;
    buckets.get(targetStep.id)?.push(line);
  }

  return steps.map((step) => {
    const stepLines = buckets.get(step.id) ?? [];
    const linesWithDelta: StepLogLineView[] = stepLines.map((line, i) => {
      const tsMs = line.ts ? Date.parse(line.ts) : Number.NaN;
      const prevMs = i > 0 && stepLines[i - 1]?.ts ? Date.parse(stepLines[i - 1].ts!) : Number.NaN;
      return {
        ...line,
        deltaLabel:
          Number.isFinite(tsMs) && Number.isFinite(prevMs) ? formatDeltaMs(tsMs - prevMs) : '',
      };
    });
    const timestamps = stepLines
      .map((l) => (l.ts ? Date.parse(l.ts) : Number.NaN))
      .filter((n) => Number.isFinite(n));
    const durationSec =
      timestamps.length >= 2
        ? Math.max(0, Math.round((Math.max(...timestamps) - Math.min(...timestamps)) / 1000))
        : null;
    const durationLabel = durationSec != null && durationSec > 0 ? formatDurationSec(durationSec) : null;
    const parts: string[] = [];
    if (step.cached) parts.push('cached');
    if (stepLines.length > 0) {
      parts.push(`${stepLines.length} ${stepLines.length === 1 ? 'event' : 'events'}`);
    } else if (!step.cached) {
      parts.push('no events');
    }
    if (durationLabel) parts.push(durationLabel);

    const shortParts: string[] = [];
    if (stepLines.length > 0) shortParts.push(`${stepLines.length} ev`);
    if (durationLabel) shortParts.push(durationLabel);

    return {
      step,
      lines: linesWithDelta,
      eventCount: stepLines.length,
      durationSec,
      durationLabel,
      summary: parts.join(' · '),
      shortSummary: shortParts.join(' · '),
    };
  });
}
