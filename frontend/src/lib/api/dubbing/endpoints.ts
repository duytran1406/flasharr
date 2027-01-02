import { del, delWithBody, get, patch, post, put } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { DubbingConfigDto } from '$lib/api/generated/DubbingConfigDto';
import type { DubbingHandoverContextDto } from '$lib/api/generated/DubbingHandoverContextDto';
import type { DubbingHandoverItemDto } from '$lib/api/generated/DubbingHandoverItemDto';
import type { DubbingScopeDto } from '$lib/api/generated/DubbingScopeDto';
import type { SyncRosterRequestDto } from '$lib/api/generated/SyncRosterRequestDto';
import type { UpdateDubbingConfigRequest } from '$lib/api/generated/UpdateDubbingConfigRequest';
import { cleanApprovePayload, stripForbiddenV62Keys } from './core';
import type { BatchPendingOptionsPatchRequest, DownstreamOptionsPatchRequest, DubbingApprovePayload, DubbingCapabilitiesResponse, DubbingCapabilityOption, DubbingCastingUpdatePayload, DubbingComputeDevice, DubbingDegradation, DubbingGateInfo, DubbingHealthResponse, DubbingLlmModelEntry, DubbingLlmProvider, DubbingOptionsOverride, DubbingPreviewResponse, DubbingProviderModelsResponse, DubbingQcReport, DubbingTimingStats, DubbingTtsProvider, DynamicOptionMeta, DynamicSelectOption, HybridAutoFallbackInfo, IntroOutroPolicy, JobIntroOutroInfo, LlmTaskGroupKey, LlmTaskModels, LlmTaskPresetId, RecommendedFallbackCandidate, RecommendedFallbackVoice, SeriesBiblePutRequest, SeriesBibleRecord, SeriesBibleRegenerateRequest, SeriesPoliciesResponse, SeriesPolicyRecord, SeriesPolicyUpsertRequest, UnknownFallbackStrategy, WizardCastingRequest, WizardCastingResponse, WizardInferGenreRequest, WizardInferGenreResponse, WizardPreflightRequest, WizardPreflightResponse } from './core';

export interface DubbingProviderTestResponse {
  ok?: boolean;
  status?: string;
  latency_ms?: number;
  detail?: string;
  message?: string;
  error?: string;
  models_count?: number;
  [key: string]: unknown;
}

export const LLM_TASK_GROUPS: ReadonlyArray<{
  key: LlmTaskGroupKey;
  label: string;
  description: string;
}> = [
  {
    key: 'bible_glossary',
    label: 'Series Bible & Glossary',
    description: 'Localized character names, terminology, and honorific rules.',
  },
  {
    key: 'attribution_casting',
    label: 'Attribution & Casting',
    description: 'Speaker attribution and character-to-voice casting.',
  },
  {
    key: 'translation_emotion',
    label: 'Translation & Emotion',
    description: 'Natural Vietnamese translation and expressive emotion tags.',
  },
  {
    key: 'vlm_scene',
    label: 'VLM Scene Pragmatics',
    description: 'Default: Standard · 75s timeout. Filtered to vision-capable models.',
  },
  {
    key: 'shorten_qc',
    label: 'Shorten & Self-Healing QC',
    description: 'Cue length tightening and automatic timing repair.',
  },
  {
    key: 'systemone_verifier',
    label: 'System-1 Verifier',
    description: 'Optional fast verifier pass. Filtered to System-1 capable models.',
  },
];

/**
 * Normalizes raw LLM model entries from Dubarr and ALWAYS hides embedding models.
 */
export function normalizeLlmModels(
  raw: ReadonlyArray<string | DubbingLlmModelEntry> | null | undefined,
): DubbingLlmModelEntry[] {
  if (!Array.isArray(raw)) return [];
  const out: DubbingLlmModelEntry[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (typeof item === 'string') {
      const id = item.trim();
      if (!id || seen.has(id)) continue;
      seen.add(id);
      out.push({ id, label: id });
      continue;
    }
    if (!item || typeof item !== 'object') continue;
    if (item.embedding === true) continue;
    const rawId =
      typeof item.id === 'string'
        ? item.id
        : typeof item.name === 'string'
          ? item.name
          : '';
    const id = rawId.trim();
    if (!id || seen.has(id)) continue;
    seen.add(id);
    out.push({
      ...item,
      id,
      label:
        (typeof item.label === 'string' && item.label.trim()) ||
        (typeof item.name === 'string' && item.name.trim()) ||
        id,
    });
  }
  return out;
}

/**
 * Builds `LucianSelect` options for one of the 6 LLM task routing groups.
 * - Always hides `embedding === true` models.
 * - `vlm_scene`: filters to `vision === true`, includes `"Standard"` and `"disabled"`.
 * - `systemone_verifier`: filters to `systemone === true`, includes `"disabled"`.
 */
export function buildLlmTaskModelOptions(
  group: LlmTaskGroupKey,
  models: ReadonlyArray<DubbingLlmModelEntry> | null | undefined,
  currentValue?: string | null,
): DynamicSelectOption[] {
  const safeModels = (models ?? []).filter((m) => m && m.id && m.embedding !== true);
  const options: DynamicSelectOption[] = [];
  const seen = new Set<string>();
  const pushOpt = (value: string, label: string, sub?: string) => {
    const clean = value.trim();
    if (!clean || seen.has(clean)) return;
    seen.add(clean);
    options.push(sub ? { value: clean, label, sub } : { value: clean, label });
  };

  if (group === 'vlm_scene') {
    pushOpt('Standard', 'Standard', 'Default · 75s timeout');
    for (const m of safeModels) {
      if (m.vision === true) {
        pushOpt(m.id, m.label || m.id, m.description || (m.tier ? String(m.tier) : 'Vision'));
      }
    }
    pushOpt('disabled', 'Disabled', 'Skip VLM scene pragmatics');
  } else if (group === 'systemone_verifier') {
    pushOpt('disabled', 'Disabled', 'Skip System-1 verifier');
    for (const m of safeModels) {
      if (m.systemone === true) {
        pushOpt(m.id, m.label || m.id, m.description || (m.tier ? String(m.tier) : 'System-1'));
      }
    }
  } else {
    pushOpt('Standard', 'Standard', 'Balanced studio default');
    pushOpt('Economy', 'Economy', 'Lower latency & cost');
    for (const m of safeModels) {
      const tags: string[] = [];
      if (m.tier) tags.push(String(m.tier));
      if (m.vision) tags.push('vision');
      if (m.systemone) tags.push('systemone');
      pushOpt(m.id, m.label || m.id, m.description || tags.join(' · ') || undefined);
    }
  }

  const current = typeof currentValue === 'string' ? currentValue.trim() : '';
  if (current && !seen.has(current)) {
    pushOpt(current, current, 'Current');
  }
  return options;
}

/**
 * Generates a deterministic 6-group routing map for Quick Presets (`studio_hybrid`,
 * `all_standard`, `economy`), preferring server-supplied presets when provided.
 */
export function buildLlmTaskPreset(
  preset: LlmTaskPresetId,
  models: ReadonlyArray<DubbingLlmModelEntry> | null | undefined,
  serverPresets?: Partial<Record<LlmTaskPresetId, LlmTaskModels>> | null,
): Required<LlmTaskModels> {
  const safeModels = (models ?? []).filter((m) => m && m.id && m.embedding !== true);
  const firstSystemOne = safeModels.find((m) => m.systemone === true)?.id ?? 'disabled';
  const economyCandidate =
    safeModels.find((m) =>
      /flash|haiku|lite|small|economy|fast/i.test(`${m.id} ${m.tier ?? ''}`) ||
      /(?:^|[-_])mini(?:$|[-_])/i.test(`${m.id} ${m.tier ?? ''}`),
    )?.id ?? 'Economy';
  const studioCandidate =
    safeModels.find(
      (m) =>
        !(
          /flash|haiku|lite|small|economy|fast/i.test(`${m.id} ${m.tier ?? ''}`) ||
          /(?:^|[-_])mini(?:$|[-_])/i.test(`${m.id} ${m.tier ?? ''}`)
        ) &&
        /pro|sonnet|gpt-4|gemini-2\.5-pro|opus|reason|standard/i.test(`${m.id} ${m.tier ?? ''}`),
    )?.id ?? 'Standard';

  let base: Required<LlmTaskModels>;
  if (preset === 'all_standard') {
    base = {
      bible_glossary: 'Standard',
      attribution_casting: 'Standard',
      translation_emotion: 'Standard',
      vlm_scene: 'Standard',
      shorten_qc: 'Standard',
      systemone_verifier: 'Standard',
    };
  } else if (preset === 'economy') {
    base = {
      bible_glossary: economyCandidate,
      attribution_casting: economyCandidate,
      translation_emotion: economyCandidate,
      vlm_scene: 'disabled',
      shorten_qc: economyCandidate,
      systemone_verifier: 'disabled',
    };
  } else {
    base = {
      bible_glossary: studioCandidate,
      attribution_casting: studioCandidate,
      translation_emotion: studioCandidate,
      vlm_scene: 'Standard',
      shorten_qc: economyCandidate,
      systemone_verifier: firstSystemOne,
    };
  }

  const override = serverPresets?.[preset];
  if (!override || typeof override !== 'object') return base;
  return {
    bible_glossary: override.bible_glossary?.trim() || base.bible_glossary,
    attribution_casting: override.attribution_casting?.trim() || base.attribution_casting,
    translation_emotion: override.translation_emotion?.trim() || base.translation_emotion,
    vlm_scene: override.vlm_scene?.trim() || base.vlm_scene,
    shorten_qc: override.shorten_qc?.trim() || base.shorten_qc,
    systemone_verifier: override.systemone_verifier?.trim() || base.systemone_verifier,
  };
}

export interface DubbingRuntimeSettings {
  tts_provider: DubbingTtsProvider | string;
  tts_provider_label?: string;
  tts_configured?: boolean;
  elevenlabs_default_model: string;
  nine_router_url: string;
  nine_router_api_key_configured?: boolean;
  vibi_api_url: string;
  vibi_api_key_configured?: boolean;
  vibi_spending_mode: string;
  vibi_language_code: string;
  elevenlabs_api_key_configured?: boolean;
  llm_provider?: DubbingLlmProvider | string;
  llm_base_url?: string;
  llm_api_key_configured?: boolean;
  llm_task_models?: LlmTaskModels;
  compute_device: DubbingComputeDevice | string;
  allow_cpu_fallback: boolean;
  default_enable_asr: boolean;
  default_whisper_model: string;
  asr_backend_policy?: string;
  default_voice_mode?: 'multi_voice' | 'single_voice' | string;
  default_mix_mode?: 'broadcast_v5' | 'demucs' | 'ducking' | string;
  default_enable_emotion_director?: boolean;
  qc_asr_spot_check_enabled?: boolean;
  separation_mode?: string;
  speaker_encoder_backend?: string;
  preferred_vi_accent?: string;
  enable_sensevoice_ser?: boolean;
  enable_seed_vc?: boolean;
  seed_vc_diffusion_steps?: number;
  enable_flashsr_48k?: boolean;
  enable_acoustic_transfer?: boolean;
  enable_per_cluster_unknown_donor?: boolean;
  enable_broadcast_mix?: boolean;
  unknown_auto_fallback_threshold_pct?: number;
  unknown_fallback_strategy?: UnknownFallbackStrategy | string;
  default_intro_outro_policy?: IntroOutroPolicy | string;
  enable_segment_db_lookup?: boolean;
  gpu_min_vram_demucs_mb?: number;
  gpu_min_vram_whisper_mb?: number;
  gpu_min_vram_diarize_mb?: number;
  gpu_min_vram_seedvc_mb?: number;
  published_scratch_ttl_hours?: number;
  publisher_url?: string;
  flasharr_url?: string;
  allowed_media_subdirs?: string;
  media_mount_root?: string;
  canonical_media_root?: string;
  allow_unauth_lan?: boolean;
  [key: string]: unknown;
}

export interface DubbingRuntimeSettingsUpdate {
  tts_provider?: string;
  elevenlabs_default_model?: string;
  nine_router_url?: string;
  nine_router_api_key?: string;
  clear_nine_router_api_key?: boolean;
  vibi_api_url?: string;
  vibi_api_key?: string;
  clear_vibi_api_key?: boolean;
  vibi_spending_mode?: string;
  vibi_language_code?: string;
  elevenlabs_api_key?: string;
  clear_elevenlabs_api_key?: boolean;
  llm_provider?: DubbingLlmProvider | string;
  llm_base_url?: string;
  llm_api_key?: string;
  clear_llm_api_key?: boolean;
  llm_task_models?: LlmTaskModels;
  compute_device?: string;
  allow_cpu_fallback?: boolean;
  default_enable_asr?: boolean;
  default_whisper_model?: string;
  asr_backend_policy?: string;
  default_voice_mode?: 'multi_voice' | 'single_voice' | string;
  default_mix_mode?: 'broadcast_v5' | 'demucs' | 'ducking' | string;
  default_enable_emotion_director?: boolean;
  qc_asr_spot_check_enabled?: boolean;
  separation_mode?: string;
  speaker_encoder_backend?: string;
  preferred_vi_accent?: string;
  enable_sensevoice_ser?: boolean;
  enable_seed_vc?: boolean;
  seed_vc_diffusion_steps?: number;
  enable_flashsr_48k?: boolean;
  enable_acoustic_transfer?: boolean;
  enable_per_cluster_unknown_donor?: boolean;
  enable_broadcast_mix?: boolean;
  unknown_auto_fallback_threshold_pct?: number;
  unknown_fallback_strategy?: UnknownFallbackStrategy | string;
  default_intro_outro_policy?: IntroOutroPolicy | string;
  enable_segment_db_lookup?: boolean;
  gpu_min_vram_demucs_mb?: number;
  gpu_min_vram_whisper_mb?: number;
  gpu_min_vram_diarize_mb?: number;
  gpu_min_vram_seedvc_mb?: number;
  published_scratch_ttl_hours?: number;
  publisher_url?: string;
  flasharr_url?: string;
  allowed_media_subdirs?: string;
  allow_unauth_lan?: boolean;
}

/**
 * Extracts normalized option IDs and any server-supplied label/description metadata
 * from a capabilities array containing either bare strings or descriptor objects.
 */
export function normalizeCapabilityOptionList(
  raw: readonly DubbingCapabilityOption[] | null | undefined,
): { values: string[]; discoveredMeta: Record<string, DynamicOptionMeta> } {
  const values: string[] = [];
  const discoveredMeta: Record<string, DynamicOptionMeta> = {};
  if (!Array.isArray(raw)) return { values, discoveredMeta };

  for (const entry of raw) {
    if (typeof entry === 'string') {
      const value = entry.trim();
      if (value && !values.includes(value)) {
        values.push(value);
      }
      continue;
    }
    if (!entry || typeof entry !== 'object') continue;
    const rawValue = typeof entry.id === 'string' ? entry.id : entry.value;
    const value = typeof rawValue === 'string' ? rawValue.trim() : '';
    if (!value) continue;
    if (!values.includes(value)) {
      values.push(value);
    }
    const label =
      typeof entry.label === 'string' && entry.label.trim()
        ? entry.label.trim()
        : typeof entry.name === 'string' && entry.name.trim()
          ? entry.name.trim()
          : undefined;
    const sub =
      typeof entry.sub === 'string' && entry.sub.trim()
        ? entry.sub.trim()
        : typeof entry.description === 'string' && entry.description.trim()
          ? entry.description.trim()
          : undefined;
    if (label || sub) {
      discoveredMeta[value] = { label, sub };
    }
  }
  return { values, discoveredMeta };
}

/**
 * Merges server-discovered capability options with the current persisted value
 * without ever clamping or discarding unknown future values returned by Dubarr.
 */
export function mergeDynamicOptions(
  discovered: readonly DubbingCapabilityOption[] | null | undefined,
  currentValue: string | null | undefined,
  metaMap: Record<string, DynamicOptionMeta> = {},
): DynamicSelectOption[] {
  const { values, discoveredMeta } = normalizeCapabilityOptionList(discovered);
  const ordered = values.length > 0 ? [...values] : Object.keys(metaMap);
  const current = typeof currentValue === 'string' ? currentValue.trim() : '';
  if (current && !ordered.includes(current)) {
    ordered.push(current);
  }
  return ordered.map((value) => {
    const label = discoveredMeta[value]?.label ?? metaMap[value]?.label ?? value;
    const sub = discoveredMeta[value]?.sub ?? metaMap[value]?.sub;
    return sub ? { value, label, sub } : { value, label };
  });
}

/**
 * Builds the dynamic Default TTS Model option list from:
 * 1) `capabilities.tts_models`
 * 2) `Object.keys(health.budget?.credit_multipliers ?? {})` (plus `capabilities.credit_multipliers`)
 * 3) `settings.elevenlabs_default_model` (current value)
 * Attaches `credit_multipliers[id]` to `sub` so future models (e.g. `eleven_v4`, `eleven_v4_turbo`)
 * appear automatically with accurate cost hints.
 */
export function buildTtsModelOptions(
  capabilities: DubbingCapabilitiesResponse | null | undefined,
  health: DubbingHealthResponse | null | undefined,
  currentModel: string | null | undefined,
  metaMap: Record<string, DynamicOptionMeta> = {},
): DynamicSelectOption[] {
  const { values: capModels, discoveredMeta } = normalizeCapabilityOptionList(
    capabilities?.tts_models,
  );
  const multipliers: Record<string, number> = {
    ...(capabilities?.credit_multipliers ?? {}),
    ...(health?.budget?.credit_multipliers ?? {}),
  };
  const ordered: string[] = [];
  const pushUnique = (id: string) => {
    const trimmed = id.trim();
    if (trimmed && !ordered.includes(trimmed)) {
      ordered.push(trimmed);
    }
  };
  for (const id of capModels) pushUnique(id);
  for (const id of Object.keys(multipliers)) pushUnique(id);
  if (typeof currentModel === 'string') pushUnique(currentModel);
  if (ordered.length === 0) {
    for (const id of Object.keys(metaMap)) pushUnique(id);
  }

  return ordered.map((value) => {
    const mult = multipliers[value];
    const multText =
      typeof mult === 'number' && Number.isFinite(mult) ? `${mult}x credits` : undefined;
    const baseSub = discoveredMeta[value]?.sub ?? metaMap[value]?.sub;
    const sub = baseSub && multText ? `${baseSub} · ${multText}` : (multText ?? baseSub);
    const label = discoveredMeta[value]?.label ?? metaMap[value]?.label ?? value;
    return sub ? { value, label, sub } : { value, label };
  });
}

export interface DubbingJobStageSummary {
  source_audio_stream_index?: number | null;
  vocal_policy?: Record<string, unknown> | string | null;
  character_matcher?: Record<string, unknown> | string | null;
  emotion_director?: Record<string, unknown> | string | boolean | null;
  separation_mode_used?: string | null;
  seed_vc?: Record<string, unknown> | null;
  unknown_donor_summary?: Record<string, unknown> | null;
  intro_outro?: JobIntroOutroInfo | null;
  v6_telemetry?: Record<string, unknown> | null;
  timing_report?: {
    start_deviation_ms?: DubbingTimingStats;
    end_deviation_ms?: DubbingTimingStats;
    p50?: number;
    [key: string]: unknown;
  } | null;
  qc_report?: DubbingQcReport | null;
  output_mka?: string | null;
  output_video?: string | null;
  review_item_count?: number | null;
  [key: string]: unknown;
}

export interface DubbingJobRecord {
  id?: string;
  job_id?: string;
  batch_id?: string | null;
  label?: string | null;
  title?: string | null;
  season_number?: number | null;
  episode_number?: number | null;
  status?: string | null;
  stage?: string | null;
  phase?: string | null;
  progress?: number | null;
  credits?: number | null;
  actual_credits?: number | null;
  estimated_credits?: number | null;
  duration_ms?: number | null;
  duration_seconds?: number | null;
  duration_sec?: number | null;
  elapsed_seconds?: number | null;
  started_at?: string | null;
  completed_at?: string | null;
  source_path?: string | null;
  canonical_path?: string | null;
  output_video?: string | null;
  output_mka?: string | null;
  input_source?: 'flasharr' | 'manual' | string | null;
  job_type?: 'dub' | 'sub' | string | null;
  error?: string | null;
  message?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
  cue_count?: number | null;
  unknown_count?: number | null;
  dub_cue_count?: number | null;
  unknown_pct?: number | null;
  review_item_count?: number | null;
  speaker_count?: number | null;
  checkpoints?: string[] | null;
  failed_at_step?: string | null;
  resumable_from_step?: string | null;
  hybrid_auto_fallback?: HybridAutoFallbackInfo | null;
  recommended_fallback_voice?: RecommendedFallbackVoice | null;
  recheck_reasons?: string[] | null;
  recheck_hard_blockers?: string[] | null;
  intro_outro?: JobIntroOutroInfo | null;
  gate_info?: DubbingGateInfo | null;
  options_override?: DubbingOptionsOverride | null;
  queue_order?: number | null;
  batch_queue_order?: number | null;
  pause_after_translate?: boolean | null;
  degradations?: DubbingDegradation[] | null;
  [key: string]: unknown;
}

export type DubbingJob = DubbingJobRecord;

export type DubbingResumeStep =
  | 'auto'
  | 'demucs'
  | 'transcribing'
  | 'diarizing'
  | 'translating'
  | 'synthesizing'
  | 'mixing'
  | 'publishing';

export interface RetryDubbingJobRequest {
  from_step?: DubbingResumeStep | string;
  enable_asr?: boolean;
  reconcile_tts_holds?: boolean;
}

export interface ReconcileDubbingJobTtsRequest {
  resume?: boolean;
  clear_provider_hold?: boolean;
}

export type DubbingQuickRecoveryKind = 'retry_asr' | 'reconcile_tts' | 'retry_publish';

export interface DubbingStageLogEntry {
  stage?: string | null;
  progress?: number | null;
  message?: string | null;
  ts?: string | null;
  level?: 'info' | 'warn' | 'error' | 'done' | string;
}

export interface DubbingJobDetail extends DubbingJobRecord {
  batch_status?: string | null;
  batch_title?: string | null;
  scope?: string | null;
  scope_ref?: string | null;
  options?: Record<string, unknown> | null;
  stage_message?: string | null;
  stage_log?: DubbingStageLogEntry[] | null;
  stage_summary?: DubbingJobStageSummary | null;
  recommended_fallback_candidates?: RecommendedFallbackCandidate[] | null;
}

export interface DubbingBatchRecord {
  id?: string;
  batch_id?: string;
  title?: string | null;
  scope?: string | null;
  scope_ref?: string | null;
  status?: string | null;
  input_source?: 'flasharr' | 'manual' | string | null;
  queue_order?: number | null;
  created_at?: string | null;
  updated_at?: string | null;
  jobs?: DubbingJobRecord[];
  [key: string]: unknown;
}

export interface DubbingJobsListResponse {
  jobs?: DubbingJobRecord[];
  items?: DubbingJobRecord[];
  total?: number;
  [key: string]: unknown;
}

export function getCapabilities(): Promise<DubbingCapabilitiesResponse> {
  return get<DubbingCapabilitiesResponse>('/api/dubbing/capabilities');
}

export const fetchDubbingCapabilities = getCapabilities;

export function getRuntimeSettings(): Promise<DubbingRuntimeSettings> {
  return get<DubbingRuntimeSettings>('/api/dubbing/runtime-settings');
}

export function putRuntimeSettings(
  payload: DubbingRuntimeSettingsUpdate,
): Promise<DubbingRuntimeSettings> {
  const cleanPayload = stripForbiddenV62Keys(payload as Record<string, unknown>);
  return put<DubbingRuntimeSettings>('/api/dubbing/runtime-settings', cleanPayload);
}

export function listJobs(
  params: {
    status?: string;
    batch_id?: string;
    job_type?: 'all' | 'dub' | 'sub' | string;
    limit?: number;
  } = {},
): Promise<DubbingJobsListResponse> {
  return get<DubbingJobsListResponse>('/api/dubbing/jobs', {
    query: {
      status: params.status || undefined,
      batch_id: params.batch_id || undefined,
      job_type: params.job_type || undefined,
      limit: params.limit,
    },
  });
}

export function planSingleJob(payload: Record<string, unknown>): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>('/api/dubbing/jobs/plan', payload);
}

export function getJobDetail(jobId: string): Promise<DubbingJobDetail> {
  return get<DubbingJobDetail>(`/api/dubbing/jobs/${encodeURIComponent(jobId)}`);
}

export function updateJobCasting(
  jobId: string,
  body: DubbingCastingUpdatePayload,
): Promise<Record<string, unknown>> {
  return put<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/casting`,
    body,
  );
}

export function approveJob(
  jobId: string,
  body: DubbingApprovePayload = {},
): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/approve`,
    cleanApprovePayload(body),
  );
}

export function cancelJob(jobId: string): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(`/api/dubbing/jobs/${encodeURIComponent(jobId)}/cancel`, {});
}

export function pauseJob(jobId: string): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(`/api/dubbing/jobs/${encodeURIComponent(jobId)}/pause`, {});
}

export function resumeJob(jobId: string): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(`/api/dubbing/jobs/${encodeURIComponent(jobId)}/resume`, {});
}

function cleanRetryJobPayload(body: RetryDubbingJobRequest = {}): RetryDubbingJobRequest {
  const payload: RetryDubbingJobRequest = {};
  if (typeof body.from_step === 'string' && body.from_step.trim()) {
    payload.from_step = body.from_step.trim();
  }
  if (typeof body.enable_asr === 'boolean') {
    payload.enable_asr = body.enable_asr;
  }
  if (typeof body.reconcile_tts_holds === 'boolean') {
    payload.reconcile_tts_holds = body.reconcile_tts_holds;
  }
  return payload;
}

function cleanReconcileTtsPayload(
  body?: ReconcileDubbingJobTtsRequest,
): ReconcileDubbingJobTtsRequest {
  if (body === undefined) {
    return { resume: true, clear_provider_hold: true };
  }
  const payload: ReconcileDubbingJobTtsRequest = {};
  if (typeof body.resume === 'boolean') {
    payload.resume = body.resume;
  }
  if (typeof body.clear_provider_hold === 'boolean') {
    payload.clear_provider_hold = body.clear_provider_hold;
  }
  return payload;
}

export function retryDubbingJob(
  jobId: string,
  body: RetryDubbingJobRequest = {},
): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/retry`,
    cleanRetryJobPayload(body),
  );
}

export function reconcileDubbingJobTts(
  jobId: string,
  body?: ReconcileDubbingJobTtsRequest,
): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/reconcile-tts`,
    cleanReconcileTtsPayload(body),
  );
}

export function buildQuickRecoveryPayload(kind: DubbingQuickRecoveryKind):
  | { endpoint: 'retry'; body: RetryDubbingJobRequest }
  | { endpoint: 'reconcile-tts'; body: ReconcileDubbingJobTtsRequest } {
  switch (kind) {
    case 'retry_asr':
      return {
        endpoint: 'retry',
        body: { from_step: 'transcribing', enable_asr: true },
      };
    case 'reconcile_tts':
      return {
        endpoint: 'reconcile-tts',
        body: { resume: true, clear_provider_hold: true },
      };
    case 'retry_publish':
      return {
        endpoint: 'retry',
        body: { from_step: 'publishing' },
      };
  }
}

export function runQuickRecoveryAction(
  jobId: string,
  kind: DubbingQuickRecoveryKind,
): Promise<Record<string, unknown>> {
  const spec = buildQuickRecoveryPayload(kind);
  if (spec.endpoint === 'reconcile-tts') {
    return reconcileDubbingJobTts(jobId, spec.body);
  }
  return retryDubbingJob(jobId, spec.body);
}

export function retryJob(
  jobId: string,
  params: {
    phase?: string;
    from_step?: DubbingResumeStep | string;
    enable_asr?: boolean;
    reconcile_tts_holds?: boolean;
  } = {},
): Promise<Record<string, unknown>> {
  if (
    params.phase &&
    params.from_step === undefined &&
    params.reconcile_tts_holds === undefined
  ) {
    return post<Record<string, unknown>>(
      `/api/dubbing/jobs/${encodeURIComponent(jobId)}/retry`,
      {},
      {
        query: {
          phase: params.phase || undefined,
          enable_asr: params.enable_asr,
        },
      },
    );
  }
  return retryDubbingJob(jobId, params);
}

export function deleteJob(jobId: string): Promise<Record<string, unknown>> {
  return del<Record<string, unknown>>(`/api/dubbing/jobs/${encodeURIComponent(jobId)}`);
}

export function deleteBatch(batchId: string): Promise<Record<string, unknown>> {
  return del<Record<string, unknown>>(`/api/dubbing/batches/${encodeURIComponent(batchId)}`);
}

export function listSeriesPolicies(): Promise<SeriesPoliciesResponse> {
  return get<SeriesPoliciesResponse>('/api/dubbing/series-policies');
}

export function getSeriesPolicy(scopeKey: string): Promise<SeriesPolicyRecord> {
  return get<SeriesPolicyRecord>(`/api/dubbing/series-policies/${encodeURIComponent(scopeKey)}`);
}

export function upsertSeriesPolicy(
  scopeKey: string,
  body: SeriesPolicyUpsertRequest,
): Promise<SeriesPolicyRecord> {
  return put<SeriesPolicyRecord>(
    `/api/dubbing/series-policies/${encodeURIComponent(scopeKey)}`,
    body,
  );
}

export function deleteSeriesPolicy(scopeKey: string): Promise<Record<string, unknown>> {
  return del<Record<string, unknown>>(
    `/api/dubbing/series-policies/${encodeURIComponent(scopeKey)}`,
  );
}

export function formatDubbingApiError(err: unknown, fallback = 'Dubarr request failed.'): string {
  if (err instanceof ApiError) {
    switch (err.status) {
      case 401:
        return 'Dubarr API key is missing or rejected. Update it in Flasharr Dubbing connection settings.';
      case 402:
        return err.message || 'Budget cap exceeded on Dubarr.';
      case 409:
        return err.message || 'Action conflicts with the current job or batch state.';
      case 422:
        return err.message || 'Invalid configuration or request payload.';
      case 424:
        return err.message || 'Dubarr upstream is unavailable or timed out.';
      default:
        return err.message || fallback;
    }
  }
  return err instanceof Error ? err.message : fallback;
}

export function previewDubbingJob(
  jobId: string,
  body: { cue_ids?: number[]; max_cues?: number; dry_run?: boolean },
): Promise<DubbingPreviewResponse> {
  return post<DubbingPreviewResponse>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/preview`,
    body,
  );
}

export function deleteDubbingArtifacts(
  body: Record<string, unknown>,
): Promise<Record<string, unknown>> {
  return delWithBody<Record<string, unknown>>('/api/dubbing/artifacts', body);
}

/**
 * Wizard preflight: returns ffprobe metadata (st_nlink, audio/subtitle tracks),
 * MKV Chapters / TheIntroDB / IntroDB windows, series policies, and dub status.
 */
export function wizardPreflight(
  payload: WizardPreflightRequest,
): Promise<WizardPreflightResponse> {
  return post<WizardPreflightResponse>('/api/dubbing/wizard/preflight', payload);
}

/**
 * Wizard casting: executes GET DB -> ENRICH & MERGE -> SAVE DB -> SERVE inside Dubarr.
 */
export function wizardCasting(payload: WizardCastingRequest): Promise<WizardCastingResponse> {
  return post<WizardCastingResponse>('/api/dubbing/wizard/casting', payload);
}

/**
 * 0-token TMDB genre inference (Dubarr v6.2.0 2-tier `STYLE_GENRE_PRESETS`).
 */
export function wizardInferGenre(
  payload: WizardInferGenreRequest,
): Promise<WizardInferGenreResponse> {
  return post<WizardInferGenreResponse>('/api/dubbing/wizard/infer-genre', payload);
}

/**
 * Forward config patching for pending steps of a running/paused job.
 */
export function patchJobDownstreamOptions(
  jobId: string,
  payload: DownstreamOptionsPatchRequest,
): Promise<Record<string, unknown>> {
  return patch<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/downstream-options`,
    payload,
  );
}

/**
 * Forward config patching for all queued episodes in a batch.
 */
export function patchBatchPendingOptions(
  batchId: string,
  payload: BatchPendingOptionsPatchRequest,
): Promise<Record<string, unknown>> {
  return patch<Record<string, unknown>>(
    `/api/dubbing/batches/${encodeURIComponent(batchId)}/pending-options`,
    payload,
  );
}

/** Discovers models from the configured LLM provider (Dubarr v6.1.3). */
export function fetchLlmProviderModels(
  params: { refresh?: boolean } = {},
): Promise<DubbingProviderModelsResponse> {
  return get<DubbingProviderModelsResponse>('/api/dubbing/providers/llm/models', {
    query: {
      refresh: params.refresh,
    },
  });
}

/** Tests connectivity to the configured or draft LLM provider (Dubarr v6.1.3). */
export function testLlmProvider(
  body: Record<string, unknown> = {},
): Promise<DubbingProviderTestResponse> {
  return post<DubbingProviderTestResponse>('/api/dubbing/providers/llm/test', body);
}

/** Discovers TTS models & credit multipliers from the configured TTS provider (Dubarr v6.1.3). */
export function fetchTtsProviderModels(
  params: { refresh?: boolean } = {},
): Promise<DubbingProviderModelsResponse> {
  return get<DubbingProviderModelsResponse>('/api/dubbing/providers/tts/models', {
    query: {
      refresh: params.refresh,
    },
  });
}

/** Tests connectivity to the configured or draft TTS provider (Dubarr v6.1.3). */
export function testTtsProvider(
  body: Record<string, unknown> = {},
): Promise<DubbingProviderTestResponse> {
  return post<DubbingProviderTestResponse>('/api/dubbing/providers/tts/test', body);
}

/**
 * 0-token cache check for Series Localization Bible.
 * NOTE: Dubarr v6.1.3 returns HTTP 200 with `{ exists: false, ... }` when uncached.
 */
export function getSeriesBible(scopeKey: string): Promise<SeriesBibleRecord> {
  return get<SeriesBibleRecord>(`/api/dubbing/series-bible/${encodeURIComponent(scopeKey)}`);
}

/** Saves Series Localization Bible edits & locked voice assignments (2-way sync). */
export function putSeriesBible(
  scopeKey: string,
  payload: SeriesBiblePutRequest,
): Promise<SeriesBibleRecord> {
  return put<SeriesBibleRecord>(
    `/api/dubbing/series-bible/${encodeURIComponent(scopeKey)}`,
    payload,
  );
}

/** Regenerates unlocked AI draft fields in a Series Localization Bible. */
export function regenerateSeriesBible(
  scopeKey: string,
  payload: SeriesBibleRegenerateRequest = {},
): Promise<SeriesBibleRecord> {
  return post<SeriesBibleRecord>(
    `/api/dubbing/series-bible/${encodeURIComponent(scopeKey)}/regenerate`,
    payload,
  );
}

/** Triggers Stage 7 Hot Remix & republish for a completed/paused job. */
export function remixJob(
  jobId: string,
  body: Record<string, unknown> = {},
): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/remix`,
    body,
  );
}

export interface VoiceSampleBlobResponse {
  ok: boolean;
  status: number;
  blob: Blob | null;
  response: Response;
}

/** Fetches a voice sample audio blob via the API layer (centralized fetch boundary). */
export async function fetchDubbingVoiceSample(
  url: string,
  signal?: AbortSignal,
): Promise<VoiceSampleBlobResponse> {
  const response = await fetch(url, { signal, credentials: 'same-origin' });
  if (!response.ok) {
    return { ok: false, status: response.status, blob: null, response };
  }
  const blob = await response.blob();
  return { ok: true, status: response.status, blob, response };
}

export interface DubbingSubtitleGeneratePayload {
  canonical_path?: string;
  source_path?: string;
  source_subtitle_track_id?: number;
  library_file_id?: number;
  flasharr_file_id?: number;
  subtitle_reference?: string;
  target_lang?: string;
  source_lang?: string;
  hardsub_ocr_mode?: string;
  mode?: 'auto' | 'whisper' | 'hardsub_ocr' | string;
  title?: string;
  year?: number;
  tmdb_id?: number;
  season?: number;
  episode?: number;
  tone_hint?: string;
  force?: boolean;
  output_format?: string;
}

export interface DubbingSubtitleGenerateResponse {
  job_id?: string;
  id?: string;
  status?: string;
  reused?: boolean;
  [key: string]: unknown;
}

/** Queues a managed Dubarr v8.2 `job_type="sub"` Vietnamese subtitle generation job. */
export function generateDubbingSubtitles(
  payload: DubbingSubtitleGeneratePayload,
): Promise<DubbingSubtitleGenerateResponse> {
  return post<DubbingSubtitleGenerateResponse>('/api/dubbing/subtitles/generate', payload);
}

/** Downloads the mandatory archived Vietnamese SRT for a Dubarr job via authenticated BFF fetch. */
export async function downloadJobArchivedViSrt(
  jobId: string,
  filename?: string,
): Promise<{ ok: boolean; status: number; filename: string }> {
  const url = `/api/dubbing/jobs/${encodeURIComponent(jobId)}/subtitles/vi.srt`;
  const response = await fetch(url, { credentials: 'same-origin' });
  const safeName = filename?.trim() || `${jobId}.vi.srt`;
  if (!response.ok) {
    throw new ApiError(
      response.status === 404 ? 'not_found' : 'unexpected_response',
      response.status === 404
        ? 'Archived VI SRT is not available yet for this job.'
        : `Failed to download archived VI SRT (HTTP ${response.status}).`,
      response.status,
    );
  }
  const blob = await response.blob();
  if (typeof window !== 'undefined' && typeof document !== 'undefined') {
    const objectUrl = URL.createObjectURL(blob);
    try {
      const a = document.createElement('a');
      a.href = objectUrl;
      a.download = safeName;
      document.body.appendChild(a);
      a.click();
      a.remove();
    } finally {
      URL.revokeObjectURL(objectUrl);
    }
  }
  return { ok: true, status: response.status, filename: safeName };
}
