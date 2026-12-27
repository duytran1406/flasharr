import { describe, expect, it } from 'vitest';
import { buildQuickRecoveryPayload } from '$lib/api/dubbing';
import {
  STEP_INDEX,
  buildDubbingQueueRows,
  buildFallbackVoiceOptions,
  buildMacroStageProgress,
  buildPhaseChunks,
  buildPipelineStepMetrics,
  buildPipelineSteps,
  buildStageSubtasks,
  classifyJobStatusGroup,
  compareJobsNaturalEpisode,
  computeJobElapsedSeconds,
  countDubbingSources,
  extractTelemetry,
  extractV6TelemetryBadges,
  formatBatchApproveToast,
  formatIntroOutroBadge,
  formatIntroOutroPolicy,
  getJobActionFlags,
  groupActivityLogByStep,
  isApprovalCardStatus,
  isIndeterminateJobStatus,
  isPausedStatus,
  isRecoveryCardStatus,
  mergeJobActivityLog,
  parseCheckpoints,
  parseIntroOutro,
  parseWindowMsPair,
  reconcileBatchesWithJobs,
  resolvePipelineStepIndex,
  resolvePoolBadge,
  resolveRecoveryPrimaryAction,
  resolveSeparationStepBadge,
  statusBadgeTone,
  resolveVoiceLoaderState,
  sortDubbingQueueRows,
} from './dubbingManagementHelpers';

describe('dubbingManagementHelpers', () => {
  it('groups statuses and computes valid per-job actions per V6.3.0 spec', () => {
    expect(classifyJobStatusGroup('demucs')).toBe('active');
    expect(classifyJobStatusGroup('queued_gpu')).toBe('waiting');
    expect(classifyJobStatusGroup('queued_tts')).toBe('waiting');
    expect(classifyJobStatusGroup('held')).toBe('paused_action');
    expect(classifyJobStatusGroup('awaiting_approval')).toBe('paused_action');
    expect(classifyJobStatusGroup('published')).toBe('completed');
    expect(classifyJobStatusGroup('failed')).toBe('failed');
    expect(isPausedStatus('held')).toBe(true);
    expect(isPausedStatus('awaiting_approval')).toBe(false);
    expect(isIndeterminateJobStatus('queued')).toBe(true);
    expect(isIndeterminateJobStatus('queued_gpu')).toBe(true);
    expect(isIndeterminateJobStatus('synthesizing')).toBe(false);

    const activeRun = getJobActionFlags({ status: 'synthesizing' });
    expect(activeRun.canPause).toBe(true);
    expect(activeRun.canResume).toBe(false);
    expect(activeRun.canCancel).toBe(true);
    expect(activeRun.canDelete).toBe(false);
    expect(activeRun.canApprove).toBe(false);

    const queued = getJobActionFlags({ status: 'queued' });
    expect(queued.canPause).toBe(true);
    expect(queued.canDelete).toBe(true);
    expect(queued.canCancel).toBe(true);

    const held = getJobActionFlags({ status: 'held' });
    expect(held.canPause).toBe(false);
    expect(held.canResume).toBe(true);
    expect(held.canApprove).toBe(false);
    expect(held.canReviewCues).toBe(false);
    expect(held.canDelete).toBe(true);

    const awaiting = getJobActionFlags({ status: 'awaiting_approval' });
    expect(awaiting.canApprove).toBe(true);
    expect(awaiting.canReviewCues).toBe(true);
    expect(awaiting.canCancel).toBe(true);

    const failedNoSub = getJobActionFlags({
      status: 'failed',
      error: 'No text subtitles found; retry with enable_asr=true',
    });
    expect(failedNoSub.canRetry).toBe(true);
    expect(failedNoSub.highlightRetryAsr).toBe(true);
    expect(failedNoSub.canDelete).toBe(true);
  });

  it('builds the 9-step pipeline stepper accurately', () => {
    const mid = buildPipelineSteps({ status: 'synthesizing' });
    expect(mid).toHaveLength(9);
    expect(mid[0].state).toBe('done');
    expect(mid[6]).toMatchObject({ id: 'tts', state: 'active' });
    expect(mid[8].state).toBe('pending');

    const failed = buildPipelineSteps({ status: 'failed', stage: 'transcribing' });
    expect(failed[2]).toMatchObject({ id: 'whisper', state: 'error' });

    const done = buildPipelineSteps({ status: 'published' });
    expect(done.every((s) => s.state === 'done')).toBe(true);
  });

  it('flattens single-job batches and groups multi-job batches with filtering and search', () => {
    const batches = [
      {
        id: 'b-single',
        title: 'Solo Movie',
        scope: 'movie',
        input_source: 'manual',
        jobs: [
          {
            id: 'j-solo',
            label: 'Solo Movie',
            status: 'completed',
            credits: 120,
            source_path: '/data/media/movies/Solo.mkv',
          },
        ],
      },
      {
        id: 'b-multi',
        title: 'Bluey S03',
        scope: 'season',
        input_source: 'flasharr',
        jobs: [
          {
            id: 'j-e1',
            label: 'S03E01',
            status: 'queued',
            credits: 50,
            source_path: '/data/media/tv/Bluey/S03E01.mkv',
          },
          {
            id: 'j-e2',
            label: 'S03E02',
            status: 'awaiting_approval',
            credits: 75,
            source_path: '/data/media/tv/Bluey/S03E02.mkv',
          },
        ],
      },
    ];

    const all = buildDubbingQueueRows(batches, 'all', '');
    expect(all.rows).toHaveLength(2);
    expect(all.rows[0].kind).toBe('single');
    expect(all.rows[1].kind).toBe('batch');
    if (all.rows[1].kind === 'batch') {
      expect(all.rows[1].totalCredits).toBe(125);
      expect(all.rows[1].aggregateStatus).toBe('awaiting_approval');
      expect(all.rows[1].canCancel).toBe(true);
    }
    expect(all.counts).toEqual({
      all: 3,
      active: 0,
      waiting: 1,
      paused_action: 1,
      completed: 1,
      failed: 0,
    });

    const filtered = buildDubbingQueueRows(batches, 'paused_action', 's03e02');
    expect(filtered.rows).toHaveLength(1);
    expect(filtered.rows[0].kind).toBe('batch');
    if (filtered.rows[0].kind === 'batch') {
      expect(filtered.rows[0].jobs.map((j) => j.jobId)).toEqual(['j-e2']);
    }
  });

  it('extracts telemetry strip metrics safely', () => {
    const view = extractTelemetry({
      gpu: { name: 'RTX 4090', memory_free_mb: 18000, memory_total_mb: 24576 },
      compute: { device: 'cuda' },
      tts_provider_label: '9Router (Vibi Proxy)',
      tts_configured: true,
      default_model: 'eleven_v3',
      lanes: { gpu_lane: { active_job_id: 'j-gpu' }, io_lane: { active_job_id: null } },
      budget: { credits: 4200 },
      publisher_configured: true,
      jellyfin_reachable: false,
    });
    expect(view.gpuName).toBe('RTX 4090');
    expect(view.gpuUsedMb).toBe(6576);
    expect(view.ttsConfigured).toBe(true);
    expect(view.gpuLaneJobId).toBe('j-gpu');
    expect(view.ioLaneJobId).toBeNull();
    expect(view.monthlyCredits).toBe(4200);
    expect(view.publisherReady).toBe(true);
    expect(view.jellyfinReachable).toBe(false);
  });

  it('reconciles batches with authoritative jobs list and omits empty ghost batches', () => {
    const batches = [
      {
        id: 'b-mixed',
        title: 'Mixed Batch',
        scope: 'season',
        jobs: [
          { id: 'j-alive', status: 'queued', label: 'Alive' },
          { id: 'j-deleted-miniui', status: 'failed', label: 'Deleted in miniUI' },
        ],
      },
      {
        id: 'b-empty-ghost',
        title: 'Ghost Batch',
        status: 'failed',
        jobs: [],
      },
    ];
    const liveJobs = [
      { id: 'j-alive', batch_id: 'b-mixed', status: 'synthesizing', progress: 0.4, label: 'Alive' },
      { id: 'j-miniui-only', status: 'completed', label: 'Standalone MiniUI', input_source: 'manual' },
    ];

    const reconciled = reconcileBatchesWithJobs(batches, liveJobs);
    expect(reconciled).toHaveLength(2);
    expect(reconciled[0].id).toBe('b-mixed');
    expect(reconciled[0].jobs?.map((j) => j.id)).toEqual(['j-alive']);
    expect(reconciled[0].jobs?.[0].status).toBe('synthesizing');
    expect(reconciled[1].jobs?.map((j) => j.id)).toEqual(['j-miniui-only']);
    expect(reconciled[1].input_source).toBe('manual');

    // Empty batches never create synthetic ghost rows.
    const rowsView = buildDubbingQueueRows([{ id: 'b-ghost', title: 'Ghost', jobs: [] }], 'all', '');
    expect(rowsView.rows).toHaveLength(0);
    expect(rowsView.counts.all).toBe(0);
  });

  it('preserves full batch jobs when liveJobs is truncated (pruneMissing: false)', () => {
    const batchJobs = Array.from({ length: 20 }, (_, i) => ({
      id: `j-${i + 1}`,
      batch_id: 'batch_06fe4e7182cf',
      status: 'queued',
      label: `S05E${String(i + 1).padStart(2, '0')}`,
    }));
    const batches = [
      {
        id: 'batch_06fe4e7182cf',
        title: 'Spidey S05',
        scope: 'season',
        jobs: batchJobs,
      },
      {
        id: 'b-empty-ghost',
        title: 'Ghost Batch',
        status: 'failed',
        jobs: [],
      },
    ];
    const truncatedLiveJobs = [
      { id: 'j-1', batch_id: 'batch_06fe4e7182cf', status: 'diarizing', progress: 0.25 },
      { id: 'j-2', batch_id: 'batch_06fe4e7182cf', status: 'diarizing', progress: 0.1 },
    ];

    const reconciled = reconcileBatchesWithJobs(batches, truncatedLiveJobs, {
      pruneMissing: false,
    });
    expect(reconciled).toHaveLength(1);
    expect(reconciled[0].id).toBe('batch_06fe4e7182cf');
    expect(reconciled[0].jobs).toHaveLength(20);
    expect(reconciled[0].jobs?.find((j) => j.id === 'j-1')?.status).toBe('diarizing');
    expect(reconciled[0].jobs?.find((j) => j.id === 'j-2')?.status).toBe('diarizing');
    expect(reconciled[0].jobs?.find((j) => j.id === 'j-20')?.status).toBe('queued');
  });

  it('supports Dubarr V4.3.0 needs_auto_recheck approval, hybrid_auto_fallback, batch approve count, and legacy jobs', () => {
    const recheckFlags = getJobActionFlags({
      status: 'needs_auto_recheck',
      unknown_count: 12,
      review_item_count: 4,
    });
    expect(recheckFlags.canApprove).toBe(true);
    expect(recheckFlags.hasReviewExceptions).toBe(true);
    expect(recheckFlags.reviewExceptionCount).toBe(4);

    const noExcFlags = getJobActionFlags({
      status: 'awaiting_approval',
      unknown_count: 0,
      review_item_count: 0,
    });
    expect(noExcFlags.canApprove).toBe(true);
    expect(noExcFlags.hasReviewExceptions).toBe(false);
    expect(noExcFlags.reviewExceptionCount).toBe(0);

    const fallbackUnknownFlags = getJobActionFlags({
      status: 'needs_auto_recheck',
      unknown_count: 7,
    });
    expect(fallbackUnknownFlags.hasReviewExceptions).toBe(true);
    expect(fallbackUnknownFlags.reviewExceptionCount).toBe(7);

    const view = buildDubbingQueueRows(
      [
        {
          id: 'b-v43',
          title: 'Season 1',
          scope: 'season',
          jobs: [
            {
              id: 'j-v43-1',
              label: 'S01E01',
              status: 'needs_auto_recheck',
              unknown_count: 12,
              dub_cue_count: 360,
              unknown_pct: 3.3,
              review_item_count: 2,
              recheck_reasons: ['UNKNOWN rate above threshold'],
              recheck_hard_blockers: [],
              hybrid_auto_fallback: {
                applied: true,
                strategy: 'recommended_voice',
                unknown_count: 12,
                dub_cue_count: 360,
                unknown_pct: 3.3,
                threshold_pct: 15,
                voice_id: 'v-rec',
                voice_name: 'Minh Tuan',
                badge: 'Auto-fallback applied for 12 UNKNOWN cues (3.3%)',
              },
              recommended_fallback_voice: {
                voice_id: 'v-rec',
                voice_name: 'Minh Tuan',
                provider: 'vibi',
                source: 'prosody',
              },
            },
            {
              id: 'j-legacy',
              label: 'S01E02',
              status: 'completed',
            },
          ],
        },
      ],
      'all',
      '',
    );

    expect(view.rows).toHaveLength(1);
    const batchRow = view.rows[0];
    expect(batchRow.kind).toBe('batch');
    if (batchRow.kind === 'batch') {
      expect(batchRow.canApproveBatch).toBe(true);
      expect(batchRow.approvableCount).toBe(1);
      expect(batchRow.jobs[0].hybridAutoFallback?.applied).toBe(true);
      expect(batchRow.jobs[0].hybridAutoFallback?.badge).toBe(
        'Auto-fallback applied for 12 UNKNOWN cues (3.3%)',
      );
      expect(batchRow.jobs[0].recommendedFallbackVoice?.voice_name).toBe('Minh Tuan');
      expect(batchRow.jobs[0].recheckReasons).toEqual(['UNKNOWN rate above threshold']);
      expect(batchRow.jobs[1].hybridAutoFallback).toBeNull();
      expect(batchRow.jobs[1].recommendedFallbackVoice).toBeNull();
      expect(batchRow.jobs[1].recheckReasons).toEqual([]);
    }
  });

  it('merges fallback voice options with recommended first and formats batch approve toast', () => {
    const options = buildFallbackVoiceOptions(
      {
        id: 'j1',
        recommended_fallback_voice: {
          voice_id: 'v-primary',
          voice_name: 'Minh Tuan',
          provider: 'vibi',
          source: 'prosody',
        },
        recommended_fallback_candidates: [
          { voice_id: 'v-alt', name: 'Lan Anh', gender: 'female', recommended: false },
          { voice_id: 'v-primary', name: 'Minh Tuan', gender: 'male', recommended: true },
        ],
      },
      [
        { voice_id: 'v-alt', name: 'Lan Anh', labels: { gender: 'female' } },
        { voice_id: 'v-extra', name: 'Quoc Bao', labels: { gender: 'male' } },
      ],
    );
    expect(options.map((o) => o.voiceId)).toEqual(['v-primary', 'v-alt', 'v-extra']);
    expect(options[0].recommended).toBe(true);
    expect(options[0].gender).toBe('male');

    expect(
      formatBatchApproveToast(
        {
          approved_job_ids: ['j1', 'j2'],
          skipped_jobs: [{ job_id: 'j3', status: 'completed', detail: 'already done' }],
        },
        'Recommended Fallback',
      ),
    ).toBe('Approved 2 jobs (Recommended Fallback). 1 skipped.');

    expect(formatBatchApproveToast({ approved_job_ids: ['j1'], skipped_jobs: [] })).toBe(
      'Approved 1 job (Recommended Fallback).',
    );
  });

  it('parses intro_outro enrichment, formats badges, and validates window ms pairs', () => {
    expect(parseIntroOutro(null)).toBeNull();
    expect(formatIntroOutroBadge(null)).toBeNull();
    expect(
      formatIntroOutroBadge({
        policy: 'dub_all',
        skipped_cues: 0,
        intro_window: null,
        outro_window: null,
        sources: [],
      }),
    ).toBeNull();

    const parsed = parseIntroOutro({
      policy: 'skip_intro_outro',
      skipped_cues: 14,
      intro_window: {
        kind: 'intro',
        start_ms: 0,
        end_ms: 85000,
        source: 'theintrodb',
        confidence: 0.96,
      },
      outro_window: null,
      sources: ['theintrodb', 'introdb'],
    });
    expect(parsed?.skipped_cues).toBe(14);
    expect(formatIntroOutroPolicy('skip_outro_only')).toBe('Skip Outro Only');
    expect(formatIntroOutroBadge(parsed)).toBe('Skip Intro & Outro · 14 skipped (theintrodb, introdb)');

    expect(parseWindowMsPair('', '', 'Intro window')).toEqual({ value: null, error: null });
    expect(parseWindowMsPair('0', '85000', 'Intro window')).toEqual({
      value: [0, 85000],
      error: null,
    });
    expect(parseWindowMsPair('90000', '85000', 'Intro window').error).toContain('0 <= start_ms < end_ms');
    expect(parseWindowMsPair('0', '', 'Intro window').error).toContain('both start and end');
    expect(parseWindowMsPair('-1', '100', 'Intro window').error).toContain('0 <= start_ms < end_ms');
  });

  it('counts and filters by input source and sorts queue rows deterministically', () => {
    const batches = [
      {
        id: 'b-manual',
        title: 'Episode 10',
        scope: 'episode',
        input_source: 'manual',
        jobs: [{ id: 'j1', label: 'Episode 10', status: 'completed', progress: 1, credits: 300 }],
      },
      {
        id: 'b-flasharr',
        title: 'Episode 2',
        scope: 'episode',
        input_source: 'flasharr',
        jobs: [{ id: 'j2', label: 'Episode 2', status: 'failed', progress: 0.2, credits: 50 }],
      },
      {
        id: 'b-flasharr-2',
        title: 'Episode 5',
        scope: 'episode',
        input_source: 'flasharr',
        jobs: [
          {
            id: 'j3',
            label: 'Episode 5',
            status: 'synthesizing',
            progress: 0.6,
            credits: 150,
          },
        ],
      },
    ];

    expect(countDubbingSources(batches)).toEqual({ all: 3, flasharr: 2, manual: 1 });

    const manualOnly = buildDubbingQueueRows(batches, 'all', '', {}, 'manual');
    expect(manualOnly.rows).toHaveLength(1);
    expect(manualOnly.counts.all).toBe(1);

    const all = buildDubbingQueueRows(batches, 'all', '');
    expect(sortDubbingQueueRows(all.rows, 'label', 'asc').map((r) => r.key)).toEqual([
      'job:j2',
      'job:j3',
      'job:j1',
    ]);
    expect(sortDubbingQueueRows(all.rows, 'status', 'asc').map((r) => r.key)).toEqual([
      'job:j3',
      'job:j1',
      'job:j2',
    ]);
    expect(sortDubbingQueueRows(all.rows, 'progress', 'desc').map((r) => r.key)).toEqual([
      'job:j1',
      'job:j3',
      'job:j2',
    ]);
    expect(sortDubbingQueueRows(all.rows, 'credits', 'desc').map((r) => r.key)).toEqual([
      'job:j1',
      'job:j3',
      'job:j2',
    ]);
  });

  it('merges historical stage_log with live WS events, deduplicates, and maps tones', () => {
    const lines = mergeJobActivityLog({
      stageLog: [
        {
          stage: 'preparing',
          progress: 0.05,
          message: 'Probing media and metadata',
          ts: '2026-12-25T09:03:30.000Z',
        },
        {
          stage: 'demucs',
          progress: 0.33,
          message: 'Stage 1 (RoFormer): vocal split 45s/300s',
          ts: '2026-12-25T09:04:18.000Z',
        },
      ],
      liveLog: [
        {
          stage: 'demucs',
          progress: 0.33,
          message: 'Stage 1 (RoFormer): vocal split 45s/300s',
          ts: '2026-12-25T09:04:18.500Z',
        },
        {
          stage: 'awaiting_approval',
          progress: 0.65,
          message: 'Casting ready for review',
          ts: '2026-12-25T09:05:00.000Z',
        },
      ],
      currentStage: 'awaiting_approval',
      currentMessage: 'Casting ready for review',
      currentProgress: 65,
      currentError: 'Sample error',
    });

    expect(lines).toHaveLength(4);
    expect(lines[0].stage).toBe('preparing');
    expect(lines[0].tone).toBe('neutral');
    expect(lines[0].progressPct).toBe(5);
    expect(lines[1].stage).toBe('demucs');
    expect(lines[1].tone).toBe('info');
    expect(lines[1].progressPct).toBe(33);
    expect(lines[2].stage).toBe('awaiting_approval');
    expect(lines[2].tone).toBe('warning');
    expect(lines[2].progressPct).toBe(65);
    expect(lines[3].stage).toBe('failed');
    expect(lines[3].tone).toBe('danger');
    expect(lines[3].message).toBe('Sample error');

    // IDs must stay stable when new entries are prepended in stageLog (prevents DOM remount flash).
    const linesAfterPrepend = mergeJobActivityLog({
      stageLog: [
        { stage: 'queued', progress: 0, message: 'Queued', ts: '2026-12-25T09:03:00.000Z' },
        {
          stage: 'preparing',
          progress: 0.05,
          message: 'Probing media and metadata',
          ts: '2026-12-25T09:03:30.000Z',
        },
      ],
      liveLog: [
        {
          stage: 'awaiting_approval',
          progress: 0.65,
          message: 'Casting ready for review',
          ts: '2026-12-25T09:05:00.000Z',
        },
      ],
    });
    expect(linesAfterPrepend.find((l) => l.message === 'Casting ready for review')?.id).toBe(
      lines[2].id,
    );
  });

  it('maps qc_retake to TTS Synth, prioritizes failed_at_step, falls back to stage_log, and maps checkpoints', () => {
    // qc_retake belongs to TTS Synth (index 6), NOT Mix & Publish (index 7)
    expect(STEP_INDEX.qc_retake).toBe(STEP_INDEX.synthesizing);
    expect(STEP_INDEX.qc_retake).toBe(6);
    expect(STEP_INDEX.mixing).toBe(7);

    // Failed job prioritizes failed_at_step over resetting to 0
    const failedSteps = buildPipelineSteps({
      status: 'failed',
      failed_at_step: 'translating',
      checkpoints: ['stems', 'asr', 'diarize'],
      stage_log: [{ stage: 'demucs', message: 'stems done' }],
    });
    expect(failedSteps[1].cached).toBe(true); // stems
    expect(failedSteps[2].cached).toBe(true); // asr
    expect(failedSteps[3].cached).toBe(true); // diarize
    expect(failedSteps[4]).toMatchObject({
      id: 'translate',
      state: 'error',
      canInlineResume: true,
      resumeStep: 'translating',
    });

    // Missing failed_at_step falls back to last valid stage in stage_log (never 0)
    expect(
      resolvePipelineStepIndex({
        status: 'failed',
        failed_at_step: null,
        stage_log: [
          { stage: 'demucs', message: 'done' },
          { stage: 'qc_retake', message: 'retaking cue 12' },
          { stage: 'unknown_noise', message: 'ignored' },
        ],
      }),
    ).toBe(6);

    // needs_publish_recheck highlights Mix & QC with inline resume at publishing ($0)
    const pubSteps = buildPipelineSteps({
      status: 'needs_publish_recheck',
      checkpoints: ['stems', 'asr', 'diarize', 'translate', 'tts_partial', 'mixed_audio'],
    });
    expect(pubSteps[7]).toMatchObject({
      id: 'mix_qc',
      state: 'waiting',
      cached: true,
      canInlineResume: true,
      resumeStep: 'publishing',
    });
    expect(pubSteps[8].cached).toBe(false);

    const doneSteps = buildPipelineSteps({ status: 'published' });
    expect(doneSteps[8].cached).toBe(true);
    expect(parseCheckpoints(['stems', 'STEMS', '  asr ', ''])).toEqual(['stems', 'asr']);
  });

  it('computes macro progress, voice loader mode, recovery actions, elapsed time, and grouped accordion logs', () => {
    const steps = buildPipelineSteps({
      status: 'needs_tts_reconciliation',
      checkpoints: ['stems', 'asr', 'diarize', 'translate', 'tts_partial'],
    });
    const macro = buildMacroStageProgress(
      { status: 'needs_tts_reconciliation', failed_at_step: 'synthesizing' },
      steps,
      62,
    );
    expect(macro.macroStages).toHaveLength(5);
    expect(macro.activeMacroIndex).toBe(3);
    expect(macro.progressPct).toBe(62);
    expect(macro.isMoving).toBe(false);
    expect(macro.failedStepLabel).toBe('TTS Synth');

    expect(resolveVoiceLoaderState('demucs')).toBe('listen');
    expect(resolveVoiceLoaderState('qc_retake')).toBe('listen');
    expect(resolveVoiceLoaderState('mixing')).toBe('listen');
    expect(resolveVoiceLoaderState('translating')).toBe('think');
    expect(resolveVoiceLoaderState('publishing')).toBe('think');
    expect(resolveVoiceLoaderState('awaiting_approval')).toBe('idle');
    expect(resolveVoiceLoaderState('failed')).toBe('idle');
    expect(resolveVoiceLoaderState('published')).toBe('idle');

    expect(isApprovalCardStatus('awaiting_approval')).toBe(true);
    expect(isApprovalCardStatus('needs_auto_recheck')).toBe(true);
    expect(isApprovalCardStatus('failed')).toBe(false);

    expect(isRecoveryCardStatus('failed')).toBe(true);
    expect(isRecoveryCardStatus('needs_media_recheck')).toBe(true);
    expect(isRecoveryCardStatus('needs_tts_reconciliation')).toBe(true);
    expect(isRecoveryCardStatus('needs_publish_recheck')).toBe(true);
    expect(isRecoveryCardStatus('needs_gpu')).toBe(true);
    expect(isRecoveryCardStatus('awaiting_approval')).toBe(false);

    expect(resolveRecoveryPrimaryAction({ status: 'needs_media_recheck' })).toMatchObject({
      kind: 'retry_asr',
      label: 'Retry with Whisper ASR',
    });
    expect(resolveRecoveryPrimaryAction({ status: 'needs_tts_reconciliation' })).toMatchObject({
      kind: 'reconcile_tts',
      label: 'Reconcile TTS & Resume',
    });
    expect(resolveRecoveryPrimaryAction({ status: 'needs_publish_recheck' })).toMatchObject({
      kind: 'retry_publish',
      label: 'Retry Publish ($0)',
    });
    expect(
      resolveRecoveryPrimaryAction({ status: 'failed', resumable_from_step: 'synthesizing' }),
    ).toMatchObject({
      kind: 'resume_step',
      fromStep: 'synthesizing',
      label: 'Resume from synthesizing',
    });

    expect(
      computeJobElapsedSeconds(
        {
          status: 'synthesizing',
          started_at: '2026-12-25T10:00:00.000Z',
        },
        Date.parse('2026-12-25T10:02:05.000Z'),
      ),
    ).toBe(125);

    const logLines = mergeJobActivityLog({
      stageLog: [
        { stage: 'demucs', progress: 0.2, message: 'Splitting stems', ts: '2026-12-25T10:00:00.000Z' },
        { stage: 'demucs', progress: 0.3, message: 'Stems saved', ts: '2026-12-25T10:00:12.000Z' },
      ],
    });
    const grouped = groupActivityLogByStep(logLines, steps);
    const demucsGroup = grouped.find((g) => g.step.id === 'demucs');
    expect(demucsGroup?.eventCount).toBe(2);
    expect(demucsGroup?.summary).toBe('cached · 2 events · 12s');
    expect(demucsGroup?.shortSummary).toBe('2 ev · 12s');
    expect(demucsGroup?.lines[0].deltaLabel).toBe('');
    expect(demucsGroup?.lines[1].deltaLabel).toBe('+12s');
  });

  it('resolves v6.2.0 separation badges, step metrics, subtasks, needs_gpu, telemetry, and recovery payloads', () => {
    expect(STEP_INDEX.needs_gpu).toBe(6);
    expect(STEP_INDEX.qc_retake).toBe(6);

    expect(
      resolveSeparationStepBadge({ options: { separation_mode: '3stem_roformer_bandit' } }),
    ).toBe('3-stem');
    expect(
      resolveSeparationStepBadge({ options: { separation_mode: '2stem_htdemucs' } }),
    ).toBe('2-stem');
    expect(
      resolveSeparationStepBadge({
        options: { separation_mode: '3stem_roformer_bandit', mix_mode: 'ducking' },
      }),
    ).toBe('duck');
    expect(resolveSeparationStepBadge({})).toBe('3-stem');

    const richJob = {
      status: 'published',
      progress: 1,
      cue_count: 48,
      speaker_count: 4,
      unknown_count: 2,
      actual_credits: 1200,
      options: {
        separation_mode: '3stem_roformer_bandit',
        asr_backend_policy: 'whisper_only',
        whisper_model: 'large-v3',
        model: 'eleven_v4',
      },
      stage_summary: {
        source_audio_stream_index: 1,
        vocal_policy: { keep_original_singing: 2, keep_original_sfx: 1 },
        timing_report: { end_deviation_ms: { p50: 18 } },
        v6_telemetry: {
          roformer: { mode_used: '3stem_roformer_bandit' },
          asr_backend: { policy: 'whisper_only', model_size: 'large-v3' },
          mms_fa: { active: true },
          self_healing_qc: { retaken: 2, max_retakes: 12 },
        },
      },
    };
    const metrics = buildPipelineStepMetrics(richJob, 8);
    expect(metrics).toEqual([
      '0:1',
      '3-stem',
      '48 cues',
      '4 spk',
      '3 orig',
      'ok',
      '1,200 cr',
      'p50 18ms',
      'ready',
    ]);

    const awaitingMetrics = buildPipelineStepMetrics(
      { ...richJob, status: 'awaiting_approval', progress: 0.6 },
      5,
    );
    expect(awaitingMetrics[5]).toBe('2 unk');

    const sepSubs = buildStageSubtasks(1, richJob, 'done');
    expect(sepSubs[0].val).toBe('3-Stem RoFormer + BandIt');
    expect(sepSubs[1].val).toBe('Speech · Music · SFX');
    const asrSubs = buildStageSubtasks(2, richJob, 'done');
    expect(asrSubs[1].val).toBe('whisper_only · large-v3');
    const ttsSubs = buildStageSubtasks(6, richJob, 'done');
    expect(ttsSubs[0].val).toBe('eleven_v4');
    const pubSubs = buildStageSubtasks(8, richJob, 'done');
    expect(pubSubs[2].val).toBe('published');

    const badges = extractV6TelemetryBadges(richJob.stage_summary);
    expect(badges).toContain('RoFormer: 3stem_roformer_bandit');
    expect(badges).toContain('ASR: whisper_only/large-v3');
    expect(badges).toContain('MMS_FA: ON');
    expect(badges).toContain('QC retakes: 2/12');

    expect(buildQuickRecoveryPayload('retry_asr')).toEqual({
      endpoint: 'retry',
      body: { from_step: 'transcribing', enable_asr: true },
    });
    expect(buildQuickRecoveryPayload('reconcile_tts')).toEqual({
      endpoint: 'reconcile-tts',
      body: { resume: true, clear_provider_hold: true },
    });
    expect(buildQuickRecoveryPayload('retry_publish')).toEqual({
      endpoint: 'retry',
      body: { from_step: 'publishing' },
    });
  });

  it('produces deterministic timestamps in mergeJobActivityLog without relying on Date.now()', () => {
    const first = mergeJobActivityLog({
      stageLog: [],
      currentStage: 'demucs',
      currentMessage: 'Separating stems',
      currentTs: '2026-12-25T10:15:30.000Z',
    });
    const second = mergeJobActivityLog({
      stageLog: [],
      currentStage: 'demucs',
      currentMessage: 'Separating stems',
      currentTs: '2026-12-25T10:15:30.000Z',
    });
    expect(first).toEqual(second);
    expect(first[0].ts).toBe('2026-12-25T10:15:30.000Z');

    const noTs = mergeJobActivityLog({
      stageLog: [],
      currentStage: 'demucs',
      currentMessage: 'Separating stems',
    });
    expect(noTs[0].ts).toBeNull();
    expect(noTs[0].timeLabel).toBe('--:--:--');
  });

  it('resolves V6.3.0 pool badges, 7-phase chunks, natural episode order, downloader sort order, and 5-pool telemetry', () => {
    expect(resolvePoolBadge('demucs')?.label).toBe('GPU_VRAM');
    expect(resolvePoolBadge('mixing')?.label).toBe('CPU_DSP·2u');
    expect(resolvePoolBadge('queued_gpu')).toMatchObject({ label: 'Wait·GPU_VRAM', waiting: true });
    expect(resolvePoolBadge('queued_mix')).toMatchObject({ label: 'Wait·CPU_DSP·2u', waiting: true });
    expect(resolvePoolBadge('held')).toMatchObject({ label: 'PAUSED', waiting: true, tone: 'warning' });

    const chunks = buildPhaseChunks({ status: 'queued_tts' });
    expect(chunks.map((c) => c.code)).toEqual(['Probe', 'Sep', 'ASR', 'Diar', 'LLM', 'TTS', 'Mix', 'Pub']);
    expect(chunks.map((c) => c.state)).toEqual([
      'done',
      'done',
      'done',
      'done',
      'done',
      'waiting',
      'pending',
      'pending',
    ]);

    const heldChunks = buildPhaseChunks({ status: 'held', checkpoints: ['stems', 'asr'] });
    expect(heldChunks[3].state).toBe('paused');

    const sortedBatch = buildDubbingQueueRows(
      [
        {
          id: 'b-nat',
          title: 'Show S03',
          scope: 'season',
          jobs: [
            { id: 'j-10', label: 'S03E10', season_number: 3, episode_number: 10, status: 'queued_gpu' },
            { id: 'j-2', label: 'S03E02', season_number: 3, episode_number: 2, status: 'queued_gpu' },
            { id: 'j-1', label: 'S03E01', season_number: 3, episode_number: 1, status: 'queued_gpu' },
          ],
        },
      ],
      'all',
      '',
    ).rows[0];
    expect(sortedBatch.kind).toBe('batch');
    if (sortedBatch.kind === 'batch') {
      expect(sortedBatch.jobs.map((j) => j.label)).toEqual(['S03E01', 'S03E02', 'S03E10']);
      expect(compareJobsNaturalEpisode(sortedBatch.jobs[0], sortedBatch.jobs[1])).toBeLessThan(0);
    }

    // Downloader default sort: Active -> Action Needed -> Waiting -> Paused -> Terminal (created_at DESC)
    const orderRows = buildDubbingQueueRows(
      [
        { id: 'b-old-fail', title: 'Old Fail', created_at: '2026-12-01T00:00:00Z', jobs: [{ id: 'j-old-fail', status: 'failed' }] },
        { id: 'b-new-done', title: 'New Done', created_at: '2026-12-25T10:00:00Z', jobs: [{ id: 'j-new-done', status: 'published' }] },
        { id: 'b-held', title: 'Paused Job', created_at: '2026-12-20T00:00:00Z', jobs: [{ id: 'j-held', status: 'held' }] },
        { id: 'b-wait', title: 'Waiting GPU', created_at: '2026-12-20T00:00:00Z', jobs: [{ id: 'j-wait', status: 'queued_gpu' }] },
        { id: 'b-act', title: 'Needs Approval', created_at: '2026-12-20T00:00:00Z', jobs: [{ id: 'j-act', status: 'awaiting_approval' }] },
        { id: 'b-run', title: 'Running Mix', created_at: '2026-12-20T00:00:00Z', jobs: [{ id: 'j-run', status: 'mixing' }] },
      ],
      'all',
      '',
    ).rows;
    expect(sortDubbingQueueRows(orderRows, 'status', 'asc').map((r) => r.key)).toEqual([
      'job:j-run',
      'job:j-act',
      'job:j-wait',
      'job:j-held',
      'job:j-new-done',
      'job:j-old-fail',
    ]);

    const tel = extractTelemetry({
      lanes: {
        pools: {
          probe_nfs: { name: 'probe_nfs', base_max_units: 2, dynamic_max_units: 2, reserved_units: 1, vip_waiters: 0, active_count: 1 },
          cpu_dsp: { name: 'cpu_dsp', base_max_units: 3, dynamic_max_units: 2, reserved_units: 2, vip_waiters: 1, active_count: 1 },
        },
        resource_governor: {
          zone: 'ORANGE',
          signals: {
            active_nonreclaimable_mb: 7200,
            file_cache_mb: 2400,
            cpu_some_avg10: 21.5,
            vram_free_mb: 8200,
            ssd_free_gb: 60.2,
          },
        },
        wip_ledger: {
          wip_jobs: 5,
          active_mix_jobs: 1,
          queued_by_status: { queued_gpu: 2, queued_tts: 1 },
        },
      },
    });
    expect(tel.pools.find((p) => p.name === 'cpu_dsp')?.throttled).toBe(true);
    expect(tel.pools.find((p) => p.name === 'probe_nfs')?.throttled).toBe(false);
    expect(tel.governor?.zone).toBe('ORANGE');
    expect(tel.governor?.activeNonreclaimableMb).toBe(7200);
    expect(tel.wipLedger?.wipJobs).toBe(5);
    expect(tel.wipLedger?.totalQueued).toBe(3);
  });

  it('groups skipped with completed (matching Dubarr MiniUI) while keeping neutral badge tone', () => {
    expect(classifyJobStatusGroup('skipped')).toBe('completed');
    expect(classifyJobStatusGroup('completed')).toBe('completed');
    expect(classifyJobStatusGroup('published')).toBe('completed');
    expect(classifyJobStatusGroup('partial')).toBe('completed');
    expect(classifyJobStatusGroup('failed')).toBe('failed');
    expect(classifyJobStatusGroup('cancelled')).toBe('failed');
    expect(statusBadgeTone('skipped')).toBe('neutral');
    expect(statusBadgeTone('failed')).toBe('danger');
  });
});
