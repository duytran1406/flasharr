<script lang="ts">
  import { onMount } from 'svelte';
  import { ErrorState } from '@media-set/core-ui';
  import { MediaCard } from '$lib/components/media-card';
  import LibraryControlShell from '$lib/components/library/LibraryControlShell.svelte';
  import LibraryStatsStrip from '$lib/components/library/LibraryStatsStrip.svelte';
  import LibraryCollectionsGrid, {
    groupCollections,
    type LibraryCollection,
  } from '$lib/components/library/LibraryCollectionsGrid.svelte';
  import {
    library,
    fromLibraryItem,
    type LibraryQuery,
  } from '$lib/stores/library.svelte';

  type LibraryTab = 'tv' | 'movies' | 'collections';

  let activeTab = $state<LibraryTab>('tv');

  // Filter state (server-side via ListQuery)
  let searchQuery = $state('');
  let sortBy = $state('title');
  let sortDir = $state<'asc' | 'desc'>('asc');
  let filterStatus = $state('all');
  let selectedGenres = $state<string[]>([]);
  let fromYear = $state('');
  let toYear = $state('');
  let minRating = $state(0);
  let maxRating = $state(10);

  // Infinite scroll
  let visibleCount = $state(60);
  const PAGE_SIZE = 60;
  let sentinel = $state<HTMLDivElement | undefined>(undefined);

  // Disconnected per active tab: the backend answers 503 when that manager
  // is not configured.
  const isDisconnected = $derived(
    activeTab === 'tv'
      ? library.seriesDisconnected
      : library.moviesDisconnected,
  );

  // Collections derived from loaded movies
  const collections = $derived<LibraryCollection[]>(
    groupCollections(library.movies),
  );

  const collectionMovieCount = $derived(
    collections.reduce((sum, c) => sum + c.movies.length, 0),
  );

  // A single key string that changes when any filter changes — used as the
  // $effect trigger so the effect body does not need bare-expression tracking.
  const filterKey = $derived(
    [
      activeTab,
      searchQuery,
      sortBy,
      sortDir,
      filterStatus,
      selectedGenres.join(','),
      fromYear,
      toYear,
      minRating,
      maxRating,
    ].join('|'),
  );

  // Current visible items (client-side paging over server-filtered list)
  const currentItems = $derived(
    activeTab === 'movies' ? library.movies : library.series,
  );
  const visibleItems = $derived(
    activeTab === 'collections' ? [] : currentItems.slice(0, visibleCount),
  );
  const hasMoreItems = $derived(
    activeTab === 'collections'
      ? false
      : visibleCount < currentItems.length,
  );

  onMount(async () => {
    library.start();
    // Load both kinds once: the stats strip and collections grid need movies
    // even on the tv tab, and availability drives the default tab.
    await Promise.all([library.loadSeries(buildQuery()), library.loadMovies()]);
    // Radarr configured but not Sonarr: default to movies (main parity).
    if (library.seriesDisconnected && !library.moviesDisconnected) {
      activeTab = 'movies';
    }
  });

  /** Build the current filter state into a LibraryQuery. */
  function buildQuery(): LibraryQuery {
    const query: LibraryQuery = {};
    if (searchQuery) query.text = searchQuery;
    if (filterStatus !== 'all') query.status = filterStatus;
    if (fromYear) query.year_from = parseInt(fromYear, 10);
    if (toYear) query.year_to = parseInt(toYear, 10);
    if (minRating > 0) query.rating_min = minRating;
    if (maxRating < 10) query.rating_max = maxRating;
    if (selectedGenres.length > 0) query.genres = selectedGenres;
    if (sortBy !== 'title') query.sort = sortBy;
    if (sortDir !== 'asc') query.dir = sortDir;
    return query;
  }

  async function loadCurrentTab(): Promise<void> {
    const query = buildQuery();
    if (activeTab === 'movies' || activeTab === 'collections') {
      await library.loadMovies(query);
    }
    if (activeTab === 'tv') {
      await library.loadSeries(query);
    }
  }

  // Reload when the filter key changes; reset the visible window too.
  // The first run is skipped: onMount does the initial load.
  let initialLoad = true;
  $effect(() => {
    if (!filterKey) return;
    if (initialLoad) {
      initialLoad = false;
      return;
    }
    visibleCount = PAGE_SIZE;
    void loadCurrentTab();
  });

  // Infinite scroll: grow visible window when sentinel enters viewport
  $effect(() => {
    const target = sentinel;
    if (!target || activeTab === 'collections') return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0].isIntersecting && visibleCount < currentItems.length) {
          visibleCount += PAGE_SIZE;
        }
      },
      { rootMargin: '200px' },
    );
    observer.observe(target);
    return () => observer.disconnect();
  });

  function handleTabChange(tab: LibraryTab) {
    activeTab = tab;
  }

  function handleClearAll() {
    searchQuery = '';
    sortBy = 'title';
    sortDir = 'asc';
    filterStatus = 'all';
    selectedGenres = [];
    fromYear = '';
    toYear = '';
    minRating = 0;
    maxRating = 10;
  }
</script>

<svelte:head>
  <title>Library - Flasharr</title>
</svelte:head>

<div class="library-page">
  <LibraryControlShell
    {activeTab}
    bind:sortBy
    bind:sortDir
    bind:searchQuery
    bind:filterStatus
    bind:selectedGenres
    bind:fromYear
    bind:toYear
    bind:minRating
    bind:maxRating
    onTabChange={handleTabChange}
    onClearAll={handleClearAll}
  />

  {#if !library.loading && library.loaded}
    <LibraryStatsStrip
      {activeTab}
      series={library.series}
      movies={library.movies}
      collectionsCount={collections.length}
      {collectionMovieCount}
    />
  {/if}

  {#if library.loading && !library.loaded}
    <div class="loading-state">
      <div class="pulse-ring"></div>
      <span>SYNCING LIBRARY DATA...</span>
    </div>
  {:else if isDisconnected}
    <div class="loading-state">
      <span class="material-icons disconnect-icon">link_off</span>
      <span>SONARR/RADARR NOT CONNECTED</span>
    </div>
  {:else if library.error && currentItems.length === 0}
    <ErrorState
      title="Library data unavailable"
      message={library.error}
      showRetry
      onRetry={loadCurrentTab}
    />
  {:else}
    <div class="content-wrapper">
      {#if activeTab === 'collections'}
        <LibraryCollectionsGrid collections={collections} />
      {:else}
        <div class="media-grid">
          {#each visibleItems as item (item.library_id)}
            <MediaCard
              item={fromLibraryItem(item)}
              viewMode="grid"
              showStatusBar={activeTab !== 'tv'}
            />
          {:else}
            <div class="empty-state">
              <span class="material-icons">search_off</span>
              <p>No items found</p>
            </div>
          {/each}
        </div>
      {/if}

      {#if hasMoreItems}
        <div class="scroll-sentinel" bind:this={sentinel}>
          <div class="pulse-ring"></div>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .library-page {
    display: flex;
    flex-direction: column;
    min-height: 100%;
    overflow-y: auto;
    overflow-x: clip;
    width: 100%;
    max-width: 100%;
  }

  .library-page * {
    min-width: 0;
  }

  .scroll-sentinel {
    display: flex;
    justify-content: center;
    padding: var(--cui-space-lg);
  }

  .content-wrapper {
    padding: var(--cui-space-sm) var(--cui-space-md) var(--cui-space-lg);
  }

  .media-grid {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: var(--cui-space-md);
  }

  .loading-state,
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-sm);
    min-height: 40vh;
    color: var(--cui-text-tertiary, #6b7280);
    text-align: center;
  }

  .loading-state span {
    font-size: var(--cui-text-xs, 0.65rem);
    font-weight: 800;
    letter-spacing: 0.15em;
    opacity: 0.5;
  }

  .disconnect-icon {
    font-size: 48px;
    opacity: 0.15;
  }

  .pulse-ring {
    width: 24px;
    height: 24px;
    border-radius: var(--cui-radius-full, 999px);
    border: 2px solid
      color-mix(in srgb, var(--cui-secondary, #34d399) 18%, transparent);
    border-top-color: var(--cui-secondary, #34d399);
    animation: spin var(--cui-duration-slow, 1s) linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (max-width: 1024px) {
    .media-grid {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }

  @media (max-width: 768px) {
    .library-page {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height, 56px) +
        var(--cui-mobile-safe-area-bottom, 0px)
      );
    }

    .media-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }

    .content-wrapper {
      padding: var(--cui-space-sm);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse-ring {
      animation: none;
    }
  }
</style>
