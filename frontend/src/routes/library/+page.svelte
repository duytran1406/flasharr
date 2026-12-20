<script lang="ts">
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Button, ErrorState } from '@media-set/core-ui';
  import MediaCard from '$lib/components/MediaCard.svelte';
  import AddDialog from '$lib/components/library/AddDialog.svelte';
  import BulkActionBar from '$lib/components/library/BulkActionBar.svelte';
  import DeleteDialog from '$lib/components/library/DeleteDialog.svelte';
  import EditDialog from '$lib/components/library/EditDialog.svelte';
  import ImportDialog, {
    type LibraryDiskModalMode,
  } from '$lib/components/library/ImportDialog.svelte';
  import LibraryCollectionsGrid, {
    type LibraryCollection,
  } from '$lib/components/library/LibraryCollectionsGrid.svelte';
  import LibraryControlShell from '$lib/components/library/LibraryControlShell.svelte';
  import LibraryListRow from '$lib/components/library/LibraryListRow.svelte';
  import LibraryStatsStrip from '$lib/components/library/LibraryStatsStrip.svelte';
  import QuickAddModal, {
    type QuickAddSelection,
  } from '$lib/components/library/QuickAddModal.svelte';
  import {
    fetchLibraryItems,
    pruneSelection,
    rowFromItem,
    selectRange,
    toCardMovie,
    toCardSeries,
    toggleId,
    type LibraryKind,
    type LibraryRow,
  } from '$lib/components/library/libraryCrud';
  import type { DiscoverMediaType, UnifiedGenre } from '$lib/components/DiscoverFilterBar.svelte';
  import { get } from '$lib/api/client';
  import type { DiscoveryDetailDto } from '$lib/api/generated/DiscoveryDetailDto';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import type { RadarrMovie, SonarrSeries } from '$lib/stores/arr';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { radarrConfigured, sonarrConfigured } from '$lib/stores/system';
  import { realExternalId } from '$lib/components/media/libraryCrud';

  type LibraryTab = 'tv' | 'movies' | 'collections';

  let activeTab = $state<LibraryTab>('tv');
  let viewMode = $state<'grid' | 'list'>('grid');

  // Filter bar state (shared DiscoverFilterBar contract)
  let searchQuery = $state('');
  let sortBy = $state('title');
  let filterStatus = $state('all');
  let filterProfile = $state('all');
  let selectedGenres = $state<UnifiedGenre[]>([]);
  let selectedProviders = $state<number[]>([]);
  let originCountry = $state('');
  let fromYear = $state('');
  let toYear = $state('');
  let minRating = $state(0);
  let maxRating = $state(10);
  let resolvedGenreIds = $state<number[]>([]);
  let hasFilter = $state(false);

  interface DistributionMeta {
    providers: number[];
    countries: string[];
  }
  let distributionByKey = $state<Record<string, DistributionMeta>>({});
  const distributionInFlight: Record<string, true> = {};
  let distributionLoading = $state(false);

  // Infinite scroll
  let visibleCount = $state(60);
  const PAGE_SIZE = 60;
  let sentinel = $state<HTMLDivElement | undefined>(undefined);

  // Raw library DTOs
  let rawSeries = $state<LibraryItemDto[]>([]);
  let rawMovies = $state<LibraryItemDto[]>([]);
  let loading = $state(true);
  let seriesError = $state<string | null>(null);
  let moviesError = $state<string | null>(null);

  // Bulk selection & library-scope modals
  let selectMode = $state(false);
  let selectedIds = $state<Set<number>>(new Set());
  let selectionAnchor = $state<number | null>(null);
  let quickAddOpen = $state(false);
  let addTarget = $state<QuickAddSelection | null>(null);
  let diskModalOpen = $state(false);
  let diskModalMode = $state<LibraryDiskModalMode>('scan');
  let editingRow = $state<LibraryRow | null>(null);
  let deletingRow = $state<LibraryRow | null>(null);

  const series = $derived<SonarrSeries[]>(rawSeries.map(toCardSeries));
  const movies = $derived<RadarrMovie[]>(rawMovies.map(toCardMovie));

  const seriesRows = $derived(
    new Map<number, LibraryRow>(
      rawSeries.map((dto) => [Number(dto.library_id), rowFromItem(dto, 'series')]),
    ),
  );
  const movieRows = $derived(
    new Map<number, LibraryRow>(
      rawMovies.map((dto) => [Number(dto.library_id), rowFromItem(dto, 'movies')]),
    ),
  );
  const rawSeriesById = $derived(
    new Map<number, LibraryItemDto>(rawSeries.map((dto) => [Number(dto.library_id), dto])),
  );
  const rawMovieById = $derived(
    new Map<number, LibraryItemDto>(rawMovies.map((dto) => [Number(dto.library_id), dto])),
  );

  const existingMovieTmdbIds = $derived(
    new Set(rawMovies.map((m) => m.tmdb_id).filter((id): id is number => Boolean(id && id > 0))),
  );
  const existingSeriesTmdbIds = $derived(
    new Set(rawSeries.map((s) => s.tmdb_id).filter((id): id is number => Boolean(id && id > 0))),
  );

  const activeProfileOptions = $derived.by(() => {
    const source = activeTab === 'tv' ? rawSeries : rawMovies;
    const names = new Set<string>();
    for (const item of source) {
      if (item.quality_profile?.trim()) {
        names.add(item.quality_profile.trim());
      }
    }
    return [...names].sort((a, b) => a.localeCompare(b));
  });

  const hasSonarr = $derived($sonarrConfigured);
  const hasRadarr = $derived($radarrConfigured);
  const hasLibrary = $derived(hasSonarr || hasRadarr || series.length > 0 || movies.length > 0);
  const filterMediaType = $derived<'movie' | 'tv'>(activeTab === 'tv' ? 'tv' : 'movie');
  const activeKind = $derived<LibraryKind>(activeTab === 'tv' ? 'series' : 'movies');

  onMount(async () => {
    if (hasRadarr && !hasSonarr) activeTab = 'movies';

    pageHeader.set({
      kind: 'title',
      icon: 'video_library',
      title: 'Media Library',
      accent: 'var(--cui-accent)',
    });

    await loadLibrary(false);
  });

  async function loadLibrary(silent = false) {
    if (!silent) loading = true;
    seriesError = null;
    moviesError = null;

    const [seriesResult, moviesResult] = await Promise.allSettled([
      hasSonarr ? fetchLibraryItems('series') : Promise.resolve(rawSeries),
      hasRadarr ? fetchLibraryItems('movies') : Promise.resolve(rawMovies),
    ]);

    if (seriesResult.status === 'fulfilled') {
      rawSeries = seriesResult.value;
    } else if (!silent) {
      seriesError =
        seriesResult.reason instanceof Error
          ? seriesResult.reason.message
          : 'Could not load TV series from the library.';
    }

    if (moviesResult.status === 'fulfilled') {
      rawMovies = moviesResult.value;
    } else if (!silent) {
      moviesError =
        moviesResult.reason instanceof Error
          ? moviesResult.reason.message
          : 'Could not load movies from the library.';
    }

    const validIds =
      activeTab === 'tv'
        ? rawSeries.map((s) => Number(s.library_id))
        : rawMovies.map((m) => Number(m.library_id));
    selectedIds = pruneSelection(selectedIds, validIds);

    loading = false;
    if (selectedProviders.length > 0 || originCountry !== '') {
      void warmDistributionMeta();
    }
  }

  function refreshLibrary() {
    void loadLibrary(true);
  }

  function openDiskModal(mode: LibraryDiskModalMode) {
    diskModalMode = mode;
    diskModalOpen = true;
  }

  function seriesMetaKey(s: SonarrSeries): string | null {
    const tmdb = realExternalId(s.tmdbId);
    return tmdb ? `series:${tmdb}` : null;
  }

  function movieMetaKey(m: RadarrMovie): string | null {
    const tmdb = realExternalId(m.tmdbId);
    return tmdb ? `movie:${tmdb}` : null;
  }

  async function warmDistributionMeta() {
    const tasks: Array<{ key: string; url: string }> = [];
    for (const m of movies) {
      const tmdb = realExternalId(m.tmdbId);
      const key = movieMetaKey(m);
      if (tmdb && key && !(key in distributionByKey) && !(key in distributionInFlight)) {
        tasks.push({ key, url: `/api/discovery/movie/${tmdb}` });
      }
    }
    for (const s of series) {
      const tmdb = realExternalId(s.tmdbId);
      const key = seriesMetaKey(s);
      if (tmdb && key && !(key in distributionByKey) && !(key in distributionInFlight)) {
        tasks.push({ key, url: `/api/discovery/series/${tmdb}` });
      }
    }
    if (tasks.length === 0) return;

    for (const t of tasks) distributionInFlight[t.key] = true;
    distributionLoading = true;
    const CONCURRENCY = 5;
    let cursor = 0;

    async function worker() {
      while (cursor < tasks.length) {
        const idx = cursor++;
        const task = tasks[idx];
        try {
          const detail = await get<DiscoveryDetailDto>(task.url);
          distributionByKey[task.key] = {
            providers: detail.watch_provider_ids ?? [],
            countries: (detail.origin_countries ?? []).map((c) => c.toUpperCase()),
          };
        } catch {
          distributionByKey[task.key] = { providers: [], countries: [] };
        } finally {
          delete distributionInFlight[task.key];
        }
      }
    }

    await Promise.all(Array.from({ length: Math.min(CONCURRENCY, tasks.length) }, () => worker()));
    distributionLoading = Object.keys(distributionInFlight).length > 0;
  }

  function matchesGenres(itemGenres: string[] | undefined): boolean {
    if (selectedGenres.length === 0) return true;
    const normalized = (itemGenres ?? []).map((g) => g.trim().toLowerCase());
    if (normalized.length === 0) return false;
    return selectedGenres.some((sel) => {
      const target = sel.name.toLowerCase();
      if (normalized.includes(target)) return true;
      if (target === 'sci-fi') {
        return normalized.some((g) => g.includes('science fiction') || g.includes('sci-fi'));
      }
      if (
        target === 'action' ||
        target === 'adventure' ||
        target === 'fantasy' ||
        target === 'war'
      ) {
        return normalized.some((g) => g.includes(target));
      }
      return false;
    });
  }

  function inRatingRange(rating: number | undefined): boolean {
    if (minRating <= 0 && maxRating >= 10) return true;
    const r = rating ?? 0;
    return r >= minRating && r <= maxRating;
  }

  function matchesDistribution(key: string | null): boolean {
    if (selectedProviders.length === 0 && originCountry === '') return true;
    if (!key) return false;
    const meta = distributionByKey[key];
    if (!meta) return false;
    if (
      selectedProviders.length > 0 &&
      !selectedProviders.some((pid) => meta.providers.includes(pid))
    ) {
      return false;
    }
    if (originCountry !== '' && !meta.countries.includes(originCountry.toUpperCase())) {
      return false;
    }
    return true;
  }

  $effect(() => {
    const target = sentinel;
    if (!target || activeTab === 'collections') return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries[0].isIntersecting && visibleCount < currentItems.length) {
          visibleCount = visibleCount + PAGE_SIZE;
        }
      },
      { rootMargin: '200px' },
    );
    observer.observe(target);
    return () => observer.disconnect();
  });

  function episodeCount(s: SonarrSeries): number {
    return s.statistics?.episodeCount || 0;
  }

  function episodeFileCount(s: SonarrSeries): number {
    return s.statistics?.episodeFileCount || 0;
  }

  function seriesSize(s: SonarrSeries): number {
    return s.statistics?.sizeOnDisk || 0;
  }

  function inYearRange(year: number | undefined): boolean {
    const y = year || 0;
    if (fromYear && y < parseInt(fromYear)) return false;
    if (toYear && y > parseInt(toYear)) return false;
    return true;
  }

  const filteredSeries = $derived.by(() => {
    let list = series;
    if (searchQuery) {
      const q = searchQuery.toLowerCase();
      list = list.filter((s) => s.title.toLowerCase().includes(q));
    }
    if (filterProfile !== 'all') {
      list = list.filter(
        (s) => (rawSeriesById.get(s.id)?.quality_profile ?? '').trim() === filterProfile,
      );
    }
    if (filterStatus === 'continuing') list = list.filter((s) => s.status === 'continuing');
    if (filterStatus === 'ended') list = list.filter((s) => s.status === 'ended');
    if (filterStatus === 'missing') {
      list = list.filter((s) => episodeCount(s) > episodeFileCount(s));
    }
    if (filterStatus === 'complete') {
      list = list.filter((s) => episodeCount(s) === episodeFileCount(s) && episodeCount(s) > 0);
    }
    if (filterStatus === 'monitored') list = list.filter((s) => s.monitored === true);
    if (filterStatus === 'unmonitored') list = list.filter((s) => s.monitored !== true);
    if (fromYear || toYear) list = list.filter((s) => inYearRange(s.year));
    if (selectedGenres.length > 0) list = list.filter((s) => matchesGenres(s.genres));
    if (minRating > 0 || maxRating < 10) list = list.filter((s) => inRatingRange(s.rating));
    if (selectedProviders.length > 0 || originCountry !== '') {
      list = list.filter((s) => matchesDistribution(seriesMetaKey(s)));
    }

    if (sortBy === 'title') list = list.toSorted((a, b) => a.title.localeCompare(b.title));
    if (sortBy === 'missing') {
      list = list.toSorted(
        (a, b) => episodeCount(b) - episodeFileCount(b) - (episodeCount(a) - episodeFileCount(a)),
      );
    }
    if (sortBy === 'size') list = list.toSorted((a, b) => seriesSize(b) - seriesSize(a));
    if (sortBy === 'year') list = list.toSorted((a, b) => (b.year || 0) - (a.year || 0));
    return list;
  });

  const filteredMovies = $derived.by(() => {
    let list = movies;
    if (searchQuery) {
      const q = searchQuery.toLowerCase();
      list = list.filter((m) => m.title.toLowerCase().includes(q));
    }
    if (filterProfile !== 'all') {
      list = list.filter(
        (m) => (rawMovieById.get(m.id)?.quality_profile ?? '').trim() === filterProfile,
      );
    }
    if (filterStatus === 'downloaded') list = list.filter((m) => m.hasFile === true);
    if (filterStatus === 'missing') list = list.filter((m) => m.hasFile !== true);
    if (filterStatus === 'monitored') list = list.filter((m) => m.monitored === true);
    if (filterStatus === 'unmonitored') list = list.filter((m) => m.monitored !== true);
    if (fromYear || toYear) list = list.filter((m) => inYearRange(m.year));
    if (selectedGenres.length > 0) list = list.filter((m) => matchesGenres(m.genres));
    if (minRating > 0 || maxRating < 10) list = list.filter((m) => inRatingRange(m.rating));
    if (selectedProviders.length > 0 || originCountry !== '') {
      list = list.filter((m) => matchesDistribution(movieMetaKey(m)));
    }

    if (sortBy === 'title') list = list.toSorted((a, b) => a.title.localeCompare(b.title));
    if (sortBy === 'missing') {
      list = list.toSorted((a, b) => Number(a.hasFile === true) - Number(b.hasFile === true));
    }
    if (sortBy === 'size') {
      list = list.toSorted((a, b) => (b.sizeOnDisk || 0) - (a.sizeOnDisk || 0));
    }
    if (sortBy === 'year') list = list.toSorted((a, b) => (b.year || 0) - (a.year || 0));
    return list;
  });

  const collections = $derived.by(() => {
    const byId: Record<number, LibraryCollection | undefined> = {};
    for (const movie of movies) {
      const colId = movie.collection?.tmdbId;
      if (!colId) continue;
      const existing = byId[colId];
      if (existing) {
        existing.movies.push(movie);
      } else {
        byId[colId] = {
          tmdbId: colId,
          title: movie.collection?.title || movie.title || `Collection ${colId}`,
          movies: [movie],
        };
      }
    }
    return Object.values(byId)
      .filter((entry): entry is LibraryCollection => entry !== undefined)
      .sort((a, b) => (a.title || '').localeCompare(b.title || ''));
  });

  const seriesStats = $derived.by(() => {
    const totalEps = series.reduce((sum, s) => sum + episodeCount(s), 0);
    const fileEps = series.reduce((sum, s) => sum + episodeFileCount(s), 0);
    const totalSize = series.reduce((sum, s) => sum + seriesSize(s), 0);
    const monitored = series.filter((s) => s.monitored === true).length;
    return {
      count: series.length,
      monitored,
      totalEps,
      fileEps,
      missing: totalEps - fileEps,
      totalSize,
    };
  });

  const movieStats = $derived.by(() => {
    const withFile = movies.filter((m) => m.hasFile === true).length;
    const totalSize = movies.reduce((sum, m) => sum + (m.sizeOnDisk || 0), 0);
    const monitored = movies.filter((m) => m.monitored === true).length;
    return {
      count: movies.length,
      monitored,
      withFile,
      missing: movies.length - withFile,
      totalSize,
    };
  });

  const activeMissingCount = $derived(
    activeTab === 'tv' ? seriesStats.missing : activeTab === 'movies' ? movieStats.missing : 0,
  );

  const currentItems = $derived<(SonarrSeries | RadarrMovie)[]>(
    activeTab === 'movies' ? filteredMovies : filteredSeries,
  );
  const currentOrderIds = $derived(currentItems.map((item) => item.id));
  const visibleItems = $derived(
    activeTab === 'collections' ? [] : currentItems.slice(0, visibleCount),
  );
  const hasMoreItems = $derived(
    activeTab === 'collections' ? false : visibleCount < currentItems.length,
  );
  const selectedIdList = $derived([...selectedIds]);

  $effect(() => {
    void [
      activeTab,
      searchQuery,
      filterStatus,
      filterProfile,
      sortBy,
      selectedGenres,
      selectedProviders,
      originCountry,
      fromYear,
      toYear,
      minRating,
      maxRating,
    ];
    visibleCount = PAGE_SIZE;
  });

  function clearSelection() {
    selectedIds = new Set();
    selectionAnchor = null;
  }

  function exitSelectMode() {
    selectMode = false;
    clearSelection();
  }

  function toggleSelectMode() {
    selectMode = !selectMode;
    if (!selectMode) clearSelection();
  }

  function handleItemSelect(id: number, shiftKey: boolean) {
    selectedIds = shiftKey
      ? selectRange(currentOrderIds, selectionAnchor, id, selectedIds)
      : toggleId(selectedIds, id);
    selectionAnchor = id;
  }

  function handleSelectAllFiltered() {
    selectMode = true;
    selectedIds = new Set(currentOrderIds);
  }

  function rowForItem(item: SonarrSeries | RadarrMovie): LibraryRow {
    const map = activeTab === 'tv' ? seriesRows : movieRows;
    return (
      map.get(item.id) ?? {
        id: item.id,
        kind: activeKind,
        title: item.title,
        year: item.year ?? null,
        monitored: item.monitored === true,
        hasFile: 'hasFile' in item ? item.hasFile === true : false,
        qualityProfile: null,
        rootFolderPath: null,
        path: item.path ?? null,
        tags: [],
        tmdbId: 'tmdbId' in item && item.tmdbId ? item.tmdbId : null,
        tvdbId: 'tvdbId' in item && item.tvdbId ? item.tvdbId : null,
        missingEpisodes: 0,
      }
    );
  }

  function handleMediaTypeChange(type: DiscoverMediaType) {
    activeTab = type === 'movie' ? 'movies' : type === 'tv' ? 'tv' : 'collections';
    filterStatus = 'all';
    filterProfile = 'all';
    clearSelection();
  }

  function handleSortChange(value: string) {
    if (value === 'release_date.desc' || value === 'year') sortBy = 'year';
    else if (value === 'size') sortBy = 'size';
    else if (value === 'missing') sortBy = 'missing';
    else sortBy = 'title';
  }

  function handleSearchInput() {}

  function handleGenreToggle(genre: UnifiedGenre) {
    const index = selectedGenres.findIndex((g) => g.name === genre.name);
    if (index >= 0) {
      selectedGenres = selectedGenres.filter((_, i) => i !== index);
    } else {
      selectedGenres = [...selectedGenres, genre];
    }
  }

  function handleYearChange() {}

  function handleRatingChange() {}

  function handleClearAll() {
    selectedGenres = [];
    selectedProviders = [];
    originCountry = '';
    fromYear = '';
    toYear = '';
    minRating = 0;
    maxRating = 10;
    searchQuery = '';
    filterStatus = 'all';
    filterProfile = 'all';
  }

  function handleQuickAddPicked(selection: QuickAddSelection) {
    quickAddOpen = false;
    addTarget = selection;
  }

  function handleTitleAdded() {
    if (addTarget) {
      activeTab = addTarget.kind === 'movies' ? 'movies' : 'tv';
    }
    refreshLibrary();
  }
</script>

<svelte:head>
  <title>Library - Flasharr</title>
</svelte:head>

<div class="library-page">
  <LibraryControlShell
    {activeTab}
    {filterMediaType}
    {collections}
    profileOptions={activeProfileOptions}
    {selectMode}
    selectedCount={selectedIdList.length}
    missingCount={activeMissingCount}
    onStreamFilterChange={() => void warmDistributionMeta()}
    onMediaTypeChange={handleMediaTypeChange}
    onSortChange={handleSortChange}
    onSearchInput={handleSearchInput}
    onGenreToggle={handleGenreToggle}
    onYearChange={handleYearChange}
    onRatingChange={handleRatingChange}
    onClearAll={handleClearAll}
    onOpenQuickAdd={() => (quickAddOpen = true)}
    onOpenDiskModal={openDiskModal}
    onToggleSelectMode={toggleSelectMode}
    bind:filterProfile
    bind:viewMode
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
    bind:filterStatus
  />

  {#if !loading}
    <LibraryStatsStrip
      {activeTab}
      {seriesStats}
      {movieStats}
      collectionsCount={collections.length}
      collectionMovieCount={collections.reduce((sum, c) => sum + c.movies.length, 0)}
    />
  {/if}

  {#if loading}
    <div class="loading-state">
      <div class="pulse-ring"></div>
      <span class="state-caption">SYNCING LIBRARY DATA...</span>
    </div>
  {:else if !hasLibrary}
    <div class="empty-panel">
      <span class="material-icons state-icon" aria-hidden="true">video_library</span>
      <h3>Your library is ready for Movies and TV Series</h3>
      <p>
        Add your first title right here, import media files already on disk, or set up your library
        folders first.
      </p>
      <div class="empty-actions">
        <Button variant="primary" size="sm" icon="add" onclick={() => (quickAddOpen = true)}>
          + Add Title
        </Button>
        <Button
          variant="ghost"
          size="sm"
          icon="drive_folder_upload"
          onclick={() => openDiskModal('manual')}
        >
          Manual Import
        </Button>
        <Button href={resolve('/arr/settings')} variant="ghost" size="sm" icon="folder_open">
          Configure Library Folders
        </Button>
      </div>
    </div>
  {:else if (activeTab === 'tv' && seriesError) || ((activeTab === 'movies' || activeTab === 'collections') && moviesError)}
    <ErrorState
      title="Library data unavailable"
      message={(activeTab === 'tv' ? seriesError : moviesError) ?? undefined}
      showRetry
      onRetry={() => loadLibrary(false)}
    />
  {:else}
    <div class="content-wrapper" class:has-bulk-dock={selectMode || selectedIdList.length > 0}>
      {#if activeTab === 'collections'}
        <LibraryCollectionsGrid {collections} />
      {:else if visibleItems.length === 0 && distributionLoading && (selectedProviders.length > 0 || originCountry !== '')}
        <div class="loading-state">
          <div class="pulse-ring"></div>
          <span class="state-caption">RESOLVING PUBLISHER &amp; REGION METADATA...</span>
        </div>
      {:else if visibleItems.length === 0}
        <div class="empty-panel">
          <span class="material-icons state-icon" aria-hidden="true">search_off</span>
          <h3>No matching titles in {activeTab === 'tv' ? 'TV Series' : 'Movies'}</h3>
          <p>
            {#if searchQuery || filterStatus !== 'all' || filterProfile !== 'all' || hasFilter}
              Clear the active search or status filters to view all catalog titles.
            {:else}
              Add a {activeTab === 'tv' ? 'series' : 'movie'} directly, or scan your library folders for
              existing files on disk.
            {/if}
          </p>
          <div class="empty-actions">
            {#if searchQuery || filterStatus !== 'all' || filterProfile !== 'all' || hasFilter}
              <Button variant="ghost" size="sm" icon="filter_alt_off" onclick={handleClearAll}>
                Reset Filters
              </Button>
            {:else}
              <Button variant="primary" size="sm" icon="add" onclick={() => (quickAddOpen = true)}>
                + Add {activeTab === 'tv' ? 'Series' : 'Movie'}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                icon="sync"
                onclick={() => openDiskModal('scan')}
              >
                Refresh &amp; Scan Disk
              </Button>
              <Button href={resolve('/discover')} variant="ghost" size="sm" icon="explore">
                Discover Titles
              </Button>
            {/if}
          </div>
        </div>
      {:else if viewMode === 'list'}
        <div class="library-list-stack">
          {#each visibleItems as item (item.id)}
            {@const row = rowForItem(item)}
            {@const raw =
              activeTab === 'tv' ? rawSeriesById.get(item.id) : rawMovieById.get(item.id)}
            <LibraryListRow
              {row}
              posterPath={raw?.poster ?? null}
              sizeOnDisk={raw?.size_on_disk ?? 0}
              episodeFileCount={raw?.episode_file_count ?? 0}
              totalEpisodeCount={raw?.total_episode_count ?? 0}
              selected={selectedIds.has(item.id)}
              {selectMode}
              onSelect={handleItemSelect}
              onEdit={(r) => (editingRow = r)}
              onRemove={(r) => (deletingRow = r)}
              onChanged={refreshLibrary}
            />
          {/each}
        </div>
      {:else}
        <div class="media-grid">
          {#each visibleItems as item (item.id)}
            {@const isSelected = selectedIds.has(item.id)}
            <div
              class="library-card-cell"
              class:is-selected={isSelected}
              class:select-mode={selectMode}
            >
              <div class="library-card-media" inert={selectMode}>
                <MediaCard
                  {item}
                  type={activeTab === 'tv' ? 'series' : 'movie'}
                  viewMode="grid"
                  disableTopStatusBar={activeTab === 'tv'}
                />
              </div>

              {#if selectMode}
                <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <div
                  class="select-card-hit"
                  aria-hidden="true"
                  onclick={(e) => handleItemSelect(item.id, e.shiftKey)}
                ></div>

                <button
                  type="button"
                  class="card-select-btn"
                  class:checked={isSelected}
                  role="checkbox"
                  aria-checked={isSelected}
                  aria-label="Select {item.title}"
                  title="Select {item.title} (Shift+click for range)"
                  onclick={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    handleItemSelect(item.id, e.shiftKey);
                  }}
                >
                  <span class="material-icons" aria-hidden="true">
                    {isSelected ? 'check_box' : 'check_box_outline_blank'}
                  </span>
                </button>
              {/if}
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

  {#if activeTab !== 'collections'}
    <BulkActionBar
      kind={activeKind}
      {selectMode}
      selectedIds={selectedIdList}
      totalFilteredCount={currentItems.length}
      onSelectAll={handleSelectAllFiltered}
      onClear={clearSelection}
      onExitSelectMode={exitSelectMode}
      onRefresh={refreshLibrary}
    />
  {/if}
</div>

<QuickAddModal
  open={quickAddOpen}
  defaultKind={activeTab === 'tv' ? 'series' : 'movies'}
  {existingMovieTmdbIds}
  {existingSeriesTmdbIds}
  onClose={() => (quickAddOpen = false)}
  onSelect={handleQuickAddPicked}
/>

<AddDialog
  open={addTarget !== null}
  kind={addTarget?.kind ?? activeKind}
  tmdbId={addTarget?.tmdbId ?? null}
  title={addTarget?.title ?? ''}
  year={addTarget?.year ?? null}
  posterPath={addTarget?.posterPath ?? null}
  onClose={() => (addTarget = null)}
  onAdded={handleTitleAdded}
/>

<ImportDialog
  open={diskModalOpen}
  kind={activeKind}
  defaultMode={diskModalMode}
  missingCount={activeMissingCount}
  onClose={() => (diskModalOpen = false)}
  onImported={refreshLibrary}
/>

<EditDialog
  open={editingRow !== null}
  row={editingRow}
  onClose={() => (editingRow = null)}
  onSaved={refreshLibrary}
/>

<DeleteDialog
  open={deletingRow !== null}
  kind={deletingRow?.kind ?? activeKind}
  id={deletingRow?.id ?? 0}
  title={deletingRow?.title ?? ''}
  onClose={() => (deletingRow = null)}
  onDeleted={refreshLibrary}
/>

<style>
  .library-page {
    display: flex;
    flex-direction: column;
    min-height: 100%;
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
    container: library-grid / inline-size;
    width: 100%;
    padding: var(--cui-space-sm) var(--cui-space-md) var(--cui-space-lg);
  }
  .content-wrapper.has-bulk-dock {
    padding-bottom: 5.5rem;
  }
  .media-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(176px, 1fr));
    gap: var(--cui-space-md);
  }
  .library-list-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .library-card-cell {
    position: relative;
    width: 100%;
    max-width: 100%;
    min-width: 0;
  }
  .library-card-cell.is-selected {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .select-card-hit {
    position: absolute;
    inset: 0;
    z-index: 8;
    border: 0;
    background: transparent;
    cursor: pointer;
  }
  .card-select-btn {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 9;
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border-radius: var(--cui-radius-control, 6px);
    background: color-mix(in srgb, var(--cui-surface-0) 84%, var(--cui-surface-2));
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .card-select-btn:hover,
  .card-select-btn:focus-visible,
  .card-select-btn.checked {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 55%, var(--cui-glass-border));
    background: var(--cui-surface-2);
  }
  .card-select-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .card-select-btn .material-icons {
    font-size: 18px;
  }
  .loading-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-sm);
    min-height: 40vh;
    color: var(--cui-text-tertiary);
    text-align: center;
  }
  .state-caption {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.12em;
  }
  .empty-panel {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-sm);
    margin: var(--cui-space-md);
    padding: var(--cui-space-xxl) var(--cui-space-lg);
    border-radius: var(--cui-radius-card, 12px);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    text-align: center;
    overflow: hidden;
  }
  .empty-panel::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }
  .state-icon {
    font-size: 2.5rem;
    color: var(--cui-accent);
    opacity: 0.75;
  }
  .empty-panel h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }
  .empty-panel p {
    margin: 0;
    max-width: 56ch;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }
  .empty-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
  }
  .pulse-ring {
    width: 24px;
    height: 24px;
    border-radius: var(--cui-radius-full);
    border: 2px solid color-mix(in srgb, var(--cui-score-elite) 18%, transparent);
    border-top-color: var(--cui-score-elite);
    animation: spin var(--cui-duration-slow) linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @container library-grid (inline-size < 460px) {
    .media-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
  }
  @media (max-width: 768px) {
    .content-wrapper {
      padding: var(--cui-space-sm);
    }
    .content-wrapper.has-bulk-dock {
      padding-bottom: 7.5rem;
    }
  }
  @media (max-width: 560px) {
    .media-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pulse-ring,
    .card-select-btn {
      animation: none;
      transition: none;
    }
  }
</style>
