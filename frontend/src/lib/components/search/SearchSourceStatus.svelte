<script lang="ts">
  import { onMount } from 'svelte';
  import type { SearchState } from '$lib/stores/search.reducer';

  let { state: searchState }: { state: SearchState } = $props();
  let now = $state(Date.now());

  onMount(() => {
    const timer = setInterval(() => {
      now = Date.now();
    }, 1000);
    return () => clearInterval(timer);
  });

  const answered = $derived(
    searchState.sources.filter((s) => ['done', 'failed', 'timed_out'].includes(s.state)).length,
  );

  function elapsed(start: number) {
    const seconds = Math.max(0, Math.floor((now - start) / 1000));
    return `${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`;
  }
</script>

<div class="telemetry-bar" aria-label="Indexer scan status">
  <div class="source-pills">
    {#each searchState.sources as source (source.source)}
      <div
        class="source-pill"
        class:searching={source.state === 'searching'}
        class:done={source.state === 'done'}
        class:failed={source.state === 'failed' || source.state === 'timed_out'}
        title={source.message ?? undefined}
      >
        <span class="dot" aria-hidden="true"></span>
        <strong>{source.label}</strong>
        <span class="meta">
          {source.state === 'searching'
            ? elapsed(source.startedAt)
            : source.state === 'done'
              ? `${source.count ?? 0}`
              : source.state === 'timed_out'
                ? 'timeout'
                : 'err'}
        </span>
      </div>
    {/each}
  </div>

  <p class="summary" role="status">
    {#if searchState.lifecycle === 'finished'}
      Done · <b>{searchState.rows.length}</b> releases ({searchState.total} offers)
    {:else if searchState.lifecycle === 'cancelled'}
      Cancelled
    {:else}
      Scanning <b>{answered}/{searchState.sources.length}</b> sources…
    {/if}
  </p>
</div>

<style>
  .telemetry-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.5rem 0.75rem;
    background: color-mix(in srgb, var(--cui-surface-2) 76%, transparent);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-secondary);
    font: 12px var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .source-pills {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .source-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 9px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    font-size: 0.7rem;
  }

  .source-pill strong {
    color: var(--cui-text-primary);
    font-weight: 700;
  }

  .source-pill .meta {
    color: var(--cui-text-tertiary);
    font-weight: 700;
  }

  .source-pill.searching {
    border-color: color-mix(in srgb, var(--cui-primary) 36%, var(--cui-glass-border));
  }

  .source-pill.searching .meta {
    color: var(--cui-primary);
  }

  .source-pill.done {
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
  }

  .source-pill.done .meta {
    color: var(--cui-secondary);
  }

  .source-pill.failed {
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .source-pill.failed strong,
  .source-pill.failed .meta {
    color: var(--cui-danger);
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .searching .dot {
    background: var(--cui-primary);
    box-shadow: 0 0 6px color-mix(in srgb, var(--cui-primary) 70%, transparent);
  }

  .done .dot {
    background: var(--cui-secondary);
  }

  .failed .dot {
    background: var(--cui-danger);
  }

  .summary {
    margin: 0;
    font-size: 0.72rem;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }

  .summary b {
    color: var(--cui-text-primary);
  }

  @media (prefers-reduced-motion: no-preference) {
    .searching .dot {
      animation: pulse 1.1s ease-in-out infinite;
    }
  }

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
</style>
