<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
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
          { id: 'all', label: 'Status: All' },
          { id: 'continuing', label: 'Status: Continuing' },
          { id: 'ended', label: 'Status: Ended' },
          { id: 'missing', label: 'Status: Missing' },
          { id: 'complete', label: 'Status: Complete' },
          { id: 'monitored', label: 'Status: Monitored' },
          { id: 'unmonitored', label: 'Status: Unmonitored' },
        ]
      : [
          { id: 'all', label: 'Status: All' },
          { id: 'downloaded', label: 'Status: On Disk' },
          { id: 'missing', label: 'Status: Missing' },
          { id: 'monitored', label: 'Status: Monitored' },
          { id: 'unmonitored', label: 'Status: Unmonitored' },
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
    <div class="collection-mode-bar glass-panel">
      <div class="collection-mode-copy">
        <h3>Grouped Movie Collections</h3>
        <p>Assembled automatically from TMDB collection metadata across your movie catalog.</p>
      </div>
      <div class="collection-bar-right">
        <Badge variant="purple" size="sm">
          {collections.length} Collections · {collectionMovieCount} Movies
        </Badge>
        {#if onOpenQuickAdd}
          <Button variant="primary" size="sm" icon="add" onclick={onOpenQuickAdd}>+ Add</Button>
        {/if}
      </div>
    </div>
  {:else}
    <!-- Sonarr/Radarr + HolyArrs Dual-Cluster Single-Row Index Toolbar -->
    <div class="library-toolbar">
      <!-- Left: Operations Cluster -->
      <div class="ops-cluster" role="group" aria-label="Library operations">
        {#if onOpenQuickAdd}
          <button type="button" class="lib-tb-btn is-primary" onclick={onOpenQuickAdd}>
            <span class="material-icons" aria-hidden="true">add</span>
            <span>+ Add</span>
          </button>
        {/if}

        {#if onOpenDiskModal}
          <button
            type="button"
            class="lib-tb-btn"
            onclick={() => onOpenDiskModal('manual')}
          >
            <span class="material-icons" aria-hidden="true">drive_folder_upload</span>
            <span>Manual Import</span>
          </button>
          <button
            type="button"
            class="lib-tb-btn"
            onclick={() => onOpenDiskModal('scan')}
          >
            <span class="material-icons" aria-hidden="true">sync</span>
            <span>Refresh &amp; Scan</span>
          </button>
          <button
            type="button"
            class="lib-tb-btn"
            onclick={() => onOpenDiskModal('missing')}
          >
            <span class="material-icons" aria-hidden="true">search</span>
            <span>Search Missing</span>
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
            <span class="material-icons" aria-hidden="true">
              {selectMode ? 'checklist_rtl' : 'checklist'}
            </span>
            <span>{selectMode && selectedCount === 0 ? 'Exit Mass Edit' : 'Mass Edit'}</span>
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
            <span class="material-icons" aria-hidden="true">grid_view</span>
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
            <span class="material-icons" aria-hidden="true">view_list</span>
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
    padding: var(--cui-space-sm) var(--cui-space-md) 0;
    flex-shrink: 0;
  }
  .library-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.45rem 0.75rem;
    padding: 0.2rem 0;
  }
  .ops-cluster {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px;
    padding: 2px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 45%, var(--cui-surface-2));
  }
  .lib-tb-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.32rem;
    min-height: 32px;
    padding: 0 0.6rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: 0.75rem;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .lib-tb-btn .material-icons {
    font-size: 16px;
    color: var(--cui-text-secondary);
    flex-shrink: 0;
  }
  @media (hover: hover) {
    .lib-tb-btn:hover {
      background: var(--cui-surface-hover);
      border-color: var(--cui-glass-border);
      color: var(--cui-primary);
    }
    .lib-tb-btn:hover .material-icons {
      color: var(--cui-primary);
    }
  }
  .lib-tb-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .lib-tb-btn.is-primary {
    background: var(--cui-primary);
    border-color: var(--cui-primary);
    color: var(--cui-surface-0);
    font-weight: 700;
  }
  .lib-tb-btn.is-primary .material-icons {
    color: var(--cui-surface-0);
  }
  @media (hover: hover) {
    .lib-tb-btn.is-primary:hover {
      background: color-mix(in srgb, var(--cui-primary) 86%, var(--cui-text-primary));
      border-color: var(--cui-primary);
      color: var(--cui-surface-0);
    }
    .lib-tb-btn.is-primary:hover .material-icons {
      color: var(--cui-surface-0);
    }
  }
  .lib-tb-btn.is-active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    color: var(--cui-primary);
  }
  .lib-tb-btn.is-active .material-icons {
    color: var(--cui-primary);
  }
  .lib-tb-count {
    padding: 0 6px;
    min-height: 17px;
    display: inline-flex;
    align-items: center;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .lib-tb-count.is-warn {
    border-color: color-mix(in srgb, var(--cui-gold) 45%, transparent);
    background: color-mix(in srgb, var(--cui-gold) 16%, var(--cui-surface-1));
    color: var(--cui-gold);
  }
  .view-cluster {
    margin-inline-start: auto;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
    min-width: 0;
    max-width: 100%;
  }
  .toolbar-filter-select {
    min-height: 36px;
    max-width: 175px;
    padding: 0 0.65rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .toolbar-filter-select.is-filtered {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-input-bg));
  }
  .toolbar-filter-select:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .view-switch {
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }
  .view-btn {
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--cui-radius-sm, 6px);
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
  }
  .view-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .view-btn.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
  }
  .view-btn:hover:not(.active) {
    color: var(--cui-text-primary);
  }
  .view-btn .material-icons {
    font-size: 18px;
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
  .collection-bar-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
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
  @media (max-width: 1020px) {
    .view-cluster {
      margin-inline-start: 0;
      width: 100%;
    }
  }
  @media (max-width: 768px) {
    .library-control-shell {
      position: relative;
      background: var(--cui-glass-heavy);
      padding: 0.5rem 0.75rem 0.6rem;
      border-bottom: 1px solid var(--cui-glass-border);
      gap: var(--cui-space-xs);
    }
    .library-toolbar {
      gap: 6px;
      padding: 0;
    }
    .ops-cluster {
      width: 100%;
      flex-wrap: nowrap;
      overflow-x: auto;
      scrollbar-width: none;
    }
    .ops-cluster > :global(*) {
      flex-shrink: 0;
    }
    @supports not (scrollbar-width: none) {
      .ops-cluster::-webkit-scrollbar {
        display: none;
      }
    }
    .lib-tb-btn {
      min-height: 36px;
    }
    .toolbar-filter-select {
      flex: 1 1 120px;
      max-width: none;
    }
    .collection-mode-bar {
      flex-direction: column;
      align-items: flex-start;
      padding: var(--cui-space-sm) var(--cui-space-md);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .lib-tb-btn,
    .toolbar-filter-select {
      transition: none;
    }
  }
</style>
