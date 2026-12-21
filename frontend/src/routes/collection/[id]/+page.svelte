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
          <div class="hero-poster">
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
                <span>TMDB #{collectionId}</span>
              </div>
            {/if}
            {#if collection?.overview}
              <p class="hero-overview">{collection.overview}</p>
            {/if}
            {#if stats}
              <div class="completion">
                <div class="collection-meta">
                  <span class="owned"
                    ><HardDrive size={16} aria-hidden="true" />{stats.onDisk}/{stats.total} on disk</span
                  >
                  <span
                    ><Library size={16} aria-hidden="true" />{stats.inLib}/{stats.total} in library</span
                  >
                  <strong>{stats.pct}%</strong>
                </div>
                <progress
                  aria-label="Collection completion on disk"
                  max={stats.total}
                  value={stats.onDisk}>{stats.pct}%</progress
                >
              </div>
            {/if}
          {/if}
        </div>
      </div>
    </header>
    <section class="collection-body" aria-labelledby="movies-heading" aria-busy={loading}>
      <div class="section-header">
        <h2 id="movies-heading">
          Movies{#if stats}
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
            <div class="movie-card-skeleton">
              <div class="skeleton skeleton-poster"></div>
              <div class="skeleton-footer">
                <div class="skeleton skeleton-line"></div>
                <div class="skeleton skeleton-line short"></div>
              </div>
            </div>
          {/each}
        {:else}
          {#each sortedParts as movie (movie.id)}
            {@const status = partStatus(movie)}
            {@const year = getYear(movie.release_date)}
            {@const inLib = isInLibrary(movie.id)}
            <article class="movie-card">
              <a
                href={resolve('/movie/[id]', { id: String(movie.id) })}
                class="poster-link"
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
                <div class="poster-top-row">
                  <span class="status-chip" data-status={status.kind}
                    >{#if status.kind === 'owned'}<Check
                        size={14}
                        aria-hidden="true"
                      />{/if}{status.label}</span
                  >
                </div>
              </a>

              <div class="card-footer">
                <div class="card-info">
                  <h3 class="card-title">
                    <a href={resolve('/movie/[id]', { id: String(movie.id) })}>{movie.title}</a>
                  </h3>
                  <div class="card-meta">
                    {#if movie.vote_average > 0}
                      <span class="meta-rating">
                        <Star size={14} fill="currentColor" aria-hidden="true" />
                        {movie.vote_average.toFixed(1)}
                      </span>
                    {:else}
                      <span class="meta-muted">Unrated</span>
                    {/if}
                    {#if year}
                      <span class="meta-dot" aria-hidden="true">·</span>
                      <span>{year}</span>
                    {/if}
                  </div>
                </div>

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
              </div>
            </article>
          {/each}
        {/if}
      </div>
    </section>
  {/if}
</div>

<style>
  .collection-view {
    flex: none;
    width: 100%;
    min-height: 100%;
    background: var(--cui-surface-1);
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
    min-height: 320px;
    display: flex;
    align-items: flex-end;
    overflow: hidden;
    background: var(--cui-surface-0);
    border-bottom: 1px solid var(--cui-glass-border);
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
    opacity: 0.48;
  }

  .hidden-loader {
    display: none;
  }

  .hero-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--cui-surface-1) 25%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-1) 80%, transparent) 68%,
      var(--cui-surface-1) 100%
    );
    z-index: 1;
  }

  .hero-inner {
    position: relative;
    z-index: 2;
    width: 100%;
    max-width: 1400px;
    margin: 0 auto;
    padding: 2.5rem clamp(1rem, 3vw, 2rem) 2rem;
    display: flex;
    align-items: flex-end;
    gap: 1.75rem;
  }

  .hero-poster {
    width: 150px;
    aspect-ratio: 2 / 3;
    border-radius: var(--cui-radius-sm);
    overflow: hidden;
    flex-shrink: 0;
    background: var(--cui-surface-2);
    outline: 1px solid var(--cui-glass-border);
    outline-offset: -1px;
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
    font-size: clamp(1.65rem, 3.6vw, 2.75rem);
    font-weight: 800;
    line-height: 1.1;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .hero-overview {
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
  .collection-meta .owned,
  .completion strong {
    color: var(--cui-secondary);
  }
  .completion {
    width: min(100%, 32rem);
    margin-top: 0.5rem;
  }
  .completion strong {
    margin-inline-start: auto;
  }
  progress {
    display: block;
    width: 100%;
    margin-top: var(--cui-space-xs);
    height: 0.375rem;
    accent-color: var(--cui-secondary);
  }
  .collection-body {
    width: 100%;
    max-width: 1400px;
    margin: 0 auto;
    padding: 1.5rem clamp(1rem, 3vw, 2rem) 0;
    container-type: inline-size;
  }
  .section-header {
    margin-bottom: var(--cui-space-md);
    align-items: baseline;
  }
  h2 {
    margin: 0;
    font: 650 var(--cui-text-xl)/1.3 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .movies-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 11.5rem), 1fr));
    gap: 1.5rem var(--cui-space-md);
  }
  .movie-card {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .poster-link {
    position: relative;
    display: block;
    aspect-ratio: 2 / 3;
    width: 100%;
    overflow: hidden;
    background: var(--cui-surface-2);
    border-radius: var(--cui-radius-sm);
    outline: 1px solid var(--cui-glass-border);
    outline-offset: -1px;
  }

  .poster-link:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .poster-link img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: transform 300ms var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .movie-card:hover .poster-link img {
      transform: scale(1.03);
    }
  }

  .poster-top-row {
    position: absolute;
    inset-block-start: 0.55rem;
    inset-inline: 0.55rem;
    z-index: 2;
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 0.35rem;
    pointer-events: none;
  }

  .status-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    overflow-wrap: anywhere;
    padding: 0.2rem 0.45rem;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-surface-0) 86%, transparent);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    line-height: 1.2;
    color: var(--cui-text-secondary);
  }

  .status-chip[data-status='owned'] {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, transparent);
  }
  .status-chip[data-status='downloading'] {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 45%, transparent);
  }
  .status-chip[data-status='missing'] {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 45%, transparent);
  }
  .status-chip[data-status='failed'] {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 45%, transparent);
  }

  .card-footer {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.625rem 0 0;
    min-width: 0;
  }

  .card-info {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .card-title {
    margin: 0;
    font-size: 0.9rem;
    font-weight: 700;
    line-height: 1.3;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .card-title a {
    color: inherit;
    text-decoration: none;
  }

  .card-title a:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
    border-radius: 3px;
  }

  @media (hover: hover) {
    .card-title a:hover {
      color: var(--cui-primary);
    }
  }

  .card-meta {
    flex-wrap: wrap;
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .meta-rating :global(svg) {
    color: var(--cui-gold);
  }
  .meta-rating {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .meta-muted,
  .meta-dot {
    color: var(--cui-text-secondary);
  }

  .card-actions {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }

  .card-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-height: var(--cui-touch-min);
    border-radius: var(--cui-radius-control, 8px);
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
    width: var(--cui-touch-min);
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

  .movie-card-skeleton {
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    overflow: hidden;
  }

  .skeleton-poster {
    aspect-ratio: 2 / 3;
    border-radius: 0;
  }

  .skeleton-footer {
    padding: 0.625rem 0 0;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .skeleton-line {
    height: 0.9rem;
    width: 100%;
  }

  .skeleton-line.short {
    width: 55%;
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

  @container (max-width: 36rem) {
    .movies-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 1.25rem 0.75rem;
    }
    .card-actions {
      gap: 0.25rem;
    }
  }
  @container (max-width: 18rem) {
    .card-btn.is-search :global(svg) {
      display: none;
    }
  }
  @container (max-width: 16rem) {
    .movies-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (max-width: 640px) {
    .collection-hero {
      min-height: 220px;
    }
    .hero-inner {
      padding-block: 1.5rem;
      align-items: flex-start;
    }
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
