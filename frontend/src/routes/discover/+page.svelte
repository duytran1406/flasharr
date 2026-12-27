<!-- Lucian UX/UI Prompt #092 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#092 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/stores';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { loadDiscoverState, saveDiscoverState } from '$lib/stores/discoverState';
  import DiscoverFilterBar, {
    STREAMING_PROVIDERS,
    type DiscoverMediaType,
    type UnifiedGenre,
  } from '$lib/components/discover/DiscoverFilterBar.svelte';
  import FinishCollectionShelf from '$lib/components/discover/FinishCollectionShelf.svelte';
  import DiscoverResultsGrid, {
    type DiscoverBadge,
    type DiscoverFilterSuggestion,
    type DiscoverItem,
    type PoolSlot,
  } from '$lib/components/discover/DiscoverResultsGrid.svelte';
  import LibraryAddModal from '$lib/components/library/LibraryAddModal.svelte';
  import {
    fetchLibraryItems,
    toCardMovie,
    toCardSeries,
    type LibraryKind,
  } from '$lib/services/libraryCrud';
  import type { TMDBMovie, TMDBTVShow } from '$lib/types/tmdb';
  import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import { onLibraryRefresh } from '$lib/stores/arr';
  import type { CardLibraryState } from '$lib/utils/mediaCardStatus';
  import { get } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { fetchIncompleteCollections } from '$lib/api/p0';
  import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
  import type { IncompleteCollectionDto } from '$lib/api/generated/IncompleteCollectionDto';

  // ============= CONFIGURATION =============
  const ITEMS_PER_PAGE = 20; // TMDB returns 20 per page
  const POOL_SIZE = 1000; // Pre-create 1000 slots for extensive scrolling

  // ============= LIBRARY STATE (status badges & quick-add on cards) =============
  let libraryMovies = $state<LibraryItemDto[] | null>(null);
  let librarySeries = $state<LibraryItemDto[] | null>(null);
  let discoveredLibrary = $state<Record<string, CardLibraryState>>({});
  let optimisticAdded = $state<Record<string, CardLibraryState>>({});
  let incompleteCollections = $state<IncompleteCollectionDto[]>([]);

  let addDialogTarget = $state<{
    kind: LibraryKind;
    mediaKey: string;
    tmdbId: number;
    title: string;
    year: string | null;
    posterPath: string | null;
  } | null>(null);

  const movieSnapByTmdb = $derived(
    new Map((libraryMovies ?? []).map((m) => [m.tmdb_id, toCardMovie(m).cardState])),
  );
  const seriesSnapByTmdb = $derived(
    new Map((librarySeries ?? []).map((s) => [s.tmdb_id, toCardSeries(s).cardState])),
  );

  function cardKey(item: DiscoverItem): string {
    return `${'title' in item ? 'movie' : 'tv'}:${Number(item.id)}`;
  }

  function getLibraryState(item: DiscoverItem): CardLibraryState | null | undefined {
    const isMovie = 'title' in item;
    const entries = isMovie ? movieSnapByTmdb : seriesSnapByTmdb;
    const loaded = (isMovie ? libraryMovies : librarySeries) !== null;
    const key = cardKey(item);
    if (entries.has(Number(item.id))) return entries.get(Number(item.id));
    if (optimisticAdded[key]) return optimisticAdded[key];
    if (loaded) return null;
    return discoveredLibrary[key];
  }

  async function loadLibrary() {
    const [moviesRes, seriesRes] = await Promise.allSettled([
      fetchLibraryItems('movies'),
      fetchLibraryItems('series'),
    ]);
    if (moviesRes.status === 'fulfilled') libraryMovies = moviesRes.value;
    if (seriesRes.status === 'fulfilled') librarySeries = seriesRes.value;
    optimisticAdded = Object.fromEntries(
      Object.entries(optimisticAdded).filter(([key]) =>
        key.startsWith('movie:')
          ? moviesRes.status !== 'fulfilled'
          : seriesRes.status !== 'fulfilled',
      ),
    );
  }

  // ============= FILTER STATE =============
  let mediaType = $state<DiscoverMediaType>('movie');
  let sortBy = $state('popularity.desc');
  let searchQuery = $state('');
  let fromYear = $state('');
  let toYear = $state('');
  let selectedGenres = $state<UnifiedGenre[]>([]);
  let selectedProviders = $state<number[]>([]);
  let originCountry = $state('');
  let minRating = $state(0);
  let maxRating = $state(10);

  // Exposed from DiscoverFilterBar (resolved IDs for current mediaType)
  let resolvedGenreIds = $state<number[]>([]);
  let hasFilter = $state(false);

  // Resolve genre IDs synchronously so a fetch right after a toggle sees the new selection
  function resolveGenreIds(genres: UnifiedGenre[], type: DiscoverMediaType): number[] {
    return genres
      .map((g) => (type === 'movie' ? g.movieId : g.tvId))
      .filter((id): id is number => id !== null);
  }

  function hasActiveFilters(): boolean {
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

  // ============= DTO → local shape adapters =============
  function discoveryItemToMovie(item: DiscoveryItemDto): TMDBMovie {
    return {
      id: item.tmdb_id ?? 0,
      title: item.title,
      poster_path: item.poster_path ?? undefined,
      backdrop_path: item.backdrop_path ?? undefined,
      overview: item.overview ?? '',
      release_date: item.release_date ?? '',
      vote_average: item.vote_average ?? 0,
      genre_ids: item.genre_ids,
    } as TMDBMovie;
  }

  function discoveryItemToShow(item: DiscoveryItemDto): TMDBTVShow {
    return {
      id: item.tmdb_id ?? 0,
      name: item.title,
      poster_path: item.poster_path ?? undefined,
      backdrop_path: item.backdrop_path ?? undefined,
      overview: item.overview ?? '',
      first_air_date: item.release_date ?? '',
      vote_average: item.vote_average ?? 0,
      genre_ids: item.genre_ids,
    } as TMDBTVShow;
  }

  // ============= OBJECT POOL =============
  let pool = $state<PoolSlot[]>(
    Array.from({ length: POOL_SIZE }, (_, i) => ({
      slotId: i,
      visible: false,
      data: null,
    })),
  );

  let nextPoolIndex = 0;

  // Request management
  let activeAbortController: AbortController | null = null;
  let lastRequestId = 0;
  let loading = $state(false);
  let error = $state<string | null>(null);
  // Server has no metadata provider configured: show setup guidance, not an error.
  let discoveryUnavailable = $state(false);
  let currentPage = $state(1);
  let hasMore = $state(true);
  let scrollContainer: HTMLElement;
  let scrollTimeout: number | undefined;

  // ============= POOL MANAGEMENT =============
  function addItemsToPool(items: DiscoverItem[]) {
    for (const item of items) {
      if (nextPoolIndex >= POOL_SIZE) break;
      pool[nextPoolIndex].data = item;
      pool[nextPoolIndex].visible = true;
      nextPoolIndex++;
    }
  }

  function clearPool() {
    for (let i = 0; i < POOL_SIZE; i++) {
      pool[i].visible = false;
      pool[i].data = null;
    }
    nextPoolIndex = 0;
  }

  function snapshotDiscoverState(scrollTopOverride?: number) {
    const items: DiscoverItem[] = [];
    for (let i = 0; i < nextPoolIndex; i++) {
      const data = pool[i]?.data;
      if (data) items.push(data);
    }
    saveDiscoverState({
      mediaType,
      sortBy,
      searchQuery,
      fromYear,
      toYear,
      selectedGenres,
      selectedProviders,
      originCountry,
      minRating,
      maxRating,
      items,
      currentPage,
      hasMore,
      discoveredLibrary,
      scrollTop: scrollTopOverride ?? scrollContainer?.scrollTop ?? 0,
    });
  }

  // ============= FETCH LOGIC =============
  async function fetchDiscoverData(reset = false) {
    if (!reset && (loading || !hasMore)) return;

    if (activeAbortController) activeAbortController.abort();
    const controller = new AbortController();
    activeAbortController = controller;
    const requestId = ++lastRequestId;
    const timeoutId = setTimeout(() => controller.abort(), 10000);

    const requestType = mediaType;
    const requestQuery = searchQuery;
    const requestSort = sortBy;
    const requestPage = reset ? 1 : currentPage;
    const requestGenres = resolveGenreIds(selectedGenres, requestType);
    const requestProviders = [...selectedProviders];
    const requestOriginCountry = originCountry;
    const requestFromYear = fromYear;
    const requestToYear = toYear;
    const requestMinRating = minRating;
    const requestMaxRating = maxRating;

    loading = true;

    if (reset) {
      currentPage = 1;
      clearPool();
      hasMore = true;
      snapshotDiscoverState(0);
    }

    try {
      let url = '';

      if (requestQuery.trim()) {
        const q = encodeURIComponent(requestQuery.trim());
        url = `/api/discovery/search?kind=${requestType}&q=${q}&page=${requestPage}`;
      } else if (requestSort === 'popular_today' && !hasActiveFilters()) {
        url = `/api/discovery/popular?kind=${requestType}&page=${requestPage}`;
      } else {
        // v2 discover takes a named list, not sort_by
        const list =
          requestSort === 'vote_average.desc'
            ? 'top_rated'
            : requestSort === 'release_date.desc'
              ? 'newest'
              : 'popular';
        url = `/api/discovery/discover?kind=${requestType}&page=${requestPage}&list=${list}`;
        if (requestGenres.length > 0) url += `&genres=${requestGenres.join(',')}`;
        if (requestFromYear && requestFromYear === requestToYear) {
          url += `&year=${encodeURIComponent(requestFromYear)}`;
        } else {
          if (requestFromYear) url += `&year_from=${encodeURIComponent(requestFromYear)}`;
          if (requestToYear) url += `&year_to=${encodeURIComponent(requestToYear)}`;
        }
        if (requestMinRating > 0) url += `&min_rating=${requestMinRating}`;
        if (requestProviders.length > 0) {
          url += `&watch_providers=${requestProviders.join(',')}&watch_region=US`;
        }
        if (requestOriginCountry) {
          url += `&origin_country=${encodeURIComponent(requestOriginCountry)}`;
        }
      }

      const data = await get<DiscoveryPageDto>(url, {
        signal: controller.signal,
      });
      clearTimeout(timeoutId);

      // Drop stale responses (a newer request or a filter change happened meanwhile)
      if (
        requestId !== lastRequestId ||
        requestType !== mediaType ||
        requestQuery !== searchQuery ||
        requestSort !== sortBy
      ) {
        return;
      }

      if (Array.isArray(data.items)) {
        const nextDiscovered: Record<string, CardLibraryState> = { ...discoveredLibrary };
        let changed = false;
        for (const dto of data.items) {
          if (dto.tmdb_id && dto.library) {
            const k = `${requestType === 'movie' ? 'movie' : 'tv'}:${dto.tmdb_id}`;
            nextDiscovered[k] = {
              monitored: dto.library.monitored,
              hasFile: dto.library.has_file,
            };
            changed = true;
          }
        }
        if (changed) discoveredLibrary = nextDiscovered;
      }

      let newItems: DiscoverItem[] = Array.isArray(data.items)
        ? data.items.map((item: DiscoveryItemDto) =>
            requestType === 'movie' ? discoveryItemToMovie(item) : discoveryItemToShow(item),
          )
        : [];

      // Client-side filter pass (search and popular ignore filter params)
      if (requestMinRating > 0)
        newItems = newItems.filter((i) => (i.vote_average || 0) >= requestMinRating);
      if (requestMaxRating < 10)
        newItems = newItems.filter((i) => (i.vote_average || 0) <= requestMaxRating);
      if (requestGenres.length > 0)
        newItems = newItems.filter((i) =>
          (i as { genre_ids?: number[] }).genre_ids?.some((id: number) =>
            requestGenres.includes(id),
          ),
        );
      if (requestFromYear || requestToYear) {
        newItems = newItems.filter((i) => {
          const dateStr = (i as TMDBMovie).release_date || (i as TMDBTVShow).first_air_date;
          if (!dateStr) return !requestFromYear;
          const year = new Date(dateStr).getFullYear();
          if (requestFromYear && year < parseInt(requestFromYear)) return false;
          if (requestToYear && year > parseInt(requestToYear)) return false;
          return true;
        });
      }

      addItemsToPool(newItems);
      currentPage = requestPage + 1;
      const rawCount = Array.isArray(data.items) ? data.items.length : 0;
      const totalPages = Number(data.total_pages) || 0;
      hasMore =
        rawCount > 0 && (totalPages > 0 ? requestPage < totalPages : rawCount === ITEMS_PER_PAGE);
      error = null;
      discoveryUnavailable = false;
      snapshotDiscoverState();
    } catch (err) {
      if (requestId === lastRequestId && !(err instanceof Error && err.name === 'AbortError')) {
        discoveryUnavailable = err instanceof ApiError && err.code === 'unavailable';
        error = discoveryUnavailable
          ? null
          : err instanceof Error
            ? err.message
            : 'Failed to load content';
        hasMore = false;
      }
    } finally {
      clearTimeout(timeoutId);
      if (requestId === lastRequestId) {
        loading = false;
        activeAbortController = null;
      }
    }
  }

  // ============= SCROLL HANDLING =============
  function handleScroll() {
    if (!scrollContainer) return;
    if (scrollTimeout) clearTimeout(scrollTimeout);
    scrollTimeout = window.setTimeout(() => {
      const { scrollTop, scrollHeight, clientHeight } = scrollContainer;
      snapshotDiscoverState(scrollTop);
      if (scrollHeight - scrollTop - clientHeight < 500 && !loading && hasMore) {
        fetchDiscoverData();
      }
    }, 100);
  }

  // ============= FILTER CALLBACKS (passed to DiscoverFilterBar) =============
  function handleMediaTypeChange(type: DiscoverMediaType) {
    // The discover page has no collection tab
    if (type === 'collections') return;
    mediaType = type;
    fetchDiscoverData(true);
  }

  function handleSortChange(value: string) {
    sortBy = value;
    fetchDiscoverData(true);
  }

  let searchDebounceId: number | undefined;
  function handleSearchInput() {
    clearTimeout(searchDebounceId);
    searchDebounceId = window.setTimeout(() => fetchDiscoverData(true), 450);
  }

  function handleGenreToggle(genre: UnifiedGenre) {
    const idx = selectedGenres.findIndex((g) => g.name === genre.name);
    if (idx >= 0) {
      selectedGenres = selectedGenres.filter((_, i) => i !== idx);
    } else {
      selectedGenres = [...selectedGenres, genre];
    }
    fetchDiscoverData(true);
  }

  function handleYearChange() {
    fetchDiscoverData(true);
  }

  function handleRatingChange() {
    fetchDiscoverData(true);
  }

  function handleClearAll() {
    selectedGenres = [];
    selectedProviders = [];
    originCountry = '';
    fromYear = '';
    toYear = '';
    minRating = 0;
    maxRating = 10;
    searchQuery = '';
    fetchDiscoverData(true);
  }

  const filterSuggestions = $derived.by<DiscoverFilterSuggestion[]>(() => {
    const suggestions: DiscoverFilterSuggestion[] = [];
    for (const genre of selectedGenres.slice(0, 3)) {
      suggestions.push({
        id: `genre-${genre.name}`,
        strikeLabel: genre.name,
        actionLabel: 'Remove genre filter',
        onApply: () => handleGenreToggle(genre),
      });
    }
    if (fromYear !== '' || toYear !== '') {
      suggestions.push({
        id: 'year-range',
        strikeLabel: `${fromYear || '1900'}-${toYear || 'Now'}`,
        actionLabel: 'Remove year range',
        onApply: () => {
          fromYear = '';
          toYear = '';
          handleYearChange();
        },
      });
    }
    if (minRating > 0 || maxRating < 10) {
      const ratingText =
        minRating > 0 && maxRating < 10
          ? `Rating ${minRating.toFixed(1)}-${maxRating.toFixed(1)}`
          : minRating > 0
            ? `Rating >= ${minRating.toFixed(1)}`
            : `Rating <= ${maxRating.toFixed(1)}`;
      suggestions.push({
        id: 'rating-range',
        strikeLabel: ratingText,
        actionLabel: 'Relax rating filter',
        onApply: () => {
          minRating = 0;
          maxRating = 10;
          handleRatingChange();
        },
      });
    }
    if (searchQuery.trim() !== '') {
      suggestions.push({
        id: 'search-query',
        strikeLabel: `"${searchQuery.trim()}"`,
        actionLabel: 'Clear title search',
        onApply: () => {
          searchQuery = '';
          document.getElementById('filter-search')?.focus();
          fetchDiscoverData(true);
        },
      });
    }
    for (const pid of selectedProviders.slice(0, 2)) {
      const name = STREAMING_PROVIDERS.find((p) => p.id === pid)?.name ?? `Provider #${pid}`;
      suggestions.push({
        id: `provider-${pid}`,
        strikeLabel: name,
        actionLabel: 'Remove streaming filter',
        onApply: () => {
          selectedProviders = selectedProviders.filter((id) => id !== pid);
          fetchDiscoverData(true);
        },
      });
    }
    if (originCountry !== '') {
      suggestions.push({
        id: 'origin-country',
        strikeLabel: `Region ${originCountry}`,
        actionLabel: 'All regions',
        onApply: () => {
          originCountry = '';
          fetchDiscoverData(true);
        },
      });
    }
    return suggestions;
  });

  // ============= HELPERS =============
  function getBadge(item: DiscoverItem): DiscoverBadge | null {
    const rating = item.vote_average || 0;
    const year =
      'release_date' in item
        ? parseInt(item.release_date?.substring(0, 4) || '0')
        : parseInt(item.first_air_date?.substring(0, 4) || '0');

    if (rating >= 8.5) return { text: 'Top rated', variant: 'warning' };
    const now = new Date().getFullYear();
    if (year && year <= now - 30) return { text: 'Classic', variant: 'primary' };
    return null;
  }

  function getTitle(item: DiscoverItem): string {
    return 'title' in item ? item.title : item.name;
  }

  function isInLibrary(item: DiscoverItem): boolean {
    return Boolean(getLibraryState(item));
  }

  function handleQuickAdd(item: DiscoverItem) {
    const isMovie = 'title' in item;
    const dateStr = isMovie ? item.release_date : item.first_air_date;
    addDialogTarget = {
      kind: isMovie ? 'movies' : 'series',
      mediaKey: cardKey(item),
      tmdbId: Number(item.id),
      title: getTitle(item),
      year: dateStr ? dateStr.slice(0, 4) : null,
      posterPath: item.poster_path ?? null,
    };
  }

  function handleAddedFromDiscover(_libraryId: number | null, monitored: boolean) {
    if (addDialogTarget) {
      optimisticAdded = {
        ...optimisticAdded,
        [addDialogTarget.mediaKey]: { monitored, hasFile: false },
      };
    }
    void loadLibrary();
  }

  // /discover?search focuses the title search field
  $effect(() => {
    if ($page.url.searchParams.has('search')) {
      requestAnimationFrame(() => document.getElementById('filter-search')?.focus());
    }
  });

  // ============= LIFECYCLE =============
  onMount(() => {
    pageHeader.set({ kind: 'title', icon: 'explore', title: 'Discover' });
    loadLibrary();

    const stopLibraryRefresh = onLibraryRefresh(loadLibrary);
    void fetchIncompleteCollections()
      .then((cols) => {
        incompleteCollections = cols;
      })
      .catch(() => {});

    const saved = loadDiscoverState();
    if (saved) {
      mediaType = saved.mediaType;
      sortBy = saved.sortBy;
      searchQuery = saved.searchQuery;
      fromYear = saved.fromYear;
      toYear = saved.toYear;
      selectedGenres = saved.selectedGenres;
      selectedProviders = saved.selectedProviders;
      originCountry = saved.originCountry;
      minRating = saved.minRating;
      maxRating = saved.maxRating;
      discoveredLibrary = saved.discoveredLibrary;
      hasFilter = hasActiveFilters();

      if (saved.items.length > 0) {
        clearPool();
        addItemsToPool(saved.items);
        currentPage = saved.currentPage;
        hasMore = saved.hasMore;
        const targetScroll = saved.scrollTop;
        requestAnimationFrame(() => {
          if (scrollContainer && targetScroll > 0) {
            scrollContainer.scrollTop = targetScroll;
          }
        });
      } else {
        fetchDiscoverData(true);
      }
    } else {
      fetchDiscoverData(true);
    }

    return () => {
      snapshotDiscoverState();
      if (scrollTimeout) clearTimeout(scrollTimeout);
      if (searchDebounceId) clearTimeout(searchDebounceId);
      if (activeAbortController) activeAbortController.abort();
      stopLibraryRefresh();
    };
  });
</script>

<svelte:head>
  <title>Discover - Flasharr</title>
</svelte:head>

<div class="discover-page">
  <!-- ── Inline Filter Bar (replaces drawer sidebar) ─────────────────── -->
  <DiscoverFilterBar
    showDiscoveryStreams
    onStreamFilterChange={() => fetchDiscoverData(true)}
    onMediaTypeChange={handleMediaTypeChange}
    onSortChange={handleSortChange}
    onSearchInput={handleSearchInput}
    onGenreToggle={handleGenreToggle}
    onYearChange={handleYearChange}
    onRatingChange={handleRatingChange}
    onClearAll={handleClearAll}
    bind:mediaType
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

  <!-- ── Scrollable Grid ─────────────────────────────────────────────── -->
  <div class="discover-scroll-container" bind:this={scrollContainer} onscroll={handleScroll}>
    {#if mediaType === 'movie' && !hasFilter && incompleteCollections.length > 0}
      <FinishCollectionShelf collections={incompleteCollections} />
    {/if}
    <DiscoverResultsGrid
      {pool}
      {loading}
      {error}
      unavailable={discoveryUnavailable}
      {hasMore}
      {mediaType}
      {filterSuggestions}
      {getTitle}
      {getBadge}
      {getLibraryState}
      {isInLibrary}
      onQuickAdd={handleQuickAdd}
      onRetry={() => fetchDiscoverData(true)}
      onClear={handleClearAll}
    />
  </div>
</div>

<LibraryAddModal
  open={addDialogTarget !== null}
  kind={addDialogTarget?.kind ?? 'movies'}
  tmdbId={addDialogTarget?.tmdbId ?? null}
  title={addDialogTarget?.title ?? ''}
  year={addDialogTarget?.year ?? null}
  posterPath={addDialogTarget?.posterPath ?? null}
  onClose={() => (addDialogTarget = null)}
  onAdded={handleAddedFromDiscover}
/>

<style>
  .discover-page {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: transparent;
    color: var(--cui-text-primary);
    overflow: hidden;
    position: relative;
  }

  /* Scrollable Container */
  .discover-scroll-container {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    padding: var(--cui-space-lg) var(--cui-screen-margin) var(--cui-space-xl);
  }
  @media (max-width: 767px) {
    .discover-scroll-container {
      padding-block-start: var(--cui-space-md);
    }
  }
</style>
