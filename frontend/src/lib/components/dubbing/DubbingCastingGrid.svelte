<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import {
    AlertTriangle,
    Loader2,
    Lock,
    Pause,
    Play,
    RefreshCw,
    Search,
    SlidersHorizontal,
    Sparkles,
    Volume2,
    X,
  } from 'lucide-svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import {
    fetchDubbingVoiceSample,
    voiceSampleUrl,
    type DubbingVoice,
    type DynamicSelectOption,
    type UnknownFallbackStrategy,
    type WizardCastingCharacter,
  } from '$lib/api/dubbing';
  import { characterInitials, resolveCastImageUrl } from './dubbingCastHelpers';
  import DubbingCastEditModal from './DubbingCastEditModal.svelte';
  import type { SeriesBibleCharacterDraft } from './DubbingVoicePicker.svelte';
  import {
    filterVoices,
    UNKNOWN_FALLBACK_OPTIONS,
    type VoiceMode,
  } from './dubbingWizardHelpers';

  interface Props {
    voiceMode: VoiceMode;
    accent: string;
    accentOptions: DynamicSelectOption[];
    activeTtsProvider: string;
    voices: DubbingVoice[];
    voicesLoading: boolean;
    voicesError: string;
    defaultVoiceId: string | null;
    origVocalDuckDb: number;
    castingCharacters: WizardCastingCharacter[];
    castingLoading: boolean;
    castingError: string;
    hasSeriesMemory: boolean;
    preCastAssignments: Record<string, string>;
    characterDrafts: Record<string, SeriesBibleCharacterDraft>;
    unknownFallbackStrategy: UnknownFallbackStrategy;
    onVoiceModeChange: (mode: VoiceMode) => void;
    onAccentChange: (accent: string) => void;
    onSelectDefaultVoice: (voiceId: string | null) => void;
    onDuckDbChange: (db: number) => void;
    onReloadVoices: () => void;
    onAssignCharacterVoice: (characterId: string, voiceId: string) => void;
    onCharacterDraftChange: (characterId: string, patch: Partial<SeriesBibleCharacterDraft>) => void;
    onUnknownFallbackChange: (strategy: UnknownFallbackStrategy) => void;
    onReloadCasting: () => void;
  }

  let {
    voiceMode,
    accent,
    accentOptions,
    activeTtsProvider,
    voices,
    voicesLoading,
    voicesError,
    defaultVoiceId,
    origVocalDuckDb,
    castingCharacters,
    castingLoading,
    castingError,
    hasSeriesMemory,
    preCastAssignments,
    characterDrafts,
    unknownFallbackStrategy,
    onVoiceModeChange,
    onAccentChange,
    onSelectDefaultVoice,
    onDuckDbChange,
    onReloadVoices,
    onAssignCharacterVoice,
    onCharacterDraftChange,
    onUnknownFallbackChange,
    onReloadCasting,
  }: Props = $props();

  const uid = $props.id();

  // Single-narrator local filters
  let voiceSearch = $state('');
  let voiceGender = $state('all');
  let voiceAccent = $state('all');

  // Extra modal for editing one character's advanced casting
  let editingCharId = $state<string | null>(null);
  const editingCharacter = $derived(
    editingCharId
      ? (castingCharacters.find((c) => c.character_id === editingCharId) ?? null)
      : null,
  );
  const editingDraft = $derived(
    editingCharId ? (characterDrafts[editingCharId] ?? null) : null,
  );
  const editingAssignedVoiceId = $derived.by(() => {
    if (!editingCharacter) return '';
    const d = characterDrafts[editingCharacter.character_id];
    return d?.voice_id ?? preCastAssignments[editingCharacter.character_id] ?? editingCharacter.voice_id ?? '';
  });

  // Portrait broken tracker
  const brokenImages = new SvelteSet<string>();

  // Reliable voice demo playback via API helper -> Blob URL with cache & error alert
  let playingVoiceId = $state<string | null>(null);
  let loadingVoiceId = $state<string | null>(null);
  let previewError = $state('');
  let audioEl = $state<HTMLAudioElement | null>(null);
  const blobUrlCache = new Map<string, string>();
  let previewAbort: AbortController | null = null;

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

  const filteredSingleVoices = $derived(
    filterVoices({ voices, search: voiceSearch, gender: voiceGender, accent: voiceAccent }),
  );

  const assignedCount = $derived(
    castingCharacters.filter((c) => {
      const d = characterDrafts[c.character_id];
      return Boolean(d?.voice_id || preCastAssignments[c.character_id] || c.voice_id);
    }).length,
  );

  function shortVoiceName(name: string | null | undefined): string {
    if (!name) return 'Auto';
    const trimmed = name.trim();
    const dashIdx = trimmed.indexOf(' - ');
    return dashIdx > 0 ? trimmed.slice(0, dashIdx) : trimmed;
  }

  function resolvePreviewCandidates(voiceId: string, sampleUrlHint?: string | null): string[] {
    const out: string[] = [];
    const primary = voiceSampleUrl(voiceId, activeTtsProvider);
    if (primary) out.push(primary);
    if (sampleUrlHint && sampleUrlHint.startsWith('/api/v1/voices/')) {
      const mapped = sampleUrlHint.replace('/api/v1/voices/', '/api/dubbing/voices/');
      if (!out.includes(mapped)) out.push(mapped);
    }
    const voice = voices.find((v) => v.voice_id === voiceId);
    const previewUrl = voice && typeof voice.preview_url === 'string' ? voice.preview_url.trim() : '';
    if (previewUrl && /^https:\/\//i.test(previewUrl) && !out.includes(previewUrl)) {
      out.push(previewUrl);
    }
    return out;
  }

  async function extractPreviewError(res: Response): Promise<string> {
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
        if (raw.trim()) return `Voice preview unavailable (HTTP ${res.status}): ${raw.trim()}`;
      } catch {
        // Fallback below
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
    audioEl?.pause();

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
        try {
          if (/^https:\/\//i.test(url) && audioEl) {
            audioEl.src = url;
            audioEl.currentTime = 0;
            playingVoiceId = voiceId;
            await audioEl.play();
            loadingVoiceId = null;
            return;
          }
          const sample = await fetchDubbingVoiceSample(url, signal);
          if (!sample.ok) {
            lastError = await extractPreviewError(sample.response);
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
      if (!signal.aborted) loadingVoiceId = null;
    }
  }

  function voiceLabelMeta(voice: DubbingVoice): string {
    const labels = (voice.labels && typeof voice.labels === 'object' ? voice.labels : {}) as Record<
      string,
      unknown
    >;
    return [labels.gender, labels.accent ?? labels.region, labels.age]
      .filter((x): x is string => typeof x === 'string' && x.trim().length > 0)
      .map((x) => x.trim())
      .join(' · ');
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
  class="cg-hidden-audio"
  onended={() => (playingVoiceId = null)}
  onerror={() => {
    if (playingVoiceId) {
      previewError = 'Audio decoder could not play this voice sample.';
      playingVoiceId = null;
    }
  }}
></audio>

<div class="cg-root">
  <!-- Compact toolbar -->
  <div class="cg-toolbar">
    <div class="cg-seg-row" role="radiogroup" aria-label="Voice mode">
      <button
        type="button"
        role="radio"
        aria-checked={voiceMode === 'multi_voice'}
        class="cg-seg-btn"
        class:is-selected={voiceMode === 'multi_voice'}
        onclick={() => onVoiceModeChange('multi_voice')}
      >
        <Sparkles size={13} aria-hidden="true" />
        Multi-Voice
      </button>
      <button
        type="button"
        role="radio"
        aria-checked={voiceMode === 'single_voice'}
        class="cg-seg-btn"
        class:is-selected={voiceMode === 'single_voice'}
        onclick={() => onVoiceModeChange('single_voice')}
      >
        Single Narrator
      </button>
    </div>

    <div class="cg-toolbar-right">
      <div class="cg-select-wrap">
        <LucianSelect
          id="{uid}-accent"
          ariaLabel="Vietnamese Accent"
          options={accentOptions}
          value={accent}
          onchange={onAccentChange}
        />
      </div>

      {#if voiceMode === 'multi_voice'}
        <div class="cg-select-wrap cg-select-wide">
          <LucianSelect
            id="{uid}-fallback"
            ariaLabel="Unknown Speaker Fallback"
            options={UNKNOWN_FALLBACK_OPTIONS}
            value={unknownFallbackStrategy}
            onchange={(v) => onUnknownFallbackChange(v as UnknownFallbackStrategy)}
          />
        </div>
        <Button variant="ghost" size="sm" loading={castingLoading} onclick={onReloadCasting}>
          <RefreshCw size={13} aria-hidden="true" />
          Refresh
        </Button>
      {/if}
    </div>
  </div>

  {#if previewError}
    <div class="cg-preview-alert" role="alert">
      <AlertTriangle size={13} aria-hidden="true" />
      <span>{previewError}</span>
      <button
        type="button"
        class="cg-alert-close"
        aria-label="Dismiss preview error"
        onclick={() => (previewError = '')}
      >
        <X size={12} aria-hidden="true" />
      </button>
    </div>
  {/if}

  {#if voiceMode === 'multi_voice'}
    <div class="cg-subbar">
      <span class="cg-hint">
        Click any character avatar to customize voice, Vietnamese name, pitch, or lock.
      </span>
      <div class="cg-badges">
        {#if castingCharacters.length > 0}
          <Badge tone="info" size="xs" mono>{assignedCount} / {castingCharacters.length} cast</Badge>
        {/if}
        {#if hasSeriesMemory}
          <Badge tone="success" size="xs">Series Memory</Badge>
        {/if}
      </div>
    </div>

    {#if castingError}
      <p class="cg-error" role="alert">{castingError}</p>
    {/if}

    {#if castingLoading && castingCharacters.length === 0}
      <div class="cg-empty">Loading character cast…</div>
    {:else if castingCharacters.length === 0}
      <div class="cg-empty">
        No pre-cast roster is available yet. Dubarr will detect speakers and assign voices automatically.
      </div>
    {:else}
      <div class="cg-grid">
        {#each castingCharacters as character (character.character_id)}
          {@const draft = characterDrafts[character.character_id]}
          {@const currentVoiceId =
            draft?.voice_id ?? preCastAssignments[character.character_id] ?? character.voice_id ?? ''}
          {@const currentVoiceName =
            draft?.voice_name ||
            voices.find((v) => v.voice_id === currentVoiceId)?.name ||
            character.voice_name ||
            character.recommended_voice_name ||
            'Auto'}
          {@const currentLocked = draft?.locked ?? Boolean(character.locked)}
          {@const currentLocalized = draft?.localized_name ?? character.localized_name ?? ''}
          {@const displayName = character.character_name || character.name || 'Character'}
          {@const actorHint = [...(character.actor_names ?? []), ...(character.actors ?? [])]
            .filter((s, idx, arr) => typeof s === 'string' && s.trim().length > 0 && arr.indexOf(s) === idx)
            .join(', ')}
          {@const rawCharImg = resolveCastImageUrl(character.character_image_url, 'w185')}
          {@const rawActorImg = resolveCastImageUrl(
            character.actor_image_url ?? character.profile_path,
            'w185',
          )}
          {@const charImg = rawCharImg && !brokenImages.has(rawCharImg) ? rawCharImg : null}
          {@const actorImg = rawActorImg && !brokenImages.has(rawActorImg) ? rawActorImg : null}
          {@const primaryImg = charImg || actorImg}
          {@const insetActorImg = charImg && actorImg && charImg !== actorImg ? actorImg : null}
          {@const isPlaying = Boolean(currentVoiceId && playingVoiceId === currentVoiceId)}
          {@const isLoading = Boolean(currentVoiceId && loadingVoiceId === currentVoiceId)}

          <div class="cg-tile" class:is-locked={currentLocked}>
            <div class="cg-tile-top">
              <button
                type="button"
                class="cg-avatar-btn {avatarToneClass(character)}"
                title="Edit casting for {displayName}"
                aria-label="Edit casting for {displayName}"
                onclick={() => (editingCharId = character.character_id)}
              >
                {#if primaryImg}
                  <img
                    src={primaryImg}
                    alt={charImg ? displayName : actorHint || displayName}
                    class="cg-avatar-img"
                    loading="lazy"
                    onerror={() => brokenImages.add(primaryImg)}
                  />
                {:else}
                  <span class="cg-avatar-fallback">{characterInitials(displayName)}</span>
                {/if}

                {#if insetActorImg}
                  <span class="cg-avatar-inset">
                    <img
                      src={insetActorImg}
                      alt={actorHint || displayName}
                      class="cg-avatar-img"
                      loading="lazy"
                      onerror={() => brokenImages.add(insetActorImg)}
                    />
                  </span>
                {/if}
              </button>

              <div class="cg-tile-meta">
                <div class="cg-name-row">
                  <span class="cg-name" title={displayName}>{displayName}</span>
                  {#if currentLocked}
                    <Lock size={11} class="cg-lock-icon" aria-label="Locked" />
                  {/if}
                </div>
                {#if currentLocalized && currentLocalized !== displayName}
                  <span class="cg-vn-name" title={currentLocalized}>{currentLocalized}</span>
                {/if}
                {#if actorHint}
                  <span class="cg-actor" title={actorHint}>{actorHint}</span>
                {/if}
              </div>
            </div>

            <div class="cg-tile-foot">
              <span class="cg-voice-label" title={currentVoiceName}>
                {shortVoiceName(currentVoiceName)}
              </span>
              <div class="cg-tile-btns">
                <button
                  type="button"
                  class="cg-icon-btn"
                  class:is-active={isPlaying}
                  disabled={!currentVoiceId || isLoading}
                  title={isPlaying ? 'Pause sample' : 'Play sample'}
                  aria-label="Preview voice for {displayName}"
                  onclick={() => void togglePreview(currentVoiceId, character.voice_sample_url)}
                >
                  {#if isLoading}
                    <Loader2 size={12} class="vp-spin" aria-hidden="true" />
                  {:else if isPlaying}
                    <Pause size={12} aria-hidden="true" />
                  {:else}
                    <Play size={12} aria-hidden="true" />
                  {/if}
                </button>
                <button
                  type="button"
                  class="cg-icon-btn"
                  title="Edit character casting"
                  aria-label="Configure {displayName}"
                  onclick={() => (editingCharId = character.character_id)}
                >
                  <SlidersHorizontal size={12} aria-hidden="true" />
                </button>
              </div>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  {:else}
    <!-- Single Narrator mode -->
    <div class="cg-duck-row">
      <div class="cg-duck-head">
        <label for="{uid}-duck" class="cg-label">
          <Volume2 size={13} aria-hidden="true" />
          Original Vocal Volume (Ducking)
        </label>
        <span class="cg-duck-val mono">{origVocalDuckDb} dB</span>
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
        class="cg-slider"
      />
    </div>

    <div class="cg-filter-bar">
      <div class="cg-search-wrap">
        <Search size={14} aria-hidden="true" />
        <input
          type="search"
          class="cui-field cg-search"
          placeholder="Search voices by name or style..."
          bind:value={voiceSearch}
        />
      </div>
      <div class="cg-select-wrap">
        <LucianSelect
          id="{uid}-filter-gender"
          ariaLabel="Filter by gender"
          options={GENDER_FILTER_OPTIONS}
          bind:value={voiceGender}
        />
      </div>
      <div class="cg-select-wrap">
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
      <p class="cg-error" role="alert">{voicesError}</p>
    {/if}

    <div class="cg-voice-list" role="listbox" aria-label="Narrator voices">
      {#if voicesLoading && voices.length === 0}
        <div class="cg-empty">Loading voices from Dubarr…</div>
      {:else if filteredSingleVoices.length === 0}
        <div class="cg-empty">No voices match the current search or filters.</div>
      {:else}
        {#each filteredSingleVoices as voice (voice.voice_id)}
          {@const selected = defaultVoiceId === voice.voice_id}
          {@const meta = voiceLabelMeta(voice)}
          <div class="cg-voice-row" class:is-selected={selected}>
            <button
              type="button"
              class="cg-voice-pick"
              role="option"
              aria-selected={selected}
              onclick={() => onSelectDefaultVoice(voice.voice_id)}
            >
              <span class="cg-name">{voice.name}</span>
              {#if meta}
                <span class="cg-actor">{meta}</span>
              {/if}
            </button>
            <div class="cg-tile-btns">
              {#if selected}
                <Badge tone="success" size="xs">Selected</Badge>
              {/if}
              <button
                type="button"
                class="cg-icon-btn"
                class:is-active={playingVoiceId === voice.voice_id}
                disabled={loadingVoiceId === voice.voice_id}
                aria-label="Preview {voice.name}"
                onclick={() => void togglePreview(voice.voice_id)}
              >
                {#if loadingVoiceId === voice.voice_id}
                  <Loader2 size={12} class="vp-spin" aria-hidden="true" />
                {:else if playingVoiceId === voice.voice_id}
                  <Pause size={12} aria-hidden="true" />
                {:else}
                  <Play size={12} aria-hidden="true" />
                {/if}
              </button>
            </div>
          </div>
        {/each}
      {/if}
    </div>
  {/if}
</div>

<DubbingCastEditModal
  character={editingCharacter}
  draft={editingDraft}
  {voices}
  assignedVoiceId={editingAssignedVoiceId}
  {playingVoiceId}
  {loadingVoiceId}
  {brokenImages}
  onImageBroken={(url) => brokenImages.add(url)}
  onPreviewVoice={(vId, hint) => void togglePreview(vId, hint)}
  onAssignVoice={onAssignCharacterVoice}
  onDraftChange={onCharacterDraftChange}
  onClose={() => (editingCharId = null)}
/>

<style>
  .cg-hidden-audio {
    display: none;
  }
  :global(.vp-spin) {
    animation: cg-spin 0.8s linear infinite;
  }
  @keyframes cg-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .cg-root {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }
  .cg-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
    padding-bottom: 0.65rem;
    border-bottom: 1px solid var(--cui-line);
  }
  .cg-toolbar-right {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
  .cg-seg-row {
    display: inline-flex;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
  }
  .cg-seg-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.38rem 0.7rem;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    cursor: pointer;
  }
  .cg-seg-btn.is-selected {
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
  }
  .cg-select-wrap {
    min-width: 132px;
  }
  .cg-select-wide {
    min-width: 176px;
  }
  .cg-preview-alert {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.45rem 0.65rem;
    border: 1px solid color-mix(in srgb, var(--cui-warning, #f59e0b) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-warning, #f59e0b) 10%, transparent);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }
  .cg-alert-close {
    margin-left: auto;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    padding: 2px;
  }
  .cg-subbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
  }
  .cg-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .cg-badges {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
  }
  .cg-error {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }
  .cg-empty {
    padding: 1.75rem 1rem;
    text-align: center;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    border: 1px dashed var(--cui-line);
    background: var(--cui-surface-0);
  }

  /* Compact Cast Grid Table */
  .cg-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(235px, 1fr));
    gap: 0.6rem;
    max-height: 360px;
    overflow-y: auto;
    padding: 2px;
  }
  .cg-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.6rem;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .cg-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-0));
  }
  .cg-tile.is-locked {
    box-shadow: inset 2px 0 0 var(--cui-success);
  }
  .cg-tile-top {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    min-width: 0;
  }
  .cg-avatar-btn {
    position: relative;
    width: 52px;
    height: 52px;
    flex: 0 0 52px;
    padding: 0;
    border-radius: 5px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-line));
    background: var(--cui-surface-1);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: border-color 0.14s ease, box-shadow 0.14s ease, transform 0.14s ease;
  }
  .cg-avatar-btn:hover {
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 26%, transparent);
    transform: translateY(-1px);
  }
  .cg-avatar-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .cg-avatar-btn.is-female {
    border-color: color-mix(in srgb, #f472b6 38%, var(--cui-line));
  }
  .cg-avatar-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: top center;
    border-radius: 4px;
    display: block;
  }
  .cg-avatar-fallback {
    font-size: 0.85rem;
    font-weight: 700;
    color: var(--cui-primary);
  }
  .cg-avatar-btn.is-female .cg-avatar-fallback {
    color: #f472b6;
  }
  .cg-avatar-inset {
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
  .cg-avatar-inset .cg-avatar-img {
    border-radius: 999px;
  }
  .cg-tile-meta {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
    min-width: 0;
    flex: 1;
  }
  .cg-name-row {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    min-width: 0;
  }
  .cg-name {
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.cg-lock-icon) {
    color: var(--cui-success);
    flex-shrink: 0;
  }
  .cg-vn-name {
    font-size: 0.72rem;
    color: var(--cui-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cg-actor {
    font-size: 0.7rem;
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cg-tile-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    padding-top: 0.4rem;
    border-top: 1px solid color-mix(in srgb, var(--cui-line) 75%, transparent);
  }
  .cg-voice-label {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .cg-tile-btns {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    flex-shrink: 0;
  }
  .cg-icon-btn {
    width: 26px;
    height: 26px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--cui-line);
    border-radius: 3px;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition: border-color 0.12s ease, color 0.12s ease, background-color 0.12s ease;
  }
  .cg-icon-btn:hover:not(:disabled) {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
  }
  .cg-icon-btn.is-active {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
  }
  .cg-icon-btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  /* Single Narrator */
  .cg-duck-row {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .cg-duck-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .cg-label {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  .cg-duck-val {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-primary);
  }
  .cg-slider {
    width: 100%;
    accent-color: var(--cui-primary);
  }
  .cg-filter-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .cg-search-wrap {
    flex: 1 1 200px;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding-inline: 0.55rem;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
  }
  .cg-search {
    flex: 1;
    border: 0;
    background: transparent;
    padding-inline: 0;
    font-size: var(--cui-text-sm);
  }
  .cg-search:focus {
    outline: none;
    box-shadow: none;
  }
  .cg-voice-list {
    display: flex;
    flex-direction: column;
    max-height: 290px;
    overflow-y: auto;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
  }
  .cg-voice-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.45rem 0.65rem;
    border-top: 1px solid var(--cui-line);
  }
  .cg-voice-row:first-child {
    border-top: 0;
  }
  .cg-voice-row.is-selected {
    background: color-mix(in srgb, var(--cui-success) 10%, transparent);
  }
  .cg-voice-pick {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    border: 0;
    background: transparent;
    color: inherit;
    cursor: pointer;
    text-align: left;
    padding: 0;
  }
</style>
