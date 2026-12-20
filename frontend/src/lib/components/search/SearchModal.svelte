<!-- Lucian UX/UI Prompt #092 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#092 -->
<script lang="ts">
  import { untrack } from 'svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import { SearchStore } from '$lib/stores/search.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import { canChoosePath } from '$lib/stores/search.paths';
  import SearchSourceStatus from './SearchSourceStatus.svelte';
  import SearchResultRow from './SearchResultRow.svelte';
  import OrbitSearchSpinner from '$lib/components/smart-search/OrbitSearchSpinner.svelte';
  let {
    open,
    media,
    target,
    onClose,
  }: { open: boolean; media: MediaRefDto; target: TargetDto; onClose: () => void } = $props();
  const search = new SearchStore();
  let filter = $state('');
  let sort = $state('Best');
  const sourceLabelMap = $derived.by((): Record<string, string> => {
    const map: Record<string, string> = { 'fshare-catalog': 'Fshare' };
    for (const inst of pluginsStore.instances) {
      if (inst.name?.trim()) map[inst.id] = inst.name.trim();
    }
    return map;
  });
  const labeledState = $derived({
    ...search.state,
    sources: search.state.sources.map((s) => ({
      ...s,
      label:
        sourceLabelMap[s.source] ??
        (s.label.toLowerCase().startsWith('fshare') ? 'Fshare' : s.label),
    })),
  });
  const isSearching = $derived(search.starting || search.state.lifecycle === 'running');
  const sources = $derived([
    ...new Set([
      ...labeledState.sources.map((s) => s.source),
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

<Modal
  {open}
  {onClose}
  maxWidth="840px"
  accent="var(--cui-primary)"
  ariaLabel={`Search releases for ${media.title}`}
>
  {#snippet header()}
    <h2>
      {media.title}{target.kind !== 'movie' ? ` · Season ${target.season}` : ''}
    </h2>
    <button type="button" class="close-btn" aria-label="Close search dialog" onclick={onClose}>
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}
  <div class="body">
    {#if search.error}<p role="alert" class="error">{search.error}</p>{/if}
    {#if !isSearching || search.state.rows.length > 0}
      <SearchSourceStatus state={labeledState} />
    {/if}
    {#if !isSearching || search.state.rows.length > 0}
      <div class="controls">
        <div class="filters" aria-label="Filter sources">
          <button
            type="button"
            class="filter-chip"
            class:active={!filter}
            aria-pressed={!filter}
            onclick={() => (filter = '')}>All · {search.state.rows.length}</button
          >
          {#each sources as source (source)}
            <button
              type="button"
              class="filter-chip"
              class:active={filter === source}
              aria-pressed={filter === source}
              onclick={() => (filter = source)}
            >
              {labeledState.sources.find((s) => s.source === source)?.label ??
                sourceLabelMap[source] ??
                source} · {search.state.rows.filter((r) => r.sources.includes(source)).length}
            </button>
          {/each}
        </div>
        <label class="sort-field"
          ><span>Sort</span>
          <select bind:value={sort}
            >{#each ['Best', 'Size', 'Seeders', 'Cache'] as value (value)}<option>{value}</option
              >{/each}</select
          ></label
        >
      </div>
    {/if}
    <div class="results" role="region" aria-label="Search results" aria-busy={isSearching}>
      {#each rows as row (row.id)}
        <SearchResultRow
          {row}
          {target}
          sourceLabels={sourceLabelMap}
          choosePath={canChoosePath(row, pluginsStore.instances)}
          grabbed={search.grabbed[row.candidates[0]]}
          busy={search.busy.has(row.candidates[0])}
          onGrab={(candidate, path) => search.grab(candidate, path)}
        />
      {:else}
        {#if !isSearching && search.state.lifecycle === 'finished'}
          <div class="u092-empty" role="status">
            <div class="u092-art" aria-hidden="true">
              <svg viewBox="0 0 150 92">
                <path class="u092-shelf" d="M8 30h134M8 56h134M8 82h134" />
                <g class="u092-lens">
                  <circle cx="34" cy="38" r="20" />
                  <path class="gl" d="M24 30a12 12 0 0 1 8-5" />
                  <path d="M48 52l14 14" />
                </g>
              </svg>
            </div>
            <p class="empty-note">No matching results.</p>
            {#if filter && search.state.rows.length > 0}
              <button type="button" class="u092-sg" onclick={() => (filter = '')}>
                <s
                  >{labeledState.sources.find((s) => s.source === filter)?.label ??
                    sourceLabelMap[filter] ??
                    filter}</s
                >
                <span><b>Show all {search.state.rows.length} results</b></span>
                <svg viewBox="0 0 15 15" aria-hidden="true">
                  <path d="M3 7.5h9M8.5 4l3.5 3.5L8.5 11" />
                </svg>
              </button>
            {/if}
          </div>
        {:else}
          <div class="orbit-loading-wrap">
            <OrbitSearchSpinner sources={labeledState.sources} done={false} onCancel={onClose} />
          </div>
        {/if}
      {/each}
      {#if target.kind === 'season' && (episodes.length || pack)}
        <section aria-label="Season coverage" class="coverage">
          <h3>Season {target.season} coverage</h3>
          <div class="coverage-badges">
            {#each episodes as episode (episode)}<span>E{String(episode).padStart(2, '0')}</span
              >{/each}
          </div>
          {#if pack}<p>Season pack available. Episode count not supplied.</p>{:else}<p>
              Known episodes only; full season episode count not supplied.
            </p>{/if}
        </section>
      {/if}
    </div>
  </div>
  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="sm" onclick={onClose}>Close</Button>
    </div>
  {/snippet}
</Modal>

<style>
  h2 {
    margin: 0;
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }
  .body {
    display: flex;
    flex-direction: column;
    max-height: 70dvh;
    min-height: 0;
    color: var(--cui-text-secondary);
    gap: var(--cui-space-sm);
  }
  .controls,
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    align-items: center;
  }
  .controls {
    justify-content: space-between;
    padding: var(--cui-space-sm) 0;
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .filter-chip,
  select {
    min-height: 36px;
    padding: 0 var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .filter-chip:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }
  .filter-chip.active {
    border-color: var(--cui-glass-border-active);
    color: var(--cui-primary);
    background: var(--cui-surface-active);
  }
  .sort-field {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }
  select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }
  .results {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    overflow-y: auto;
    min-height: 160px;
  }
  .orbit-loading-wrap {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--cui-space-md) 0;
  }
  .empty-note {
    padding: var(--cui-space-md);
    text-align: center;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    margin: 0;
  }
  .u092-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: var(--cui-space-lg) var(--cui-space-md);
    gap: var(--cui-space-xs);
  }
  .u092-art {
    width: 132px;
    height: 82px;
  }
  .u092-art svg {
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  .u092-shelf {
    stroke: color-mix(in srgb, var(--cui-text-primary) 18%, transparent);
    stroke-width: 3;
    stroke-linecap: round;
    stroke-dasharray: 2 9;
  }
  .u092-lens {
    animation: u092-scan 3.6s ease-in-out infinite;
  }
  @keyframes u092-scan {
    0%,
    100% {
      transform: translate(0, 0) rotate(0);
    }
    25% {
      transform: translate(46px, 10px) rotate(8deg);
    }
    50% {
      transform: translate(78px, -4px) rotate(-4deg);
    }
    75% {
      transform: translate(30px, -8px) rotate(-10deg);
    }
  }
  .u092-lens circle {
    fill: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    stroke: var(--cui-primary);
    stroke-width: 4.5;
  }
  .u092-lens path {
    stroke: var(--cui-primary);
    stroke-width: 6.5;
    stroke-linecap: round;
  }
  .u092-lens .gl {
    fill: none;
    stroke: var(--cui-text-primary);
    stroke-opacity: 0.72;
    stroke-width: 2.8;
  }
  .u092-sg {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    min-height: 40px;
    padding: 4px 12px 4px 8px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .u092-sg:hover {
    background: var(--cui-surface-3);
    border-color: var(--cui-primary);
  }
  .u092-sg s {
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--cui-surface-1);
    text-decoration: line-through;
    text-decoration-color: var(--cui-danger);
    font-family: var(--cui-font-mono);
    color: var(--cui-text-primary);
  }
  .u092-sg b {
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .u092-sg svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  @media (prefers-reduced-motion: reduce) {
    .u092-lens {
      animation: none;
    }
  }
  .error {
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 30%, transparent);
    color: var(--cui-danger);
    font-size: var(--cui-text-sm);
  }
  .coverage {
    margin-top: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    font: 12px var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .coverage h3 {
    font-size: var(--cui-text-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
    margin-bottom: var(--cui-space-xs);
  }
  .coverage-badges {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
    margin-bottom: var(--cui-space-xs);
  }
  .coverage span {
    display: inline-block;
    padding: 4px 8px;
    background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 35%, transparent);
    color: var(--cui-secondary);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
