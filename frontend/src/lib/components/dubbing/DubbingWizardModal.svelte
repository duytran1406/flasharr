<script lang="ts">
  import './DubbingWizardModal.css';
  import { untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import {
    AlertTriangle,
    ArrowLeft,
    ArrowRight,
    Captions,
    Check,
    Film,
    HardDrive,
    Languages,
    Play,
    Settings2,
    SlidersHorizontal,
    X,
  } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import LucianSwitch from '$lib/components/ui/LucianSwitch.svelte';
  import {
    evolveDubbingTitle,
    fetchDubbingCapabilities,
    fetchDubbingHealth,
    fetchDubbingSettings,
    fetchDubbingTitleSubtitles,
    fetchDubbingVoices,
    formatDubbingApiError,
    generateClientRequestId,
    getRuntimeSettings,
    getSeriesBible,
    isDubbedStatus,
    planDubbingBatch,
    putSeriesBible,
    regenerateSeriesBible,
    wizardCasting,
    wizardInferGenre,
    wizardPreflight,
    type DubbingCapabilitiesResponse,
    type DubbingHandoverItemDto,
    type DubbingHealthResponse,
    type DubbingRuntimeSettings,
    type DubbingVoice,
    type IntroOutroPolicy,
    type OnItemErrorPolicy,
    type SeriesBibleCharacter,
    type TitleSubtitleArchiveItem,
    type UnknownFallbackStrategy,
    type WizardCastingCharacter,
    type WizardInferGenreResponse,
    type WizardPreflightItemResult,
  } from '$lib/api/dubbing';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import TitleBibleStatusPill from './TitleBibleStatusPill.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import { toasts } from '$lib/stores/toasts';
  import DubbingAdvancedSettingsModal from './DubbingAdvancedSettingsModal.svelte';
  import DubbingBibleStep from './DubbingBibleStep.svelte';
  import DubbingCastingGrid from './DubbingCastingGrid.svelte';
  import DubbingRuntimeSettingsModal from './DubbingRuntimeSettingsModal.svelte';
  import type { SeriesBibleCharacterDraft } from './DubbingVoicePicker.svelte';
  import LucianSubtitleWaterfall from './lucian/LucianSubtitleWaterfall.svelte';
  import LucianWizardShell from './lucian/LucianWizardShell.svelte';
  import {
    buildWizardCastingPayloadFromCredits,
    enrichCastingCharactersWithCredits,
    fetchTmdbCreditsForContext,
    fetchTmdbMetadataForContext,
    type WizardTmdbMetadata,
  } from './dubbingCastHelpers';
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
    findStyleGenrePreset,
    getStyleGenreCatalog,
    INTRO_POLICY_OPTIONS,
    ON_ITEM_ERROR_OPTIONS,
    parseEpisodeRange,
    PUBLISH_MODE_OPTIONS,
    resolveStyleGenrePresetId,
    type EngineOverrideValues,
    type PublishMode,
    type VoiceMode,
  } from './dubbingWizardHelpers';

  const WIZARD_STEPS = [
    { id: 'context', label: 'Context & Bible' },
    { id: 'subtitles', label: 'Subtitles' },
    { id: 'casting', label: 'Dub: Casting (Optional)' },
    { id: 'launch', label: 'Dub: Launch (Optional)' },
  ] as const;

  const uid = $props.id();

  // Bootstrap data (live from Dubarr + Flasharr)
  let runtimeSettings = $state<DubbingRuntimeSettings | null>(null);
  let capabilities = $state<DubbingCapabilitiesResponse | null>(null);
  let health = $state<DubbingHealthResponse | null>(null);
  let flasharrAutoDubEnabled = $state<boolean | null>(null);
  let bootstrapLoading = $state(false);
  let bootstrapError = $state('');

  // Preflight state
  let preflightLoading = $state(false);
  let preflightError = $state('');
  let preflightByPath = $state<Record<string, WizardPreflightItemResult>>({});
  let preflightScopeKey = $state<string | null>(null);
  let estimatedCredits = $state<number | null>(null);
  let estimatedGpuMinutes = $state<number | null>(null);
  let creditBalance = $state<number | null>(null);

  // Step & selection
  let stepIndex = $state(0);
  let selectedPaths = $state<Set<string>>(new Set());
  let userTouchedSelection = $state(false);
  let rangeInput = $state('');

  // Media & Subtitles
  let sourceAudioTrackId = $state<number | null>(null);
  let subtitleWaterfall = $state({
    prefer_sidecar_embedded: true,
    enable_flasharr_search: true,
    enable_asr_fallback: true,
  });
  let introPolicy = $state<IntroOutroPolicy>('dub_all');
  let enableSegmentDbLookup = $state(true);

  // Voice & Casting
  let voiceMode = $state<VoiceMode>('multi_voice');
  let accent = $state('auto');
  let savedMultiVoiceSeedVc = $state<boolean | null>(null);
  let defaultVoiceId = $state<string | null>(null);
  let origVocalDuckDb = $state(-14);
  let unknownFallbackStrategy = $state<UnknownFallbackStrategy>('recommended_voice');

  let voices = $state<DubbingVoice[]>([]);
  let voicesLoading = $state(false);
  let voicesError = $state('');
  let voicesLoaded = $state(false);

  let castingCharacters = $state<WizardCastingCharacter[]>([]);
  let castingLoading = $state(false);
  let castingError = $state('');
  let castingLoaded = $state(false);
  let hasSeriesMemory = $state(false);
  let preCastAssignments = $state<Record<string, string>>({});

  // Series Localization Bible
  let seriesBibleExists = $state(false);
  let seriesBibleFromCache = $state(false);
  let seriesBibleTokensUsed = $state<number | null>(null);
  let seriesBibleToneStyle = $state('');
  let seriesBibleGlossary = $state<Record<string, string>>({});
  let seriesBibleForbiddenTerms = $state<string[]>([]);
  let seriesBibleHonorificPairs = $state<Record<string, Record<string, string>>>({});
  let characterDrafts = $state<Record<string, SeriesBibleCharacterDraft>>({});
  let bibleSaving = $state(false);
  let bibleRegenerating = $state(false);
  let bibleEvolving = $state(false);
  let bibleStepLoaded = $state(false);
  let titleSubtitles = $state<TitleSubtitleArchiveItem[]>([]);

  // Output & Launch
  let publishMode = $state<PublishMode>('auto');
  let userTouchedPublishMode = $state(false);
  let exportViSrt = $state(true);
  let setViDefaultTrack = $state(false);
  let autoRefreshJellyfin = $state(true);
  let reviewInStudio = $state(false);
  let pauseAfterTranslate = $state(false);
  let approvedTranslationSrt = $state('');
  let forceOverwrite = $state(false);
  let onItemError = $state<OnItemErrorPolicy>('skip_and_retry_end');
  let launchMode = $state<'auto' | 'pause_review'>('auto');
  let launching = $state(false);
  let launchError = $state('');

  // Engine overrides (edited in separate Advanced Settings modal)
  let advancedModalOpen = $state(false);
  let tmdbMetadata = $state<WizardTmdbMetadata | null>(null);
  let styleCategoryId = $state('auto');
  let styleGenreReason = $state('');
  let userTouchedStyleGenre = $state(false);
  let userTouchedHonorificHint = $state(false);
  let engineDraft = $state<EngineOverrideValues>({
    model: 'eleven_v4',
    separation_mode: '3stem_roformer_bandit',
    mix_mode: 'broadcast_v5',
    asr_backend_policy: 'whisper_only',
    enable_seed_vc: false,
    enable_sensevoice_ser: false,
    enable_broadcast_mix: false,
    enable_flashsr_48k: false,
    enable_acoustic_transfer: false,
    enable_self_healing_qc: true,
    max_qc_retakes_per_job: 2,
    style_genre: 'auto',
    honorific_hint: '',
    export_stage_compare_mkv: false,
  });

  // Sub-modals (Subtitle Hub & Job Tracker are owned by +layout.svelte via dubbingStore.activeSurface)
  let globalDefaultsOpen = $state(false);
  let selectedSubtitleItemPath = $state<string | null>(null);

  let lastSessionRevision = -1;
  let lastSubtitleReturnRev = 0;

  const wizardSessionActive = $derived(dubbingStore.modalOpen && dubbingStore.uiMode !== 'tracker');
  const wizardModalVisible = $derived(dubbingStore.activeSurface === 'wizard');
  const context = $derived(dubbingStore.context);
  const items = $derived(context?.items ?? []);
  const isSingleItem = $derived(
    context?.scope === 'movie' || context?.scope === 'episode' || items.length === 1,
  );
  const singleItem = $derived(items[0] ?? null);
  const activeSubItem = $derived.by(() => {
    if (isSingleItem) return singleItem;
    if (selectedSubtitleItemPath) {
      const found = items.find((i) => i.canonical_path === selectedSubtitleItemPath);
      if (found) return found;
    }
    const missingVi = items.find((i) => {
      const pf = preflightByPath[i.canonical_path];
      return pf && !pf.has_vi_sub;
    });
    return missingVi ?? items[0] ?? null;
  });
  const resolvedBibleScopeKey = $derived(
    context ? deriveSeriesBibleScopeKey(context, preflightScopeKey) : null,
  );
  const seasonMissingViEpisodes = $derived(
    items
      .filter((item) => getEpisodeViSubStatus(item) === 'Missing')
      .map((item) => ({
        fileId: item.library_file_id,
        canonicalPath: item.canonical_path,
        season: item.season_number ?? null,
        episode: item.episode_number ?? null,
        label: item.label,
      })),
  );
  const singlePreflight = $derived(
    singleItem ? (preflightByPath[singleItem.canonical_path] ?? null) : null,
  );

  const defaults = $derived(deriveWizardDefaults(runtimeSettings, capabilities, health));
  const engineOptions = $derived(buildDynamicEngineOptions(capabilities, health, defaults));
  const engineDelta = $derived(buildEngineOverrideDelta(engineDraft, defaults.engine));
  const modifiedOverrideCount = $derived(countModifiedOverrides(engineDelta));
  const styleCatalog = $derived(getStyleGenreCatalog(capabilities));
  const styleCategoryOptions = $derived(buildStyleGenreCategoryOptions(styleCatalog));
  const stylePresetOptions = $derived(buildStyleGenrePresetOptions(styleCategoryId, styleCatalog));
  const activeStylePreset = $derived(findStyleGenrePreset(engineDraft.style_genre, styleCatalog));

  const singleAudioTracks = $derived.by(() => {
    if (singleItem?.audio_tracks?.length) return singleItem.audio_tracks;
    if (singlePreflight?.audio_tracks?.length) return singlePreflight.audio_tracks;
    return [];
  });

  const singleAudioTrackOptions = $derived(
    singleAudioTracks.map((track) => {
      const ch = (track as { channels?: number | null }).channels;
      const badge51 = typeof ch === 'number' && ch >= 6 ? ' · 5.1' : '';
      return {
        value: String(track.index),
        label: `#${track.index} · ${track.language || 'Unknown'} · ${track.codec || 'audio'}${badge51}`,
        sub: track.title || undefined,
      };
    }),
  );

  const singleSubtitleTracks = $derived.by(() => {
    if (singleItem?.subtitle_tracks?.length) return singleItem.subtitle_tracks;
    if (singlePreflight?.embedded_subtitles?.length) return singlePreflight.embedded_subtitles;
    return [];
  });

  const hasHardlinkWarning = $derived.by(() => {
    if (isSingleItem) return (singlePreflight?.st_nlink ?? 1) > 1;
    return [...selectedPaths].some((p) => (preflightByPath[p]?.st_nlink ?? 1) > 1);
  });

  const activeSubtitleCount = $derived(
    Number(subtitleWaterfall.prefer_sidecar_embedded) +
      Number(subtitleWaterfall.enable_flasharr_search) +
      Number(subtitleWaterfall.enable_asr_fallback),
  );
  const canAdvanceFromStep0 = $derived(
    (isSingleItem || selectedPaths.size > 0) && activeSubtitleCount >= 1,
  );
  const canLaunch = $derived(
    !launching &&
      !dubbingStore.expanding &&
      items.length > 0 &&
      (isSingleItem || selectedPaths.size > 0) &&
      activeSubtitleCount >= 1,
  );

  const scopeLabel = $derived.by(() => {
    switch (context?.scope) {
      case 'movie':
        return 'Movie';
      case 'episode':
        return 'Episode';
      case 'season':
        return 'Season';
      case 'series':
        return 'Series';
      case 'collection':
        return 'Collection';
      default:
        return 'Media';
    }
  });

  const pauseReviewLabel = $derived.by(() => {
    if (!isSingleItem) return 'Pause after Episode 1';
    return context?.scope === 'movie' ? 'Pause before TTS' : 'Pause before TTS';
  });

  const canSwitchToSeason = $derived(
    context?.scope === 'episode' &&
      Boolean(singleItem?.library_series_id) &&
      singleItem?.season_number != null,
  );

  function applyDefaults(nextDefaults: ReturnType<typeof deriveWizardDefaults>) {
    voiceMode = nextDefaults.voiceMode;
    accent = nextDefaults.accent;
    introPolicy = nextDefaults.introPolicy;
    enableSegmentDbLookup = nextDefaults.enableSegmentDbLookup;
    unknownFallbackStrategy = nextDefaults.unknownFallbackStrategy;
    engineDraft = { ...nextDefaults.engine };
    if (!userTouchedStyleGenre) {
      styleCategoryId = deriveStyleGenreCategoryId(nextDefaults.engine.style_genre, styleCatalog);
    }
    savedMultiVoiceSeedVc = null;
  }

  function applyGenreRecommendation(
    rec: WizardInferGenreResponse | string | null | undefined,
  ) {
    if (!rec || userTouchedStyleGenre) return;
    if (typeof rec === 'string') {
      const resolvedId = resolveStyleGenrePresetId(rec, styleCatalog);
      const preset = findStyleGenrePreset(resolvedId, styleCatalog);
      styleCategoryId = preset?.category_id ?? deriveStyleGenreCategoryId(resolvedId, styleCatalog);
      engineDraft = {
        ...engineDraft,
        style_genre: resolvedId,
        ...(!userTouchedHonorificHint && preset?.default_honorific_hint
          ? { honorific_hint: preset.default_honorific_hint }
          : {}),
      };
      return;
    }
    const rawPreset = rec.preset_id || (typeof rec.style_genre === 'string' ? rec.style_genre : '');
    const resolvedId = resolveStyleGenrePresetId(rawPreset, styleCatalog);
    const preset = findStyleGenrePreset(resolvedId, styleCatalog);
    const nextCat =
      (typeof rec.category_id === 'string' && rec.category_id.trim()) ||
      preset?.category_id ||
      deriveStyleGenreCategoryId(resolvedId, styleCatalog);
    styleCategoryId = nextCat || 'auto';
    if (typeof rec.confidence_reason === 'string' && rec.confidence_reason.trim()) {
      styleGenreReason = rec.confidence_reason.trim();
    }
    const hint =
      (typeof rec.default_honorific_hint === 'string' && rec.default_honorific_hint.trim()) ||
      preset?.default_honorific_hint ||
      '';
    engineDraft = {
      ...engineDraft,
      style_genre: resolvedId,
      ...(!userTouchedHonorificHint && hint ? { honorific_hint: hint } : {}),
    };
  }

  function handleStyleCategoryChange(nextCategoryId: string) {
    userTouchedStyleGenre = true;
    styleCategoryId = nextCategoryId;
    styleGenreReason = '';
    if (nextCategoryId === 'auto') {
      engineDraft = { ...engineDraft, style_genre: 'auto' };
      return;
    }
    const matching = styleCatalog.presets.filter((p) => p.category_id === nextCategoryId);
    const currentMatches = matching.some((p) => p.id === engineDraft.style_genre);
    if (!currentMatches && matching[0]) {
      userTouchedHonorificHint = false;
      engineDraft = {
        ...engineDraft,
        style_genre: matching[0].id,
        honorific_hint: matching[0].default_honorific_hint ?? '',
      };
    }
  }

  function handleStylePresetChange(nextPresetId: string) {
    userTouchedStyleGenre = true;
    styleGenreReason = '';
    if (nextPresetId === 'auto') {
      styleCategoryId = 'auto';
      engineDraft = { ...engineDraft, style_genre: 'auto' };
      return;
    }
    const preset = findStyleGenrePreset(nextPresetId, styleCatalog);
    if (preset) {
      styleCategoryId = preset.category_id;
      userTouchedHonorificHint = false;
      engineDraft = {
        ...engineDraft,
        style_genre: preset.id,
        honorific_hint: preset.default_honorific_hint ?? '',
      };
    } else {
      engineDraft = { ...engineDraft, style_genre: nextPresetId };
    }
  }

  function resetAllSessionState() {
    stepIndex = 0;
    selectedPaths = new Set();
    userTouchedSelection = false;
    rangeInput = '';
    sourceAudioTrackId = null;
    subtitleWaterfall = {
      prefer_sidecar_embedded: true,
      enable_flasharr_search: true,
      enable_asr_fallback: true,
    };
    defaultVoiceId = null;
    origVocalDuckDb = -14;
    voices = [];
    voicesLoaded = false;
    voicesError = '';
    castingCharacters = [];
    castingLoaded = false;
    castingError = '';
    hasSeriesMemory = false;
    preCastAssignments = {};
    seriesBibleExists = false;
    seriesBibleFromCache = false;
    seriesBibleTokensUsed = null;
    seriesBibleToneStyle = '';
    seriesBibleGlossary = {};
    seriesBibleForbiddenTerms = [];
    seriesBibleHonorificPairs = {};
    characterDrafts = {};
    bibleSaving = false;
    bibleRegenerating = false;
    publishMode = 'auto';
    userTouchedPublishMode = false;
    exportViSrt = true;
    setViDefaultTrack = false;
    autoRefreshJellyfin = true;
    forceOverwrite = false;
    onItemError = 'skip_and_retry_end';
    launchMode = 'auto';
    launching = false;
    launchError = '';
    advancedModalOpen = false;
    tmdbMetadata = null;
    styleCategoryId = 'auto';
    styleGenreReason = '';
    userTouchedStyleGenre = false;
    userTouchedHonorificHint = false;
    preflightByPath = {};
    preflightScopeKey = null;
    preflightError = '';
    estimatedCredits = null;
    estimatedGpuMinutes = null;
    creditBalance = null;
    bootstrapError = '';
    globalDefaultsOpen = false;
    selectedSubtitleItemPath = null;
    savedMultiVoiceSeedVc = null;
  }

  async function runPreflight(
    lookupSegmentDb = enableSegmentDbLookup,
    sessionRev = lastSessionRevision,
  ) {
    const ctx = context;
    if (!ctx || ctx.items.length === 0) return;
    preflightLoading = true;
    preflightError = '';
    try {
      const bibleScopeKey = deriveSeriesBibleScopeKey(ctx, null);
      const res = await wizardPreflight({
        scope: ctx.scope,
        scope_key: bibleScopeKey || ctx.scope_ref,
        enable_segment_db_lookup: lookupSegmentDb,
        items: ctx.items.map((item) => ({
          path: item.canonical_path,
          label: item.label,
          media_type: item.media_type === 'movie' ? 'movie' : 'episode',
          library_series_id: item.library_series_id ?? undefined,
          library_movie_id: item.library_movie_id ?? undefined,
          library_file_id: item.library_file_id,
          tmdb_id: item.tmdb_id ?? undefined,
          tvdb_id: item.tvdb_id ?? undefined,
          imdb_id: item.imdb_id ?? undefined,
          season_number: item.season_number ?? undefined,
          episode_number: item.episode_number ?? undefined,
        })),
      });
      if (sessionRev !== lastSessionRevision) return;

      const nextMap: Record<string, WizardPreflightItemResult> = {};
      if (Array.isArray(res.items)) {
        for (const entry of res.items) {
          const key = entry.canonical_path || entry.path;
          if (key) nextMap[key] = entry;
        }
      }
      if (res.results && typeof res.results === 'object') {
        for (const [k, entry] of Object.entries(res.results)) {
          if (entry && typeof entry === 'object') {
            nextMap[entry.canonical_path || entry.path || k] = entry;
          }
        }
      }
      preflightByPath = nextMap;
      preflightScopeKey = res.scope_key ?? ctx.scope_ref;
      estimatedCredits =
        typeof res.estimated_total_credits === 'number' ? res.estimated_total_credits : null;
      estimatedGpuMinutes =
        typeof res.estimated_gpu_minutes === 'number' ? res.estimated_gpu_minutes : null;
      creditBalance = typeof res.credit_balance === 'number' ? res.credit_balance : null;

      if (!userTouchedPublishMode && res.recommended_publish_mode) {
        const rec = String(res.recommended_publish_mode).trim().toLowerCase();
        if (rec === 'sidecar_mka' || rec === 'remux_mkv' || rec === 'auto') {
          publishMode = rec;
        }
      }

      if (!isSingleItem && !userTouchedSelection) {
        const missing = ctx.items
          .filter((item) => !isDubbedStatus(nextMap[item.canonical_path]?.dub_status))
          .map((item) => item.canonical_path);
        selectedPaths = new Set(missing.length > 0 ? missing : ctx.items.map((i) => i.canonical_path));
      }

      if (isSingleItem && sourceAudioTrackId == null && singleAudioTracks.length > 0) {
        const recTrack = singleAudioTracks.find((t) =>
          Boolean((t as { recommended?: boolean }).recommended),
        );
        sourceAudioTrackId = recTrack ? recTrack.index : singleAudioTracks[0].index;
      }
    } catch (err) {
      if (sessionRev !== lastSessionRevision) return;
      preflightError = formatDubbingApiError(err, 'Could not inspect media metadata on Dubarr.');
    } finally {
      if (sessionRev === lastSessionRevision) preflightLoading = false;
    }
  }

  async function loadBootstrapData(sessionRev = lastSessionRevision) {
    bootstrapLoading = true;
    bootstrapError = '';
    try {
      const [rs, caps, hl, cfg] = await Promise.allSettled([
        getRuntimeSettings(),
        fetchDubbingCapabilities(),
        fetchDubbingHealth(),
        fetchDubbingSettings(),
      ]);
      if (sessionRev !== lastSessionRevision) return;

      runtimeSettings = rs.status === 'fulfilled' ? rs.value : null;
      capabilities = caps.status === 'fulfilled' ? caps.value : null;
      health = hl.status === 'fulfilled' ? hl.value : null;
      flasharrAutoDubEnabled = cfg.status === 'fulfilled' ? Boolean(cfg.value.auto_dub_enabled) : null;

      applyDefaults(deriveWizardDefaults(runtimeSettings, capabilities, health));

      if (rs.status === 'rejected' && caps.status === 'rejected') {
        bootstrapError = formatDubbingApiError(
          rs.reason,
          'Could not reach Dubarr to load live defaults.',
        );
      }

      const ctx = context;
      if (ctx && ctx.items.length > 0 && !userTouchedStyleGenre) {
        const meta = await fetchTmdbMetadataForContext(ctx);
        if (sessionRev !== lastSessionRevision) return;
        if (meta) tmdbMetadata = meta;
        try {
          const inferred = await wizardInferGenre({
            title: meta?.title || ctx.title,
            genres: meta?.genres.length ? meta.genres : undefined,
            original_language: meta?.original_language,
            origin_country: meta?.origin_country.length ? meta.origin_country : undefined,
            content_rating: meta?.content_rating,
            keywords: meta?.keywords.length ? meta.keywords : undefined,
            overview: meta?.overview,
          });
          if (sessionRev !== lastSessionRevision) return;
          applyGenreRecommendation(inferred);
        } catch {
          // Best-effort 0-token inference; user can pick manually in Step 3.
        }
      }
    } finally {
      if (sessionRev === lastSessionRevision) bootstrapLoading = false;
    }
  }

  async function loadVoicesOnDemand(force = false, sessionRev = lastSessionRevision) {
    if (voicesLoading || (voicesLoaded && !force)) return;
    voicesLoading = true;
    voicesError = '';
    try {
      const res = await fetchDubbingVoices({
        provider: defaults.activeTtsProvider || undefined,
        page: 1,
        page_size: 200,
        refresh: force || undefined,
      });
      if (sessionRev !== lastSessionRevision) return;
      voices = Array.isArray(res.voices) ? res.voices : [];
      voicesLoaded = true;
    } catch (err) {
      if (sessionRev !== lastSessionRevision) return;
      voicesError = formatDubbingApiError(err, 'Could not load voices from Dubarr.');
    } finally {
      if (sessionRev === lastSessionRevision) voicesLoading = false;
    }
  }

  function hydrateCharacterDrafts(list: WizardCastingCharacter[]) {
    const next: Record<string, SeriesBibleCharacterDraft> = {};
    for (const c of list) {
      next[c.character_id] = {
        localized_name: c.localized_name ?? '',
        pitch_shift:
          typeof c.pitch_shift === 'number' && Number.isFinite(c.pitch_shift) ? c.pitch_shift : 1.0,
        locked: Boolean(c.locked),
        voice_id: preCastAssignments[c.character_id] ?? c.voice_id ?? '',
        voice_name: c.voice_name ?? '',
      };
    }
    characterDrafts = next;
  }

  function applySeriesBibleRecord(
    bible:
      | {
          exists?: boolean;
          from_cache?: boolean;
          llm_tokens_used?: number;
          tone_style?: string | null;
          style_genre?: string | null;
          honorific_hint?: string | null;
          localized_characters?: SeriesBibleCharacter[];
          glossary_terms?: Record<string, string>;
          forbidden_terms?: string[];
          honorific_pairs?: Record<string, Record<string, string>>;
        }
      | null
      | undefined,
  ) {
    if (!bible) return;
    if (bible.exists === true) seriesBibleExists = true;
    if (bible.from_cache === true) seriesBibleFromCache = true;
    if (typeof bible.llm_tokens_used === 'number') seriesBibleTokensUsed = bible.llm_tokens_used;
    if (typeof bible.tone_style === 'string') seriesBibleToneStyle = bible.tone_style;
    if (
      !userTouchedStyleGenre &&
      typeof bible.style_genre === 'string' &&
      bible.style_genre.trim() &&
      bible.style_genre.trim() !== 'auto'
    ) {
      applyGenreRecommendation(bible.style_genre);
    }
    if (
      !userTouchedHonorificHint &&
      typeof bible.honorific_hint === 'string' &&
      bible.honorific_hint.trim()
    ) {
      engineDraft = { ...engineDraft, honorific_hint: bible.honorific_hint.trim() };
    }
    if (bible.glossary_terms && typeof bible.glossary_terms === 'object') {
      seriesBibleGlossary = { ...bible.glossary_terms };
    }
    if (Array.isArray(bible.forbidden_terms)) {
      seriesBibleForbiddenTerms = bible.forbidden_terms.filter((s) => typeof s === 'string');
    }
    if (bible.honorific_pairs && typeof bible.honorific_pairs === 'object') {
      seriesBibleHonorificPairs = { ...bible.honorific_pairs };
    }
  }

  async function loadCastingOnDemand(force = false, sessionRev = lastSessionRevision) {
    if (castingLoading || (castingLoaded && !force)) return;
    const ctx = context;
    if (!ctx) return;
    castingLoading = true;
    castingError = '';
    try {
      const first = ctx.items[0];
      const bibleScopeKey = deriveSeriesBibleScopeKey(ctx, preflightScopeKey);

      const [bibleResult, creditsResult, metaResult] = await Promise.allSettled([
        getSeriesBible(bibleScopeKey),
        fetchTmdbCreditsForContext(ctx),
        tmdbMetadata ? Promise.resolve(tmdbMetadata) : fetchTmdbMetadataForContext(ctx),
      ]);
      if (sessionRev !== lastSessionRevision) return;
      if (bibleResult.status === 'fulfilled' && bibleResult.value?.exists === true) {
        applySeriesBibleRecord(bibleResult.value);
        seriesBibleFromCache = true;
        seriesBibleTokensUsed = 0;
      }
      const meta =
        metaResult.status === 'fulfilled' && metaResult.value ? metaResult.value : tmdbMetadata;
      if (meta) tmdbMetadata = meta;
      const credits = creditsResult.status === 'fulfilled' ? creditsResult.value : null;
      const castPayload = buildWizardCastingPayloadFromCredits(credits);

      const res = await wizardCasting({
        scope_key: bibleScopeKey,
        media_type: first?.media_type === 'movie' ? 'movie' : 'episode',
        title: meta?.title || ctx.title,
        original_language: meta?.original_language,
        overview: meta?.overview,
        genres: meta?.genres.length ? meta.genres : undefined,
        origin_country: meta?.origin_country.length ? meta.origin_country : undefined,
        content_rating: meta?.content_rating,
        keywords: meta?.keywords.length ? meta.keywords : undefined,
        style_genre: engineDraft.style_genre || 'auto',
        honorific_hint: engineDraft.honorific_hint.trim() || undefined,
        preferred_vi_accent: accent || 'auto',
        scope_level: ctx.scope === 'season' ? 'season' : 'series',
        regenerate_bible: false,
        tmdb_id: first?.tmdb_id ?? undefined,
        tvdb_id: first?.tvdb_id ?? undefined,
        season_number: first?.season_number ?? undefined,
        episode_number: first?.episode_number ?? undefined,
        cast: castPayload.cast.length > 0 ? castPayload.cast : undefined,
        cast_images:
          Object.keys(castPayload.cast_images).length > 0 ? castPayload.cast_images : undefined,
      });
      if (sessionRev !== lastSessionRevision) return;

      const rawChars = Array.isArray(res.characters) ? res.characters : [];
      const chars = enrichCastingCharactersWithCredits(rawChars, credits);
      castingCharacters = chars;
      hasSeriesMemory = Boolean(res.has_series_memory ?? res.memory?.has_series_memory);
      if (res.recommended_genre_preset) {
        applyGenreRecommendation(res.recommended_genre_preset);
      } else if (res.recommended_sub_genre || res.recommended_category) {
        applyGenreRecommendation({
          category_id: res.recommended_category ?? undefined,
          preset_id: res.recommended_sub_genre ?? undefined,
          confidence_reason: res.confidence_reason ?? undefined,
        });
      }
      if (res.series_bible) {
        applySeriesBibleRecord(res.series_bible);
      }
      hydrateCharacterDrafts(chars);
      castingLoaded = true;
    } catch (err) {
      if (sessionRev !== lastSessionRevision) return;
      castingError = formatDubbingApiError(err, 'Could not load character roster.');
    } finally {
      if (sessionRev === lastSessionRevision) castingLoading = false;
    }
  }

  function handleCharacterDraftChange(charId: string, patch: Partial<SeriesBibleCharacterDraft>) {
    const existing = characterDrafts[charId] ?? {
      localized_name: '',
      pitch_shift: 1.0,
      locked: false,
      voice_id: '',
      voice_name: '',
    };
    characterDrafts = { ...characterDrafts, [charId]: { ...existing, ...patch } };
  }

  async function handleSaveSeriesBible() {
    const ctx = context;
    if (!ctx) return;
    const bibleScopeKey = deriveSeriesBibleScopeKey(ctx, preflightScopeKey);
    if (!bibleScopeKey) return;
    bibleSaving = true;
    try {
      const saved = await putSeriesBible(bibleScopeKey, {
        scope_level: ctx.scope === 'movie' ? 'movie' : 'series',
        title: ctx.title,
        tone_style: seriesBibleToneStyle,
        style_genre: engineDraft.style_genre || 'auto',
        honorific_hint: engineDraft.honorific_hint.trim() || undefined,
        localized_characters: castingCharacters.map((c) => {
          const d = characterDrafts[c.character_id];
          return {
            name: c.name || c.character_name,
            localized_name: d?.localized_name || c.localized_name || null,
            gender: c.gender ?? null,
            age_group: c.age_group ?? null,
            role: c.role ?? null,
            voice_id: d?.voice_id || preCastAssignments[c.character_id] || c.voice_id || null,
            voice_name: d?.voice_name || c.voice_name || null,
            pitch_shift: d?.pitch_shift ?? c.pitch_shift ?? 1.0,
            forbidden_terms: c.forbidden_terms ?? undefined,
            locked: d?.locked ?? Boolean(c.locked),
          };
        }),
        glossary_terms: seriesBibleGlossary,
        forbidden_terms: seriesBibleForbiddenTerms,
        honorific_pairs: seriesBibleHonorificPairs,
        locked_by_user: true,
        force_overwrite_locked: false,
      });
      applySeriesBibleRecord({ ...saved, exists: true });
      toasts.success('Series Localization Bible saved and locked for this series.');
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Failed to save Series Localization Bible.'));
    } finally {
      bibleSaving = false;
    }
  }

  async function handleRegenerateSeriesBible() {
    const ctx = context;
    if (!ctx) return;
    const bibleScopeKey = deriveSeriesBibleScopeKey(ctx, preflightScopeKey);
    if (!bibleScopeKey) return;
    bibleRegenerating = true;
    try {
      const regen = await regenerateSeriesBible(bibleScopeKey, {
        title: ctx.title,
        genres: tmdbMetadata?.genres.length ? tmdbMetadata.genres : undefined,
        overview: tmdbMetadata?.overview,
        style_genre: engineDraft.style_genre || 'auto',
        honorific_hint: engineDraft.honorific_hint.trim() || undefined,
        force_overwrite_locked: false,
      });
      applySeriesBibleRecord({ ...regen, exists: true });
      if (Array.isArray(regen.localized_characters)) {
        const byName = new Map(
          regen.localized_characters.map((c) => [(c.name || '').trim().toLowerCase(), c]),
        );
        const nextDrafts = { ...characterDrafts };
        for (const c of castingCharacters) {
          const existing = nextDrafts[c.character_id];
          if (existing?.locked) continue;
          const match = byName.get((c.name || c.character_name || '').trim().toLowerCase());
          if (!match) continue;
          nextDrafts[c.character_id] = {
            localized_name: match.localized_name ?? existing?.localized_name ?? '',
            pitch_shift:
              typeof match.pitch_shift === 'number'
                ? match.pitch_shift
                : (existing?.pitch_shift ?? 1.0),
            locked: Boolean(match.locked),
            voice_id: match.voice_id ?? existing?.voice_id ?? '',
            voice_name: match.voice_name ?? existing?.voice_name ?? '',
          };
        }
        characterDrafts = nextDrafts;
      }
      toasts.success('Regenerated AI draft (locked characters preserved).');
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Failed to regenerate Series Localization Bible.'));
    } finally {
      bibleRegenerating = false;
    }
  }

  function getEpisodeViSubStatus(
    item: DubbingHandoverItemDto,
  ): 'Sidecar' | 'Embedded' | 'Archived' | 'Missing' {
    const info = preflightByPath[item.canonical_path] as
      | (WizardPreflightItemResult & { has_vi_sidecar?: boolean; sidecar_vi?: boolean })
      | undefined;
    if (info?.has_vi_sidecar || info?.sidecar_vi) return 'Sidecar';
    const embedded = item.subtitle_tracks?.length
      ? item.subtitle_tracks
      : (info?.embedded_subtitles ?? []);
    const hasEmbeddedVi = embedded.some((t) =>
      ['vi', 'vie', 'vietnamese'].includes(String(t.language ?? '').trim().toLowerCase()),
    );
    if (hasEmbeddedVi) return 'Embedded';
    const epTag =
      item.season_number != null && item.episode_number != null
        ? `s${String(item.season_number).padStart(2, '0')}e${String(item.episode_number).padStart(2, '0')}`
        : null;
    if (
      epTag &&
      titleSubtitles.some(
        (s) =>
          String(s.lang ?? '').toLowerCase() === 'vi' &&
          String(s.episode_key ?? '').toLowerCase().includes(epTag),
      )
    ) {
      return 'Archived';
    }
    return 'Missing';
  }

  async function loadTitleSubtitlesContext() {
    const sk = resolvedBibleScopeKey;
    if (!sk) return;
    try {
      const res = await fetchDubbingTitleSubtitles(sk);
      titleSubtitles = Array.isArray(res.subtitles) ? res.subtitles : [];
    } catch {
      titleSubtitles = [];
    }
  }

  async function loadBibleForStep2(sessionRev = lastSessionRevision) {
    const ctx = context;
    if (!ctx) return;
    const sk = deriveSeriesBibleScopeKey(ctx, preflightScopeKey);
    if (!sk) return;
    const [bibleRes] = await Promise.allSettled([
      getSeriesBible(sk),
      loadTitleSubtitlesContext(),
    ]);
    if (sessionRev !== lastSessionRevision) return;

    if (bibleRes.status === 'fulfilled' && bibleRes.value?.exists === true) {
      // Decision #3 (existing title): 0-token cache immediately; user decides whether to click Evolve (+M new)
      applySeriesBibleRecord(bibleRes.value);
      seriesBibleFromCache = true;
      seriesBibleTokensUsed = 0;
      bibleStepLoaded = true;
      return;
    }

    // Decision #3 (new title): automatic Subtitle-First Init (local + Flasharr -> fallback TMDB)
    if (!bibleStepLoaded) {
      bibleStepLoaded = true;
      bibleEvolving = true;
      try {
        await evolveDubbingTitle(sk, {
          use_flasharr: true,
          include_approved_generated: true,
        });
        const refreshed = await getSeriesBible(sk);
        if (sessionRev === lastSessionRevision && refreshed?.exists) {
          applySeriesBibleRecord(refreshed);
        }
        await loadTitleSubtitlesContext();
      } catch {
        // Fallback to TMDB casting/bible init if no subtitles or Dubarr evolve unavailable
        void loadCastingOnDemand(false, sessionRev);
      } finally {
        if (sessionRev === lastSessionRevision) bibleEvolving = false;
      }
    }
  }

  async function handleEvolveSeriesBible() {
    const sk = resolvedBibleScopeKey;
    if (!sk || bibleEvolving) return;
    bibleEvolving = true;
    try {
      const res = await evolveDubbingTitle(sk, {
        use_flasharr: true,
        include_approved_generated: true,
      });
      if (res.cooldown_active) {
        toasts.info('Series Bible cooldown is currently active.');
      } else {
        toasts.success(`Evolved Series Bible (${res.mined_count ?? 0} VI episodes).`);
      }
      const refreshed = await getSeriesBible(sk);
      if (refreshed?.exists) applySeriesBibleRecord(refreshed);
      await loadTitleSubtitlesContext();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Failed to evolve Series Bible.'));
    } finally {
      bibleEvolving = false;
    }
  }

  function openSubtitleHandover(target?: DubbingHandoverItemDto | null) {
    const active = target ?? singleItem;
    dubbingStore.openSubtitleHub(
      {
        title: context?.title ?? 'Subtitles',
        fileId: active?.library_file_id ?? null,
        movieId: active?.library_movie_id ?? null,
        tmdbId: active?.tmdb_id ?? null,
        seriesId: active?.library_series_id ?? null,
        season: active?.season_number ?? null,
        episode: active?.episode_number ?? null,
        canonicalPath: active?.canonical_path ?? null,
        mediaType: active?.media_type ?? null,
        seasonMissingEpisodes: seasonMissingViEpisodes,
        hasFile: Boolean(active?.canonical_path),
      },
      { returnToWizard: true },
    );
  }

  // Auto-load Series Bible & genre context for Step 1 (Context & Bible) once scopeKey resolves.
  $effect(() => {
    const sk = resolvedBibleScopeKey;
    if (!wizardSessionActive || dubbingStore.expanding || !sk || bibleStepLoaded || castingLoading) {
      return;
    }
    const rev = lastSessionRevision;
    untrack(() => {
      void loadBibleForStep2(rev);
    });
  });

  // Decision #1: auto-refresh VI sub status & Bible pill when returning from Subtitle Hub.
  $effect(() => {
    const rev = dubbingStore.subtitleHubReturnRevision;
    if (rev > lastSubtitleReturnRev && wizardSessionActive) {
      lastSubtitleReturnRev = rev;
      untrack(() => {
        void Promise.allSettled([
          runPreflight(enableSegmentDbLookup),
          loadTitleSubtitlesContext(),
        ]);
      });
    }
  });

  // Full clean reset on every new sessionRevision.
  $effect(() => {
    const rev = dubbingStore.sessionRevision;
    if (!wizardSessionActive || dubbingStore.expanding || rev === lastSessionRevision) return;
    lastSessionRevision = rev;
    resetAllSessionState();
    bibleStepLoaded = false;
    titleSubtitles = [];

    if (context?.items?.length === 1 && context.items[0].audio_tracks?.length) {
      sourceAudioTrackId = context.items[0].audio_tracks[0].index;
    }
    if (context && context.items.length > 1) {
      selectedPaths = new Set(context.items.map((item) => item.canonical_path));
    }

    void Promise.allSettled([
      loadBootstrapData(rev),
      runPreflight(true, rev),
      loadTitleSubtitlesContext(),
    ]);
  });

  function goToStep(nextIndex: number) {
    const clamped = Math.max(0, Math.min(WIZARD_STEPS.length - 1, nextIndex));
    stepIndex = clamped;
    if (clamped === 0) {
      if (!bibleStepLoaded && !castingLoading) {
        void loadBibleForStep2();
      }
    } else if (clamped === 1) {
      void loadTitleSubtitlesContext();
      if (!selectedSubtitleItemPath && activeSubItem) {
        selectedSubtitleItemPath = activeSubItem.canonical_path;
      }
    } else if (clamped === 2) {
      void loadVoicesOnDemand(false);
      if (voiceMode === 'multi_voice') {
        void loadCastingOnDemand(false);
      }
    }
  }

  function handleVoiceModeChange(nextMode: VoiceMode) {
    if (nextMode === voiceMode) return;
    if (voiceMode === 'multi_voice' && nextMode === 'single_voice') {
      savedMultiVoiceSeedVc = engineDraft.enable_seed_vc;
      engineDraft = { ...engineDraft, enable_seed_vc: false };
    } else if (voiceMode === 'single_voice' && nextMode === 'multi_voice') {
      if (savedMultiVoiceSeedVc !== null) {
        engineDraft = { ...engineDraft, enable_seed_vc: savedMultiVoiceSeedVc };
        savedMultiVoiceSeedVc = null;
      }
    }
    voiceMode = nextMode;
    void loadVoicesOnDemand(false);
    if (nextMode === 'multi_voice') void loadCastingOnDemand(false);
  }

  function handleSegmentDbToggle(nextValue: boolean) {
    enableSegmentDbLookup = nextValue;
    void runPreflight(nextValue);
  }

  function handleSwitchToFullSeason() {
    if (!singleItem?.library_series_id || singleItem.season_number == null) return;
    const ref = buildSeasonScopeRef(singleItem.library_series_id, singleItem.season_number);
    void dubbingStore.openForScope(
      'season',
      ref,
      `${context?.title ?? 'Series'} — Season ${singleItem.season_number}`,
    );
  }

  function toggleItemSelection(path: string) {
    userTouchedSelection = true;
    const next = new SvelteSet(selectedPaths);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    selectedPaths = next;
  }

  function selectMissingVi() {
    userTouchedSelection = true;
    const missing = items
      .filter((item) => !isDubbedStatus(preflightByPath[item.canonical_path]?.dub_status))
      .map((item) => item.canonical_path);
    selectedPaths = new Set(missing);
  }

  function selectAllItems() {
    userTouchedSelection = true;
    selectedPaths = new Set(items.map((item) => item.canonical_path));
  }

  function clearSelection() {
    userTouchedSelection = true;
    selectedPaths = new Set();
  }

  function applyRangeSelection() {
    const indices = parseEpisodeRange(rangeInput, items.length);
    if (indices.length === 0) {
      toasts.warning('Enter a valid range such as 1-5 or 2,4,6.');
      return;
    }
    userTouchedSelection = true;
    selectedPaths = new Set(indices.map((i) => items[i].canonical_path));
  }

  async function handleLaunch() {
    if (!context || !canLaunch) return;
    launching = true;
    launchError = '';
    try {
      const payload = buildLaunchPayload({
        context,
        selectedPaths,
        clientRequestId: generateClientRequestId(context.scope_ref),
        isSingleItem,
        sourceAudioTrackId,
        subtitleWaterfall,
        introPolicy,
        enableSegmentDbLookup,
        voiceMode,
        accent,
        defaultVoiceId,
        origVocalDuckDb,
        preCastAssignments,
        unknownFallbackStrategy,
        publishMode,
        exportViSrt,
        setViDefaultTrack,
        autoRefreshJellyfin,
        reviewInStudio,
        pauseAfterTranslate,
        approvedTranslationSrt,
        forceOverwrite,
        onItemError,
        launchMode,
        engineDelta,
        defaults,
        styleGenre: engineDraft.style_genre,
        honorificHint: engineDraft.honorific_hint,
        preflightByPath,
      });

      const res = await planDubbingBatch(payload);
      const batchId =
        typeof res.batch_id === 'string'
          ? res.batch_id
          : typeof res.id === 'string'
            ? res.id
            : null;
      const jobs = Array.isArray(res.jobs) ? (res.jobs as Record<string, unknown>[]) : [];
      const firstJobId =
        jobs[0] && typeof jobs[0] === 'object'
          ? String(jobs[0].job_id ?? jobs[0].id ?? '').trim() || null
          : null;
      const launchTitle = context.title;

      dubbingStore.setActiveBatch(batchId, res);
      dubbingStore.closeModal();

      dubbingStore.trackBackgroundJob({
        jobId: firstJobId,
        batchId,
        title: launchTitle,
        status: String(res.status ?? 'queued'),
        onOpen: () => {
          if (firstJobId) void dubbingStore.openJobInspector(firstJobId);
          else dubbingStore.openTracker(res);
        },
      });
    } catch (err) {
      launchError = formatDubbingApiError(err, 'Could not start dubbing batch.');
    } finally {
      launching = false;
    }
  }
</script>

  <Modal
    open={wizardModalVisible}
    onClose={() => dubbingStore.closeModal()}
    size="xl"
    noPad
    accent="var(--cui-primary)"
    ariaLabel="Localization Setup"
  >
    {#snippet header()}
      <div class="dw-header">
        <div class="dw-title-row">
          <Languages size={17} class="dw-title-icon" aria-hidden="true" />
          <h2 class="dw-title">{context?.title ?? 'Localization'}</h2>
          <Badge tone="info" size="xs" mono>{scopeLabel}</Badge>
          {#if flasharrAutoDubEnabled !== null}
            <Badge tone={flasharrAutoDubEnabled ? 'success' : 'neutral'} size="xs">
              Auto-Dub: {flasharrAutoDubEnabled ? 'On' : 'Off'}
            </Badge>
          {/if}
          {#if canSwitchToSeason}
            <button type="button" class="dw-link-btn" onclick={handleSwitchToFullSeason}>
              Switch to Full Season
            </button>
          {/if}
        </div>

        <div class="dw-header-actions">
          <Button variant="ghost" size="sm" onclick={() => (globalDefaultsOpen = true)}>
            <Settings2 size={14} aria-hidden="true" />
            Global Defaults
          </Button>
          <button
            type="button"
            class="cui-icon-button"
            aria-label="Close"
            onclick={() => dubbingStore.closeModal()}
          >
            <X size={18} aria-hidden="true" />
          </button>
        </div>
      </div>
    {/snippet}

    <div class="dw-body">
      {#if dubbingStore.conflictingBatch}
        <div class="dw-conflict-banner" role="alert">
          <div class="dw-conflict-copy">
            <AlertTriangle size={15} aria-hidden="true" />
            <div>
              <strong>An active dubbing batch already exists for this media.</strong>
              <p>Jump straight to tracking it, or dismiss and start a new dub.</p>
            </div>
          </div>
          <div class="dw-conflict-actions">
            <Button variant="primary" size="sm" onclick={() => dubbingStore.trackConflictingBatch()}>
              Track active batch
            </Button>
            <Button variant="ghost" size="sm" onclick={() => dubbingStore.dismissConflictingBatch()}>
              Dismiss
            </Button>
          </div>
        </div>
      {/if}

      {#if bootstrapError}
        <div class="dw-alert is-warn" role="alert">
          <AlertTriangle size={14} aria-hidden="true" />
          <span>{bootstrapError}</span>
        </div>
      {/if}

      {#if dubbingStore.expanding}
        <div class="dw-empty">Loading media files from Flasharr library…</div>
      {:else if dubbingStore.expandError}
        <div class="dw-alert is-danger" role="alert">
          <AlertTriangle size={14} aria-hidden="true" />
          <span>{dubbingStore.expandError}</span>
        </div>
      {:else}
        <LucianWizardShell
          steps={[...WIZARD_STEPS]}
          current={stepIndex}
          frameless
          hideFooter
          ariaLabel="Localization wizard steps"
          canSelectStep={(idx) => idx === 0 || canAdvanceFromStep0}
          onstepchange={(idx) => goToStep(idx)}
        >
          <div class="dw-step-content">
            {#if stepIndex === 0}
              <!-- Step 1: Title Metadata Panel + Media & Lucian #411 Subtitle Waterfall -->
              <section class="dw-title-panel" aria-label="Title metadata">
                <div class="dw-poster-wrap">
                  {#if tmdbMetadata?.poster_url}
                    <img
                      src={tmdbMetadata.poster_url}
                      alt={tmdbMetadata.title || context?.title || 'Poster'}
                      class="dw-poster-img"
                      loading="lazy"
                    />
                  {:else}
                    <div class="dw-poster-fallback" aria-hidden="true">
                      <Film size={22} />
                    </div>
                  {/if}
                </div>

                <div class="dw-meta-body">
                  <div class="dw-meta-title-row">
                    <h3 class="dw-meta-title">
                      {tmdbMetadata?.title || context?.title || 'Media Title'}
                    </h3>
                    {#if tmdbMetadata?.year}
                      <span class="dw-meta-year mono">({tmdbMetadata.year})</span>
                    {/if}
                    <Badge tone="info" size="xs" mono>{scopeLabel}</Badge>
                    {#if tmdbMetadata?.content_rating}
                      <Badge tone="warning" size="xs" mono>{tmdbMetadata.content_rating}</Badge>
                    {/if}
                    {#if tmdbMetadata?.origin_country?.length}
                      <Badge tone="neutral" size="xs" mono>{tmdbMetadata.origin_country.join('/')}</Badge>
                    {/if}
                    {#if tmdbMetadata?.original_language}
                      <Badge tone="neutral" size="xs" mono>
                        {tmdbMetadata.original_language.toUpperCase()}
                      </Badge>
                    {/if}
                    {#if tmdbMetadata?.runtime_minutes}
                      <Badge tone="neutral" size="xs" mono>{tmdbMetadata.runtime_minutes} min</Badge>
                    {/if}
                  </div>

                  {#if tmdbMetadata?.original_title && tmdbMetadata.original_title !== (tmdbMetadata.title || context?.title)}
                    <div class="dw-meta-orig">{tmdbMetadata.original_title}</div>
                  {/if}

                  {#if tmdbMetadata?.genres?.length}
                    <div class="dw-meta-genres">{tmdbMetadata.genres.join(' · ')}</div>
                  {/if}

                  {#if tmdbMetadata?.overview}
                    <p class="dw-meta-overview">{tmdbMetadata.overview}</p>
                  {/if}

                  <div class="dw-preflight-strip">
                    {#if isSingleItem}
                      <span class="dw-strip-item mono">
                        {singleItem?.label || '1 file'}
                      </span>
                      {#if singleSubtitleTracks.length > 0}
                        <span class="dw-strip-sep" aria-hidden="true">·</span>
                        <span class="dw-strip-item">
                          Subs: {singleSubtitleTracks
                            .slice(0, 4)
                            .map((s) => (s.language || 'und').toUpperCase())
                            .join(', ')}{singleSubtitleTracks.length > 4
                            ? ` +${singleSubtitleTracks.length - 4}`
                            : ''}
                        </span>
                      {:else}
                        <span class="dw-strip-sep" aria-hidden="true">·</span>
                        <span class="dw-muted">No embedded subs</span>
                      {/if}
                    {:else}
                      <span class="dw-strip-item mono">
                        {selectedPaths.size} / {items.length} episodes selected
                      </span>
                    {/if}
                    {#if hasHardlinkWarning}
                      <Badge tone="warning" size="xs">
                        <HardDrive size={11} aria-hidden="true" />
                        Hardlinked
                      </Badge>
                    {/if}
                    {#if isSingleItem && singleItem?.library_file_id}
                      <button
                        type="button"
                        class="dw-strip-link"
                        onclick={() => openSubtitleHandover(singleItem)}
                      >
                        <Captions size={12} aria-hidden="true" />
                        Find / Generate Subtitles
                      </button>
                    {/if}
                    {#if resolvedBibleScopeKey}
                      <TitleBibleStatusPill
                        scopeKey={resolvedBibleScopeKey}
                        bible={seriesBibleExists ? { glossary: seriesBibleGlossary } : null}
                        subtitles={titleSubtitles}
                        evolving={bibleEvolving}
                        compact
                        onEvolve={handleEvolveSeriesBible}
                      />
                    {/if}
                  </div>
                </div>
              </section>

              {#if !isSingleItem}
                <div class="dw-bulk-bar">
                  <div class="dw-bulk-left">
                    <Badge tone="primary" size="xs" mono>
                      {selectedPaths.size} / {items.length} selected
                    </Badge>
                    <Button variant="secondary" size="sm" onclick={selectMissingVi}>Missing VI</Button>
                    <Button variant="ghost" size="sm" onclick={selectAllItems}>All</Button>
                    <Button variant="ghost" size="sm" onclick={clearSelection}>Clear</Button>
                  </div>
                  <div class="dw-bulk-right">
                    <input
                      type="text"
                      class="cui-field dw-range-input"
                      placeholder="Range 1-5"
                      bind:value={rangeInput}
                      onkeydown={(e) => {
                        if (e.key === 'Enter') applyRangeSelection();
                      }}
                    />
                    <Button variant="ghost" size="sm" onclick={applyRangeSelection}>Apply</Button>
                  </div>
                </div>

                <div class="dw-item-list">
                  {#each items as item, idx (item.canonical_path)}
                    {@const checked = selectedPaths.has(item.canonical_path)}
                    {@const info = preflightByPath[item.canonical_path]}
                    {@const dubbed = isDubbedStatus(info?.dub_status)}
                    {@const viSubStatus = getEpisodeViSubStatus(item)}
                    <div class="dw-item-row" class:is-checked={checked}>
                      <label class="dw-item-check-area">
                        <input
                          type="checkbox"
                          class="dw-checkbox"
                          {checked}
                          onchange={() => toggleItemSelection(item.canonical_path)}
                        />
                        <span class="dw-item-idx mono">{String(idx + 1).padStart(2, '0')}</span>
                        <span class="dw-item-label">{item.label}</span>
                      </label>
                      <span class="dw-item-badges">
                        <Badge
                          tone={viSubStatus === 'Missing' ? 'warning' : 'info'}
                          size="xs"
                          mono
                        >
                          VI Sub: {viSubStatus}
                        </Badge>
                        {#if (info?.st_nlink ?? 1) > 1}
                          <Badge tone="warning" size="xs">Hardlinked</Badge>
                        {/if}
                        {#if dubbed}
                          <Badge tone="success" size="xs">Has VI</Badge>
                        {:else if info?.dub_status === 'running'}
                          <Badge tone="info" size="xs">Running</Badge>
                        {:else if info?.dub_status === 'failed'}
                          <Badge tone="danger" size="xs">Failed</Badge>
                        {:else}
                          <Badge tone="neutral" size="xs">Missing VI</Badge>
                        {/if}
                        <button
                          type="button"
                          class="dw-strip-link"
                          onclick={() => openSubtitleHandover(item)}
                          data-testid={`wizard-find-sub-${idx}`}
                        >
                          <Captions size={11} aria-hidden="true" />
                          Find / Generate
                        </button>
                      </span>
                    </div>
                  {/each}
                </div>
              {/if}

              <div class="dw-grid-2">
                <section class="dw-panel">
                  <div class="dw-panel-head">
                    <span class="dw-kicker">Audio &amp; Policy</span>
                    {#if bootstrapLoading || preflightLoading}
                      <span class="dw-muted">Probing…</span>
                    {/if}
                  </div>

                  {#if isSingleItem}
                    <div class="dw-field">
                      <span class="dw-label">Source Audio Track</span>
                      {#if singleAudioTracks.length > 0}
                        <LucianSelect
                          id="{uid}-audio"
                          ariaLabel="Source Audio Track"
                          options={singleAudioTrackOptions}
                          value={String(sourceAudioTrackId ?? singleAudioTracks[0].index)}
                          onchange={(v) => (sourceAudioTrackId = Number.parseInt(v, 10))}
                        />
                      {:else}
                        <span class="dw-muted">Auto-select best dialogue track</span>
                      {/if}
                    </div>
                  {/if}

                  <div class="dw-field">
                    <span class="dw-label">Intro / Outro Policy</span>
                    <LucianSelect
                      id="{uid}-intro"
                      ariaLabel="Intro / Outro Policy"
                      options={INTRO_POLICY_OPTIONS}
                      bind:value={introPolicy}
                    />
                  </div>

                  <label class="dw-cb-row">
                    <input
                      type="checkbox"
                      class="dw-checkbox"
                      checked={enableSegmentDbLookup}
                      onchange={(e) =>
                        handleSegmentDbToggle((e.currentTarget as HTMLInputElement).checked)}
                    />
                    <span class="dw-cb-copy">
                      <strong>SegmentDB lookup</strong>
                      <small>Detect intro and outro markers automatically</small>
                    </span>
                  </label>
                </section>


              </div>
              <div class="dw-bible-inline">
              <!-- Step 2: Bible & Glossaries (BEFORE Casting — Subtitle-First Gate 0) -->
              <DubbingBibleStep
                scopeKey={resolvedBibleScopeKey}
                subtitles={titleSubtitles}
                {bibleEvolving}
                {seriesBibleExists}
                {seriesBibleFromCache}
                {seriesBibleTokensUsed}
                {tmdbMetadata}
                {styleCategoryId}
                {styleCategoryOptions}
                styleGenre={engineDraft.style_genre || 'auto'}
                {stylePresetOptions}
                {activeStylePreset}
                {styleGenreReason}
                honorificHint={engineDraft.honorific_hint}
                toneStyle={seriesBibleToneStyle}
                glossary={seriesBibleGlossary}
                forbiddenTerms={seriesBibleForbiddenTerms}
                honorificPairs={seriesBibleHonorificPairs}
                {bibleSaving}
                {bibleRegenerating}
                {castingLoading}
                onStyleCategoryChange={handleStyleCategoryChange}
                onStylePresetChange={handleStylePresetChange}
                onHonorificHintChange={(val) => {
                  userTouchedHonorificHint = true;
                  engineDraft = { ...engineDraft, honorific_hint: val };
                }}
                onToneStyleChange={(next) => (seriesBibleToneStyle = next)}
                onGlossaryChange={(next) => (seriesBibleGlossary = next)}
                onForbiddenTermsChange={(next) => (seriesBibleForbiddenTerms = next)}
                onHonorificPairsChange={(next) => (seriesBibleHonorificPairs = next)}
                onSaveBible={() => void handleSaveSeriesBible()}
                onRegenerateBible={() => void handleRegenerateSeriesBible()}
                onEvolveBible={() => void handleEvolveSeriesBible()}
              />
              </div>
            {:else if stepIndex === 1}
              <!-- Step 2: Subtitles (Default / Mandatory Step — Search, Download, AI Generate, Archive) -->
              {#if !isSingleItem && items.length > 1}
                <div class="dw-sub-ep-bar" role="tablist" aria-label="Select episode for subtitles">
                  {#each items as ep (ep.canonical_path)}
                    {@const pf = preflightByPath[ep.canonical_path]}
                    {@const hasVi = Boolean(pf?.has_vi_sub || (Array.isArray(pf?.subtitle_tracks) && pf.subtitle_tracks.some((t: { language?: string | null }) => String(t?.language || '').toLowerCase().startsWith('vi'))))}
                    {@const isActive = activeSubItem?.canonical_path === ep.canonical_path}
                    <button
                      type="button"
                      role="tab"
                      aria-selected={isActive}
                      class="dw-sub-ep-chip"
                      class:is-active={isActive}
                      class:is-ready={hasVi}
                      onclick={() => (selectedSubtitleItemPath = ep.canonical_path)}
                    >
                      <span>{ep.season_number != null && ep.episode_number != null ? `S${String(ep.season_number).padStart(2, '0')}E${String(ep.episode_number).padStart(2, '0')}` : ep.label}</span>
                      {#if hasVi}
                        <Check size={12} aria-hidden="true" />
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}

              <SubtitleModal
                embedded
                open={wizardModalVisible}
                onClose={() => dubbingStore.closeModal()}
                onOpenJob={(jobId) => void dubbingStore.openJobInspector(jobId)}
                onSubtitlesChanged={() =>
                  void Promise.allSettled([
                    runPreflight(enableSegmentDbLookup),
                    loadTitleSubtitlesContext(),
                  ])
                }
                title={activeSubItem?.label ?? context?.title ?? 'Subtitles'}
                fileId={activeSubItem?.library_file_id ?? null}
                movieId={activeSubItem?.library_movie_id ?? null}
                tmdbId={activeSubItem?.tmdb_id ?? null}
                seriesId={activeSubItem?.library_series_id ?? null}
                season={activeSubItem?.season_number ?? null}
                episode={activeSubItem?.episode_number ?? null}
                canonicalPath={activeSubItem?.canonical_path ?? null}
                mediaType={activeSubItem?.media_type ?? null}
                seasonMissingEpisodes={seasonMissingViEpisodes}
                hasFile={Boolean(activeSubItem?.canonical_path)}
              />
            {:else if stepIndex === 2}
              <!-- Step 3: Dubbing Casting (Optional — inherits Bible from Step 1) -->
              <div class="dw-optional-note">
                <Languages size={14} aria-hidden="true" />
                <span>Optional Vietnamese dubbing step. Go back to Step 2 and click <strong>Done (Subtitles Only)</strong> if you do not need dubbed audio.</span>
              </div>
              <DubbingCastingGrid
                {voiceMode}
                {accent}
                accentOptions={engineOptions.accentOptions}
                activeTtsProvider={defaults.activeTtsProvider}
                {voices}
                {voicesLoading}
                {voicesError}
                {defaultVoiceId}
                {origVocalDuckDb}
                {castingCharacters}
                {castingLoading}
                {castingError}
                {hasSeriesMemory}
                {preCastAssignments}
                {characterDrafts}
                {unknownFallbackStrategy}
                onVoiceModeChange={handleVoiceModeChange}
                onAccentChange={(v) => (accent = v)}
                onSelectDefaultVoice={(id) => (defaultVoiceId = id)}
                onDuckDbChange={(db) => (origVocalDuckDb = db)}
                onReloadVoices={() => void loadVoicesOnDemand(true)}
                onAssignCharacterVoice={(charId, voiceId) => {
                  const next = { ...preCastAssignments };
                  if (voiceId) next[charId] = voiceId;
                  else delete next[charId];
                  preCastAssignments = next;
                }}
                onCharacterDraftChange={handleCharacterDraftChange}
                onUnknownFallbackChange={(s) => (unknownFallbackStrategy = s)}
                onReloadCasting={() => void loadCastingOnDemand(true)}
              />
            {:else}
              <!-- Step 4: Output & Launch (clean — Advanced Settings lives in its own modal) -->
              <div class="dw-grid-2">
                <section class="dw-panel">
                  <div class="dw-panel-head">
                    <span class="dw-kicker">Output Mode</span>
                    {#if estimatedCredits != null}
                      <Badge tone="info" size="xs" mono>~{estimatedCredits} credits</Badge>
                    {/if}
                  </div>

                  <div class="dw-mode-cards" role="radiogroup" aria-label="Output mode">
                    {#each PUBLISH_MODE_OPTIONS as opt (opt.value)}
                      <button
                        type="button"
                        role="radio"
                        aria-checked={publishMode === opt.value}
                        class="dw-mode-card"
                        class:is-selected={publishMode === opt.value}
                        onclick={() => {
                          userTouchedPublishMode = true;
                          publishMode = opt.value;
                        }}
                      >
                        <strong>{opt.label}</strong>
                        <span>{opt.description}</span>
                      </button>
                    {/each}
                  </div>

                  {#if hasHardlinkWarning}
                    <div class="dw-alert is-warn">
                      <HardDrive size={14} aria-hidden="true" />
                      <span>Hardlinked file detected — Sidecar .mka preserves seeding.</span>
                    </div>
                  {/if}

                  <div class="dw-alert" role="note" data-testid="mandatory-archived-srt-notice">
                    <Captions size={14} aria-hidden="true" />
                    <span>
                      <strong>Archived VI SRT (Mandatory):</strong> Dubarr always archives a
                      permanent <code>.vi.srt</code> for every dub and subtitle job.
                    </span>
                  </div>

                  <div class="dw-field" data-testid="export-vi-srt-switch">
                    <LucianSwitch
                      bind:checked={exportViSrt}
                      label="Export sidecar .vi.srt next to video (export_vi_srt)"
                      offText="Off"
                      onText="On"
                    />
                  </div>

                  <div class="dw-cb-grid">
                    <label class="dw-cb-row">
                      <input type="checkbox" class="dw-checkbox" bind:checked={setViDefaultTrack} />
                      <span>Set VI default</span>
                    </label>
                    <label class="dw-cb-row">
                      <input type="checkbox" class="dw-checkbox" bind:checked={autoRefreshJellyfin} />
                      <span>Refresh Jellyfin</span>
                    </label>
                    <label class="dw-cb-row">
                      <input type="checkbox" class="dw-checkbox" bind:checked={forceOverwrite} />
                      <span>Force overwrite</span>
                    </label>
                    <label class="dw-cb-row">
                      <input type="checkbox" class="dw-checkbox" bind:checked={reviewInStudio} />
                      <span>Review in Dubarr Studio before publish</span>
                    </label>
                    <label class="dw-cb-row">
                      <input type="checkbox" class="dw-checkbox" bind:checked={pauseAfterTranslate} />
                      <span>Pause after translate before paid TTS</span>
                    </label>
                  </div>

                  <div class="dw-field">
                    <label class="dw-label" for="{uid}-approved-srt">
                      Pre-approved Vietnamese SRT (optional)
                    </label>
                    <textarea
                      id="{uid}-approved-srt"
                      class="dw-textarea mono"
                      rows="4"
                      placeholder={"1\n00:00:01,000 --> 00:00:03,000\nHello everyone!"}
                      bind:value={approvedTranslationSrt}
                    ></textarea>
                    <span class="dw-hint">
                      Bypasses LLM translation while preserving casting, alignment, TTS, and mix.
                    </span>
                  </div>

                  {#if !isSingleItem}
                    <div class="dw-field">
                      <span class="dw-label">On Item Error</span>
                      <LucianSelect
                        id="{uid}-on-err"
                        ariaLabel="On Item Error"
                        options={ON_ITEM_ERROR_OPTIONS}
                        bind:value={onItemError}
                      />
                    </div>
                  {/if}
                </section>

                <section class="dw-panel">
                  <span class="dw-kicker">Launch Summary</span>
                  <div class="dw-summary-grid">
                    <div class="dw-stat">
                      <span>Items</span>
                      <strong class="mono">
                        {isSingleItem ? '1 / 1' : `${selectedPaths.size} / ${items.length}`}
                      </strong>
                    </div>
                    <div class="dw-stat">
                      <span>Est. Credits</span>
                      <strong class="mono">{estimatedCredits != null ? `~${estimatedCredits}` : '—'}</strong>
                    </div>
                    <div class="dw-stat">
                      <span>Balance</span>
                      <strong class="mono">{creditBalance != null ? creditBalance : '—'}</strong>
                    </div>
                    <div class="dw-stat">
                      <span>Est. GPU</span>
                      <strong class="mono">
                        {estimatedGpuMinutes != null ? `~${estimatedGpuMinutes}m` : '—'}
                      </strong>
                    </div>
                  </div>

                  <div class="dw-summary-chips">
                    <Badge tone="neutral" size="xs" mono>{engineDraft.model}</Badge>
                    <Badge tone="neutral" size="xs" mono>{engineDraft.asr_backend_policy}</Badge>
                    <Badge tone="neutral" size="xs" mono>{engineDraft.style_genre || 'auto'}</Badge>
                    {#if modifiedOverrideCount > 0}
                      <Badge tone="warning" size="xs" mono>Overrides: {modifiedOverrideCount}</Badge>
                    {/if}
                  </div>

                  <div class="dw-field">
                    <span class="dw-label">Execution Mode</span>
                    <div class="dw-seg-row" role="radiogroup" aria-label="Launch mode">
                      <button
                        type="button"
                        role="radio"
                        aria-checked={launchMode === 'auto'}
                        class="dw-seg-btn"
                        class:is-selected={launchMode === 'auto'}
                        onclick={() => (launchMode = 'auto')}
                      >
                        Auto-run &amp; Publish
                      </button>
                      <button
                        type="button"
                        role="radio"
                        aria-checked={launchMode === 'pause_review'}
                        class="dw-seg-btn"
                        class:is-selected={launchMode === 'pause_review'}
                        onclick={() => (launchMode = 'pause_review')}
                      >
                        {pauseReviewLabel}
                      </button>
                    </div>
                    <p class="dw-muted">
                      Phase A (Demucs, Whisper, ECAPA, Translate) runs at $0 TTS cost before paid synthesis.
                    </p>
                  </div>
                </section>
              </div>
              <section class="dw-panel dw-waterfall-panel">
                <span class="dw-kicker">Dubbing Subtitle Source Fallback</span>
                <LucianSubtitleWaterfall
                  waterfall={subtitleWaterfall}
                  embeddedCount={singleSubtitleTracks.length}
                  canFindSubtitles={isSingleItem && Boolean(singleItem?.library_file_id)}
                  onChange={(next) => (subtitleWaterfall = next)}
                  onFindSubtitles={() => goToStep(1)}
                />
              </section>
            {/if}
          </div>
        </LucianWizardShell>
      {/if}

      {#if preflightError}
        <div class="dw-alert is-warn" role="alert">
          <AlertTriangle size={14} aria-hidden="true" />
          <span>{preflightError}</span>
        </div>
      {/if}

      {#if launchError}
        <div class="dw-alert is-danger" role="alert">
          <AlertTriangle size={14} aria-hidden="true" />
          <span>{launchError}</span>
        </div>
      {/if}
    </div>

    {#snippet footer()}
      <div class="dw-footer">
        <div class="dw-footer-left">
          {#if stepIndex > 0}
            <Button variant="ghost" size="sm" onclick={() => goToStep(stepIndex - 1)}>
              <ArrowLeft size={14} aria-hidden="true" />
              Back
            </Button>
          {/if}
          <Button variant="ghost" size="sm" onclick={() => dubbingStore.closeModal()}>Cancel</Button>
        </div>

        <div class="dw-footer-right">
          {#if stepIndex === 0}
            <Button
              variant="primary"
              size="sm"
              disabled={!canAdvanceFromStep0}
              onclick={() => goToStep(1)}
            >
              Next: Subtitles
              <ArrowRight size={14} aria-hidden="true" />
            </Button>
          {:else if stepIndex === 1}
            <Button
              variant="secondary"
              size="sm"
              onclick={() => dubbingStore.closeModal()}
            >
              <Check size={14} aria-hidden="true" />
              Done (Subtitles Only)
            </Button>
            <Button
              variant="primary"
              size="sm"
              onclick={() => goToStep(2)}
            >
              Continue to Dubbing (Optional)
              <ArrowRight size={14} aria-hidden="true" />
            </Button>
          {:else if stepIndex === 2}
            <Button
              variant="primary"
              size="sm"
              onclick={() => goToStep(3)}
            >
              Next: Output &amp; Launch
              <ArrowRight size={14} aria-hidden="true" />
            </Button>
          {:else}
            <Button
              variant="secondary"
              size="sm"
              onclick={() => (advancedModalOpen = true)}
            >
              <SlidersHorizontal size={14} aria-hidden="true" />
              Advanced Settings
              {#if modifiedOverrideCount > 0}
                <Badge tone="warning" size="xs" mono>{modifiedOverrideCount}</Badge>
              {/if}
            </Button>
            <Button
              variant="primary"
              size="sm"
              loading={launching}
              disabled={!canLaunch}
              onclick={handleLaunch}
            >
              <Play size={14} aria-hidden="true" />
              {launchMode === 'pause_review' ? 'Launch & Pause' : 'Launch Dub'}
            </Button>
          {/if}
        </div>
      </div>
    {/snippet}
  </Modal>

<DubbingAdvancedSettingsModal
  open={advancedModalOpen}
  draft={engineDraft}
  {defaults}
  {capabilities}
  {health}
  onChange={(next) => (engineDraft = next)}
  onReset={() => (engineDraft = { ...defaults.engine })}
  onClose={() => (advancedModalOpen = false)}
/>

<DubbingRuntimeSettingsModal
  open={globalDefaultsOpen}
  onClose={() => (globalDefaultsOpen = false)}
  onSaved={() => void loadBootstrapData()}
/>

