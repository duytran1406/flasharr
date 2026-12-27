<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import {
    AlertTriangle,
    ChevronDown,
    ChevronRight,
    Loader2,
    Lock,
    Pause,
    Play,
    Plus,
    RefreshCw,
    Save,
    Search,
    Sparkles,
    Trash2,
    Unlock,
    Users,
    Volume2,
    X,
  } from 'lucide-svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import {
    fetchDubbingVoiceSample,
    voiceSampleUrl,
    type DubbingVoice,
    type UnknownFallbackStrategy,
    type WizardCastingCharacter,
  } from '$lib/api/dubbing';
  import {
    characterInitials,
    resolveCastImageUrl,
  } from './dubbingCastHelpers';
  import {
    filterVoices,
    UNKNOWN_FALLBACK_OPTIONS,
    type VoiceMode,
  } from './dubbingWizardHelpers';

  export interface SeriesBibleCharacterDraft {
    localized_name: string;
    pitch_shift: number;
    locked: boolean;
    voice_id: string;
    voice_name: string;
  }

  interface Props {
    voiceMode: VoiceMode;
    activeTtsProvider: string;
    open?: boolean;
    onToggleOpen: (nextOpen: boolean) => void;

    // Single Narrator state
    voices: DubbingVoice[];
    voicesLoading: boolean;
    voicesError: string;
    defaultVoiceId: string | null;
    origVocalDuckDb: number;
    onSelectDefaultVoice: (voiceId: string | null) => void;
    onDuckDbChange: (db: number) => void;
    onReloadVoices: () => void;

    // Multi-Voice pre-cast & Series Localization Bible state
    castingCharacters: WizardCastingCharacter[];
    castingLoading: boolean;
    castingError: string;
    hasSeriesMemory: boolean;
    preCastAssignments: Record<string, string>;
    unknownFallbackStrategy: UnknownFallbackStrategy;
    onAssignCharacterVoice: (characterId: string, voiceId: string) => void;
    onUnknownFallbackChange: (strategy: UnknownFallbackStrategy) => void;
    onReloadCasting: () => void;

    // Series Bible editing (optional so legacy callers keep working)
    seriesBibleExists?: boolean;
    seriesBibleFromCache?: boolean;
    seriesBibleTokensUsed?: number | null;
    seriesBibleToneStyle?: string;
    seriesBibleGlossary?: Record<string, string>;
    seriesBibleForbiddenTerms?: string[];
    seriesBibleHonorificPairs?: Record<string, Record<string, string>>;
    characterDrafts?: Record<string, SeriesBibleCharacterDraft>;
    bibleSaving?: boolean;
    bibleRegenerating?: boolean;
    onCharacterDraftChange?: (charId: string, patch: Partial<SeriesBibleCharacterDraft>) => void;
    onToneStyleChange?: (next: string) => void;
    onGlossaryChange?: (next: Record<string, string>) => void;
    onForbiddenTermsChange?: (next: string[]) => void;
    onHonorificPairsChange?: (next: Record<string, Record<string, string>>) => void;
    onSaveSeriesBible?: () => void;
    onRegenerateSeriesBible?: () => void;
  }

  let {
    voiceMode,
    activeTtsProvider,
    open = false,
    onToggleOpen,
    voices,
    voicesLoading,
    voicesError,
    defaultVoiceId,
    origVocalDuckDb,
    onSelectDefaultVoice,
    onDuckDbChange,
    onReloadVoices,
    castingCharacters,
    castingLoading,
    castingError,
    hasSeriesMemory,
    preCastAssignments,
    unknownFallbackStrategy,
    onAssignCharacterVoice,
    onUnknownFallbackChange,
    onReloadCasting,
    seriesBibleExists = false,
    seriesBibleFromCache = false,
    seriesBibleTokensUsed = null,
    seriesBibleToneStyle = '',
    seriesBibleGlossary = {},
    seriesBibleForbiddenTerms = [],
    seriesBibleHonorificPairs = {},
    characterDrafts = {},
    bibleSaving = false,
    bibleRegenerating = false,
    onCharacterDraftChange,
    onToneStyleChange,
    onGlossaryChange,
    onForbiddenTermsChange,
    onHonorificPairsChange,
    onSaveSeriesBible,
    onRegenerateSeriesBible,
  }: Props = $props();

  const uid = $props.id();

  // Single-Voice filters are strictly local and NEVER applied to Multi-Voice characters.
  let voiceSearch = $state('');
  let voiceGender = $state('all');
  let voiceAccent = $state('all');

  // Series Bible rules panel collapsed by default so the cast list stays compact & scannable.
  let bibleRulesOpen = $state(false);

  // Track broken portrait URLs so avatar frames fall back gracefully to monogram initials.
  const brokenImages = new SvelteSet<string>();

  // Inline Series Bible add-row state
  let newGlossaryKey = $state('');
  let newGlossaryVal = $state('');
  let newHonorificFrom = $state('');
  let newHonorificTo = $state('');
  let newHonorificPair = $state('');

  const GENDER_FILTER_OPTIONS = [
    { value: 'all', label: 'All genders' },
    { value: 'male', label: 'Male' },
    { value: 'female', label: 'Female' },
  ];

  const ACCENT_FILTER_OPTIONS = [
    { value: 'all', label: 'All accents' },
    { value: 'northern', label: 'Northern' },
    { value: 'southern', label: 'Southern' },
    { value: 'central', label: 'Central' },
    { value: 'standard', label: 'Standard' },
  ];

  const glossaryEntries = $derived(Object.entries(seriesBibleGlossary ?? {}));
  const honorificEntries = $derived.by(() => {
    const out: Array<{ from: string; to: string; pair: string }> = [];
    for (const [from, targets] of Object.entries(seriesBibleHonorificPairs ?? {})) {
      if (!targets || typeof targets !== 'object') continue;
      for (const [to, pair] of Object.entries(targets)) {
        out.push({ from, to, pair });
      }
    }
    return out;
  });

  function buildCastVoiceOptions(character: WizardCastingCharacter) {
    const opts = [
      {
        value: '',
        label: character.recommended_voice_name
          ? `Auto (${character.recommended_voice_name})`
          : 'Auto',
      },
    ];
    const seen = new Set<string>(['']);
    if (character.voice_id && !voices.some((v) => v.voice_id === character.voice_id)) {
      seen.add(character.voice_id);
      opts.push({
        value: character.voice_id,
        label: `${character.voice_name || character.voice_id} (Saved)`,
      });
    }
    for (const v of voices) {
      if (seen.has(v.voice_id)) continue;
      seen.add(v.voice_id);
      opts.push({ value: v.voice_id, label: v.name });
    }
    return opts;
  }

  function addGlossaryTerm() {
    const k = newGlossaryKey.trim();
    const v = newGlossaryVal.trim();
    if (!k || !v || !onGlossaryChange) return;
    onGlossaryChange({ ...seriesBibleGlossary, [k]: v });
    newGlossaryKey = '';
    newGlossaryVal = '';
  }

  function removeGlossaryTerm(key: string) {
    if (!onGlossaryChange) return;
    const next = { ...seriesBibleGlossary };
    delete next[key];
    onGlossaryChange(next);
  }

  function addHonorificPair() {
    const from = newHonorificFrom.trim();
    const to = newHonorificTo.trim();
    const pair = newHonorificPair.trim();
    if (!from || !to || !pair || !onHonorificPairsChange) return;
    const next = { ...seriesBibleHonorificPairs };
    next[from] = { ...(next[from] ?? {}), [to]: pair };
    onHonorificPairsChange(next);
    newHonorificFrom = '';
    newHonorificTo = '';
    newHonorificPair = '';
  }

  function removeHonorificPair(from: string, to: string) {
    if (!onHonorificPairsChange) return;
    const next = { ...seriesBibleHonorificPairs };
    if (!next[from]) return;
    const sub = { ...next[from] };
    delete sub[to];
    if (Object.keys(sub).length === 0) delete next[from];
    else next[from] = sub;
    onHonorificPairsChange(next);
  }

  // Reliable voice demo playback via API helper -> Blob URL with session cache & error surfacing.
  let playingVoiceId = $state<string | null>(null);
  let loadingVoiceId = $state<string | null>(null);
  let previewError = $state('');
  let audioEl = $state<HTMLAudioElement | null>(null);

  const blobUrlCache = new Map<string, string>();
  let previewAbort: AbortController | null = null;

  function resolvePreviewCandidates(voiceId: string, sampleUrlHint?: string | null): string[] {
    const out: string[] = [];
    const primary = voiceSampleUrl(voiceId, activeTtsProvider);
    if (primary) out.push(primary);
    if (sampleUrlHint && sampleUrlHint.startsWith('/api/v1/voices/')) {
      const mapped = sampleUrlHint.replace('/api/v1/voices/', '/api/dubbing/voices/');
      if (!out.includes(mapped)) out.push(mapped);
    }
    const voice = voices.find((v) => v.voice_id === voiceId);
    const previewUrl =
      voice && typeof voice.preview_url === 'string' ? voice.preview_url.trim() : '';
    if (previewUrl && /^https:\/\//i.test(previewUrl) && !out.includes(previewUrl)) {
      out.push(previewUrl);
    }
    return out;
  }

  async function extractPreviewErrorMessage(res: Response): Promise<string> {
    const ct = res.headers.get('content-type') ?? '';
    if (ct.includes('application/json')) {
      try {
        const body = (await res.json()) as {
          detail?: unknown;
          message?: unknown;
          error?: { message?: unknown } | string;
        };
        const raw =
          typeof body.detail === 'string'
            ? body.detail
            : typeof body.message === 'string'
              ? body.message
              : typeof body.error === 'string'
                ? body.error
                : typeof body.error?.message === 'string'
                  ? body.error.message
                  : '';
        if (raw.trim()) {
          return `Voice preview unavailable (HTTP ${res.status}): ${raw.trim()}`;
        }
      } catch {
        // Fall back to status-only message
      }
    }
    return `Voice preview unavailable (HTTP ${res.status}).`;
  }

  async function togglePreview(voiceId: string, sampleUrlHint?: string | null) {
    if (!voiceId) return;
    if (playingVoiceId === voiceId && audioEl) {
      audioEl.pause();
      playingVoiceId = null;
      return;
    }

    previewAbort?.abort();
    previewAbort = new AbortController();
    const signal = previewAbort.signal;
    previewError = '';
    playingVoiceId = null;

    if (audioEl) {
      audioEl.pause();
    }

    const cached = blobUrlCache.get(voiceId);
    if (cached && audioEl) {
      audioEl.src = cached;
      audioEl.currentTime = 0;
      playingVoiceId = voiceId;
      try {
        await audioEl.play();
      } catch {
        playingVoiceId = null;
        previewError = 'Could not play cached voice preview audio.';
      }
      return;
    }

    loadingVoiceId = voiceId;
    const candidates = resolvePreviewCandidates(voiceId, sampleUrlHint);
    let lastError = 'Voice preview unavailable.';

    try {
      for (const url of candidates) {
        if (signal.aborted) return;
        const isExternal = /^https:\/\//i.test(url);
        try {
          if (isExternal && audioEl) {
            audioEl.src = url;
            audioEl.currentTime = 0;
            playingVoiceId = voiceId;
            await audioEl.play();
            loadingVoiceId = null;
            return;
          }
          const sample = await fetchDubbingVoiceSample(url, signal);
          if (!sample.ok) {
            lastError = await extractPreviewErrorMessage(sample.response);
            continue;
          }
          const blob = sample.blob;
          if (signal.aborted) return;
          if (!blob || !blob.size) {
            lastError = 'Voice preview returned empty audio.';
            continue;
          }
          const objUrl = URL.createObjectURL(blob);
          blobUrlCache.set(voiceId, objUrl);
          if (audioEl) {
            audioEl.src = objUrl;
            audioEl.currentTime = 0;
            playingVoiceId = voiceId;
            await audioEl.play();
          }
          loadingVoiceId = null;
          return;
        } catch (err) {
          if (signal.aborted) return;
          lastError =
            err instanceof Error && err.message
              ? `Voice preview failed: ${err.message}`
              : 'Voice preview request failed.';
        }
      }
      previewError = lastError;
      playingVoiceId = null;
    } finally {
      if (!signal.aborted) {
        loadingVoiceId = null;
      }
    }
  }

  function stopAudio() {
    previewAbort?.abort();
    previewAbort = null;
    loadingVoiceId = null;
    if (audioEl) {
      audioEl.pause();
      playingVoiceId = null;
    }
  }

  const filteredSingleVoices = $derived(
    filterVoices({
      voices,
      search: voiceSearch,
      gender: voiceGender,
      accent: voiceAccent,
    }),
  );

  const assignedCount = $derived(
    castingCharacters.filter((c) => Boolean(preCastAssignments[c.character_id] || c.voice_id)).length,
  );

  function voiceLabelMeta(voice: DubbingVoice): string {
    const labels = (voice.labels && typeof voice.labels === 'object' ? voice.labels : {}) as Record<
      string,
      unknown
    >;
    const parts = [labels.gender, labels.accent ?? labels.region, labels.age]
      .filter((x): x is string => typeof x === 'string' && x.trim().length > 0)
      .map((x) => x.trim());
    return parts.join(' · ');
  }

  function shortVoiceName(name: string): string {
    const trimmed = name.trim();
    const dashIdx = trimmed.indexOf(' - ');
    return dashIdx > 0 ? trimmed.slice(0, dashIdx) : trimmed;
  }

  function markImageBroken(url: string | null) {
    if (url) brokenImages.add(url);
  }

  function avatarToneClass(character: WizardCastingCharacter): string {
    const role = (character.role ?? '').toLowerCase();
    const gender = (character.gender ?? '').toLowerCase();
    if (role.includes('narrator')) return 'is-narrator';
    if (gender === 'female') return 'is-female';
    if (gender === 'male') return 'is-male';
    return '';
  }

  $effect(() => {
    if (!open) stopAudio();
  });

  $effect(() => {
    return () => {
      previewAbort?.abort();
      for (const objUrl of blobUrlCache.values()) {
        URL.revokeObjectURL(objUrl);
      }
      blobUrlCache.clear();
    };
  });
</script>

<audio
  bind:this={audioEl}
  preload="none"
  class="vp-hidden-audio"
  onended={() => (playingVoiceId = null)}
  onerror={() => {
    if (playingVoiceId) {
      previewError = 'Audio decoder could not play this voice sample.';
      playingVoiceId = null;
    }
  }}
></audio>

<section class="vp-card" class:is-open={open}>
  <button
    type="button"
    class="vp-trigger"
    aria-expanded={open}
    onclick={() => onToggleOpen(!open)}
  >
    <span class="vp-trigger-left">
      {#if open}
        <ChevronDown size={15} aria-hidden="true" />
      {:else}
        <ChevronRight size={15} aria-hidden="true" />
      {/if}
      <Users size={14} aria-hidden="true" />
      <span class="vp-title">
        {voiceMode === 'multi_voice' ? 'Customize Voices / Pre-Cast' : 'Choose Narrator Voice & Ducking'}
      </span>
      {#if voiceMode === 'multi_voice' && castingCharacters.length > 0}
        <Badge tone="info" size="xs" mono>
          {assignedCount} / {castingCharacters.length} cast
        </Badge>
        {#if hasSeriesMemory}
          <Badge tone="success" size="xs">Series Memory</Badge>
        {/if}
      {:else if voiceMode === 'single_voice' && defaultVoiceId}
        <Badge tone="success" size="xs">Custom voice selected</Badge>
      {:else}
        <span class="vp-hint">Optional — auto-assigned if skipped</span>
      {/if}
    </span>
  </button>

  {#if open}
    <div class="vp-body">
      {#if previewError}
        <div class="vp-preview-alert" role="alert">
          <AlertTriangle size={13} aria-hidden="true" />
          <span>{previewError}</span>
          <button
            type="button"
            class="vp-alert-close"
            aria-label="Dismiss preview error"
            onclick={() => (previewError = '')}
          >
            <X size={12} aria-hidden="true" />
          </button>
        </div>
      {/if}

      {#if voiceMode === 'single_voice'}
        <div class="vp-duck-row">
          <div class="vp-duck-head">
            <label for="{uid}-duck" class="vp-label">
              <Volume2 size={13} aria-hidden="true" />
              Original Vocal Volume (Ducking)
            </label>
            <span class="vp-duck-value mono">{origVocalDuckDb} dB</span>
          </div>
          <input
            id="{uid}-duck"
            type="range"
            min="-30"
            max="0"
            step="1"
            value={origVocalDuckDb}
            oninput={(e) =>
              onDuckDbChange(Number.parseInt((e.currentTarget as HTMLInputElement).value, 10))}
            class="vp-slider"
          />
          <p class="vp-help">
            Controls how quiet original speech becomes under the narrator while keeping music and
            sound effects intact.
          </p>
        </div>

        <div class="vp-filter-bar">
          <div class="vp-search-wrap">
            <Search size={14} aria-hidden="true" />
            <input
              type="search"
              class="cui-field vp-search"
              placeholder="Search voices by name or style..."
              bind:value={voiceSearch}
            />
          </div>
          <div class="vp-filter-select">
            <LucianSelect
              id="{uid}-filter-gender"
              ariaLabel="Filter by gender"
              options={GENDER_FILTER_OPTIONS}
              bind:value={voiceGender}
            />
          </div>
          <div class="vp-filter-select">
            <LucianSelect
              id="{uid}-filter-accent"
              ariaLabel="Filter by accent"
              options={ACCENT_FILTER_OPTIONS}
              bind:value={voiceAccent}
            />
          </div>
          <Button variant="ghost" size="sm" loading={voicesLoading} onclick={onReloadVoices}>
            <RefreshCw size={13} aria-hidden="true" />
          </Button>
        </div>

        {#if voicesError}
          <p class="vp-error" role="alert">{voicesError}</p>
        {/if}

        <div class="vp-count-row">
          <span class="vp-help">
            Showing <strong class="mono">{filteredSingleVoices.length}</strong> of
            <strong class="mono">{voices.length}</strong> voices
            {#if activeTtsProvider}
              · Provider: <span class="mono">{activeTtsProvider}</span>
            {/if}
          </span>
          {#if defaultVoiceId}
            <Button variant="ghost" size="sm" onclick={() => onSelectDefaultVoice(null)}>
              Use Auto Voice
            </Button>
          {/if}
        </div>

        {#if voicesLoading && voices.length === 0}
          <p class="vp-help">Loading voices from Dubarr…</p>
        {:else if filteredSingleVoices.length === 0}
          <p class="vp-help">No voices match the current search or filters.</p>
        {:else}
          <div class="vp-list" role="listbox" aria-label="Narrator voices">
            {#each filteredSingleVoices as voice (voice.voice_id)}
              {@const selected = defaultVoiceId === voice.voice_id}
              {@const meta = voiceLabelMeta(voice)}
              <div class="vp-voice-row" class:is-selected={selected}>
                <button
                  type="button"
                  class="vp-voice-pick"
                  role="option"
                  aria-selected={selected}
                  onclick={() => onSelectDefaultVoice(voice.voice_id)}
                >
                  <span class="vp-voice-name">{voice.name}</span>
                  {#if meta}
                    <span class="vp-voice-meta">{meta}</span>
                  {/if}
                </button>
                <div class="vp-voice-actions">
                  {#if selected}
                    <Badge tone="success" size="xs">Selected</Badge>
                  {/if}
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={loadingVoiceId === voice.voice_id}
                    aria-label={playingVoiceId === voice.voice_id
                      ? `Pause preview for ${voice.name}`
                      : `Preview ${voice.name}`}
                    onclick={() => void togglePreview(voice.voice_id)}
                  >
                    {#if loadingVoiceId === voice.voice_id}
                      <Loader2 size={13} class="vp-spin" aria-hidden="true" />
                    {:else if playingVoiceId === voice.voice_id}
                      <Pause size={13} aria-hidden="true" />
                    {:else}
                      <Play size={13} aria-hidden="true" />
                    {/if}
                  </Button>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      {:else}
        <div class="vp-multi-head">
          <div class="vp-fallback-wrap">
            <span class="vp-label">Unknown Speaker Fallback</span>
            <LucianSelect
              id="{uid}-fallback"
              ariaLabel="Unknown Speaker Fallback"
              options={UNKNOWN_FALLBACK_OPTIONS}
              value={unknownFallbackStrategy}
              onchange={(v) => onUnknownFallbackChange(v as UnknownFallbackStrategy)}
            />
          </div>
          <div class="vp-multi-actions">
            {#if seriesBibleFromCache || seriesBibleExists}
              <Badge tone="success" size="xs" mono>
                {seriesBibleTokensUsed === 0 ? 'Cached · 0 tokens' : 'Bible Loaded'}
              </Badge>
            {/if}
            <Button variant="ghost" size="sm" loading={castingLoading} onclick={onReloadCasting}>
              <RefreshCw size={13} aria-hidden="true" />
              Refresh Cast
            </Button>
            {#if onRegenerateSeriesBible}
              <Button
                variant="secondary"
                size="sm"
                loading={bibleRegenerating}
                disabled={castingLoading || bibleSaving}
                onclick={onRegenerateSeriesBible}
              >
                <Sparkles size={13} aria-hidden="true" />
                Regenerate AI
              </Button>
            {/if}
            {#if onSaveSeriesBible}
              <Button
                variant="primary"
                size="sm"
                loading={bibleSaving}
                disabled={castingLoading || bibleRegenerating}
                onclick={onSaveSeriesBible}
              >
                <Save size={13} aria-hidden="true" />
                Save Bible
              </Button>
            {/if}
          </div>
        </div>

        {#if castingError}
          <p class="vp-error" role="alert">{castingError}</p>
        {/if}

        {#if castingLoading && castingCharacters.length === 0}
          <p class="vp-help">Loading character roster &amp; Series Localization Bible…</p>
        {:else if castingCharacters.length === 0}
          <p class="vp-help">
            No pre-cast roster is available yet. Dubarr will automatically detect speakers and
            assign matching voices during processing.
          </p>
        {:else}
          <div class="vp-cast-list">
            {#each castingCharacters as character (character.character_id)}
              {@const draft = characterDrafts[character.character_id]}
              {@const currentVoiceId =
                draft?.voice_id ?? preCastAssignments[character.character_id] ?? character.voice_id ?? ''}
              {@const currentLocked = draft?.locked ?? Boolean(character.locked)}
              {@const currentLocalized =
                draft?.localized_name ?? character.localized_name ?? ''}
              {@const currentPitch =
                draft?.pitch_shift ?? (typeof character.pitch_shift === 'number' ? character.pitch_shift : 1.0)}
              {@const displayName = character.character_name || character.name || 'Character'}
              {@const actorHint = [
                ...(character.actor_names ?? []),
                ...(character.actors ?? []),
              ]
                .filter((s, idx, arr) => typeof s === 'string' && s.trim().length > 0 && arr.indexOf(s) === idx)
                .join(', ')}
              {@const traits = [character.gender, character.age_group, character.role]
                .filter((s): s is string => typeof s === 'string' && s.trim().length > 0)
                .join(' · ')}
              {@const candidates = Array.isArray(character.top_candidates)
                ? character.top_candidates.slice(0, 3)
                : []}
              {@const rawCharImg = resolveCastImageUrl(character.character_image_url, 'w185')}
              {@const rawActorImg = resolveCastImageUrl(
                character.actor_image_url ?? character.profile_path,
                'w185',
              )}
              {@const charImg = rawCharImg && !brokenImages.has(rawCharImg) ? rawCharImg : null}
              {@const actorImg = rawActorImg && !brokenImages.has(rawActorImg) ? rawActorImg : null}
              {@const primaryImg = charImg || actorImg}
              {@const insetActorImg = charImg && actorImg && charImg !== actorImg ? actorImg : null}

              <div class="vp-cast-row" class:is-locked={currentLocked}>
                <div class="vp-cast-top">
                  <div class="vp-cast-identity">
                    <div
                      class="vp-avatar-frame {avatarToneClass(character)}"
                      title={actorHint ? `${displayName} — ${actorHint}` : displayName}
                    >
                      {#if primaryImg}
                        <img
                          src={primaryImg}
                          alt={charImg ? displayName : actorHint || displayName}
                          class="vp-avatar-img"
                          loading="lazy"
                          onerror={() => markImageBroken(primaryImg)}
                        />
                      {:else}
                        <span class="vp-avatar-fallback" aria-hidden="true">
                          {characterInitials(displayName)}
                        </span>
                      {/if}

                      {#if insetActorImg}
                        <span
                          class="vp-avatar-inset"
                          title={actorHint ? `Actor / Voice: ${actorHint}` : 'Actor / Voice'}
                        >
                          <img
                            src={insetActorImg}
                            alt={actorHint || `${displayName} actor`}
                            class="vp-avatar-img"
                            loading="lazy"
                            onerror={() => markImageBroken(insetActorImg)}
                          />
                        </span>
                      {/if}
                    </div>

                    <div class="vp-cast-info">
                      <div class="vp-cast-name-row">
                        <span class="vp-cast-name">{displayName}</span>
                        {#if currentLocked}
                          <Badge tone="success" size="xs">
                            <Lock size={10} aria-hidden="true" />
                            Locked
                          </Badge>
                        {/if}
                        {#if character.has_voiceprint}
                          <Badge tone="info" size="xs">Voiceprint</Badge>
                        {/if}
                      </div>
                      <div class="vp-cast-meta-line">
                        {#if actorHint}
                          <span class="vp-actor-label">{actorHint}</span>
                        {/if}
                        {#if actorHint && traits}
                          <span class="vp-meta-sep" aria-hidden="true">·</span>
                        {/if}
                        {#if traits}
                          <span class="vp-voice-meta">{traits}</span>
                        {/if}
                      </div>
                    </div>
                  </div>

                  <div class="vp-cast-controls">
                    <div class="vp-cast-select">
                      <LucianSelect
                        id="{uid}-cast-{character.character_id}"
                        ariaLabel="Voice for {displayName}"
                        options={buildCastVoiceOptions(character)}
                        value={currentVoiceId}
                        onchange={(v) => {
                          onAssignCharacterVoice(character.character_id, v);
                          const hit = voices.find((x) => x.voice_id === v);
                          onCharacterDraftChange?.(character.character_id, {
                            voice_id: v,
                            voice_name: hit?.name ?? '',
                          });
                        }}
                      />
                    </div>
                    <Button
                      variant={playingVoiceId === currentVoiceId && currentVoiceId ? 'secondary' : 'ghost'}
                      size="sm"
                      disabled={!currentVoiceId || loadingVoiceId === currentVoiceId}
                      aria-label="Preview voice for {displayName}"
                      onclick={() =>
                        void togglePreview(currentVoiceId, character.voice_sample_url)}
                    >
                      {#if loadingVoiceId === currentVoiceId && currentVoiceId}
                        <Loader2 size={13} class="vp-spin" aria-hidden="true" />
                      {:else if playingVoiceId === currentVoiceId && currentVoiceId}
                        <Pause size={13} aria-hidden="true" />
                      {:else}
                        <Play size={13} aria-hidden="true" />
                      {/if}
                    </Button>
                    {#if onCharacterDraftChange}
                      <Button
                        variant={currentLocked ? 'secondary' : 'ghost'}
                        size="sm"
                        aria-label={currentLocked ? `Unlock ${displayName}` : `Lock ${displayName}`}
                        onclick={() =>
                          onCharacterDraftChange?.(character.character_id, {
                            locked: !currentLocked,
                          })}
                      >
                        {#if currentLocked}
                          <Lock size={13} aria-hidden="true" />
                        {:else}
                          <Unlock size={13} aria-hidden="true" />
                        {/if}
                      </Button>
                    {/if}
                  </div>
                </div>

                {#if onCharacterDraftChange || candidates.length > 0}
                  <div class="vp-cast-sub">
                    {#if onCharacterDraftChange}
                      <div class="vp-inline-drafts">
                        <label class="vp-inline-field">
                          <span class="vp-inline-key">VN</span>
                          <input
                            type="text"
                            class="cui-field vp-inline-input vp-inline-name"
                            placeholder="Localized name..."
                            value={currentLocalized}
                            oninput={(e) =>
                              onCharacterDraftChange?.(character.character_id, {
                                localized_name: (e.currentTarget as HTMLInputElement).value,
                              })}
                          />
                        </label>
                        <label class="vp-inline-field">
                          <span class="vp-inline-key">Pitch</span>
                          <input
                            type="number"
                            min="0.7"
                            max="1.4"
                            step="0.05"
                            class="cui-field vp-inline-input vp-inline-pitch mono"
                            value={currentPitch}
                            oninput={(e) => {
                              const n = Number.parseFloat(
                                (e.currentTarget as HTMLInputElement).value,
                              );
                              if (Number.isFinite(n)) {
                                onCharacterDraftChange?.(character.character_id, {
                                  pitch_shift: Math.max(0.7, Math.min(1.4, n)),
                                });
                              }
                            }}
                          />
                        </label>
                      </div>
                    {/if}

                    {#if candidates.length > 0}
                      <div class="vp-candidates">
                        {#each candidates as cand (cand.voice_id)}
                          {@const candName = cand.voice_name || cand.name || cand.voice_id}
                          {@const candActive = currentVoiceId === cand.voice_id}
                          <div class="vp-cand-chip" class:is-active={candActive}>
                            <button
                              type="button"
                              class="vp-cand-pick"
                              title={candName}
                              onclick={() => {
                                onAssignCharacterVoice(character.character_id, cand.voice_id);
                                onCharacterDraftChange?.(character.character_id, {
                                  voice_id: cand.voice_id,
                                  voice_name: candName,
                                });
                              }}
                            >
                              {shortVoiceName(candName)}
                            </button>
                            <button
                              type="button"
                              class="vp-cand-play"
                              disabled={loadingVoiceId === cand.voice_id}
                              aria-label="Preview {candName}"
                              onclick={() =>
                                void togglePreview(cand.voice_id, cand.voice_sample_url)}
                            >
                              {#if loadingVoiceId === cand.voice_id}
                                <Loader2 size={10} class="vp-spin" aria-hidden="true" />
                              {:else if playingVoiceId === cand.voice_id}
                                <Pause size={10} aria-hidden="true" />
                              {:else}
                                <Play size={10} aria-hidden="true" />
                              {/if}
                            </button>
                          </div>
                        {/each}
                      </div>
                    {/if}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}

        {#if onToneStyleChange || onGlossaryChange || onForbiddenTermsChange || onHonorificPairsChange}
          <div class="vp-bible-section">
            <button
              type="button"
              class="vp-bible-toggle"
              aria-expanded={bibleRulesOpen}
              onclick={() => (bibleRulesOpen = !bibleRulesOpen)}
            >
              <span class="vp-trigger-left">
                {#if bibleRulesOpen}
                  <ChevronDown size={14} aria-hidden="true" />
                {:else}
                  <ChevronRight size={14} aria-hidden="true" />
                {/if}
                <span class="vp-label">Series Localization Bible Rules</span>
                <Badge tone="neutral" size="xs" mono>
                  {glossaryEntries.length} glossary · {honorificEntries.length} honorifics
                </Badge>
              </span>
            </button>

            {#if bibleRulesOpen}
              <div class="vp-bible-rules">
                {#if onToneStyleChange}
                  <label class="vp-mini-field">
                    <span>Tone &amp; Style</span>
                    <input
                      type="text"
                      class="cui-field vp-mini-input"
                      placeholder="e.g. warm family, energetic anime, formal historical"
                      value={seriesBibleToneStyle}
                      oninput={(e) =>
                        onToneStyleChange?.((e.currentTarget as HTMLInputElement).value)}
                    />
                  </label>
                {/if}

                {#if onForbiddenTermsChange}
                  <label class="vp-mini-field">
                    <span>Forbidden Terms (comma-separated)</span>
                    <input
                      type="text"
                      class="cui-field vp-mini-input"
                      placeholder="e.g. informal, slang"
                      value={seriesBibleForbiddenTerms.join(', ')}
                      oninput={(e) => {
                        const list = (e.currentTarget as HTMLInputElement).value
                          .split(',')
                          .map((s) => s.trim())
                          .filter(Boolean);
                        onForbiddenTermsChange?.(list);
                      }}
                    />
                  </label>
                {/if}

                {#if onGlossaryChange}
                  <div class="vp-rule-block">
                    <span class="vp-cand-label">Glossary Terms ({glossaryEntries.length})</span>
                    {#if glossaryEntries.length > 0}
                      <div class="vp-rule-list">
                        {#each glossaryEntries as [k, v] (k)}
                          <div class="vp-rule-row">
                            <span class="mono">{k}</span>
                            <span class="vp-voice-meta">→</span>
                            <span>{v}</span>
                            <button
                              type="button"
                              class="vp-rule-del"
                              aria-label="Remove glossary term {k}"
                              onclick={() => removeGlossaryTerm(k)}
                            >
                              <Trash2 size={12} aria-hidden="true" />
                            </button>
                          </div>
                        {/each}
                      </div>
                    {/if}
                    <div class="vp-rule-add">
                      <input
                        type="text"
                        class="cui-field vp-mini-input"
                        placeholder="Original term"
                        bind:value={newGlossaryKey}
                      />
                      <input
                        type="text"
                        class="cui-field vp-mini-input"
                        placeholder="Vietnamese translation"
                        bind:value={newGlossaryVal}
                      />
                      <Button variant="ghost" size="sm" onclick={addGlossaryTerm}>
                        <Plus size={12} aria-hidden="true" /> Add
                      </Button>
                    </div>
                  </div>
                {/if}

                {#if onHonorificPairsChange}
                  <div class="vp-rule-block">
                    <span class="vp-cand-label">Honorific Pairs ({honorificEntries.length})</span>
                    {#if honorificEntries.length > 0}
                      <div class="vp-rule-list">
                        {#each honorificEntries as entry (`${entry.from}:${entry.to}`)}
                          <div class="vp-rule-row">
                            <span>{entry.from} → {entry.to}:</span>
                            <span class="mono">{entry.pair}</span>
                            <button
                              type="button"
                              class="vp-rule-del"
                              aria-label="Remove honorific {entry.from} to {entry.to}"
                              onclick={() => removeHonorificPair(entry.from, entry.to)}
                            >
                              <Trash2 size={12} aria-hidden="true" />
                            </button>
                          </div>
                        {/each}
                      </div>
                    {/if}
                    <div class="vp-rule-add vp-rule-add-3">
                      <input
                        type="text"
                        class="cui-field vp-mini-input"
                        placeholder="Speaker"
                        bind:value={newHonorificFrom}
                      />
                      <input
                        type="text"
                        class="cui-field vp-mini-input"
                        placeholder="Listener"
                        bind:value={newHonorificTo}
                      />
                      <input
                        type="text"
                        class="cui-field vp-mini-input"
                        placeholder="e.g. I / you (formal)"
                        bind:value={newHonorificPair}
                      />
                      <Button variant="ghost" size="sm" onclick={addHonorificPair}>
                        <Plus size={12} aria-hidden="true" /> Add
                      </Button>
                    </div>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</section>

<style>
  .vp-hidden-audio {
    display: none;
  }
  :global(.vp-spin) {
    animation: vp-spin 0.8s linear infinite;
  }
  @keyframes vp-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .vp-card {
    position: relative;
    z-index: 1;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    overflow: visible;
  }
  .vp-card:has(:global(.u031-wrap.is-open)) {
    z-index: 30;
  }
  .vp-card.is-open {
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-line));
  }
  .vp-trigger {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.65rem 0.85rem;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: left;
    font-size: var(--cui-text-sm);
  }
  .vp-trigger:hover {
    background: var(--cui-surface-hover);
  }
  .vp-trigger-left {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    flex-wrap: wrap;
  }
  .vp-title {
    font-weight: 600;
  }
  .vp-hint {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .vp-body {
    border-top: 1px solid var(--cui-line);
    padding: 0.75rem 0.85rem;
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }
  .vp-preview-alert {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.45rem 0.65rem;
    border: 1px solid color-mix(in srgb, var(--cui-warning, #f59e0b) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-warning, #f59e0b) 10%, transparent);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }
  .vp-alert-close {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    padding: 2px;
  }
  .vp-alert-close:hover {
    color: var(--cui-text-primary);
  }
  .vp-duck-row {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    padding-bottom: var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-line);
  }
  .vp-duck-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }
  .vp-label {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  .vp-duck-value {
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
    font-weight: 600;
  }
  .vp-slider {
    width: 100%;
    accent-color: var(--cui-primary);
  }
  .vp-help {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .vp-error {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }
  .vp-filter-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .vp-search-wrap {
    flex: 1 1 200px;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding-inline: 0.55rem;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
  }
  .vp-search {
    flex: 1;
    border: 0;
    background: transparent;
    padding-inline: 0;
    font-size: var(--cui-text-sm);
  }
  .vp-search:focus {
    outline: none;
    box-shadow: none;
  }
  .vp-filter-select {
    font-size: var(--cui-text-xs);
    min-width: 118px;
  }
  .vp-count-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }
  .vp-list,
  .vp-cast-list {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
  }
  .vp-voice-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.5rem 0.65rem;
    border-top: 1px solid var(--cui-line);
  }
  .vp-voice-row:first-child {
    border-top: 0;
  }
  .vp-voice-row.is-selected {
    background: color-mix(in srgb, var(--cui-success) 10%, transparent);
  }
  .vp-voice-pick {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.1rem;
    border: 0;
    background: transparent;
    color: inherit;
    cursor: pointer;
    text-align: left;
    padding: 0;
  }
  .vp-voice-name {
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
  }
  .vp-voice-meta {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }
  .vp-voice-actions,
  .vp-cast-controls {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    flex-shrink: 0;
  }
  .vp-multi-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding-bottom: 0.55rem;
    border-bottom: 1px solid var(--cui-line);
  }
  .vp-fallback-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    flex: 1 1 220px;
  }
  .vp-multi-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }

  /* Tight 2-row flat Obsidian cast row with framed avatar */
  .vp-cast-row {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.6rem 0.75rem;
    border-top: 1px solid var(--cui-line);
    transition: background-color 0.12s ease;
  }
  .vp-cast-row:first-child {
    border-top: 0;
  }
  .vp-cast-row:hover {
    background: color-mix(in srgb, var(--cui-primary) 3%, transparent);
  }
  .vp-cast-row.is-locked {
    box-shadow: inset 2px 0 0 var(--cui-success);
  }
  .vp-cast-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
  }
  .vp-cast-identity {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-width: 0;
    flex: 1;
  }
  .vp-avatar-frame {
    position: relative;
    width: 48px;
    height: 48px;
    flex: 0 0 48px;
    border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-surface-2, var(--cui-surface-1)) 88%, var(--cui-primary) 6%);
    overflow: visible;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .vp-avatar-frame.is-female {
    border-color: color-mix(in srgb, #f472b6 36%, var(--cui-line));
  }
  .vp-avatar-frame.is-narrator {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-line));
  }
  .vp-avatar-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: top center;
    border-radius: 3px;
    display: block;
  }
  .vp-avatar-fallback {
    font-size: 0.85rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    color: var(--cui-primary);
    user-select: none;
  }
  .vp-avatar-frame.is-female .vp-avatar-fallback {
    color: #f472b6;
  }
  .vp-avatar-inset {
    position: absolute;
    right: -5px;
    bottom: -5px;
    width: 22px;
    height: 22px;
    border-radius: 999px;
    border: 2px solid var(--cui-surface-0);
    box-shadow: 0 0 0 1px var(--cui-primary);
    overflow: hidden;
    background: var(--cui-surface-1);
  }
  .vp-avatar-inset .vp-avatar-img {
    border-radius: 999px;
  }
  .vp-cast-info {
    display: flex;
    flex-direction: column;
    gap: 0.12rem;
    min-width: 0;
  }
  .vp-cast-name-row {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    flex-wrap: wrap;
  }
  .vp-cast-name {
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
    line-height: 1.25;
  }
  .vp-cast-meta-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.3rem;
    line-height: 1.2;
  }
  .vp-actor-label {
    font-size: 0.72rem;
    color: var(--cui-text-primary);
    opacity: 0.82;
  }
  .vp-meta-sep {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    opacity: 0.6;
  }
  .vp-cast-select {
    font-size: var(--cui-text-xs);
    min-width: 190px;
    max-width: 240px;
  }
  .vp-cast-sub {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding-left: calc(48px + 0.75rem);
  }
  .vp-inline-drafts {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
  .vp-inline-field {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
  }
  .vp-inline-key {
    font-size: 0.68rem;
    font-weight: 600;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .vp-inline-input {
    min-height: 28px;
    height: 28px;
    padding: 2px 7px;
    font-size: 0.74rem;
  }
  .vp-inline-name {
    width: 155px;
  }
  .vp-inline-pitch {
    width: 66px;
  }
  .vp-candidates {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }
  .vp-cand-chip {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--cui-line);
    border-radius: 3px;
    background: transparent;
  }
  .vp-cand-chip.is-active {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
  }
  .vp-cand-pick,
  .vp-cand-play {
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font-size: 0.7rem;
    padding: 0.2rem 0.4rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    line-height: 1.2;
  }
  .vp-cand-pick:hover {
    color: var(--cui-primary);
  }
  .vp-cand-play {
    border-left: 1px solid var(--cui-line);
    color: var(--cui-primary);
    padding-inline: 0.32rem;
  }
  .vp-cand-play:disabled {
    opacity: 0.5;
    cursor: wait;
  }
  .vp-cand-label {
    font-size: 0.7rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
  }

  /* Collapsible Series Localization Bible Rules */
  .vp-bible-section {
    border-top: 1px solid var(--cui-line);
    padding-top: 0.45rem;
  }
  .vp-bible-toggle {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.35rem 0.1rem;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: left;
  }
  .vp-bible-toggle:hover .vp-label {
    color: var(--cui-primary);
  }
  .vp-bible-rules {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding-top: 0.5rem;
  }
  .vp-mini-field {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    font-size: 0.7rem;
    color: var(--cui-text-secondary);
  }
  .vp-mini-input {
    font-size: var(--cui-text-xs);
    min-height: 32px;
    padding: 4px 8px;
  }
  .vp-rule-block {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .vp-rule-list {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .vp-rule-row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: var(--cui-text-xs);
    padding: 0.25rem 0.5rem;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
  }
  .vp-rule-del {
    margin-left: auto;
    border: 0;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 2px;
  }
  .vp-rule-del:hover {
    color: var(--cui-tone-danger-fg);
  }
  .vp-rule-add {
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    gap: 0.35rem;
    align-items: center;
  }
  .vp-rule-add-3 {
    grid-template-columns: 1fr 1fr 1fr auto;
  }

  @media (max-width: 720px) {
    .vp-cast-top {
      flex-direction: column;
      align-items: stretch;
      gap: 0.5rem;
    }
    .vp-cast-select {
      max-width: none;
      flex: 1;
      min-width: 0;
    }
    .vp-cast-sub {
      padding-left: 0;
    }
    .vp-inline-name {
      width: 135px;
    }
    .vp-rule-add,
    .vp-rule-add-3 {
      grid-template-columns: 1fr;
    }
  }
</style>
