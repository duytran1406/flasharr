<script lang="ts">
  /**
   * One titled card of a settings tab. Also holds the form styles the tabs and
   * the plugin form share (`.form-field`, `.field-error`, `.form-actions`).
   */
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    description?: string;
    children: Snippet;
  }

  let { title, description, children }: Props = $props();
</script>

<section class="card">
  <header>
    <h2>{title}</h2>
    {#if description}<p>{description}</p>{/if}
  </header>
  {@render children()}
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1.25rem 1.5rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-glass-heavy);
  }

  header h2 {
    margin: 0;
    font-size: 1rem;
    color: var(--cui-text-primary);
  }

  header p {
    margin: 0.3rem 0 0;
    color: var(--cui-text-secondary);
    font-size: 0.85rem;
    line-height: 1.45;
  }

  .card :global(.form-grid) {
    display: grid;
    gap: 0.9rem;
  }

  .card :global(.form-field) {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    color: var(--cui-text-secondary);
    font-size: 0.75rem;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }

  .card :global(.form-field input:not([type='checkbox'])),
  .card :global(.form-field select) {
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font: inherit;
    text-transform: none;
    letter-spacing: normal;
  }

  .card :global(.form-check) {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--cui-text-primary);
    font-size: 0.9rem;
  }

  .card :global(.field-help) {
    color: var(--cui-text-tertiary, var(--cui-text-secondary));
    font-size: 0.78rem;
    text-transform: none;
    letter-spacing: normal;
  }

  .card :global(.field-error),
  .card :global(.form-error) {
    margin: 0;
    color: var(--cui-danger);
    font-size: 0.8rem;
    text-transform: none;
    letter-spacing: normal;
  }

  .card :global(.form-ok) {
    margin: 0;
    color: var(--cui-success);
    font-size: 0.85rem;
  }

  .card :global(.form-actions) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
  }
</style>
