<script lang="ts">
  import { untrack } from 'svelte';
  import { Modal } from '@media-set/core-ui';
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import { SearchStore } from '$lib/stores/search.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import { canChoosePath } from '$lib/stores/search.paths';
  import SearchSourceStatus from './SearchSourceStatus.svelte';
  import SearchResultRow from './SearchResultRow.svelte';
  let {
    open,
    media,
    target,
    onClose,
  }: { open: boolean; media: MediaRefDto; target: TargetDto; onClose: () => void } = $props();
  const search = new SearchStore();
  let filter = $state('');
  let sort = $state('Best');
  const sources = $derived([
    ...new Set([
      ...search.state.sources.map((s) => s.source),
      ...search.state.rows.flatMap((r) => r.sources),
    ]),
  ]);
  const rows = $derived.by(() => {
    const rows = search.state.rows.filter((r) => !filter || r.sources.includes(filter));
    if (sort === 'Size') rows.sort((a, b) => (b.size_bytes ?? -1) - (a.size_bytes ?? -1));
    if (sort === 'Seeders') rows.sort((a, b) => (b.seeders ?? -1) - (a.seeders ?? -1));
    if (sort === 'Cache')
      rows.sort((a, b) => Number(b.cache.kind === 'cached') - Number(a.cache.kind === 'cached'));
    return rows;
  });
  const episodes = $derived.by(() => {
    if (target.kind !== 'season') return [];
    const season = target.season;
    return [
      ...new Set(
        rows.flatMap((r) =>
          r.coverage.kind === 'episodes' && r.coverage.season === season ? r.coverage.episodes : [],
        ),
      ),
    ].sort((a, b) => a - b);
  });
  const pack = $derived(
    target.kind === 'season' &&
      rows.some(
        (r) =>
          (r.coverage.kind === 'season_pack' && r.coverage.season === target.season) ||
          (r.coverage.kind === 'multi_season' && r.coverage.seasons.includes(target.season)),
      ),
  );
  $effect(() => {
    if (!open) return;
    const m = media;
    const t = target;
    // Session I/O belongs to lifecycle; untrack prevents response state from restarting it.
    untrack(() => {
      if (!pluginsStore.loaded) void pluginsStore.load().catch(() => {});
      void search.start(m, t);
    });
    return () => {
      void search.close();
    };
  });
</script>

<Modal {open} {onClose} maxWidth="800px" accent="var(--cui-primary)">
  {#snippet header()}<h2>
      {media.title}{target.kind !== 'movie' ? ` · Season ${target.season}` : ''}
    </h2>{/snippet}
  <div class="body">
    {#if search.error}<p role="alert" class="error">{search.error}</p>{/if}
    <SearchSourceStatus state={search.state} />
    <div class="controls">
      <div class="filters" aria-label="Filter sources">
        <button class:active={!filter} aria-pressed={!filter} onclick={() => (filter = '')}
          >All · {search.state.rows.length}</button
        >
        {#each sources as source (source)}
          <button
            class:active={filter === source}
            aria-pressed={filter === source}
            onclick={() => (filter = source)}
          >
            {search.state.sources.find((s) => s.source === source)?.label ?? source} · {search.state.rows.filter(
              (r) => r.sources.includes(source),
            ).length}
          </button>
        {/each}
      </div>
      <label
        >Sort <select bind:value={sort}
          >{#each ['Best', 'Size', 'Seeders', 'Cache'] as value (value)}<option>{value}</option
            >{/each}</select
        ></label
      >
    </div>
    <div class="results" role="region" aria-label="Search results" aria-busy={search.starting}>
      {#each rows as row (row.id)}
        <SearchResultRow
          {row}
          {target}
          choosePath={canChoosePath(row, pluginsStore.instances)}
          grabbed={search.grabbed[row.candidates[0]]}
          busy={search.busy.has(row.candidates[0])}
          onGrab={(candidate, path) => search.grab(candidate, path)}
        />
      {:else}<p>
          {search.starting
            ? 'Starting search…'
            : search.state.lifecycle === 'finished'
              ? 'No matching results.'
              : 'Waiting for results…'}
        </p>{/each}
      {#if target.kind === 'season' && (episodes.length || pack)}
        <section aria-label="Season coverage" class="coverage">
          <h3>Season {target.season} coverage</h3>
          {#each episodes as episode (episode)}<span>E{String(episode).padStart(2, '0')}</span
            >{/each}
          {#if pack}<p>Season pack available. Episode count not supplied.</p>{:else}<p>
              Known episodes only; full season episode count not supplied.
            </p>{/if}
        </section>
      {/if}
    </div>
  </div>
  {#snippet footer()}<button onclick={onClose}>Close</button>{/snippet}
</Modal>

<style>
  h2 {
    margin: 0;
    font-size: 1.1rem;
    color: var(--cui-text-primary);
  }
  .body {
    display: flex;
    flex-direction: column;
    max-height: 70dvh;
    min-height: 0;
    color: var(--cui-text-secondary);
  }
  .controls,
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .controls {
    padding: 12px 0;
    border-bottom: 1px solid var(--cui-glass-border);
  }
  button,
  select {
    padding: 8px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    cursor: pointer;
  }
  .active {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: var(--cui-surface-active);
  }
  .results {
    overflow-y: auto;
    min-height: 160px;
  }
  .error {
    color: var(--cui-danger);
  }
  .coverage {
    padding: 12px;
    font: 12px var(--cui-font-mono);
  }
  .coverage span {
    display: inline-block;
    padding: 6px;
    margin: 2px;
    border: 1px solid var(--cui-success);
    color: var(--cui-success);
  }
</style>
