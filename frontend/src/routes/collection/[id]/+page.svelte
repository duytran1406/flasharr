<script lang="ts">
  import { page } from '$app/state';
  import { resolve } from '$app/paths';
  import {
    getCollectionDetails,
    getPosterUrl,
    getBackdropUrl,
    getYear,
    type TMDBCollection,
    type TMDBMovie,
  } from '$lib/services/tmdb';
  import { toasts } from '$lib/stores/toasts';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui, type SmartSearchDownloadResult } from '$lib/stores/ui.svelte';
  import { animeFly } from '$lib/animations';
  import { Button, Badge } from '@media-set/core-ui';
  import { fetchAllMovies, type RadarrMovie } from '$lib/stores/arr';
  import { onDownloadEvent } from '$lib/stores/downloads.svelte';
  import { get, post } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { AcquisitionPage } from '$lib/api/generated/AcquisitionPage';
  import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';

  type LibraryStatus = 'blue' | 'yellow' | 'red' | 'green' | 'purple' | 'gray';

  const collectionId = $derived(page.params.id as string);

  let collection = $state<TMDBCollection | null>(null);
  let loading = $state(true);
  let backdropLoaded = $state(false);

  // Library data
  let allMovies = $state<RadarrMovie[]>([]);
  let addingIds = $state<Set<number>>(new Set());
  /** Parts with an active (not yet completed) download. */
  let downloadingIds = $state<Set<number>>(new Set());
  /** Parts whose last smart-search download attempt failed. */
  let failedIds = $state<Set<number>>(new Set());

  /**
   * Re-check whether collection parts have active download tasks.
   *
   * v2 has no tmdb_id filter on acquisitions and AcquisitionDto carries no media ids.
   * We fetch all active acquisitions (up to 200) and mark parts whose title appears
   * case-insensitively inside any acquisition title. This is an approximation;
   * false positives possible for common titles like "The Movie".
   */
  async function refreshDownloadState() {
    try {
      const page = await get<AcquisitionPage>('/api/acquisitions', {
        query: {
          state: 'queued,resolving,downloading,placing,importing',
          limit: 200,
        },
      });

      const activeTmdbIds = new Set(
        page.items.map((a) => a.tmdb_id).filter((id): id is number => id != null && id > 0),
      );
      const activeTitles = page.items.map((a) => a.title.toLowerCase());

      if (!collection?.parts?.length) return;

      const matched: number[] = [];
      for (const part of collection.parts) {
        const partTitleLower = part.title.toLowerCase();
        const hasActiveDownload =
          activeTmdbIds.has(part.id) ||
          activeTitles.some((title) => title.includes(partTitleLower));
        if (hasActiveDownload) matched.push(part.id);
      }
      if (matched.length > 0) {
        downloadingIds = new Set([...downloadingIds, ...matched]);
      }
    } catch {
      // Best-effort
    }
  }

  async function refreshAllDownloadStates() {
    await refreshDownloadState();
  }

  function markDownloading(tmdbId: number) {
    downloadingIds = new Set([...downloadingIds, tmdbId]);
    failedIds = new Set([...failedIds].filter((id) => id !== tmdbId));
  }

  function markFailed(tmdbId: number) {
    failedIds = new Set([...failedIds, tmdbId]);
    downloadingIds = new Set([...downloadingIds].filter((id) => id !== tmdbId));
  }

  function clearFailed(tmdbId: number) {
    failedIds = new Set([...failedIds].filter((id) => id !== tmdbId));
  }

  function handleDownloadResult(result: SmartSearchDownloadResult) {
    if (!result?.tmdbId) return;
    if (result.success) {
      markDownloading(result.tmdbId);
      refreshDownloadState();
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

  function isDownloading(tmdbId: number): boolean {
    return downloadingIds.has(tmdbId);
  }

  function isFailed(tmdbId: number): boolean {
    return failedIds.has(tmdbId);
  }

  function isNotInLibrary(tmdbId: number): boolean {
    return libraryMovie(tmdbId) === undefined;
  }

  function libraryStatus(tmdbId: number, releaseDate?: string): LibraryStatus {
    if (isDownloading(tmdbId)) return 'purple';
    if (isFailed(tmdbId)) return 'red';
    const movie = libraryMovie(tmdbId);
    if (!movie) return 'gray';
    const unreleased = releaseDate ? new Date(releaseDate).getTime() > Date.now() : false;
    const monitored = movie.monitored === true;
    const hasFile = movie.hasFile === true;
    if (monitored && unreleased) return 'blue';
    if (!hasFile && !monitored) return 'yellow';
    if (!hasFile && monitored) return 'red';
    if (hasFile && monitored) return 'green';
    return 'yellow';
  }

  function hasKnownStatus(tmdbId: number): boolean {
    return (
      isDownloading(tmdbId) ||
      isFailed(tmdbId) ||
      isNotInLibrary(tmdbId) ||
      libraryMovie(tmdbId) !== undefined
    );
  }

  function statusColor(status: LibraryStatus): string {
    switch (status) {
      case 'blue':
        return 'var(--cui-primary)';
      case 'yellow':
        return 'var(--cui-gold)';
      case 'red':
        return 'var(--cui-danger)';
      case 'green':
        return 'var(--cui-secondary)';
      case 'purple':
        return 'var(--cui-accent)';
      default:
        return 'var(--cui-text-tertiary)';
    }
  }

  function statusLabel(status: LibraryStatus): string {
    switch (status) {
      case 'blue':
        return 'MONITORED · UNRELEASED';
      case 'yellow':
        return 'MISSING · UNMONITORED';
      case 'red':
        return 'MISSING · MONITORED';
      case 'green':
        return 'DOWNLOADED · MONITORED';
      case 'purple':
        return 'DOWNLOADING';
      default:
        return 'NOT IN LIBRARY';
    }
  }

  function libraryStatusColor(tmdbId: number, releaseDate?: string): string {
    return statusColor(libraryStatus(tmdbId, releaseDate));
  }

  function libraryStatusLabel(tmdbId: number, releaseDate?: string): string {
    return statusLabel(libraryStatus(tmdbId, releaseDate));
  }

  function showStatusBar(tmdbId: number): boolean {
    return hasKnownStatus(tmdbId);
  }

  // Derived reactive Set — Svelte tracks this properly so UI updates instantly
  let libraryTmdbIds = $derived(new Set(allMovies.map((m) => m.tmdbId)));
  let libraryByTmdbId = $derived(new Map(allMovies.map((m) => [m.tmdbId, m])));

  function libraryMovie(tmdbId: number): RadarrMovie | undefined {
    return libraryByTmdbId.get(tmdbId);
  }

  function isInLibrary(tmdbId: number): boolean {
    return libraryTmdbIds.has(tmdbId);
  }

  async function loadData() {
    loading = true;
    try {
      const [details, movies] = await Promise.all([
        getCollectionDetails(collectionId),
        fetchAllMovies(),
      ]);
      collection = details;
      allMovies = movies;
      await refreshAllDownloadStates();
    } catch (error) {
      console.error('Failed to load collection data:', error);
      toasts.error('Failed to load collection intelligence brief');
    } finally {
      loading = false;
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

  // Live download state for the parts of this collection
  $effect(() => {
    const offUpdated = onDownloadEvent('TASK_UPDATED', (event) => {
      const task = (event.detail ?? {}) as unknown as Record<string, unknown>;
      const tmdbId = Number(task.tmdb_id ?? task.tmdbId);
      if (!tmdbId || !collection?.parts?.some((p) => p.id === tmdbId)) return;
      const state = String(task.state || '').toUpperCase();
      if (state && state !== 'COMPLETED') markDownloading(tmdbId);
      void refreshDownloadState();
    });
    const offCompleted = onDownloadEvent('TASK_COMPLETED', (event) => {
      const task = (event.detail ?? {}) as unknown as Record<string, unknown>;
      const tmdbId = Number(task.tmdb_id ?? task.tmdbId);
      if (!tmdbId || !collection?.parts?.some((p) => p.id === tmdbId)) return;
      downloadingIds = new Set([...downloadingIds].filter((id) => id !== tmdbId));
      clearFailed(tmdbId);
      void refreshDownloadState();
      void loadData();
    });
    return () => {
      offUpdated();
      offCompleted();
    };
  });

  let stats = $derived.by(() => {
    if (!collection?.parts) return null;
    const parts = collection.parts;
    const ownedCount = parts.filter((p) => libraryTmdbIds.has(p.id)).length;
    return {
      total_parts: parts.length,
      owned: ownedCount,
      avg_score: parts.reduce((acc, p) => acc + p.vote_average, 0) / parts.length,
      total_votes: parts.reduce((acc, p) => acc + p.vote_count, 0),
    };
  });

  async function handleAddToLibrary(movie: TMDBMovie) {
    if (addingIds.has(movie.id)) return;
    addingIds = new Set([...addingIds, movie.id]);
    try {
      const ticket = await post<CommandTicketDto>('/api/library/movies', {
        tmdb_id: movie.id,
      });
      toasts.success(`"${movie.title}" added to Radarr library`);
      allMovies = [
        ...allMovies,
        {
          id: Number(ticket.id),
          title: movie.title,
          tmdbId: movie.id,
        } as RadarrMovie,
      ];
    } catch (e) {
      if (e instanceof ApiError && (e.code === 'conflict' || e.message.includes('already'))) {
        toasts.info(`"${movie.title}" is already in your Radarr library`);
      } else {
        const message = e instanceof Error ? e.message : String(e);
        toasts.error(`Failed to add: ${message}`);
      }
    } finally {
      addingIds = new Set([...addingIds].filter((id) => id !== movie.id));
    }
  }

  function handleSearchClick(event: MouseEvent, movie: TMDBMovie) {
    event.preventDefault();
    event.stopPropagation();
    // Defer so the click does not reach the freshly opened modal
    queueMicrotask(() => {
      clearFailed(movie.id);
      openSmartSearch(movie);
    });
  }

  function handleAddClick(event: MouseEvent, movie: TMDBMovie) {
    event.preventDefault();
    event.stopPropagation();
    handleAddToLibrary(movie);
  }
</script>

<svelte:head>
  <title>{collection?.name ? `${collection.name} - Flasharr` : 'Collection - Flasharr'}</title>
</svelte:head>

<div class="collection-view">
  <div class="view-container">
    <button class="detail-back" type="button" onclick={() => window.history.back()}>
      <span class="material-icons" aria-hidden="true">arrow_back</span>
      Back
    </button>

    <!-- Hero Section -->
    <header
      class="collection-hero"
      class:loading
      style="background-image: url(/images/placeholder-banner.png)"
    >
      {#if collection?.backdrop_path}
        <div
          class="backdrop-real"
          class:loaded={backdropLoaded}
          style={`background-image: url(${getBackdropUrl(collection.backdrop_path, 'original')})`}
        ></div>
        <img
          src={getBackdropUrl(collection.backdrop_path, 'original')}
          alt=""
          class="hidden-loader"
          onload={() => (backdropLoaded = true)}
        />
      {/if}

      <div class="hero-overlay"></div>

      <div class="hero-content">
        <h1 class="collection-title">
          {#if loading}
            <div class="skeleton-title"></div>
          {:else}
            {collection?.name || 'Unknown Sequence'}
          {/if}
        </h1>

        {#if stats}
          <div class="hero-stats">
            <div class="hero-stat">
              <span class="stat-label">TOTAL_ITEMS</span>
              <span class="stat-value">{stats.total_parts}</span>
            </div>
            <div class="hero-stat">
              <span class="stat-label">IN_LIBRARY</span>
              <span class="stat-value owned">{stats.owned}/{stats.total_parts}</span>
            </div>
            <div class="hero-stat">
              <span class="stat-label">AVG_SCORE</span>
              <span class="stat-value">{stats.avg_score.toFixed(1)}</span>
            </div>
          </div>
        {/if}
      </div>
    </header>

    <!-- Content Area -->
    <div class="collection-grid-container">
      <section class="mobile-telemetry" aria-label="Collection telemetry">
        <span>{collection?.parts.length || 0} items</span>
        {#if stats}
          <span>{stats.owned}/{stats.total_parts} in library</span>
        {/if}
      </section>

      <div class="main-column">
        <!-- Overview -->
        <section class="overview-section glass-panel">
          <div class="section-badge-wrapper"><Badge variant="success">BRIEFING</Badge></div>
          <h3 class="section-label">Operational Overview</h3>
          {#if loading}
            <div class="skeleton-text"></div>
            <div class="skeleton-text"></div>
            <div class="skeleton-text" style="width: 60%"></div>
          {:else}
            <p class="overview-text">
              {collection?.overview || 'No intelligence report found for this collection fragment.'}
            </p>
          {/if}
        </section>

        <!-- Parts Grid: Search Card Layout -->
        <section class="parts-section">
          <div class="section-header">
            <h3 class="section-label">Asset Sequence</h3>
            <span class="asset-count">{collection?.parts.length || 0} ITEMS DETECTED</span>
          </div>

          <div class="collection-cards-grid">
            {#if loading}
              {#each [1, 2, 3, 4, 5, 6] as idx (idx)}
                <div class="card-skeleton"></div>
              {/each}
            {:else if collection?.parts}
              {#each [...collection.parts].sort((a, b) => new Date(a.release_date || 0).getTime() - new Date(b.release_date || 0).getTime()) as movie (movie.id)}
                <article
                  class="col-card"
                  class:owned={isInLibrary(movie.id)}
                  in:animeFly={{ y: 20, delay: 100 }}
                >
                  <div class="col-card-inner">
                    {#if showStatusBar(movie.id)}
                      <div
                        class="library-status-bar"
                        style={`background:${libraryStatusColor(movie.id, movie.release_date)}`}
                        title={libraryStatusLabel(movie.id, movie.release_date)}
                      ></div>
                    {/if}
                    <img
                      src={movie.poster_path
                        ? getPosterUrl(movie.poster_path, 'w342')
                        : '/images/placeholder-poster.svg'}
                      alt={movie.title}
                      loading="lazy"
                    />
                    <div class="card-shine"></div>

                    <!-- Year Badge (Top Right) -->
                    {#if movie.release_date}
                      <div class="year-badge-wrapper">
                        <Badge
                          text={getYear(movie.release_date)?.toString()}
                          variant="default"
                          size="xs"
                          noDot
                        />
                      </div>
                    {/if}

                    <!-- Card Overlay -->
                    <div class="card-overlay">
                      <div class="overlay-top">
                        <h3 class="card-title">
                          <a href={resolve('/movie/[id]', { id: String(movie.id) })}
                            >{movie.title}</a
                          >
                        </h3>
                        <div class="card-meta">
                          {#if movie.vote_average > 0}
                            <span class="meta-rating">
                              <span class="material-icons star-icon" aria-hidden="true">star</span>
                              {movie.vote_average.toFixed(1)}
                            </span>
                          {/if}
                        </div>
                      </div>

                      <div class="overlay-bottom">
                        <div class="card-actions">
                          <button
                            type="button"
                            class="collection-search-btn"
                            onclick={(e) => handleSearchClick(e, movie)}
                          >
                            <span class="material-icons" style="font-size: 14px;" aria-hidden="true"
                              >manage_search</span
                            >
                            Search
                          </button>
                          {#if !libraryTmdbIds.has(movie.id)}
                            <Button
                              size="sm"
                              variant="ghost"
                              icon={addingIds.has(movie.id) ? 'sync' : 'library_add'}
                              disabled={addingIds.has(movie.id)}
                              onclick={(e: MouseEvent) => handleAddClick(e, movie)}
                              aria-label={`Add ${movie.title} to library`}
                              title="Add to Radarr"
                            ></Button>
                          {/if}
                        </div>
                      </div>
                    </div>
                  </div>
                </article>
              {/each}
            {/if}
          </div>
        </section>
      </div>

      <aside class="sidebar-column">
        <div class="telemetry-panel glass-panel">
          <div class="section-badge">TELEMETRY</div>
          <div class="telemetry-rows">
            <div class="telemetry-row">
              <span class="tel-label">OBJECT_ID</span>
              <span class="tel-value">#{collectionId}</span>
            </div>
            <div class="telemetry-row">
              <span class="tel-label">ACCESS_LEVEL</span>
              <span class="tel-value terminal-green">COMMANDER</span>
            </div>
            {#if stats}
              <div class="telemetry-row">
                <span class="tel-label">LIBRARY_STATUS</span>
                <span
                  class="tel-value"
                  class:terminal-green={stats.owned === stats.total_parts}
                  class:terminal-amber={stats.owned > 0 && stats.owned < stats.total_parts}
                  class:terminal-red={stats.owned === 0}
                >
                  {stats.owned === stats.total_parts
                    ? 'COMPLETE'
                    : `${stats.owned}/${stats.total_parts}`}
                </span>
              </div>
              <div class="telemetry-row">
                <span class="tel-label">TOTAL_VOTES</span>
                <span class="tel-value">{stats.total_votes.toLocaleString()}</span>
              </div>
            {/if}
          </div>

          <div class="holographic-wave"></div>
        </div>

        <div class="action-panel glass-panel">
          <Button
            variant="ghost"
            icon="arrow_back"
            width="100%"
            onclick={() => window.history.back()}
          >
            Back to Previous
          </Button>
        </div>
      </aside>
    </div>
  </div>
</div>

<style>
  .collection-view {
    width: 100%;
    min-height: calc(100dvh - 80px);
    background: var(--cui-surface-1);
    color: var(--cui-text-primary);
    padding-bottom: max(5rem, env(safe-area-inset-bottom));
  }
  .detail-back {
    position: relative;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: var(--cui-touch-min);
    margin: 0.75rem 4rem -3.75rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    background: var(--cui-glass);
    color: var(--cui-text-primary);
    font: 700 0.75rem var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .detail-back:hover,
  .detail-back:focus-visible {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }
  .detail-back .material-icons {
    font-size: 1rem;
  }
  .view-container {
    max-width: 1440px;
    margin: 0 auto;
  }
  .collection-hero {
    height: 500px;
    position: relative;
    background-size: cover;
    background-position: center 20%;
    display: flex;
    align-items: flex-end;
    padding: 3rem 4rem;
    overflow: hidden;
  }
  .backdrop-real {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center 25%;
    opacity: 0;
    transition: opacity 1s cubic-bezier(0.4, 0, 0.2, 1);
    transform: scale(1.05);
    animation: slowZoom 30s linear infinite alternate;
  }
  .backdrop-real.loaded {
    opacity: 0.7;
  }
  @keyframes slowZoom {
    0% {
      transform: scale(1.05);
    }
    to {
      transform: scale(1.15);
    }
  }
  .hero-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--cui-surface-1) 40%, transparent),
      color-mix(in srgb, var(--cui-surface-1) 82%, transparent),
      var(--cui-surface-1)
    );
    z-index: 1;
  }
  .hero-content {
    position: relative;
    z-index: 2;
    width: 100%;
  }
  .collection-title {
    font-size: clamp(1.6rem, 4.5vw, 3rem);
    font-weight: 900;
    margin: 0;
    text-transform: uppercase;
    letter-spacing: -0.02em;
    line-height: 1.02;
    color: var(--cui-text-primary);
    text-shadow: 0 2px 14px color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
  }
  .hero-stats {
    display: flex;
    gap: 3rem;
    margin-top: 2rem;
  }
  .hero-stat {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .stat-label {
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 900;
    color: var(--cui-text-tertiary);
    letter-spacing: 0.2em;
  }
  .stat-value {
    font-size: 1.5rem;
    font-weight: 900;
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .stat-value.owned {
    color: var(--cui-secondary);
    text-shadow: 0 0 12px color-mix(in srgb, var(--cui-secondary) 30%, transparent);
  }
  .collection-grid-container {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    gap: 2rem;
    padding: 0 4rem;
    margin-top: -2rem;
    position: relative;
    z-index: 3;
  }
  .mobile-telemetry {
    display: none;
  }
  .main-column {
    display: flex;
    flex-direction: column;
    gap: 3rem;
    min-width: 0;
  }
  .glass-panel {
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    padding: 2rem;
    position: relative;
  }
  .section-badge-wrapper {
    position: absolute;
    top: -12px;
    right: 2rem;
  }
  .section-badge {
    position: absolute;
    top: -12px;
    right: 2rem;
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 900;
    color: var(--cui-primary);
    background: var(--cui-surface-2);
    padding: 0.25rem 0.75rem;
    letter-spacing: 0.15em;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
  }
  .holographic-wave {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    height: 2px;
    background: linear-gradient(90deg, transparent, var(--cui-primary), transparent);
    opacity: 0.35;
  }
  .section-label {
    font-family: var(--cui-font-mono);
    font-size: 0.75rem;
    font-weight: 900;
    color: var(--cui-primary);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    margin-bottom: 1.5rem;
    display: flex;
    align-items: center;
    gap: 1rem;
  }
  .section-label::after {
    content: '';
    flex: 1;
    height: 1px;
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-primary) 24%, transparent),
      transparent
    );
  }
  .overview-text {
    font-size: 1rem;
    line-height: 1.8;
    color: var(--cui-text-secondary);
    max-width: 68ch;
  }
  .parts-section {
    margin-bottom: 2rem;
  }
  .section-header {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    margin-bottom: 2rem;
  }
  .asset-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.65rem;
    font-weight: 900;
    color: var(--cui-text-tertiary);
    letter-spacing: 0.1em;
  }
  .collection-cards-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 1rem;
    width: 100%;
    max-width: 100%;
  }
  @media (min-width: 1400px) {
    .collection-cards-grid {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }
  .col-card {
    position: relative;
    aspect-ratio: 2/3;
    width: 100%;
    transition: transform var(--cui-duration-slow) cubic-bezier(0.25, 1, 0.5, 1);
    z-index: 1;
  }
  .col-card:hover {
    transform: scale(1.03) translateY(-4px);
    z-index: 10;
  }
  .col-card-inner {
    position: relative;
    width: 100%;
    height: 100%;
    border-radius: var(--cui-radius-md);
    overflow: hidden;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    transition:
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
  }
  .col-card:hover .col-card-inner {
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    box-shadow: var(--cui-shadow-glass-hover);
  }
  .col-card.owned .col-card-inner {
    border-color: color-mix(in srgb, var(--cui-secondary) 22%, var(--cui-glass-border));
  }
  .col-card.owned:hover .col-card-inner {
    border-color: color-mix(in srgb, var(--cui-secondary) 50%, var(--cui-glass-border));
    box-shadow: 0 20px 50px -10px color-mix(in srgb, var(--cui-secondary) 22%, transparent);
  }
  .col-card-inner img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 0.6s ease;
  }
  .col-card:hover img {
    transform: scale(1.08);
  }
  .library-status-bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 3px;
    z-index: 3;
    overflow: visible;
  }
  .library-status-bar::after {
    content: '';
    position: absolute;
    inset: -2px 0 0;
    background: inherit;
    opacity: 0.55;
    filter: blur(6px);
    z-index: -1;
  }
  .col-card:hover .library-status-bar::after {
    opacity: 0.85;
  }
  .card-shine {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      135deg,
      transparent 0%,
      var(--cui-surface-hover) 50%,
      transparent 100%
    );
    transform: translate(-100%);
    transition: transform 0.6s ease;
    z-index: 1;
  }
  .col-card:hover .card-shine {
    transform: translate(100%);
  }
  .year-badge-wrapper {
    position: absolute;
    top: 0.75rem;
    right: 0.75rem;
    z-index: 5;
  }
  .card-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 1.25rem;
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-surface-0) 96%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 68%, transparent) 42%,
      transparent 100%
    );
    z-index: 2;
    transition: background var(--cui-duration-base) var(--cui-ease-standard);
  }
  .col-card:hover .card-overlay {
    background: linear-gradient(
      to top,
      var(--cui-surface-0),
      color-mix(in srgb, var(--cui-surface-0) 82%, transparent) 60%
    );
  }
  .overlay-top {
    transform: translateY(0);
    transition: transform 0.4s ease;
  }
  .col-card:hover .overlay-top {
    transform: translateY(-6px);
  }
  .card-title {
    margin: 0 0 0.4rem;
    font-size: 1rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .card-title a {
    color: inherit;
    text-decoration: none;
  }
  .card-title a:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }
  .card-meta {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    font-size: 0.8rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    margin-bottom: 0.5rem;
  }
  .meta-rating {
    display: flex;
    align-items: center;
    gap: 3px;
  }
  .star-icon {
    font-size: 0.75rem;
    vertical-align: middle;
    color: var(--cui-gold);
  }
  .overlay-bottom {
    max-height: 120px;
    opacity: 1;
    overflow: visible;
    margin-top: 0.5rem;
  }
  @media (max-width: 768px) {
    .collection-grid-container {
      grid-template-columns: minmax(0, 1fr);
      gap: 1rem;
    }
    .sidebar-column,
    .telemetry-panel {
      display: none;
    }
    .collection-cards-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.85rem;
    }
  }
  .card-actions {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    pointer-events: auto;
  }
  .collection-search-btn {
    flex: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-height: 34px;
    padding: 0.45rem 0.8rem;
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-primary);
    background: var(--cui-glass-heavy);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    cursor: pointer;
    pointer-events: auto;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .collection-search-btn:hover,
  .collection-search-btn:focus-visible {
    color: var(--cui-text-primary);
    border-color: var(--cui-primary);
    box-shadow: var(--cui-glow-primary);
  }
  .collection-search-btn:active {
    transform: translateY(1px);
  }
  .card-actions :global(.flasharr-btn) {
    pointer-events: auto !important;
  }
  .sidebar-column {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }
  .telemetry-rows {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .telemetry-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding-bottom: 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .tel-label {
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }
  .tel-value {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .terminal-green {
    color: var(--cui-secondary);
    text-shadow: 0 0 10px color-mix(in srgb, var(--cui-secondary) 28%, transparent);
  }
  .terminal-amber {
    color: var(--cui-gold);
    text-shadow: 0 0 10px color-mix(in srgb, var(--cui-gold) 28%, transparent);
  }
  .terminal-red {
    color: var(--cui-danger);
    text-shadow: 0 0 10px color-mix(in srgb, var(--cui-danger) 28%, transparent);
  }
  .action-panel {
    padding: 1.5rem;
  }
  .skeleton-title {
    width: 60%;
    height: 4rem;
    background: var(--cui-surface-hover);
    border-radius: var(--cui-radius-md);
    animation: shimmer 2s infinite linear;
  }
  .skeleton-text {
    width: 100%;
    height: 1rem;
    background: var(--cui-surface-hover);
    margin-bottom: 0.75rem;
    border-radius: var(--cui-radius-md);
    animation: shimmer 2s infinite linear;
  }
  .card-skeleton {
    aspect-ratio: 2/3;
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    animation: shimmer 2s infinite linear;
  }
  @keyframes shimmer {
    0% {
      opacity: 0.5;
    }
    50% {
      opacity: 0.8;
    }
    to {
      opacity: 0.5;
    }
  }
  .hidden-loader {
    display: none;
  }
  @media (max-width: 1024px) {
    .collection-grid-container {
      grid-template-columns: minmax(0, 1fr);
      padding: 0 2rem;
    }
    .collection-hero {
      padding: 3rem 2rem;
    }
    .collection-title {
      font-size: 3rem;
    }
  }
  @media (max-width: 768px) {
    .detail-back {
      margin: 0.5rem 1rem -2.75rem;
    }
    .collection-hero {
      height: auto;
      min-height: 300px;
      padding: 5rem 1rem 2rem;
    }
    .collection-grid-container {
      padding: 0 1rem;
      margin-top: -1rem;
      gap: 1rem;
    }
    .sidebar-column {
      display: none;
    }
    .mobile-telemetry {
      display: flex;
      grid-column: 1;
      gap: 0.75rem;
      flex-wrap: wrap;
      padding: 0.7rem 0.8rem;
      border: 1px solid var(--cui-glass-border);
      background: var(--cui-glass-heavy);
      font: 700 0.7rem var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      color: var(--cui-text-secondary);
      text-transform: uppercase;
      letter-spacing: 0.06em;
    }
    .glass-panel {
      padding: 1.25rem;
    }
    .section-header {
      align-items: flex-start;
      gap: 0.75rem;
      flex-wrap: wrap;
      margin-bottom: 1rem;
    }
    .asset-count {
      white-space: normal;
    }
    .card-actions {
      gap: 0.35rem;
    }
    .card-actions :global(.flasharr-btn) {
      min-height: var(--cui-touch-min);
    }
    .hero-stats {
      gap: 1.5rem;
    }
    .stat-value {
      font-size: 1.2rem;
    }
    .collection-cards-grid {
      grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
      gap: 1rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    *,
    *::before,
    *::after {
      animation-duration: 0.01ms !important;
      animation-iteration-count: 1 !important;
      transition-duration: 0.01ms !important;
      scroll-behavior: auto !important;
    }
  }
</style>
