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
  let pillX = $state(4);
  let pillY = $state(4);
  let pillW = $state(0);
  let pillH = $state(30);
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
    align-items: center;
    min-height: 38px;
    max-width: 100%;
    padding: 4px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }
  .u039-pill {
    position: absolute;
    left: 0;
    top: 0;
    width: var(--w, 0px);
    height: var(--h, 30px);
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, transparent);
    box-shadow:
      0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 15%, transparent);
    transform: translate(var(--x, 4px), var(--y, 4px));
    opacity: 0;
    pointer-events: none;
    transition:
      transform 0.35s cubic-bezier(0.25, 1, 0.5, 1),
      width 0.35s cubic-bezier(0.25, 1, 0.5, 1),
      height 0.35s cubic-bezier(0.25, 1, 0.5, 1),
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
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 30px;
    min-height: 30px;
    padding: 0 0.72rem;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm, 6px);
    background: transparent;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    cursor: pointer;
    white-space: nowrap;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .status-chip:hover:not(.active) {
    color: var(--cui-text-secondary);
  }
  .status-chip.active {
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }
  .status-group:not(.pill-ready) .status-chip.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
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
      height: 34px;
      min-height: 34px;
    }
    .collection-mode-bar {
      flex-direction: column;
      align-items: flex-start;
      padding: var(--cui-space-sm) var(--cui-space-md);
    }
  }
</style>
