<script lang="ts">
  import '$lib/components/media/title-stage.css';
  import { Library, Play, SlidersHorizontal, Star, TextSearch } from 'lucide-svelte';
  import { onMount, untrack } from 'svelte';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import {
    getMovieDetails,
    getBackdropUrl,
    getYear,
    getSimilar,
    type TMDBMovieDetails,
    type TMDBMovie,
  } from '$lib/services/tmdb';
  import { toasts } from '$lib/stores/toasts';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';
  import RelatedMediaSection from '$lib/components/media/RelatedMediaSection.svelte';
  import { Button, ErrorState, PrimaryButton } from '@media-set/core-ui';
  import {
    fetchCardLibraryItems,
    mapToMovie,
    onLibraryRefresh,
    findMovieInList,
    getMoviePoster,
    type RadarrMovie,
  } from '$lib/stores/arr';
  import { fetchTrailer } from '$lib/api/p0';
  import TrailerPreviewModal from '$lib/components/media/TrailerPreviewModal.svelte';
  import {
    parseLibraryRouteId,
    realExternalId,
    resolveMediaBackdropSrc,
    resolveMediaPosterSrc,
  } from '$lib/services/libraryCrud';

  const movieId = $derived(page.params.id as string);
  const directLibraryId = $derived(parseLibraryRouteId(movieId));
  const numericMovieId = $derived(directLibraryId === null ? Number(movieId) : 0);

  let movie = $state<TMDBMovieDetails | null>(null);
  let ratingSource = $state('TMDB');
  let similar = $state<TMDBMovie[]>([]);
  let recommended = $state<TMDBMovie[]>([]);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let posterLoaded = $state(false);
  let backdropLoaded = $state(false);
  let failedPosterSrc = $state<string | null>(null);
  let failedBackdropSrc = $state<string | null>(null);

  const moviePosterSrc = $derived.by(() => {
    const src = resolveMediaPosterSrc(movie?.poster_path, 'w500');
    return src && src !== failedPosterSrc ? src : null;
  });

  const movieBackdropSrc = $derived.by(() => {
    const src = resolveMediaBackdropSrc(movie?.backdrop_path, 'w1280');
    return src && src !== failedBackdropSrc ? src : null;
  });

  // Library integration & modal state
  let libraryMovie = $state<RadarrMovie | null>(null);
  let inLibrary = $derived(libraryMovie !== null);
  let trailerModalOpen = $state(false);
  let trailerKey = $state<string | null>(null);

  const realTmdbId = $derived(realExternalId(libraryMovie?.tmdbId || numericMovieId));

  $effect(() => {
    if (directLibraryId !== null) {
      void goto(resolve('/library/movie/[id]', { id: String(directLibraryId) }), {
        replaceState: true,
      });
    }
  });

  function formatMovieStatus(raw?: string): string {
    const clean = (raw ?? '').trim().toLowerCase();
    if (clean === 'in_cinemas' || clean === 'incinemas') return 'In Cinemas';
    if (clean === 'announced') return 'Announced';
    if (!clean) return 'Released';
    return clean.charAt(0).toUpperCase() + clean.slice(1);
  }

  function formatReleaseDate(dateStr?: string | null, fallbackYear?: number): string {
    if (dateStr) {
      const parsed = new Date(dateStr);
      if (!Number.isNaN(parsed.getTime())) {
        return parsed.toLocaleDateString(undefined, {
          year: 'numeric',
          month: 'short',
          day: 'numeric',
        });
      }
    }
    return fallbackYear ? String(fallbackYear) : 'TBA';
  }

  async function handleWatchTrailer() {
    if (realTmdbId === null) return;
    const tr = await fetchTrailer('movie', realTmdbId);
    trailerKey = tr?.youtube_key ?? null;
    trailerModalOpen = true;
  }

  onMount(() =>
    onLibraryRefresh(() => {
      void refreshLibraryMatch(numericMovieId, directLibraryId);
    }),
  );

  async function refreshLibraryMatch(
    tmdbIdNum: number,
    byLibraryId: number | null = directLibraryId,
  ): Promise<RadarrMovie | null> {
    const requestRoute = movieId;
    try {
      const allMovies = (await fetchCardLibraryItems('movies')).map(mapToMovie);
      if (requestRoute !== movieId) return null;
      const found =
        byLibraryId !== null
          ? (allMovies.find((m) => m.id === byLibraryId) ?? null)
          : tmdbIdNum > 0
            ? findMovieInList(allMovies, tmdbIdNum)
            : null;
      libraryMovie = found;
      return found;
    } catch {
      return null;
    }
  }

  async function loadData() {
    const requestRoute = movieId;
    loading = true;
    loadError = null;
    libraryMovie = null;
    movie = null;
    similar = [];
    recommended = [];

    if (directLibraryId === null && (!Number.isFinite(numericMovieId) || numericMovieId <= 0)) {
      loadError = 'Invalid movie identifier.';
      loading = false;
      return;
    }

    try {
      const tmdbQueryId = realExternalId(numericMovieId);
      const [details, relatedList, matched] = await Promise.all([
        tmdbQueryId !== null ? getMovieDetails(tmdbQueryId) : Promise.resolve(null),
        tmdbQueryId !== null ? getSimilar('movie', tmdbQueryId) : Promise.resolve([]),
        refreshLibraryMatch(numericMovieId, directLibraryId),
      ]);

      if (requestRoute !== movieId) return;
      let activeDetails = details;
      let activeRelated = relatedList;

      const matchedRealTmdb = realExternalId(matched?.tmdbId);
      if (!activeDetails && tmdbQueryId === null && matchedRealTmdb !== null) {
        [activeDetails, activeRelated] = await Promise.all([
          getMovieDetails(matchedRealTmdb),
          getSimilar('movie', matchedRealTmdb),
        ]);
      }

      if (requestRoute !== movieId) return;
      movie = activeDetails;
      ratingSource = activeDetails?.vote_average ? 'TMDB' : 'Library';
      similar = activeRelated.slice(0, 4);
      const simIds = new Set(similar.map((s) => s.id));
      recommended = activeRelated.filter((r: TMDBMovie) => !simIds.has(r.id)).slice(0, 4);

      if (matched && (!movie || !movie.title)) {
        const fallbackPoster = getMoviePoster(matched);
        const base: TMDBMovieDetails = movie ?? {
          id: matchedRealTmdb ?? 0,
          title: matched.title,
          poster_path: fallbackPoster,
          backdrop_path: null,
          vote_average: matched.rating ?? 0,
          vote_count: 0,
          release_date: '',
          overview: '',
          tagline: null,
          runtime: 0,
          genres: (matched.genres ?? []).map((name, idx) => ({ id: idx + 1, name })),
          status: formatMovieStatus(matched.status),
          revenue: 0,
          budget: 0,
          original_language: '',
        };
        movie = {
          ...base,
          title: matched.title,
          poster_path: base.poster_path || fallbackPoster,
          vote_average: base.vote_average || matched.rating || 0,
          genres:
            base.genres.length > 0
              ? base.genres
              : (matched.genres ?? []).map((name, idx) => ({ id: idx + 1, name })),
          overview: base.overview || matched.overview || '',
          release_date: base.release_date || (matched.year ? `${matched.year}-01-01` : ''),
          runtime: base.runtime || matched.runtime || 0,
          status: base.status || formatMovieStatus(matched.status),
        };
      }

      if (!movie) {
        loadError = 'This movie could not be found in your library or metadata providers.';
      }
    } catch (error) {
      if (requestRoute !== movieId) return;
      console.error('Failed to load movie data:', error);
      loadError = 'Unable to load movie details. Check your connection and try again.';
      toasts.error('Unable to load movie details. Check your connection and try again.');
    } finally {
      if (requestRoute === movieId) loading = false;
    }
  }

  $effect(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'movie',
      title: movie?.title || 'Movie Details',
      backHref: '/discover',
    });
    return () => {
      pageHeader.set(null);
    };
  });

  $effect(() => {
    const id = movieId;
    if (id && directLibraryId === null) {
      untrack(() => {
        posterLoaded = false;
        backdropLoaded = false;
        void loadData();
      });
    }
  });

  function formatCurrency(val: number) {
    if (!val) return 'N/A';
    return new Intl.NumberFormat('en-US', {
      style: 'currency',
      currency: 'USD',
      maximumFractionDigits: 0,
    }).format(val);
  }

  function formatRuntime(mins: number) {
    if (!mins) return 'N/A';
    const hrs = Math.floor(mins / 60);
    const m = mins % 60;
    return hrs > 0 ? `${hrs}h ${m}m` : `${m}m`;
  }

  const effectiveOverview = $derived(movie?.overview || '');
  const effectiveImdbId = $derived(movie?.external_ids?.imdb_id || null);

  function handleSmartSearch() {
    const titleForSearch = movie?.title || libraryMovie?.title;
    if (!titleForSearch) return;
    ui.openSmartSearch(
      {
        tmdbId: realTmdbId ? String(realTmdbId) : '',
        imdbId: effectiveImdbId || undefined,
        type: 'movie',
        title: titleForSearch,
        year: getYear(movie?.release_date) || libraryMovie?.year || undefined,
        collectionId: movie?.belongs_to_collection?.id,
        collectionName: movie?.belongs_to_collection?.name,
      },
      { mode: 'target' },
    );
  }

  let releaseInfo = $derived.by(() => {
    if (!movie?.release_dates) return null;
    const us = movie.release_dates.results.find((r) => r.iso_3166_1 === 'US');
    if (!us) return null;

    const info: Record<string, string> = {};
    us.release_dates.forEach((rd) => {
      const date = new Date(rd.release_date).toLocaleDateString('en-US', {
        month: 'long',
        day: 'numeric',
        year: 'numeric',
      });
      if (rd.type === 3) info.Theatrical = date;
      if (rd.type === 4) info.Digital = date;
      if (rd.type === 5) info.Physical = date;
    });
    return info;
  });

  let tags = $derived(movie?.keywords?.keywords || []);
</script>

<svelte:head>
  <title>{movie?.title ? `${movie.title} - Flasharr` : 'Movie Details - Flasharr'}</title>
</svelte:head>

<div class="media-detail-view title-view" data-view="movie">
  <div class="detail-container">
    {#if !loading && loadError && !movie}
      <div class="detail-error-wrap">
        <ErrorState
          title="Movie unavailable"
          message={loadError}
          showRetry
          onRetry={() => loadData()}
        />
      </div>
    {:else}
      <!-- Hero Section First -->
      <div
        class="detail-hero title-stage"
        class:skeleton-bg={loading}
        style="background-image: url(/images/placeholder-banner.png)"
      >
        {#if movieBackdropSrc}
          <img
            class="backdrop-real"
            class:loaded={backdropLoaded}
            src={movieBackdropSrc}
            alt=""
            decoding="async"
            onload={() => (backdropLoaded = true)}
            onerror={() => {
              failedBackdropSrc = movieBackdropSrc;
              backdropLoaded = false;
            }}
          />
        {/if}
        <div class="hero-overlay"></div>
        <div class="hero-content">
          <div class="poster-container bento-card" class:skeleton={loading}>
            {#if moviePosterSrc}
              <img
                src={moviePosterSrc}
                alt={movie?.title || 'Movie Poster'}
                class="detail-poster"
                class:loaded={posterLoaded}
                decoding="async"
                onload={() => (posterLoaded = true)}
                onerror={() => {
                  failedPosterSrc = moviePosterSrc;
                  posterLoaded = false;
                }}
              />
            {/if}
          </div>
          <div class="hero-info">
            {#if loading}
              <div class="skeleton skeleton-tagline"></div>
              <div class="skeleton skeleton-title"></div>
              <div class="skeleton skeleton-meta"></div>
            {:else}
              {#if movie?.tagline}
                <div class="detail-tagline">{movie.tagline}</div>
              {/if}
              <div class="hero-title-row">
                <h1 class="detail-title">{movie?.title || libraryMovie?.title || 'Movie'}</h1>
                {#if realTmdbId !== null}
                  <button
                    type="button"
                    class="cui-icon-button hero-trailer-btn"
                    aria-label="Watch trailer"
                    title="Watch trailer"
                    onclick={handleWatchTrailer}
                  >
                    <Play size={18} fill="currentColor" aria-hidden="true" />
                  </button>
                {/if}
              </div>
              <div class="detail-meta">
                {#if movie}
                  {#if getYear(movie.release_date)}
                    <span class="meta-year">{getYear(movie.release_date)}</span>
                  {/if}
                  {#if movie.vote_average > 0}
                    <span class="meta-rating">
                      <Star size={16} fill="currentColor" aria-hidden="true" />
                      {movie.vote_average.toFixed(1)}
                    </span>
                  {/if}
                  {#if movie.runtime > 0}
                    <span class="meta-runtime">{formatRuntime(movie.runtime)}</span>
                  {/if}
                  {#if movie.genres.filter((g) => g.name).length > 0}
                    <span class="meta-genres">
                      {movie.genres
                        .filter((g) => g.name)
                        .slice(0, 3)
                        .map((g) => g.name)
                        .join(' / ')}
                    </span>
                  {/if}
                {/if}
              </div>
            {/if}
          </div>
        </div>
      </div>

      <!-- Content Grid -->
      <div class="detail-grid">
        <div class="main-content">
          {#if movie?.belongs_to_collection}
            <div class="collection-intro">
              <a
                class="collection-banner glass-panel"
                href={resolve('/collection/[id]', { id: String(movie.belongs_to_collection.id) })}
              >
                <div
                  class="banner-bg"
                  style={`background-image: url(${getBackdropUrl(movie.belongs_to_collection.backdrop_path, 'w1280')})`}
                ></div>
                <div class="banner-overlay"></div>
                <div class="banner-content">
                  <div class="banner-text">
                    <span class="banner-tag">PART OF THE COLLECTION</span>
                    <h2 class="collection-title">
                      {movie.belongs_to_collection.name}
                    </h2>
                  </div>
                  <span class="banner-view-btn">VIEW</span>
                </div>
              </a>
            </div>
          {/if}

          <section class="overview-section">
            <h2 class="section-label cui-heading">Overview</h2>
            {#if loading}
              <div class="skeleton skeleton-text"></div>
              <div class="skeleton skeleton-text"></div>
              <div class="skeleton skeleton-text" style="width: 60%"></div>
            {:else}
              <p class="overview-text">
                {effectiveOverview || 'No synopsis is available for this movie yet.'}
              </p>
            {/if}
          </section>

          {#if loading || similar.length > 0}
            <RelatedMediaSection
              title="Similar Titles"
              items={similar}
              mediaType="movie"
              {loading}
            />
          {/if}
          {#if loading || recommended.length > 0}
            <RelatedMediaSection
              title="Recommended for You"
              items={recommended}
              mediaType="movie"
              {loading}
            />
          {/if}
        </div>
        <!-- Structured Media & Details Sidebar -->
        <aside class="detail-sidebar">
          <div class="action-panel glass-panel">
            {#if inLibrary && libraryMovie?.id}
              <Button
                href={resolve('/library/movie/[id]', { id: String(libraryMovie.id) })}
                variant="secondary"
                size="md"
                width="100%"
              >
                <SlidersHorizontal size={16} aria-hidden="true" />
                <span>Manage</span>
                <span class="manage-meta">{libraryMovie.hasFile ? 'On Disk' : 'Missing'}</span>
              </Button>
            {:else}
              <div class="library-status-pill" role="status">
                <span class="status-dot" aria-hidden="true"></span>
                <Library size={15} aria-hidden="true" />
                <span>Not in Library</span>
              </div>
            {/if}
            <PrimaryButton size="md" width="100%" disabled={loading} onclick={handleSmartSearch}>
              <TextSearch size={18} aria-hidden="true" /> Smart Search
            </PrimaryButton>
          </div>
          <div class="stats-panel bento-card">
            {#if loading}
              {#each [1, 2, 3, 4] as idx (idx)}
                <div class="info-row">
                  <div class="skeleton skeleton-small-text" style="width: 40%"></div>
                  <div class="skeleton skeleton-small-text" style="width: 30%"></div>
                </div>
              {/each}
            {:else if movie}
              <div class="info-row">
                <span class="label">Status</span>
                <span class="value value-primary">{movie.status}</span>
              </div>

              {#if releaseInfo}
                <div class="info-section-label">Release dates</div>
                {#each Object.entries(releaseInfo) as [type, date] (type)}
                  <div class="info-row">
                    <span class="label sub-label">{type}</span>
                    <span class="value">{date}</span>
                  </div>
                {/each}
              {:else}
                <div class="info-row">
                  <span class="label">Release Date</span>
                  <span class="value"
                    >{formatReleaseDate(movie.release_date, libraryMovie?.year)}</span
                  >
                </div>
              {/if}

              {#if movie.vote_average > 0}
                <div class="info-section-label">Scores</div>
                <div class="info-row">
                  <span class="label">{ratingSource} score</span>
                  <span class="value">{Math.round(movie.vote_average * 10)}%</span>
                </div>
              {/if}

              {#if movie.budget > 0 || movie.revenue > 0}
                <div class="info-section-label">Box office</div>
                {#if movie.budget > 0}
                  <div class="info-row">
                    <span class="label">Budget</span>
                    <span class="value">{formatCurrency(movie.budget)}</span>
                  </div>
                {/if}
                {#if movie.revenue > 0}
                  <div class="info-row">
                    <span class="label">Revenue</span>
                    <span class="value">{formatCurrency(movie.revenue)}</span>
                  </div>
                {/if}
              {/if}

              {#if movie.original_language}
                <div class="info-row">
                  <span class="label">Language</span>
                  <span class="value">{movie.original_language.toUpperCase()}</span>
                </div>
              {/if}

              {#if realTmdbId !== null || effectiveImdbId}
                <div class="external-links">
                  {#if realTmdbId !== null}
                    <a
                      href="https://www.themoviedb.org/movie/{realTmdbId}"
                      target="_blank"
                      rel="noreferrer"
                      class="link-icon"
                      aria-label="Open on TMDB"
                    >
                      <img src="/images/integrations/tmdb.svg" alt="TMDB" />
                    </a>
                  {/if}
                  {#if effectiveImdbId}
                    <a
                      href="https://www.imdb.com/title/{effectiveImdbId}"
                      target="_blank"
                      rel="noreferrer"
                      class="link-icon"
                      aria-label="Open on IMDb"
                    >
                      <span class="imdb-mark">IMDb</span>
                    </a>
                  {/if}
                </div>
              {/if}
            {/if}
          </div>

          {#if tags.length > 0}
            <div class="keywords-panel">
              {#each tags.slice(0, 10) as tag, idx (tag.id ?? `${tag.name}-${idx}`)}
                <span class="keyword-tag">{tag.name}</span>
              {/each}
            </div>
          {/if}
        </aside>
      </div>
    {/if}
  </div>
</div>

{#if trailerModalOpen}
  <TrailerPreviewModal
    open={trailerModalOpen}
    title={movie?.title || 'Movie'}
    youtubeKey={trailerKey}
    onClose={() => (trailerModalOpen = false)}
  />
{/if}

<style>
  .detail-error-wrap {
    max-width: 720px;
    width: 100%;
    margin: var(--cui-space-xl) auto;
    padding: 0 var(--cui-screen-margin);
  }

  /* Skeletons — flat shimmer, reduced-motion safe. */
  .skeleton-bg {
    position: relative;
    overflow: hidden;
  }
  .skeleton-bg:after,
  .skeleton:after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
    animation: shimmer 2s infinite linear;
  }
  .skeleton {
    position: relative;
    overflow: hidden;
    max-width: 100%;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  @keyframes shimmer {
    0% {
      transform: translate(-100%);
    }
    to {
      transform: translate(100%);
    }
  }
  .skeleton-tagline {
    width: 200px;
    height: 1rem;
    margin-bottom: var(--cui-space-xs);
  }
  .skeleton-title {
    width: min(400px, 100%);
    height: 3rem;
    margin-bottom: var(--cui-space-md);
  }
  .skeleton-meta {
    width: 300px;
    height: 1.2rem;
  }
  .skeleton-text {
    width: 100%;
    height: 1rem;
    margin-bottom: var(--cui-space-sm);
  }
  .skeleton-small-text {
    width: 80%;
    height: 0.8rem;
    margin-bottom: var(--cui-space-xxs);
  }

  .collection-intro {
    margin-bottom: 1rem;
  }
  .collection-banner {
    width: 100%;
    min-height: 112px;
    position: relative;
    display: flex;
    align-items: center;
    padding: var(--cui-space-md) var(--cui-space-xl);
    border: 1px solid color-mix(in srgb, var(--cui-text-primary) 12%, transparent);
    background: var(--cui-surface-0);
    overflow: hidden;
    cursor: pointer;
    text-align: left;
    text-decoration: none;
    clip-path: polygon(
      0% 0%,
      calc(100% - 20px) 0%,
      100% 20px,
      100% 100%,
      20px 100%,
      0% calc(100% - 20px)
    );
    transition:
      border-color 0.3s cubic-bezier(0.4, 0, 0.2, 1),
      transform 0.3s cubic-bezier(0.4, 0, 0.2, 1),
      box-shadow 0.3s cubic-bezier(0.4, 0, 0.2, 1),
      filter 0.3s cubic-bezier(0.4, 0, 0.2, 1);
  }
  .collection-banner:hover,
  .collection-banner:focus-visible {
    border-color: var(--cui-primary);
    transform: translateY(-2px);
    box-shadow: inset 0 0 0 1px var(--cui-primary);
    filter: drop-shadow(0 10px 28px color-mix(in srgb, var(--cui-primary) 18%, transparent));
  }
  .collection-banner:focus-visible {
    outline: none;
    box-shadow:
      inset 0 0 0 2px var(--cui-primary),
      inset 0 0 0 4px var(--cui-surface-0);
  }
  .banner-bg {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center 30%;
    opacity: 0.65;
    filter: saturate(1.2) contrast(1.1);
    transition:
      transform 1.2s cubic-bezier(0.23, 1, 0.32, 1),
      opacity 0.3s var(--cui-ease-out);
  }
  .collection-banner:hover .banner-bg {
    transform: scale(1.1);
    opacity: 0.8;
  }
  .banner-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-surface-0) 98%, transparent),
      color-mix(in srgb, var(--cui-surface-0) 80%, transparent) 35%,
      color-mix(in srgb, var(--cui-primary) 6%, transparent)
    );
  }
  .banner-content {
    position: relative;
    z-index: 1;
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }
  .banner-text {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    min-width: 0;
  }
  .banner-tag {
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
    text-transform: uppercase;
    letter-spacing: 0.14em;
    font-weight: 700;
    font-family: var(--cui-font-mono);
    opacity: 0.9;
  }
  .collection-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: clamp(1.25rem, 2.2vw, 1.75rem);
    font-weight: 800;
    color: var(--cui-text-primary);
    letter-spacing: -0.02em;
    text-shadow: 0 4px 12px var(--cui-shadow-color-strong);
    overflow-wrap: anywhere;
  }
  .banner-view-btn {
    flex: none;
    background: color-mix(in srgb, var(--cui-surface-0) 65%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-text-primary) 18%, transparent);
    padding: var(--cui-space-xs) var(--cui-space-md);
    border-radius: var(--cui-radius-full);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
    backdrop-filter: blur(10px);
    transition:
      background-color 0.3s,
      color 0.3s,
      border-color 0.3s,
      box-shadow 0.3s;
  }
  .collection-banner:hover .banner-view-btn,
  .collection-banner:focus-visible .banner-view-btn {
    background: var(--cui-primary);
    color: var(--cui-on-primary);
    border-color: var(--cui-primary);
    box-shadow: 0 0 20px color-mix(in srgb, var(--cui-primary) 40%, transparent);
  }

  .info-row .value.value-primary {
    color: var(--cui-primary);
  }
  .external-links {
    display: flex;
    justify-content: flex-start;
    gap: var(--cui-space-md);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-top: 1px solid var(--cui-line);
  }
  .link-icon {
    width: 44px;
    height: var(--cui-touch-min);
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0.9;
    text-decoration: none;
    transition: opacity var(--cui-duration-fast) var(--cui-ease-out);
  }
  .link-icon:hover,
  .link-icon:focus-visible {
    opacity: 1;
  }
  .link-icon img {
    max-width: 100%;
    max-height: 26px;
    object-fit: contain;
  }
  .imdb-mark {
    color: var(--cui-on-primary);
    background: var(--cui-gold);
    padding: 2px 4px;
    border-radius: var(--cui-radius-sm);
    font-weight: 800;
    font-size: var(--cui-text-xs);
  }
  .keywords-panel {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
    padding: 0;
  }
  .keyword-tag {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-sm);
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    font-size: var(--cui-text-xs);
    font-weight: 500;
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }

  @media (max-width: 768px) {
    .collection-banner {
      padding: 1.1rem 1.4rem;
    }
    .banner-content {
      flex-direction: column;
      align-items: flex-start;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .collection-banner,
    .collection-banner:hover,
    .collection-banner:focus-visible,
    .banner-bg,
    .collection-banner:hover .banner-bg {
      transition: none;
      transform: none;
    }
    .skeleton-bg::after,
    .skeleton::after {
      animation: none;
    }
  }
</style>
