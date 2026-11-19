<script lang="ts">
  import { page } from '$app/state';
  import { getCollectionDetails, getYear, type TMDBCollection, type TMDBMovie } from '$lib/services/tmdb';
  import { toasts } from '$lib/stores/toasts';
  import { ui, type SmartSearchDownloadResult } from '$lib/stores/ui.svelte';
  import { Badge } from '@media-set/core-ui';
  import { fetchAllMovies, type RadarrMovie } from '$lib/stores/arr';
  import { onDownloadEvent } from '$lib/stores/downloads.svelte';
  import CollectionDetailHero from './CollectionDetailHero.svelte';
  import CollectionPartsGrid from './CollectionPartsGrid.svelte';
  import CollectionSidebar from './CollectionSidebar.svelte';

  const collectionId = $derived(page.params.id as string);

  let collection = $state<TMDBCollection | null>(null);
  let loading = $state(true);
  let backdropLoaded = $state(false);

  let allMovies = $state<RadarrMovie[]>([]);
  let addingIds = $state<Set<number>>(new Set());
  let downloadingIds = $state<Set<number>>(new Set());
  let failedIds = $state<Set<number>>(new Set());

  async function refreshDownloadState(tmdbId: number) {
    try {
      const res = await fetch(`/api/media/${tmdbId}/downloads`);
      if (!res.ok) return;
      const data = await res.json();
      const groups = data?.episodes ?? {};
      const active = Object.values(groups).some((tasks) =>
        Array.isArray(tasks)
          ? tasks.some((task) => {
              const state = String(task?.state || '').toUpperCase();
              return state && state !== 'COMPLETED';
            })
          : false,
      );
      if (active) {
        downloadingIds = new Set([...downloadingIds, tmdbId]);
      } else {
        downloadingIds = new Set([...downloadingIds].filter((id) => id !== tmdbId));
      }
    } catch {
      // Best-effort
    }
  }

  async function refreshAllDownloadStates() {
    if (!collection?.parts?.length) return;
    await Promise.all(collection.parts.map((part) => refreshDownloadState(part.id)));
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
      refreshDownloadState(result.tmdbId);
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
      },
      {
        context: { source: 'collection', tmdbId: movie.id },
        onDownloadResult: handleDownloadResult,
      },
    );
  }

  let libraryByTmdbId = $derived(new Map(allMovies.map((m) => [m.tmdbId, m])));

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
    if (collectionId) {
      backdropLoaded = false;
      loadData();
    }
  });

  $effect(() => {
    const offUpdated = onDownloadEvent('TASK_UPDATED', (event) => {
      const task: any = event.detail;
      const tmdbId = Number(task?.tmdb_id ?? task?.tmdbId);
      if (!tmdbId || !collection?.parts?.some((p) => p.id === tmdbId)) return;
      const state = String(task?.state || '').toUpperCase();
      if (state && state !== 'COMPLETED') markDownloading(tmdbId);
      refreshDownloadState(tmdbId);
    });
    const offCompleted = onDownloadEvent('TASK_COMPLETED', (event) => {
      const task: any = event.detail;
      const tmdbId = Number(task?.tmdb_id ?? task?.tmdbId);
      if (!tmdbId || !collection?.parts?.some((p) => p.id === tmdbId)) return;
      downloadingIds = new Set([...downloadingIds].filter((id) => id !== tmdbId));
      clearFailed(tmdbId);
      refreshDownloadState(tmdbId);
      loadData();
    });
    return () => {
      offUpdated();
      offCompleted();
    };
  });

  let stats = $derived.by(() => {
    if (!collection?.parts) return null;
    const parts = collection.parts;
    const libraryTmdbIds = new Set(allMovies.map((m) => m.tmdbId));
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
      const resp = await fetch('/api/arr/movies/add', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ tmdb_id: movie.id }),
      });
      if (resp.ok) {
        const data = await resp.json();
        toasts.success(`"${movie.title}" added to Radarr library`);
        allMovies = [
          ...allMovies,
          {
            id: data.arr_id,
            title: movie.title,
            tmdbId: movie.id,
          } as RadarrMovie,
        ];
      } else if (resp.status === 409) {
        toasts.info(`"${movie.title}" is already in your Radarr library`);
      } else {
        const text = await resp.text();
        toasts.error(`Failed to add: ${text}`);
      }
    } catch {
      toasts.error('Network error — could not reach server');
    } finally {
      addingIds = new Set([...addingIds].filter((id) => id !== movie.id));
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
    handleAddToLibrary(movie);
  }
</script>

<div class="collection-view">
  <div class="view-container">
    <button
      class="detail-back"
      type="button"
      onclick={() => window.history.back()}
    >
      <span class="material-icons" aria-hidden="true">arrow_back</span>
      Back
    </button>

    <CollectionDetailHero
      {collection}
      {loading}
      bind:backdropLoaded
      {stats}
    />

    <div class="collection-grid-container">
      <section class="mobile-telemetry" aria-label="Collection telemetry">
        <span>{collection?.parts.length || 0} items</span>
        {#if stats}
          <span>{stats.owned}/{stats.total_parts} in library</span>
        {/if}
      </section>

      <div class="main-column">
        <section class="overview-section glass-panel">
          <div class="section-badge-wrapper">
            <Badge variant="success">BRIEFING</Badge>
          </div>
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

        <CollectionPartsGrid
          parts={collection?.parts || []}
          {loading}
          {libraryByTmdbId}
          {addingIds}
          {downloadingIds}
          {failedIds}
          onSearch={handleSearchClick}
          onAdd={handleAddClick}
        />
      </div>

      <CollectionSidebar {collection} {collectionId} {stats} />
    </div>
  </div>
</div>

<style>
  .collection-view {
    width: 100%;
    min-height: 100vh;
    background: #010203;
    color: #e2e8f0;
    padding-bottom: max(5rem, env(safe-area-inset-bottom));
  }
  .detail-back {
    position: relative;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: 44px;
    margin: 0.75rem 4rem -3.75rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 8px;
    background: #0a0f19b8;
    color: #fff;
    font: 700 0.75rem var(--font-mono, monospace);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
  }
  .detail-back:hover,
  .detail-back:focus-visible {
    border-color: var(--color-primary);
    color: var(--color-primary);
  }
  .detail-back .material-icons {
    font-size: 1rem;
  }
  .view-container {
    max-width: 1440px;
    margin: 0 auto;
  }
  .collection-grid-container {
    display: grid;
    grid-template-columns: 1fr 340px;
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
  }
  .glass-panel {
    background: #080a0fb3;
    border: 1px solid rgba(255, 255, 255, 0.08);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    padding: 2rem;
    position: relative;
    clip-path: polygon(
      0% 0%,
      calc(100% - 20px) 0%,
      100% 20px,
      100% 100%,
      20px 100%,
      0% calc(100% - 20px)
    );
  }
  .section-badge-wrapper {
    position: absolute;
    top: -12px;
    right: 2rem;
  }
  .section-label {
    font-family: var(--font-mono, monospace);
    font-size: 0.75rem;
    font-weight: 900;
    color: var(--color-primary, #00f3ff);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    margin-bottom: 1.5rem;
    display: flex;
    align-items: center;
    gap: 1rem;
  }
  .section-label:after {
    content: '';
    flex: 1;
    height: 1px;
    background: linear-gradient(to right, rgba(0, 243, 255, 0.2), transparent);
  }
  .overview-text {
    font-size: 1rem;
    line-height: 1.8;
    color: #94a3b8;
    max-width: 900px;
  }
  .skeleton-text {
    width: 100%;
    height: 1rem;
    background: #ffffff0d;
    margin-bottom: 0.75rem;
    border-radius: 4px;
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
  @media (max-width: 1024px) {
    .collection-grid-container {
      grid-template-columns: 1fr;
      padding: 0 2rem;
    }
  }
  @media (max-width: 768px) {
    .detail-back {
      margin: 0.5rem 1rem -2.75rem;
    }
    .collection-grid-container {
      padding: 0 1rem;
      margin-top: -1rem;
      gap: 1rem;
    }
    .mobile-telemetry {
      display: flex;
      grid-column: 1;
      gap: 0.75rem;
      flex-wrap: wrap;
      padding: 0.7rem 0.8rem;
      border: 1px solid rgba(255, 255, 255, 0.1);
      background: #080a0fb8;
      font: 700 0.7rem var(--font-mono, monospace);
      color: #94a3b8;
      text-transform: uppercase;
      letter-spacing: 0.06em;
    }
    .glass-panel {
      padding: 1.25rem;
      clip-path: none;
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