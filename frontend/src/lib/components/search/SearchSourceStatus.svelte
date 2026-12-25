<script lang="ts">
  import { Check, Clock, TriangleAlert } from 'lucide-svelte';
  import type { SearchState } from '$lib/stores/search.reducer';

  let { state: search, shown }: { state: SearchState; shown?: number } = $props();
  let now = $state(Date.now());
  const pending = $derived(search.sources.filter((s) => s.state === 'searching').length);
  const scanning = $derived(search.lifecycle === 'running' && pending > 0);

  $effect(() => {
    if (!scanning) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  function elapsed(start: number) {
    const seconds = Math.max(0, Math.floor((now - start) / 1000));
    return `${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`;
  }
</script>

<div class="source-status">
  <ul aria-label="Source status">
    {#each search.sources as source (source.source)}
      <li>
        {#if source.state === 'done'}
          <Check size={16} aria-hidden="true" />
          {source.label} <b>{source.count ?? 0}</b>
        {:else if source.state === 'searching' && scanning}
          <Clock size={16} aria-hidden="true" />
          {source.label} <b>{elapsed(source.startedAt)}</b>
        {:else}
          <TriangleAlert size={16} aria-hidden="true" color="var(--cui-warning)" />
          <span
            >{source.label}: {source.message ||
              (source.state === 'timed_out' ? 'Timed out' : 'Unavailable')}</span
          >
        {/if}
      </li>
    {/each}
  </ul>
  <p role="status">
    {#if search.lifecycle === 'cancelled'}
      Search cancelled
    {:else if search.lifecycle === 'running'}
      {search.sources.length - pending} of {search.sources.length} sources responded
    {:else}
      {#if shown !== undefined && shown !== search.rows.length}<b>{shown}</b> of{/if}
      <b>{search.rows.length}</b>
      {search.rows.length === 1 ? 'release' : 'releases'}
      {#if (shown === undefined || shown === search.rows.length) && search.total > search.rows.length}
        · {search.total} offers{/if}
    {/if}
  </p>
</div>

<style>
  .source-status,
  ul,
  li {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .source-status,
  ul {
    flex-wrap: wrap;
    column-gap: var(--cui-space-md);
    padding: 0;
    margin: 0;
    min-width: 0;
  }

  .source-status {
    justify-content: space-between;
    padding-block: var(--cui-space-xs);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    overflow-wrap: anywhere;
  }

  b {
    font: 600 var(--cui-text-xs)/1.4 var(--cui-font-mono);
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }
</style>
