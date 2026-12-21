<script lang="ts">
  import { FolderUp, LayoutGrid, List, ListChecks, Plus, RefreshCw, Search } from 'lucide-svelte';
  import DiscoverFilterBar, {
    type DiscoverMediaType,
    type UnifiedGenre,
  } from '$lib/components/DiscoverFilterBar.svelte';
  import type { LibraryDiskModalMode } from './ImportDialog.svelte';
  import type { LibraryCollection } from './LibraryCollectionsGrid.svelte';

  interface Props {
    activeTab: 'tv' | 'movies' | 'collections';
    filterMediaType: 'movie' | 'tv';
    collections: LibraryCollection[];
    profileOptions?: string[];
    filterProfile?: string;
    viewMode?: 'grid' | 'list';
    selectMode?: boolean;
    selectedCount?: number;
    missingCount?: number;
    sortBy: string;
    searchQuery: string;
    selectedGenres: UnifiedGenre[];
    selectedProviders?: number[];
    originCountry?: string;
    fromYear: string;
    toYear: string;
    minRating: number;
    maxRating: number;
    resolvedGenreIds: number[];
    hasFilter: boolean;
    filterStatus: string;
    onStreamFilterChange?: () => void;
    onMediaTypeChange: (type: DiscoverMediaType) => void;
    onSortChange: (value: string) => void;
    onSearchInput: () => void;
    onGenreToggle: (genre: UnifiedGenre) => void;
    onYearChange: () => void;
    onRatingChange: () => void;
    onClearAll: () => void;
    onOpenQuickAdd?: () => void;
    onOpenDiskModal?: (mode: LibraryDiskModalMode) => void;
    onToggleSelectMode?: () => void;
  }

  let {
    activeTab,
    filterMediaType,
    collections,
    profileOptions = [],
    filterProfile = $bindable('all'),
    viewMode = $bindable<'grid' | 'list'>('grid'),
    selectMode = false,
    selectedCount = 0,
    missingCount = 0,
    sortBy = $bindable(),
    searchQuery = $bindable(),
    selectedGenres = $bindable(),
    selectedProviders = $bindable([] as number[]),
    originCountry = $bindable(''),
    fromYear = $bindable(),
    toYear = $bindable(),
    minRating = $bindable(),
    maxRating = $bindable(),
    resolvedGenreIds = $bindable(),
    hasFilter = $bindable(),
    filterStatus = $bindable(),
    onStreamFilterChange,
    onMediaTypeChange,
    onSortChange,
    onSearchInput,
    onGenreToggle,
    onYearChange,
    onRatingChange,
    onClearAll,
    onOpenQuickAdd,
    onOpenDiskModal,
    onToggleSelectMode,
  }: Props = $props();

  const librarySortOptions = [
    { value: 'title', label: 'Title A→Z' },
    { value: 'year', label: 'Release Year ↓' },
    { value: 'size', label: 'Size on Disk ↓' },
    { value: 'missing', label: 'Missing Files ↓' },
  ];

  const collectionMovieCount = $derived(
    collections.reduce((sum, collection) => sum + collection.movies.length, 0),
  );

  const statusOptions = $derived<readonly { id: string; label: string }[]>(
    activeTab === 'tv'
      ? [
          { id: 'all', label: 'All statuses' },
          { id: 'continuing', label: 'Continuing' },
          { id: 'ended', label: 'Ended' },
          { id: 'missing', label: 'Missing' },
          { id: 'complete', label: 'Complete' },
          { id: 'monitored', label: 'Monitored' },
          { id: 'unmonitored', label: 'Unmonitored' },
        ]
      : [
          { id: 'all', label: 'All statuses' },
          { id: 'downloaded', label: 'On Disk' },
          { id: 'missing', label: 'Missing' },
          { id: 'monitored', label: 'Monitored' },
          { id: 'unmonitored', label: 'Unmonitored' },
        ],
  );
</script>

<div class="library-control-shell">
  <DiscoverFilterBar
    mediaType={activeTab === 'collections' ? 'collections' : filterMediaType}
    includeCollectionTab
    hideNonCollectionFilters
    showDiscoveryStreams
    customSortOptions={librarySortOptions}
    {onStreamFilterChange}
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
    bind:selectedProviders
    bind:originCountry
    bind:fromYear
    bind:toYear
    bind:minRating
    bind:maxRating
    bind:resolvedGenreIds
    bind:hasFilter
  />

  {#if activeTab === 'collections'}
    <div class="library-toolbar">
      <div class="collection-mode-copy">
        <h2>Movie collections</h2>
        <p>
          {collections.length} collections · {collectionMovieCount} movies grouped automatically using
          TMDB metadata.
        </p>
      </div>
      {#if onOpenQuickAdd}
        <button type="button" class="lib-tb-btn is-primary" onclick={onOpenQuickAdd}>
          <Plus size={16} aria-hidden="true" /> Add
        </button>
      {/if}
    </div>
  {:else}
    <div class="library-toolbar">
      <!-- Left: Operations Cluster -->
      <div class="ops-cluster" role="group" aria-label="Library operations">
        {#if onOpenQuickAdd}
          <button type="button" class="lib-tb-btn is-primary" onclick={onOpenQuickAdd}>
            <Plus size={16} aria-hidden="true" />
            <span>Add</span>
          </button>
        {/if}

        {#if onOpenDiskModal}
          <button type="button" class="lib-tb-btn" onclick={() => onOpenDiskModal('manual')}>
            <FolderUp size={16} aria-hidden="true" />
            <span class="full-label">Manual Import</span><span
              class="short-label"
              aria-hidden="true">Import</span
            >
          </button>
          <button type="button" class="lib-tb-btn" onclick={() => onOpenDiskModal('scan')}>
            <RefreshCw size={16} aria-hidden="true" />
            <span class="full-label">Refresh &amp; Scan</span><span
              class="short-label"
              aria-hidden="true">Scan</span
            >
          </button>
          <button type="button" class="lib-tb-btn" onclick={() => onOpenDiskModal('missing')}>
            <Search size={16} aria-hidden="true" />
            <span class="full-label">Search Missing</span><span
              class="short-label"
              aria-hidden="true">Missing</span
            >
            {#if missingCount > 0}
              <span class="lib-tb-count is-warn">{missingCount}</span>
            {/if}
          </button>
        {/if}

        {#if onToggleSelectMode}
          <button
            type="button"
            class="lib-tb-btn"
            class:is-active={selectMode}
            aria-pressed={selectMode}
            onclick={onToggleSelectMode}
          >
            <ListChecks size={16} aria-hidden="true" />
            <span class="full-label">{selectMode ? 'Exit Mass Edit' : 'Mass Edit'}</span><span
              class="short-label"
              aria-hidden="true">{selectMode ? 'Exit' : 'Edit'}</span
            >
            {#if selectMode && selectedCount > 0}
              <span class="lib-tb-count">{selectedCount}</span>
            {/if}
          </button>
        {/if}
      </div>

      <!-- Right: View & Filter Cluster -->
      <div class="view-cluster" role="group" aria-label="Library view and filters">
        <select
          class="toolbar-filter-select"
          class:is-filtered={filterStatus !== 'all'}
          aria-label="Filter library items by status"
          bind:value={filterStatus}
        >
          {#each statusOptions as opt (opt.id)}
            <option value={opt.id}>{opt.label}</option>
          {/each}
        </select>

        <select
          class="toolbar-filter-select"
          class:is-filtered={filterProfile !== 'all'}
          aria-label="Filter by quality profile"
          bind:value={filterProfile}
        >
          <option value="all">All Profiles</option>
          {#each profileOptions as prof (prof)}
            <option value={prof}>{prof}</option>
          {/each}
        </select>

        <div class="view-switch" role="radiogroup" aria-label="Library layout">
          <button
            type="button"
            role="radio"
            class="view-btn"
            class:active={viewMode === 'grid'}
            aria-checked={viewMode === 'grid'}
            tabindex={viewMode === 'grid' ? 0 : -1}
            aria-label="Posters grid view"
            title="Posters grid view"
            onclick={() => (viewMode = 'grid')}
            onkeydown={(e) => {
              if (['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp'].includes(e.key)) {
                e.preventDefault();
                viewMode = 'list';
                const parent = e.currentTarget.parentElement;
                queueMicrotask(() =>
                  parent?.querySelectorAll<HTMLButtonElement>('[role="radio"]')[1]?.focus(),
                );
              }
            }}
          >
            <LayoutGrid size={16} aria-hidden="true" />
          </button>
          <button
            type="button"
            role="radio"
            class="view-btn"
            class:active={viewMode === 'list'}
            aria-checked={viewMode === 'list'}
            tabindex={viewMode === 'list' ? 0 : -1}
            aria-label="Overview list view"
            title="Overview list view"
            onclick={() => (viewMode = 'list')}
            onkeydown={(e) => {
              if (['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp'].includes(e.key)) {
                e.preventDefault();
                viewMode = 'grid';
                const parent = e.currentTarget.parentElement;
                queueMicrotask(() =>
                  parent?.querySelectorAll<HTMLButtonElement>('[role="radio"]')[0]?.focus(),
                );
              }
            }}
          >
            <List size={16} aria-hidden="true" />
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .library-control-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    min-width: 0;
    flex-shrink: 0;
  }
  .library-toolbar,
  .ops-cluster,
  .view-cluster,
  .view-switch {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .library-toolbar {
    justify-content: space-between;
    flex-wrap: wrap;
    padding: 0 var(--cui-space-md) var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .ops-cluster {
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
  }
  .lib-tb-btn,
  .view-btn,
  .toolbar-filter-select {
    min-height: 36px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs) var(--cui-font-body);
    cursor: pointer;
  }
  .lib-tb-btn,
  .view-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding-inline: var(--cui-space-xs);
    border-color: var(--cui-glass-border);
    background: var(--cui-glass);
  }
  .lib-tb-btn:focus-visible,
  .view-btn:focus-visible,
  .toolbar-filter-select:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .lib-tb-btn.is-primary {
    background: var(--cui-primary);
    color: var(--cui-surface-0);
    padding-inline: var(--cui-space-md);
  }
  .lib-tb-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
  }
  .lib-tb-count.is-warn {
    color: var(--cui-warning);
  }
  .view-cluster {
    max-width: 100%;
  }
  .toolbar-filter-select {
    min-width: 0;
    max-width: 10rem;
    text-overflow: ellipsis;
    color: var(--cui-text-primary);
    padding-inline: var(--cui-space-xs);
    border-color: var(--cui-glass-border);
    background: var(--cui-surface-2);
  }
  .toolbar-filter-select option {
    color: var(--cui-text-primary);
    background: var(--cui-surface-2);
  }
  .view-switch {
    flex: none;
    gap: 0;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  .view-btn.active,
  .lib-tb-btn.is-active,
  .toolbar-filter-select.is-filtered {
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-selected);
    color: var(--cui-primary);
  }
  .short-label {
    display: none;
  }
  .collection-mode-copy h2 {
    margin: 0;
    font: 600 var(--cui-text-base) var(--cui-font-heading);
  }
  .collection-mode-copy p {
    margin: var(--cui-space-xxs) 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  @media (hover: hover) {
    .lib-tb-btn:not(.is-primary):hover,
    .view-btn:not(.active):hover {
      color: var(--cui-text-primary);
      background: var(--cui-surface-hover);
    }
    .lib-tb-btn.is-primary:hover {
      background: color-mix(in srgb, var(--cui-primary) 75%, var(--cui-text-primary));
    }
  }
  @media (pointer: coarse), (max-width: 768px) {
    .lib-tb-btn,
    .view-btn,
    .toolbar-filter-select {
      min-height: var(--cui-touch-min);
    }
    .view-btn {
      min-width: var(--cui-touch-min);
    }
  }
  @media (max-width: 768px) {
    .library-toolbar {
      padding-inline: var(--cui-space-sm);
    }
    .view-cluster {
      width: 100%;
      gap: var(--cui-space-xxs);
    }
    .toolbar-filter-select {
      flex: 1 1 0;
      max-width: none;
      padding-inline: var(--cui-space-xxs);
    }
    .ops-cluster {
      width: 100%;
      display: grid;
      grid-template-columns: repeat(5, minmax(0, 1fr));
    }
    .ops-cluster .lib-tb-btn {
      gap: 3px;
      padding: 5px 1px;
      flex-wrap: wrap;
      font-size: 0.69rem;
      overflow-wrap: anywhere;
    }
    .full-label {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
    .short-label,
    .ops-cluster .lib-tb-btn.is-primary span {
      display: block;
      flex-basis: 100%;
      order: 1;
    }
  }
</style>
