<script lang="ts">
  import { CircleCheck, X } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';

  interface Props {
    title: string;
    downloadedCount: number;
    skipDownloaded: boolean;
    disabled?: boolean;
    onSkipToggle: (skip: boolean) => void;
    onClose?: () => void;
  }

  let {
    title,
    downloadedCount,
    skipDownloaded,
    disabled = false,
    onSkipToggle,
    onClose,
  }: Props = $props();
</script>

<div class="header-info">
  <Badge text="SMART GRAB" variant="smart" size="sm" />
  <h2>{title}</h2>
  {#if downloadedCount > 0}
    <div class="downloaded-controls">
      <span class="downloaded-info"
        ><CircleCheck size={16} aria-hidden="true" />{downloadedCount} already downloaded</span
      >
      <label class="toggle-switch">
        <input
          type="checkbox"
          checked={skipDownloaded}
          {disabled}
          onchange={(event) => onSkipToggle(event.currentTarget.checked)}
        />
        <span class="toggle-slider"></span>
        <span class="toggle-label">{skipDownloaded ? 'Missing only' : 'Grab all'}</span>
      </label>
    </div>
  {/if}
</div>
<button class="close-btn" type="button" onclick={onClose} aria-label="Close smart grab">
  <X size={20} aria-hidden="true" />
</button>

<style>
  .downloaded-info {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 24%, transparent);
    padding: 3px 10px;
    border-radius: var(--cui-radius-md);
    margin-top: 6px;
  }

  .header-info {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .downloaded-controls {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 8px;
    flex-wrap: wrap;
  }

  .toggle-switch {
    position: relative;
    min-height: var(--cui-touch-min);
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    -webkit-user-select: none;
    user-select: none;
  }

  .toggle-switch input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .toggle-switch input:focus-visible + .toggle-slider {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }

  .toggle-switch:has(input:disabled) {
    cursor: not-allowed;
    opacity: 0.6;
  }

  .toggle-slider {
    width: 36px;
    height: 20px;
    background: var(--cui-surface-active);
    border: 1px solid var(--cui-glass-border);
    border-radius: 10px;
    position: relative;
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .toggle-slider::after {
    content: '';
    position: absolute;
    top: 1px;
    left: 2px;
    width: 16px;
    height: 16px;
    background: var(--cui-text-primary);
    border-radius: 50%;
    transition: transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .toggle-switch input:checked + .toggle-slider {
    background: color-mix(in srgb, var(--cui-secondary) 65%, var(--cui-surface-2));
    border-color: var(--cui-secondary);
  }

  .toggle-switch input:checked + .toggle-slider::after {
    transform: translate(15px);
  }

  .toggle-label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
    letter-spacing: 0.02em;
  }

  .close-btn {
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border-radius: var(--cui-radius-full);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .close-btn:hover,
  .close-btn:focus-visible {
    background: var(--cui-surface-active);
    border-color: var(--cui-glass-border-active);
    color: var(--cui-text-primary);
  }

  h2 {
    margin: 0.5rem 0 0;
    font-size: 1.05rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }
</style>
