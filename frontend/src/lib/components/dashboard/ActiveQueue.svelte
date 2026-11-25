<script lang="ts">
  import { resolve } from '$app/paths';
  import { home } from '$lib/stores/home.svelte';
  import { acquisitions } from '$lib/stores/acquisitions.svelte';
  import { onMount, onDestroy } from 'svelte';

  let state = $derived(home.queue);
  let items = $derived(state.items);

  onMount(() => {
    acquisitions.start();
  });

  onDestroy(() => {
    acquisitions.stop();
  });

  function progressPercent(item: { progress: { percent: number | null } | null }): number {
    if (!item.progress) return 0;
    return item.progress.percent ?? 0;
  }
</script>

<div class="drawer-card premium-card">
  <div class="card-header-premium">
    <span class="material-icons">download</span>
    <span class="label-text">ACTIVE QUEUE</span>
    <a href={resolve('/downloads')} class="view-link-premium">
      <span class="material-icons">arrow_forward</span>
    </a>
  </div>
  <div class="card-body-premium">
    {#if state.loading}
      <div class="queue-loading">
        <div class="pulse-ring"></div>
      </div>
    {:else if items.length > 0}
      {#each items as item (item.id)}
        <div class="queue-item">
          <div class="queue-info">
            <span class="queue-name" title={item.title}>{item.title}</span>
            <div class="queue-progress-bar">
              <div class="progress-fill" style="width: {progressPercent(item)}%"></div>
            </div>
          </div>
          <span class="queue-percent">{progressPercent(item).toFixed(0)}%</span>
        </div>
      {/each}
    {:else}
      <div class="queue-empty">
        <span class="material-icons">check_circle</span>
        <span>No active downloads</span>
      </div>
    {/if}
  </div>
</div>

<style>
  .drawer-card {
    display: flex;
    flex-direction: column;
    border-radius: var(--cui-radius-md, 12px);
    overflow: hidden;
    min-height: 0;
  }

  .premium-card {
    background: var(--cui-glass, rgba(8, 10, 15, 0.8));
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid var(--cui-glass-border, rgba(255, 255, 255, 0.08));
    border-left: 1px solid var(--card-accent, var(--cui-primary));
    border-radius: var(--cui-radius-md, 12px);
    position: relative;
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    min-height: 0;
    box-shadow: var(--cui-shadow-glass, 0 4px 24px rgba(0, 0, 0, 0.4));
  }

  :global(.card-header-premium) {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin-bottom: 1.25rem;
    padding: 0 0.5rem;
    flex-shrink: 0;
  }

  :global(.card-header-premium .material-icons) {
    font-size: 1.1rem;
    color: var(--cui-text-muted);
    opacity: 0.8;
  }

  :global(.card-header-premium .label-text) {
    font-size: 0.65rem;
    font-weight: 900;
    letter-spacing: 0.2rem;
    color: var(--cui-text-muted);
    font-family: var(--cui-font-mono, monospace);
  }

  :global(.view-link-premium) {
    margin-left: auto;
    color: var(--cui-text-muted);
    text-decoration: none;
    transition: color 0.2s;
    display: flex;
    align-items: center;
  }

  :global(.view-link-premium:hover) {
    color: var(--cui-primary);
  }

  :global(.card-body-premium) {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    overflow-y: auto;
  }

  .queue-loading {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 2rem;
  }

  .pulse-ring {
    width: 24px;
    height: 24px;
    border: 2px solid color-mix(in srgb, var(--cui-primary) 30%, transparent);
    border-top-color: var(--cui-primary);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .queue-item {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem;
    background: var(--cui-surface-hover);
    border-radius: var(--cui-radius-sm, 8px);
  }

  .queue-info {
    flex: 1;
    min-width: 0;
  }

  .queue-name {
    display: block;
    font-size: 0.7rem;
    font-weight: 600;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-bottom: 0.25rem;
  }

  .queue-progress-bar {
    height: 4px;
    background: var(--cui-surface-active);
    border-radius: 2px;
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    background: var(--cui-primary);
    transition: width 0.3s;
  }

  .queue-percent {
    font-size: 0.7rem;
    font-weight: 800;
    font-family: var(--cui-font-mono, monospace);
    color: var(--cui-primary);
  }

  .queue-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    padding: 2rem;
    color: var(--cui-text-muted);
    opacity: 0.5;
  }

  .queue-empty .material-icons {
    font-size: 32px;
  }

  .queue-empty span:not(.material-icons) {
    font-size: 0.75rem;
  }
</style>
