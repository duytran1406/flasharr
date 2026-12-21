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
  import { Check, HardDrive, Library, ListPlus, RefreshCw, Search, Star } from 'lucide-svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { ErrorState } from '@media-set/core-ui';
  import { fetchAllMovies, type RadarrMovie } from '$lib/stores/arr';
  import { onDownloadEvent } from '$lib/stores/downloads.svelte';
  import { get, post } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { AcquisitionPage } from '$lib/api/generated/AcquisitionPage';
  import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';

  type PartStatusKind = 'owned' | 'downloading' | 'failed' | 'unreleased' | 'missing' | 'untracked';

  const collectionId = $derived(page.params.id as string);

  let collection = $state<TMDBCollection | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let backdropLoaded = $state(false);

  // Library data
  let allMovies = $state<RadarrMovie[]>([]);
  let addingIds = $state<number[]>([]);
  let downloadingIds = $state<number[]>([]);
  let failedIds = $state<number[]>([]);

  async function refreshDownloadState() {
    try {
      const result = await get<AcquisitionPage>('/api/acquisitions', {
        query: {
          state: 'queued,resolving,downloading,placing,importing',
          limit: 200,
        },
      });

      const activeTmdbIds = new Set(
        result.items.map((a) => a.tmdb_id).filter((id): id is number => id != null && id > 0),
      );
      const activeTitles = result.items.map((a) => a.title.toLowerCase());

      if (!collection?.parts?.length) return;

      const matched = new SvelteSet(downloadingIds);
      for (const part of collection.parts) {
        const partTitleLower = part.title.toLowerCase();
        const hasActiveDownload =
          activeTmdbIds.has(part.id) ||
          activeTitles.some((title) => title.includes(partTitleLower));
        if (hasActiveDownload) matched.add(part.id);
      }
      downloadingIds = [...matched];
    } catch {
      // Best-effort refresh
    }
  }

  function markDownloading(tmdbId: number) {
    if (!downloadingIds.includes(tmdbId)) {
      downloadingIds = [...downloadingIds, tmdbId];
    }
    failedIds = failedIds.filter((id) => id !== tmdbId);
  }

  function markFailed(tmdbId: number) {
    if (!failedIds.includes(tmdbId)) {
      failedIds = [...failedIds, tmdbId];
    }
    downloadingIds = downloadingIds.filter((id) => id !== tmdbId);
  }

  function clearFailed(tmdbId: number) {
    failedIds = failedIds.filter((id) => id !== tmdbId);
  }

  function handleDownloadResult(result: SmartSearchDownloadResult) {
    if (!result?.tmdbId) return;
    if (result.success) {
      markDownloading(result.tmdbId);
      void refreshDownloadState();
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
    for (const m of allMovies) {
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

  function partStatus(movie: TMDBMovie): { kind: PartStatusKind; label: string } {
    if (downloadingIds.includes(movie.id)) return { kind: 'downloading', label: 'Downloading' };
    if (failedIds.includes(movie.id)) return { kind: 'failed', label: 'Failed' };
    const managed = libraryMovie(movie.id);
    const unreleased = movie.release_date
      ? new Date(movie.release_date).getTime() > Date.now()
      : false;
    if (!managed) {
      return unreleased
        ? { kind: 'unreleased', label: 'Upcoming' }
        : { kind: 'untracked', label: 'Not in Library' };
    }
    if (managed.hasFile) return { kind: 'owned', label: 'On Disk' };
    if (unreleased) return { kind: 'unreleased', label: 'Upcoming' };
    return { kind: 'missing', label: managed.monitored ? 'Missing · Monitored' : 'In Library' };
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
    loading = true;
    loadError = null;
    try {
      const [details, movies] = await Promise.all([
        getCollectionDetails(collectionId),
        fetchAllMovies().catch(() => [] as RadarrMovie[]),
      ]);
      collection = details;
      if (!details) {
        loadError = 'Unable to load this collection. Check your connection and try again.';
        return;
      }
      allMovies = movies;
      await refreshDownloadState();
    } catch (error) {
      console.error('Failed to load collection data:', error);
      loadError = 'Unable to load collection details. Check your connection and try again.';
      toasts.error('Unable to load collection details');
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
      downloadingIds = downloadingIds.filter((id) => id !== tmdbId);
      clearFailed(tmdbId);
      void refreshDownloadState();
      void loadData();
    });
    return () => {
      offUpdated();
      offCompleted();
    };
  });

  async function handleAddToLibrary(movie: TMDBMovie) {
    if (addingIds.includes(movie.id)) return;
    addingIds = [...addingIds, movie.id];
    try {
      const ticket = await post<CommandTicketDto>('/api/library/movies', {
        tmdb_id: movie.id,
        monitored: false,
        search_on_add: false,
      });
      toasts.success(`Added "${movie.title}" to library`);
      allMovies = [
        ...allMovies,
        {
          id: Number(ticket.id),
          title: movie.title,
          tmdbId: movie.id,
          monitored: false,
          hasFile: false,
        } as RadarrMovie,
      ];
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

<div class="collection-view">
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
    <!-- Cinematic Obsidian Hero -->
    <header class="collection-hero">
      {#if collection?.backdrop_path}
        <div
          class="hero-backdrop"
          class:loaded={backdropLoaded}
          style={`background-image: url(${getBackdropUrl(collection.backdrop_path, 'w1280')})`}
        ></div>
        <img
          src={getBackdropUrl(collection.backdrop_path, 'w1280')}
          alt=""
          class="hidden-loader"
          decoding="async"
          onload={() => (backdropLoaded = true)}
        />
      {/if}
      <div class="hero-scrim" aria-hidden="true"></div>

      <div class="hero-inner">
        {#if collection?.poster_path}
          <div class="hero-poster glass-panel">
            <img src={getPosterUrl(collection.poster_path, 'w342')} alt="" decoding="async" />
          </div>
        {/if}

        <div class="hero-copy">
          {#if loading}
            <div class="skeleton skeleton-title"></div>
            <div class="skeleton skeleton-meta"></div>
          {:else}
            <h1 class="collection-title">{collection?.name || 'Collection'}</h1>
            {#if stats}
              <div class="collection-meta">
                <span>{stats.yearSpan}</span>
                {#if stats.avgScore > 0}
                  <span class="meta-rating"
                    ><Star
                      size={14}
                      fill="currentColor"
                      aria-hidden="true"
                    />{stats.avgScore.toFixed(1)} / 10 average</span
                  >
                {/if}
                {#if stats.totalVotes > 0}<span>{stats.totalVotes.toLocaleString()} votes</span
                  >{/if}
                <span>{stats.total} {stats.total === 1 ? 'movie' : 'movies'}</span>
              </div>
            {/if}
          {/if}
        </div>
      </div>
    </header>
    <div class="collection-grid-container">
      <div class="main-column">
        <section class="overview-section glass-panel">
          <h2>Overview</h2>
          {#if loading}
            <div class="skeleton skeleton-meta"></div>
          {:else}
            <p class="overview-text">{collection?.overview || 'No overview available.'}</p>
          {/if}
        </section>
        <section class="collection-body" aria-labelledby="movies-heading" aria-busy={loading}>
          <div class="section-header">
            <h2 id="movies-heading">
              Asset Sequence{#if stats}
                ({stats.total}){/if}
            </h2>
            {#if stats}<span>Release order</span>{/if}
          </div>
          {#if !loading && sortedParts.length === 0}
            <p>No movies are listed in this collection yet.</p>
          {/if}
          <div class="movies-grid">
            {#if loading}
              {#each [1, 2, 3, 4, 5, 6] as idx (idx)}
                <div class="skeleton skeleton-poster"></div>
              {/each}
            {:else}
              {#each sortedParts as movie (movie.id)}
                {@const status = partStatus(movie)}
                {@const year = getYear(movie.release_date)}
                {@const inLib = isInLibrary(movie.id)}
                <article class="movie-card col-card" data-status={status.kind}>
                  <a
                    href={resolve('/movie/[id]', { id: String(movie.id) })}
                    class="poster-link"
                    title={`${movie.title} · ${status.label}`}
                    aria-label={`Open ${movie.title} · ${status.label}`}
                  >
                    <img
                      src={movie.poster_path
                        ? getPosterUrl(movie.poster_path, 'w342')
                        : '/images/placeholder-poster.svg'}
                      alt=""
                      loading="lazy"
                      decoding="async"
                    />
                    <span class="library-status-bar" aria-hidden="true"></span>
                    {#if year}<span class="year-badge">{year}</span>{/if}
                    <div class="card-overlay">
                      <h3 class="card-title">{movie.title}</h3>
                      <div class="card-meta">
                        {#if movie.vote_average > 0}
                          <span class="meta-rating"
                            ><Star size={12} fill="currentColor" aria-hidden="true" />
                            {movie.vote_average.toFixed(1)}</span
                          >
                        {:else}
                          <span>Unrated</span>
                        {/if}
                        <span class="status-chip"
                          >{#if status.kind === 'owned'}<Check
                              size={12}
                              aria-hidden="true"
                            />{/if}{status.label}</span
                        >
                      </div>
                    </div>
                  </a>
                  <div class="card-actions">
                    <button
                      type="button"
                      class="card-btn is-search"
                      aria-label={`Search for ${movie.title}`}
                      onclick={(e) => handleSearchClick(e, movie)}
                    >
                      <Search size={16} aria-hidden="true" />
                      <span>Search</span>
                    </button>
                    {#if !inLib}
                      <button
                        type="button"
                        class="card-btn is-icon"
                        disabled={addingIds.includes(movie.id)}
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
                  </div>
                </article>
              {/each}
            {/if}
          </div>
        </section>
      </div>
      <aside class="sidebar-column" aria-label="Collection details">
        <section class="telemetry-panel glass-panel">
          <h2>Collection Status</h2>
          {#if stats}
            <div class="completion">
              <strong>{stats.pct}%</strong> on disk
              <progress
                aria-label="Collection completion on disk"
                max={stats.total}
                value={stats.onDisk}>{stats.pct}%</progress
              >
            </div>
            <dl>
              <div>
                <dt><HardDrive size={16} aria-hidden="true" /> On Disk</dt>
                <dd>{stats.onDisk} / {stats.total}</dd>
              </div>
              <div>
                <dt><Library size={16} aria-hidden="true" /> In Library</dt>
                <dd>{stats.inLib} / {stats.total}</dd>
              </div>
              <div>
                <dt>Release span</dt>
                <dd>{stats.yearSpan}</dd>
              </div>
              <div>
                <dt>Avg rating</dt>
                <dd>{stats.avgScore > 0 ? `${stats.avgScore.toFixed(1)} / 10` : 'Unrated'}</dd>
              </div>
              <div>
                <dt>TMDB ID</dt>
                <dd>#{collectionId}</dd>
              </div>
            </dl>
          {:else if loading}
            <div class="skeleton skeleton-meta"></div>
          {:else}
            <p>No movies listed.</p>
          {/if}
        </section>
      </aside>
    </div>
  {/if}
</div>

<style>
  .collection-view {
    --gutter: 4rem;
    flex: none;
    width: 100%;
    max-width: 1440px;
    margin-inline: auto;
    min-height: 100%;
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
    padding-bottom: max(4rem, env(safe-area-inset-bottom));
  }

  .collection-error-wrap {
    max-width: 680px;
    margin: 3rem auto;
    padding-inline: 1.5rem;
  }

  /* Hero */
  .collection-hero {
    position: relative;
    min-height: 500px;
    display: flex;
    align-items: flex-end;
    overflow: hidden;
    background: var(--cui-surface-0);
  }

  .hero-backdrop {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center 22%;
    opacity: 0;
    transition: opacity 400ms var(--cui-ease-standard);
  }

  .hero-backdrop.loaded {
    opacity: 1;
  }

  .hidden-loader {
    display: none;
  }

  .hero-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      rgba(1, 2, 3, 0.35),
      rgba(1, 2, 3, 0.85),
      var(--cui-surface-0)
    );
    z-index: 1;
  }

  .hero-inner {
    position: relative;
    z-index: 2;
    width: 100%;
    padding: 3rem var(--gutter) 4rem;
    display: flex;
    align-items: flex-end;
    gap: 1.75rem;
  }

  .hero-poster {
    width: 180px;
    aspect-ratio: 2 / 3;
    flex-shrink: 0;
    clip-path: none;
    box-shadow: 0 20px 50px var(--ux-shadow-strong);
  }

  .hero-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .hero-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .collection-title {
    font-family: var(--cui-font-heading);
    margin: 0;
    font-size: clamp(1.4rem, 4.5vw, 3rem);
    font-weight: 900;
    text-transform: uppercase;
    line-height: 1.1;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .overview-text {
    overflow-wrap: anywhere;
    margin: 0;
    font-size: 0.95rem;
    line-height: 1.65;
    color: var(--cui-text-secondary);
    max-width: 68ch;
  }

  .collection-meta,
  .collection-meta span,
  .section-header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs) var(--cui-space-md);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  .collection-meta span {
    gap: 0.375rem;
  }
  .collection-grid-container {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    position: relative;
    z-index: 3;
    gap: 2rem;
    margin-top: -2rem;
    padding-inline: var(--gutter);
  }
  .main-column,
  .sidebar-column {
    min-width: 0;
  }
  .overview-section,
  .telemetry-panel {
    padding: clamp(1rem, 2vw, 1.5rem);
  }
  .collection-body {
    container-type: inline-size;
    margin-top: 2rem;
  }
  .section-header,
  .glass-panel h2 {
    margin-bottom: 1rem;
  }
  .section-header {
    justify-content: space-between;
  }
  h2 {
    margin: 0;
    font: 800 var(--cui-text-xs)/1.4 var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.13em;
    color: var(--cui-primary);
  }
  .completion,
  dt {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }
  .completion strong {
    font: 800 var(--cui-text-xl)/1.2 var(--cui-font-mono);
    color: var(--cui-secondary);
  }
  progress {
    display: block;
    width: 100%;
    margin-top: var(--cui-space-xs);
    height: 0.5rem;
    accent-color: var(--cui-secondary);
  }
  dl {
    margin: 1rem 0 0;
  }
  dl div,
  dt {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  dl div {
    justify-content: space-between;
    padding: 0.75rem 0;
    border-top: 1px solid var(--cui-glass-border);
  }
  dd {
    margin: 0;
    font: 700 var(--cui-text-sm)/1.3 var(--cui-font-mono);
    text-align: end;
    overflow-wrap: anywhere;
  }
  .movies-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 1rem;
  }
  .col-card {
    --status: var(--cui-text-secondary);
    --action-height: 32px;
    container-type: inline-size;
    position: relative;
    min-width: 0;
    aspect-ratio: 2 / 3;
    overflow: hidden;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
  }
  .col-card[data-status='owned'] {
    --status: var(--cui-secondary);
  }
  .col-card[data-status='downloading'] {
    --status: var(--cui-primary);
  }
  .col-card[data-status='missing'] {
    --status: var(--cui-gold);
  }
  .col-card[data-status='failed'] {
    --status: var(--cui-danger);
  }
  .poster-link {
    display: block;
    height: 100%;
    color: var(--cui-text-primary);
    text-decoration: none;
  }
  .poster-link:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -3px;
  }
  .poster-link img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 300ms var(--cui-ease-standard);
  }
  .col-card:focus-within {
    border-color: var(--cui-primary);
  }
  @media (hover: hover) {
    .col-card:hover {
      border-color: var(--cui-primary);
    }
    .col-card:hover img {
      transform: scale(1.03);
    }
  }
  .library-status-bar {
    position: absolute;
    inset: 0 0 auto;
    height: 3px;
    background: var(--status);
    box-shadow: 0 0 8px var(--status);
  }
  .year-badge {
    position: absolute;
    inset-block-start: 0.625rem;
    inset-inline-end: 0.5rem;
    background: var(--cui-glass-heavy);
    padding: 0.15rem 0.4rem;
    font: 700 var(--cui-text-xs)/1.4 var(--cui-font-mono);
  }
  .card-overlay {
    position: absolute;
    inset: auto 0 0;
    background: linear-gradient(
      transparent,
      color-mix(in srgb, var(--cui-surface-0) 86%, transparent) 33%,
      var(--cui-surface-0) 100%
    );
    padding: 3rem 0.625rem calc(var(--action-height) + 1rem);
  }
  .card-title {
    margin: 0;
    font-size: 0.9rem;
    font-weight: 700;
    line-height: 1.25;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .card-meta,
  .status-chip,
  .meta-rating {
    display: flex;
    align-items: center;
    gap: 0.2rem;
    font-variant-numeric: tabular-nums;
  }
  .card-meta {
    margin-top: 0.25rem;
    justify-content: space-between;
    gap: 0.375rem;
    font-size: var(--cui-text-xs);
  }
  .meta-rating :global(svg) {
    color: var(--cui-gold);
  }
  .status-chip {
    color: var(--status);
    text-align: end;
    overflow-wrap: anywhere;
    line-height: 1.15;
  }
  .card-actions {
    position: absolute;
    inset: auto 0.5rem 0.5rem;
    display: flex;
    gap: 0.375rem;
  }
  .card-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-height: var(--action-height);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: 0.78rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      border-color 150ms var(--cui-ease-standard),
      background 150ms var(--cui-ease-standard),
      color 150ms var(--cui-ease-standard);
  }

  .card-btn.is-search {
    flex: 1;
    padding-inline: 0.25rem;
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
  }

  .card-btn.is-icon {
    width: var(--action-height);
    padding: 0;
    flex-shrink: 0;
    color: var(--cui-text-secondary);
  }

  .card-btn:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .card-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (hover: hover) {
    .card-btn.is-search:hover:not(:disabled) {
      background: color-mix(in srgb, var(--cui-primary) 18%, var(--cui-surface-2));
      border-color: var(--cui-primary);
    }
    .card-btn.is-icon:hover:not(:disabled) {
      color: var(--cui-primary);
      border-color: var(--cui-primary);
      background: var(--cui-surface-hover);
    }
  }

  /* Skeletons */
  .skeleton {
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-hover);
    animation: pulse 1.6s ease-in-out infinite;
  }

  .skeleton-title {
    width: min(420px, 85%);
    height: 2.5rem;
  }

  .skeleton-meta {
    width: min(260px, 60%);
    height: 1.1rem;
  }

  .skeleton-poster {
    aspect-ratio: 2 / 3;
  }
  @keyframes pulse {
    0%,
    100% {
      opacity: 0.45;
    }
    50% {
      opacity: 0.8;
    }
  }

  @media (max-width: 1024px) {
    .collection-view {
      --gutter: 2rem;
    }
    .collection-grid-container {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (pointer: coarse), (max-width: 768px) {
    .col-card {
      --action-height: var(--cui-touch-min);
    }
  }
  @container (max-width: 40rem) {
    .movies-grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  @container (max-width: 31rem) {
    .movies-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 1.25rem 0.75rem;
    }
    .card-actions {
      gap: 0.25rem;
    }
  }
  @container (max-width: 9.5rem) {
    .card-meta {
      font-size: 0.6875rem;
    }
    .card-btn.is-search :global(svg) {
      display: none;
    }
  }
  @container (max-width: 17rem) {
    .movies-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (max-width: 768px) {
    .collection-view {
      --gutter: 1rem;
    }
    .collection-hero {
      min-height: 300px;
    }
    .hero-inner {
      padding-block: 2rem;
    }
    .collection-grid-container {
      margin-top: -1rem;
      gap: 1rem;
    }
  }
  @media (max-width: 640px) {
    .hero-poster {
      display: none;
    }
    .collection-meta,
    .collection-meta span {
      font-size: var(--cui-text-xs);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    *,
    *::before,
    *::after {
      animation-duration: 0.01ms !important;
      animation-iteration-count: 1 !important;
      transition-duration: 0.01ms !important;
    }
  }
</style>
