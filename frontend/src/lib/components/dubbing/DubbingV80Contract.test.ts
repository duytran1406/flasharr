import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import * as dubbingApi from '$lib/api/dubbing';
import { DubbingStore } from '$lib/stores/dubbing.svelte';
import DubbingDegradationsPills from './DubbingDegradationsPills.svelte';
import {
  buildDubbingQueueRows,
  parseDegradations,
  sortDubbingQueueRows,
} from './dubbingManagementHelpers';
import { buildLaunchPayload } from './dubbingWizardHelpers';

function baseWizardInput() {
  return {
    context: {
      scope: 'movie' as const,
      scope_ref: 'movie:1',
      title: 'Test Movie',
      items: [{ library_file_id: 1, canonical_path: '/data/media/movies/Test.mkv', label: 'Test Movie', media_type: 'movie' as const }],
    } as never,
    selectedPaths: new Set(['/data/media/movies/Test.mkv']),
    clientRequestId: 'req-v80',
    isSingleItem: true,
    sourceAudioTrackId: null,
    subtitleWaterfall: {
      prefer_sidecar_embedded: true,
      enable_flasharr_search: true,
      enable_asr_fallback: true,
    },
    introPolicy: 'dub_all' as const,
    enableSegmentDbLookup: false,
    voiceMode: 'multi_voice' as const,
    accent: 'auto',
    defaultVoiceId: null,
    origVocalDuckDb: -12,
    preCastAssignments: {},
    unknownFallbackStrategy: 'recommended_voice' as const,
    publishMode: 'auto' as const,
    exportViSrt: true,
    setViDefaultTrack: false,
    autoRefreshJellyfin: true,
    forceOverwrite: false,
    onItemError: 'skip_and_retry_end' as const,
    launchMode: 'auto' as const,
    engineDelta: {},
    defaults: {
      accent: 'auto',
      enableEmotionDirector: true,
      unknownFallbackStrategy: 'recommended_voice',
      engine: {
        model: 'eleven_v4',
        mix_mode: 'broadcast_v5',
        separation_mode: '3stem_roformer_bandit',
        asr_backend_policy: 'whisper_only',
        enable_seed_vc: false,
        enable_sensevoice_ser: false,
        enable_broadcast_mix: true,
        enable_flashsr_48k: false,
        enable_acoustic_transfer: false,
        enable_self_healing_qc: true,
        max_qc_retakes_per_job: 2,
        style_genre: 'auto',
        honorific_hint: '',
        export_stage_compare_mkv: false,
      },
    } as never,
  };
}

describe('Dubarr v8.0.0 contract integration', () => {
  it('sorts batches and child jobs by persisted queue_order', () => {
    const batches = [
      {
        id: 'b2',
        title: 'Batch 2',
        queue_order: 20,
        jobs: [
          { id: 'j2-b', label: 'Ep 2', status: 'queued', queue_order: 20 },
          { id: 'j2-a', label: 'Ep 1', status: 'queued', queue_order: 10 },
        ],
      },
      {
        id: 'b1',
        title: 'Batch 1',
        queue_order: 10,
        jobs: [
          { id: 'j1-a', label: 'Ep 1', status: 'queued', queue_order: 30 },
          { id: 'j1-b', label: 'Ep 2', status: 'queued', queue_order: 10 },
        ],
      },
      {
        id: 'b3',
        title: 'Batch 3 Unordered',
        queue_order: 0,
        jobs: [{ id: 'j3', label: 'Single', status: 'queued' }],
      },
    ];

    const { rows } = buildDubbingQueueRows(batches, 'all', '');
    expect(sortDubbingQueueRows(rows, 'queue_order', 'asc').map((r) => r.key)).toEqual([
      'batch:b1',
      'batch:b2',
      'job:j3',
    ]);

    const b1Row = rows.find((r) => r.key === 'batch:b1');
    expect(b1Row?.kind).toBe('batch');
    if (b1Row?.kind === 'batch') {
      expect(b1Row.jobs.map((j) => j.jobId)).toEqual(['j1-b', 'j1-a']);
    }
  });

  it('optimistically reorders batches and child jobs and rolls back on failure', async () => {
    const store = new DubbingStore();
    store.batches = [
      {
        id: 'a',
        title: 'Batch A',
        queue_order: 10,
        jobs: [
          { id: 'j1', label: 'Ep 1', status: 'queued', queue_order: 10 },
          { id: 'j2', label: 'Ep 2', status: 'queued', queue_order: 20 },
        ],
      },
      {
        id: 'b',
        title: 'Batch B',
        queue_order: 20,
        jobs: [{ id: 'j3', label: 'Ep 1', status: 'queued', queue_order: 10 }],
      },
    ];

    const batchSpy = vi
      .spyOn(dubbingApi, 'reorderDubbingBatches')
      .mockResolvedValueOnce({ ok: true, order: ['b', 'a'] })
      .mockRejectedValueOnce(new Error('upstream unavailable'));
    const jobSpy = vi
      .spyOn(dubbingApi, 'reorderDubbingBatchJobs')
      .mockResolvedValueOnce({ ok: true, batch_id: 'a', order: ['j2', 'j1'] })
      .mockRejectedValueOnce(new Error('upstream unavailable'));

    const okBatch = await store.reorderBatches(['b', 'a']);
    expect(okBatch).toBe(true);
    expect(batchSpy).toHaveBeenCalledWith(['b', 'a']);
    expect(store.batches.map((b) => b.id)).toEqual(['b', 'a']);
    expect(store.batches.map((b) => b.queue_order)).toEqual([10, 20]);

    // Failure rollback on batch reorder
    const failBatch = await store.reorderBatches(['a', 'b']);
    expect(failBatch).toBe(false);
    expect(store.batches.map((b) => b.id)).toEqual(['b', 'a']);
    expect(store.batches.map((b) => b.queue_order)).toEqual([10, 20]);

    // Success on child job reorder
    const okJob = await store.reorderBatchJobs('a', ['j2', 'j1']);
    expect(okJob).toBe(true);
    expect(jobSpy).toHaveBeenCalledWith('a', ['j2', 'j1']);
    const batchA = store.batches.find((b) => b.id === 'a');
    expect(batchA?.jobs?.map((j) => j.id)).toEqual(['j2', 'j1']);

    // Failure rollback on child job reorder
    const failJob = await store.reorderBatchJobs('a', ['j1', 'j2']);
    expect(failJob).toBe(false);
    const batchAAfter = store.batches.find((b) => b.id === 'a');
    expect(batchAAfter?.jobs?.map((j) => j.id)).toEqual(['j2', 'j1']);
    expect(batchAAfter?.jobs?.map((j) => j.queue_order)).toEqual([10, 20]);

    batchSpy.mockRestore();
    jobSpy.mockRestore();
  });

  it('forwards approved_translation_srt and pause_after_translate cleanly', () => {
    const base = buildLaunchPayload(baseWizardInput());
    expect(base.options?.pause_after_translate).toBe(false);
    expect(base.options?.approved_translation_srt).toBeUndefined();

    const srt = '1\n00:00:01,000 --> 00:00:02,500\nXin chào!\n';
    const withV8 = buildLaunchPayload({
      ...baseWizardInput(),
      pauseAfterTranslate: true,
      approvedTranslationSrt: srt,
    });
    expect(withV8.options?.pause_after_translate).toBe(true);
    expect(withV8.options?.approved_translation_srt).toBe(srt);

    // Whitespace-only SRT should not be sent
    const blankSrt = buildLaunchPayload({
      ...baseWizardInput(),
      approvedTranslationSrt: '   \n\t  ',
    });
    expect(blankSrt.options?.approved_translation_srt).toBeUndefined();
  });

  it('normalizes and safely escapes degradations warning pills', () => {
    const parsed = parseDegradations([
      {
        stage: 'tts',
        component: 'vieneu',
        reason: '<script>alert(1)</script>',
        fallback: 'elevenlabs',
        severity: 'error',
      },
      {
        stage: 'asr',
        component: 'whisper',
        reason: 'OOM fallback',
        fallback: 'medium',
        severity: 'bogus_severity',
      },
    ]);
    expect(parsed).toHaveLength(2);
    expect(parsed[0].severity).toBe('error');
    expect(parsed[1].severity).toBe('warn');

    const { body } = render(DubbingDegradationsPills, {
      props: { degradations: parsed },
    });
    expect(body).not.toContain('<script>');
    expect(body).toContain('&lt;script>alert(1)&lt;/script>');
    expect(body).toContain('ERROR');
    expect(body).toContain('tts/vieneu');
    expect(body).toContain('elevenlabs');
    expect(body).toContain('WARN');
    expect(body).toContain('asr/whisper');
  });
});
