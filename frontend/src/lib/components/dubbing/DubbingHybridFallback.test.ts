import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import DubbingHandoverModalSource from './DubbingHandoverModal.svelte?raw';
import DubbingWizardModalSource from './DubbingWizardModal.svelte?raw';
import DubbingQueueTable from './DubbingQueueTable.svelte';
import DubbingRuntimeSettingsModalSource from './DubbingRuntimeSettingsModal.svelte?raw';
import DubbingSettingsCardSource from '../settings/DubbingSettingsCard.svelte?raw';
import DubbingTelemetryStrip from './DubbingTelemetryStrip.svelte';
import type { DubbingBatchRecord, DubbingHealthResponse } from '$lib/api/dubbing';

describe('Dubarr V4.3.0 Hybrid UNKNOWN Auto-Fallback UI', () => {
  it('renders auto-fallback badge, 1-click actions, exception button, and batch approve on DubbingQueueTable', () => {
    const batches: DubbingBatchRecord[] = [
      {
        id: 'b-season',
        title: 'Bluey Season 1',
        scope: 'season',
        input_source: 'flasharr',
        jobs: [
          {
            id: 'j-1',
            label: 'S01E01',
            status: 'needs_auto_recheck',
            unknown_count: 12,
            dub_cue_count: 360,
            unknown_pct: 3.3,
            review_item_count: 5,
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
            intro_outro: {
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
              sources: ['theintrodb'],
            },
            recommended_fallback_voice: {
              voice_id: 'v-rec',
              voice_name: 'Minh Tuan',
              provider: 'vibi',
              source: 'prosody',
            },
          },
          {
            id: 'j-2',
            label: 'S01E02',
            status: 'completed',
          },
        ],
      },
    ];

    const { body } = render(DubbingQueueTable, {
      props: {
        batches,
        loading: false,
        filter: 'all',
        search: '',
        expandedBatches: new Set(['b-season']),
        liveByJobId: {},
        onFilterChange: vi.fn(),
        onSearchChange: vi.fn(),
        onToggleBatch: vi.fn(),
        onExpandAll: vi.fn(),
        onCollapseAll: vi.fn(),
        onOpenDetail: vi.fn(),
        onApproveJob: vi.fn(),
        onApproveBatch: vi.fn(),
        onReviewCues: vi.fn(),
        onCancelJob: vi.fn(),
        onRetryJob: vi.fn(),
        onDeleteJob: vi.fn(),
        onCancelBatch: vi.fn(),
        onDeleteBatch: vi.fn(),
      },
    });

    expect(body).toContain('Approve All with Recommended');
    expect(body).toContain('Auto-fallback applied for 12 UNKNOWN cues (3.3%)');
    expect(body).toContain('Skip Intro &amp; Outro · 14 skipped (theintrodb)');
    expect(body).toContain('Approve (Fallback)');
    expect(body).toContain('Keep Original');
    expect(body).toContain('Review Exceptions (5)');
    expect(body).toContain('Minh Tuan');
  });

  it('handles legacy jobs without hybrid_auto_fallback cleanly in DubbingQueueTable', () => {
    const { body } = render(DubbingQueueTable, {
      props: {
        batches: [
          {
            id: 'b-old',
            title: 'Legacy Movie',
            scope: 'movie',
            jobs: [{ id: 'j-old', label: 'Legacy Movie', status: 'completed' }],
          },
        ],
        loading: false,
        filter: 'all',
        search: '',
        expandedBatches: new Set<string>(),
        liveByJobId: {},
        onFilterChange: vi.fn(),
        onSearchChange: vi.fn(),
        onToggleBatch: vi.fn(),
        onExpandAll: vi.fn(),
        onCollapseAll: vi.fn(),
        onOpenDetail: vi.fn(),
        onApproveJob: vi.fn(),
        onApproveBatch: vi.fn(),
        onReviewCues: vi.fn(),
        onCancelJob: vi.fn(),
        onRetryJob: vi.fn(),
        onDeleteJob: vi.fn(),
        onCancelBatch: vi.fn(),
        onDeleteBatch: vi.fn(),
      },
    });

    expect(body).toContain('Legacy Movie');
    expect(body).not.toContain('Auto-fallback applied');
    expect(body).not.toContain('Approve All with Recommended');
  });

  it('exposes UNKNOWN Auto-Fallback Policy controls in DubbingRuntimeSettingsModal', () => {
    expect(DubbingRuntimeSettingsModalSource).toContain('UNKNOWN Auto-Fallback Policy');
    expect(DubbingRuntimeSettingsModalSource).toContain('unknown_auto_fallback_threshold_pct');
    expect(DubbingRuntimeSettingsModalSource).toContain('unknown_fallback_strategy');
    expect(DubbingRuntimeSettingsModalSource).toContain('recommended_voice');
    expect(DubbingRuntimeSettingsModalSource).toContain('keep_original');
    expect(DubbingRuntimeSettingsModalSource).toContain('always_pause');
  });

  it('focuses DubbingRuntimeSettingsModal on Providers, Dubbing, and Software panes with dynamic capabilities', () => {
    expect(DubbingRuntimeSettingsModalSource).toContain('id="set-pane-providers"');
    expect(DubbingRuntimeSettingsModalSource).toContain('id="set-pane-dubbing"');
    expect(DubbingRuntimeSettingsModalSource).toContain('id="set-pane-software"');
    expect(DubbingRuntimeSettingsModalSource).toContain('LucianSelect');
    expect(DubbingRuntimeSettingsModalSource).toContain('LucianSwitch');
    expect(DubbingRuntimeSettingsModalSource).toContain('TabIndicator');
    expect(DubbingRuntimeSettingsModalSource).toContain('fetchDubbingCapabilities');
    expect(DubbingRuntimeSettingsModalSource).toContain('fetchDubbingHealth');
    expect(DubbingRuntimeSettingsModalSource).toContain('mergeDynamicOptions');
    expect(DubbingRuntimeSettingsModalSource).toContain('buildTtsModelOptions');

    // Legacy fields must be removed (strict v6.2.0 extra="forbid").
    expect(DubbingRuntimeSettingsModalSource).not.toContain('nine_router_model');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('nineRouterModel');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('vlm_director_model');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('upgrade_legacy_flash_model');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('clef_verifier_model');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('clef_verifier_enabled');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('enable_asr_explicit');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('whisper_model_explicit');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('openai_compatible');
    expect(DubbingRuntimeSettingsModalSource).not.toContain('<select');

    // Exact 1:1 enum meta keys matching GET /api/v1/capabilities
    for (const enumVal of [
      'eres2netv2',
      'ecapa-tdnn',
      '3stem_roformer_bandit',
      '3stem_bandit',
      '2stem_demucs',
      'capped',
      'uncapped',
      'whisper_only',
      'auto_sota',
      'broadcast_v5',
    ]) {
      expect(DubbingRuntimeSettingsModalSource, `missing enum ${enumVal}`).toContain(enumVal);
    }

    for (const key of [
      // Providers (BYOK)
      'tts_provider',
      'nine_router_url',
      'nine_router_api_key',
      'clear_nine_router_api_key',
      'nine_router_api_key_configured',
      'vibi_api_url',
      'vibi_api_key',
      'clear_vibi_api_key',
      'vibi_api_key_configured',
      'vibi_spending_mode',
      'vibi_language_code',
      'elevenlabs_api_key',
      'clear_elevenlabs_api_key',
      'elevenlabs_api_key_configured',
      // Independent LLM Provider & 6-Group Task Model Routing
      'llm_provider',
      'openai_compat',
      'ollama',
      'llm_base_url',
      'llm_api_key',
      'clear_llm_api_key',
      'Fetch Models',
      'Test Connection',
      'llm_task_models',
      'bible_glossary',
      'attribution_casting',
      'translation_emotion',
      'vlm_scene',
      'shorten_qc',
      'systemone_verifier',
      'studio_hybrid',
      'all_standard',
      'economy',
      '75s timeout',
      // Dubbing
      'elevenlabs_default_model',
      'default_whisper_model',
      'asr_backend_policy',
      'default_voice_mode',
      'default_mix_mode',
      'default_enable_asr',
      'default_enable_emotion_director',
      'qc_asr_spot_check_enabled',
      'separation_mode',
      'speaker_encoder_backend',
      'preferred_vi_accent',
      'enable_sensevoice_ser',
      'Experimental Post-Processing (Off by Default)',
      'enable_seed_vc',
      'seed_vc_diffusion_steps',
      'enable_flashsr_48k',
      'enable_acoustic_transfer',
      'enable_per_cluster_unknown_donor',
      'enable_broadcast_mix',
      'unknown_auto_fallback_threshold_pct',
      'unknown_fallback_strategy',
      'default_intro_outro_policy',
      'enable_segment_db_lookup',
      // Software
      'compute_device',
      'allow_cpu_fallback',
      'gpu_min_vram_demucs_mb',
      'gpu_min_vram_whisper_mb',
      'gpu_min_vram_diarize_mb',
      'gpu_min_vram_seedvc_mb',
      'published_scratch_ttl_hours',
      'publisher_url',
      'flasharr_url',
      'allowed_media_subdirs',
      'media_mount_root',
      'canonical_media_root',
      'allow_unauth_lan',
    ]) {
      expect(DubbingRuntimeSettingsModalSource, `missing ${key}`).toContain(key);
    }

    // Secrets must use password inputs with autocomplete="new-password".
    expect(DubbingRuntimeSettingsModalSource).toContain('type="password"');
    expect(DubbingRuntimeSettingsModalSource).toContain('autocomplete="new-password"');
  });

  it('enforces thin wrapper and no legacy voice-mapping mutations on DubbingHandoverModal/DubbingWizardModal and DubbingSettingsCard', () => {
    expect(DubbingHandoverModalSource).toContain("import DubbingWizardModal from './DubbingWizardModal.svelte'");
    expect(DubbingHandoverModalSource).toContain('<DubbingWizardModal />');
    expect(DubbingHandoverModalSource).not.toContain('saveVoiceMapping');
    expect(DubbingHandoverModalSource).not.toContain('resolveVoiceMapping');
    expect(DubbingHandoverModalSource).not.toContain('voice_mapping_revision');

    expect(DubbingWizardModalSource).not.toContain('saveVoiceMapping');
    expect(DubbingWizardModalSource).not.toContain('resolveVoiceMapping');
    expect(DubbingWizardModalSource).not.toContain('voice_mapping_revision');
    expect(DubbingWizardModalSource).toContain('await planDubbingBatch(payload)');

    expect(DubbingSettingsCardSource).not.toContain('default_model');
    expect(DubbingSettingsCardSource).not.toContain('default_mix_mode');
    expect(DubbingSettingsCardSource).not.toContain('default_target_language');
    expect(DubbingSettingsCardSource).not.toContain('auto_dub_max_unknown_bps');
    expect(DubbingSettingsCardSource).not.toContain('auto_dub_budget_cap_cents');
    expect(DubbingSettingsCardSource).toContain('Dubarr Settings');
    expect(DubbingSettingsCardSource).toContain('auto_dub_enabled');
  });

  it('renders Lucian #426 DubbingTelemetryStrip for populated and empty health snapshots', () => {
    const populated: DubbingHealthResponse = {
      compute: { device: 'cuda' },
      gpu: {
        name: 'RTX 4090',
        memory_free_mb: 16384,
        memory_used_mb: 8192,
        memory_total_mb: 24576,
      },
      tts_provider: 'vibi',
      tts_configured: true,
      default_model: 'eleven_v3',
      lanes: {
        gpu_lane: { active_job_id: 'j-gpu-1' },
        io_lane: { active_job_id: null },
      },
      budget: { credits: 12450 },
      publisher_configured: true,
      jellyfin_reachable: true,
    };

    const { body } = render(DubbingTelemetryStrip, {
      props: {
        health: populated,
        onOpenSettings: vi.fn(),
      },
    });

    expect(body).toContain('u426-cd bento-card');
    expect(body).toContain('u426-col');
    expect(body).toContain('Compute / GPU');
    expect(body).toContain('RTX 4090');
    expect(body).toContain('MiB free');
    expect(body).toContain('TTS Provider (BYOK)');
    expect(body).toContain('Configured');
    expect(body).toContain('j-gpu-1');
    expect(body).toContain('/ 2 active');
    expect(body).toContain('credits');
    expect(body).toContain('Ready');

    const { body: emptyBody } = render(DubbingTelemetryStrip, {
      props: {
        health: null,
        onOpenSettings: vi.fn(),
      },
    });

    expect(emptyBody).toContain('u426-cd bento-card');
    expect(emptyBody).toContain('—');
    expect(emptyBody).toContain('Needs API Key');
    expect(emptyBody).toContain('Idle');
    expect(emptyBody).toContain('0');
  });
});
