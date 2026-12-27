import { asNum, asRecord, parseHybridAutoFallback, parseIntroOutro, parseRecommendedFallbackVoice, parseStringArray } from './telemetryHelpers';
import {
  dubbingStatusBadge,
  type BadgeTone,
} from '@media-set/core-ui';
import type {
  DubbingBatchApproveResponse,
  DubbingBatchRecord,
  DubbingDegradation,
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

export type JobStatusGroup = 'active' | 'waiting' | 'paused_action' | 'completed' | 'failed';

export const RUNNING_STATUSES = new Set([
  'initializing_title',
  'probing',
  'preparing',
  'demucs',
  'transcribing',
  'ocr_checking',
  'diarizing',
  'translating',
  'synthesizing',
  'qc_retake',
  'mixing',
  'qc',
  'publishing',
  'running',
]);

export const WAITING_STATUSES = new Set([
  'queued',
  'approved',
  'queued_gpu',
  'queued_cpu_dsp',
  'queued_llm',
  'queued_tts',
  'queued_mix',
  'queued_publish',
]);

export const ACTIVE_STATUSES = RUNNING_STATUSES;

export const AWAITING_STATUSES = new Set([
  'awaiting_approval',
  'needs_casting_review',
  'needs_studio_review',
  'needs_media_recheck',
  'needs_auto_recheck',
  'needs_gpu',
  'needs_tts_reconciliation',
  'needs_publish_recheck',
]);

export const PAUSED_ACTION_STATUSES = new Set([
  'held',
  'awaiting_approval',
  'needs_casting_review',
  'needs_studio_review',
  'needs_media_recheck',
  'needs_auto_recheck',
  'needs_gpu',
  'needs_tts_reconciliation',
  'needs_publish_recheck',
]);

export const DONE_STATUSES = new Set(['completed', 'published', 'partial', 'skipped']);

export const STOPPED_STATUSES = new Set(['failed', 'cancelled']);

export const INDETERMINATE_STATUSES = new Set([
  'queued',
  'probing',
  'preparing',
  'queued_gpu',
  'queued_cpu_dsp',
  'queued_llm',
  'queued_tts',
  'queued_mix',
  'queued_publish',
]);

export const DELETABLE_ACTIVE_STATUSES = new Set([
  'queued',
  'approved',
  'queued_gpu',
  'queued_cpu_dsp',
  'queued_llm',
  'queued_tts',
  'queued_mix',
  'queued_publish',
  'held',
]);

export function normalizeStatus(status: unknown): string {
  return typeof status === 'string' ? status.trim().toLowerCase() : '';
}

export function isPausedStatus(status: unknown): boolean {
  return normalizeStatus(status) === 'held';
}

export function jobIdOf(job: DubbingJobRecord): string {
  if (typeof job.job_id === 'string' && job.job_id.trim()) return job.job_id.trim();
  if (typeof job.id === 'string' && job.id.trim()) return job.id.trim();
  return '';
}

export function batchIdOf(batch: DubbingBatchRecord): string {
  if (typeof batch.batch_id === 'string' && batch.batch_id.trim()) return batch.batch_id.trim();
  if (typeof batch.id === 'string' && batch.id.trim()) return batch.id.trim();
  return '';
}

export function classifyJobStatusGroup(status: unknown): JobStatusGroup {
  const s = normalizeStatus(status);
  if (PAUSED_ACTION_STATUSES.has(s)) return 'paused_action';
  if (WAITING_STATUSES.has(s)) return 'waiting';
  if (DONE_STATUSES.has(s)) return 'completed';
  if (STOPPED_STATUSES.has(s)) return 'failed';
  return 'active';
}

export function isIndeterminateJobStatus(status: unknown): boolean {
  return INDETERMINATE_STATUSES.has(normalizeStatus(status));
}

export interface JobActionFlags {
  canPause: boolean;
  canResume: boolean;
  canApprove: boolean;
  canReviewCues: boolean;
  hasReviewExceptions: boolean;
  reviewExceptionCount: number;
  canCancel: boolean;
  canRetry: boolean;
  canRetryAsr: boolean;
  canRetryMediaAsr: boolean;
  canReconcileTts: boolean;
  canRetryPublish: boolean;
  highlightRetryAsr: boolean;
  canDelete: boolean;
}

export function getJobActionFlags(job: {
  status?: string | null;
  error?: string | null;
  unknown_count?: number | null;
  review_item_count?: number | null;
}): JobActionFlags {
  const s = normalizeStatus(job.status);
  const group = classifyJobStatusGroup(s);
  const isHeld = s === 'held';
  const err = typeof job.error === 'string' ? job.error : '';
  const needsAsr =
    s === 'needs_media_recheck' || (s === 'failed' && /enable_asr|no text subtitles/i.test(err));
  const reviewCount =
    typeof job.review_item_count === 'number' &&
    Number.isFinite(job.review_item_count) &&
    job.review_item_count > 0
      ? Math.round(job.review_item_count)
      : typeof job.unknown_count === 'number' &&
          Number.isFinite(job.unknown_count) &&
          job.unknown_count > 0
        ? Math.round(job.unknown_count)
        : 0;
  const isMediaRecheck = s === 'needs_media_recheck';
  const isTtsReconcile = s === 'needs_tts_reconciliation';
  const isPublishRecheck = s === 'needs_publish_recheck';
  const isNeedsGpu = s === 'needs_gpu';

  return {
    canPause: group === 'active' || group === 'waiting',
    canResume: isHeld,
    canApprove: s === 'awaiting_approval' || s === 'needs_auto_recheck',
    canReviewCues: !isHeld && (group === 'paused_action' || group === 'completed'),
    hasReviewExceptions: reviewCount > 0,
    reviewExceptionCount: reviewCount,
    canCancel: group === 'active' || group === 'waiting' || group === 'paused_action',
    canRetry: group === 'failed' || isMediaRecheck || isPublishRecheck || isNeedsGpu,
    canRetryAsr: group === 'failed' || isMediaRecheck,
    canRetryMediaAsr: isMediaRecheck,
    canReconcileTts: isTtsReconcile,
    canRetryPublish: isPublishRecheck,
    highlightRetryAsr: needsAsr,
    canDelete:
      group === 'paused_action' ||
      group === 'completed' ||
      group === 'failed' ||
      DELETABLE_ACTIVE_STATUSES.has(s),
  };
}

export function statusBadgeTone(status: unknown): BadgeTone {
  const s = normalizeStatus(status);
  if (s === 'cancelled' || s === 'skipped') return 'neutral';
  if (DONE_STATUSES.has(s)) return 'success';
  if (s === 'failed') return 'danger';
  if (s === 'held') return 'warning';
  if (AWAITING_STATUSES.has(s)) return 'warning';
  if (WAITING_STATUSES.has(s) || INDETERMINATE_STATUSES.has(s)) return 'info';
  return dubbingStatusBadge(s).tone;
}

export function formatStageLabel(status: unknown): string {
  const s = normalizeStatus(status);
  if (!s) return 'Unknown';
  const labels: Record<string, string> = {
    queued: 'Queued',
    queued_gpu: 'Wait GPU',
    queued_cpu_dsp: 'Wait DSP',
    queued_llm: 'Wait LLM',
    queued_tts: 'Wait TTS',
    queued_mix: 'Wait Mix',
    queued_publish: 'Wait Publish',
    held: 'Paused',
    initializing_title: 'Initializing Title & TMDB Cast...',
    needs_casting_review: 'Waiting for Casting Review',
    ocr_checking: 'Checking Hardsub OCR',
    needs_studio_review: 'Waiting in Dubarr Studio',
    probing: 'Probing',
    preparing: 'Preparing',
    demucs: 'Demucs',
    transcribing: 'Whisper ASR',
    diarizing: 'ECAPA Diarize',
    translating: 'Translating',
    awaiting_approval: 'Awaiting Approval',
    needs_media_recheck: 'Media Recheck',
    needs_auto_recheck: 'Needs Recheck',
    needs_tts_reconciliation: 'TTS Reconcile',
    needs_publish_recheck: 'Publish Recheck',
    approved: 'Approved',
    synthesizing: 'TTS Synth',
    qc_retake: 'QC Retake',
    mixing: 'Mixing',
    qc: 'QC Check',
    publishing: 'Publishing',
    completed: 'Completed',
    published: 'Published',
    partial: 'Partial',
    failed: 'Failed',
    cancelled: 'Cancelled',
    skipped: 'Skipped',
    needs_gpu: 'Waiting GPU',
  };
  return labels[s] ?? s.replace(/_/g, ' ');
}

export interface PoolBadgeInfo {
  label: string;
  pool: string;
  waiting: boolean;
  tone: BadgeTone;
}

export function resolvePoolBadge(status: unknown): PoolBadgeInfo | null {
  const s = normalizeStatus(status);
  switch (s) {
    case 'initializing_title':
    case 'probing':
    case 'preparing':
      return { label: 'PROBE_NFS', pool: 'probe_nfs', waiting: false, tone: 'info' };
    case 'demucs':
    case 'ocr_checking':
      return { label: 'GPU_VRAM', pool: 'gpu_vram', waiting: false, tone: 'primary' };
    case 'needs_casting_review':
    case 'needs_studio_review':
      return { label: 'REVIEW', pool: 'review', waiting: true, tone: 'warning' };
    case 'queued_gpu':
    case 'needs_gpu':
      return { label: 'Wait·GPU_VRAM', pool: 'gpu_vram', waiting: true, tone: 'info' };
    case 'transcribing':
    case 'diarizing':
      return { label: 'CPU_DSP', pool: 'cpu_dsp', waiting: false, tone: 'primary' };
    case 'queued_cpu_dsp':
      return { label: 'Wait·CPU_DSP', pool: 'cpu_dsp', waiting: true, tone: 'info' };
    case 'translating':
      return { label: 'LLM_NET', pool: 'llm_net', waiting: false, tone: 'primary' };
    case 'queued_llm':
      return { label: 'Wait·LLM_NET', pool: 'llm_net', waiting: true, tone: 'info' };
    case 'synthesizing':
    case 'qc_retake':
      return { label: 'TTS_SYNTH', pool: 'tts_synth', waiting: false, tone: 'primary' };
    case 'queued_tts':
      return { label: 'Wait·TTS_SYNTH', pool: 'tts_synth', waiting: true, tone: 'info' };
    case 'mixing':
    case 'qc':
      return { label: 'CPU_DSP·2u', pool: 'cpu_dsp', waiting: false, tone: 'primary' };
    case 'queued_mix':
      return { label: 'Wait·CPU_DSP·2u', pool: 'cpu_dsp', waiting: true, tone: 'info' };
    case 'publishing':
      return { label: 'PUBLISH_IO', pool: 'publish_io', waiting: false, tone: 'primary' };
    case 'queued_publish':
      return { label: 'Wait·PUBLISH_IO', pool: 'publish_io', waiting: true, tone: 'info' };
    case 'held':
      return { label: 'PAUSED', pool: 'held', waiting: true, tone: 'warning' };
    default:
      return null;
  }
}

export type PhaseChunkState = 'done' | 'active' | 'waiting' | 'paused' | 'error' | 'pending';

export interface PhaseChunkView {
  code: string;
  label: string;
  pool: string;
  state: PhaseChunkState;
}

const PHASE_CHUNK_DEFS: ReadonlyArray<{ code: string; label: string; pool: string }> = [
  { code: 'Probe', label: 'Probe', pool: 'probe_nfs' },
  { code: 'Sep', label: 'Separate', pool: 'gpu_vram' },
  { code: 'ASR', label: 'Transcribe', pool: 'cpu_dsp' },
  { code: 'Diar', label: 'Diarize', pool: 'cpu_dsp' },
  { code: 'LLM', label: 'Translate', pool: 'llm_net' },
  { code: 'TTS', label: 'Synthesize', pool: 'tts_synth' },
  { code: 'Mix', label: 'Mix & QC', pool: 'cpu_dsp' },
  { code: 'Pub', label: 'Publish', pool: 'publish_io' },
];

const STATUS_TO_CHUNK_INDEX: Readonly<Record<string, number>> = {
  queued: 0,
  initializing_title: 0,
  needs_casting_review: 0,
  probing: 0,
  preparing: 0,
  queued_gpu: 1,
  demucs: 1,
  needs_gpu: 1,
  queued_cpu_dsp: 2,
  transcribing: 2,
  ocr_checking: 2,
  needs_media_recheck: 2,
  diarizing: 3,
  queued_llm: 4,
  translating: 4,
  awaiting_approval: 4,
  needs_auto_recheck: 4,
  needs_studio_review: 6,
  approved: 5,
  queued_tts: 5,
  synthesizing: 5,
  qc_retake: 5,
  needs_tts_reconciliation: 5,
  queued_mix: 6,
  mixing: 6,
  qc: 6,
  queued_publish: 7,
  publishing: 7,
  needs_publish_recheck: 7,
  completed: 8,
  published: 8,
  partial: 8,
};

export function buildPhaseChunks(job: {
  status?: string | null;
  failed_at_step?: string | null;
  checkpoints?: string[] | null;
  stage?: string | null;
  phase?: string | null;
}): PhaseChunkView[] {
  const s = normalizeStatus(job.status);
  const failedAt = normalizeStatus(job.failed_at_step);
  const isDone = DONE_STATUSES.has(s);
  const isError = s === 'failed' || s === 'cancelled' || s === 'skipped';
  const isPaused = s === 'held';
  const isWaiting = WAITING_STATUSES.has(s) || AWAITING_STATUSES.has(s);
  const checkpointSet = new Set(parseCheckpoints(job.checkpoints));

  let activeIdx = 0;
  if (isDone) {
    activeIdx = PHASE_CHUNK_DEFS.length;
  } else if (s in STATUS_TO_CHUNK_INDEX) {
    activeIdx = STATUS_TO_CHUNK_INDEX[s];
  } else if (failedAt && failedAt in STATUS_TO_CHUNK_INDEX) {
    activeIdx = STATUS_TO_CHUNK_INDEX[failedAt];
  } else {
    const hint = normalizeStatus(job.stage ?? job.phase);
    if (hint && hint in STATUS_TO_CHUNK_INDEX) {
      activeIdx = STATUS_TO_CHUNK_INDEX[hint];
    } else if (checkpointSet.has('mixed_audio')) {
      activeIdx = 7;
    } else if (checkpointSet.has('tts_partial')) {
      activeIdx = 5;
    } else if (checkpointSet.has('translate')) {
      activeIdx = 5;
    } else if (checkpointSet.has('diarize')) {
      activeIdx = 4;
    } else if (checkpointSet.has('asr')) {
      activeIdx = 3;
    } else if (checkpointSet.has('stems')) {
      activeIdx = 2;
    }
  }

  return PHASE_CHUNK_DEFS.map((def, idx) => {
    let state: PhaseChunkState;
    if (isDone || idx < activeIdx) {
      state = 'done';
    } else if (idx === activeIdx) {
      if (isError) state = 'error';
      else if (isPaused) state = 'paused';
      else if (isWaiting) state = 'waiting';
      else state = 'active';
    } else {
      state = 'pending';
    }
    return { ...def, state };
  });
}

export interface PipelineStepView {
  id: string;
  label: string;
  state: 'done' | 'active' | 'waiting' | 'error' | 'pending';
  checkpointKey: string | null;
  cached: boolean;
  resumeStep: DubbingResumeStep | null;
  canInlineResume: boolean;
}

export const STEP_INDEX: Readonly<Record<string, number>> = {
  queued: 0,
  initializing_title: 0,
  needs_casting_review: 0,
  probing: 0,
  preparing: 0,
  queued_gpu: 1,
  demucs: 1,
  queued_cpu_dsp: 2,
  transcribing: 2,
  ocr_checking: 2,
  needs_media_recheck: 2,
  diarizing: 3,
  queued_llm: 4,
  translating: 4,
  awaiting_approval: 5,
  needs_auto_recheck: 5,
  approved: 5,
  queued_tts: 6,
  synthesizing: 6,
  qc_retake: 6,
  needs_tts_reconciliation: 6,
  needs_gpu: 6,
  needs_studio_review: 7,
  queued_mix: 7,
  mixing: 7,
  qc: 7,
  queued_publish: 7,
  publishing: 7,
  needs_publish_recheck: 7,
  held: 0,
  completed: 8,
  published: 8,
  partial: 8,
};

const RECOVERY_GATE_STATUSES = new Set([
  'needs_media_recheck',
  'needs_tts_reconciliation',
  'needs_publish_recheck',
  'needs_gpu',
]);

const CHECKPOINT_LABELS: Readonly<Record<string, string>> = {
  stems: '3-Stem Audio',
  asr: 'Whisper ASR',
  diarize: 'Diarization',
  translate: 'Translation',
  tts_partial: 'TTS Cache',
  mixed_audio: 'Mixed Audio',
  published: 'Published',
};

export function parseCheckpoints(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const out: string[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (typeof item !== 'string') continue;
    const key = item.trim().toLowerCase();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    out.push(key);
  }
  return out;
}

export function formatCheckpointLabel(key: string): string {
  const norm = key.trim().toLowerCase();
  return CHECKPOINT_LABELS[norm] ?? norm.replace(/_/g, ' ');
}

export const RESTART_STEP_OPTIONS: ReadonlyArray<{
  value: DubbingResumeStep;
  label: string;
  sub: string;
}> = [
  { value: 'auto', label: 'Auto (deepest safe)', sub: 'Keep every valid checkpoint on disk' },
  { value: 'demucs', label: 'Demucs / 3-Stem', sub: 'Re-run stem separation from source' },
  { value: 'transcribing', label: 'Whisper ASR', sub: 'Preserve stems; re-run transcription' },
  { value: 'diarizing', label: 'ECAPA Diarize', sub: 'Preserve stems + ASR cues' },
  { value: 'translating', label: 'Translate', sub: 'Preserve stems + ASR + diarization' },
  { value: 'synthesizing', label: 'TTS Synth', sub: 'Reuse TTS cache & aligned WAVs' },
  { value: 'mixing', label: '5-Lane Mix', sub: 'Hot remix at $0 TTS credit' },
  { value: 'publishing', label: 'Publish ($0)', sub: 'Republish existing mix at $0 credit' },
];

export function buildRestartStepOptions(
  resumableStep?: string | null,
): Array<{ value: DubbingResumeStep; label: string; sub: string }> {
  const hint = typeof resumableStep === 'string' && resumableStep.trim() ? resumableStep.trim() : 'deepest safe';
  return RESTART_STEP_OPTIONS.map((opt, idx) =>
    idx === 0 ? { ...opt, label: `Auto (${hint})` } : { ...opt },
  );
}

const PIPELINE_STEP_DEFS: ReadonlyArray<{
  id: string;
  label: string;
  statuses: string[];
  checkpointKey: string | null;
  resumeStep: DubbingResumeStep | null;
}> = [
  {
    id: 'queued',
    label: 'Queued',
    statuses: ['queued', 'probing', 'preparing'],
    checkpointKey: null,
    resumeStep: 'demucs',
  },
  {
    id: 'demucs',
    label: '3-Stem Audio',
    statuses: ['demucs'],
    checkpointKey: 'stems',
    resumeStep: 'demucs',
  },
  {
    id: 'whisper',
    label: 'ASR & Align',
    statuses: ['transcribing', 'needs_media_recheck'],
    checkpointKey: 'asr',
    resumeStep: 'transcribing',
  },
  {
    id: 'ecapa',
    label: 'Diarize & Cast',
    statuses: ['diarizing'],
    checkpointKey: 'diarize',
    resumeStep: 'diarizing',
  },
  {
    id: 'translate',
    label: 'Bible & Translate',
    statuses: ['translating'],
    checkpointKey: 'translate',
    resumeStep: 'translating',
  },
  {
    id: 'approval',
    label: 'Approval',
    statuses: ['awaiting_approval', 'needs_auto_recheck', 'approved'],
    checkpointKey: null,
    resumeStep: 'translating',
  },
  {
    id: 'tts',
    label: 'TTS Synth',
    statuses: ['synthesizing', 'qc_retake', 'needs_tts_reconciliation', 'needs_gpu'],
    checkpointKey: 'tts_partial',
    resumeStep: 'synthesizing',
  },
  {
    id: 'mix_qc',
    label: 'Mix & QC',
    statuses: ['mixing', 'qc', 'publishing', 'needs_publish_recheck'],
    checkpointKey: 'mixed_audio',
    resumeStep: 'mixing',
  },
  {
    id: 'done',
    label: 'Published',
    statuses: ['completed', 'published', 'partial'],
    checkpointKey: 'published',
    resumeStep: 'publishing',
  },
];

function findLastStageIndexFromLog(stageLog: DubbingStageLogEntry[] | null | undefined): number {
  if (!Array.isArray(stageLog)) return -1;
  for (let i = stageLog.length - 1; i >= 0; i -= 1) {
    const rawStage = normalizeStatus(stageLog[i]?.stage);
    if (rawStage && rawStage in STEP_INDEX) {
      return STEP_INDEX[rawStage];
    }
  }
  return -1;
}

export function resolvePipelineStepIndex(
  job: Pick<DubbingJobDetail, 'status' | 'stage' | 'phase' | 'failed_at_step' | 'stage_log'>,
): number {
  const s = normalizeStatus(job.status);
  if (DONE_STATUSES.has(s)) return 8;

  const isStoppedOrGated =
    s === 'failed' || s === 'cancelled' || s === 'skipped' || s.startsWith('needs_');

  if (isStoppedOrGated) {
    const failedStep = normalizeStatus(job.failed_at_step);
    if (failedStep && failedStep in STEP_INDEX) {
      return STEP_INDEX[failedStep];
    }
    if (s in STEP_INDEX) {
      return STEP_INDEX[s];
    }
    const logIdx = findLastStageIndexFromLog(job.stage_log);
    if (logIdx >= 0) {
      return logIdx;
    }
    const stageHint = normalizeStatus(job.stage ?? job.phase);
    if (stageHint && stageHint in STEP_INDEX) {
      return STEP_INDEX[stageHint];
    }
    return 0;
  }

  if (s in STEP_INDEX) {
    return STEP_INDEX[s];
  }
  const stageHint = normalizeStatus(job.stage ?? job.phase);
  if (stageHint && stageHint in STEP_INDEX) {
    return STEP_INDEX[stageHint];
  }
  const logIdx = findLastStageIndexFromLog(job.stage_log);
  return logIdx >= 0 ? logIdx : 0;
}

export function buildPipelineSteps(
  job: Pick<
    DubbingJobDetail,
    'status' | 'stage' | 'phase' | 'error' | 'checkpoints' | 'failed_at_step' | 'stage_log'
  >,
): PipelineStepView[] {
  const s = normalizeStatus(job.status);
  const failedAtStep = normalizeStatus(job.failed_at_step);
  const checkpointSet = new Set(parseCheckpoints(job.checkpoints));
  const isDone = DONE_STATUSES.has(s);
  const isError = s === 'failed' || s === 'cancelled' || s === 'skipped';
  const isWaiting =
    s === 'awaiting_approval' ||
    s === 'needs_auto_recheck' ||
    s === 'held' ||
    WAITING_STATUSES.has(s) ||
    RECOVERY_GATE_STATUSES.has(s);
  const canRecover = isError || RECOVERY_GATE_STATUSES.has(s);

  const currentIdx = resolvePipelineStepIndex(job);

  return PIPELINE_STEP_DEFS.map((def, idx) => {
    const cached =
      def.checkpointKey != null &&
      (checkpointSet.has(def.checkpointKey) || (def.checkpointKey === 'published' && isDone));
    const resumeStep: DubbingResumeStep | null =
      def.id === 'mix_qc' && (failedAtStep === 'publishing' || s === 'needs_publish_recheck')
        ? 'publishing'
        : def.resumeStep;
    const isCurrent = idx === currentIdx;
    let state: PipelineStepView['state'];
    if (isDone) {
      state = 'done';
    } else if (idx < currentIdx) {
      state = 'done';
    } else if (isCurrent) {
      state = isError ? 'error' : isWaiting ? 'waiting' : 'active';
    } else {
      state = 'pending';
    }
    return {
      id: def.id,
      label: def.label,
      state,
      checkpointKey: def.checkpointKey,
      cached,
      resumeStep,
      canInlineResume: canRecover && isCurrent && resumeStep !== null,
    };
  });
}

export interface MacroStageDef {
  id: string;
  label: string;
}

export const MACRO_STAGES: ReadonlyArray<MacroStageDef> = [
  { id: 'prep_stems', label: '1. Prep & 3-Stem' },
  { id: 'asr_cast', label: '2. ASR & Cast' },
  { id: 'bible_translate', label: '3. Bible & Translate' },
  { id: 'tts_align', label: '4. TTS & Align' },
  { id: 'mix_publish', label: '5. 5-Lane Mix & Publish' },
];

const STEP_TO_MACRO_INDEX: ReadonlyArray<number> = [0, 0, 1, 1, 2, 2, 3, 4, 4];

export interface MacroStageProgressView {
  macroStages: ReadonlyArray<MacroStageDef>;
  activeMacroIndex: number;
  progressFraction: number;
  progressPct: number;
  isDone: boolean;
  isMoving: boolean;
  failedStepLabel: string | null;
}

export function buildMacroStageProgress(
  job: Pick<DubbingJobDetail, 'status' | 'stage' | 'phase' | 'failed_at_step' | 'stage_log'>,
  steps: PipelineStepView[],
  progressPct: number | null,
): MacroStageProgressView {
  const s = normalizeStatus(job.status);
  const isDone = DONE_STATUSES.has(s);
  const isStopped = s === 'failed' || s === 'cancelled' || s === 'skipped';
  const stepIdx = resolvePipelineStepIndex(job);
  const activeMacroIndex = isDone
    ? MACRO_STAGES.length - 1
    : (STEP_TO_MACRO_INDEX[stepIdx] ?? 0);
  const fallbackPct = Math.round((activeMacroIndex / (MACRO_STAGES.length - 1)) * 100);
  const resolvedPct = isDone
    ? 100
    : progressPct != null && Number.isFinite(progressPct)
      ? Math.max(0, Math.min(100, Math.round(progressPct)))
      : fallbackPct;
  const failedStepRaw = normalizeStatus(job.failed_at_step);
  const failedStepLabel =
    isStopped || RECOVERY_GATE_STATUSES.has(s)
      ? failedStepRaw
        ? formatStageLabel(failedStepRaw)
        : (steps[stepIdx]?.label ?? formatStageLabel(s))
      : null;

  return {
    macroStages: MACRO_STAGES,
    activeMacroIndex,
    progressFraction: Math.max(0, Math.min(1, resolvedPct / 100)),
    progressPct: resolvedPct,
    isDone,
    isMoving:
      !isDone &&
      !isStopped &&
      !PAUSED_ACTION_STATUSES.has(s) &&
      !WAITING_STATUSES.has(s),
    failedStepLabel,
  };
}

const VOICE_LISTEN_STATUSES = new Set([
  'demucs',
  'transcribing',
  'diarizing',
  'synthesizing',
  'qc_retake',
  'mixing',
]);

const VOICE_THINK_STATUSES = new Set([
  'queued',
  'probing',
  'preparing',
  'translating',
  'approved',
  'qc',
  'publishing',
  'running',
]);

export function resolveVoiceLoaderState(status: unknown): 'listen' | 'think' | 'idle' {
  const s = normalizeStatus(status);
  if (VOICE_LISTEN_STATUSES.has(s)) return 'listen';
  if (VOICE_THINK_STATUSES.has(s)) return 'think';
  return 'idle';
}

export function isApprovalCardStatus(status: unknown): boolean {
  const s = normalizeStatus(status);
  return s === 'awaiting_approval' || s === 'needs_auto_recheck';
}

export function isRecoveryCardStatus(status: unknown): boolean {
  const s = normalizeStatus(status);
  return (
    s === 'failed' ||
    s === 'cancelled' ||
    s === 'needs_media_recheck' ||
    s === 'needs_tts_reconciliation' ||
    s === 'needs_publish_recheck' ||
    s === 'needs_gpu'
  );
}

const VALID_RESUME_STEPS = new Set<string>([
  'auto',
  'demucs',
  'transcribing',
  'diarizing',
  'translating',
  'synthesizing',
  'mixing',
  'publishing',
]);

function asValidResumeStep(raw: unknown): DubbingResumeStep | null {
  const norm = normalizeStatus(raw);
  return VALID_RESUME_STEPS.has(norm) ? (norm as DubbingResumeStep) : null;
}

export interface RecoveryPrimaryAction {
  kind: 'retry_asr' | 'reconcile_tts' | 'retry_publish' | 'resume_step';
  label: string;
  fromStep?: DubbingResumeStep;
  hint: string;
}

export function resolveRecoveryPrimaryAction(
  job: Pick<DubbingJobDetail, 'status' | 'resumable_from_step' | 'failed_at_step'>,
): RecoveryPrimaryAction {
  const s = normalizeStatus(job.status);
  if (s === 'needs_media_recheck') {
    return {
      kind: 'retry_asr',
      label: 'Retry with Whisper ASR',
      fromStep: 'transcribing',
      hint: 'Preserves stems and re-runs transcription using Whisper ASR.',
    };
  }
  if (s === 'needs_tts_reconciliation') {
    return {
      kind: 'reconcile_tts',
      label: 'Reconcile TTS & Resume',
      fromStep: 'synthesizing',
      hint: 'Promotes cached TTS audio, clears provider holds, and resumes synthesis.',
    };
  }
  if (s === 'needs_publish_recheck') {
    return {
      kind: 'retry_publish',
      label: 'Retry Publish ($0)',
      fromStep: 'publishing',
      hint: 'Republishes the existing mixed audio without spending TTS credits.',
    };
  }
  const targetStep =
    asValidResumeStep(job.resumable_from_step) ??
    asValidResumeStep(job.failed_at_step) ??
    'auto';
  return {
    kind: 'resume_step',
    label: `Resume from ${targetStep}`,
    fromStep: targetStep,
    hint: 'Resumes from the deepest verified checkpoint without redoing finished work.',
  };
}

export function computeJobElapsedSeconds(
  job: Pick<DubbingJobDetail, 'elapsed_seconds' | 'started_at' | 'created_at' | 'completed_at' | 'updated_at' | 'status'>,
  nowMs = Date.now(),
): number | null {
  if (typeof job.elapsed_seconds === 'number' && Number.isFinite(job.elapsed_seconds) && job.elapsed_seconds >= 0) {
    return job.elapsed_seconds;
  }
  const startRaw = job.started_at || job.created_at;
  if (!startRaw) return null;
  const startMs = Date.parse(startRaw);
  if (Number.isNaN(startMs)) return null;
  const s = normalizeStatus(job.status);
  const endRaw = DONE_STATUSES.has(s) || s === 'failed' || s === 'cancelled'
    ? (job.completed_at || job.updated_at || null)
    : null;
  const endMs = endRaw ? Date.parse(endRaw) : nowMs;
  if (Number.isNaN(endMs) || endMs < startMs) return null;
  return Math.floor((endMs - startMs) / 1000);
}

export interface NormalizedQueueJob {
  jobId: string;
  batchId: string;
  label: string;
  inputSource: 'flasharr' | 'manual';
  jobType: DubbingJobType;
  status: string;
  statusGroup: JobStatusGroup;
  progress: number | null;
  indeterminate: boolean;
  credits: number;
  actualCredits: number | null;
  sourcePath: string;
  error: string | null;
  message: string | null;
  createdAt: string | null;
  updatedAt: string | null;
  elapsedSeconds: number | null;
  durationSec: number | null;
  speakerCount: number | null;
  outputFormat: 'mkv' | 'mka' | null;
  gateTitle: string | null;
  gateCause: string | null;
  stepIndex: number;
  stepTotal: number;
  unknownCount: number | null;
  dubCueCount: number | null;
  unknownPct: number | null;
  reviewItemCount: number | null;
  checkpoints: string[];
  failedAtStep: string | null;
  resumableFromStep: string | null;
  hybridAutoFallback: HybridAutoFallbackInfo | null;
  recommendedFallbackVoice: RecommendedFallbackVoice | null;
  recheckReasons: string[];
  recheckHardBlockers: string[];
  introOutro: JobIntroOutroInfo | null;
  queueOrder: number;
  degradations: DubbingDegradation[];
  actions: JobActionFlags;
  raw: DubbingJobRecord;
}

export type DubbingQueueRow =
  | {
      kind: 'single';
      key: string;
      batch: DubbingBatchRecord;
      job: NormalizedQueueJob;
      queueOrder: number;
    }
  | {
      kind: 'batch';
      key: string;
      batchId: string;
      title: string;
      scope: string;
      inputSource: 'flasharr' | 'manual';
      jobType: DubbingJobType;
      queueOrder: number;
      batch: DubbingBatchRecord;
      jobs: NormalizedQueueJob[];
      aggregateStatus: string;
      aggregateProgress: number | null;
      indeterminate: boolean;
      totalCredits: number;
      createdAt: string | null;
      updatedAt: string | null;
      doneCount: number;
      activeCount: number;
      waitingCount: number;
      pausedCount: number;
      awaitingCount: number;
      failedCount: number;
      cancelledCount: number;
      approvableCount: number;
      canApproveBatch: boolean;
      canPauseBatch: boolean;
      canResumeBatch: boolean;
      canCancel: boolean;
      canDelete: boolean;
    };

export interface DubbingQueueCounts {
  all: number;
  active: number;
  waiting: number;
  paused_action: number;
  completed: number;
  failed: number;
}

function normalizeProgress(value: unknown): number | null {
  if (typeof value !== 'number' || !Number.isFinite(value)) return null;
  if (value > 1 && value <= 100) return value / 100;
  return Math.max(0, Math.min(1, value));
}

function normalizeCredits(job: DubbingJobRecord): number {
  if (typeof job.credits === 'number' && Number.isFinite(job.credits)) return job.credits;
  if (typeof job.estimated_credits === 'number' && Number.isFinite(job.estimated_credits)) {
    return job.estimated_credits;
  }
  return 0;
}

function resolveInputSource(
  job: DubbingJobRecord | null,
  batch: DubbingBatchRecord,
): 'flasharr' | 'manual' {
  const raw = String(job?.input_source ?? batch.input_source ?? '')
    .trim()
    .toLowerCase();
  if (raw === 'manual') return 'manual';
  return 'flasharr';
}

function resolveOutputFormat(job: DubbingJobRecord): 'mkv' | 'mka' | null {
  if (typeof job.output_video === 'string' && job.output_video.trim()) return 'mkv';
  if (typeof job.output_mka === 'string' && job.output_mka.trim()) return 'mka';
  return null;
}

function resolveIsoString(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed ? trimmed : null;
}

function resolveLatestTimestamp(timestamps: Array<string | null | undefined>): string | null {
  let bestIso: string | null = null;
  let bestMs = -Infinity;
  for (const ts of timestamps) {
    if (!ts) continue;
    const ms = Date.parse(ts);
    if (!Number.isNaN(ms) && ms > bestMs) {
      bestMs = ms;
      bestIso = ts;
    }
  }
  return bestIso;
}

export type DubbingJobType = 'dub' | 'sub';

export function resolveJobType(
  job?: DubbingJobRecord | null,
  batch?: DubbingBatchRecord | null,
): DubbingJobType {
  const raw =
    job?.job_type ??
    (job?.artifacts as Record<string, unknown> | undefined)?.job_type ??
    (batch?.options as Record<string, unknown> | undefined)?.job_type ??
    (String(batch?.scope ?? '').toLowerCase() === 'subtitle' ? 'sub' : 'dub');
  return String(raw ?? 'dub').trim().toLowerCase() === 'sub' ? 'sub' : 'dub';
}

export function parseDegradations(raw: unknown): DubbingDegradation[] {
  if (!Array.isArray(raw)) return [];
  const out: DubbingDegradation[] = [];
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue;
    const rec = item as Record<string, unknown>;
    const stage = typeof rec.stage === 'string' && rec.stage.trim() ? rec.stage.trim() : 'unknown';
    const component =
      typeof rec.component === 'string' && rec.component.trim() ? rec.component.trim() : 'unknown';
    const reason = typeof rec.reason === 'string' ? rec.reason.trim() : '';
    const fallback = typeof rec.fallback === 'string' ? rec.fallback.trim() : '';
    const rawSeverity = typeof rec.severity === 'string' ? rec.severity.trim().toLowerCase() : '';
    const severity =
      rawSeverity === 'info' || rawSeverity === 'warn' || rawSeverity === 'error'
        ? rawSeverity
        : 'warn';
    const ts = typeof rec.ts === 'string' && rec.ts.trim() ? rec.ts.trim() : null;
    out.push({ stage, component, reason, fallback, severity, ts });
  }
  return out;
}

function normalizeQueueOrder(raw: unknown): number {
  const n = asNum(raw);
  if (n == null || !Number.isFinite(n) || n <= 0) return 0;
  return Math.trunc(n);
}

function normalizeJob(
  batch: DubbingBatchRecord,
  job: DubbingJobRecord,
  liveByJobId: Record<string, DubbingLiveEvent>,
): NormalizedQueueJob {
  const jId = jobIdOf(job);
  const bId = batchIdOf(batch);
  const live = jId ? liveByJobId[jId] : undefined;
  const status = normalizeStatus(live?.status ?? job.status ?? batch.status ?? 'queued');
  const error = live?.error ?? (typeof job.error === 'string' ? job.error : null);
  const progressRaw = live?.progress ?? normalizeProgress(job.progress);
  const progress = DONE_STATUSES.has(status) ? 1 : progressRaw;
  const label =
    (typeof job.label === 'string' && job.label.trim()) ||
    (typeof job.title === 'string' && job.title.trim()) ||
    (typeof batch.title === 'string' && batch.title.trim()) ||
    jId ||
    bId ||
    'Untitled Job';
  const sourcePath = String(job.canonical_path ?? job.source_path ?? '').trim();
  const unknownCount = asNum(job.unknown_count);
  const dubCueCount = asNum(job.dub_cue_count) ?? asNum(job.cue_count);
  const unknownPct = asNum(job.unknown_pct);
  const reviewItemCount = asNum(job.review_item_count);
  const speakerCount = asNum(job.speaker_count);
  const durationSec =
    asNum(job.duration_seconds) ??
    asNum(job.duration_sec) ??
    (asNum(job.duration_ms) != null ? Math.round(asNum(job.duration_ms)! / 1000) : null);
  const createdAt = resolveIsoString(job.created_at) ?? resolveIsoString(batch.created_at);
  const updatedAt =
    resolveIsoString(job.updated_at) ??
    resolveIsoString(job.completed_at) ??
    resolveIsoString(job.started_at) ??
    createdAt ??
    resolveIsoString(batch.updated_at);
  const elapsedSeconds = computeJobElapsedSeconds({
    elapsed_seconds: job.elapsed_seconds,
    started_at: job.started_at,
    created_at: job.created_at ?? batch.created_at,
    completed_at: job.completed_at,
    updated_at: job.updated_at ?? batch.updated_at,
    status,
  });
  const gateRec = asRecord(job.gate_info);
  const gateTitle = resolveIsoString(gateRec?.title);
  const gateCause = resolveIsoString(gateRec?.cause) ?? resolveIsoString(gateRec?.reason);
  const hybridAutoFallback = parseHybridAutoFallback(job.hybrid_auto_fallback);
  const recommendedFallbackVoice = parseRecommendedFallbackVoice(job.recommended_fallback_voice);
  const recheckReasons = parseStringArray(job.recheck_reasons);
  const recheckHardBlockers = parseStringArray(job.recheck_hard_blockers);
  const introOutro = parseIntroOutro(job.intro_outro);
  const queueOrder = normalizeQueueOrder(job.queue_order);
  const degradations = parseDegradations(job.degradations);
  const stepIdxZero = resolvePipelineStepIndex({
    status,
    stage: job.stage,
    phase: job.phase,
    failed_at_step: job.failed_at_step,
    stage_log: undefined,
  });

  return {
    jobId: jId,
    batchId: bId,
    label,
    inputSource: resolveInputSource(job, batch),
    jobType: resolveJobType(job, batch),
    status,
    statusGroup: classifyJobStatusGroup(status),
    progress,
    indeterminate: isIndeterminateJobStatus(status) && progress === null,
    credits: normalizeCredits(job),
    actualCredits: asNum(job.actual_credits),
    sourcePath,
    error,
    message: live?.message ?? (typeof job.message === 'string' ? job.message : null),
    createdAt,
    updatedAt,
    elapsedSeconds,
    durationSec,
    speakerCount,
    outputFormat: resolveOutputFormat(job),
    gateTitle,
    gateCause,
    stepIndex: Math.min(PIPELINE_STEP_DEFS.length, Math.max(1, stepIdxZero + 1)),
    stepTotal: PIPELINE_STEP_DEFS.length,
    unknownCount,
    dubCueCount,
    unknownPct,
    reviewItemCount,
    checkpoints: parseCheckpoints(job.checkpoints),
    failedAtStep:
      typeof job.failed_at_step === 'string' && job.failed_at_step.trim()
        ? job.failed_at_step.trim()
        : null,
    resumableFromStep:
      typeof job.resumable_from_step === 'string' && job.resumable_from_step.trim()
        ? job.resumable_from_step.trim()
        : null,
    hybridAutoFallback,
    recommendedFallbackVoice,
    recheckReasons,
    recheckHardBlockers,
    introOutro,
    queueOrder,
    degradations,
    actions: getJobActionFlags({
      status,
      error,
      unknown_count: unknownCount,
      review_item_count: reviewItemCount,
    }),
    raw: job,
  };
}

function matchesSearch(batch: DubbingBatchRecord, job: NormalizedQueueJob, needle: string): boolean {
  if (!needle) return true;
  const hay = [
    batch.title,
    batchIdOf(batch),
    batch.scope_ref,
    job.label,
    job.jobId,
    job.sourcePath,
    typeof job.raw.source_path === 'string' ? job.raw.source_path : '',
  ]
    .filter(Boolean)
    .join(' ')
    .toLowerCase();
  return hay.includes(needle);
}

const NATURAL_COLLATOR = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

function extractSeasonEpisode(job: NormalizedQueueJob): { season: number | null; episode: number | null } {
  const sRaw = asNum(job.raw.season_number);
  const eRaw = asNum(job.raw.episode_number);
  if (sRaw != null && eRaw != null) {
    return { season: sRaw, episode: eRaw };
  }
  const hay = `${job.label} ${job.sourcePath}`;
  const m = hay.match(/\bS(\d{1,3})\s*E(\d{1,4})\b/i);
  if (m) {
    return {
      season: sRaw ?? Number.parseInt(m[1], 10),
      episode: eRaw ?? Number.parseInt(m[2], 10),
    };
  }
  return { season: sRaw, episode: eRaw };
}

export function compareJobsNaturalEpisode(a: NormalizedQueueJob, b: NormalizedQueueJob): number {
  const ea = extractSeasonEpisode(a);
  const eb = extractSeasonEpisode(b);
  if (ea.season != null && eb.season != null && ea.season !== eb.season) {
    return ea.season - eb.season;
  }
  if (ea.episode != null && eb.episode != null && ea.episode !== eb.episode) {
    return ea.episode - eb.episode;
  }
  const labelCmp = NATURAL_COLLATOR.compare(a.label, b.label);
  if (labelCmp !== 0) return labelCmp;
  return NATURAL_COLLATOR.compare(a.sourcePath, b.sourcePath);
}

function aggregateBatchStatus(jobs: NormalizedQueueJob[], fallback: unknown): string {
  if (jobs.length === 0) return normalizeStatus(fallback || 'queued');
  const active = jobs.find((j) => j.statusGroup === 'active');
  if (active) return active.status;
  if (jobs.some((j) => j.status === 'awaiting_approval')) return 'awaiting_approval';
  const action = jobs.find((j) => AWAITING_STATUSES.has(j.status));
  if (action) return action.status;
  const waiting = jobs.find((j) => j.statusGroup === 'waiting');
  if (waiting) return waiting.status;
  if (jobs.some((j) => j.status === 'held')) return 'held';
  if (jobs.every((j) => j.statusGroup === 'completed')) return 'completed';
  if (jobs.some((j) => j.status === 'failed')) return 'failed';
  if (jobs.every((j) => j.status === 'cancelled')) return 'cancelled';
  return normalizeStatus(fallback || jobs[0].status);
}

/**
 * Reconciles Dubarr's `/batches` list with the authoritative `/jobs` list so
 * jobs deleted in Dubarr miniUI disappear immediately, empty batches are dropped,
 * and standalone jobs created outside Flasharr still appear.
 */
export function reconcileBatchesWithJobs(
  batches: DubbingBatchRecord[],
  liveJobs: DubbingJobRecord[],
  options?: { pruneMissing?: boolean },
): DubbingBatchRecord[] {
  const pruneMissing = options?.pruneMissing ?? true;
  const liveById = new Map<string, DubbingJobRecord>();
  for (const job of liveJobs) {
    const id = jobIdOf(job);
    if (id) liveById.set(id, job);
  }

  const seenJobIds = new Set<string>();
  const out: DubbingBatchRecord[] = [];
  const outByBatchId = new Map<string, DubbingBatchRecord>();

  for (const batch of batches) {
    const rawJobs = Array.isArray(batch.jobs) ? batch.jobs : [];
    const aliveJobs: DubbingJobRecord[] = [];
    for (const embedded of rawJobs) {
      const id = jobIdOf(embedded);
      if (!id) continue;
      const fresh = liveById.get(id);
      if (!fresh && pruneMissing) continue;
      seenJobIds.add(id);
      aliveJobs.push(fresh ? { ...embedded, ...fresh } : embedded);
    }
    if (aliveJobs.length > 0) {
      const merged: DubbingBatchRecord = { ...batch, jobs: aliveJobs };
      out.push(merged);
      const bId = batchIdOf(merged);
      if (bId) outByBatchId.set(bId, merged);
    }
  }

  const syntheticByBatchId = new Map<string, DubbingBatchRecord>();
  for (const job of liveJobs) {
    const id = jobIdOf(job);
    if (!id || seenJobIds.has(id)) continue;
    const rawBatchId =
      typeof job.batch_id === 'string' && job.batch_id.trim() ? job.batch_id.trim() : '';
    const batchId = rawBatchId || id;
    if (rawBatchId) {
      const existingBatch = outByBatchId.get(rawBatchId) ?? syntheticByBatchId.get(rawBatchId);
      if (existingBatch) {
        if (!Array.isArray(existingBatch.jobs)) existingBatch.jobs = [];
        existingBatch.jobs.push(job);
        seenJobIds.add(id);
        continue;
      }
    }
    const synthetic: DubbingBatchRecord = {
      id: batchId,
      batch_id: batchId,
      title: job.title || job.label || id,
      scope: 'episode',
      scope_ref: batchId,
      status: job.status ?? 'queued',
      input_source: job.input_source ?? 'manual',
      jobs: [job],
    };
    out.push(synthetic);
    if (rawBatchId) syntheticByBatchId.set(rawBatchId, synthetic);
    seenJobIds.add(id);
  }

  return out;
}

export type DubbingSourceFilter = 'all' | 'flasharr' | 'manual';
export type DubbingTypeFilter = 'all' | 'dub' | 'sub';

export interface DubbingTypeCounts {
  all: number;
  dub: number;
  sub: number;
}

export function countDubbingTypes(batches: DubbingBatchRecord[]): DubbingTypeCounts {
  const counts: DubbingTypeCounts = { all: 0, dub: 0, sub: 0 };
  for (const batch of batches) {
    const rawJobs = Array.isArray(batch.jobs) ? batch.jobs : [];
    for (const j of rawJobs) {
      const jt = resolveJobType(j, batch);
      counts.all += 1;
      counts[jt] += 1;
    }
  }
  return counts;
}
export type DubbingSortColumn = 'queue_order' | 'label' | 'status' | 'progress' | 'credits' | 'updated';
export type DubbingSortDirection = 'asc' | 'desc';

export interface DubbingSourceCounts {
  all: number;
  flasharr: number;
  manual: number;
}

// Downloader-first default ordering tier:
// 1 = Active (running in a pool)
// 2 = Action Needed (awaiting_approval / needs_*)
// 3 = Waiting (queued_*, approved, queued)
// 4 = Paused (held)
// 5 = Terminal / History (completed, published, partial, failed, cancelled, skipped) -> created_at DESC
function downloaderTier(status: unknown): number {
  const s = normalizeStatus(status);
  if (RUNNING_STATUSES.has(s)) return 1;
  if (AWAITING_STATUSES.has(s)) return 2;
  if (WAITING_STATUSES.has(s)) return 3;
  if (s === 'held') return 4;
  return 5;
}

const DUBBING_STATUS_SORT_RANK: Record<string, number> = {
  // Tier 1: Active Running
  synthesizing: 1,
  qc_retake: 2,
  mixing: 3,
  qc: 4,
  publishing: 5,
  translating: 6,
  diarizing: 7,
  transcribing: 8,
  demucs: 9,
  preparing: 10,
  probing: 11,
  running: 12,
  // Tier 2: Action Needed
  needs_media_recheck: 1,
  needs_auto_recheck: 2,
  awaiting_approval: 3,
  needs_tts_reconciliation: 4,
  needs_publish_recheck: 5,
  needs_gpu: 6,
  // Tier 3: Waiting
  queued_publish: 1,
  queued_mix: 2,
  queued_tts: 3,
  queued_llm: 4,
  queued_cpu_dsp: 5,
  queued_gpu: 6,
  approved: 7,
  queued: 8,
  // Tier 4: Paused
  held: 1,
  // Tier 5: Terminal (equal rank so created_at DESC decides)
  partial: 1,
  completed: 1,
  published: 1,
  failed: 1,
  cancelled: 1,
  skipped: 1,
};

export function countDubbingSources(batches: DubbingBatchRecord[]): DubbingSourceCounts {
  const counts: DubbingSourceCounts = { all: 0, flasharr: 0, manual: 0 };
  for (const batch of batches) {
    const rawJobs = Array.isArray(batch.jobs) ? batch.jobs : [];
    for (const job of rawJobs) {
      const src = resolveInputSource(job, batch);
      counts.all += 1;
      counts[src] += 1;
    }
  }
  return counts;
}

function rowLabel(row: DubbingQueueRow): string {
  return row.kind === 'batch' ? row.title : row.job.label;
}

function rowStatus(row: DubbingQueueRow): string {
  return row.kind === 'batch' ? row.aggregateStatus : row.job.status;
}

function rowProgress(row: DubbingQueueRow): number {
  const raw = row.kind === 'batch' ? row.aggregateProgress : row.job.progress;
  if (raw == null || !Number.isFinite(raw)) return -1;
  return raw;
}

function rowCredits(row: DubbingQueueRow): number {
  return row.kind === 'batch' ? row.totalCredits : (row.job.actualCredits ?? row.job.credits);
}

function rowCreatedMs(row: DubbingQueueRow): number {
  const iso =
    row.kind === 'batch'
      ? (row.createdAt ?? row.updatedAt)
      : (row.job.createdAt ?? row.job.updatedAt);
  if (!iso) return 0;
  const ms = Date.parse(iso);
  return Number.isNaN(ms) ? 0 : ms;
}

function rowUpdatedMs(row: DubbingQueueRow): number {
  const iso = row.kind === 'batch' ? row.updatedAt : (row.job.updatedAt ?? row.job.createdAt);
  if (!iso) return 0;
  const ms = Date.parse(iso);
  return Number.isNaN(ms) ? 0 : ms;
}

function rowQueueOrder(row: DubbingQueueRow): number {
  return row.queueOrder > 0 ? row.queueOrder : Number.MAX_SAFE_INTEGER;
}

export function sortDubbingQueueRows(
  rows: DubbingQueueRow[],
  sortBy: DubbingSortColumn,
  sortDir: DubbingSortDirection,
): DubbingQueueRow[] {
  const dir = sortDir === 'asc' ? 1 : -1;
  return rows.toSorted((a, b) => {
    if (sortBy === 'queue_order') {
      const diff = rowQueueOrder(a) - rowQueueOrder(b);
      if (diff !== 0) return diff * dir;
      return (rowCreatedMs(a) - rowCreatedMs(b)) * dir;
    }
    if (sortBy === 'label') {
      return NATURAL_COLLATOR.compare(rowLabel(a), rowLabel(b)) * dir;
    }
    if (sortBy === 'status') {
      const tierA = downloaderTier(rowStatus(a));
      const tierB = downloaderTier(rowStatus(b));
      if (tierA !== tierB) return (tierA - tierB) * dir;
      if (tierA === 5) {
        const createdDiff = rowCreatedMs(b) - rowCreatedMs(a);
        if (createdDiff !== 0) return createdDiff * dir;
        return (rowUpdatedMs(b) - rowUpdatedMs(a)) * dir;
      }
      const rankA = DUBBING_STATUS_SORT_RANK[normalizeStatus(rowStatus(a))] ?? 50;
      const rankB = DUBBING_STATUS_SORT_RANK[normalizeStatus(rowStatus(b))] ?? 50;
      if (rankA !== rankB) return (rankA - rankB) * dir;
      const progDiff = rowProgress(b) - rowProgress(a);
      if (progDiff !== 0) return progDiff * dir;
      return (rowCreatedMs(b) - rowCreatedMs(a)) * dir;
    }
    if (sortBy === 'progress') {
      const diff = rowProgress(a) - rowProgress(b);
      if (diff !== 0) return diff * dir;
      return NATURAL_COLLATOR.compare(rowLabel(a), rowLabel(b));
    }
    if (sortBy === 'updated') {
      const diff = rowUpdatedMs(a) - rowUpdatedMs(b);
      if (diff !== 0) return diff * dir;
      return NATURAL_COLLATOR.compare(rowLabel(a), rowLabel(b));
    }
    const diff = rowCredits(a) - rowCredits(b);
    if (diff !== 0) return diff * dir;
    return NATURAL_COLLATOR.compare(rowLabel(a), rowLabel(b));
  });
}

export function formatSourceFileName(path: string | null | undefined): string {
  if (!path || !path.trim()) return '';
  const cleaned = path.trim().replace(/[\\/]+$/, '');
  const parts = cleaned.split(/[\\/]/).filter(Boolean);
  return parts.at(-1) ?? cleaned;
}

export function formatRelativeTime(
  iso: string | null | undefined,
  nowMs = Date.now(),
): string {
  if (!iso || !iso.trim()) return '—';
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return '—';
  const diffSec = Math.floor((nowMs - ts) / 1000);
  if (diffSec < 0) return 'Just now';
  if (diffSec < 45) return 'Just now';
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
  if (diffSec < 86400 * 7) return `${Math.floor(diffSec / 86400)}d ago`;
  const d = new Date(ts);
  return d.toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
}

export interface BatchBreakdownItem {
  label: string;
  tone: BadgeTone;
}

export function formatBatchBreakdown(
  row: Pick<
    Extract<DubbingQueueRow, { kind: 'batch' }>,
    'doneCount' | 'activeCount' | 'waitingCount' | 'pausedCount' | 'awaitingCount' | 'failedCount' | 'cancelledCount'
  >,
): BatchBreakdownItem[] {
  const items: BatchBreakdownItem[] = [];
  if (row.activeCount > 0) items.push({ label: `${row.activeCount} running`, tone: 'primary' });
  if (row.awaitingCount > 0) items.push({ label: `${row.awaitingCount} action`, tone: 'warning' });
  if (row.waitingCount > 0) items.push({ label: `${row.waitingCount} waiting`, tone: 'info' });
  if (row.pausedCount > 0) items.push({ label: `${row.pausedCount} paused`, tone: 'warning' });
  if (row.failedCount > 0) items.push({ label: `${row.failedCount} failed`, tone: 'danger' });
  if (row.doneCount > 0) items.push({ label: `${row.doneCount} done`, tone: 'success' });
  if (row.cancelledCount > 0) items.push({ label: `${row.cancelledCount} cancelled`, tone: 'neutral' });
  return items;
}

export function formatDubbingPaginationSummary(
  page: number,
  pageSize: number,
  totalRows: number,
  totalJobs: number,
): string {
  if (totalRows <= 0) return 'Showing 0 jobs';
  const safeSize = Math.max(1, Math.trunc(pageSize));
  const safePage = Math.max(1, Math.trunc(page));
  const start = Math.min((safePage - 1) * safeSize + 1, totalRows);
  const end = Math.min(safePage * safeSize, totalRows);
  if (totalJobs > totalRows) {
    return `Showing ${start}–${end} of ${totalRows} items (${totalJobs} jobs)`;
  }
  return `Showing ${start}–${end} of ${totalRows} ${totalRows === 1 ? 'job' : 'jobs'}`;
}

export function buildDubbingQueueRows(
  batches: DubbingBatchRecord[],
  filter: DubbingQueueFilter,
  search: string,
  liveByJobId: Record<string, DubbingLiveEvent> = {},
  sourceFilter: DubbingSourceFilter = 'all',
  typeFilter: DubbingTypeFilter = 'all',
): { rows: DubbingQueueRow[]; counts: DubbingQueueCounts } {
  const counts: DubbingQueueCounts = {
    all: 0,
    active: 0,
    waiting: 0,
    paused_action: 0,
    completed: 0,
    failed: 0,
  };
  const needle = search.trim().toLowerCase();
  const rows: DubbingQueueRow[] = [];

  for (const batch of batches) {
    const bId = batchIdOf(batch);
    const rawJobs = Array.isArray(batch.jobs) ? batch.jobs : [];
    const normalizedJobs = rawJobs.map((j) => normalizeJob(batch, j, liveByJobId));

    for (const j of normalizedJobs) {
      if (sourceFilter !== 'all' && j.inputSource !== sourceFilter) continue;
      if (typeFilter !== 'all' && j.jobType !== typeFilter) continue;
      counts.all += 1;
      counts[j.statusGroup] += 1;
    }

    if (normalizedJobs.length === 0) {
      continue;
    }

    if (normalizedJobs.length === 1) {
      const single = normalizedJobs[0];
      if (sourceFilter !== 'all' && single.inputSource !== sourceFilter) continue;
      if (typeFilter !== 'all' && single.jobType !== typeFilter) continue;
      if (filter !== 'all' && single.statusGroup !== filter) continue;
      if (!matchesSearch(batch, single, needle)) continue;
      rows.push({
        kind: 'single',
        key: `job:${single.jobId || bId}`,
        batch,
        job: single,
        queueOrder: normalizeQueueOrder(batch.queue_order ?? single.raw.batch_queue_order ?? single.queueOrder),
      });
      continue;
    }

    const hasPersistedOrder = normalizedJobs.some((j) => j.queueOrder > 0);
    const filteredJobs = normalizedJobs
      .filter((j) => {
        if (sourceFilter !== 'all' && j.inputSource !== sourceFilter) return false;
        if (typeFilter !== 'all' && j.jobType !== typeFilter) return false;
        if (filter !== 'all' && j.statusGroup !== filter) return false;
        return matchesSearch(batch, j, needle);
      })
      .toSorted((a, b) => {
        if (hasPersistedOrder) {
          const oa = a.queueOrder > 0 ? a.queueOrder : Number.MAX_SAFE_INTEGER;
          const ob = b.queueOrder > 0 ? b.queueOrder : Number.MAX_SAFE_INTEGER;
          if (oa !== ob) return oa - ob;
        }
        return compareJobsNaturalEpisode(a, b);
      });
    if (filteredJobs.length === 0) continue;

    const aggregateStatus = aggregateBatchStatus(filteredJobs, batch.status);
    const progressValues = filteredJobs.map((j) =>
      j.progress != null ? j.progress : j.statusGroup === 'completed' ? 1 : 0,
    );
    const aggregateProgress =
      progressValues.length > 0
        ? progressValues.reduce((sum, v) => sum + v, 0) / progressValues.length
        : null;
    const totalCredits = filteredJobs.reduce((sum, j) => sum + (j.actualCredits ?? j.credits), 0);
    const createdAt =
      resolveIsoString(batch.created_at) ??
      resolveLatestTimestamp(filteredJobs.map((j) => j.createdAt));
    const updatedAt = resolveLatestTimestamp([
      ...filteredJobs.map((j) => j.updatedAt ?? j.createdAt),
      resolveIsoString(batch.updated_at),
      resolveIsoString(batch.created_at),
    ]);
    const doneCount = filteredJobs.filter((j) => j.statusGroup === 'completed').length;
    const activeCount = filteredJobs.filter((j) => j.statusGroup === 'active').length;
    const waitingCount = filteredJobs.filter((j) => j.statusGroup === 'waiting').length;
    const pausedCount = filteredJobs.filter((j) => j.status === 'held').length;
    const awaitingCount = filteredJobs.filter((j) => AWAITING_STATUSES.has(j.status)).length;
    const failedCount = filteredJobs.filter((j) => j.status === 'failed').length;
    const cancelledCount = filteredJobs.filter(
      (j) => j.status === 'cancelled' || j.status === 'skipped',
    ).length;
    const approvableCount = normalizedJobs.filter((j) => j.actions.canApprove).length;
    const hasActiveRunning = normalizedJobs.some((j) => j.statusGroup === 'active');
    const canPauseBatch = normalizedJobs.some((j) => j.actions.canPause);
    const canResumeBatch = normalizedJobs.some((j) => j.actions.canResume);
    const canCancel = normalizedJobs.some((j) => j.actions.canCancel);

    rows.push({
      kind: 'batch',
      key: `batch:${bId}`,
      batchId: bId,
      title: String(batch.title ?? batch.scope_ref ?? bId),
      scope: String(batch.scope ?? 'batch'),
      inputSource: resolveInputSource(null, batch),
      jobType: filteredJobs.every((j) => j.jobType === 'sub') ? 'sub' : resolveJobType(null, batch),
      queueOrder: normalizeQueueOrder(batch.queue_order),
      batch,
      jobs: filteredJobs,
      aggregateStatus,
      aggregateProgress,
      indeterminate:
        filteredJobs.every((j) => j.indeterminate) && isIndeterminateJobStatus(aggregateStatus),
      totalCredits,
      createdAt,
      updatedAt,
      doneCount,
      activeCount,
      waitingCount,
      pausedCount,
      awaitingCount,
      failedCount,
      cancelledCount,
      approvableCount,
      canApproveBatch: approvableCount > 0,
      canPauseBatch,
      canResumeBatch,
      canCancel,
      canDelete: !hasActiveRunning,
    });
  }

  return { rows, counts };
}

