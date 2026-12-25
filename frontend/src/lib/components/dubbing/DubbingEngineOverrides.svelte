<script lang="ts">
  import { ChevronDown, ChevronRight, RotateCcw, SlidersHorizontal } from 'lucide-svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import type {
    DubbingCapabilitiesResponse,
    DubbingHealthResponse,
  } from '$lib/api/dubbing';
  import {
    buildDynamicEngineOptions,
    buildEngineOverrideDelta,
    buildStyleGenreCategoryOptions,
    buildStyleGenrePresetOptions,
    countModifiedOverrides,
    deriveStyleGenreCategoryId,
    findStyleGenrePreset,
    formatNamingPolicyLabel,
    getStyleGenreCatalog,
    type EngineOverrideValues,
    type WizardDerivedDefaults,
  } from './dubbingWizardHelpers';

  interface Props {
    draft: EngineOverrideValues;
    defaults: WizardDerivedDefaults;
    capabilities: DubbingCapabilitiesResponse | null;
    health: DubbingHealthResponse | null;
    open?: boolean;
    embedded?: boolean;
    hideStyleFields?: boolean;
    onChange: (next: EngineOverrideValues) => void;
    onReset: () => void;
  }

  let {
    draft,
    defaults,
    capabilities,
    health,
    open = $bindable(false),
    embedded = false,
    hideStyleFields = false,
    onChange,
    onReset,
  }: Props = $props();

  const uid = $props.id();

  const optionSets = $derived(buildDynamicEngineOptions(capabilities, health, defaults));
  const styleCatalog = $derived(getStyleGenreCatalog(capabilities));
  let selectedCategoryId = $state('auto');

  $effect(() => {
    const derivedCat = deriveStyleGenreCategoryId(draft.style_genre, styleCatalog);
    if (draft.style_genre && draft.style_genre !== 'auto' && derivedCat !== 'auto') {
      selectedCategoryId = derivedCat;
    } else if (draft.style_genre === 'auto' && selectedCategoryId === 'auto') {
      selectedCategoryId = 'auto';
    }
  });

  const styleCategoryOptions = $derived(buildStyleGenreCategoryOptions(styleCatalog));
  const stylePresetOptions = $derived(
    buildStyleGenrePresetOptions(selectedCategoryId, styleCatalog),
  );
  const activeStylePreset = $derived(findStyleGenrePreset(draft.style_genre, styleCatalog));

  const delta = $derived(buildEngineOverrideDelta(draft, defaults.engine));
  const modifiedCount = $derived(countModifiedOverrides(delta));

  function patch<K extends keyof EngineOverrideValues>(key: K, value: EngineOverrideValues[K]) {
    onChange({ ...draft, [key]: value });
  }

  function handleCategoryChange(nextCat: string) {
    selectedCategoryId = nextCat;
    if (nextCat === 'auto') {
      onChange({ ...draft, style_genre: 'auto' });
      return;
    }
    const matching = styleCatalog.presets.filter((p) => p.category_id === nextCat);
    const currentStillMatches = matching.some((p) => p.id === draft.style_genre);
    if (!currentStillMatches && matching[0]) {
      const first = matching[0];
      onChange({
        ...draft,
        style_genre: first.id,
        honorific_hint: first.default_honorific_hint ?? draft.honorific_hint,
      });
    }
  }

  function handlePresetChange(nextPresetId: string) {
    if (nextPresetId === 'auto') {
      selectedCategoryId = 'auto';
      onChange({ ...draft, style_genre: 'auto' });
      return;
    }
    const preset = findStyleGenrePreset(nextPresetId, styleCatalog);
    if (preset) {
      selectedCategoryId = preset.category_id;
      onChange({
        ...draft,
        style_genre: preset.id,
        honorific_hint: preset.default_honorific_hint ?? draft.honorific_hint,
      });
    } else {
      onChange({ ...draft, style_genre: nextPresetId });
    }
  }
</script>

<section class="adv-card" class:is-open={open || embedded} class:is-embedded={embedded}>
  {#if !embedded}
    <button
      type="button"
      class="adv-trigger"
      aria-expanded={open}
      onclick={() => (open = !open)}
    >
      <span class="adv-trigger-left">
        {#if open}
          <ChevronDown size={15} aria-hidden="true" />
        {:else}
          <ChevronRight size={15} aria-hidden="true" />
        {/if}
        <SlidersHorizontal size={14} aria-hidden="true" />
        <span class="adv-title">Advanced / Engine Overrides</span>
        {#if modifiedCount > 0}
          <Badge tone="warning" size="xs" mono>Modified ({modifiedCount})</Badge>
        {:else}
          <span class="adv-hint">Using Global Defaults</span>
        {/if}
      </span>
      {#if modifiedCount > 0}
        <span class="adv-reset-wrap">
          <Button
            variant="ghost"
            size="sm"
            onclick={(e) => {
              e.stopPropagation();
              onReset();
            }}
          >
            <RotateCcw size={12} aria-hidden="true" />
            Reset to defaults
          </Button>
        </span>
      {/if}
    </button>
  {/if}

  {#if open || embedded}
    <div class="adv-body" class:is-embedded={embedded}>
      <div class="adv-grid">
        <div class="adv-field">
          <span class="adv-label">TTS Voice Model</span>
          <LucianSelect
            id="{uid}-model"
            ariaLabel="TTS Voice Model"
            options={optionSets.modelOptions}
            value={draft.model}
            onchange={(v) => patch('model', v)}
          />
        </div>

        <div class="adv-field">
          <span class="adv-label">Audio Separation</span>
          <LucianSelect
            id="{uid}-sep"
            ariaLabel="Audio Separation"
            options={optionSets.separationOptions}
            value={draft.separation_mode}
            onchange={(v) => patch('separation_mode', v)}
          />
        </div>

        <div class="adv-field">
          <span class="adv-label">Mix Mode</span>
          <LucianSelect
            id="{uid}-mix"
            ariaLabel="Mix Mode"
            options={optionSets.mixModeOptions}
            value={draft.mix_mode}
            onchange={(v) => patch('mix_mode', v)}
          />
        </div>

        <div class="adv-field">
          <span class="adv-label">Speech Recognition Policy</span>
          <LucianSelect
            id="{uid}-asr"
            ariaLabel="Speech Recognition Policy"
            options={optionSets.asrPolicyOptions}
            value={draft.asr_backend_policy}
            onchange={(v) => patch('asr_backend_policy', v)}
          />
        </div>

        {#if !hideStyleFields}
          <div class="adv-field">
            <span class="adv-label">Style Category</span>
            <LucianSelect
              id="{uid}-style-cat"
              ariaLabel="Style Category"
              options={styleCategoryOptions}
              value={selectedCategoryId}
              onchange={handleCategoryChange}
            />
          </div>

          <div class="adv-field">
            <span class="adv-label">Sub-Genre Preset</span>
            <LucianSelect
              id="{uid}-genre"
              ariaLabel="Sub-Genre Preset"
              options={stylePresetOptions}
              value={draft.style_genre || 'auto'}
              onchange={handlePresetChange}
            />
          </div>

          {#if activeStylePreset}
            <div class="adv-field adv-span-2 adv-preset-meta">
              {#if activeStylePreset.naming_policy}
                <Badge tone="info" size="xs" mono>
                  {formatNamingPolicyLabel(activeStylePreset.naming_policy)}
                </Badge>
              {/if}
              {#if activeStylePreset.description}
                <span class="adv-hint">{activeStylePreset.description}</span>
              {/if}
            </div>
          {/if}
        {/if}

        <label class="adv-field" for="{uid}-retakes">
          <span class="adv-label">Max QC Retakes</span>
          <input
            id="{uid}-retakes"
            type="number"
            min="0"
            max="5"
            step="1"
            class="cui-field adv-input"
            value={draft.max_qc_retakes_per_job}
            oninput={(e) => {
              const raw = Number.parseInt((e.currentTarget as HTMLInputElement).value, 10);
              patch('max_qc_retakes_per_job', Number.isFinite(raw) ? Math.max(0, Math.min(5, raw)) : 0);
            }}
          />
        </label>

        {#if !hideStyleFields}
          <label class="adv-field adv-span-2" for="{uid}-honorific">
            <span class="adv-label">Honorific / Tone Hint (optional)</span>
            <input
              id="{uid}-honorific"
              type="text"
              class="cui-field adv-input"
              placeholder="e.g. Formal royal speech, casual siblings, playful cartoon"
              value={draft.honorific_hint}
              oninput={(e) => patch('honorific_hint', (e.currentTarget as HTMLInputElement).value)}
            />
          </label>
        {/if}
      </div>

      <div class="adv-toggles">
        <label class="adv-check">
          <input
            type="checkbox"
            checked={draft.enable_sensevoice_ser}
            onchange={(e) =>
              patch('enable_sensevoice_ser', (e.currentTarget as HTMLInputElement).checked)}
          />
          <span>
            <strong>Emotion Recognition</strong>
            <small>Detect speaker emotion cues to guide expressive delivery</small>
          </span>
        </label>

        <label class="adv-check">
          <input
            type="checkbox"
            checked={draft.enable_broadcast_mix}
            onchange={(e) =>
              patch('enable_broadcast_mix', (e.currentTarget as HTMLInputElement).checked)}
          />
          <span>
            <strong>Broadcast Mix Mastering</strong>
            <small>Normalize loudness and dynamics for living-room playback</small>
          </span>
        </label>

        <label class="adv-check">
          <input
            type="checkbox"
            checked={draft.enable_self_healing_qc}
            onchange={(e) =>
              patch('enable_self_healing_qc', (e.currentTarget as HTMLInputElement).checked)}
          />
          <span>
            <strong>Self-Healing Quality Check</strong>
            <small>Automatically re-synthesize lines that fail timing or audio checks</small>
          </span>
        </label>

        <label class="adv-check">
          <input
            type="checkbox"
            checked={draft.export_stage_compare_mkv}
            onchange={(e) =>
              patch('export_stage_compare_mkv', (e.currentTarget as HTMLInputElement).checked)}
          />
          <span>
            <strong>Export Comparison MKV</strong>
            <small>Save an extra diagnostic track with intermediate audio stages</small>
          </span>
        </label>
      </div>

      <div class="adv-exp-group">
        <div class="adv-exp-head">
          <span class="adv-label">Experimental Post-Processing (Off by Default)</span>
          <Badge tone="warning" size="xs">Experimental</Badge>
        </div>
        <div class="adv-exp-grid">
          <label class="adv-check">
            <input
              type="checkbox"
              checked={draft.enable_seed_vc}
              onchange={(e) =>
                patch('enable_seed_vc', (e.currentTarget as HTMLInputElement).checked)}
            />
            <span>
              <strong>Voice Conversion (Seed-VC)</strong>
              <small>Off by default to keep native Vietnamese accents clean</small>
            </span>
          </label>

          <label class="adv-check">
            <input
              type="checkbox"
              checked={draft.enable_flashsr_48k}
              onchange={(e) =>
                patch('enable_flashsr_48k', (e.currentTarget as HTMLInputElement).checked)}
            />
            <span>
              <strong>48 kHz Upsampling (FlashSR)</strong>
              <small>Enhance synthesized voice clarity with high-resolution output</small>
            </span>
          </label>

          <label class="adv-check">
            <input
              type="checkbox"
              checked={draft.enable_acoustic_transfer}
              onchange={(e) =>
                patch('enable_acoustic_transfer', (e.currentTarget as HTMLInputElement).checked)}
            />
            <span>
              <strong>Acoustic Room Matching</strong>
              <small>Blend dubbed voices naturally into original scene acoustics</small>
            </span>
          </label>
        </div>
      </div>
    </div>
  {/if}
</section>

<style>
  .adv-card {
    position: relative;
    z-index: 1;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    overflow: visible;
  }
  .adv-card:has(:global(.u031-wrap.is-open)) {
    z-index: 30;
  }
  .adv-card.is-open {
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-line));
  }
  .adv-trigger {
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
  .adv-trigger:hover {
    background: var(--cui-surface-hover);
  }
  .adv-trigger-left {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
    flex-wrap: wrap;
  }
  .adv-title {
    font-weight: 600;
  }
  .adv-hint {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .adv-reset-wrap {
    flex-shrink: 0;
  }
  .adv-body {
    border-top: 1px solid var(--cui-line);
    padding: 0.85rem;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    overflow: visible;
  }
  .adv-card.is-embedded {
    border: 0;
    background: transparent;
  }
  .adv-body.is-embedded {
    border-top: 0;
    padding: 0;
  }
  .adv-exp-group {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line);
  }
  .adv-exp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }
  .adv-exp-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.55rem var(--cui-space-md);
  }
  .adv-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm) var(--cui-space-md);
  }
  .adv-span-2 {
    grid-column: span 2;
  }
  .adv-preset-meta {
    flex-direction: row;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
  .adv-field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    min-width: 0;
  }
  .adv-label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  .adv-input {
    width: 100%;
    min-width: 0;
    font-size: var(--cui-text-sm);
  }
  .adv-toggles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.55rem var(--cui-space-md);
    padding-top: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line);
  }
  .adv-check {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    cursor: pointer;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }
  .adv-check input {
    margin-top: 0.15rem;
    width: 15px;
    height: 15px;
    accent-color: var(--cui-primary);
    flex-shrink: 0;
  }
  .adv-check span {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }
  .adv-check small {
    color: var(--cui-text-secondary);
    line-height: 1.3;
  }
  @media (max-width: 720px) {
    .adv-grid,
    .adv-toggles,
    .adv-exp-grid {
      grid-template-columns: 1fr;
    }
    .adv-span-2 {
      grid-column: span 1;
    }
  }
</style>
