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

<div class="sources">
  {#each searchState.sources as source (source.source)}
    <div
      class="source"
      class:searching={source.state === 'searching'}
      class:done={source.state === 'done'}
      class:failed={source.state === 'failed' || source.state === 'timed_out'}
    >
      <span class="dot" aria-hidden="true"></span><strong>{source.label}</strong>
      <span
        >{source.state === 'searching'
          ? `Searching · ${elapsed(source.startedAt)}`
          : source.state === 'done'
            ? `${source.count ?? 0} results`
            : (source.message ?? source.state.replaceAll('_', ' '))}</span
      >
    </div>
  {/each}
  <p role="status">
    {#if searchState.lifecycle === 'finished'}Search finished · {searchState.total} results in {searchState
        .rows.length} groups
    {:else if searchState.lifecycle === 'cancelled'}Search cancelled
    {:else}Searching… {answered} of {searchState.sources.length} sources answered{/if}
  </p>
</div>

<style>
  .sources {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font: 12px var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .source {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
  }
  strong {
    color: var(--cui-text-primary);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--cui-text-tertiary);
  }
  .searching .dot {
    background: var(--cui-primary);
  }
  .done .dot {
    background: var(--cui-secondary);
  }
  .failed .dot {
    background: var(--cui-danger);
  }
  .failed {
    color: var(--cui-danger);
  }
  p {
    border-top: 1px solid var(--cui-glass-border);
    padding-top: 8px;
  }
  @media (prefers-reduced-motion: no-preference) {
    .searching .dot {
      animation: pulse 1s infinite;
    }
  }
  @keyframes pulse {
    50% {
      opacity: 0.4;
    }
  }
</style>
