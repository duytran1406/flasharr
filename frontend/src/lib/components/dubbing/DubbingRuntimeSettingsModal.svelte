<!-- Lucian UX/UI Prompts #031, #013, #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/ -->
<script lang="ts">
  import { Cpu, FlaskConical, KeyRound, RefreshCw, Save, SlidersHorizontal, Trash2, Wifi, X } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import LucianSwitch from '$lib/components/ui/LucianSwitch.svelte';
  import TabIndicator from '$lib/components/ui/TabIndicator.svelte';
  import {
    buildLlmTaskModelOptions,
    buildLlmTaskPreset,
    buildTtsModelOptions,
    fetchDubbingCapabilities,
    fetchDubbingHealth,
    fetchLlmProviderModels,
    fetchTtsProviderModels,
    formatDubbingApiError,
    getRuntimeSettings,
    LLM_TASK_GROUPS,
    mergeDynamicOptions,
    normalizeLlmModels,
    putRuntimeSettings,
    testLlmProvider,
    testTtsProvider,
    type DubbingCapabilitiesResponse,
    type DubbingHealthResponse,
    type DubbingLlmModelEntry,
    type DubbingRuntimeSettingsUpdate,
    type DynamicOptionMeta,
    type LlmTaskGroupKey,
    type LlmTaskModels,
    type LlmTaskPresetId,
  } from '$lib/api/dubbing';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    open: boolean;
    onClose: () => void;
    onSaved?: () => void;
  }

  type SettingsTabId = 'providers' | 'dubbing' | 'software';

  let { open, onClose, onSaved }: Props = $props();

  let activeTab = $state<SettingsTabId>('providers');
  let loading = $state(false);
  let saving = $state(false);
  let error = $state('');

  let capabilities = $state<DubbingCapabilitiesResponse | null>(null);
  let health = $state<DubbingHealthResponse | null>(null);

  // Providers pane (#set-pane-providers) — BYOK secrets are never echoed back from Dubarr.
  let ttsProvider = $state('');
  let ttsFetchingModels = $state(false);
  let ttsTesting = $state(false);
  let ttsStatusMsg = $state('');
  let ttsStatusOk = $state<boolean | null>(null);

  let nineRouterUrl = $state('');
  let nineRouterApiKey = $state('');
  let nineRouterApiKeyConfigured = $state(false);
  let clearNineRouterApiKey = $state(false);

  let vibiApiUrl = $state('');
  let vibiApiKey = $state('');
  let vibiApiKeyConfigured = $state(false);
  let clearVibiApiKey = $state(false);
  let vibiSpendingMode = $state('');
  let vibiLanguageCode = $state('');

  let elevenlabsApiKey = $state('');
  let elevenlabsApiKeyConfigured = $state(false);
  let clearElevenlabsApiKey = $state(false);

  // Independent LLM Provider & 6-Group Task Model Routing (Dubarr v6.2.0)
  let llmProvider = $state('9router');
  let llmBaseUrl = $state('');
  let llmApiKey = $state('');
  let llmApiKeyConfigured = $state(false);
  let clearLlmApiKey = $state(false);
  let llmModels = $state<DubbingLlmModelEntry[]>([]);
  let llmServerPresets = $state<Partial<Record<LlmTaskPresetId, LlmTaskModels>> | null>(null);
  let llmFetchingModels = $state(false);
  let llmTesting = $state(false);
  let llmStatusMsg = $state('');
  let llmStatusOk = $state<boolean | null>(null);
  let llmTaskModels = $state<Record<LlmTaskGroupKey, string>>({
    bible_glossary: 'Standard',
    attribution_casting: 'Standard',
    translation_emotion: 'Standard',
    vlm_scene: 'Standard',
    shorten_qc: 'Standard',
    systemone_verifier: 'disabled',
  });

  // Dubbing pane (#set-pane-dubbing)
  let elevenlabsDefaultModel = $state('');
  let defaultWhisperModel = $state('');
  let asrBackendPolicy = $state('whisper_only');
  let defaultVoiceMode = $state('');
  let defaultMixMode = $state('');
  let defaultEnableAsr = $state(true);
  let defaultEnableEmotionDirector = $state(true);
  let qcAsrSpotCheckEnabled = $state(true);
  let separationMode = $state('');
  let speakerEncoderBackend = $state('');
  let preferredViAccent = $state('');
  let enableSensevoiceSer = $state(false);
  let enableSeedVc = $state(false);
  let seedVcDiffusionSteps = $state('25');
  let enableFlashsr48k = $state(false);
  let enableAcousticTransfer = $state(false);
  let enablePerClusterUnknownDonor = $state(false);
  let enableBroadcastMix = $state(false);
  let unknownAutoFallbackThresholdPct = $state('15');
  let unknownFallbackStrategy = $state('');
  let defaultIntroOutroPolicy = $state('');
  let enableSegmentDbLookup = $state(true);

  // Software pane (#set-pane-software)
  let computeDevice = $state('');
  let allowCpuFallback = $state(false);
  let gpuMinVramDemucsMb = $state('2500');
  let gpuMinVramWhisperMb = $state('3500');
  let gpuMinVramDiarizeMb = $state('1500');
  let gpuMinVramSeedvcMb = $state('4000');
  let publishedScratchTtlHours = $state('24');
  let publisherUrl = $state('');
  let flasharrUrl = $state('');
  let allowedMediaSubdirs = $state('');
  let mediaMountRoot = $state('/mnt/media');
  let canonicalMediaRoot = $state('/data/media');
  let allowUnauthLan = $state(false);

  // Display hints only — Dubarr capabilities/health/settings remain the single source of truth.
  const TTS_PROVIDER_META: Record<string, DynamicOptionMeta> = {
    '9router': { label: '9Router', sub: 'Unified gateway' },
    vibi_direct: { label: 'Vibi Direct', sub: 'Direct Vibi API' },
    elevenlabs: { label: 'ElevenLabs', sub: 'Official API' },
    dry_run: { label: 'Dry Run', sub: 'No TTS credits' },
  };

  const TTS_MODEL_META: Record<string, DynamicOptionMeta> = {
    eleven_v3: { label: 'eleven_v3', sub: 'Expressive' },
    eleven_v4: { label: 'eleven_v4', sub: 'Next-gen' },
    eleven_v4_turbo: { label: 'eleven_v4_turbo', sub: 'Low latency' },
    eleven_flash_v2_5: { label: 'eleven_flash_v2_5', sub: 'Fast' },
  };

  const WHISPER_MODEL_META: Record<string, DynamicOptionMeta> = {
    'large-v3-turbo': { label: 'large-v3-turbo', sub: 'Fast GPU' },
    'large-v3': { label: 'large-v3', sub: 'Max accuracy' },
    medium: { label: 'medium', sub: 'Balanced' },
    small: { label: 'small', sub: 'Lightweight' },
  };

  const VOICE_MODE_META: Record<string, DynamicOptionMeta> = {
    multi_voice: { label: 'Multi-Voice', sub: 'Per-character' },
    single_voice: { label: 'Single Narrator', sub: 'Unified voice' },
  };

  const LLM_PROVIDER_META: Record<string, DynamicOptionMeta> = {
    '9router': { label: '9Router', sub: 'Unified LLM gateway' },
    openai_compat: { label: 'OpenAI-Compatible', sub: 'Custom /v1 endpoint' },
    ollama: { label: 'Ollama', sub: 'Local self-hosted' },
  };

  const MIX_MODE_META: Record<string, DynamicOptionMeta> = {
    broadcast_v5: {
      label: 'Broadcast v5',
      sub: '5-Lane Studio Bus · 3-stem mid-band ducking · -20 LUFS',
    },
    demucs: { label: 'Demucs Residual', sub: 'Soft ducking' },
    ducking: { label: 'Original Ducking', sub: 'Keep source stem' },
  };

  const ASR_BACKEND_POLICY_META: Record<string, DynamicOptionMeta> = {
    whisper_only: {
      label: 'Whisper Only (large-v3 CUDA · Recommended)',
      sub: 'faster-whisper large-v3 CUDA + Silero VAD + DTW',
    },
    auto_sota: {
      label: 'Auto SOTA',
      sub: 'Automatic multi-backend ASR selection',
    },
  };

  const UNKNOWN_STRATEGY_META: Record<string, DynamicOptionMeta> = {
    recommended_voice: { label: 'Recommended Voice', sub: 'Auto-pick fallback voice' },
    keep_original: { label: 'Keep Original Audio', sub: 'Preserve source audio, 0 cr' },
    always_pause: { label: 'Always Pause', sub: 'Hold for 1-click approval' },
  };

  const INTRO_OUTRO_POLICY_META: Record<string, DynamicOptionMeta> = {
    dub_all: { label: 'Dub All', sub: 'Keep intro & outro dialogue' },
    skip_intro_outro: { label: 'Skip Intro & Outro', sub: 'Save TTS credits on OP/ED' },
    skip_outro_only: { label: 'Skip Outro Only', sub: 'Dub intro, skip ending credits' },
  };

  const COMPUTE_DEVICE_META: Record<string, DynamicOptionMeta> = {
    cuda: { label: 'CUDA', sub: 'Strict GPU Only' },
    auto: { label: 'Auto', sub: 'GPU to CPU fallback' },
    cpu: { label: 'CPU Only', sub: 'Portable' },
  };

  const VIBI_SPENDING_META: Record<string, DynamicOptionMeta> = {
    capped: { label: 'Capped', sub: 'Stop at monthly spending cap' },
    uncapped: { label: 'Uncapped', sub: 'Allow spend beyond soft cap' },
  };

  const SEPARATION_MODE_META: Record<string, DynamicOptionMeta> = {
    '3stem_roformer_bandit': { label: '3-Stem RoFormer + BandIt', sub: 'Speech / Music / SFX' },
    '3stem_bandit': { label: '3-Stem BandIt', sub: 'Balanced 3-stem split' },
    '2stem_demucs': { label: '2-Stem Demucs', sub: 'Lower VRAM usage' },
  };

  const SPEAKER_ENCODER_META: Record<string, DynamicOptionMeta> = {
    eres2netv2: { label: 'ERes2NetV2 (Recommended)', sub: 'High-precision speaker embeddings' },
    'ecapa-tdnn': { label: 'ECAPA-TDNN', sub: 'SpeechBrain speaker encoder' },
  };

  const VI_ACCENT_META: Record<string, DynamicOptionMeta> = {
    auto: { label: 'Auto', sub: 'Match character' },
    northern: { label: 'Northern', sub: 'Hanoi accent' },
    southern: { label: 'Southern', sub: 'Saigon accent' },
    central: { label: 'Central', sub: 'Central accent' },
    standard: { label: 'Standard', sub: 'Neutral broadcast' },
  };

  const ttsProviderOptions = $derived(
    mergeDynamicOptions(
      capabilities?.tts_providers ?? capabilities?.providers,
      ttsProvider,
      TTS_PROVIDER_META,
    ),
  );
  const llmProviderOptions = $derived(
    mergeDynamicOptions(
      capabilities?.llm_providers as never,
      llmProvider,
      LLM_PROVIDER_META,
    ),
  );
  const ttsModelOptions = $derived(
    buildTtsModelOptions(capabilities, health, elevenlabsDefaultModel, TTS_MODEL_META),
  );
  const whisperModelOptions = $derived(
    mergeDynamicOptions(capabilities?.whisper_models, defaultWhisperModel, WHISPER_MODEL_META),
  );
  const asrBackendPolicyOptions = $derived(
    mergeDynamicOptions(
      capabilities?.asr_backend_policies,
      asrBackendPolicy,
      ASR_BACKEND_POLICY_META,
    ),
  );
  const voiceModeOptions = $derived(
    mergeDynamicOptions(capabilities?.voice_modes, defaultVoiceMode, VOICE_MODE_META),
  );
  const mixModeOptions = $derived(
    mergeDynamicOptions(capabilities?.mix_modes, defaultMixMode, MIX_MODE_META),
  );
  const unknownStrategyOptions = $derived(
    mergeDynamicOptions(
      capabilities?.unknown_fallback_strategies,
      unknownFallbackStrategy,
      UNKNOWN_STRATEGY_META,
    ),
  );
  const introOutroPolicyOptions = $derived(
    mergeDynamicOptions(
      capabilities?.intro_outro_policies,
      defaultIntroOutroPolicy,
      INTRO_OUTRO_POLICY_META,
    ),
  );
  const computeDeviceOptions = $derived(
    mergeDynamicOptions(capabilities?.compute_modes, computeDevice, COMPUTE_DEVICE_META),
  );
  const vibiSpendingModeOptions = $derived(
    mergeDynamicOptions(capabilities?.vibi_spending_modes, vibiSpendingMode, VIBI_SPENDING_META),
  );
  const separationModeOptions = $derived(
    mergeDynamicOptions(capabilities?.separation_modes, separationMode, SEPARATION_MODE_META),
  );
  const speakerEncoderOptions = $derived(
    mergeDynamicOptions(
      capabilities?.speaker_encoder_backends,
      speakerEncoderBackend,
      SPEAKER_ENCODER_META,
    ),
  );
  const viAccentOptions = $derived(
    mergeDynamicOptions(capabilities?.preferred_vi_accents, preferredViAccent, VI_ACCENT_META),
  );

  function parseNonNegativeInt(raw: string, fallback: number): number | null {
    const trimmed = raw.trim();
    if (!trimmed) return fallback;
    const num = Number(trimmed);
    if (!Number.isFinite(num) || num < 0) return null;
    return Math.round(num);
  }

  function resetSecretInputs() {
    nineRouterApiKey = '';
    clearNineRouterApiKey = false;
    vibiApiKey = '';
    clearVibiApiKey = false;
    elevenlabsApiKey = '';
    clearElevenlabsApiKey = false;
    llmApiKey = '';
    clearLlmApiKey = false;
  }

  function applyLlmPreset(preset: LlmTaskPresetId) {
    llmTaskModels = buildLlmTaskPreset(preset, llmModels, llmServerPresets);
  }

  async function handleFetchLlmModels(refresh = true) {
    llmFetchingModels = true;
    llmStatusMsg = '';
    llmStatusOk = null;
    try {
      const res = await fetchLlmProviderModels({ refresh });
      const rawList = Array.isArray(res.models)
        ? res.models
        : Array.isArray(res.items)
          ? res.items
          : [];
      llmModels = normalizeLlmModels(rawList);
      if (res.presets && typeof res.presets === 'object') {
        llmServerPresets = res.presets;
      }
      llmStatusOk = true;
      llmStatusMsg = `Loaded ${llmModels.length} LLM models (embedding models hidden).`;
    } catch (err) {
      llmStatusOk = false;
      llmStatusMsg = formatDubbingApiError(err, 'Failed to fetch LLM models.');
    } finally {
      llmFetchingModels = false;
    }
  }

  async function handleTestLlmConnection() {
    llmTesting = true;
    llmStatusMsg = '';
    llmStatusOk = null;
    try {
      const res = await testLlmProvider({
        llm_provider: llmProvider || '9router',
        llm_base_url: llmBaseUrl.trim() || undefined,
        ...(llmApiKey.trim() ? { llm_api_key: llmApiKey.trim() } : {}),
      });
      const ok = res.ok !== false && res.status !== 'error';
      llmStatusOk = ok;
      const latency =
        typeof res.latency_ms === 'number' ? ` (${Math.round(res.latency_ms)} ms)` : '';
      llmStatusMsg =
        res.detail ||
        res.message ||
        (ok ? `LLM provider connection OK${latency}.` : res.error || 'LLM connection failed.');
    } catch (err) {
      llmStatusOk = false;
      llmStatusMsg = formatDubbingApiError(err, 'LLM connection test failed.');
    } finally {
      llmTesting = false;
    }
  }

  async function handleFetchTtsModels() {
    ttsFetchingModels = true;
    ttsStatusMsg = '';
    ttsStatusOk = null;
    try {
      const res = await fetchTtsProviderModels({ refresh: true });
      const count = Array.isArray(res.models)
        ? res.models.length
        : Array.isArray(res.items)
          ? res.items.length
          : 0;
      ttsStatusOk = true;
      ttsStatusMsg = `Refreshed ${count} TTS models.`;
    } catch (err) {
      ttsStatusOk = false;
      ttsStatusMsg = formatDubbingApiError(err, 'Failed to fetch TTS models.');
    } finally {
      ttsFetchingModels = false;
    }
  }

  async function handleTestTtsConnection() {
    ttsTesting = true;
    ttsStatusMsg = '';
    ttsStatusOk = null;
    try {
      const res = await testTtsProvider({
        tts_provider: ttsProvider || undefined,
      });
      const ok = res.ok !== false && res.status !== 'error';
      ttsStatusOk = ok;
      const latency =
        typeof res.latency_ms === 'number' ? ` (${Math.round(res.latency_ms)} ms)` : '';
      ttsStatusMsg =
        res.detail ||
        res.message ||
        (ok ? `TTS provider connection OK${latency}.` : res.error || 'TTS connection failed.');
    } catch (err) {
      ttsStatusOk = false;
      ttsStatusMsg = formatDubbingApiError(err, 'TTS connection test failed.');
    } finally {
      ttsTesting = false;
    }
  }

  async function loadSettings() {
    loading = true;
    error = '';
    llmStatusMsg = '';
    llmStatusOk = null;
    ttsStatusMsg = '';
    ttsStatusOk = null;
    resetSecretInputs();
    try {
      const [settingsRes, capsRes, healthRes, llmModelsRes] = await Promise.allSettled([
        getRuntimeSettings(),
        fetchDubbingCapabilities(),
        fetchDubbingHealth(),
        fetchLlmProviderModels(),
      ]);

      capabilities = capsRes.status === 'fulfilled' ? capsRes.value : null;
      health = healthRes.status === 'fulfilled' ? healthRes.value : null;
      if (llmModelsRes.status === 'fulfilled') {
        const rawList = Array.isArray(llmModelsRes.value.models)
          ? llmModelsRes.value.models
          : Array.isArray(llmModelsRes.value.items)
            ? llmModelsRes.value.items
            : [];
        llmModels = normalizeLlmModels(rawList);
        if (llmModelsRes.value.presets && typeof llmModelsRes.value.presets === 'object') {
          llmServerPresets = llmModelsRes.value.presets;
        }
      }

      if (settingsRes.status === 'rejected') {
        throw settingsRes.reason;
      }
      const s = settingsRes.value;

      // Providers (BYOK) — preserve exact server values, never echo secret keys.
      ttsProvider = typeof s.tts_provider === 'string' ? s.tts_provider : '';
      nineRouterUrl = typeof s.nine_router_url === 'string' ? s.nine_router_url : '';
      nineRouterApiKeyConfigured = Boolean(s.nine_router_api_key_configured);

      vibiApiUrl = typeof s.vibi_api_url === 'string' ? s.vibi_api_url : '';
      vibiApiKeyConfigured = Boolean(s.vibi_api_key_configured);
      vibiSpendingMode = typeof s.vibi_spending_mode === 'string' ? s.vibi_spending_mode : '';
      vibiLanguageCode = typeof s.vibi_language_code === 'string' ? s.vibi_language_code : '';

      elevenlabsApiKeyConfigured = Boolean(s.elevenlabs_api_key_configured);

      // Independent LLM Provider & 6-Group Routing
      llmProvider =
        typeof s.llm_provider === 'string' && s.llm_provider.trim()
          ? s.llm_provider.trim()
          : '9router';
      llmBaseUrl = typeof s.llm_base_url === 'string' ? s.llm_base_url : '';
      llmApiKeyConfigured = Boolean(s.llm_api_key_configured);
      const rawTasks =
        s.llm_task_models && typeof s.llm_task_models === 'object' ? s.llm_task_models : {};
      llmTaskModels = {
        bible_glossary:
          typeof rawTasks.bible_glossary === 'string' && rawTasks.bible_glossary.trim()
            ? rawTasks.bible_glossary.trim()
            : 'Standard',
        attribution_casting:
          typeof rawTasks.attribution_casting === 'string' && rawTasks.attribution_casting.trim()
            ? rawTasks.attribution_casting.trim()
            : 'Standard',
        translation_emotion:
          typeof rawTasks.translation_emotion === 'string' && rawTasks.translation_emotion.trim()
            ? rawTasks.translation_emotion.trim()
            : 'Standard',
        vlm_scene:
          typeof rawTasks.vlm_scene === 'string' && rawTasks.vlm_scene.trim()
            ? rawTasks.vlm_scene.trim()
            : 'Standard',
        shorten_qc:
          typeof rawTasks.shorten_qc === 'string' && rawTasks.shorten_qc.trim()
            ? rawTasks.shorten_qc.trim()
            : 'Standard',
        systemone_verifier:
          typeof rawTasks.systemone_verifier === 'string' && rawTasks.systemone_verifier.trim()
            ? rawTasks.systemone_verifier.trim()
            : 'disabled',
      };

      // Dubbing — preserve exact server values without clamping unknown future enums.
      elevenlabsDefaultModel =
        typeof s.elevenlabs_default_model === 'string' ? s.elevenlabs_default_model : '';
      defaultWhisperModel =
        typeof s.default_whisper_model === 'string' ? s.default_whisper_model : '';
      asrBackendPolicy =
        typeof s.asr_backend_policy === 'string' && s.asr_backend_policy.trim()
          ? s.asr_backend_policy.trim()
          : 'whisper_only';
      defaultVoiceMode = typeof s.default_voice_mode === 'string' ? s.default_voice_mode : '';
      defaultMixMode = typeof s.default_mix_mode === 'string' ? s.default_mix_mode : '';
      defaultEnableAsr = s.default_enable_asr !== false;
      defaultEnableEmotionDirector = s.default_enable_emotion_director !== false;
      qcAsrSpotCheckEnabled = s.qc_asr_spot_check_enabled !== false;
      separationMode = typeof s.separation_mode === 'string' ? s.separation_mode : '';
      speakerEncoderBackend =
        typeof s.speaker_encoder_backend === 'string' ? s.speaker_encoder_backend : '';
      preferredViAccent = typeof s.preferred_vi_accent === 'string' ? s.preferred_vi_accent : '';
      enableSensevoiceSer = Boolean(s.enable_sensevoice_ser);
      enableSeedVc = Boolean(s.enable_seed_vc);
      seedVcDiffusionSteps =
        typeof s.seed_vc_diffusion_steps === 'number' && Number.isFinite(s.seed_vc_diffusion_steps)
          ? String(s.seed_vc_diffusion_steps)
          : '';
      enableFlashsr48k = Boolean(s.enable_flashsr_48k);
      enableAcousticTransfer = Boolean(s.enable_acoustic_transfer);
      enablePerClusterUnknownDonor = Boolean(s.enable_per_cluster_unknown_donor);
      enableBroadcastMix = Boolean(s.enable_broadcast_mix);
      unknownAutoFallbackThresholdPct =
        typeof s.unknown_auto_fallback_threshold_pct === 'number' &&
        Number.isFinite(s.unknown_auto_fallback_threshold_pct)
          ? String(s.unknown_auto_fallback_threshold_pct)
          : '15';
      unknownFallbackStrategy =
        typeof s.unknown_fallback_strategy === 'string' ? s.unknown_fallback_strategy.trim() : '';
      defaultIntroOutroPolicy =
        typeof s.default_intro_outro_policy === 'string' ? s.default_intro_outro_policy.trim() : '';
      enableSegmentDbLookup = s.enable_segment_db_lookup !== false;

      // Software
      computeDevice = typeof s.compute_device === 'string' ? s.compute_device : '';
      allowCpuFallback = Boolean(s.allow_cpu_fallback);
      gpuMinVramDemucsMb = String(
        typeof s.gpu_min_vram_demucs_mb === 'number' ? s.gpu_min_vram_demucs_mb : 2500,
      );
      gpuMinVramWhisperMb = String(
        typeof s.gpu_min_vram_whisper_mb === 'number' ? s.gpu_min_vram_whisper_mb : 3500,
      );
      gpuMinVramDiarizeMb = String(
        typeof s.gpu_min_vram_diarize_mb === 'number' ? s.gpu_min_vram_diarize_mb : 1500,
      );
      gpuMinVramSeedvcMb = String(
        typeof s.gpu_min_vram_seedvc_mb === 'number' ? s.gpu_min_vram_seedvc_mb : 4000,
      );
      publishedScratchTtlHours =
        typeof s.published_scratch_ttl_hours === 'number' &&
        Number.isFinite(s.published_scratch_ttl_hours)
          ? String(s.published_scratch_ttl_hours)
          : '';
      publisherUrl = typeof s.publisher_url === 'string' ? s.publisher_url : '';
      flasharrUrl = typeof s.flasharr_url === 'string' ? s.flasharr_url : '';
      allowedMediaSubdirs =
        typeof s.allowed_media_subdirs === 'string' ? s.allowed_media_subdirs : '';
      mediaMountRoot = s.media_mount_root || '/mnt/media';
      canonicalMediaRoot = s.canonical_media_root || '/data/media';
      allowUnauthLan = Boolean(s.allow_unauth_lan);
    } catch (err) {
      error = formatDubbingApiError(err, 'Failed to load Dubarr settings.');
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (open) {
      void loadSettings();
    }
  });

  async function handleSave(e?: SubmitEvent) {
    e?.preventDefault();
    const rawThreshold = unknownAutoFallbackThresholdPct.trim();
    const parsedThreshold = rawThreshold === '' ? 15 : Number(rawThreshold);
    if (!Number.isFinite(parsedThreshold) || parsedThreshold < 0 || parsedThreshold > 100) {
      activeTab = 'dubbing';
      error = 'UNKNOWN auto-fallback threshold must be between 0 and 100.';
      return;
    }

    const seedVcSteps = seedVcDiffusionSteps.trim()
      ? parseNonNegativeInt(seedVcDiffusionSteps, 25)
      : undefined;
    if (seedVcSteps === null) {
      activeTab = 'dubbing';
      error = 'Seed-VC diffusion steps must be a non-negative integer.';
      return;
    }

    const demucsVram = parseNonNegativeInt(gpuMinVramDemucsMb, 2500);
    const whisperVram = parseNonNegativeInt(gpuMinVramWhisperMb, 3500);
    const diarizeVram = parseNonNegativeInt(gpuMinVramDiarizeMb, 1500);
    const seedvcVram = parseNonNegativeInt(gpuMinVramSeedvcMb, 4000);
    if (
      demucsVram === null ||
      whisperVram === null ||
      diarizeVram === null ||
      seedvcVram === null
    ) {
      activeTab = 'software';
      error = 'Minimum VRAM thresholds must be non-negative numbers (MiB).';
      return;
    }

    const scratchTtl = publishedScratchTtlHours.trim()
      ? parseNonNegativeInt(publishedScratchTtlHours, 24)
      : undefined;
    if (scratchTtl === null) {
      activeTab = 'software';
      error = 'Published scratch TTL must be a non-negative number of hours.';
      return;
    }

    saving = true;
    error = '';

    const payload: DubbingRuntimeSettingsUpdate = {
      // Providers
      ...(ttsProvider ? { tts_provider: ttsProvider } : {}),
      nine_router_url: nineRouterUrl.trim(),
      vibi_api_url: vibiApiUrl.trim(),
      ...(vibiSpendingMode ? { vibi_spending_mode: vibiSpendingMode } : {}),
      vibi_language_code: vibiLanguageCode.trim(),
      llm_provider: llmProvider || '9router',
      llm_base_url: llmBaseUrl.trim(),
      llm_task_models: { ...llmTaskModels },

      // Dubbing
      ...(elevenlabsDefaultModel ? { elevenlabs_default_model: elevenlabsDefaultModel } : {}),
      ...(defaultWhisperModel ? { default_whisper_model: defaultWhisperModel } : {}),
      ...(asrBackendPolicy ? { asr_backend_policy: asrBackendPolicy } : {}),
      ...(defaultVoiceMode ? { default_voice_mode: defaultVoiceMode } : {}),
      ...(defaultMixMode ? { default_mix_mode: defaultMixMode } : {}),
      default_enable_asr: defaultEnableAsr,
      default_enable_emotion_director: defaultEnableEmotionDirector,
      qc_asr_spot_check_enabled: qcAsrSpotCheckEnabled,
      ...(separationMode ? { separation_mode: separationMode } : {}),
      ...(speakerEncoderBackend ? { speaker_encoder_backend: speakerEncoderBackend } : {}),
      ...(preferredViAccent ? { preferred_vi_accent: preferredViAccent } : {}),
      enable_sensevoice_ser: enableSensevoiceSer,
      enable_seed_vc: enableSeedVc,
      ...(seedVcSteps !== undefined ? { seed_vc_diffusion_steps: seedVcSteps } : {}),
      enable_flashsr_48k: enableFlashsr48k,
      enable_acoustic_transfer: enableAcousticTransfer,
      enable_per_cluster_unknown_donor: enablePerClusterUnknownDonor,
      enable_broadcast_mix: enableBroadcastMix,
      unknown_auto_fallback_threshold_pct: parsedThreshold,
      ...(unknownFallbackStrategy ? { unknown_fallback_strategy: unknownFallbackStrategy } : {}),
      ...(defaultIntroOutroPolicy ? { default_intro_outro_policy: defaultIntroOutroPolicy } : {}),
      enable_segment_db_lookup: enableSegmentDbLookup,

      // Software
      ...(computeDevice ? { compute_device: computeDevice } : {}),
      allow_cpu_fallback: allowCpuFallback,
      gpu_min_vram_demucs_mb: demucsVram,
      gpu_min_vram_whisper_mb: whisperVram,
      gpu_min_vram_diarize_mb: diarizeVram,
      gpu_min_vram_seedvc_mb: seedvcVram,
      ...(scratchTtl !== undefined ? { published_scratch_ttl_hours: scratchTtl } : {}),
      publisher_url: publisherUrl.trim(),
      flasharr_url: flasharrUrl.trim(),
      allow_unauth_lan: allowUnauthLan,
    };

    const trimmedSubdirs = allowedMediaSubdirs.trim();
    if (trimmedSubdirs) {
      payload.allowed_media_subdirs = trimmedSubdirs;
    }

    // Secret updates: blank input keeps existing secret; explicit clear removes it.
    if (clearNineRouterApiKey) {
      payload.clear_nine_router_api_key = true;
    } else if (nineRouterApiKey.trim()) {
      payload.nine_router_api_key = nineRouterApiKey.trim();
    }
    if (clearVibiApiKey) {
      payload.clear_vibi_api_key = true;
    } else if (vibiApiKey.trim()) {
      payload.vibi_api_key = vibiApiKey.trim();
    }
    if (clearElevenlabsApiKey) {
      payload.clear_elevenlabs_api_key = true;
    } else if (elevenlabsApiKey.trim()) {
      payload.elevenlabs_api_key = elevenlabsApiKey.trim();
    }
    if (clearLlmApiKey) {
      payload.clear_llm_api_key = true;
    } else if (llmApiKey.trim()) {
      payload.llm_api_key = llmApiKey.trim();
    }

    try {
      const saved = await putRuntimeSettings(payload);
      mediaMountRoot = saved.media_mount_root || mediaMountRoot;
      canonicalMediaRoot = saved.canonical_media_root || canonicalMediaRoot;
      nineRouterApiKeyConfigured = Boolean(saved.nine_router_api_key_configured);
      vibiApiKeyConfigured = Boolean(saved.vibi_api_key_configured);
      elevenlabsApiKeyConfigured = Boolean(saved.elevenlabs_api_key_configured);
      llmApiKeyConfigured = Boolean(saved.llm_api_key_configured);
      resetSecretInputs();
      toasts.success('Dubarr settings saved and applied live.');
      onSaved?.();
      onClose();
    } catch (err) {
      error = formatDubbingApiError(err, 'Failed to save Dubarr settings.');
    } finally {
      saving = false;
    }
  }
</script>

<Modal {open} {onClose} maxWidth="720px" accent="var(--cui-primary)" ariaLabel="Dubarr Settings">
  {#snippet header()}
    <div class="rs-head">
      <span class="rs-head-icon" aria-hidden="true">
        <SlidersHorizontal size={18} />
      </span>
      <div>
        <h3 class="modal-title">Dubarr Settings</h3>
        <p class="modal-subtitle">
          Single source of truth for BYOK providers, live pipeline defaults, GPU guardrails, storage
          roots, and service URLs.
        </p>
      </div>
    </div>
    <button type="button" class="close-btn" aria-label="Close Dubarr settings" onclick={onClose}>
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <form id="dubarr-runtime-settings-form" class="rs-form" onsubmit={handleSave}>
    <div class="rs-tablist" role="tablist" aria-label="Dubarr settings sections">
      <TabIndicator active={activeTab} />
      <button
        id="set-tab-providers"
        type="button"
        role="tab"
        class="rs-tab"
        aria-selected={activeTab === 'providers'}
        aria-controls="set-pane-providers"
        tabindex={activeTab === 'providers' ? 0 : -1}
        onclick={() => (activeTab = 'providers')}
      >
        <KeyRound size={14} aria-hidden="true" />
        <span class="rs-tab-label">
          <strong>Providers</strong>
          <small>BYOK &amp; TTS keys</small>
        </span>
      </button>
      <button
        id="set-tab-dubbing"
        type="button"
        role="tab"
        class="rs-tab"
        aria-selected={activeTab === 'dubbing'}
        aria-controls="set-pane-dubbing"
        tabindex={activeTab === 'dubbing' ? 0 : -1}
        onclick={() => (activeTab = 'dubbing')}
      >
        <SlidersHorizontal size={14} aria-hidden="true" />
        <span class="rs-tab-label">
          <strong>Dubbing</strong>
          <small>Models, ASR &amp; mix</small>
        </span>
      </button>
      <button
        id="set-tab-software"
        type="button"
        role="tab"
        class="rs-tab"
        aria-selected={activeTab === 'software'}
        aria-controls="set-pane-software"
        tabindex={activeTab === 'software' ? 0 : -1}
        onclick={() => (activeTab = 'software')}
      >
        <Cpu size={14} aria-hidden="true" />
        <span class="rs-tab-label">
          <strong>Software</strong>
          <small>GPU, storage &amp; URLs</small>
        </span>
      </button>
    </div>

    {#if error}
      <p class="rs-error" role="alert">{error}</p>
    {/if}

    {#if loading}
      <p class="rs-muted">Loading live Dubarr settings...</p>
    {:else}
      <!-- Providers pane (BYOK) -->
      <div
        id="set-pane-providers"
        class="rs-pane"
        role="tabpanel"
        aria-labelledby="set-tab-providers"
        hidden={activeTab !== 'providers'}
      >
        <div class="rs-group">
          <div class="rs-group-head-row">
            <div>
              <h4 class="rs-group-title">Active TTS Provider</h4>
              <p class="rs-group-sub">
                Choices are discovered dynamically from Dubarr capabilities. Leave secret inputs
                blank to keep existing keys.
              </p>
            </div>
            <div class="rs-action-row">
              <Button
                variant="ghost"
                size="sm"
                loading={ttsFetchingModels}
                onclick={() => void handleFetchTtsModels()}
              >
                <RefreshCw size={13} aria-hidden="true" /> Fetch Models
              </Button>
              <Button
                variant="secondary"
                size="sm"
                loading={ttsTesting}
                onclick={() => void handleTestTtsConnection()}
              >
                <Wifi size={13} aria-hidden="true" /> Test Connection
              </Button>
            </div>
          </div>
          <div class="rs-field">
            <span class="rs-label">TTS Provider</span>
            <LucianSelect
              id="sel-set-tts-provider"
              ariaLabel="TTS Provider"
              options={ttsProviderOptions}
              bind:value={ttsProvider}
            />
          </div>
          {#if ttsStatusMsg}
            <p class={ttsStatusOk ? 'rs-status-ok' : 'rs-status-err'} role="status">
              {ttsStatusMsg}
            </p>
          {/if}
        </div>

        <div class="rs-group">
          <div class="rs-group-head-row">
            <div>
              <h4 class="rs-group-title">9Router TTS Credentials</h4>
              <p class="rs-group-sub">Unified TTS gateway URL and API key.</p>
            </div>
            {#if nineRouterApiKeyConfigured}
              <Badge tone="success" size="xs">Key Configured</Badge>
            {/if}
          </div>
          <div class="rs-grid">
            <label class="rs-field rs-full" for="set-nine-router-url">
              <span class="rs-label">9Router URL</span>
              <input
                id="set-nine-router-url"
                class="inset-input rs-input"
                type="url"
                placeholder="http://192.168.1.200:20128/v1"
                bind:value={nineRouterUrl}
              />
            </label>
            <label class="rs-field rs-full" for="set-nine-router-key">
              <span class="rs-label">9Router API Key</span>
              <div class="rs-secret-row">
                <input
                  id="set-nine-router-key"
                  class="inset-input rs-input"
                  type="password"
                  autocomplete="new-password"
                  disabled={clearNineRouterApiKey}
                  placeholder={nineRouterApiKeyConfigured
                    ? 'Leave blank to keep stored key'
                    : 'Enter 9Router API key'}
                  bind:value={nineRouterApiKey}
                />
                {#if nineRouterApiKeyConfigured}
                  <Button
                    variant={clearNineRouterApiKey ? 'danger' : 'ghost'}
                    size="sm"
                    onclick={() => {
                      clearNineRouterApiKey = !clearNineRouterApiKey;
                      if (clearNineRouterApiKey) nineRouterApiKey = '';
                    }}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                    {clearNineRouterApiKey ? 'Will Clear' : 'Clear'}
                  </Button>
                {/if}
              </div>
            </label>
          </div>
        </div>

        <div class="rs-group">
          <div class="rs-group-head-row">
            <div>
              <h4 class="rs-group-title">Vibi Direct</h4>
              <p class="rs-group-sub">Direct Vibi endpoint, spending mode, language, and key.</p>
            </div>
            {#if vibiApiKeyConfigured}
              <Badge tone="success" size="xs">Key Configured</Badge>
            {/if}
          </div>
          <div class="rs-grid">
            <label class="rs-field rs-full" for="set-vibi-url">
              <span class="rs-label">Vibi API URL</span>
              <input
                id="set-vibi-url"
                class="inset-input rs-input"
                type="url"
                placeholder="https://api.vibi.example/v1"
                bind:value={vibiApiUrl}
              />
            </label>
            <div class="rs-field">
              <span class="rs-label">Vibi Spending Mode</span>
              <LucianSelect
                id="sel-set-vibi-spending"
                ariaLabel="Vibi Spending Mode"
                options={vibiSpendingModeOptions}
                bind:value={vibiSpendingMode}
              />
            </div>
            <label class="rs-field" for="set-vibi-lang">
              <span class="rs-label">Vibi Language Code</span>
              <input
                id="set-vibi-lang"
                class="inset-input rs-input"
                type="text"
                placeholder="vi"
                bind:value={vibiLanguageCode}
              />
            </label>
            <label class="rs-field rs-full" for="set-vibi-key">
              <span class="rs-label">Vibi API Key</span>
              <div class="rs-secret-row">
                <input
                  id="set-vibi-key"
                  class="inset-input rs-input"
                  type="password"
                  autocomplete="new-password"
                  disabled={clearVibiApiKey}
                  placeholder={vibiApiKeyConfigured
                    ? 'Leave blank to keep stored key'
                    : 'Enter Vibi API key'}
                  bind:value={vibiApiKey}
                />
                {#if vibiApiKeyConfigured}
                  <Button
                    variant={clearVibiApiKey ? 'danger' : 'ghost'}
                    size="sm"
                    onclick={() => {
                      clearVibiApiKey = !clearVibiApiKey;
                      if (clearVibiApiKey) vibiApiKey = '';
                    }}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                    {clearVibiApiKey ? 'Will Clear' : 'Clear'}
                  </Button>
                {/if}
              </div>
            </label>
          </div>
        </div>

        <div class="rs-group">
          <div class="rs-group-head-row">
            <div>
              <h4 class="rs-group-title">ElevenLabs</h4>
              <p class="rs-group-sub">Direct ElevenLabs API key for native TTS models.</p>
            </div>
            {#if elevenlabsApiKeyConfigured}
              <Badge tone="success" size="xs">Key Configured</Badge>
            {/if}
          </div>
          <label class="rs-field" for="set-elevenlabs-key">
            <span class="rs-label">ElevenLabs API Key</span>
            <div class="rs-secret-row">
              <input
                id="set-elevenlabs-key"
                class="inset-input rs-input"
                type="password"
                autocomplete="new-password"
                disabled={clearElevenlabsApiKey}
                placeholder={elevenlabsApiKeyConfigured
                  ? 'Leave blank to keep stored key'
                  : 'Enter ElevenLabs API key'}
                bind:value={elevenlabsApiKey}
              />
              {#if elevenlabsApiKeyConfigured}
                <Button
                  variant={clearElevenlabsApiKey ? 'danger' : 'ghost'}
                  size="sm"
                  onclick={() => {
                    clearElevenlabsApiKey = !clearElevenlabsApiKey;
                    if (clearElevenlabsApiKey) elevenlabsApiKey = '';
                  }}
                >
                  <Trash2 size={14} aria-hidden="true" />
                  {clearElevenlabsApiKey ? 'Will Clear' : 'Clear'}
                </Button>
              {/if}
            </div>
          </label>
        </div>
        <div class="rs-group" aria-label="Independent LLM Provider">
          <div class="rs-group-head-row">
            <div>
              <h4 class="rs-group-title">Independent LLM Provider</h4>
              <p class="rs-group-sub">
                Separate LLM backend for Series Bible, attribution, translation, VLM scene
                pragmatics, and QC routing.
              </p>
            </div>
            <div class="rs-action-row">
              {#if llmApiKeyConfigured}
                <Badge tone="success" size="xs">Key Configured</Badge>
              {/if}
              <Button
                variant="ghost"
                size="sm"
                loading={llmFetchingModels}
                onclick={() => void handleFetchLlmModels(true)}
              >
                <RefreshCw size={13} aria-hidden="true" /> Fetch Models
              </Button>
              <Button
                variant="secondary"
                size="sm"
                loading={llmTesting}
                onclick={() => void handleTestLlmConnection()}
              >
                <Wifi size={13} aria-hidden="true" /> Test Connection
              </Button>
            </div>
          </div>
          <div class="rs-grid">
            <div class="rs-field">
              <span class="rs-label">LLM Provider</span>
              <LucianSelect
                id="sel-set-llm-provider"
                ariaLabel="LLM Provider"
                options={llmProviderOptions}
                bind:value={llmProvider}
              />
            </div>
            <label class="rs-field" for="set-llm-base-url">
              <span class="rs-label">LLM Base URL</span>
              <input
                id="set-llm-base-url"
                class="inset-input rs-input"
                type="url"
                placeholder="http://192.168.1.200:20128/v1"
                bind:value={llmBaseUrl}
              />
            </label>
            <label class="rs-field rs-full" for="set-llm-api-key">
              <span class="rs-label">LLM API Key</span>
              <div class="rs-secret-row">
                <input
                  id="set-llm-api-key"
                  class="inset-input rs-input"
                  type="password"
                  autocomplete="new-password"
                  disabled={clearLlmApiKey}
                  placeholder={llmApiKeyConfigured
                    ? 'Leave blank to keep stored key'
                    : 'Enter LLM API key'}
                  bind:value={llmApiKey}
                />
                {#if llmApiKeyConfigured}
                  <Button
                    variant={clearLlmApiKey ? 'danger' : 'ghost'}
                    size="sm"
                    onclick={() => {
                      clearLlmApiKey = !clearLlmApiKey;
                      if (clearLlmApiKey) llmApiKey = '';
                    }}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                    {clearLlmApiKey ? 'Will Clear' : 'Clear'}
                  </Button>
                {/if}
              </div>
            </label>
          </div>
          {#if llmStatusMsg}
            <p class={llmStatusOk ? 'rs-status-ok' : 'rs-status-err'} role="status">
              {llmStatusMsg}
            </p>
          {/if}
        </div>

        <div class="rs-group" aria-label="6-Group LLM Task Model Routing">
          <div class="rs-group-head-row">
            <div>
              <h4 class="rs-group-title">6-Group LLM Task Model Routing</h4>
              <p class="rs-group-sub">
                Embedding models are hidden automatically. VLM Scene Pragmatics defaults to
                Standard (75s timeout).
              </p>
            </div>
            <div class="rs-action-row">
              <Button variant="ghost" size="sm" onclick={() => applyLlmPreset('studio_hybrid')}>
                Studio Hybrid
              </Button>
              <Button variant="ghost" size="sm" onclick={() => applyLlmPreset('all_standard')}>
                All Standard
              </Button>
              <Button variant="ghost" size="sm" onclick={() => applyLlmPreset('economy')}>
                Economy
              </Button>
            </div>
          </div>
          <div class="rs-grid">
            {#each LLM_TASK_GROUPS as group (group.key)}
              <div class="rs-field">
                <span class="rs-label">{group.label}</span>
                <LucianSelect
                  id="sel-set-llm-task-{group.key}"
                  ariaLabel={group.label}
                  options={buildLlmTaskModelOptions(
                    group.key,
                    llmModels,
                    llmTaskModels[group.key],
                  )}
                  bind:value={llmTaskModels[group.key]}
                />
                <small class="rs-help">{group.description}</small>
              </div>
            {/each}
          </div>
        </div>
      </div>

      <!-- Dubbing pane -->
      <div
        id="set-pane-dubbing"
        class="rs-pane"
        role="tabpanel"
        aria-labelledby="set-tab-dubbing"
        hidden={activeTab !== 'dubbing'}
      >
        <div class="rs-group">
          <div class="rs-group-head">
            <h4 class="rs-group-title">Default Pipeline Preset</h4>
            <p class="rs-group-sub">
              Inherited by new manual jobs, API calls, and Flasharr auto-dub webhooks. Model list
              and credit multipliers are loaded live from Dubarr.
            </p>
          </div>
          <div class="rs-grid">
            <div class="rs-field">
              <span class="rs-label">Default TTS Model</span>
              <LucianSelect
                id="sel-set-default-model"
                ariaLabel="Default TTS Model"
                options={ttsModelOptions}
                bind:value={elevenlabsDefaultModel}
              />
            </div>
            <div class="rs-field">
              <span class="rs-label">Default Whisper Model</span>
              <LucianSelect
                id="sel-set-whisper-model"
                ariaLabel="Default Whisper Model"
                options={whisperModelOptions}
                bind:value={defaultWhisperModel}
              />
            </div>
            <div class="rs-field">
              <span class="rs-label">Default Voice Mode</span>
              <LucianSelect
                id="sel-set-voice-mode"
                ariaLabel="Default Voice Mode"
                options={voiceModeOptions}
                bind:value={defaultVoiceMode}
              />
            </div>
            <div class="rs-field">
              <span class="rs-label">Default Audio Mix</span>
              <LucianSelect
                id="sel-set-mix-mode"
                ariaLabel="Default Audio Mix"
                options={mixModeOptions}
                bind:value={defaultMixMode}
              />
            </div>
            <div class="rs-field rs-full">
              <span class="rs-label">ASR Backend Policy</span>
              <LucianSelect
                id="sel-set-asr-policy"
                ariaLabel="ASR Backend Policy"
                options={asrBackendPolicyOptions}
                bind:value={asrBackendPolicy}
              />
            </div>
          </div>
        </div>

        <div class="rs-group">
          <div class="rs-group-head">
            <h4 class="rs-group-title">V6.1 Audio, Diarization &amp; Mix</h4>
            <p class="rs-group-sub">
              Configure separation, speaker encoding, Vietnamese accent preference, SER, donor
              cloning, and broadcast loudness normalization.
            </p>
          </div>
          <div class="rs-grid">
            <div class="rs-field">
              <span class="rs-label">Separation Mode</span>
              <LucianSelect
                id="sel-set-separation-mode"
                ariaLabel="Separation Mode"
                options={separationModeOptions}
                bind:value={separationMode}
              />
            </div>
            <div class="rs-field">
              <span class="rs-label">Speaker Encoder Backend</span>
              <LucianSelect
                id="sel-set-speaker-encoder"
                ariaLabel="Speaker Encoder Backend"
                options={speakerEncoderOptions}
                bind:value={speakerEncoderBackend}
              />
            </div>
            <div class="rs-field rs-full">
              <span class="rs-label">Preferred Vietnamese Accent</span>
              <LucianSelect
                id="sel-set-vi-accent"
                ariaLabel="Preferred Vietnamese Accent"
                options={viAccentOptions}
                bind:value={preferredViAccent}
              />
            </div>
          </div>
          <div class="rs-switches">
            <LucianSwitch
              id="sw-set-sensevoice-ser"
              bind:checked={enableSensevoiceSer}
              label="SenseVoice Emotion Recognition (enable_sensevoice_ser)"
              offText="Skip acoustic emotion detection"
              onText="Detect speech emotion cues for expressive dubbing"
            />
            <LucianSwitch
              id="sw-set-unknown-donor"
              bind:checked={enablePerClusterUnknownDonor}
              label="Per-Cluster UNKNOWN Donor (enable_per_cluster_unknown_donor)"
              offText="Use single global fallback voice"
              onText="Assign per-cluster acoustic donor for UNKNOWN speakers"
            />
            <LucianSwitch
              id="sw-set-broadcast-mix"
              bind:checked={enableBroadcastMix}
              label="Broadcast Mix Normalization (enable_broadcast_mix)"
              offText="Standard residual ducking mix"
              onText="Apply broadcast loudness and dynamics target"
            />
          </div>
        </div>

        <div class="rs-group" aria-label="Experimental Post-Processing (Off by Default)">
          <div class="rs-group-head-row">
            <div>
              <h4 class="rs-group-title">
                <span class="rs-inline-icon">
                  <FlaskConical size={14} aria-hidden="true" />
                  Experimental Post-Processing (Off by Default)
                </span>
              </h4>
              <p class="rs-group-sub">
                Disabled by default on Dubarr v6.2.0 to preserve clean native Vietnamese accents.
              </p>
            </div>
            <Badge tone="warning" size="xs">Experimental</Badge>
          </div>
          <div class="rs-switches">
            <LucianSwitch
              id="sw-set-seed-vc"
              bind:checked={enableSeedVc}
              label="Seed-VC Voice Conversion (enable_seed_vc)"
              offText="Off (recommended — preserves clean accent)"
              onText="Convert synthesized speech timbre toward donor voice"
            />
            {#if enableSeedVc}
              <label class="rs-field" for="set-seed-vc-steps">
                <span class="rs-label">Seed-VC Diffusion Steps</span>
                <input
                  id="set-seed-vc-steps"
                  class="inset-input tabular rs-input"
                  type="number"
                  min="0"
                  step="1"
                  placeholder="25"
                  bind:value={seedVcDiffusionSteps}
                />
              </label>
            {/if}
            <LucianSwitch
              id="sw-set-flashsr-48k"
              bind:checked={enableFlashsr48k}
              label="FlashSR 48 kHz Upsampling (enable_flashsr_48k)"
              offText="Off (standard output sample rate)"
              onText="Upsample synthesized voice clarity to 48 kHz"
            />
            <LucianSwitch
              id="sw-set-acoustic-transfer"
              bind:checked={enableAcousticTransfer}
              label="Acoustic Room Transfer (enable_acoustic_transfer)"
              offText="Off (direct studio stem mix)"
              onText="Blend dubbed voices into source room acoustics"
            />
          </div>
        </div>

        <div class="rs-group">
          <div class="rs-group-head">
            <h4 class="rs-group-title">Automation &amp; Quality Toggles</h4>
          </div>
          <div class="rs-switches">
            <LucianSwitch
              id="sw-set-default-asr"
              bind:checked={defaultEnableAsr}
              label="Default Whisper ASR Fallback (enable_asr)"
              offText="Jobs fail if no text subtitles found"
              onText="Auto-run Whisper on GPU for MiniUI, API & Flasharr"
            />
            <LucianSwitch
              id="sw-set-default-emotion"
              bind:checked={defaultEnableEmotionDirector}
              label="Default Emotion Director"
              offText="Plain Vietnamese translation"
              onText="Single-pass expressive [audio tags]"
            />
            <LucianSwitch
              id="sw-set-qc-asr"
              bind:checked={qcAsrSpotCheckEnabled}
              label="Post-Dub ASR Spot-Check QC"
              offText="Skip Vietnamese WER verification"
              onText="Verify sample dubbed cues for accuracy (warning-only)"
            />
          </div>
        </div>

        <div class="rs-group" aria-label="UNKNOWN Auto-Fallback Policy">
          <div class="rs-group-head">
            <h4 class="rs-group-title">UNKNOWN Speaker Hybrid Policy</h4>
            <p class="rs-group-sub">
              Auto-proceed to Phase B TTS when UNKNOWN rate stays at or below the threshold; pause
              with 1-click actions otherwise.
            </p>
          </div>
          <div class="rs-grid">
            <label class="rs-field" for="set-unknown-threshold-pct">
              <span class="rs-label">UNKNOWN Auto-Fallback Threshold (%)</span>
              <input
                id="set-unknown-threshold-pct"
                class="inset-input tabular rs-input"
                type="number"
                min="0"
                max="100"
                step="1"
                placeholder="15"
                bind:value={unknownAutoFallbackThresholdPct}
              />
              <small class="rs-help">0% = always pause; default 15%.</small>
            </label>
            <div class="rs-field">
              <span class="rs-label">UNKNOWN Fallback Strategy</span>
              <LucianSelect
                id="sel-set-unknown-strategy"
                ariaLabel="UNKNOWN Fallback Strategy"
                options={unknownStrategyOptions}
                bind:value={unknownFallbackStrategy}
              />
            </div>
          </div>
        </div>

        <div class="rs-group" aria-label="Intro / Outro Policy">
          <div class="rs-group-head">
            <h4 class="rs-group-title">Intro / Outro Policy</h4>
            <p class="rs-group-sub">
              Default segment skip behavior for TV episodes. Can be overridden per series or batch.
            </p>
          </div>
          <div class="rs-field">
            <span class="rs-label">Default Intro / Outro Policy</span>
            <LucianSelect
              id="sel-set-intro-outro-policy"
              ariaLabel="Default Intro / Outro Policy"
              options={introOutroPolicyOptions}
              bind:value={defaultIntroOutroPolicy}
            />
          </div>
          <LucianSwitch
            id="sw-set-segment-db-lookup"
            bind:checked={enableSegmentDbLookup}
            label="Segment DB Lookup (TheIntroDB v4 / IntroDB)"
            offText="Manual intro/outro windows only"
            onText="Auto-detect intro and outro timestamps from community DBs"
          />
        </div>
      </div>

      <!-- Software pane -->
      <div
        id="set-pane-software"
        class="rs-pane"
        role="tabpanel"
        aria-labelledby="set-tab-software"
        hidden={activeTab !== 'software'}
      >
        <div class="rs-group">
          <div class="rs-group-head">
            <h4 class="rs-group-title">Compute &amp; GPU Policy</h4>
            <p class="rs-group-sub">
              Compute modes are discovered dynamically from Dubarr capabilities. Keep CUDA strict on
              weak-CPU homelabs.
            </p>
          </div>
          <div class="rs-field">
            <span class="rs-label">Compute Device</span>
            <LucianSelect
              id="sel-set-compute-device"
              ariaLabel="Compute Device"
              options={computeDeviceOptions}
              bind:value={computeDevice}
            />
          </div>
          <LucianSwitch
            id="sw-set-cpu-fallback"
            bind:checked={allowCpuFallback}
            label="Allow CPU Fallback"
            offText="Strict GPU-only (homelab safe)"
            onText="Falls back to CPU when VRAM unavailable"
          />
          <div class="rs-vram-grid">
            <label class="rs-field" for="set-vram-demucs">
              <span class="rs-label">Demucs min VRAM (MiB)</span>
              <input
                id="set-vram-demucs"
                class="inset-input tabular rs-input"
                type="number"
                min="0"
                step="100"
                bind:value={gpuMinVramDemucsMb}
              />
            </label>
            <label class="rs-field" for="set-vram-whisper">
              <span class="rs-label">Whisper min VRAM (MiB)</span>
              <input
                id="set-vram-whisper"
                class="inset-input tabular rs-input"
                type="number"
                min="0"
                step="100"
                bind:value={gpuMinVramWhisperMb}
              />
            </label>
            <label class="rs-field" for="set-vram-diarize">
              <span class="rs-label">Diarize min VRAM (MiB)</span>
              <input
                id="set-vram-diarize"
                class="inset-input tabular rs-input"
                type="number"
                min="0"
                step="100"
                bind:value={gpuMinVramDiarizeMb}
              />
            </label>
            <label class="rs-field" for="set-vram-seedvc">
              <span class="rs-label">Seed-VC min VRAM (MiB)</span>
              <input
                id="set-vram-seedvc"
                class="inset-input tabular rs-input"
                type="number"
                min="0"
                step="100"
                bind:value={gpuMinVramSeedvcMb}
              />
            </label>
          </div>
        </div>

        <div class="rs-group">
          <div class="rs-group-head">
            <h4 class="rs-group-title">Storage &amp; Scratch Retention</h4>
          </div>
          <div class="rs-grid">
            <label class="rs-field" for="set-allowed-subdirs">
              <span class="rs-label">Allowed Media Subdirectories</span>
              <input
                id="set-allowed-subdirs"
                class="inset-input rs-input"
                type="text"
                placeholder="movies,tv"
                bind:value={allowedMediaSubdirs}
              />
              <small class="rs-help">Comma-separated folders, or * for any non-hidden folder.</small
              >
            </label>
            <label class="rs-field" for="set-scratch-ttl">
              <span class="rs-label">Published Scratch TTL (hours)</span>
              <input
                id="set-scratch-ttl"
                class="inset-input tabular rs-input"
                type="number"
                min="0"
                step="1"
                placeholder="24"
                bind:value={publishedScratchTtlHours}
              />
              <small class="rs-help">Retention window for scratch files after publish.</small>
            </label>
            <div class="rs-field">
              <span class="rs-label">Media Mount Root (read-only)</span>
              <code class="rs-ro-pill">{mediaMountRoot}</code>
            </div>
            <div class="rs-field">
              <span class="rs-label">Canonical Media Root (read-only)</span>
              <code class="rs-ro-pill">{canonicalMediaRoot}</code>
            </div>
          </div>
        </div>

        <div class="rs-group">
          <div class="rs-group-head">
            <h4 class="rs-group-title">Connected Service URLs</h4>
            <p class="rs-group-sub">
              Upstream endpoints Dubarr uses for media publishing and Flasharr callbacks.
            </p>
          </div>
          <div class="rs-grid">
            <label class="rs-field" for="set-publisher-url">
              <span class="rs-label">Publisher URL</span>
              <input
                id="set-publisher-url"
                class="inset-input rs-input"
                type="url"
                placeholder="http://192.168.1.112:8788"
                bind:value={publisherUrl}
              />
            </label>
            <label class="rs-field" for="set-flasharr-url">
              <span class="rs-label">Flasharr URL</span>
              <input
                id="set-flasharr-url"
                class="inset-input rs-input"
                type="url"
                placeholder="http://192.168.1.112:8686"
                bind:value={flasharrUrl}
              />
            </label>
          </div>
        </div>

        <div class="rs-group">
          <div class="rs-group-head-row">
            <div>
              <h4 class="rs-group-title">Network Security &amp; Appearance</h4>
              <p class="rs-group-sub">Control local LAN access and interface appearance.</p>
            </div>
            <Badge tone="neutral" size="xs">Obsidian Dark · Flasharr theme</Badge>
          </div>
          <LucianSwitch
            id="sw-set-unauth-lan"
            bind:checked={allowUnauthLan}
            label="Allow Unauthenticated LAN / Tailscale"
            offText="Require DUBBING_API_KEY on all requests"
            onText="Trusted LAN (192.168.1.x) & Tailscale (100.x) bypass"
          />
        </div>
      </div>
    {/if}
  </form>

  {#snippet footer()}
    <div class="rs-footer">
      <Button variant="ghost" size="sm" onclick={onClose}>Cancel</Button>
      <Button
        variant="primary"
        size="sm"
        type="submit"
        loading={saving}
        disabled={loading}
        onclick={() => {
          const form = document.getElementById(
            'dubarr-runtime-settings-form',
          ) as HTMLFormElement | null;
          form?.requestSubmit();
        }}
      >
        <Save size={14} aria-hidden="true" /> Save Settings
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .rs-head {
    display: flex;
    align-items: flex-start;
    gap: 0.75rem;
    min-width: 0;
  }

  .rs-head-icon {
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: var(--cui-radius-tag);
    display: grid;
    place-items: center;
    background: var(--cui-tone-primary-bg);
    border: 1px solid var(--cui-tone-primary-border);
    color: var(--cui-primary);
    margin-top: 1px;
  }

  .rs-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .rs-tablist {
    position: relative;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    padding: 4px;
    border-radius: var(--cui-control-radius);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .rs-tab {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 48px;
    padding: 8px 12px;
    border: 0;
    border-radius: var(--cui-radius-tag);
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  @media (hover: hover) {
    .rs-tab:not([aria-selected='true']):hover {
      color: var(--cui-text-primary);
      background: color-mix(in srgb, var(--cui-text-primary) 4%, transparent);
    }
  }

  .rs-tab[aria-selected='true'] {
    color: var(--cui-text-primary);
  }

  .rs-tab[aria-selected='true'] :global(svg) {
    color: var(--cui-primary);
  }

  .rs-tab:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 2px;
  }

  .rs-tab-label {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    line-height: 1.2;
    text-align: left;
  }

  .rs-tab-label strong {
    font-size: var(--cui-text-sm);
    font-weight: 700;
  }

  .rs-tab-label small {
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
  }

  .rs-pane {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    overflow: visible;
  }

  /* Keep dropdown clearance only on the Dubbing pane where the bottom control is a LucianSelect. */
  #set-pane-dubbing {
    padding-bottom: 136px;
  }

  #set-pane-providers,
  #set-pane-software {
    padding-bottom: var(--cui-space-xs);
  }

  .rs-pane[hidden] {
    display: none;
  }

  /* Render the chamfered Obsidian frame on ::before so LucianSelect dropdowns are never clipped. */
  .rs-group {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: 16px 18px;
    overflow: visible;
  }

  .rs-group::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 0;
    pointer-events: none;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    clip-path: var(--cui-chamfer-md);
  }

  .rs-group > * {
    position: relative;
    z-index: 1;
  }

  .rs-group:has(:global(.u031-wrap.is-open)),
  .rs-group:focus-within {
    z-index: 30;
  }

  .rs-group-head,
  .rs-group-head-row > div {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .rs-group-head-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .rs-group-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .rs-group-sub {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-tertiary);
  }

  .rs-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px 16px;
    align-items: start;
  }

  .rs-vram-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
    align-items: end;
  }

  .rs-vram-grid .rs-field {
    height: 100%;
    justify-content: space-between;
  }

  .rs-full {
    grid-column: 1 / -1;
  }

  .rs-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .rs-label {
    font: 600 0.7rem/1.3 var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }

  .rs-input {
    width: 100%;
    min-height: 44px;
    padding: 8px 12px;
    box-sizing: border-box;
    font-variant-numeric: tabular-nums;
  }

  .rs-secret-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .rs-secret-row .rs-input {
    flex: 1;
    min-width: 0;
  }

  .rs-ro-pill {
    display: flex;
    align-items: center;
    min-height: 42px;
    padding: 8px 12px;
    border-radius: var(--cui-radius-tag);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    color: var(--cui-primary);
    font: 600 var(--cui-text-xs)/1.35 var(--cui-font-mono);
    overflow-wrap: anywhere;
  }

  .rs-switches {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .rs-muted {
    margin: 0;
    padding: 12px 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .rs-help {
    font-size: 0.7rem;
    line-height: 1.4;
    color: var(--cui-text-tertiary);
  }

  .rs-error {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--cui-radius-tag);
    border: 1px solid var(--cui-tone-danger-border);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
    font-size: var(--cui-text-xs);
  }

  .rs-action-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .rs-inline-icon {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .rs-status-ok {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-success);
  }

  .rs-status-err {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-tone-danger-fg);
  }

  .rs-footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  @media (max-width: 600px) {
    .rs-tablist {
      grid-template-columns: minmax(0, 1fr);
    }

    .rs-grid,
    .rs-vram-grid {
      grid-template-columns: minmax(0, 1fr);
    }

    .rs-group {
      padding: 14px;
    }

    .rs-tab {
      justify-content: flex-start;
      padding: 8px 12px;
      gap: 8px;
    }

    #set-pane-dubbing {
      padding-bottom: 152px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .rs-tab {
      transition: none;
    }
  }
</style>
