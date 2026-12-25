<script lang="ts">
  import '$lib/components/media/title-stage.css';
  import { getBackHandler } from '$lib/components/layout/navigation';
  import { page } from '$app/state';
  import { resolve } from '$app/paths';
  import {
    getCollectionDetails,
    getBackdropUrl,
    getYear,
    type TMDBCollection,
    type TMDBMovie,
  } from '$lib/services/tmdb';
  import { toasts } from '$lib/stores/toasts';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui, type SmartSearchDownloadResult } from '$lib/stores/ui.svelte';
  import { ArrowLeft, AudioLines, ListPlus, RefreshCw, Search } from 'lucide-svelte';
  import { Button, ErrorState } from '@media-set/core-ui';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import {
    fetchCardLibraryItems,
    mapToMovie,
    onLibraryRefresh,
    type RadarrMovie,
  } from '$lib/stores/arr';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import MediaCard from '$lib/components/media/TmdbMediaCard.svelte';
  import { post } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';

  const collectionId = $derived(page.params.id as string);
  const goBack = getBackHandler();

  let collection = $state<TMDBCollection | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let backdropLoaded = $state(false);

  // Library data
  let allMovies = $state<RadarrMovie[] | null>(null);
  let addingIds = $state<number[]>([]);
  let failedIds = $state<number[]>([]);

  async function refreshLibrary() {
    try {
      allMovies = (await fetchCardLibraryItems('movies')).map(mapToMovie);
    } catch {
      /* Keep last authoritative state. */
    }
  }

  function markFailed(tmdbId: number) {
    if (!failedIds.includes(tmdbId)) failedIds = [...failedIds, tmdbId];
  }

  function clearFailed(tmdbId: number) {
    failedIds = failedIds.filter((id) => id !== tmdbId);
  }

  function handleDownloadResult(result: SmartSearchDownloadResult) {
    if (!result?.tmdbId) return;
    if (result.success) {
      clearFailed(result.tmdbId);
    } else {
      markFailed(result.tmdbId);
    }
  }

  function openSmartSearch(movie: TMDBMovie) {
    ui.openSmartSearch(
      {
        tmdbId: String(movie.id),
        type: 'movie',
        title: movie.title,
        year: getYear(movie.release_date) || undefined,
        collectionId: collection?.id,
        collectionName: collection?.name,
      },
      {
        context: { source: 'collection', tmdbId: movie.id },
        onDownloadResult: handleDownloadResult,
      },
    );
  }

  const libraryByTmdbId = $derived.by(() => {
    const entries: Record<number, RadarrMovie> = {};
    for (const m of allMovies ?? []) {
      entries[m.tmdbId] = m;
    }
    return entries;
  });

  function libraryMovie(tmdbId: number): RadarrMovie | undefined {
    return libraryByTmdbId[tmdbId];
  }

  function isInLibrary(tmdbId: number): boolean {
    return libraryByTmdbId[tmdbId] !== undefined;
  }

  function grabFailed(tmdbId: number): boolean {
    const transfer = downloadStore.transferFor({ kind: 'movie', tmdbId });
    return transfer === 'FAILED' || (failedIds.includes(tmdbId) && !transfer);
  }

  const sortedParts = $derived.by(() => {
    if (!collection?.parts) return [];
    return [...collection.parts].sort((a, b) => {
      const aTime = a.release_date ? new Date(a.release_date).getTime() : Number.MAX_SAFE_INTEGER;
      const bTime = b.release_date ? new Date(b.release_date).getTime() : Number.MAX_SAFE_INTEGER;
      return aTime - bTime;
    });
  });

  const stats = $derived.by(() => {
    if (!collection?.parts?.length) return null;
    const parts = collection.parts;
    const inLib = parts.filter((p) => isInLibrary(p.id)).length;
    const onDisk = parts.filter((p) => libraryMovie(p.id)?.hasFile === true).length;
    const ratedParts = parts.filter((p) => p.vote_average > 0);
    const avgScore =
      ratedParts.length > 0
        ? ratedParts.reduce((acc, p) => acc + p.vote_average, 0) / ratedParts.length
        : 0;
    const years = parts
      .map((p) => Number(getYear(p.release_date)))
      .filter((y) => Number.isFinite(y) && y > 1800)
      .sort((a, b) => a - b);
    const yearSpan =
      years.length > 1 && years[0] !== years[years.length - 1]
        ? `${years[0]} – ${years[years.length - 1]}`
        : years.length > 0
          ? String(years[0])
          : 'TBA';
    return {
      total: parts.length,
      inLib,
      onDisk,
      pct: Math.round((onDisk / parts.length) * 100),
      avgScore,
      totalVotes: parts.reduce((acc, p) => acc + (p.vote_count || 0), 0),
      yearSpan,
    };
  });

  async function loadData() {
    const requestId = collectionId;
    loading = true;
    loadError = null;
    try {
      const [details, movies] = await Promise.all([
        getCollectionDetails(requestId),
        fetchCardLibraryItems('movies')
          .then((items) => items.map(mapToMovie))
          .catch(() => null),
      ]);
      if (requestId !== collectionId) return;
      collection = details;
      if (!details) {
        loadError = 'Unable to load this collection. Check your connection and try again.';
        return;
      }
      if (movies !== null) allMovies = movies;
    } catch (error) {
      if (requestId !== collectionId) return;
      console.error('Failed to load collection data:', error);
      loadError = 'Unable to load collection details. Check your connection and try again.';
      toasts.error('Unable to load collection details');
    } finally {
      if (requestId === collectionId) loading = false;
    }
  }

  $effect(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'collections_bookmark',
      title: collection?.name || 'Collection',
      backHref: '/discover',
    });
    return () => {
      pageHeader.set(null);
    };
  });

  $effect(() => {
    if (collectionId) {
      backdropLoaded = false;
      void loadData();
    }
  });

  $effect(() => onLibraryRefresh(refreshLibrary));

  async function handleAddToLibrary(movie: TMDBMovie) {
    if (allMovies === null || isInLibrary(movie.id) || addingIds.includes(movie.id)) return;
    addingIds = [...addingIds, movie.id];
    try {
      await post<CommandTicketDto>('/api/library/movies', {
        tmdb_id: movie.id,
        monitored: false,
        search_on_add: false,
      });
      toasts.success(`Added "${movie.title}" to library`);
      await refreshLibrary();
    } catch (e) {
      if (e instanceof ApiError && (e.code === 'conflict' || e.message.includes('already'))) {
        toasts.info(`"${movie.title}" is already in your library`);
      } else {
        const message = e instanceof Error ? e.message : String(e);
        toasts.error(`Failed to add: ${message}`);
      }
    } finally {
      addingIds = addingIds.filter((id) => id !== movie.id);
    }
  }

  function handleSearchClick(event: MouseEvent, movie: TMDBMovie) {
    event.preventDefault();
    event.stopPropagation();
    queueMicrotask(() => {
      clearFailed(movie.id);
      openSmartSearch(movie);
    });
  }

  function handleAddClick(event: MouseEvent, movie: TMDBMovie) {
    event.preventDefault();
    event.stopPropagation();
    void handleAddToLibrary(movie);
  }
</script>

<svelte:head>
  <title>{collection?.name ? `${collection.name} - Flasharr` : 'Collection - Flasharr'}</title>
</svelte:head>

<div class="collection-view title-view">
  {#if !loading && loadError && !collection}
    <div class="collection-error-wrap">
      <ErrorState
        title="Collection unavailable"
        message={loadError}
        showRetry
        onRetry={() => loadData()}
      />
    </div>
  {:else}
    <div class="collection-stage">
      <!-- Hero Section -->
      <header
        class="collection-hero title-stage"
        class:loading
        style="background-image: url(/images/placeholder-banner.png)"
      >
        {#if collection?.backdrop_path}
          <img
            class="backdrop-real"
            class:loaded={backdropLoaded}
            src={getBackdropUrl(collection.backdrop_path, 'original')}
            alt=""
            decoding="async"
            onload={() => (backdropLoaded = true)}
          />
        {/if}

        <div class="hero-overlay"></div>

        <div class="hero-content">
          <h1 class="collection-title">
            {#if loading}
              <div class="skeleton-title"></div>
            {:else}
              {collection?.name || 'Collection'}
            {/if}
          </h1>

          {#if stats}
            <div class="hero-stats">
              <div class="hero-stat">
                <span class="stat-label">Items</span>
                <span class="stat-value">{stats.total}</span>
              </div>
              <div class="hero-stat">
                <span class="stat-label">In library</span>
                <span class="stat-value owned">{stats.inLib}/{stats.total}</span>
              </div>
              <div class="hero-stat">
                <span class="stat-label">Average score</span>
                <span class="stat-value">{stats.avgScore ? stats.avgScore.toFixed(1) : '—'}</span>
              </div>
              {#if capabilities.has('dubbing') && collection?.id && stats.onDisk > 0}
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() =>
                    void dubbingStore.openForScope(
                      'collection',
                      `col:${collection!.id}`,
                      collection!.name || 'Collection',
                    )}
                >
                  <AudioLines size={15} aria-hidden="true" /> Dub Collection (VI)
                </Button>
              {/if}
            </div>
          {/if}
        </div>
      </header>

      <!-- Content Area -->
      <div class="collection-grid-container">
        <section class="mobile-telemetry" aria-label="Collection telemetry">
          <span>{collection?.parts.length || 0} items</span>
          {#if stats}
            <span>{stats.inLib}/{stats.total} in library</span><span>{stats.pct}% on disk</span
            ><span>{stats.yearSpan}</span><span>{stats.totalVotes.toLocaleString()} votes</span>
          {/if}
        </section>

        <div class="main-column">
          <!-- Overview -->
          <section class="overview-section">
            <h2 class="section-label cui-heading">Overview</h2>
            {#if loading}
              <div class="skeleton-text"></div>
              <div class="skeleton-text"></div>
              <div class="skeleton-text" style="width: 60%"></div>
            {:else}
              <p class="overview-text">
                {collection?.overview || 'No overview is available for this collection.'}
              </p>
            {/if}
          </section>

          <!-- Parts Grid — Search Card Layout -->
          <section class="parts-section" aria-labelledby="movies-heading" aria-busy={loading}>
            <div class="section-header">
              <h2 class="section-label cui-heading" id="movies-heading">Movies</h2>
              <span class="asset-count"
                >{collection?.parts.length || 0} movies · {stats?.yearSpan || 'TBA'}</span
              >
            </div>

            <div class="collection-cards-grid">
              {#if loading}
                {#each [1, 2, 3, 4, 5, 6] as i (i)}
                  <div class="card-skeleton"></div>
                {/each}
              {:else if !sortedParts.length}<p>
                  No movies are listed in this collection yet.
                </p>{:else}
                {#each sortedParts as movie (movie.id)}
                  {@const inLib = isInLibrary(movie.id)}
                  <div class="collection-card">
                    <MediaCard
                      id={movie.id}
                      title={movie.title}
                      posterPath={movie.poster_path}
                      backdropPath={movie.backdrop_path}
                      releaseDate={movie.release_date}
                      voteAverage={movie.vote_average}
                      overview={movie.overview}
                      libraryState={libraryMovie(movie.id)?.cardState ??
                        (allMovies === null ? undefined : null)}
                    >
                      {#snippet actions()}
                        <button
                          type="button"
                          class="collection-search-btn cui-button"
                          aria-label={`Search for ${movie.title}`}
                          onclick={(e) => handleSearchClick(e, movie)}
                        >
                          <Search size={16} aria-hidden="true" />
                          <span>Search</span>
                        </button>
                        {#if !inLib}
                          <button
                            type="button"
                            class="collection-add-btn cui-icon-button"
                            disabled={allMovies === null || addingIds.includes(movie.id)}
                            onclick={(e) => handleAddClick(e, movie)}
                            aria-busy={addingIds.includes(movie.id)}
                            aria-label={addingIds.includes(movie.id)
                              ? `Adding ${movie.title} to library`
                              : `Add ${movie.title} to library`}
                            title="Add to library"
                          >
                            {#if addingIds.includes(movie.id)}
                              <RefreshCw size={18} aria-hidden="true" />
                            {:else}
                              <ListPlus size={18} aria-hidden="true" />
                            {/if}
                          </button>
                        {/if}
                      {/snippet}
                    </MediaCard>
                    {#if grabFailed(movie.id)}
                      <div class="grab-error" role="status">
                        <span>Grab failed</span>
                        <button
                          type="button"
                          class="cui-button"
                          aria-label={`Retry search for ${movie.title}`}
                          onclick={(e) => handleSearchClick(e, movie)}>Retry</button
                        >
                      </div>
                    {/if}
                  </div>
                {/each}
              {/if}
            </div>
          </section>
        </div>

        <aside class="sidebar-column">
          <div class="telemetry-panel glass-panel">
            <h2 class="section-badge">Collection status</h2>
            <div class="telemetry-rows">
              <div class="telemetry-row">
                <span class="tel-label">Collection ID</span>
                <span class="tel-value">#{collectionId}</span>
              </div>
              {#if stats}
                <div class="telemetry-row">
                  <span class="tel-label">On disk</span><span class="tel-value"
                    >{stats.onDisk}/{stats.total} ({stats.pct}%)</span
                  >
                </div>
                <div class="telemetry-row">
                  <span class="tel-label">In library</span>
                  <span
                    class="tel-value"
                    class:terminal-green={stats.inLib === stats.total}
                    class:terminal-amber={stats.inLib > 0 && stats.inLib < stats.total}
                    class:terminal-red={stats.inLib === 0}
                  >
                    {stats.inLib === stats.total ? 'Complete' : `${stats.inLib}/${stats.total}`}
                  </span>
                </div>
                <div class="telemetry-row">
                  <span class="tel-label">Votes</span>
                  <span class="tel-value">{stats.totalVotes.toLocaleString()}</span>
                </div>
              {/if}
            </div>
            {#if stats}<progress
                aria-label="Collection completion on disk"
                max={stats.total}
                value={stats.onDisk}>{stats.pct}%</progress
              >{/if}
          </div>

          <div class="action-panel">
            <a class="tactical-btn cui-button" href={resolve('/discover')} onclick={goBack}
              ><ArrowLeft size={16} aria-hidden="true" /> Back to Discover</a
            >
          </div>
        </aside>
      </div>
    </div>
  {/if}
</div>

<style>
  .collection-error-wrap {
    max-width: 680px;
    margin: var(--cui-space-xl) auto;
    padding-inline: var(--cui-screen-margin);
  }

  .collection-hero {
    min-height: clamp(340px, 44dvh, 460px);
  }
  .collection-hero .hero-content {
    display: block;
  }
  .collection-hero .hero-stats {
    flex-wrap: wrap;
    align-items: center;
  }
  .hero-stats {
    display: flex;
    gap: var(--cui-space-md) var(--cui-space-xl);
    margin-top: var(--cui-space-lg);
  }
  .hero-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .stat-label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  .stat-value {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-2xl);
    font-weight: 700;
    color: var(--cui-primary);
  }
  .stat-value.owned {
    color: var(--cui-success);
  }

  /* Content grid. */
  .collection-grid-container {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    gap: var(--cui-space-xl);
    padding-top: var(--cui-space-md);
    position: relative;
    z-index: 3;
  }
  .mobile-telemetry {
    display: none;
  }
  .main-column {
    display: flex;
    flex-direction: column;
    gap: var(--cui-row-spacing, var(--cui-space-xl));
    min-width: 0;
  }
  .parts-section {
    margin-bottom: 0;
  }
  .section-header {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--cui-space-md);
    margin-bottom: var(--cui-space-md);
  }
  .section-header .section-label {
    margin-bottom: 0;
  }
  .asset-count {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .collection-cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 172px), 1fr));
    gap: var(--cui-space-md);
    width: 100%;
  }
  .collection-card {
    min-width: 0;
  }
  .collection-search-btn,
  .collection-add-btn {
    background: var(--cui-glass-heavy);
    min-height: 36px;
  }
  @media (pointer: coarse) {
    .collection-search-btn,
    .collection-add-btn {
      min-height: var(--cui-touch-min);
    }
  }
  .collection-search-btn {
    padding-inline: var(--cui-space-xs);
    font-size: var(--cui-text-xs);
  }
  .grab-error {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding-top: var(--cui-space-xs);
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }
  .sidebar-column {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    min-width: 0;
  }
  .telemetry-panel {
    padding: var(--cui-space-lg);
  }
  .section-badge {
    font: 700 var(--cui-text-base)/1.3 var(--cui-font-heading);
    color: var(--cui-text-primary);
    margin: 0 0 var(--cui-space-sm);
  }
  .telemetry-rows {
    display: flex;
    flex-direction: column;
  }
  .telemetry-row {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) 0;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 55%, transparent);
  }
  .telemetry-row:last-of-type {
    border-bottom: none;
  }
  .tel-label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-tertiary);
  }
  .tel-value {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
  }
  .terminal-green {
    color: var(--cui-success);
  }
  .terminal-amber {
    color: var(--cui-warning);
  }
  .terminal-red {
    color: var(--cui-danger);
  }
  .telemetry-panel progress {
    width: 100%;
    height: 4px;
    margin-top: var(--cui-space-sm);
    accent-color: var(--cui-primary);
  }
  .tactical-btn {
    width: 100%;
  }

  /* Skeletons. */
  .skeleton-title {
    width: 60%;
    height: 3rem;
    background: var(--cui-surface-2);
    border-radius: var(--cui-radius-sm);
    animation: shimmer 2s infinite linear;
  }
  .skeleton-text {
    width: 100%;
    height: 1rem;
    background: var(--cui-surface-2);
    border-radius: var(--cui-radius-sm);
    margin-bottom: var(--cui-space-sm);
    animation: shimmer 2s infinite linear;
  }
  .card-skeleton {
    aspect-ratio: 2/3;
    background: var(--cui-surface-2);
    border-radius: var(--cui-radius-card);
    animation: shimmer 2s infinite linear;
  }
  @keyframes shimmer {
    0% {
      opacity: 0.6;
    }
    50% {
      opacity: 1;
    }
    to {
      opacity: 0.6;
    }
  }

  @media (max-width: 1024px) {
    .collection-grid-container {
      grid-template-columns: minmax(0, 1fr);
    }
    .sidebar-column {
      display: none;
    }
    .mobile-telemetry {
      display: flex;
      flex-wrap: wrap;
      gap: var(--cui-space-sm);
      color: var(--cui-text-secondary);
      font: 500 var(--cui-text-xs)/1.5 var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
    }
  }
  @media (max-width: 768px) {
    .collection-grid-container {
      gap: var(--cui-space-md);
    }
    .collection-cards-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
    .collection-hero {
      min-height: 280px;
    }
    .hero-stats {
      gap: var(--cui-space-lg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton-title,
    .skeleton-text,
    .card-skeleton {
      animation: none;
      transition: none;
    }
  }
</style>
