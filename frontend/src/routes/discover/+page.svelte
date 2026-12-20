<!-- Lucian UX/UI Prompt #092 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#092 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/stores';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import DiscoverFilterBar, {
    STREAMING_PROVIDERS,
    type DiscoverMediaType,
    type UnifiedGenre,
  } from '$lib/components/DiscoverFilterBar.svelte';
  import FinishCollectionShelf from '$lib/components/discover/FinishCollectionShelf.svelte';
  import DiscoverResultsGrid, {
    type DiscoverBadge,
    type DiscoverFilterSuggestion,
    type DiscoverItem,
    type DiscoverStatusType,
    type PoolSlot,
  } from '$lib/components/discover/DiscoverResultsGrid.svelte';
  import AddDialog from '$lib/components/library/AddDialog.svelte';
  import { fetchLibraryItems, type LibraryKind } from '$lib/components/library/libraryCrud';
  import type { TMDBMovie, TMDBTVShow } from '$lib/types/tmdb';
  import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import { onDownloadEvent } from '$lib/stores/downloads.svelte';
  import { radarrConfigured, sonarrConfigured } from '$lib/stores/system';
  import { get } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { fetchIncompleteCollections } from '$lib/api/p0';
  import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
  import type { IncompleteCollectionDto } from '$lib/api/generated/IncompleteCollectionDto';

  // ============= CONFIGURATION =============
  const ITEMS_PER_PAGE = 20; // TMDB returns 20 per page
  const POOL_SIZE = 1000; // Pre-create 1000 slots for extensive scrolling

  // ============= LIBRARY STATE (status badges & quick-add on cards) =============
  interface CardLibrarySnap {
    monitored: boolean;
    hasFile: boolean;
  }

  let libraryMovies = $state<LibraryItemDto[]>([]);
  let librarySeries = $state<LibraryItemDto[]>([]);
  let discoveredLibrary = $state<Record<string, CardLibrarySnap>>({});
  let optimisticAdded = $state<Record<string, CardLibrarySnap>>({});
  let downloadingTmdbIds = $state(new Set<number>());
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
    new Map<number, CardLibrarySnap>(
      libraryMovies
        .filter((m): m is LibraryItemDto & { tmdb_id: number } =>
          Boolean(m.tmdb_id && m.tmdb_id > 0),
        )
        .map((m) => [m.tmdb_id, { monitored: m.monitored, hasFile: m.has_file }]),
    ),
  );

  const seriesSnapByTmdb = $derived(
    new Map<number, CardLibrarySnap>(
      librarySeries
        .filter((s): s is LibraryItemDto & { tmdb_id: number } =>
          Boolean(s.tmdb_id && s.tmdb_id > 0),
        )
        .map((s) => [
          s.tmdb_id,
          {
            monitored: s.monitored,
            hasFile: s.has_file || (s.episode_file_count ?? 0) > 0,
          },
        ]),
    ),
  );

  function cardKey(item: DiscoverItem): string {
    const kind = 'title' in item ? 'movie' : 'tv';
    return `${kind}:${Number(item.id)}`;
  }

  function lookupCardLibrary(item: DiscoverItem): CardLibrarySnap | null {
    const tmdbId = Number(item.id);
    if (!tmdbId) return null;
    const key = cardKey(item);
    if (key in optimisticAdded) return optimisticAdded[key];
    const fromCatalog =
      'title' in item ? movieSnapByTmdb.get(tmdbId) : seriesSnapByTmdb.get(tmdbId);
    if (fromCatalog) return fromCatalog;
    return discoveredLibrary[key] ?? null;
  }

  async function loadLibrary() {
    const [moviesRes, seriesRes] = await Promise.allSettled([
      $radarrConfigured ? fetchLibraryItems('movies') : Promise.resolve(libraryMovies),
      $sonarrConfigured ? fetchLibraryItems('series') : Promise.resolve(librarySeries),
    ]);
    if (moviesRes.status === 'fulfilled') libraryMovies = moviesRes.value;
    if (seriesRes.status === 'fulfilled') librarySeries = seriesRes.value;

    fetchIncompleteCollections()
      .then((cols) => {
        incompleteCollections = cols;
      })
      .catch(() => {});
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

  // ============= FETCH LOGIC =============
  async function fetchDiscoverData(reset = false) {
    if (!reset && (loading || !hasMore)) return;

    if (activeAbortController) activeAbortController.abort();
    activeAbortController = new AbortController();
    const requestId = ++lastRequestId;
    const timeoutId = setTimeout(() => activeAbortController?.abort(), 10000);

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
    }

    try {
      let url = '';

      if (requestSort === 'popular_today' && !hasActiveFilters()) {
        url = `/api/discovery/popular?kind=${requestType}&page=${requestPage}`;
      } else if (requestQuery.trim()) {
        const q = encodeURIComponent(requestQuery);
        url = `/api/discovery/search?kind=${requestType}&q=${q}&page=${requestPage}`;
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
        signal: activeAbortController.signal,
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
        const nextDiscovered: Record<string, CardLibrarySnap> = { ...discoveredLibrary };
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
    } catch (err) {
      if (!(err instanceof Error && err.name === 'AbortError')) {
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
      loading = false;
      activeAbortController = null;
    }
  }

  // ============= SCROLL HANDLING =============
  function handleScroll() {
    if (!scrollContainer) return;
    if (scrollTimeout) clearTimeout(scrollTimeout);
    scrollTimeout = window.setTimeout(() => {
      const { scrollTop, scrollHeight, clientHeight } = scrollContainer;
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

    if (rating >= 8.5) return { text: 'TOP RATED', variant: 'warning' };
    const now = new Date().getFullYear();
    if (year && year <= now - 30) return { text: 'CLASSIC', variant: 'primary' };
    return null;
  }

  function getTitle(item: DiscoverItem): string {
    return 'title' in item ? item.title : item.name;
  }

  function isInLibrary(item: DiscoverItem): boolean {
    return lookupCardLibrary(item) !== null || downloadingTmdbIds.has(Number(item.id));
  }

  function getStatusType(item: DiscoverItem): DiscoverStatusType {
    const tmdbId = Number(item.id);
    if (downloadingTmdbIds.has(tmdbId)) return 'purple';

    const libraryItem = lookupCardLibrary(item);
    if (!libraryItem) return 'gray';

    const releaseDate = 'release_date' in item ? item.release_date : item.first_air_date;
    const unreleased = releaseDate ? new Date(releaseDate).getTime() > Date.now() : false;
    const monitored = libraryItem.monitored === true;
    const hasFile = libraryItem.hasFile === true;

    if (monitored && unreleased) return 'blue';
    if (!hasFile && !monitored) return 'yellow';
    if (!hasFile && monitored) return 'red';
    if (hasFile && monitored) return 'green';
    return 'yellow';
  }

  function getStatusLabel(item: DiscoverItem): string {
    const status = getStatusType(item);
    if (status === 'blue') return 'IN LIBRARY · UNRELEASED';
    if (status === 'yellow') return 'IN LIBRARY · PAUSED';
    if (status === 'red') return 'IN LIBRARY · MONITORED';
    if (status === 'green') return 'DOWNLOADED · MONITORED';
    if (status === 'purple') return 'DOWNLOADING';
    return 'NOT IN LIBRARY';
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

  function handleAddedFromDiscover(_libraryId: number, monitored: boolean) {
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

    const stopTaskUpdated = onDownloadEvent('TASK_UPDATED', (event) => {
      const task = (event.detail ?? {}) as unknown as Record<string, unknown>;
      const tmdbId = Number(task.tmdb_id ?? task.tmdbId);
      if (!tmdbId) return;
      if (String(task.state || '').toUpperCase() === 'COMPLETED') {
        downloadingTmdbIds = new Set([...downloadingTmdbIds].filter((id) => id !== tmdbId));
        loadLibrary();
      } else {
        downloadingTmdbIds = new Set([...downloadingTmdbIds, tmdbId]);
      }
    });

    const stopTaskCompleted = onDownloadEvent('TASK_COMPLETED', (event) => {
      const task = (event.detail ?? {}) as unknown as Record<string, unknown>;
      const tmdbId = Number(task.tmdb_id ?? task.tmdbId);
      if (!tmdbId) return;
      downloadingTmdbIds = new Set([...downloadingTmdbIds].filter((id) => id !== tmdbId));
      loadLibrary();
    });

    fetchDiscoverData(true);

    return () => {
      if (scrollTimeout) clearTimeout(scrollTimeout);
      if (activeAbortController) activeAbortController.abort();
      stopTaskUpdated();
      stopTaskCompleted();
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
      {getStatusType}
      {getStatusLabel}
      {isInLibrary}
      onQuickAdd={handleQuickAdd}
      onRetry={() => fetchDiscoverData(true)}
      onClear={handleClearAll}
    />
  </div>
</div>

<AddDialog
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
    container: discover-grid / inline-size;
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--cui-space-lg) var(--cui-space-xl) var(--cui-space-xxl);
  }

  @media (max-width: 768px) {
    .discover-scroll-container {
      padding: var(--cui-space-md) var(--cui-space-sm) var(--cui-space-xl);
    }
  }
</style>
