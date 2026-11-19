<script lang="ts">
  import { page } from '$app/state';
  import { movieDetail } from '$lib/stores/movie-detail.svelte';
  import { post } from '$lib/api/client';
  import type { AddTitleRequest } from '$lib/api/generated/AddTitleRequest';
  import { toasts } from '$lib/stores/toasts';
  import { ui } from '$lib/stores/ui.svelte';
  import { Badge } from '@media-set/core-ui';
  import MovieDetailHero from './MovieDetailHero.svelte';
  import MovieActionPanel from './MovieActionPanel.svelte';
  import RelatedMediaSection from '$lib/components/media/RelatedMediaSection.svelte';

  const movieId = $derived(page.params.id as string);
  let addingToLibrary = $state(false);

  $effect(() => {
    if (movieId) {
      movieDetail.load(movieId);
    }
    return () => {
      movieDetail.reset();
    };
  });

  async function handleAddToLibrary() {
    if (!movieDetail.detail || addingToLibrary) return;
    addingToLibrary = true;
    try {
      const tmdbId = movieDetail.detail.item.tmdb_id;
      if (!tmdbId) {
        toasts.error('Cannot add: TMDB ID not available');
        return;
      }
      const request: AddTitleRequest = {
        tmdb_id: tmdbId,
        tvdb_id: null,
        root_folder_id: null,
        quality_profile_id: null,
        monitored: null,
        tags: [],
        season_folder: null,
        search_on_add: null,
      };
      await post('/api/library/movies', request);
      toasts.success(`"${movieDetail.detail.item.title}" added to library`);
      await movieDetail.load(movieId);
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to add to library');
    } finally {
      addingToLibrary = false;
    }
  }

  function handleSmartSearch() {
    const detail = movieDetail.detail;
    if (!detail) return;
    const item = detail.item;
    ui.openSmartSearch(
      {
        tmdbId: String(item.tmdb_id),
        type: 'movie',
        title: item.title,
        year: item.release_date ? new Date(item.release_date).getFullYear() : undefined,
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

    <MovieDetailHero item={movieDetail.detail?.item} loading={movieDetail.loading} />

    <div class="detail-grid">
      <div class="main-content">
        <section class="mobile-action-panel mobile-action-panel-first">
          {#if movieDetail.detail?.item.library}
            <Badge variant="success" size="sm">IN LIBRARY</Badge>
          {/if}
          <button
            class="mobile-btn"
            disabled={movieDetail.loading}
            onclick={handleSmartSearch}
          >
            <span class="material-icons">manage_search</span>
            Smart Search
          </button>
          {#if !movieDetail.detail?.item.library && !movieDetail.loading}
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

        <section class="overview-section">
          <h3 class="section-label">Overview</h3>
          {#if movieDetail.loading}
            <div class="skeleton skeleton-text"></div>
            <div class="skeleton skeleton-text"></div>
            <div class="skeleton skeleton-text" style="width: 60%"></div>
          {:else}
            <p class="overview-text">
              {movieDetail.detail?.item.overview ||
                'Intelligence report pending. Analysis of data fragments suggests a high-priority unreleased asset.'}
            </p>
          {/if}
        </section>

        {#if movieDetail.similar?.items.length}
          <RelatedMediaSection
            title="Similar Titles"
            items={movieDetail.similar.items.map((i) => ({
              id: i.tmdb_id,
              title: i.title,
              poster_path: i.poster_path,
              vote_average: i.vote_average,
              release_date: i.release_date,
              overview: i.overview,
            }))}
            mediaType="movie"
            loading={movieDetail.loading}
          />
        {/if}

        {#if movieDetail.recommended?.items.length}
          <RelatedMediaSection
            title="Recommended for You"
            items={movieDetail.recommended.items.map((i) => ({
              id: i.tmdb_id,
              title: i.title,
              poster_path: i.poster_path,
              vote_average: i.vote_average,
              release_date: i.release_date,
              overview: i.overview,
            }))}
            mediaType="movie"
            loading={movieDetail.loading}
          />
        {/if}
      </div>

      <MovieActionPanel
        item={movieDetail.detail?.item}
        loading={movieDetail.loading}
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