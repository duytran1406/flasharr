<!-- Lucian UX/UI Prompt #039 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#039 -->
<script lang="ts">
  import { resolve } from '$app/paths';
  import { Badge, Button } from '@media-set/core-ui';
  import DiscoverFilterBar, {
    type DiscoverMediaType,
    type UnifiedGenre,
  } from '$lib/components/DiscoverFilterBar.svelte';
  import type { LibraryCollection } from './LibraryCollectionsGrid.svelte';

  interface Props {
    activeTab: 'tv' | 'movies' | 'collections';
    filterMediaType: 'movie' | 'tv';
    collections: LibraryCollection[];
    sortBy: string;
    searchQuery: string;
    selectedGenres: UnifiedGenre[];
    fromYear: string;
    toYear: string;
    minRating: number;
    maxRating: number;
    resolvedGenreIds: number[];
    hasFilter: boolean;
    filterStatus: string;
    onMediaTypeChange: (type: DiscoverMediaType) => void;
    onSortChange: (value: string) => void;
    onSearchInput: () => void;
    onGenreToggle: (genre: UnifiedGenre) => void;
    onYearChange: () => void;
    onRatingChange: () => void;
    onClearAll: () => void;
  }

  let {
    activeTab,
    filterMediaType,
    collections,
    sortBy = $bindable(),
    searchQuery = $bindable(),
    selectedGenres = $bindable(),
    fromYear = $bindable(),
    toYear = $bindable(),
    minRating = $bindable(),
    maxRating = $bindable(),
    resolvedGenreIds = $bindable(),
    hasFilter = $bindable(),
    filterStatus = $bindable(),
    onMediaTypeChange,
    onSortChange,
    onSearchInput,
    onGenreToggle,
    onYearChange,
    onRatingChange,
    onClearAll,
  }: Props = $props();

  const librarySortOptions = [
    { value: 'title', label: 'Title A→Z' },
    { value: 'year', label: 'Release Year ↓' },
    { value: 'size', label: 'Size on Disk ↓' },
  ];

  const collectionMovieCount = $derived(
    collections.reduce((sum, collection) => sum + collection.movies.length, 0),
  );

  const statusOptions = $derived<readonly { id: string; label: string }[]>(
    activeTab === 'tv'
      ? [
          { id: 'all', label: 'All' },
          { id: 'continuing', label: 'Continuing' },
          { id: 'ended', label: 'Ended' },
          { id: 'missing', label: 'Missing' },
          { id: 'complete', label: 'Complete' },
        ]
      : [
          { id: 'all', label: 'All' },
          { id: 'downloaded', label: 'Downloaded' },
          { id: 'missing', label: 'Missing' },
          { id: 'monitored', label: 'Monitored' },
        ],
  );

  let statusGroupEl = $state<HTMLDivElement | null>(null);
  let pillX = $state(3);
  let pillY = $state(3);
  let pillW = $state(0);
  let pillH = $state(36);
  let pillReady = $state(false);
  let pillAnimated = $state(false);
  let lastMeasuredTab: string = '';

  function syncPill(animate: boolean) {
    if (!statusGroupEl) return;
    const activeBtn =
      statusGroupEl.querySelector<HTMLButtonElement>(`button[data-status-id="${filterStatus}"]`) ??
      statusGroupEl.querySelector<HTMLButtonElement>('button[data-status-id]');
    if (!activeBtn) return;

    pillAnimated = animate;
    pillX = activeBtn.offsetLeft;
    pillY = activeBtn.offsetTop;
    pillW = activeBtn.offsetWidth;
    pillH = activeBtn.offsetHeight;
    pillReady = pillW > 0;

    if (!animate) {
      requestAnimationFrame(() => {
        pillAnimated = true;
      });
    }
  }

  function selectStatus(nextId: string, focusTarget = false) {
    if (filterStatus !== nextId) {
      filterStatus = nextId;
    }
    queueMicrotask(() => {
      syncPill(true);
      if (focusTarget && statusGroupEl) {
        statusGroupEl
          .querySelector<HTMLButtonElement>(`button[data-status-id="${nextId}"]`)
          ?.focus();
      }
    });
  }

  function handleStatusKeydown(event: KeyboardEvent, index: number) {
    const len = statusOptions.length;
    if (len === 0) return;
    let nextIndex = -1;
    if (event.key === 'ArrowRight') {
      nextIndex = (index + 1) % len;
    } else if (event.key === 'ArrowLeft') {
      nextIndex = (index - 1 + len) % len;
    } else if (event.key === 'Home') {
      nextIndex = 0;
    } else if (event.key === 'End') {
      nextIndex = len - 1;
    }
    if (nextIndex >= 0) {
      event.preventDefault();
      selectStatus(statusOptions[nextIndex].id, true);
    }
  }

  $effect(() => {
    void [activeTab, filterStatus, statusOptions.length];
    if (!statusGroupEl || activeTab === 'collections') {
      pillReady = false;
      return;
    }
    const tabChanged = lastMeasuredTab !== activeTab;
    lastMeasuredTab = activeTab;
    syncPill(!tabChanged && pillReady);

    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(() => {
      syncPill(false);
    });
    observer.observe(statusGroupEl);
    return () => {
      observer.disconnect();
    };
  });
</script>

<div class="library-control-shell">
  <DiscoverFilterBar
    mediaType={activeTab === 'collections' ? 'collections' : filterMediaType}
    includeCollectionTab
    hideNonCollectionFilters
    customSortOptions={librarySortOptions}
    {onMediaTypeChange}
    {onSortChange}
    {onSearchInput}
    {onGenreToggle}
    {onYearChange}
    {onRatingChange}
    {onClearAll}
    bind:sortBy
    bind:searchQuery
    bind:selectedGenres
    bind:fromYear
    bind:toYear
    bind:minRating
    bind:maxRating
    bind:resolvedGenreIds
    bind:hasFilter
  />

  {#if activeTab === 'collections'}
    <div class="collection-mode-bar glass-panel">
      <div class="collection-mode-copy">
        <h3>Grouped Movie Collections</h3>
        <p>Assembled automatically from TMDB collection metadata across your movie catalog.</p>
      </div>
      <Badge variant="purple" size="sm">
        {collections.length} Collections · {collectionMovieCount} Movies
      </Badge>
    </div>
  {/if}

  {#if activeTab !== 'collections'}
    <div class="library-toolbar">
      <span class="status-label">STATUS</span>
      <div
        bind:this={statusGroupEl}
        class="status-group u039-tabs"
        class:pill-ready={pillReady}
        role="tablist"
        aria-label="Filter library items by status"
      >
        <span
          class="u039-pill"
          class:is-ready={pillReady}
          class:no-anim={!pillAnimated}
          aria-hidden="true"
          style:--x={`${pillX}px`}
          style:--y={`${pillY}px`}
          style:--w={`${pillW}px`}
          style:--h={`${pillH}px`}
        ></span>
        {#each statusOptions as opt, idx (opt.id)}
          <button
            type="button"
            role="tab"
            data-status-id={opt.id}
            class="status-chip u039-tab"
            class:active={filterStatus === opt.id}
            aria-selected={filterStatus === opt.id}
            tabindex={filterStatus === opt.id ? 0 : -1}
            onclick={() => selectStatus(opt.id)}
            onkeydown={(e) => handleStatusKeydown(e, idx)}
          >
            {opt.label}
          </button>
        {/each}
      </div>
      <div class="ops-shortcut">
        <Button href={resolve('/arr/wanted')} variant="ghost" size="sm" icon="tune">
          Library Ops
        </Button>
      </div>
    </div>
  {/if}
</div>

<style>
  .library-control-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md) 0;
    flex-shrink: 0;
  }
  .library-toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding-bottom: var(--cui-space-xs);
  }
  .ops-shortcut {
    margin-left: auto;
  }
  .status-label {
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-weight: 800;
    letter-spacing: 0.12em;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
  }
  .status-group {
    position: relative;
    display: inline-flex;
    flex-wrap: wrap;
    max-width: 100%;
    padding: 3px;
    gap: 2px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }
  .u039-pill {
    position: absolute;
    left: 0;
    top: 0;
    width: var(--w, 0px);
    height: var(--h, 36px);
    border-radius: calc(var(--cui-radius-control, 8px) - 2px);
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border: 1px solid var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    transform: translate(var(--x, 3px), var(--y, 3px));
    opacity: 0;
    pointer-events: none;
    transition:
      transform 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      width 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      height 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      opacity var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .u039-pill.is-ready {
    opacity: 1;
  }
  .u039-pill.no-anim {
    transition: none;
  }
  .status-chip {
    position: relative;
    z-index: 1;
    min-height: 36px;
    padding: 0 var(--cui-space-sm);
    border: 1px solid transparent;
    border-radius: calc(var(--cui-radius-control, 8px) - 2px);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    white-space: nowrap;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .status-chip:hover:not(.active) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }
  .status-chip.active {
    color: var(--cui-primary);
  }
  .status-group:not(.pill-ready) .status-chip.active {
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
  }
  @media (prefers-reduced-motion: reduce) {
    .u039-pill {
      transition: none;
    }
  }
  .collection-mode-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
  }
  .collection-mode-copy {
    min-width: 0;
  }
  .collection-mode-bar h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .collection-mode-bar p {
    margin: 0.2rem 0 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  @media (max-width: 768px) {
    .library-control-shell {
      position: sticky;
      top: 0;
      z-index: var(--cui-z-raised);
      background: var(--cui-glass-heavy);
      -webkit-backdrop-filter: blur(14px);
      backdrop-filter: blur(14px);
      padding: 0.65rem 0.75rem 0.75rem;
      border-bottom: 1px solid var(--cui-glass-border);
    }
    .status-chip {
      min-height: var(--cui-touch-min);
    }
    .collection-mode-bar {
      flex-direction: column;
      align-items: flex-start;
      padding: var(--cui-space-sm) var(--cui-space-md);
    }
  }
</style>
