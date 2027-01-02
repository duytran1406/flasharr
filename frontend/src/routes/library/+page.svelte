<script lang="ts">
  import {
    Compass,
    FunnelX,
    FolderOpen,
    FolderUp,
    Library,
    Plus,
    RefreshCw,
    SearchX,
    Square,
    SquareCheck,
  } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import { Button, ErrorState } from '@media-set/core-ui';
  import MediaCard from '$lib/components/media/LibraryMediaCard.svelte';
  import LibraryAddModal from '$lib/components/library/LibraryAddModal.svelte';
  import BulkActionBar from '$lib/components/library/BulkActionBar.svelte';
  import DeleteDialog from '$lib/components/library/DeleteDialog.svelte';
  import LibraryEditModal from '$lib/components/library/LibraryEditModal.svelte';
  import ImportDialog, {
    type LibraryDiskModalMode,
  } from '$lib/components/library/LibraryImportModal.svelte';
  import LibraryCollectionsGrid, {
    type LibraryCollection,
  } from '$lib/components/library/LibraryCollectionsGrid.svelte';
  import LibraryControlShell from '$lib/components/library/LibraryControlShell.svelte';
  import LibraryListRow from '$lib/components/library/LibraryListRow.svelte';
  import LibraryStatsStrip from '$lib/components/library/LibraryStatsStrip.svelte';
  import {
    fetchLibraryItems,
    pruneSelection,
    realExternalId,
    rowFromItem,
    selectRange,
    toCardMovie,
    toCardSeries,
    toggleId,
    type LibraryKind,
    type LibraryRow,
  } from '$lib/services/libraryCrud';
  import type {
    DiscoverMediaType,
    UnifiedGenre,
  } from '$lib/components/discover/DiscoverFilterBar.svelte';
  import { get } from '$lib/api/client';
  import type { DiscoveryDetailDto } from '$lib/api/generated/DiscoveryDetailDto';
  import type { DiskSpaceListDto } from '$lib/api/generated/DiskSpaceListDto';
  import { summarizeDiskSpace } from '$lib/utils/diskSpace';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import { onLibraryRefresh } from '$lib/stores/arr';
  import type { RadarrMovie, SonarrSeries } from '$lib/stores/arr';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import {
    loadLibraryState,
    saveLibraryState,
    type LibraryTab,
  } from '$lib/stores/libraryState';
  import { radarrConfigured, sonarrConfigured } from '$lib/stores/system';

  let activeTab = $state<LibraryTab>('movies');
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
  let visibleCount = $state(36);
  const PAGE_SIZE = 36;
  let sentinel = $state<HTMLDivElement | undefined>(undefined);
  let stateRestored = $state(false);
  let skipNextVisibleReset = false;
  let pendingScrollTop: number | null = null;
  let scrollEl: HTMLElement | null = null;

  // Raw library DTOs
  let rawSeries = $state<LibraryItemDto[]>([]);
  let rawMovies = $state<LibraryItemDto[]>([]);
  let loading = $state(true);
  let seriesError = $state<string | null>(null);
  let moviesError = $state<string | null>(null);
  let diskTotalBytes = $state<number | null>(null);
  let diskFreeBytes = $state<number | null>(null);

  // Bulk selection & library-scope modals
  let selectMode = $state(false);
  let selectedIds = $state<Set<number>>(new Set());
  let selectionAnchor = $state<number | null>(null);
  let quickAddOpen = $state(false);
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
    const names = new SvelteSet<string>();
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

  function getScrollContainer(): HTMLElement | null {
    if (scrollEl && scrollEl.isConnected) return scrollEl;
    if (typeof document === 'undefined') return null;
    scrollEl = document.querySelector<HTMLElement>('.view-container');
    return scrollEl;
  }

  function snapshotLibraryState(scrollTopOverride?: number) {
    saveLibraryState({
      activeTab,
      viewMode,
      searchQuery,
      sortBy,
      filterStatus,
      filterProfile,
      selectedGenres,
      selectedProviders,
      originCountry,
      fromYear,
      toYear,
      minRating,
      maxRating,
      visibleCount,
      scrollTop: scrollTopOverride ?? pendingScrollTop ?? getScrollContainer()?.scrollTop ?? 0,
    });
  }

  function hasActiveFilterControls(): boolean {
    return (
      selectedGenres.length > 0 ||
      selectedProviders.length > 0 ||
      originCountry !== '' ||
      fromYear !== '' ||
      toYear !== '' ||
      minRating > 0 ||
      maxRating < 10
    );
  }

  onMount(() => {
    const tabParam = page.url.searchParams.get('tab');
    const saved = loadLibraryState();

    if (saved) {
      activeTab = saved.activeTab;
      viewMode = saved.viewMode;
      searchQuery = saved.searchQuery;
      sortBy = saved.sortBy;
      filterStatus = saved.filterStatus;
      filterProfile = saved.filterProfile;
      selectedGenres = saved.selectedGenres;
      selectedProviders = saved.selectedProviders;
      originCountry = saved.originCountry;
      fromYear = saved.fromYear;
      toYear = saved.toYear;
      minRating = saved.minRating;
      maxRating = saved.maxRating;
      visibleCount = saved.visibleCount;
      hasFilter = hasActiveFilterControls();
      skipNextVisibleReset = true;
      pendingScrollTop = saved.scrollTop > 0 ? saved.scrollTop : null;
    }

    if (tabParam === 'movies') activeTab = 'movies';
    else if (tabParam === 'tv' || tabParam === 'series') activeTab = 'tv';
    else if (tabParam === 'collections') activeTab = 'collections';
    else if (!saved && hasSonarr && !hasRadarr) activeTab = 'tv';

    stateRestored = true;

    pageHeader.set({
      kind: 'title',
      icon: 'video_library',
      title: 'Media library',
      accent: 'var(--cui-primary)',
    });

    const stopLibraryRefresh = onLibraryRefresh(refreshLibrary);
    void loadLibrary(false);

    return () => {
      snapshotLibraryState();
      stopLibraryRefresh();
    };
  });

  $effect(() => {
    const tabParam = page.url.searchParams.get('tab');
    if (tabParam === 'movies') activeTab = 'movies';
    else if (tabParam === 'tv' || tabParam === 'series') activeTab = 'tv';
    else if (tabParam === 'collections') activeTab = 'collections';
  });

  $effect(() => {
    if (!stateRestored) return;
    void [
      activeTab,
      viewMode,
      searchQuery,
      sortBy,
      filterStatus,
      filterProfile,
      selectedGenres,
      selectedProviders,
      originCountry,
      fromYear,
      toYear,
      minRating,
      maxRating,
      visibleCount,
    ];
    snapshotLibraryState();
  });

  $effect(() => {
    if (loading || pendingScrollTop === null) return;
    const target = pendingScrollTop;
    pendingScrollTop = null;
    requestAnimationFrame(() => {
      const container = getScrollContainer();
      if (container && target > 0) {
        container.scrollTop = target;
      }
    });
  });

  async function loadLibrary(silent = false) {
    if (!silent) loading = true;
    seriesError = null;
    moviesError = null;

    const [seriesResult, moviesResult, diskResult] = await Promise.allSettled([
      hasSonarr ? fetchLibraryItems('series') : Promise.resolve(rawSeries),
      hasRadarr ? fetchLibraryItems('movies') : Promise.resolve(rawMovies),
      get<DiskSpaceListDto>('/api/arr/disk-space'),
    ]);

    if (diskResult.status === 'fulfilled') {
      const summary = summarizeDiskSpace(diskResult.value);
      if (summary.rootCount > 0) {
        diskTotalBytes = summary.totalBytes;
        diskFreeBytes = summary.freeBytes;
      }
    }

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
    return (
      s.cardState?.coverageEpisodeCount ??
      s.cardState?.episodeCount ??
      s.statistics?.episodeCount ??
      0
    );
  }

  function episodeFileCount(s: SonarrSeries): number {
    return (
      s.cardState?.coverageFileCount ??
      s.cardState?.episodeFileCount ??
      s.statistics?.episodeFileCount ??
      0
    );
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
    if (skipNextVisibleReset) {
      skipNextVisibleReset = false;
      return;
    }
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

  function handleTitleAdded() {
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
      {diskTotalBytes}
      {diskFreeBytes}
    />
  {/if}

  {#if loading}
    <div class="content-wrapper" aria-busy="true">
      <div class="loading-state" role="status">Loading library…</div>
      <div
        class={viewMode === 'list' && activeTab !== 'collections'
          ? 'library-list-stack'
          : 'media-grid'}
        aria-hidden="true"
      >
        {#each [1, 2, 3, 4, 5, 6] as slot (slot)}
          <div class="placeholder"></div>
        {/each}
      </div>
    </div>
  {:else if !hasLibrary}
    <div class="empty-panel">
      <Library size={36} color="var(--cui-primary)" aria-hidden="true" />
      <h2>Add movies and TV series</h2>
      <p>Add a title, import files from disk, or set up your library folders.</p>
      <div class="empty-actions">
        <Button variant="secondary" onclick={() => (quickAddOpen = true)}>
          <Plus size={18} aria-hidden="true" /> Add title
        </Button>
        <Button variant="ghost" onclick={() => openDiskModal('manual')}>
          <FolderUp size={18} aria-hidden="true" /> Manual import
        </Button>
        <Button href={resolve('/arr/settings')} variant="ghost">
          <FolderOpen size={18} aria-hidden="true" /> Configure library folders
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
        <div class="loading-state" role="status">Checking publishers and regions…</div>
      {:else if visibleItems.length === 0}
        <div class="empty-panel">
          <SearchX size={36} color="var(--cui-primary)" aria-hidden="true" />
          <h2>No matching titles in {activeTab === 'tv' ? 'TV Series' : 'Movies'}</h2>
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
              <Button variant="ghost" onclick={handleClearAll}>
                <FunnelX size={18} aria-hidden="true" /> Reset filters
              </Button>
            {:else}
              <Button variant="secondary" onclick={() => (quickAddOpen = true)}>
                <Plus size={18} aria-hidden="true" /> Add {activeTab === 'tv' ? 'series' : 'movie'}
              </Button>
              <Button variant="ghost" onclick={() => openDiskModal('scan')}>
                <RefreshCw size={18} aria-hidden="true" /> Refresh &amp; scan disk
              </Button>
              <Button href={resolve('/discover')} variant="ghost">
                <Compass size={18} aria-hidden="true" /> Discover titles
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
              cardState={item.cardState}
              episodeFileCount={item.cardState?.coverageFileCount ??
                item.cardState?.episodeFileCount ??
                0}
              totalEpisodeCount={item.cardState?.coverageEpisodeCount ??
                item.cardState?.episodeCount ??
                0}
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
                <MediaCard {item} type={activeTab === 'tv' ? 'series' : 'movie'} viewMode="grid" />
              </div>

              {#if selectMode}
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
                  <span class="card-checkbox"
                    >{#if isSelected}<SquareCheck size={20} aria-hidden="true" />{:else}<Square
                        size={20}
                        aria-hidden="true"
                      />{/if}</span
                  >
                </button>
              {/if}
            </div>
          {/each}
        </div>
      {/if}

      {#if hasMoreItems}
        <div class="scroll-sentinel" bind:this={sentinel}>
          Showing {visibleItems.length} of {currentItems.length} titles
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

<LibraryAddModal
  open={quickAddOpen}
  mode="search"
  kind={activeTab === 'tv' ? 'series' : 'movies'}
  {existingMovieTmdbIds}
  {existingSeriesTmdbIds}
  onClose={() => (quickAddOpen = false)}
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

<LibraryEditModal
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
  .scroll-sentinel {
    display: flex;
    justify-content: center;
    padding: var(--cui-space-lg);
  }
  .content-wrapper {
    padding: 0 var(--cui-screen-margin) var(--cui-space-lg);
  }
  .media-grid,
  .content-wrapper :global(.col-lib-grid) {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 176px), 1fr));
    gap: var(--cui-space-md);
  }
  @media (max-width: 640px) {
    .media-grid,
    .content-wrapper :global(.col-lib-grid) {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
  }
  .content-wrapper.has-bulk-dock {
    padding-bottom: 5.5rem;
  }
  .library-list-stack {
    container: library-grid / inline-size;
    border-top: 1px solid var(--cui-line);
  }
  .library-card-cell {
    position: relative;
    min-width: 0;
  }
  .library-card-cell.is-selected,
  .card-select-btn:focus-visible {
    border-radius: var(--cui-radius-card);
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .card-select-btn {
    position: absolute;
    inset: 0;
    z-index: 8;
    border: 0;
    background: transparent;
    cursor: pointer;
  }
  .card-checkbox {
    position: absolute;
    top: var(--cui-space-xs);
    inset-inline-start: var(--cui-space-xs);
    z-index: 9;
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-line);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .card-select-btn:focus-visible .card-checkbox,
  .card-select-btn.checked .card-checkbox {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
    background: var(--cui-surface-2);
  }
  @media (hover: hover) {
    .card-select-btn:hover .card-checkbox {
      color: var(--cui-primary);
    }
  }
  .loading-state {
    padding-block: var(--cui-space-md);
  }
  .loading-state,
  .scroll-sentinel {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    font-variant-numeric: tabular-nums;
  }
  .placeholder {
    background: var(--cui-surface-2);
    border-radius: var(--cui-radius-card);
    aspect-ratio: 2 / 3;
  }
  .library-list-stack .placeholder {
    aspect-ratio: auto;
    height: var(--cui-row-height);
    margin-bottom: var(--cui-space-xs);
  }
  .empty-panel {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xxl) var(--cui-space-md);
    text-align: center;
  }
  .empty-panel h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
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
  @media (max-width: 767px) {
    .content-wrapper.has-bulk-dock {
      padding-bottom: 7.5rem;
    }
  }
</style>
