import { describe, expect, it } from 'vitest';
import { dubarrStudioUrl } from '$lib/api/dubbing';
import {
  AWAITING_STATUSES,
  PAUSED_ACTION_STATUSES,
  RUNNING_STATUSES,
  formatStageLabel,
  resolvePoolBadge,
} from './dubbingManagementHelpers';
import { buildLaunchPayload } from './dubbingWizardHelpers';

describe('Dubarr v7.1.0 API contract compatibility', () => {
  it('recognizes initializing_title, needs_casting_review, ocr_checking, and needs_studio_review', () => {
    expect(RUNNING_STATUSES.has('initializing_title')).toBe(true);
    expect(RUNNING_STATUSES.has('ocr_checking')).toBe(true);
    expect(AWAITING_STATUSES.has('needs_casting_review')).toBe(true);
    expect(AWAITING_STATUSES.has('needs_studio_review')).toBe(true);
    expect(PAUSED_ACTION_STATUSES.has('needs_casting_review')).toBe(true);
    expect(PAUSED_ACTION_STATUSES.has('needs_studio_review')).toBe(true);

    expect(formatStageLabel('initializing_title')).toBe('Initializing Title & TMDB Cast...');
    expect(formatStageLabel('needs_casting_review')).toBe('Waiting for Casting Review');
    expect(formatStageLabel('ocr_checking')).toBe('Checking Hardsub OCR');
    expect(formatStageLabel('needs_studio_review')).toBe('Waiting in Dubarr Studio');

    expect(resolvePoolBadge('initializing_title')?.pool).toBe('probe_nfs');
    expect(resolvePoolBadge('ocr_checking')?.pool).toBe('gpu_vram');
    expect(resolvePoolBadge('needs_studio_review')?.waiting).toBe(true);
    expect(resolvePoolBadge('needs_casting_review')?.waiting).toBe(true);
  });

  it('builds safe Dubarr MiniUI Studio deep-links', () => {
    expect(dubarrStudioUrl('http://192.168.1.200:8787/', 'job_abc 123')).toBe(
      'http://192.168.1.200:8787/#studio/job_abc%20123',
    );
    expect(dubarrStudioUrl('javascript:alert(1)', 'job_1')).toBeNull();
    expect(dubarrStudioUrl('', 'job_1')).toBeNull();
  });

  it('defaults review_in_studio to false and passes true when opted in', () => {
    const baseInput = {
      context: {
        scope_type: 'movie',
        scope_ref: 'movie:1',
        title: 'Test Movie',
        items: [{ canonical_path: '/data/media/movies/Test.mkv', title: 'Test Movie' }],
      } as never,
      selectedPaths: new Set(['/data/media/movies/Test.mkv']),
      clientRequestId: 'req-1',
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

    expect(buildLaunchPayload(baseInput).options?.review_in_studio).toBe(false);
    expect(
      buildLaunchPayload({ ...baseInput, reviewInStudio: true }).options?.review_in_studio,
    ).toBe(true);
  });
});
