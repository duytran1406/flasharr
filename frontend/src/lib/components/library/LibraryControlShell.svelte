<script lang="ts">
  import { FolderUp, LayoutGrid, List, ListChecks, Plus, RefreshCw, Search } from 'lucide-svelte';
  import DiscoverFilterBar, {
    type DiscoverMediaType,
    type UnifiedGenre,
  } from '$lib/components/discover/DiscoverFilterBar.svelte';
  import type { LibraryDiskModalMode } from './LibraryImportModal.svelte';

  interface Props {
    activeTab: 'tv' | 'movies' | 'collections';
    filterMediaType: 'movie' | 'tv';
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
    { value: 'year', label: 'Release year ↓' },
    { value: 'size', label: 'Size on disk ↓' },
    { value: 'missing', label: 'Missing files ↓' },
  ];

  const statusOptions = $derived<readonly { id: string; label: string }[]>(
    activeTab === 'tv'
      ? [
          { id: 'all', label: 'All' },
          { id: 'continuing', label: 'Continuing' },
          { id: 'ended', label: 'Ended' },
          { id: 'missing', label: 'Has missing' },
          { id: 'complete', label: 'Complete' },
          { id: 'monitored', label: 'Monitored' },
          { id: 'unmonitored', label: 'Unmonitored' },
        ]
      : [
          { id: 'all', label: 'All' },
          { id: 'downloaded', label: 'Downloaded' },
          { id: 'missing', label: 'Missing file' },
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

  <div class="library-toolbar">
    {#if activeTab === 'collections'}
      <h2 class="cui-heading">Grouped movie collections</h2>
    {:else}
      <div class="view-cluster" role="group" aria-label="Library view and filters">
        <select
          class="cui-field toolbar-filter-select"
          class:is-filtered={filterProfile !== 'all'}
          aria-label="Filter by quality profile"
          bind:value={filterProfile}
        >
          <option value="all">All profiles</option>
          {#each profileOptions as prof (prof)}
            <option value={prof}>{prof}</option>
          {/each}
        </select>

        <div class="view-switch" role="radiogroup" aria-label="Library layout">
          <button
            type="button"
            role="radio"
            class="cui-icon-button view-btn"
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
            <LayoutGrid size={18} aria-hidden="true" />
          </button>
          <button
            type="button"
            role="radio"
            class="cui-icon-button view-btn"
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
            <List size={18} aria-hidden="true" />
          </button>
        </div>
        <select
          class="cui-field toolbar-filter-select sort-select"
          class:is-filtered={filterStatus !== 'all'}
          aria-label="Filter library items by status"
          bind:value={filterStatus}
        >
          {#each statusOptions as opt (opt.id)}
            <option value={opt.id}>{opt.label}</option>
          {/each}
        </select>
      </div>
    {/if}
    <div
      class="ops-cluster"
      class:collections={activeTab === 'collections'}
      role="group"
      aria-label="Library operations"
    >
      {#if activeTab !== 'collections'}
        {#if onOpenDiskModal}
          <button
            type="button"
            class="cui-button lib-tb-btn"
            data-variant="ghost"
            onclick={() => onOpenDiskModal('manual')}
          >
            <FolderUp size={18} aria-hidden="true" />
            <span class="full-label">Manual Import</span><span
              class="short-label"
              aria-hidden="true">Import</span
            >
          </button>
          <button
            type="button"
            class="cui-button lib-tb-btn"
            data-variant="ghost"
            onclick={() => onOpenDiskModal('scan')}
          >
            <RefreshCw size={18} aria-hidden="true" />
            <span class="full-label">Refresh &amp; Scan</span><span
              class="short-label"
              aria-hidden="true">Scan</span
            >
          </button>
          <button
            type="button"
            class="cui-button lib-tb-btn"
            data-variant="ghost"
            onclick={() => onOpenDiskModal('missing')}
          >
            <Search size={18} aria-hidden="true" />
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
            class="cui-button lib-tb-btn"
            data-variant="ghost"
            class:is-active={selectMode}
            aria-pressed={selectMode}
            onclick={onToggleSelectMode}
          >
            <ListChecks size={18} aria-hidden="true" />
            <span class="full-label">{selectMode ? 'Exit Mass Edit' : 'Mass Edit'}</span><span
              class="short-label"
              aria-hidden="true">{selectMode ? 'Exit' : 'Edit'}</span
            >
            {#if selectMode && selectedCount > 0}
              <span class="lib-tb-count">{selectedCount}</span>
            {/if}
          </button>
        {/if}
      {/if}
      {#if onOpenQuickAdd}
        <button
          type="button"
          class="lib-tb-btn cui-button is-primary"
          data-variant="primary"
          onclick={onOpenQuickAdd}
        >
          <Plus size={18} aria-hidden="true" />
          <span>Add</span>
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  .library-control-shell {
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
    container: library-toolbar / inline-size;
    flex-wrap: wrap;
    justify-content: space-between;
    padding: var(--cui-space-sm) var(--cui-screen-margin);
    border-bottom: 1px solid var(--cui-control-border);
  }
  h2 {
    font: 700 var(--cui-text-xl) var(--cui-font-heading);
    margin: 0;
  }
  .view-switch {
    gap: 2px;
    padding: 3px;
    min-height: var(--cui-control-height);
    border: 1px solid var(--cui-control-border);
    border-radius: var(--cui-control-radius);
    background: var(--cui-control-inset);
  }
  .view-btn {
    min-width: calc(var(--cui-control-height) - 8px);
    min-height: calc(var(--cui-control-height) - 8px);
    width: calc(var(--cui-control-height) - 8px);
    height: calc(var(--cui-control-height) - 8px);
    border-radius: var(--cui-control-radius-inner);
  }
  .lib-tb-btn:not(.is-primary),
  .toolbar-filter-select {
    border: 1px solid var(--cui-control-border);
    background: var(--cui-control-bg);
  }
  .toolbar-filter-select {
    border-color: var(--cui-input-border);
    min-height: var(--cui-control-height);
    width: auto;
    max-width: 11rem;
    min-width: 0;
    text-overflow: ellipsis;
  }
  .toolbar-filter-select option {
    color: var(--cui-text-primary);
    background: var(--cui-surface-2);
  }
  .view-btn.active,
  .lib-tb-btn.is-active,
  .toolbar-filter-select.is-filtered {
    border-color: var(--cui-control-selected-border);
    background: var(--cui-control-selected);
    color: var(--cui-primary);
    box-shadow: var(--cui-control-shadow);
  }
  @media (hover: hover) {
    .lib-tb-btn:not(.is-primary, .is-active):hover:not(:disabled),
    .toolbar-filter-select:not(.is-filtered):hover:not(:disabled) {
      background: var(--cui-control-hover);
    }
  }
  .ops-cluster {
    margin-inline-start: auto;
    flex-wrap: wrap;
  }
  .lib-tb-btn:not(.is-primary) {
    padding-inline: var(--cui-space-xs);
  }
  .lib-tb-count {
    font: 600 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
  }
  .lib-tb-count.is-warn {
    color: var(--cui-warning);
  }
  .short-label {
    display: none;
  }
  @container library-toolbar (width < 1090px) {
    .full-label {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      white-space: nowrap;
      clip-path: inset(50%);
    }
    .short-label {
      display: block;
    }
  }
  @container library-toolbar (width < 900px) {
    .view-cluster {
      width: 100%;
    }
    .toolbar-filter-select {
      flex: 1 1 0;
      max-width: none;
    }
    .ops-cluster:not(.collections) {
      width: 100%;
      display: grid;
      grid-template-columns: repeat(5, minmax(0, 1fr));
    }
  }
  @container library-toolbar (width < 580px) {
    .view-btn,
    .toolbar-filter-select,
    .lib-tb-btn {
      min-height: var(--cui-touch-min);
    }
    .view-btn {
      width: var(--cui-touch-min);
    }
    .ops-cluster {
      gap: var(--cui-space-xxs);
    }
    .ops-cluster .lib-tb-btn {
      flex-wrap: wrap;
      padding: var(--cui-space-xxs) 0;
      gap: var(--cui-space-xxs);
      font-size: var(--cui-text-xs);
      white-space: normal;
      overflow-wrap: anywhere;
    }
    .ops-cluster.collections .is-primary {
      padding-inline: var(--cui-space-md);
    }
    .short-label,
    .ops-cluster:not(.collections) .is-primary span {
      flex-basis: 100%;
      order: 1;
    }
  }
</style>
