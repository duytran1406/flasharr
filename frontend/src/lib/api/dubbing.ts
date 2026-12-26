/**
 * Flasharr V3 → Dubarr V2 BFF API Client.
 *
 * Security & contract rules:
 * - Calls same-origin `/api/dubbing/*` ONLY through `$lib/api/client`.
 * - Never calls VM200 `:8787` directly from the browser.
 * - Never embeds `DUBBING_API_KEY` or `?token=` in any request or media URL.
 */

import { del, delWithBody, get, patch, post, put } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { DubbingConfigDto } from '$lib/api/generated/DubbingConfigDto';
import type { DubbingHandoverContextDto } from '$lib/api/generated/DubbingHandoverContextDto';
import type { DubbingHandoverItemDto } from '$lib/api/generated/DubbingHandoverItemDto';
import type { DubbingScopeDto } from '$lib/api/generated/DubbingScopeDto';
import type { SyncRosterRequestDto } from '$lib/api/generated/SyncRosterRequestDto';
import type { UpdateDubbingConfigRequest } from '$lib/api/generated/UpdateDubbingConfigRequest';

export type {
  DubbingConfigDto,
  DubbingHandoverContextDto,
  DubbingHandoverItemDto,
  DubbingScopeDto,
  SyncRosterRequestDto,
  UpdateDubbingConfigRequest,
};

export type DubbingHandoverContext = DubbingHandoverContextDto;
export type DubbingHandoverItem = DubbingHandoverItemDto;
export type DubbingScope = DubbingScopeDto;

export type UnknownFallbackStrategy = 'recommended_voice' | 'keep_original' | 'always_pause';

export type ApproveStrategy = 'recommended_fallback' | 'keep_original';

export type IntroOutroPolicy = 'dub_all' | 'skip_intro_outro' | 'skip_outro_only';

export type IntroOutroWindowMs = [number, number];

export interface IntroOutroDetectedWindow {
  kind: string;
  start_ms: number;
  end_ms: number;
  source: string;
  confidence?: number | null;
}

export interface JobIntroOutroInfo {
  policy: IntroOutroPolicy | string;
  skipped_cues: number;
  intro_window: IntroOutroDetectedWindow | null;
  outro_window: IntroOutroDetectedWindow | null;
  sources: string[];
}

export interface SeriesPolicyRecord {
  scope_key?: string;
  intro_outro_policy?: IntroOutroPolicy | string | null;
  intro_window?: IntroOutroWindowMs | null;
  outro_window?: IntroOutroWindowMs | null;
  enable_segment_db_lookup?: boolean | null;
  updated_at?: string | null;
  [key: string]: unknown;
}

export interface SeriesPolicyUpsertRequest {
  intro_outro_policy?: IntroOutroPolicy | null;
  intro_window?: IntroOutroWindowMs | null;
  outro_window?: IntroOutroWindowMs | null;
  enable_segment_db_lookup?: boolean | null;
}

export interface SeriesPoliciesResponse {
  series_policies: Record<string, SeriesPolicyRecord>;
}

export interface HybridAutoFallbackInfo {
  applied: boolean;
  strategy: string;
  unknown_count: number;
  dub_cue_count: number;
  unknown_pct: number;
  threshold_pct?: number;
  voice_id: string | null;
  voice_name: string | null;
  badge: string;
  bypassed_reason?: string;
}

export interface RecommendedFallbackVoice {
  voice_id: string;
  voice_name: string;
  provider: string;
  source: string;
}

export interface RecommendedFallbackCandidate {
  voice_id: string;
  name: string;
  gender: string;
  recommended: boolean;
}

export interface DubbingApprovePayload {
  strategy?: ApproveStrategy;
  fallback_voice_id?: string | null;
  fallback_voice_name?: string | null;
  acknowledge_recheck?: boolean;
  force_over_cap?: boolean;
  save_profile?: boolean;
}

export interface DubbingBatchSkippedJob {
  job_id: string;
  status: string;
  detail: string;
}

export interface DubbingBatchApproveResponse {
  id?: string;
  batch_id?: string;
  status?: string;
  approved_job_ids?: string[];
  skipped_jobs?: DubbingBatchSkippedJob[];
  jobs?: DubbingJobRecord[];
  [key: string]: unknown;
}

export interface DubbingHealthBudget {
  credit_multipliers?: Record<string, number>;
  credits?: number;
  [key: string]: unknown;
}

export type DubbingGovernorZone = 'GREEN' | 'YELLOW' | 'ORANGE' | 'RED';

export interface DubbingPoolTelemetry {
  name?: string;
  base_max_units?: number;
  dynamic_max_units?: number;
  reserved_units?: number;
  vip_waiters?: number;
  active_count?: number;
  active_leases?: Array<Record<string, unknown>>;
  [key: string]: unknown;
}

export interface DubbingGovernorSignals {
  active_nonreclaimable_mb?: number | null;
  file_cache_mb?: number | null;
  memory_high_mb?: number | null;
  memory_max_mb?: number | null;
  cpu_some_avg10?: number | null;
  vram_free_mb?: number | null;
  ssd_free_gb?: number | null;
  [key: string]: unknown;
}

export interface DubbingResourceGovernor {
  zone?: DubbingGovernorZone | string;
  signals?: DubbingGovernorSignals | null;
  [key: string]: unknown;
}

export interface DubbingWipLedger {
  wip_jobs?: number;
  active_mix_jobs?: number;
  queued_by_status?: Record<string, number>;
  [key: string]: unknown;
}

export interface DubbingLanesTelemetry {
  mode?: string | null;
  gpu_lane?: Record<string, unknown> | null;
  io_lane?: Record<string, unknown> | null;
  pools?: Record<string, DubbingPoolTelemetry> | null;
  resource_governor?: DubbingResourceGovernor | null;
  wip_ledger?: DubbingWipLedger | null;
  [key: string]: unknown;
}

export interface DubbingHealthResponse {
  status?: string;
  version?: string;
  gpu?: Record<string, unknown> | string | null;
  vram?: Record<string, unknown> | string | null;
  publisher?: Record<string, unknown> | string | null;
  monthly_stats?: Record<string, unknown> | null;
  budget?: DubbingHealthBudget | null;
  lanes?: DubbingLanesTelemetry | Record<string, unknown> | null;
  unknown_auto_fallback_threshold_pct?: number | null;
  unknown_fallback_strategy?: UnknownFallbackStrategy | string | null;
  default_intro_outro_policy?: IntroOutroPolicy | string | null;
  enable_segment_db_lookup?: boolean | null;
  [key: string]: unknown;
}

export interface DubbingVoice {
  voice_id: string;
  name: string;
  provider?: string;
  language?: string | null;
  labels?: Record<string, unknown>;
  preview_url?: string | null;
  [key: string]: unknown;
}

export interface DubbingVoicesResponse {
  provider: string;
  elevenlabs_configured?: boolean;
  total: number;
  page: number;
  page_size: number;
  voices: DubbingVoice[];
}

export interface DubbingProbeItemStatus {
  path?: string;
  canonical_path?: string;
  status?: string;
  has_sidecar?: boolean;
  has_dub_track?: boolean;
  has_managed_mkv_track?: boolean;
  has_managed_sidecar_mka?: boolean;
  has_vi_mka?: boolean;
  has_vi_sub?: boolean;
  st_nlink?: number | null;
  batch_id?: string | null;
  job_id?: string | null;
  [key: string]: unknown;
}

export type DubbingFileStatus = 'dubbed_mkv' | 'dubbed_sidecar' | 'review' | 'processing' | 'none';

export interface DubbingPathProbeInfo {
  path: string;
  status: DubbingFileStatus;
  hasManagedMkvTrack: boolean;
  hasSidecarMka: boolean;
  hasViSub: boolean;
  stNlink: number | null;
  activeBatchId: string | null;
  activePhase: DubbingBatchPhase | null;
}

export function isDubbedStatus(status: DubbingFileStatus | string | null | undefined): boolean {
  if (!status) return false;
  const norm = status.toLowerCase();
  return (
    norm === 'dubbed_mkv' ||
    norm === 'dubbed_sidecar' ||
    norm === 'dubbed' ||
    norm === 'published' ||
    norm === 'sidecar'
  );
}

function buildProbeInfo(path: string, rec: Record<string, unknown>): DubbingPathProbeInfo {
  const hasManagedMkvTrack = Boolean(rec.has_managed_mkv_track || rec.has_dub_track);
  const hasSidecarMka = Boolean(
    rec.has_managed_sidecar_mka || rec.has_vi_mka || rec.has_sidecar_mka || rec.has_sidecar,
  );
  const hasViSub = Boolean(rec.has_vi_sub);
  const stNlink =
    typeof rec.st_nlink === 'number' && Number.isFinite(rec.st_nlink) ? rec.st_nlink : null;

  let status: DubbingFileStatus = 'none';
  if (hasManagedMkvTrack) {
    status = 'dubbed_mkv';
  } else if (hasSidecarMka) {
    status = 'dubbed_sidecar';
  } else if (typeof rec.status === 'string') {
    const raw = rec.status.trim().toLowerCase();
    if (raw === 'dubbed' || raw === 'published') status = 'dubbed_mkv';
    else if (raw === 'sidecar') status = 'dubbed_sidecar';
  }

  return {
    path,
    status,
    hasManagedMkvTrack,
    hasSidecarMka,
    hasViSub,
    stNlink,
    activeBatchId: null,
    activePhase: null,
  };
}

/**
 * Parses Dubarr V2 `POST /api/v1/probe-status` responses — supports both the live
 * dict shape `{ results: { "/data/media/...": { ... } } }` and array shapes.
 */
export function parseProbeStatusResponse(
  res: Record<string, unknown> | null | undefined,
): Record<string, DubbingPathProbeInfo> {
  const out: Record<string, DubbingPathProbeInfo> = {};
  if (!res || typeof res !== 'object') return out;

  const rawResults = res.results;
  if (rawResults && typeof rawResults === 'object' && !Array.isArray(rawResults)) {
    for (const [key, val] of Object.entries(rawResults as Record<string, unknown>)) {
      if (!val || typeof val !== 'object') continue;
      const rec = val as Record<string, unknown>;
      const path = String(rec.canonical_path ?? rec.path ?? key).trim();
      if (!path) continue;
      out[path] = buildProbeInfo(path, rec);
    }
    return out;
  }

  const arr = Array.isArray(res.items) ? res.items : Array.isArray(rawResults) ? rawResults : [];
  for (const entry of arr) {
    if (!entry || typeof entry !== 'object') continue;
    const rec = entry as Record<string, unknown>;
    const path = String(rec.canonical_path ?? rec.path ?? '').trim();
    if (!path) continue;
    out[path] = buildProbeInfo(path, rec);
  }
  return out;
}

export interface DubbingRosterEntry {
  character_id: string;
  character_name: string;
  person_ids?: number[];
  actor_names?: string[];
  split_from_raw_role?: boolean;
  raw_role?: string | null;
  appearance_verified: boolean;
  [key: string]: unknown;
}

export interface DubbingRosterResponse {
  scope_key: string;
  entries?: DubbingRosterEntry[];
  characters?: DubbingRosterEntry[];
  roster?: {
    scope_key?: string;
    appearance_verified?: boolean;
    characters?: DubbingRosterEntry[];
    entries?: DubbingRosterEntry[];
    [key: string]: unknown;
  };
  [key: string]: unknown;
}

/**
 * Extracts normalized character roster entries from either Dubarr's nested
 * `{ roster: { characters: [...] } }` response or legacy flat shapes,
 * always preserving `appearance_verified: false`.
 */
export function extractRosterEntries(
  res: DubbingRosterResponse | null | undefined,
): DubbingRosterEntry[] {
  if (!res || typeof res !== 'object') return [];
  const raw =
    (Array.isArray(res.roster?.characters) && res.roster.characters) ||
    (Array.isArray(res.roster?.entries) && res.roster.entries) ||
    (Array.isArray(res.characters) && res.characters) ||
    (Array.isArray(res.entries) && res.entries) ||
    [];
  return raw.map((entry) => ({
    ...entry,
    appearance_verified: false,
  }));
}

export interface DubbingVoiceMappingEntry {
  provider: string;
  voice_id: string;
  model_id?: string;
  language_code?: string;
}

export interface DubbingUnknownFallbackPolicy {
  mode: 'fallback_voice' | 'hold';
  provider?: string;
  voice_id?: string | null;
}

export interface DubbingVoiceMappingResponse {
  scope_key?: string;
  scope_level?: string;
  revision?: string;
  source_revision?: string | null;
  mappings?: Record<string, DubbingVoiceMappingEntry>;
  unknown_fallback?: DubbingUnknownFallbackPolicy | null;
  [key: string]: unknown;
}

export interface DubbingOutputPolicy {
  mode: 'new_file' | 'replace_existing';
  keep_background: boolean;
  embed_subtitles: boolean;
  auto_publish: boolean;
  export_vi_srt?: boolean;
  set_vi_default_track?: boolean;
  auto_refresh_jellyfin?: boolean;
}

export type OnItemErrorPolicy = 'skip_and_retry_end' | 'stop_batch';

export type SafeFailGateStatus =
  | 'needs_media_recheck'
  | 'needs_auto_recheck'
  | 'needs_gpu'
  | 'needs_tts_reconciliation'
  | 'needs_publish_recheck';

export const SAFE_FAIL_GATE_STATUSES: ReadonlySet<string> = new Set<SafeFailGateStatus>([
  'needs_media_recheck',
  'needs_auto_recheck',
  'needs_gpu',
  'needs_tts_reconciliation',
  'needs_publish_recheck',
]);

export function isSafeFailGateStatus(status: unknown): status is SafeFailGateStatus {
  return typeof status === 'string' && SAFE_FAIL_GATE_STATUSES.has(status.trim().toLowerCase());
}

export interface SubtitleWaterfallOptions {
  prefer_sidecar_embedded?: boolean;
  enable_flasharr_search?: boolean;
  enable_asr_fallback?: boolean;
  manual_subtitle_path?: string | null;
  manual_subtitle_id?: string | null;
  [key: string]: unknown;
}

export interface DubbingGateInfo {
  gate?: 1 | 2 | 3 | 4 | number | null;
  status?: SafeFailGateStatus | string | null;
  title?: string | null;
  cause?: string | null;
  reason?: string | null;
  preserved_work?: string[] | null;
  recommended_actions?: string[] | null;
  resume_step?: number | null;
  retry_after_sec?: number | null;
  [key: string]: unknown;
}

export interface DubbingOptionsOverride {
  source_audio_track_id?: number | null;
  subtitle_waterfall?: SubtitleWaterfallOptions | null;
  intro_outro_policy?: IntroOutroPolicy | string | null;
  intro_window?: IntroOutroWindowMs | null;
  outro_window?: IntroOutroWindowMs | null;
  voice_mode?: 'multi_voice' | 'single_voice' | string | null;
  preferred_vi_accent?: string | null;
  separation_mode?: string | null;
  model?: string | null;
  enable_tts_context_continuity?: boolean | null;
  enable_seed_vc?: boolean | null;
  seed_vc_diffusion_steps?: number | null;
  enable_sensevoice_ser?: boolean | null;
  enable_broadcast_mix?: boolean | null;
  enable_flashsr_48k?: boolean | null;
  enable_nonverbal_splice?: boolean | null;
  enable_acoustic_transfer?: boolean | null;
  asr_backend_policy?: string | null;
  enable_vlm_honorifics_director?: boolean | null;
  enable_self_healing_qc?: boolean | null;
  max_qc_retakes_per_job?: number | null;
  export_stage_compare_mkv?: boolean | null;
  orig_vocal_duck_db?: number | null;
  style_genre?: string | null;
  honorific_hint?: string | null;
  pre_cast_assignments?: Record<string, string | { voice_id: string; provider?: string; lock?: boolean }> | null;
  unknown_fallback_strategy?: UnknownFallbackStrategy | string | null;
  publish_mode?: 'auto' | 'remux_mkv' | 'sidecar_mka' | string | null;
  export_vi_srt?: boolean | null;
  set_vi_default_track?: boolean | null;
  auto_refresh_jellyfin?: boolean | null;
  on_item_error?: OnItemErrorPolicy | string | null;
  [key: string]: unknown;
}

export interface WizardPreflightAudioTrack {
  index: number;
  language?: string | null;
  codec?: string | null;
  channels?: number | null;
  title?: string | null;
  is_default?: boolean;
  is_commentary?: boolean;
  recommended?: boolean;
  [key: string]: unknown;
}

export interface WizardPreflightSubtitleTrack {
  index: number;
  language?: string | null;
  codec?: string | null;
  title?: string | null;
  forced?: boolean;
  hearing_impaired?: boolean;
  is_sidecar?: boolean;
  path?: string | null;
  [key: string]: unknown;
}

export interface WizardPreflightItemInput {
  path: string;
  label?: string;
  media_type?: 'movie' | 'episode';
  library_series_id?: number;
  library_movie_id?: number;
  library_file_id?: number;
  tmdb_id?: number;
  tvdb_id?: number;
  imdb_id?: string;
  season_number?: number;
  episode_number?: number;
}

export interface WizardPreflightItemResult {
  path: string;
  canonical_path?: string;
  label?: string | null;
  season_number?: number | null;
  episode_number?: number | null;
  duration_sec?: number | null;
  st_nlink?: number | null;
  codec?: string | null;
  channels?: number | null;
  dub_status?: 'none' | 'dubbed_mkv' | 'dubbed_sidecar' | 'running' | 'failed' | string | null;
  has_vi_mka?: boolean;
  has_managed_mkv_track?: boolean;
  has_vi_sub?: boolean;
  active_job_id?: string | null;
  active_batch_id?: string | null;
  last_error?: string | null;
  audio_tracks?: WizardPreflightAudioTrack[];
  embedded_subtitles?: WizardPreflightSubtitleTrack[];
  intro_window?: IntroOutroWindowMs | null;
  outro_window?: IntroOutroWindowMs | null;
  intro_outro_sources?: string[];
  estimated_credits?: number | null;
  [key: string]: unknown;
}

export interface WizardPreflightRequest {
  scope?: DubbingScope | string;
  scope_key?: string;
  enable_segment_db_lookup?: boolean;
  items: WizardPreflightItemInput[];
}

export interface WizardPreflightResponse {
  scope_key?: string | null;
  series_policy?: SeriesPolicyRecord | null;
  has_hardlinks?: boolean;
  recommended_publish_mode?: string | null;
  budget?: Record<string, unknown> | null;
  credit_balance?: number | null;
  estimated_total_credits?: number | null;
  estimated_gpu_minutes?: number | null;
  items?: WizardPreflightItemResult[];
  results?: Record<string, WizardPreflightItemResult>;
  [key: string]: unknown;
}

export interface SeriesBibleVoiceCandidate {
  voice_id: string;
  voice_name?: string;
  name?: string;
  gender?: string | null;
  age_group?: string | null;
  score?: number | null;
  sample_url?: string | null;
  [key: string]: unknown;
}

export interface SeriesBibleCharacter {
  character_id?: string;
  canonical_key?: string;
  name: string;
  localized_name?: string | null;
  gender?: string | null;
  age_group?: string | null;
  role?: string | null;
  voice_archetype?: string | null;
  pitch_shift?: number | null;
  voice_id?: string | null;
  voice_name?: string | null;
  voice_sample_url?: string | null;
  top_candidates?: SeriesBibleVoiceCandidate[];
  locked?: boolean;
  has_voiceprint?: boolean;
  f0_median_hz?: number | null;
  sample_count?: number | null;
  forbidden_terms?: string[];
  actor_image_url?: string | null;
  character_image_url?: string | null;
  [key: string]: unknown;
}

export interface StyleGenreCategory {
  id: string;
  label: string;
  description?: string;
  tmdb_genre_ids?: number[];
}

export interface StyleGenrePreset {
  id: string;
  category_id: string;
  category_label?: string;
  label: string;
  naming_policy?: string;
  tmdb_genre_ids?: number[];
  default_honorific_hint?: string;
  description?: string;
}

export interface WizardInferGenreRequest {
  style_genre?: string | null;
  genres?: Array<string | number> | null;
  original_language?: string | null;
  origin_country?: string[] | null;
  content_rating?: string | null;
  keywords?: string[] | null;
  overview?: string | null;
  title?: string | null;
}

export interface WizardInferGenreResponse {
  category_id?: string | null;
  category_label?: string | null;
  preset_id?: string | null;
  label?: string | null;
  naming_policy?: string | null;
  default_honorific_hint?: string | null;
  description?: string | null;
  confidence_reason?: string | null;
  [key: string]: unknown;
}

/** Legacy keys rejected by Dubarr v6.2.0 (`extra="forbid"` -> HTTP 422). */
const FORBIDDEN_V62_KEYS: ReadonlySet<string> = new Set([
  'nine_router_model',
  'vlm_director_model',
  'upgrade_legacy_flash_model',
  'clef_verifier_model',
  'clef_verifier_enabled',
  'enable_asr_explicit',
  'whisper_model_explicit',
]);

function stripForbiddenV62Keys<T extends Record<string, unknown>>(obj: T): T {
  const out: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(obj)) {
    if (FORBIDDEN_V62_KEYS.has(key) || value === undefined) continue;
    out[key] = value;
  }
  return out as T;
}

export interface SeriesBibleRecord {
  exists?: boolean;
  scope_key?: string;
  scope_level?: string;
  title?: string | null;
  tone_style?: string | null;
  style_genre?: string | null;
  honorific_hint?: string | null;
  localized_characters?: SeriesBibleCharacter[];
  glossary_terms?: Record<string, string>;
  forbidden_terms?: string[];
  honorific_pairs?: Record<string, Record<string, string>>;
  from_cache?: boolean;
  llm_tokens_used?: number;
  locked_by_user?: boolean;
  [key: string]: unknown;
}

export interface SeriesBiblePutRequest {
  scope_level?: 'series' | 'season' | 'movie' | string;
  title?: string;
  tone_style?: string;
  style_genre?: string | null;
  honorific_hint?: string | null;
  localized_characters?: Array<{
    name: string;
    localized_name?: string | null;
    gender?: string | null;
    age_group?: string | null;
    role?: string | null;
    voice_id?: string | null;
    voice_name?: string | null;
    pitch_shift?: number | null;
    forbidden_terms?: string[];
    locked?: boolean;
  }>;
  glossary_terms?: Record<string, string>;
  forbidden_terms?: string[];
  honorific_pairs?: Record<string, Record<string, string>>;
  locked_by_user?: boolean;
  force_overwrite_locked?: boolean;
}

export interface SeriesBibleRegenerateRequest {
  title?: string;
  genres?: string[];
  overview?: string;
  style_genre?: string | null;
  honorific_hint?: string | null;
  force_overwrite_locked?: boolean;
}

export interface WizardCastingCharacter {
  character_id: string;
  canonical_key?: string;
  character_name: string;
  name?: string;
  localized_name?: string | null;
  actors?: string[];
  actor_names?: string[];
  gender?: string | null;
  age_hint?: string | null;
  age_group?: string | null;
  role?: string | null;
  voice_archetype?: string | null;
  pitch_shift?: number | null;
  source?: 'db' | 'cast' | 'guest' | 'narrator' | string;
  locked?: boolean;
  voice_id?: string | null;
  voice_name?: string | null;
  voice_sample_url?: string | null;
  provider?: string | null;
  recommended_voice_id?: string | null;
  recommended_voice_name?: string | null;
  top_candidates?: SeriesBibleVoiceCandidate[];
  has_voiceprint?: boolean;
  f0_median_hz?: number | null;
  sample_count?: number | null;
  forbidden_terms?: string[];
  profile_path?: string | null;
  actor_image_url?: string | null;
  character_image_url?: string | null;
  [key: string]: unknown;
}

export interface WizardCastingRequest {
  scope_key: string;
  media_type?: 'movie' | 'episode' | string;
  tmdb_id?: number;
  tvdb_id?: number;
  season_number?: number;
  episode_number?: number;
  preferred_vi_accent?: string;
  lock_assignments?: Record<string, unknown>;
  source_ids?: Record<string, unknown>;
  title?: string;
  original_language?: string;
  overview?: string;
  genres?: string[];
  origin_country?: string[];
  content_rating?: string;
  keywords?: string[];
  style_genre?: string | null;
  honorific_hint?: string | null;
  cast?: Array<{
    name: string;
    actor_name?: string;
    person_id?: number;
    gender?: number | string;
    profile_path?: string;
  }>;
  cast_images?: Record<string, string>;
  scope_level?: 'series' | 'season';
  regenerate_bible?: boolean;
  bible_updates?: Record<string, unknown>;
}

export interface WizardCastingResponse {
  scope_key: string;
  has_series_memory?: boolean;
  locked_count?: number;
  new_count?: number;
  characters?: WizardCastingCharacter[];
  narrator?: WizardCastingCharacter | null;
  series_bible?: SeriesBibleRecord | null;
  recommended_genre_preset?: WizardInferGenreResponse | string | null;
  recommended_category?: string | null;
  recommended_sub_genre?: string | null;
  confidence_reason?: string | null;
  memory?: {
    has_series_memory?: boolean;
    locked_count?: number;
    voiceprint_count?: number;
    pragmatics_count?: number;
    [key: string]: unknown;
  } | null;
  unknown_fallback_strategy?: UnknownFallbackStrategy | string | null;
  [key: string]: unknown;
}

export type DownstreamOptionsPatchRequest = DubbingOptionsOverride;
export type BatchPendingOptionsPatchRequest = DubbingOptionsOverride;

export interface DubbingBatchPlanOptions {
  voice_mode?: 'multi_voice' | 'single_voice' | string;
  mix_mode?: 'broadcast_v5' | 'demucs' | 'ducking' | string;
  publish_mode?: 'auto' | 'remux_mkv' | 'sidecar_mka' | string;
  model?: string;
  enable_asr?: boolean;
  whisper_model?: string;
  target_language?: string;
  voice_mapping_revision?: string | null;
  review_mode?: 'exceptions_only' | 'auto' | 'preview_required' | string;
  auto_approve?: boolean;
  enable_emotion_director?: boolean;
  unknown_fallback_policy?: DubbingUnknownFallbackPolicy;
  unknown_auto_fallback_threshold_pct?: number;
  unknown_fallback_strategy?: UnknownFallbackStrategy | string;
  intro_outro_policy?: IntroOutroPolicy;
  enable_segment_db_lookup?: boolean;
  intro_window?: IntroOutroWindowMs;
  outro_window?: IntroOutroWindowMs;
  orig_vocal_duck_db?: number;
  style_genre?: string;
  honorific_hint?: string;
  pre_cast_assignments?: Record<
    string,
    string | { voice_id: string; provider?: string; lock?: boolean }
  >;
  subtitle_waterfall?: SubtitleWaterfallOptions;
  on_item_error?: OnItemErrorPolicy;
  export_vi_srt?: boolean;
  set_vi_default_track?: boolean;
  auto_refresh_jellyfin?: boolean;
  preferred_vi_accent?: string;
  separation_mode?: string;
  enable_tts_context_continuity?: boolean;
  enable_seed_vc?: boolean;
  seed_vc_diffusion_steps?: number;
  enable_sensevoice_ser?: boolean;
  enable_broadcast_mix?: boolean;
  enable_flashsr_48k?: boolean;
  enable_nonverbal_splice?: boolean;
  enable_acoustic_transfer?: boolean;
  asr_backend_policy?: string;
  enable_vlm_honorifics_director?: boolean;
  enable_self_healing_qc?: boolean;
  max_qc_retakes_per_job?: number;
  export_stage_compare_mkv?: boolean;
  default_voice_id?: string | null;
  force?: boolean;
  force_overwrite?: boolean;
  safe_check_first_episode?: boolean;
  output_policy?: DubbingOutputPolicy;
}

export interface DubbingBatchPlanPayload {
  scope: DubbingScope;
  scope_ref: string;
  title: string;
  client_request_id: string;
  items: Array<{
    file_id: string;
    path: string;
    label: string;
    media_type: 'movie' | 'episode';
    library_movie_id?: number;
    library_series_id?: number;
    library_file_id: number;
    tmdb_id?: number;
    tvdb_id?: number;
    imdb_id?: string;
    season_number?: number;
    episode_number?: number;
    source_audio_track_id?: number | null;
    source_subtitle_track_id?: number | null;
    intro_outro_policy?: IntroOutroPolicy;
    intro_window?: IntroOutroWindowMs;
    outro_window?: IntroOutroWindowMs;
  }>;
  options?: DubbingBatchPlanOptions;
}

export interface DubbingCueItem {
  cue_id: number;
  start_ms?: number;
  end_ms?: number;
  speaker_cluster?: string | null;
  character_name?: string | null;
  playback_policy?: string | null;
  source_text?: string | null;
  text?: string;
  translated_text?: string | null;
  assignment_status?: string;
  multi_turn?: boolean;
  machine_assignment?: Record<string, unknown> | string | null;
  user_override?: Record<string, unknown> | string | null;
  evidence?: Record<string, unknown> | null;
  neighbors?: {
    prev?: { id?: number; text?: string; character_name?: string | null };
    next?: { id?: number; text?: string; character_name?: string | null };
  } | null;
  prev_cue?: Record<string, unknown> | null;
  next_cue?: Record<string, unknown> | null;
  [key: string]: unknown;
}

/**
 * Returns `true` only for cues that need human attention acoustically/structurally
 * (unclustered `UNKNOWN` speaker, `ambiguous`/`overlap`, or `multi_turn`), filtering
 * out cues that merely lack an SDH character name tag.
 */
export function isActionableReviewCue(cue: DubbingCueItem): boolean {
  const cluster = (cue.speaker_cluster ?? '').trim().toUpperCase();
  if (!cluster || cluster === 'UNKNOWN') return true;
  const status = (cue.assignment_status ?? '').trim().toLowerCase();
  if (status === 'ambiguous' || status === 'overlap') return true;
  return Boolean(cue.multi_turn);
}

export interface DubbingTimingStats {
  p50?: number;
  p95?: number;
  max?: number;
}

export interface DubbingQcReport {
  job_id?: string;
  total_cues?: number;
  unknown_count?: number;
  ambiguous_count?: number;
  overlap_count?: number;
  mix_mode?: string;
  source_unchanged?: boolean;
  credits?: { chars?: number; credits?: number; usd?: number };
  timing?: {
    total_cues?: number;
    covered_cues?: number;
    missing_count?: number;
    missing_cue_ids?: number[];
    overrun_count?: number;
    overlap_count?: number;
    start_deviation_ms?: DubbingTimingStats;
    end_deviation_ms?: DubbingTimingStats;
  };
  warnings?: string[];
  [key: string]: unknown;
}

export interface DubbingPreviewResponse {
  job_id?: string;
  preview_path?: string;
  cue_ids?: number[];
  credits?: number;
  usd?: number;
  cache_hits?: number;
  dry_run?: boolean;
  warnings?: string[];
  [key: string]: unknown;
}

export type SubtitleSearchOutcomeKind = 'ok' | 'empty' | 'provider_timeout' | 'error';

/**
 * Distinguishes HTTP 503 subtitle provider timeouts from `200 []` (empty results).
 * Never collapse a 503 timeout into "no subtitles found".
 */
export function classifySubtitleSearchError(err: unknown): {
  kind: SubtitleSearchOutcomeKind;
  message: string;
} {
  if (err instanceof ApiError) {
    if (err.status === 503 || err.code === 'temporarily_unavailable') {
      return {
        kind: 'provider_timeout',
        message:
          err.message || 'Subtitle provider timed out or is temporarily unavailable (HTTP 503).',
      };
    }
    return {
      kind: 'error',
      message: err.message || 'Subtitle search failed.',
    };
  }
  return {
    kind: 'error',
    message: err instanceof Error ? err.message : 'Subtitle search failed.',
  };
}

/** Generates a unique idempotency key for `POST /api/dubbing/batches/plan`. */
export function generateClientRequestId(scopeRef: string, revision?: string | null): string {
  const safeScope = scopeRef.replace(/[^a-zA-Z0-9_-]/g, '_').slice(0, 32);
  const safeRev = (revision ?? 'norev').replace(/[^a-zA-Z0-9_-]/g, '_').slice(0, 24);
  const rand =
    typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
      ? crypto.randomUUID().slice(0, 8)
      : Math.random().toString(36).slice(2, 10);
  return `flasharr_${safeScope}_${safeRev}_${rand}`;
}

/** Same-origin authenticated proxy URL for speaker cluster audio clips (no API key / `?token=`). */
export function speakerAudioUrl(jobId: string, speakerId: string): string {
  const file = speakerId.endsWith('.mp3') ? speakerId : `${speakerId}.mp3`;
  return `/api/dubbing/jobs/${encodeURIComponent(jobId)}/speakers/${encodeURIComponent(file)}`;
}

/** Same-origin authenticated proxy URL for lazy-cached voice sample MP3 (no API key / `?token=`). */
export function voiceSampleUrl(voiceId: string, provider?: string): string {
  const base = `/api/dubbing/voices/${encodeURIComponent(voiceId)}/sample.mp3`;
  const cleanProvider = typeof provider === 'string' ? provider.trim() : '';
  return cleanProvider ? `${base}?provider=${encodeURIComponent(cleanProvider)}` : base;
}

export interface SpeakerProsodyProfile {
  cue_count?: number;
  total_duration_ms?: number;
  median_f0_hz?: number;
  f0_iqr_hz?: number;
  median_rms_db?: number;
  median_wps?: number;
  median_spectral_centroid_hz?: number;
  pitch_bucket?: string | null;
  delivery_style?: string | null;
  role_hint?: string | null;
  acoustic_estimate_only?: boolean;
}

export interface RecommendedVoiceCandidate {
  voice_id: string;
  name?: string;
  gender?: string | null;
  score?: number;
  reasons?: string[];
}

export interface SpeakerVoiceRecommendation {
  profile: SpeakerProsodyProfile | null;
  recommended_top1: RecommendedVoiceCandidate | null;
  candidates: RecommendedVoiceCandidate[];
  acoustic_estimate_only: boolean;
}

function asCandidate(raw: unknown): RecommendedVoiceCandidate | null {
  if (!raw || typeof raw !== 'object') return null;
  const rec = raw as Record<string, unknown>;
  if (typeof rec.voice_id !== 'string' || !rec.voice_id.trim()) return null;
  return {
    voice_id: rec.voice_id.trim(),
    name: typeof rec.name === 'string' ? rec.name : undefined,
    gender: typeof rec.gender === 'string' ? rec.gender : null,
    score: typeof rec.score === 'number' ? rec.score : undefined,
    reasons: Array.isArray(rec.reasons)
      ? rec.reasons.filter((r): r is string => typeof r === 'string')
      : undefined,
  };
}

/**
 * Parses Dubarr v2.2 `GET /api/v1/jobs/{job_id}/voice-recommendations` response:
 * `{ recommendations: { SPEAKER_00: { profile, recommended_top1, candidates } } }`.
 */
export function parseVoiceRecommendations(
  raw: Record<string, unknown> | null | undefined,
): Record<string, SpeakerVoiceRecommendation> {
  if (!raw || typeof raw !== 'object') return {};
  const mapSource =
    raw.recommendations &&
    typeof raw.recommendations === 'object' &&
    !Array.isArray(raw.recommendations)
      ? (raw.recommendations as Record<string, unknown>)
      : raw;
  const out: Record<string, SpeakerVoiceRecommendation> = {};

  for (const [spkId, val] of Object.entries(mapSource)) {
    if (Array.isArray(val)) {
      const candidates = val
        .map(asCandidate)
        .filter((c): c is RecommendedVoiceCandidate => c !== null);
      if (candidates.length > 0) {
        out[spkId] = {
          profile: null,
          recommended_top1: candidates[0],
          candidates,
          acoustic_estimate_only: true,
        };
      }
      continue;
    }
    if (!val || typeof val !== 'object') continue;
    const entry = val as Record<string, unknown>;
    if ('recommended_top1' in entry || 'profile' in entry || 'candidates' in entry) {
      const top1 = asCandidate(entry.recommended_top1);
      const candidates = Array.isArray(entry.candidates)
        ? entry.candidates
            .map(asCandidate)
            .filter((c): c is RecommendedVoiceCandidate => c !== null)
        : top1
          ? [top1]
          : [];
      out[spkId] = {
        profile:
          entry.profile && typeof entry.profile === 'object'
            ? (entry.profile as SpeakerProsodyProfile)
            : null,
        recommended_top1: top1 ?? candidates[0] ?? null,
        candidates,
        acoustic_estimate_only: entry.acoustic_estimate_only !== false,
      };
    } else {
      const direct = asCandidate(entry);
      if (direct) {
        out[spkId] = {
          profile: null,
          recommended_top1: direct,
          candidates: [direct],
          acoustic_estimate_only: true,
        };
      }
    }
  }
  return out;
}

export function formatPitchBucket(bucket: string | null | undefined): string {
  switch ((bucket ?? '').trim().toLowerCase()) {
    case 'high_child_or_bright_female':
      return 'Bright Female / Child';
    case 'mid_female':
      return 'Mid Female';
    case 'low_female':
      return 'Deep Female';
    case 'high_male':
      return 'Bright Male';
    case 'mid_male':
      return 'Mid Male';
    case 'low_male':
      return 'Deep Male';
    default:
      return bucket ? bucket.replace(/_/g, ' ') : 'Unclassified';
  }
}

export function formatDeliveryStyle(style: string | null | undefined): string {
  switch ((style ?? '').trim().toLowerCase()) {
    case 'energetic_playful':
      return 'Energetic · Playful';
    case 'calm_narrative':
      return 'Calm · Narrative';
    case 'dramatic_intense':
      return 'Dramatic · Intense';
    case 'warm_conversational':
      return 'Warm · Conversational';
    case 'whisper_soft':
      return 'Soft · Whisper';
    default:
      return style ? style.replace(/_/g, ' ') : '';
  }
}

export const formatPitchBucketVi = formatPitchBucket;
export const formatDeliveryStyleVi = formatDeliveryStyle;

const BITMAP_SUB_CODECS = new Set([
  'hdmv_pgs_subtitle',
  'pgs',
  'dvd_subtitle',
  'vobsub',
  'dvb_subtitle',
  'xsub',
]);

export interface SubtitleTrackCandidate {
  index?: number;
  codec?: string;
  language?: string | null;
  title?: string | null;
  forced?: boolean;
  hearing_impaired?: boolean;
}

export function isPreferredSubLang(lang: string | null | undefined): 'vi' | 'en' | 'other' {
  const norm = (lang ?? '').trim().toLowerCase();
  if (norm === 'vi' || norm === 'vie' || norm.startsWith('vi-') || norm.startsWith('vi_')) {
    return 'vi';
  }
  if (norm === 'en' || norm === 'eng' || norm.startsWith('en-') || norm.startsWith('en_')) {
    return 'en';
  }
  return 'other';
}

export function pickPreferredEmbeddedSubtitle<T extends SubtitleTrackCandidate>(
  tracks: T[],
): { track: T; langGroup: 'vi' | 'en' | 'other' } | null {
  if (!Array.isArray(tracks) || tracks.length === 0) return null;
  const textTracks = tracks.filter(
    (t) => !BITMAP_SUB_CODECS.has((t.codec ?? '').trim().toLowerCase()),
  );
  const pool = textTracks.length > 0 ? textTracks : [];
  if (pool.length === 0) return null;

  const ranked = pool
    .map((track) => {
      const langGroup = isPreferredSubLang(track.language);
      const langRank = langGroup === 'vi' ? 0 : langGroup === 'en' ? 1 : 2;
      const title = (track.title ?? '').toLowerCase();
      const isForced = Boolean(track.forced) || title.includes('forced');
      const isSign = title.includes('sign') || title.includes('song');
      const isSdh =
        Boolean(track.hearing_impaired) || title.includes('sdh') || title.includes('hearing');
      const sdhRank = langGroup === 'en' ? (isSdh ? 0 : 1) : 0;
      return {
        track,
        langGroup,
        score: [langRank, isForced ? 1 : 0, isSign ? 1 : 0, sdhRank, track.index ?? 999] as const,
      };
    })
    .sort((a, b) => {
      for (let i = 0; i < a.score.length; i += 1) {
        if (a.score[i] !== b.score[i]) return a.score[i] - b.score[i];
      }
      return 0;
    });

  return { track: ranked[0].track, langGroup: ranked[0].langGroup };
}

/** Same-origin authenticated export URL for WebVTT subtitles. */
export function exportVttUrl(jobId: string, useTranslated = true): string {
  return `/api/dubbing/jobs/${encodeURIComponent(jobId)}/export.vtt?use_translated=${useTranslated ? 'true' : 'false'}`;
}

/** Same-origin authenticated export URL for SDH SRT subtitles. */
export function exportSrtUrl(jobId: string, useTranslated = true): string {
  return `/api/dubbing/jobs/${encodeURIComponent(jobId)}/export.srt?use_translated=${useTranslated ? 'true' : 'false'}`;
}

export function fetchDubbingSettings(): Promise<DubbingConfigDto> {
  return get<DubbingConfigDto>('/api/dubbing/settings');
}

export function saveDubbingSettings(req: UpdateDubbingConfigRequest): Promise<DubbingConfigDto> {
  return put<DubbingConfigDto>('/api/dubbing/settings', req);
}

export function fetchDubbingHealth(): Promise<DubbingHealthResponse> {
  return get<DubbingHealthResponse>('/api/dubbing/health');
}

export function expandDubbingScope(
  scope: DubbingScope,
  scopeRef: string,
): Promise<DubbingHandoverContextDto> {
  return post<DubbingHandoverContextDto>('/api/dubbing/scope/expand', {
    scope,
    scope_ref: scopeRef,
  });
}

export function probeDubbingStatus(paths: string[]): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>('/api/dubbing/probe-status', { paths });
}

export function fetchDubbingVoices(
  params: {
    provider?: string;
    q?: string;
    language?: string;
    page?: number;
    page_size?: number;
    refresh?: boolean;
  } = {},
): Promise<DubbingVoicesResponse> {
  return get<DubbingVoicesResponse>('/api/dubbing/voices', {
    query: {
      provider: params.provider || undefined,
      q: params.q || undefined,
      language: params.language || undefined,
      page: params.page ?? 1,
      page_size: params.page_size ?? 25,
      refresh: params.refresh,
    },
  });
}

export function fetchDubbingRoster(scopeKey: string): Promise<DubbingRosterResponse> {
  return get<DubbingRosterResponse>(`/api/dubbing/rosters/${encodeURIComponent(scopeKey)}`);
}

export function syncDubbingRoster(
  scopeKey: string,
  req: SyncRosterRequestDto,
): Promise<DubbingRosterResponse> {
  return post<DubbingRosterResponse>(
    `/api/dubbing/rosters/${encodeURIComponent(scopeKey)}/sync`,
    req,
  );
}

export function resolveVoiceMapping(
  scopeKey: string,
  seasonKey?: string,
  episodeKey?: string,
): Promise<DubbingVoiceMappingResponse> {
  return get<DubbingVoiceMappingResponse>(
    `/api/dubbing/voice-mappings/${encodeURIComponent(scopeKey)}/resolve`,
    { query: { season_key: seasonKey, episode_key: episodeKey } },
  );
}

export function saveVoiceMapping(
  scopeKey: string,
  payload: {
    scope_level: 'series' | 'season' | 'episode';
    mappings: Record<string, DubbingVoiceMappingEntry>;
    unknown_fallback: DubbingUnknownFallbackPolicy;
  },
): Promise<DubbingVoiceMappingResponse> {
  return post<DubbingVoiceMappingResponse>(
    `/api/dubbing/voice-mappings/${encodeURIComponent(scopeKey)}`,
    payload,
  );
}

export function planDubbingBatch(
  payload: DubbingBatchPlanPayload,
): Promise<Record<string, unknown>> {
  if (!payload.client_request_id.trim()) {
    throw new Error('client_request_id is required for idempotent batch planning.');
  }
  const inputOptions = payload.options ?? {};
  const safeOptions: DubbingBatchPlanOptions = {};
  if (inputOptions.output_policy && typeof inputOptions.output_policy === 'object') {
    const cleanPolicy: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(inputOptions.output_policy)) {
      if (v !== undefined) cleanPolicy[k] = v;
    }
    if (Object.keys(cleanPolicy).length > 0) {
      safeOptions.output_policy = cleanPolicy as unknown as DubbingOutputPolicy;
    }
  }
  for (const [key, value] of Object.entries(inputOptions)) {
    if (key === 'output_policy' || value === undefined || FORBIDDEN_V62_KEYS.has(key)) continue;
    (safeOptions as Record<string, unknown>)[key] = value;
  }
  return post<Record<string, unknown>>('/api/dubbing/batches/plan', {
    ...payload,
    options: safeOptions,
  });
}

export function fetchDubbingBatches(limit = 20): Promise<Record<string, unknown>> {
  return get<Record<string, unknown>>('/api/dubbing/batches', {
    query: { limit },
  });
}

export function fetchDubbingBatch(batchId: string): Promise<Record<string, unknown>> {
  return get<Record<string, unknown>>(`/api/dubbing/batches/${encodeURIComponent(batchId)}`);
}

export interface DubbingCastingUpdatePayload {
  job_id?: string | null;
  voice_mode?: 'multi_voice' | 'single_voice';
  default_voice_id?: string | null;
  assignments: Record<
    string,
    { voice_id: string; provider?: string; model_id?: string; language_code?: string } | string
  >;
}

export function updateDubbingBatchCasting(
  batchId: string,
  body: DubbingCastingUpdatePayload,
): Promise<Record<string, unknown>> {
  return put<Record<string, unknown>>(
    `/api/dubbing/batches/${encodeURIComponent(batchId)}/casting`,
    body,
  );
}

export const TERMINAL_DUBBING_STATUSES = new Set([
  'completed',
  'published',
  'cancelled',
  'failed',
  'skipped',
  'partial',
]);

export function isTerminalDubbingStatus(status: unknown): boolean {
  if (typeof status !== 'string') return false;
  return TERMINAL_DUBBING_STATUSES.has(status.trim().toLowerCase());
}

/**
 * Detects an existing non-terminal Dubarr batch that conflicts with `context`,
 * either by exact `(scope, scope_ref)` match or by overlapping file (`file_id` /
 * `canonical_path` / `source_path`) inside any active job.
 */
export function findConflictingActiveBatch(
  batches: Record<string, unknown>[],
  context: DubbingHandoverContext,
): Record<string, unknown> | null {
  const targetFileIds = new Set(
    context.items.map((item) => String(item.library_file_id).trim()).filter(Boolean),
  );
  const targetPaths = new Set(
    context.items.map((item) => (item.canonical_path ?? '').trim()).filter(Boolean),
  );

  for (const batch of batches) {
    if (!batch || typeof batch !== 'object') continue;
    if (isTerminalDubbingStatus(batch.status)) continue;

    if (
      String(batch.scope ?? '') === context.scope &&
      String(batch.scope_ref ?? '') === context.scope_ref
    ) {
      return batch;
    }

    const jobs = Array.isArray(batch.jobs) ? batch.jobs : [];
    for (const rawJob of jobs) {
      if (!rawJob || typeof rawJob !== 'object') continue;
      const job = rawJob as Record<string, unknown>;
      if (isTerminalDubbingStatus(job.status)) continue;

      const jobFileId = job.file_id != null ? String(job.file_id).trim() : '';
      const jobCanon = typeof job.canonical_path === 'string' ? job.canonical_path.trim() : '';
      const jobSource = typeof job.source_path === 'string' ? job.source_path.trim() : '';

      if (
        (jobFileId && targetFileIds.has(jobFileId)) ||
        (jobCanon && targetPaths.has(jobCanon)) ||
        (jobSource && targetPaths.has(jobSource))
      ) {
        return batch;
      }
    }
  }
  return null;
}

export type DubbingBatchPhase =
  'preparing' | 'review' | 'running' | 'completed' | 'failed' | 'cancelled';

export function classifyBatchPhase(
  batch: Record<string, unknown>,
  liveByJobId: Record<string, { status: string | null; event_type: string }> = {},
): DubbingBatchPhase {
  const jobs = Array.isArray(batch.jobs) ? batch.jobs : [];
  const statuses: string[] = [];

  for (const rawJob of jobs) {
    if (!rawJob || typeof rawJob !== 'object') continue;
    const job = rawJob as Record<string, unknown>;
    const jobId =
      typeof job.job_id === 'string' ? job.job_id : typeof job.id === 'string' ? job.id : '';
    const liveStatus = jobId ? liveByJobId[jobId]?.status : null;
    const status = (liveStatus ?? (typeof job.status === 'string' ? job.status : ''))
      .trim()
      .toLowerCase();
    if (status) statuses.push(status);
  }

  const batchStatus = String(batch.status ?? '')
    .trim()
    .toLowerCase();
  if (batchStatus === 'cancelled') return 'cancelled';

  const all = statuses.length > 0 ? statuses : batchStatus ? [batchStatus] : [];
  if (all.length === 0) return 'preparing';

  if (all.every((s) => s === 'cancelled')) return 'cancelled';
  if (
    all.some((s) => ['completed', 'published', 'partial'].includes(s)) &&
    !all.some((s) =>
      [
        'approved',
        'synthesizing',
        'qc_retake',
        'mixing',
        'qc',
        'publishing',
        'awaiting_approval',
        'held',
        'needs_media_recheck',
        'needs_auto_recheck',
        'needs_tts_reconciliation',
        'needs_publish_recheck',
        'queued',
        'queued_gpu',
        'queued_cpu_dsp',
        'queued_llm',
        'queued_tts',
        'queued_mix',
        'queued_publish',
        'running',
        'probing',
        'preparing',
        'demucs',
        'transcribing',
        'diarizing',
        'translating',
        'needs_gpu',
      ].includes(s),
    )
  ) {
    return 'completed';
  }
  if (
    all.some((s) => s === 'failed') &&
    all.every((s) => ['failed', 'cancelled', 'skipped'].includes(s))
  ) {
    return 'failed';
  }
  if (
    all.some((s) =>
      [
        'probing',
        'preparing',
        'demucs',
        'transcribing',
        'diarizing',
        'translating',
        'synthesizing',
        'qc_retake',
        'mixing',
        'qc',
        'publishing',
        'running',
      ].includes(s),
    )
  ) {
    return 'running';
  }
  if (
    all.some((s) =>
      [
        'awaiting_approval',
        'held',
        'needs_media_recheck',
        'needs_auto_recheck',
        'needs_tts_reconciliation',
        'needs_publish_recheck',
        'needs_gpu',
      ].includes(s),
    )
  ) {
    return 'review';
  }
  return 'preparing';
}

export function fetchJobVoiceRecommendations(
  jobId: string,
  params: { provider?: string; top_k?: number; exclude_voice_id?: string } = {},
): Promise<Record<string, unknown>> {
  return get<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/voice-recommendations`,
    {
      query: {
        provider: params.provider,
        top_k: params.top_k,
        exclude_voice_id: params.exclude_voice_id,
      },
    },
  );
}

function cleanApprovePayload(body: DubbingApprovePayload = {}): Record<string, unknown> {
  const payload: Record<string, unknown> = {};
  if (body.strategy !== undefined) payload.strategy = body.strategy;
  if (typeof body.fallback_voice_id === 'string' && body.fallback_voice_id.trim()) {
    payload.fallback_voice_id = body.fallback_voice_id.trim();
  }
  if (typeof body.fallback_voice_name === 'string' && body.fallback_voice_name.trim()) {
    payload.fallback_voice_name = body.fallback_voice_name.trim();
  }
  if (body.acknowledge_recheck !== undefined) {
    payload.acknowledge_recheck = body.acknowledge_recheck;
  }
  if (body.force_over_cap !== undefined) payload.force_over_cap = body.force_over_cap;
  if (body.save_profile !== undefined) payload.save_profile = body.save_profile;
  return payload;
}

export function approveDubbingBatch(
  batchId: string,
  body: DubbingApprovePayload = {},
): Promise<DubbingBatchApproveResponse> {
  return post<DubbingBatchApproveResponse>(
    `/api/dubbing/batches/${encodeURIComponent(batchId)}/approve`,
    cleanApprovePayload(body),
  );
}

export function cancelDubbingBatch(batchId: string): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(
    `/api/dubbing/batches/${encodeURIComponent(batchId)}/cancel`,
    {},
  );
}

export function pauseDubbingBatch(batchId: string): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(
    `/api/dubbing/batches/${encodeURIComponent(batchId)}/pause`,
    {},
  );
}

export function resumeDubbingBatch(batchId: string): Promise<Record<string, unknown>> {
  return post<Record<string, unknown>>(
    `/api/dubbing/batches/${encodeURIComponent(batchId)}/resume`,
    {},
  );
}

export type DubbingBulkQueueAction =
  | 'pause'
  | 'resume'
  | 'approve_recommended'
  | 'retry'
  | 'cancel'
  | 'delete'
  | 'clean_completed';

export interface DubbingBulkQueueRequest {
  action: DubbingBulkQueueAction;
  job_ids?: string[];
  batch_ids?: string[];
}

export function bulkQueueAction(
  payload: DubbingBulkQueueRequest,
): Promise<Record<string, unknown>> {
  const body: Record<string, unknown> = { action: payload.action };
  if (Array.isArray(payload.job_ids) && payload.job_ids.length > 0) {
    body.job_ids = payload.job_ids;
  }
  if (Array.isArray(payload.batch_ids) && payload.batch_ids.length > 0) {
    body.batch_ids = payload.batch_ids;
  }
  return post<Record<string, unknown>>('/api/dubbing/queue/bulk', body);
}

export function fetchJobCues(jobId: string): Promise<Record<string, unknown>> {
  return get<Record<string, unknown>>(`/api/dubbing/jobs/${encodeURIComponent(jobId)}/cues`);
}

export function fetchJobReviewItems(jobId: string): Promise<Record<string, unknown>> {
  return get<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/review-items`,
  );
}

export interface CuePatchRequest {
  cue_id?: number | null;
  speaker_cluster?: string | null;
  character_id?: string | null;
  character_name?: string | null;
  translated_text?: string | null;
  verified_by?: string;
}

export interface CueResynthRequest {
  character_name?: string | null;
  voice_id?: string | null;
  text?: string | null;
  dry_run?: boolean | null;
  remix_and_publish?: boolean;
}

export function patchJobCues(
  jobId: string,
  patchBody: CuePatchRequest,
): Promise<Record<string, unknown>> {
  return patch<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/cues`,
    patchBody,
  );
}

export function resynthCue(
  jobId: string,
  cueId: number | string,
  body: CueResynthRequest = {},
): Promise<Record<string, unknown>> {
  const payload: CueResynthRequest = {
    character_name: body.character_name ?? null,
    voice_id: body.voice_id ?? null,
    text: body.text ?? null,
    dry_run: body.dry_run ?? null,
    remix_and_publish: body.remix_and_publish ?? false,
  };
  return post<Record<string, unknown>>(
    `/api/dubbing/jobs/${encodeURIComponent(jobId)}/cues/${encodeURIComponent(String(cueId))}/resynth`,
    payload,
  );
}

/** Same-origin authenticated proxy URL for a cue's original WAV segment. */
export function cueOriginalAudioUrl(
  jobId: string,
  cueId: number | string,
  cacheBust?: number,
): string {
  const base = `/api/dubbing/jobs/${encodeURIComponent(jobId)}/cues/${encodeURIComponent(String(cueId))}/original.wav`;
  return cacheBust != null ? `${base}?v=${encodeURIComponent(String(cacheBust))}` : base;
}

/** Same-origin authenticated proxy URL for a cue's dubbed WAV segment. */
export function cueDubAudioUrl(jobId: string, cueId: number | string, cacheBust?: number): string {
  const base = `/api/dubbing/jobs/${encodeURIComponent(jobId)}/cues/${encodeURIComponent(String(cueId))}/dub.wav`;
  return cacheBust != null ? `${base}?v=${encodeURIComponent(String(cacheBust))}` : base;
}

export type DubbingCapabilityOption =
  | string
  | {
      id?: string;
      value?: string;
      label?: string;
      name?: string;
      description?: string;
      sub?: string;
    };

export interface DynamicOptionMeta {
  label?: string;
  sub?: string;
}

export interface DynamicSelectOption {
  value: string;
  label: string;
  sub?: string;
}

export interface DubbingCapabilitiesResponse {
  version?: string;
  providers?: DubbingCapabilityOption[];
  tts_models?: DubbingCapabilityOption[];
  tts_providers?: DubbingCapabilityOption[];
  compute_modes?: DubbingCapabilityOption[];
  whisper_models?: DubbingCapabilityOption[];
  voice_modes?: DubbingCapabilityOption[];
  mix_modes?: DubbingCapabilityOption[];
  unknown_fallback_strategies?: DubbingCapabilityOption[];
  intro_outro_policies?: DubbingCapabilityOption[];
  vibi_spending_modes?: DubbingCapabilityOption[];
  separation_modes?: DubbingCapabilityOption[];
  speaker_encoder_backends?: DubbingCapabilityOption[];
  preferred_vi_accents?: DubbingCapabilityOption[];
  asr_backend_policies?: DubbingCapabilityOption[];
  style_genre_categories?: StyleGenreCategory[];
  style_genre_presets?: StyleGenrePreset[];
  style_genre_aliases?: Record<string, string>;
  credit_multipliers?: Record<string, number>;
  features?: Record<string, boolean>;
  [key: string]: unknown;
}

export type DubbingTtsProvider = '9router' | 'vibi_direct' | 'elevenlabs' | 'dry_run';
export type DubbingLlmProvider = '9router' | 'openai_compat' | 'ollama';
export type DubbingComputeDevice = 'cuda' | 'auto' | 'cpu';

export type LlmTaskGroupKey =
  | 'bible_glossary'
  | 'attribution_casting'
  | 'translation_emotion'
  | 'vlm_scene'
  | 'shorten_qc'
  | 'systemone_verifier';

export type LlmTaskModels = Partial<Record<LlmTaskGroupKey, string>>;

export type LlmTaskPresetId = 'studio_hybrid' | 'all_standard' | 'economy';

export interface DubbingLlmModelEntry {
  id: string;
  name?: string;
  label?: string;
  vision?: boolean;
  systemone?: boolean;
  embedding?: boolean;
  tier?: string;
  description?: string;
  [key: string]: unknown;
}

export interface DubbingProviderModelsResponse {
  provider?: string;
  models?: Array<string | DubbingLlmModelEntry>;
  items?: Array<string | DubbingLlmModelEntry>;
  credit_multipliers?: Record<string, number>;
  presets?: Partial<Record<LlmTaskPresetId, LlmTaskModels>>;
  [key: string]: unknown;
}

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
  params: { status?: string; batch_id?: string; limit?: number } = {},
): Promise<DubbingJobsListResponse> {
  return get<DubbingJobsListResponse>('/api/dubbing/jobs', {
    query: {
      status: params.status || undefined,
      batch_id: params.batch_id || undefined,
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
