<script lang="ts">
  import { Plus, RefreshCw, Save, Sparkles, Trash2 } from 'lucide-svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import TitleBibleStatusPill from './TitleBibleStatusPill.svelte';
  import type {
    DynamicSelectOption,
    StyleGenrePreset,
    TitleSubtitleArchiveItem,
  } from '$lib/api/dubbing';
  import type { WizardTmdbMetadata } from './dubbingCastHelpers';
  import { formatNamingPolicyLabel } from './dubbingWizardHelpers';

  interface Props {
    scopeKey?: string | null;
    subtitles?: TitleSubtitleArchiveItem[];
    bibleEvolving?: boolean;
    seriesBibleExists: boolean;
    seriesBibleFromCache: boolean;
    seriesBibleTokensUsed: number | null;
    tmdbMetadata: WizardTmdbMetadata | null;
    styleCategoryId: string;
    styleCategoryOptions: DynamicSelectOption[];
    styleGenre: string;
    stylePresetOptions: DynamicSelectOption[];
    activeStylePreset: StyleGenrePreset | null;
    styleGenreReason: string;
    honorificHint: string;
    toneStyle: string;
    glossary: Record<string, string>;
    forbiddenTerms: string[];
    honorificPairs: Record<string, Record<string, string>>;
    bibleSaving: boolean;
    bibleRegenerating: boolean;
    castingLoading: boolean;
    onStyleCategoryChange: (next: string) => void;
    onStylePresetChange: (next: string) => void;
    onHonorificHintChange: (next: string) => void;
    onToneStyleChange: (next: string) => void;
    onGlossaryChange: (next: Record<string, string>) => void;
    onForbiddenTermsChange: (next: string[]) => void;
    onHonorificPairsChange: (next: Record<string, Record<string, string>>) => void;
    onSaveBible: () => void;
    onRegenerateBible: () => void;
    onEvolveBible?: () => void;
  }

  let {
    scopeKey = null,
    subtitles = [],
    bibleEvolving = false,
    seriesBibleExists,
    seriesBibleFromCache,
    seriesBibleTokensUsed,
    tmdbMetadata,
    styleCategoryId,
    styleCategoryOptions,
    styleGenre,
    stylePresetOptions,
    activeStylePreset,
    styleGenreReason,
    honorificHint,
    toneStyle,
    glossary,
    forbiddenTerms,
    honorificPairs,
    bibleSaving,
    bibleRegenerating,
    castingLoading,
    onStyleCategoryChange,
    onStylePresetChange,
    onHonorificHintChange,
    onToneStyleChange,
    onGlossaryChange,
    onForbiddenTermsChange,
    onHonorificPairsChange,
    onSaveBible,
    onRegenerateBible,
    onEvolveBible,
  }: Props = $props();

  const viSubs = $derived(
    subtitles.filter((item) => String(item.lang ?? '').toLowerCase() === 'vi'),
  );
  const unminedViCount = $derived(
    viSubs.filter((item) => !Boolean(item.mined_into_bible)).length,
  );

  const uid = $props.id();

  let newGlossaryKey = $state('');
  let newGlossaryVal = $state('');
  let newHonorificFrom = $state('');
  let newHonorificTo = $state('');
  let newHonorificPair = $state('');

  const glossaryEntries = $derived(Object.entries(glossary ?? {}));
  const honorificEntries = $derived.by(() => {
    const out: Array<{ from: string; to: string; pair: string }> = [];
    for (const [from, targets] of Object.entries(honorificPairs ?? {})) {
      if (!targets || typeof targets !== 'object') continue;
      for (const [to, pair] of Object.entries(targets)) {
        out.push({ from, to, pair });
      }
    }
    return out;
  });

  function addGlossaryTerm() {
    const k = newGlossaryKey.trim();
    const v = newGlossaryVal.trim();
    if (!k || !v) return;
    onGlossaryChange({ ...glossary, [k]: v });
    newGlossaryKey = '';
    newGlossaryVal = '';
  }

  function removeGlossaryTerm(key: string) {
    const next = { ...glossary };
    delete next[key];
    onGlossaryChange(next);
  }

  function addHonorificPair() {
    const from = newHonorificFrom.trim();
    const to = newHonorificTo.trim();
    const pair = newHonorificPair.trim();
    if (!from || !to || !pair) return;
    const next = { ...honorificPairs };
    next[from] = { ...(next[from] ?? {}), [to]: pair };
    onHonorificPairsChange(next);
    newHonorificFrom = '';
    newHonorificTo = '';
    newHonorificPair = '';
  }

  function removeHonorificPair(from: string, to: string) {
    const next = { ...honorificPairs };
    if (!next[from]) return;
    const sub = { ...next[from] };
    delete sub[to];
    if (Object.keys(sub).length === 0) delete next[from];
    else next[from] = sub;
    onHonorificPairsChange(next);
  }
</script>

<div class="bs-root">
  <div class="bs-topbar">
    <div class="bs-status-group">
      {#if seriesBibleFromCache || seriesBibleExists}
        <Badge tone="success" size="xs" mono>
          {seriesBibleTokensUsed === 0 ? 'Cached · 0 tokens' : 'Series Bible Loaded'}
        </Badge>
      {:else}
        <Badge tone="neutral" size="xs">Subtitle-First Init</Badge>
      {/if}
      {#if scopeKey}
        <TitleBibleStatusPill
          {scopeKey}
          bible={seriesBibleExists ? { glossary: glossary } : null}
          {subtitles}
          evolving={bibleEvolving}
          compact
          onEvolve={onEvolveBible}
        />
      {/if}
      {#if tmdbMetadata?.origin_country?.length}
        <Badge tone="info" size="xs" mono>{tmdbMetadata.origin_country.join('/')}</Badge>
      {/if}
      {#if tmdbMetadata?.content_rating}
        <Badge tone="warning" size="xs" mono>{tmdbMetadata.content_rating}</Badge>
      {/if}
      {#if tmdbMetadata?.original_language}
        <Badge tone="neutral" size="xs" mono>{tmdbMetadata.original_language.toUpperCase()}</Badge>
      {/if}
      {#if tmdbMetadata?.keywords?.length}
        <span class="bs-keywords" title={tmdbMetadata.keywords.join(', ')}>
          {tmdbMetadata.keywords.slice(0, 3).join(' · ')}
        </span>
      {/if}
    </div>

    <div class="bs-actions">
      {#if seriesBibleExists && unminedViCount > 0 && onEvolveBible}
        <Button
          variant="primary"
          size="sm"
          loading={bibleEvolving}
          disabled={castingLoading || bibleSaving}
          onclick={onEvolveBible}
        >
          <RefreshCw size={13} aria-hidden="true" />
          Evolve (+{unminedViCount} new VI)
        </Button>
      {/if}
      <Button
        variant="secondary"
        size="sm"
        loading={bibleRegenerating}
        disabled={castingLoading || bibleSaving}
        onclick={onRegenerateBible}
      >
        <Sparkles size={13} aria-hidden="true" />
        Regenerate AI Draft
      </Button>
      <Button
        variant="primary"
        size="sm"
        loading={bibleSaving}
        disabled={castingLoading || bibleRegenerating}
        onclick={onSaveBible}
      >
        <Save size={13} aria-hidden="true" />
        Save Bible
      </Button>
    </div>
  </div>

  <!-- Category, Theme & Tone -->
  <section class="bs-section">
    <div class="bs-grid-2">
      <div class="bs-field">
        <span class="bs-label">Category</span>
        <LucianSelect
          id="{uid}-style-cat"
          ariaLabel="Style Category"
          options={styleCategoryOptions}
          value={styleCategoryId}
          onchange={onStyleCategoryChange}
        />
      </div>

      <div class="bs-field">
        <span class="bs-label">Sub-Genre / Theme</span>
        <LucianSelect
          id="{uid}-style-preset"
          ariaLabel="Sub-Genre Theme"
          options={stylePresetOptions}
          value={styleGenre || 'auto'}
          onchange={onStylePresetChange}
        />
      </div>
    </div>

    {#if activeStylePreset || styleGenreReason}
      <div class="bs-rec-strip">
        {#if activeStylePreset?.naming_policy}
          <Badge tone="info" size="xs" mono>
            {formatNamingPolicyLabel(activeStylePreset.naming_policy)}
          </Badge>
        {/if}
        {#if styleGenreReason}
          <span class="bs-reason">Auto-detected: {styleGenreReason}</span>
        {:else if activeStylePreset?.description}
          <span class="bs-muted">{activeStylePreset.description}</span>
        {/if}
      </div>
    {/if}

    <div class="bs-grid-2">
      <label class="bs-field" for="{uid}-honorific-hint">
        <span class="bs-label">Honorific / Tone Hint (optional)</span>
        <input
          id="{uid}-honorific-hint"
          type="text"
          class="cui-field bs-input"
          placeholder="Auto-filled from theme; editable"
          value={honorificHint}
          oninput={(e) => onHonorificHintChange((e.currentTarget as HTMLInputElement).value)}
        />
      </label>

      <label class="bs-field" for="{uid}-tone-style">
        <span class="bs-label">Series Tone &amp; Style</span>
        <input
          id="{uid}-tone-style"
          type="text"
          class="cui-field bs-input"
          placeholder="e.g. warm family, energetic anime, formal historical"
          value={toneStyle}
          oninput={(e) => onToneStyleChange((e.currentTarget as HTMLInputElement).value)}
        />
      </label>
    </div>
  </section>

  <!-- Glossaries & Honorific Pairs -->
  <div class="bs-grid-2 bs-rules-grid">
    <section class="bs-section">
      <div class="bs-head-row">
        <span class="bs-label">Glossary Terms</span>
        <Badge tone="neutral" size="xs" mono>{glossaryEntries.length}</Badge>
      </div>
      {#if glossaryEntries.length > 0}
        <div class="bs-list">
          {#each glossaryEntries as [k, v] (k)}
            <div class="bs-row">
              <span class="mono">{k}</span>
              <span class="bs-muted">→</span>
              <span>{v}</span>
              <button
                type="button"
                class="bs-del"
                aria-label="Remove glossary term {k}"
                onclick={() => removeGlossaryTerm(k)}
              >
                <Trash2 size={12} aria-hidden="true" />
              </button>
            </div>
          {/each}
        </div>
      {/if}
      <div class="bs-add-2">
        <input
          type="text"
          class="cui-field bs-input"
          placeholder="Original term"
          bind:value={newGlossaryKey}
        />
        <input
          type="text"
          class="cui-field bs-input"
          placeholder="Localized term"
          bind:value={newGlossaryVal}
        />
        <Button variant="ghost" size="sm" onclick={addGlossaryTerm}>
          <Plus size={12} aria-hidden="true" />
        </Button>
      </div>

      <label class="bs-field bs-forbidden" for="{uid}-forbidden">
        <span class="bs-label">Forbidden Terms (comma-separated)</span>
        <input
          id="{uid}-forbidden"
          type="text"
          class="cui-field bs-input"
          placeholder="e.g. slang, literal names"
          value={forbiddenTerms.join(', ')}
          oninput={(e) => {
            const list = (e.currentTarget as HTMLInputElement).value
              .split(',')
              .map((s) => s.trim())
              .filter(Boolean);
            onForbiddenTermsChange(list);
          }}
        />
      </label>
    </section>

    <section class="bs-section">
      <div class="bs-head-row">
        <span class="bs-label">Honorific Pairs</span>
        <Badge tone="neutral" size="xs" mono>{honorificEntries.length}</Badge>
      </div>
      {#if honorificEntries.length > 0}
        <div class="bs-list">
          {#each honorificEntries as entry (`${entry.from}:${entry.to}`)}
            <div class="bs-row">
              <span>{entry.from} → {entry.to}:</span>
              <span class="mono">{entry.pair}</span>
              <button
                type="button"
                class="bs-del"
                aria-label="Remove honorific {entry.from} to {entry.to}"
                onclick={() => removeHonorificPair(entry.from, entry.to)}
              >
                <Trash2 size={12} aria-hidden="true" />
              </button>
            </div>
          {/each}
        </div>
      {/if}
      <div class="bs-add-3">
        <input
          type="text"
          class="cui-field bs-input"
          placeholder="Speaker"
          bind:value={newHonorificFrom}
        />
        <input
          type="text"
          class="cui-field bs-input"
          placeholder="Listener"
          bind:value={newHonorificTo}
        />
        <input
          type="text"
          class="cui-field bs-input"
          placeholder="Pronouns"
          bind:value={newHonorificPair}
        />
        <Button variant="ghost" size="sm" onclick={addHonorificPair}>
          <Plus size={12} aria-hidden="true" />
        </Button>
      </div>
    </section>
  </div>
</div>

<style>
  .bs-root {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .bs-topbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
    padding-bottom: 0.6rem;
    border-bottom: 1px solid var(--cui-line);
  }
  .bs-status-group,
  .bs-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .bs-keywords {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }
  .bs-section {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.75rem 0.85rem;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
  }
  .bs-section:has(:global(.u031-wrap.is-open)) {
    z-index: 30;
  }
  .bs-grid-2 {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.65rem 0.85rem;
  }
  .bs-field {
    display: flex;
    flex-direction: column;
    gap: 0.28rem;
    min-width: 0;
  }
  .bs-forbidden {
    margin-top: 0.35rem;
    padding-top: 0.55rem;
    border-top: 1px solid var(--cui-line);
  }
  .bs-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .bs-label {
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .bs-rec-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    padding: 0.4rem 0.6rem;
    background: color-mix(in srgb, var(--cui-primary) 7%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, transparent);
  }
  .bs-reason {
    font-size: 0.74rem;
    color: var(--cui-text-primary);
  }
  .bs-muted {
    font-size: 0.74rem;
    color: var(--cui-text-secondary);
  }
  .bs-input {
    width: 100%;
    min-width: 0;
    min-height: 32px;
    padding: 4px 8px;
    font-size: var(--cui-text-xs);
  }
  .bs-list {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    max-height: 150px;
    overflow-y: auto;
  }
  .bs-row {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-size: var(--cui-text-xs);
    padding: 0.25rem 0.45rem;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 65%, transparent);
  }
  .bs-del {
    margin-left: auto;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    padding: 2px;
  }
  .bs-del:hover {
    color: var(--cui-danger);
  }
  .bs-add-2 {
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    gap: 0.35rem;
    align-items: center;
  }
  .bs-add-3 {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr auto;
    gap: 0.35rem;
    align-items: center;
  }
  @media (max-width: 720px) {
    .bs-grid-2,
    .bs-add-2,
    .bs-add-3 {
      grid-template-columns: 1fr;
    }
  }
</style>
