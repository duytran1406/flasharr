<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
  import { animeFly } from '$lib/animations';
  import { setupStore } from '$lib/stores/setup.svelte';

  interface Props {
    downloadPathError: string;
    onBack?: () => void;
    onNext?: () => void;
  }

  let { downloadPathError, onBack, onNext }: Props = $props();
</script>

<div class="panel-content" in:animeFly={{ y: 20, duration: 400 }}>
  <div class="section-header">
    <div class="section-icon">
      <span class="material-icons" aria-hidden="true">folder_open</span>
    </div>
    <div>
      <h2>Download Configuration</h2>
      <p>Configure active transfer storage and concurrency limits.</p>
    </div>
  </div>

  <div class="form-section">
    <div class="input-group">
      <label for="path">DOWNLOAD DIRECTORY</label>
      <div class="input-with-icon">
        <span class="material-icons" aria-hidden="true">folder</span>
        <input
          type="text"
          id="path"
          class="input-field"
          class:error={downloadPathError}
          bind:value={setupStore.data.downloadPath}
          placeholder="/appData/downloads"
          spellcheck={false}
        />
      </div>
      {#if downloadPathError}
        <span class="input-error" role="alert">{downloadPathError}</span>
      {/if}
      <span class="input-hint">Absolute directory path where active downloads write.</span>
    </div>

    <div class="input-group">
      <label for="concurrent" class="slider-label">
        <span>MAX CONCURRENT DOWNLOADS</span>
        <Badge variant="primary" size="xs" text={String(setupStore.data.maxConcurrent)} />
      </label>
      <input
        type="range"
        id="concurrent"
        min="1"
        max="10"
        bind:value={setupStore.data.maxConcurrent}
        class="range-slider"
      />
      <span class="input-hint">Recommended: 3-5 concurrent downloads.</span>
    </div>
  </div>

  <div class="action-bar">
    <Button variant="ghost" icon="arrow_back" onclick={onBack}>BACK</Button>
    <Button variant="primary" onclick={onNext}>
      CONTINUE
      <span class="material-icons" aria-hidden="true">arrow_forward</span>
    </Button>
  </div>
</div>

<style>
  .panel-content {
    padding: var(--cui-space-xl);
    min-height: 100%;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
  }

  .section-header {
    display: flex;
    align-items: center;
    gap: var(--cui-space-md);
    padding-bottom: var(--cui-space-md);
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .section-icon {
    width: 52px;
    height: 52px;
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    display: grid;
    place-items: center;
    flex-shrink: 0;
    color: var(--cui-primary);
  }

  .section-icon .material-icons {
    font-size: 1.65rem;
  }

  .section-header h2 {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 700;
    margin: 0 0 var(--cui-space-xxs);
    color: var(--cui-text-primary);
  }

  .section-header p {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    margin: 0;
  }

  .form-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    flex: 1;
  }

  .input-group {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .input-group label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
    letter-spacing: 0.08em;
  }

  .slider-label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .input-field {
    width: 100%;
    min-height: var(--cui-touch-min);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    padding: 0.65rem 0.85rem 0.65rem 2.75rem;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-family: var(--cui-font-mono);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .input-field:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
  }

  .input-field.error {
    border-color: var(--cui-danger);
  }

  .input-with-icon {
    position: relative;
    display: flex;
    align-items: center;
  }

  .input-with-icon .material-icons {
    position: absolute;
    left: 0.85rem;
    color: var(--cui-primary);
    pointer-events: none;
  }

  .input-error {
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }

  .input-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .range-slider {
    width: 100%;
    height: 6px;
    background: var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    appearance: none;
    -webkit-appearance: none;
    accent-color: var(--cui-primary);
  }

  .range-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 20px;
    height: 20px;
    background: var(--cui-primary);
    border-radius: var(--cui-radius-full);
    cursor: pointer;
    box-shadow: var(--cui-glow-primary);
  }

  .range-slider::-moz-range-thumb {
    width: 20px;
    height: 20px;
    background: var(--cui-primary);
    border-radius: var(--cui-radius-full);
    cursor: pointer;
    border: none;
    box-shadow: var(--cui-glow-primary);
  }

  .action-bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    justify-content: flex-end;
    padding-top: var(--cui-space-md);
    border-top: 1px solid var(--cui-glass-border);
    margin-top: auto;
  }

  @media (max-width: 768px) {
    .panel-content {
      padding: var(--cui-space-md);
    }
    .action-bar {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
