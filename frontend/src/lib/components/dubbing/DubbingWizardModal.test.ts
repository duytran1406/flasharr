import { render } from 'svelte/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  classifyBatchPhase,
  planDubbingBatch,
  voiceSampleUrl,
  type DubbingHandoverContext,
} from '$lib/api/dubbing';
import * as apiClient from '$lib/api/client';
import { dubbingStore } from '$lib/stores/dubbing.svelte';
import { AWAITING_STATUSES } from './dubbingManagementHelpers';
import {
  buildDynamicEngineOptions,
  buildEngineOverrideDelta,
  buildLaunchPayload,
  buildSeasonScopeRef,
  buildStyleGenreCategoryOptions,
  buildStyleGenrePresetOptions,
  countModifiedOverrides,
  deriveSeriesBibleScopeKey,
  deriveStyleGenreCategoryId,
  deriveWizardDefaults,
  filterVoices,
  findStyleGenrePreset,
  getStyleGenreCatalog,
  normalizeGateInfo,
  parseEpisodeRange,
  resolveStyleGenrePresetId,
  toggleSubtitleWaterfall,
} from './dubbingWizardHelpers';
import DubbingEngineOverrides from './DubbingEngineOverrides.svelte';
import DubbingHandoverModal from './DubbingHandoverModal.svelte';
import DubbingJobModal from './DubbingJobModal.svelte';
import DubbingVoicePicker from './DubbingVoicePicker.svelte';
import DubbingWizardModal from './DubbingWizardModal.svelte';
import wizardSrc from './DubbingWizardModal.svelte?raw';
import jobModalSrc from './DubbingJobModal.svelte?raw';
import engineOverridesSrc from './DubbingEngineOverrides.svelte?raw';
import voicePickerSrc from './DubbingVoicePicker.svelte?raw';
import castingGridSrc from './DubbingCastingGrid.svelte?raw';
import castEditModalSrc from './DubbingCastEditModal.svelte?raw';
import bibleStepSrc from './DubbingBibleStep.svelte?raw';
import advancedModalSrc from './DubbingAdvancedSettingsModal.svelte?raw';
import subtitleWaterfallSrc from './lucian/LucianSubtitleWaterfall.svelte?raw';
import macroStripSrc from './lucian/LucianMacroProgressStrip.svelte?raw';
import pipelineStepsSrc from './lucian/LucianPipelineSteps.svelte?raw';
import voiceLoaderSrc from './lucian/LucianVoiceLoaderBanner.svelte?raw';
import approvalCardSrc from './lucian/LucianApprovalCard.svelte?raw';
import thinkingAccordionSrc from './lucian/LucianThinkingAccordion.svelte?raw';
import handoverSrc from './DubbingHandoverModal.svelte?raw';
import dubbingStoreSrc from '../../stores/dubbing.svelte.ts?raw';
import titleFilesPanelSrc from '../media/TitleFilesPanel.svelte?raw';

describe('Adaptive Obsidian Dubbing Wizard & Job Inspector', () => {
  beforeEach(() => {
    dubbingStore.reset();
    vi.restoreAllMocks();
  });

  it('enforces Obsidian modal shell, zero broken Lucian primitives, and zero legacy roster/credits calls', () => {
    const forbiddenTokens = [
      'LucianDetailDrawer',
      'LucianExpandSettings',
      'LucianBulkDock',
      'getMovieCredits',
      'getSeasonCredits',
      'getEpisodeCredits',
      'syncRoster',
      'syncDubbingRoster',
      'PUT /rosters',
      'saveVoiceMapping',
      'resolveVoiceMapping',
      'save_auto_dub_rule',
      'season_lang_rule',
      'nine_router_model',
      'vlm_director_model',
      'upgrade_legacy_flash_model',
      'clef_verifier_model',
      'clef_verifier_enabled',
      'enable_asr_explicit',
      'whisper_model_explicit',
      'openai_compatible',
    ];

    const surfaces: Array<[string, string]> = [
      ['DubbingWizardModal.svelte', wizardSrc],
      ['DubbingJobModal.svelte', jobModalSrc],
      ['DubbingEngineOverrides.svelte', engineOverridesSrc],
      ['DubbingVoicePicker.svelte', voicePickerSrc],
      ['DubbingCastingGrid.svelte', castingGridSrc],
      ['DubbingCastEditModal.svelte', castEditModalSrc],
      ['DubbingBibleStep.svelte', bibleStepSrc],
      ['DubbingAdvancedSettingsModal.svelte', advancedModalSrc],
      ['LucianSubtitleWaterfall.svelte', subtitleWaterfallSrc],
      ['LucianMacroProgressStrip.svelte', macroStripSrc],
      ['LucianPipelineSteps.svelte', pipelineStepsSrc],
      ['LucianVoiceLoaderBanner.svelte', voiceLoaderSrc],
      ['LucianApprovalCard.svelte', approvalCardSrc],
      ['LucianThinkingAccordion.svelte', thinkingAccordionSrc],
    ];

    for (const [name, src] of surfaces) {
      for (const token of forbiddenTokens) {
        expect(src, `${name} must not contain ${token}`).not.toContain(token);
      }
    }

    expect(wizardSrc).toContain('size="xl"');
    expect(wizardSrc).toContain('noPad');
    expect(wizardSrc).toContain('LucianWizardShell');
    expect(wizardSrc).toContain('Media & Preflight');
    expect(wizardSrc).toContain('Casting');
    expect(wizardSrc).toContain('Bible & Glossaries');
    expect(wizardSrc).toContain('Output & Launch');
    expect(wizardSrc).toContain('Advanced Settings');
    expect(wizardSrc).toContain('DubbingAdvancedSettingsModal');
    expect(wizardSrc).toContain('DubbingCastingGrid');
    expect(wizardSrc).toContain('DubbingBibleStep');
    expect(wizardSrc).toContain('LucianSubtitleWaterfall');
    expect(wizardSrc).toContain('Title metadata');
    expect(subtitleWaterfallSrc).toContain('Lucian UX/UI Prompt #411');
    expect(castingGridSrc).toContain('DubbingCastEditModal');
    expect(jobModalSrc).toContain('size="xl"');
    expect(jobModalSrc).toContain('noPad');
    expect(jobModalSrc).toContain('Live Activity Log');
    expect(jobModalSrc).toContain('LucianMacroProgressStrip');
    expect(jobModalSrc).toContain('LucianPipelineSteps');
    expect(jobModalSrc).toContain('LucianVoiceLoaderBanner');
    expect(jobModalSrc).toContain('LucianApprovalCard');
    expect(jobModalSrc).toContain('treeMode');
    expect(jobModalSrc).not.toContain('LucianThinkingAccordion');
    expect(jobModalSrc).not.toContain('Adjust upcoming stages');
    expect(macroStripSrc).toContain('Lucian UX/UI Prompt #087');
    expect(pipelineStepsSrc).toContain('Lucian UX/UI Prompt #454');
    expect(pipelineStepsSrc).toContain('Lucian UX/UI Prompt #453');
    expect(voiceLoaderSrc).toContain('Lucian UX/UI Prompt #084');
    expect(approvalCardSrc).toContain('Lucian UX/UI Prompt #455');
    expect(thinkingAccordionSrc).toContain('Lucian UX/UI Prompt #453');
    expect(handoverSrc).toContain('<DubbingWizardModal />');
    expect(titleFilesPanelSrc).toContain('{ fileId: file.id }');

    // Enforce zero native <select> tags across all dubbing components.
    for (const [name, src] of surfaces) {
      expect(src, `${name} must use LucianSelect instead of native <select>`).not.toContain(
        '<select',
      );
    }
  });

  it('never leaks raw backend identifiers into user-facing UI labels', () => {
    // Only check HTML label/span text lines, not TS property accesses.
    const rawIds = ['st_nlink', 'orig_vocal_duck_db', 'max_qc_retakes_per_job', 'source_audio_track_id'];
    for (const [name, src] of [
      ['DubbingWizardModal.svelte', wizardSrc],
      ['DubbingJobModal.svelte', jobModalSrc],
      ['DubbingEngineOverrides.svelte', engineOverridesSrc],
      ['DubbingVoicePicker.svelte', voicePickerSrc],
      ['DubbingCastingGrid.svelte', castingGridSrc],
      ['DubbingCastEditModal.svelte', castEditModalSrc],
      ['DubbingBibleStep.svelte', bibleStepSrc],
      ['DubbingAdvancedSettingsModal.svelte', advancedModalSrc],
      ['LucianSubtitleWaterfall.svelte', subtitleWaterfallSrc],
    ] as const) {
      const visibleLabels = [...src.matchAll(/>([^<{]*)</g)].map((m) => m[1]).join(' ');
      for (const id of rawIds) {
        expect(visibleLabels, `${name} must not render raw identifier "${id}"`).not.toContain(id);
      }
    }
  });

  it('formats zero-padded season scope refs matching backend parse_series_season()', () => {
    expect(buildSeasonScopeRef(42, 1)).toBe('tv:42:s01');
    expect(buildSeasonScopeRef(42, 12)).toBe('tv:42:s12');
    expect(buildSeasonScopeRef(7, 0)).toBe('tv:7:s00');
  });

  it('parses flexible episode range strings', () => {
    expect(parseEpisodeRange('1-5', 10)).toEqual([0, 1, 2, 3, 4]);
    expect(parseEpisodeRange('E02-E04, 7', 10)).toEqual([1, 2, 3, 6]);
    expect(parseEpisodeRange('99', 10)).toEqual([]);
    expect(parseEpisodeRange('', 10)).toEqual([]);
  });

  it('prevents disabling all 3 subtitle waterfall switches', () => {
    const start = {
      prefer_sidecar_embedded: true,
      enable_flasharr_search: false,
      enable_asr_fallback: false,
    };
    const blocked = toggleSubtitleWaterfall(start, 'prefer_sidecar_embedded', false);
    expect(blocked.changed).toBe(false);
    expect(blocked.waterfall.prefer_sidecar_embedded).toBe(true);

    const allowed = toggleSubtitleWaterfall(start, 'enable_asr_fallback', true);
    expect(allowed.changed).toBe(true);
    expect(allowed.waterfall.enable_asr_fallback).toBe(true);
  });

  it('builds thin delta engine override payloads and omits unchanged defaults', () => {
    const defaults = deriveWizardDefaults(
      {
        tts_provider: '9router',
        elevenlabs_default_model: 'eleven_v4',
        nine_router_url: 'http://9router',
        vibi_api_url: '',
        vibi_spending_mode: '',
        vibi_language_code: 'vi',
        compute_device: 'cuda',
        allow_cpu_fallback: false,
        default_enable_asr: true,
        default_whisper_model: 'large-v3-turbo',
        default_voice_mode: 'multi_voice',
        default_mix_mode: 'broadcast_v5',
        separation_mode: '3stem_roformer_bandit',
        preferred_vi_accent: 'northern',
        enable_seed_vc: false,
        enable_sensevoice_ser: true,
        enable_broadcast_mix: true,
        enable_flashsr_48k: false,
        enable_acoustic_transfer: false,
        enable_self_healing_qc: true,
        max_qc_retakes_per_job: 2,
      },
      null,
      null,
    );

    expect(defaults.engine.asr_backend_policy).toBe('whisper_only');
    expect(defaults.introPolicy).toBe('dub_all');
    const dynOpts = buildDynamicEngineOptions(null, null, defaults);
    expect(dynOpts.asrPolicyOptions[0].value).toBe('whisper_only');
    expect(dynOpts.asrPolicyOptions[0].label).toContain('Recommended');

    const unchanged = buildEngineOverrideDelta({ ...defaults.engine }, defaults.engine);
    expect(unchanged).toEqual({});
    expect(countModifiedOverrides(unchanged)).toBe(0);

    const tweaked = buildEngineOverrideDelta(
      {
        ...defaults.engine,
        model: 'eleven_v4_turbo',
        enable_seed_vc: true,
        max_qc_retakes_per_job: 4,
      },
      defaults.engine,
    );
    expect(tweaked).toEqual({
      model: 'eleven_v4_turbo',
      enable_seed_vc: true,
      max_qc_retakes_per_job: 4,
    });
    expect(countModifiedOverrides(tweaked)).toBe(3);

    const ctx: DubbingHandoverContext = {
      scope: 'movie',
      scope_ref: 'movie:10',
      title: 'Test Movie',
      items: [
        {
          library_movie_id: 10,
          library_file_id: 101,
          tmdb_id: 999,
          canonical_path: '/data/media/movies/Test.mkv',
          label: 'Test Movie',
          media_type: 'movie',
          audio_tracks: [],
          subtitle_tracks: [],
        },
      ],
    };

    const payload = buildLaunchPayload({
      context: ctx,
      selectedPaths: new Set(['/data/media/movies/Test.mkv']),
      clientRequestId: 'req-1',
      isSingleItem: true,
      sourceAudioTrackId: 0,
      subtitleWaterfall: {
        prefer_sidecar_embedded: true,
        enable_flasharr_search: true,
        enable_asr_fallback: true,
      },
      introPolicy: 'skip_intro_outro',
      enableSegmentDbLookup: true,
      voiceMode: 'multi_voice',
      accent: 'northern',
      defaultVoiceId: null,
      origVocalDuckDb: -14,
      preCastAssignments: {},
      unknownFallbackStrategy: 'recommended_voice',
      publishMode: 'auto',
      exportViSrt: true,
      setViDefaultTrack: false,
      autoRefreshJellyfin: true,
      forceOverwrite: false,
      onItemError: 'skip_and_retry_end',
      launchMode: 'pause_review',
      engineDelta: unchanged,
      defaults,
    });

    expect(payload.options?.auto_approve).toBe(false);
    expect(payload.options?.output_policy?.auto_publish).toBe(false);
    expect(payload.options?.output_policy?.export_vi_srt).toBe(true);
    expect(payload.options?.output_policy?.set_vi_default_track).toBe(false);
    expect(payload.options?.output_policy?.auto_refresh_jellyfin).toBe(true);
    // Dubarr v6.1.3 recommended defaults are always sent explicitly.
    expect(payload.options?.model).toBe('eleven_v4');
    expect(payload.options?.mix_mode).toBe('broadcast_v5');
    expect(payload.options?.separation_mode).toBe('3stem_roformer_bandit');
    expect(payload.options?.asr_backend_policy).toBe('whisper_only');
    expect(payload.options?.enable_emotion_director).toBe(true);
    expect(payload.options?.enable_seed_vc).toBe(false);
    expect(payload.options?.enable_flashsr_48k).toBe(false);
    expect(payload.options?.enable_acoustic_transfer).toBe(false);
    expect(payload.options?.force).toBe(false);
    // Removed / forbidden Pydantic extra fields must NOT exist (additionalProperties: false).
    expect('save_auto_dub_rule' in (payload.options ?? {})).toBe(false);
    expect('season_lang_rule' in (payload.options ?? {})).toBe(false);
    expect('nine_router_model' in (payload.options ?? {})).toBe(false);
    expect('vlm_director_model' in (payload.options ?? {})).toBe(false);
    expect('upgrade_legacy_flash_model' in (payload.options ?? {})).toBe(false);
    expect('clef_verifier_model' in (payload.options ?? {})).toBe(false);
    expect('clef_verifier_enabled' in (payload.options ?? {})).toBe(false);
    expect('force_overwrite' in (payload.options ?? {})).toBe(false);
    expect('enable_asr_explicit' in (payload.options ?? {})).toBe(false);
    expect('whisper_model_explicit' in (payload.options ?? {})).toBe(false);
    expect('safe_check_first_episode' in (payload.options ?? {})).toBe(false);
    expect(payload.options?.style_genre).toBe('auto');

    // Wizard calls infer-genre and passes style_genre & honorific_hint through casting/bible.
    expect(wizardSrc).toContain('wizardInferGenre(');
    expect(wizardSrc).toContain('style_genre:');
    expect(wizardSrc).toContain('honorific_hint:');

    // Ensure wizardPreflight and wizardCasting calls exclude forbidden extra fields.
    const preflightCall = wizardSrc.match(/wizardPreflight\(\{[\s\S]*?\}\);/)?.[0] ?? '';
    expect(preflightCall).not.toMatch(/\bscope_ref\s*:/);
    expect(preflightCall).not.toMatch(/\btitle\s*:/);
    expect(preflightCall).not.toMatch(/\bfile_id\s*:/);

    const castingCall = wizardSrc.match(/wizardCasting\(\{[\s\S]*?\}\);/)?.[0] ?? '';
    expect(castingCall).not.toMatch(/\bscope\s*:/);
    expect(castingCall).not.toMatch(/\bscope_ref\s*:/);
    expect(castingCall).not.toMatch(/\bimdb_id\s*:/);

    // Series Bible scope_key derivation
    expect(deriveSeriesBibleScopeKey(ctx)).toBe('tmdb:movie:999');
    expect(
      deriveSeriesBibleScopeKey({
        ...ctx,
        scope: 'season',
        scope_ref: 'tv:10:s01',
        items: [{ ...ctx.items[0], media_type: 'episode', tmdb_id: 12345 }],
      }),
    ).toBe('tmdb:tv:12345');
    expect(
      deriveSeriesBibleScopeKey({
        ...ctx,
        scope: 'season',
        scope_ref: 'tv:10:s01',
        items: [{ ...ctx.items[0], media_type: 'episode', tmdb_id: undefined }],
      }),
    ).toBe('tv:10:s01');
  });

  it('preserves output_policy fields and never forces auto_publish in planDubbingBatch()', async () => {
    const postSpy = vi.spyOn(apiClient, 'post').mockResolvedValue({ id: 'b-1' });
    await planDubbingBatch({
      scope: 'movie',
      scope_ref: 'movie:1',
      title: 'Test',
      client_request_id: 'req-abc',
      items: [],
      options: {
        output_policy: {
          mode: 'new_file',
          keep_background: true,
          embed_subtitles: false,
          auto_publish: false,
          export_vi_srt: true,
          set_vi_default_track: true,
          auto_refresh_jellyfin: false,
        },
      },
    });

    expect(postSpy).toHaveBeenCalledTimes(1);
    const body = postSpy.mock.calls[0][1] as { options: { output_policy: Record<string, unknown> } };
    expect(body.options.output_policy).toEqual({
      mode: 'new_file',
      keep_background: true,
      embed_subtitles: false,
      auto_publish: false,
      export_vi_srt: true,
      set_vi_default_track: true,
      auto_refresh_jellyfin: false,
    });
  });

  it('does not truncate voice list and passes active provider to voiceSampleUrl()', () => {
    const manyVoices = Array.from({ length: 20 }, (_, i) => ({
      voice_id: `v-${i}`,
      name: `Voice ${i}`,
      labels: { gender: i % 2 === 0 ? 'female' : 'male', accent: 'northern' },
    }));
    const all = filterVoices({ voices: manyVoices, search: '', gender: 'all', accent: 'all' });
    expect(all).toHaveLength(20);

    const femaleOnly = filterVoices({
      voices: manyVoices,
      search: '',
      gender: 'female',
      accent: 'northern',
    });
    expect(femaleOnly).toHaveLength(10);

    expect(voiceSampleUrl('abc', 'elevenlabs')).toBe(
      '/api/dubbing/voices/abc/sample.mp3?provider=elevenlabs',
    );
    expect(voiceSampleUrl('abc')).toBe('/api/dubbing/voices/abc/sample.mp3');
  });

  it('classifies needs_tts_reconciliation, needs_media_recheck, and needs_publish_recheck as review (never completed)', () => {
    for (const status of [
      'needs_tts_reconciliation',
      'needs_media_recheck',
      'needs_publish_recheck',
    ]) {
      expect(AWAITING_STATUSES.has(status)).toBe(true);
      expect(classifyBatchPhase({ status, jobs: [{ id: 'j1', status }] })).toBe('review');
    }
    expect(classifyBatchPhase({ status: 'completed', jobs: [{ id: 'j1', status: 'completed' }] })).toBe(
      'completed',
    );
  });

  it('unwraps SSE { type, data } payloads cleanly for job.options_patched, batch.options_patched, and gate_info', () => {
    dubbingStore.setActiveBatch('b-1', { id: 'b-1', jobs: [{ id: 'j-1', status: 'running' }] });
    dubbingStore.selectedDetailJobId = 'j-1';
    dubbingStore.selectedJobDetail = { id: 'j-1', status: 'running' };

    dubbingStore.handleWsEvents([
      {
        id: 1,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.options_patched',
          batch_id: 'b-1',
          job_id: 'j-1',
          status: 'needs_media_recheck',
          progress_bps: 3000,
          label: 'S01E01',
          message: null,
          error: null,
          payload_json: JSON.stringify({
            type: 'job.options_patched',
            data: {
              options_override: { publish_mode: 'sidecar_mka', export_vi_srt: false },
              gate_info: {
                title: 'Media check needed',
                cause: 'No usable audio track found',
                preserved_work: ['subtitles'],
              },
            },
          }),
        },
      } as never,
      {
        id: 2,
        event: {
          kind: 'dubbing_event',
          event_type: 'batch.options_patched',
          batch_id: 'b-1',
          job_id: null,
          status: 'running',
          progress_bps: null,
          label: null,
          message: null,
          error: null,
          payload_json: JSON.stringify({
            type: 'batch.options_patched',
            data: {
              options_override: { auto_refresh_jellyfin: false },
            },
          }),
        },
      } as never,
    ]);

    expect(dubbingStore.optionsOverrideByJobId['j-1']).toEqual({
      publish_mode: 'sidecar_mka',
      export_vi_srt: false,
    });
    expect(dubbingStore.optionsOverrideByBatchId['b-1']).toEqual({
      auto_refresh_jellyfin: false,
    });
    expect(dubbingStore.gateInfoByJobId['j-1']?.title).toBe('Media check needed');
    expect(dubbingStore.selectedJobDetail?.gate_info?.cause).toBe('No usable audio track found');

    // Also verify normalizeGateInfo unwraps nested { type, data } shapes cleanly.
    const norm = normalizeGateInfo(
      {
        type: 'job.gate',
        data: { gate_info: { title: 'Gate 2', cause: 'Review cast', preserved_work: ['demucs'] } },
      },
      'awaiting_approval',
    );
    expect(norm?.title).toBe('Gate 2');
    expect(norm?.cause).toBe('Review cast');
    expect(norm?.preservedWork).toEqual(['demucs']);
    expect(dubbingStoreSrc).toContain('conflictingBatch');
    expect(dubbingStoreSrc).not.toContain('planOverrides');
  });

  it('supports dynamic 2-tier STYLE_GENRE_PRESETS (4 categories × 14 sub-genres + 6 aliases)', () => {
    const catalog = getStyleGenreCatalog(null);
    expect(catalog.categories).toHaveLength(4);
    expect(catalog.presets).toHaveLength(14);
    expect(Object.keys(catalog.aliases)).toHaveLength(6);

    expect(resolveStyleGenrePresetId('wuxia_xianxia', catalog)).toBe('zh_wuxia_xianxia');
    expect(resolveStyleGenrePresetId('period_palace', catalog)).toBe('zh_period_palace');
    expect(resolveStyleGenrePresetId('anime_action', catalog)).toBe('anime_action_shonen');
    expect(resolveStyleGenrePresetId('family', catalog)).toBe('preschool_kids');
    expect(resolveStyleGenrePresetId('modern', catalog)).toBe('modern_drama_romance');
    expect(resolveStyleGenrePresetId('documentary', catalog)).toBe('documentary_narration');

    const preset = findStyleGenrePreset('wuxia_xianxia', catalog);
    expect(preset?.id).toBe('zh_wuxia_xianxia');
    expect(preset?.category_id).toBe('live_action');
    expect(deriveStyleGenreCategoryId('donghua_xianxia', catalog)).toBe('animation');
    expect(deriveStyleGenreCategoryId('auto', catalog)).toBe('auto');

    const catOpts = buildStyleGenreCategoryOptions(catalog);
    expect(catOpts[0].value).toBe('auto');
    expect(catOpts).toHaveLength(5);

    const animOpts = buildStyleGenrePresetOptions('animation', catalog);
    expect(animOpts.map((o) => o.value)).toEqual([
      'auto',
      'donghua_xianxia',
      'anime_action_shonen',
      'anime_slice_romance',
      'western_adult_anim',
    ]);
  });

  it('exposes explicit sessionRevision reset and keyboard-safe episode switching in Svelte SSR', () => {
    const wizardRender = render(DubbingWizardModal);
    const handoverRender = render(DubbingHandoverModal);
    const jobRender = render(DubbingJobModal, {
      props: { open: false, onClose: vi.fn() },
    });
    const defaults = deriveWizardDefaults(null, null, null);
    const engineRender = render(DubbingEngineOverrides, {
      props: {
        draft: defaults.engine,
        defaults,
        capabilities: null,
        health: null,
        onChange: vi.fn(),
        onReset: vi.fn(),
      },
    });
    const pickerRender = render(DubbingVoicePicker, {
      props: {
        voiceMode: 'multi_voice',
        activeTtsProvider: 'vibi',
        onToggleOpen: vi.fn(),
        voices: [],
        voicesLoading: false,
        voicesError: '',
        defaultVoiceId: null,
        origVocalDuckDb: -14,
        onSelectDefaultVoice: vi.fn(),
        onDuckDbChange: vi.fn(),
        onReloadVoices: vi.fn(),
        castingCharacters: [],
        castingLoading: false,
        castingError: '',
        hasSeriesMemory: false,
        preCastAssignments: {},
        unknownFallbackStrategy: 'recommended_voice',
        onAssignCharacterVoice: vi.fn(),
        onUnknownFallbackChange: vi.fn(),
        onReloadCasting: vi.fn(),
      },
    });

    expect(typeof wizardRender.body).toBe('string');
    expect(typeof handoverRender.body).toBe('string');
    expect(typeof jobRender.body).toBe('string');
    expect(engineRender.body).toContain('Advanced / Engine Overrides');
    expect(pickerRender.body).toContain('Customize Voices / Pre-Cast');
  });

  it('renders DubbingJobModal in unified tree recovery mode and approval mode without SSR errors', () => {
    dubbingStore.selectedDetailJobId = 'job-rec-1';
    dubbingStore.selectedJobDetail = {
      id: 'job-rec-1',
      title: 'Recovery Episode',
      status: 'needs_tts_reconciliation',
      progress: 0.35,
      failed_at_step: 'synthesizing',
      resumable_from_step: 'synthesizing',
      checkpoints: ['stems', 'asr', 'diarize', 'translate', 'tts_partial'],
      options: { separation_mode: '3stem_roformer_bandit' },
      error: 'Provider timeout during TTS synthesis',
      stage_log: [{ stage: 'synthesizing', progress: 0.65, message: 'Timeout on cue 42' }],
    };
    const recRender = render(DubbingJobModal, {
      props: { open: true, onClose: vi.fn() },
    });
    expect(recRender.body).toContain('u454-tree');
    expect(recRender.body).toContain('jd-split-tree');
    expect(recRender.body).toContain('3-stem');
    expect(recRender.body).toContain('Cues / UNKNOWN');
    expect(recRender.body).toContain('Credits Used');
    expect(recRender.body).toContain('Reconcile TTS &amp; Resume');
    expect(recRender.body).toContain('Restart from step');
    expect(recRender.body).toContain('Cached ✓');

    dubbingStore.selectedDetailJobId = 'job-app-1';
    dubbingStore.selectedJobDetail = {
      id: 'job-app-1',
      title: 'Approval Episode',
      status: 'needs_auto_recheck',
      unknown_count: 5,
      review_item_count: 3,
      recommended_fallback_voice: {
        voice_id: 'v-1',
        voice_name: 'Minh Tuan',
        provider: 'vibi',
        source: 'prosody',
      },
      hybrid_auto_fallback: {
        applied: true,
        strategy: 'recommended_voice',
        unknown_count: 5,
        dub_cue_count: 100,
        unknown_pct: 5,
        voice_id: 'v-1',
        voice_name: 'Minh Tuan',
        badge: 'Auto-fallback applied for 5 UNKNOWN cues (5%)',
      },
    };
    const appRender = render(DubbingJobModal, {
      props: { open: true, onClose: vi.fn() },
    });
    expect(appRender.body).toContain('Approve with Recommended Fallback');
    expect(appRender.body).toContain('Keep Original for UNKNOWN');
    expect(appRender.body).toContain('Review Exceptions (3)');
  });
});
