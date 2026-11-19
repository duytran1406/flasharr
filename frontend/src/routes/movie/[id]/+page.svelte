<script lang="ts">
  import { page } from '$app/state';
  import {
    getMovieDetails,
    getYear,
    getSimilar,
    getRecommendations,
    type TMDBMovieDetails,
    type TMDBMovie,
  } from '$lib/services/tmdb';
  import { toasts } from '$lib/stores/toasts';
  import { ui } from '$lib/stores/ui.svelte';
  import { Badge } from '@media-set/core-ui';
  import { fetchAllMovies, findMovieInList, type RadarrMovie } from '$lib/stores/arr';
  import MovieDetailHero from './MovieDetailHero.svelte';
  import MovieActionPanel from './MovieActionPanel.svelte';
  import MovieCollectionBanner from './MovieCollectionBanner.svelte';
  import RelatedMediaSection from '$lib/components/media/RelatedMediaSection.svelte';

  const movieId = $derived(page.params.id as string);

  let movie = $state<TMDBMovieDetails | null>(null);
  let similar = $state<TMDBMovie[]>([]);
  let recommended = $state<TMDBMovie[]>([]);
  let loading = $state(true);
  let posterLoaded = $state(false);
  let backdropLoaded = $state(false);
  let libraryMovie = $state<RadarrMovie | null>(null);
  let inLibrary = $derived(libraryMovie !== null);
  let addingToLibrary = $state(false);

  async function loadData() {
    loading = true;
    try {
      const [details, sim, reco] = await Promise.all([
        getMovieDetails(movieId),
        getSimilar('movie', movieId),
        getRecommendations('movie', movieId),
      ]);

      movie = details;
      similar = sim.slice(0, 4);
      recommended = reco.slice(0, 4);

      try {
        const allMovies = await fetchAllMovies();
        const tmdbIdNum = Number(movieId);
        const match = findMovieInList(allMovies, tmdbIdNum);
        if (match) {
          libraryMovie = match;
        }
      } catch {
        // Library lookup is best-effort
      }
    } catch (error) {
      console.error('Failed to load movie data:', error);
      toasts.error('Failed to load movie intelligence brief');
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (movieId) {
      posterLoaded = false;
      backdropLoaded = false;
      loadData();
    }
  });

  async function handleAddToLibrary() {
    if (!movie || addingToLibrary) return;
    addingToLibrary = true;
    try {
      const resp = await fetch('/api/arr/movies/add', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ tmdb_id: Number(movieId) }),
      });
      if (resp.ok) {
        const data = await resp.json();
        toasts.success(`"${movie.title}" added to Radarr library`);
        libraryMovie = {
          id: data.arr_id,
          title: movie.title,
          tmdbId: Number(movieId),
        } as RadarrMovie;
      } else if (resp.status === 409) {
        toasts.info(`"${movie.title}" is already in your Radarr library`);
      } else {
        const text = await resp.text();
        toasts.error(`Failed to add to library: ${text}`);
      }
    } catch {
      toasts.error('Network error — could not reach server');
    } finally {
      addingToLibrary = false;
    }
  }

  function handleSmartSearch() {
    if (!movie) return;
    ui.openSmartSearch(
      {
        tmdbId: String(movie.id),
        type: 'movie',
        title: movie.title,
        year: getYear(movie.release_date) || undefined,
      },
      { mode: 'target' },
    );
  }

  function goBack() {
    window.history.back();
  }
</script>

<div class="media-detail-view" data-view="movie">
  <div class="detail-container">
    <button class="detail-back" type="button" onclick={goBack}>
      <span class="material-icons" aria-hidden="true">arrow_back</span>
      Back
    </button>

    <MovieDetailHero {movie} {loading} bind:posterLoaded bind:backdropLoaded />

    <div class="detail-grid">
      <div class="main-content">
        <section class="mobile-action-panel mobile-action-panel-first">
          {#if inLibrary}
            <Badge variant="success" size="sm">IN LIBRARY</Badge>
          {/if}
          <button
            class="mobile-btn"
            disabled={loading}
            onclick={handleSmartSearch}
          >
            <span class="material-icons">manage_search</span>
            Smart Search
          </button>
          {#if !inLibrary && !loading}
            <button
              class="mobile-btn mobile-btn-ghost"
              disabled={addingToLibrary}
              onclick={handleAddToLibrary}
            >
              <span class="material-icons">library_add</span>
              {addingToLibrary ? 'Adding...' : 'Add to Library'}
            </button>
          {/if}
        </section>

        <MovieCollectionBanner {movie} />

        <section class="overview-section">
          <h3 class="section-label">Overview</h3>
          {#if loading}
            <div class="skeleton skeleton-text"></div>
            <div class="skeleton skeleton-text"></div>
            <div class="skeleton skeleton-text" style="width: 60%"></div>
          {:else}
            <p class="overview-text">
              {movie?.overview ||
                'Intelligence report pending. Analysis of data fragments suggests a high-priority unreleased asset.'}
            </p>
          {/if}
        </section>

        <section class="mobile-action-panel mobile-action-panel-late">
          {#if inLibrary}
            <div class="mb-2 w-full">
              <Badge variant="success" size="sm" class="w-full justify-center rounded-lg">
                <span class="material-icons" style="font-size: 13px">video_library</span>
                IN LIBRARY
              </Badge>
            </div>
          {/if}
          <button
            class="mobile-btn"
            disabled={loading}
            onclick={handleSmartSearch}
          >
            <span class="material-icons">manage_search</span>
            Smart Search
          </button>
          {#if !inLibrary && !loading}
            <button
              class="mobile-btn mobile-btn-ghost"
              disabled={addingToLibrary}
              onclick={handleAddToLibrary}
            >
              <span class="material-icons">library_add</span>
              {addingToLibrary ? 'Adding...' : 'Add to Library'}
            </button>
          {/if}
        </section>

        <RelatedMediaSection
          title="Similar Titles"
          items={similar.map((s) => ({ ...s, title: s.title, release_date: s.release_date }))}
          mediaType="movie"
          {loading}
        />

        {#if loading || recommended.length > 0}
          <RelatedMediaSection
            title="Recommended for You"
            items={recommended.map((r) => ({
              ...r,
              title: r.title,
              release_date: r.release_date,
            }))}
            mediaType="movie"
            {loading}
          />
        {/if}
      </div>

      <MovieActionPanel
        {movie}
        {loading}
        {inLibrary}
        {libraryMovie}
        {addingToLibrary}
        onSmartSearch={handleSmartSearch}
        onAddToLibrary={handleAddToLibrary}
      />
    </div>
  </div>
</div>

<style>
  .media-detail-view {
    width: 100%;
    min-height: calc(100vh - 80px);
    padding-bottom: max(2rem, env(safe-area-inset-bottom));
    background: var(--bg-main);
    color: var(--text-primary);
  }
  .detail-back {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: 44px;
    margin: 0.75rem 2rem 0;
    padding: 0.5rem 0.75rem;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 8px;
    background: #0a0f19b8;
    color: var(--text-primary);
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
  .skeleton {
    position: relative;
    overflow: hidden;
    border-radius: 4px;
  }
  .skeleton:after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.05), transparent);
    animation: shimmer 2s infinite linear;
  }
  @keyframes shimmer {
    0% {
      transform: translate(-100%);
    }
    to {
      transform: translate(100%);
    }
  }
  .skeleton-text {
    width: 100%;
    height: 1rem;
    margin-bottom: 0.75rem;
  }
  .detail-container {
    display: flex;
    flex-direction: column;
  }
  .detail-grid {
    display: grid;
    grid-template-columns: 1fr 350px;
    gap: 3rem;
    padding: 3rem 2rem;
    max-width: 1400px;
    margin: 0 auto;
    width: 100%;
  }
  .section-label {
    text-transform: uppercase;
    letter-spacing: 0.15em;
    font-size: 0.75rem;
    color: var(--color-primary);
    margin-bottom: 1.5rem;
    font-weight: 800;
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .overview-text {
    font-size: 1.1rem;
    line-height: 1.8;
    color: var(--text-secondary);
    margin-bottom: 4rem;
  }
  .overview-section {
    margin-bottom: 0;
  }
  .mobile-action-panel {
    display: none;
  }
  .mobile-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    background: var(--color-primary);
    color: #000;
    border: none;
    border-radius: 8px;
    font-weight: 700;
    cursor: pointer;
    transition: all 0.2s;
  }
  .mobile-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .mobile-btn-ghost {
    background: transparent;
    border: 1px solid var(--color-primary);
    color: var(--color-primary);
  }
  @media (max-width: 1024px) {
    .detail-grid {
      grid-template-columns: 1fr;
    }
  }
  @media (max-width: 768px) {
    .detail-back {
      margin: 0.5rem 1rem 0;
    }
    .detail-grid {
      grid-template-columns: 1fr;
      gap: 1rem;
      padding: 2rem 1rem;
    }
    .mobile-action-panel {
      display: flex;
      flex-direction: column;
      gap: 0.6rem;
      margin: 0 0 1.25rem;
      padding: 0.9rem;
      border: 1px solid rgba(0, 243, 255, 0.2);
      background: #00f3ff0d;
      border-radius: 10px;
    }
    .mobile-action-panel-late {
      display: none;
    }
    .overview-text {
      font-size: 0.95rem;
      line-height: 1.6;
      margin-bottom: 1.5rem;
    }
  }
  @media (max-width: 480px) {
    .detail-grid {
      padding: 1.5rem 0.75rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton:after {
      animation: none;
    }
  }
</style>