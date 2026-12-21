<script lang="ts">
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  /**
   * One titled card of a settings tab. Also holds the form styles the tabs and
   * the plugin form share (`.form-field`, `.field-error`, `.form-actions`).
   */
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    description?: string;
    icon?: string;
    children: Snippet;
  }

  let { title, description, icon, children }: Props = $props();
</script>

<section class="card">
  <div class="card-halftone" aria-hidden="true"></div>
  <header>
    <div class="title-row">
      {#if icon}<span class="card-icon"><ShellIcon name={icon} size={18} /></span>{/if}
      <h2>{title}</h2>
    </div>
    {#if description}<p>{description}</p>{/if}
  </header>
  <div class="card-content">
    {@render children()}
  </div>
</section>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    background: var(--cui-glass);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .card-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.028;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
  }

  header,
  .card-content {
    position: relative;
    z-index: var(--cui-z-base);
  }

  header {
    padding: 0.85rem 1.25rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 75%
    );
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .card-icon {
    color: var(--cui-primary);
    font-size: 1.1rem;
  }

  header h2 {
    margin: 0;
    font: 800 0.8rem/1.25 var(--cui-font-heading);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
  }

  header p {
    margin: 0.35rem 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }

  .card-content {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: 1.25rem 1.5rem;
  }

  .card :global(.form-grid) {
    display: grid;
    gap: var(--cui-space-md);
  }

  .card :global(.form-field) {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    color: var(--cui-text-secondary);
    font: 700 var(--cui-text-xs) / 1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .card :global(.form-field input:not([type='checkbox'])),
  .card :global(.form-field select) {
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font: 400 var(--cui-text-sm) / 1.3 var(--cui-font-body);
    text-transform: none;
    letter-spacing: normal;
  }

  .card :global(.form-field input.mono:not([type='checkbox'])),
  .card :global(.form-field input.mono-input:not([type='checkbox'])) {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .card :global(.form-field input:not([type='checkbox']):focus-visible),
  .card :global(.form-field select:focus-visible) {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-glass-border-active);
  }

  .card :global(.form-check) {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: var(--cui-touch-min);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
  }

  .card :global(.field-help) {
    color: var(--cui-text-tertiary);
    font: 400 var(--cui-text-xs) / 1.4 var(--cui-font-body);
    text-transform: none;
    letter-spacing: normal;
  }

  .card :global(.field-error),
  .card :global(.form-error) {
    margin: 0;
    color: var(--cui-danger);
    font: 500 var(--cui-text-xs) / 1.4 var(--cui-font-body);
    text-transform: none;
    letter-spacing: normal;
  }

  .card :global(.form-error) {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
  }

  .card :global(.form-ok) {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-1));
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
  }

  .card :global(.form-actions) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
  }
</style>
