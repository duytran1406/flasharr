<script lang="ts">
  import { untrack } from 'svelte';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import {
    getMovieDetails,
    getPosterUrl,
    getBackdropUrl,
    getYear,
    getSimilar,
    getRecommendations,
    type TMDBMovieDetails,
    type TMDBMovie,
  } from '$lib/services/tmdb';
  import { toasts } from '$lib/stores/toasts';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';
  import { MediaCard } from '$lib/components';
  import MediaTracksBadges from '$lib/components/subtitles/MediaTracksBadges.svelte';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import { Button, Badge } from '@media-set/core-ui';
  import {
    fetchAllMovies,
    formatDiskSize,
    findMovieInList,
    type RadarrMovie,
  } from '$lib/stores/arr';
  import { post } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { fetchTrailer } from '$lib/api/p0';
  import TrailerPreviewModal from '$lib/components/media/TrailerPreviewModal.svelte';
  import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';

  const movieId = $derived(page.params.id as string);
  const queryFileId = $derived.by(() => {
    const raw = page.url.searchParams.get('file_id');
    if (!raw) return null;
    const parsed = Number(raw);
    return Number.isInteger(parsed) && parsed > 0 ? parsed : null;
  });

  let movie = $state<TMDBMovieDetails | null>(null);
  let similar = $state<TMDBMovie[]>([]);
  let recommended = $state<TMDBMovie[]>([]);
  let loading = $state(true);
  let posterLoaded = $state(false);
  let backdropLoaded = $state(false);
  // Library integration
  let libraryMovie = $state<RadarrMovie | null>(null);
  let inLibrary = $derived(libraryMovie !== null);
  let addingToLibrary = $state(false);
  let subtitleModalOpen = $state(false);
  let trailerModalOpen = $state(false);
  let trailerKey = $state<string | null>(null);

  async function handleWatchTrailer() {
    const tmdbNum = Number(movieId);
    const tr = await fetchTrailer('movie', tmdbNum);
    trailerKey = tr?.youtube_key ?? null;
    trailerModalOpen = true;
  }

  const catalogMovieId = $derived(
    libraryMovie && Number.isFinite(libraryMovie.id) && libraryMovie.id > 0
      ? libraryMovie.id
      : null,
  );

  const subtitleModalTitle = $derived.by(() => {
    if (!movie) return libraryMovie?.title || 'Movie Subtitles';
    const yr = getYear(movie.release_date);
    return yr ? `${movie.title} (${yr})` : movie.title;
  });

  async function refreshLibraryMatch(tmdbIdNum: number): Promise<RadarrMovie | null> {
    try {
      const allMovies = await fetchAllMovies();
      const found = findMovieInList(allMovies, tmdbIdNum);
      libraryMovie = found;
      return found;
    } catch {
      // Library lookup is best-effort
      return null;
    }
  }

  async function loadData() {
    loading = true;
    libraryMovie = null;
    try {
      const [details, sim, reco] = await Promise.all([
        getMovieDetails(movieId),
        getSimilar('movie', movieId),
        getRecommendations('movie', movieId),
      ]);

      movie = details;
      similar = sim.slice(0, 4);
      const simIds = new Set(similar.map((s) => s.id));
      recommended = reco.filter((r) => !simIds.has(r.id)).slice(0, 4);

      const matched = await refreshLibraryMatch(Number(movieId));
      if (matched && (!movie || movie.title === 'Unknown Subject')) {
        const base: TMDBMovieDetails = movie ?? {
          id: matched.tmdbId || Number(movieId) || 0,
          title: matched.title,
          poster_path: null,
          backdrop_path: null,
          vote_average: 0,
          vote_count: 0,
          release_date: '',
          overview: '',
          tagline: null,
          runtime: 0,
          genres: [],
          status: 'Released',
          revenue: 0,
          budget: 0,
          original_language: 'en',
        };
        movie = {
          ...base,
          title: matched.title,
          overview: base.overview || matched.overview || '',
          release_date: base.release_date || (matched.year ? `${matched.year}-01-01` : ''),
          runtime: base.runtime || matched.runtime || 0,
          status: base.status || matched.status || 'Released',
        };
      }
    } catch (error) {
      console.error('Failed to load movie data:', error);
      toasts.error('Failed to load movie intelligence brief');
    } finally {
      loading = false;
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
    if (id) {
      untrack(() => {
        posterLoaded = false;
        backdropLoaded = false;
        subtitleModalOpen = false;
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

  async function handleAddToLibrary() {
    if (!movie || addingToLibrary) return;
    addingToLibrary = true;
    const tmdbNum = Number(movieId);
    try {
      await post<CommandTicketDto>('/api/library/movies', {
        tmdb_id: tmdbNum,
      });
      toasts.success(`"${movie.title}" added to Embedded Library`);
      await refreshLibraryMatch(tmdbNum);
      if (!libraryMovie) {
        libraryMovie = {
          id: 0,
          title: movie.title,
          tmdbId: tmdbNum,
          monitored: true,
          hasFile: false,
        };
      }
    } catch (e) {
      if (e instanceof ApiError && e.code === 'conflict') {
        toasts.info(`"${movie.title}" is already in your Embedded Library`);
        await refreshLibraryMatch(tmdbNum);
      } else {
        const message = e instanceof Error ? e.message : String(e);
        toasts.error(`Failed to add to library: ${message}`);
      }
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

  function openSubtitlesModal() {
    subtitleModalOpen = true;
  }

  // Get specific release dates (Theatrical, Digital, Physical)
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

  // Get Keywords
  let tags = $derived(movie?.keywords?.keywords || []);

  // Format Score for UI
  function formatScore(score: number) {
    return Math.round(score * 10);
  }

  function handleCollectionClick() {
    if (movie?.belongs_to_collection) {
      goto(resolve('/collection/[id]', { id: String(movie.belongs_to_collection.id) }));
    }
  }

  function goBack() {
    window.history.back();
  }
</script>

<svelte:head>
  <title>{movie?.title ? `${movie.title} - Flasharr` : 'Movie Details - Flasharr'}</title>
</svelte:head>

<div class="media-detail-view" data-view="movie">
  <div class="detail-container">
    <button class="detail-back" type="button" onclick={goBack}>
      <span class="material-icons" aria-hidden="true">arrow_back</span>
      Back
    </button>

    <!-- Hero Section -->
    <div
      class="detail-hero"
      class:skeleton-bg={loading}
      style="background-image: url(/images/placeholder-banner.png)"
    >
      {#if movie?.backdrop_path}
        <div
          class="backdrop-real"
          class:loaded={backdropLoaded}
          style={`background-image: url(${getBackdropUrl(movie.backdrop_path, 'original')})`}
        ></div>
        <img
          src={getBackdropUrl(movie.backdrop_path, 'original')}
          alt=""
          class="hidden-loader"
          onload={() => (backdropLoaded = true)}
        />
      {/if}
      <div class="hero-overlay"></div>
      <div class="hero-content">
        <div class="poster-container glass-panel" class:skeleton={loading}>
          <img
            src={movie?.poster_path
              ? getPosterUrl(movie.poster_path, 'w500')
              : '/images/placeholder-poster.svg'}
            alt={movie?.title || 'Unknown Subject'}
            class="detail-poster"
            class:loaded={posterLoaded || !movie?.poster_path}
            onload={() => (posterLoaded = true)}
          />
        </div>
        <div class="hero-info">
          {#if loading}
            <div class="skeleton skeleton-tagline"></div>
            <div class="skeleton skeleton-title"></div>
            <div class="skeleton skeleton-meta"></div>
          {:else}
            <h1 class="detail-title">{movie?.title || 'Unknown Subject'}</h1>
            {#if movie?.tagline}
              <p class="detail-tagline">{movie.tagline}</p>
            {/if}
            <div class="detail-meta">
              {#if movie}
                {#if getYear(movie.release_date)}
                  <span class="meta-year">{getYear(movie.release_date)}</span>
                {/if}
                {#if movie.vote_average > 0}
                  {#if getYear(movie.release_date)}<span class="meta-divider">•</span>{/if}
                  <span class="meta-rating">
                    <span class="material-icons">star</span>
                    {movie.vote_average.toFixed(1)}
                  </span>
                {/if}
                {#if movie.runtime > 0}
                  <span class="meta-divider">•</span>
                  <span class="meta-runtime">{formatRuntime(movie.runtime)}</span>
                {/if}
                {#if movie.genres.filter((g) => g.name).length > 0}
                  <span class="meta-divider">•</span>
                  <span class="meta-genres">
                    {movie.genres
                      .filter((g) => g.name)
                      .slice(0, 3)
                      .map((g) => g.name)
                      .join(' / ')}
                  </span>
                {/if}
              {:else}
                <span class="meta-year">YYYY-MM-DD</span>
                <span class="meta-divider">•</span>
                <span class="meta-rating">SECURE_LEVEL: OMEGA</span>
              {/if}
            </div>
          {/if}
        </div>
      </div>
    </div>

    <!-- Content Grid -->
    <div class="detail-grid">
      <!-- Main Content -->
      <div class="main-content">
        <section class="mobile-action-panel mobile-action-panel-first">
          {#if inLibrary}
            <Badge variant="success" size="sm">IN LIBRARY</Badge>
          {/if}
          <Button
            icon="manage_search"
            size="md"
            width="100%"
            disabled={loading}
            onclick={handleSmartSearch}>Smart Search</Button
          >
          <Button
            variant="ghost"
            icon="smart_display"
            size="md"
            width="100%"
            disabled={loading}
            onclick={handleWatchTrailer}>Watch Trailer</Button
          >
          <Button
            variant="ghost"
            icon="subtitles"
            size="md"
            width="100%"
            disabled={loading}
            onclick={openSubtitlesModal}>Subtitles (VI/EN)</Button
          >
          {#if !inLibrary && !loading}
            <Button
              variant="ghost"
              icon="library_add"
              size="md"
              width="100%"
              disabled={addingToLibrary}
              onclick={handleAddToLibrary}
              >{addingToLibrary ? 'Adding...' : 'Add to Library'}</Button
            >
          {/if}
        </section>

        {#if !loading && (inLibrary || queryFileId !== null)}
          <section class="subtitles-telemetry-strip" aria-label="Media streams and subtitles">
            <div class="strip-halftone" aria-hidden="true"></div>
            <div class="strip-info">
              <span class="strip-heading">Streams &amp; Subtitles</span>
              {#if libraryMovie?.path}
                <span class="strip-path" title={libraryMovie.path}>{libraryMovie.path}</span>
              {:else}
                <span class="strip-path">
                  {libraryMovie?.hasFile
                    ? 'Media file tracked in Embedded Library'
                    : 'In Embedded Library · search VI/EN subtitles'}
                </span>
              {/if}
            </div>
            <MediaTracksBadges
              fileId={queryFileId}
              hasFile={Boolean(libraryMovie?.hasFile)}
              onOpenModal={openSubtitlesModal}
            />
          </section>
        {/if}

        {#if movie?.belongs_to_collection}
          <div class="collection-intro">
            <button class="collection-banner glass-panel" onclick={handleCollectionClick}>
              <div
                class="banner-bg"
                style={`background-image: url(${getBackdropUrl(movie.belongs_to_collection.backdrop_path, 'w1280')})`}
              ></div>
              <div class="banner-overlay"></div>
              <div class="banner-content">
                <div class="banner-text">
                  <h4 class="collection-title">
                    {movie.belongs_to_collection.name}
                  </h4>
                  <span class="banner-tag">Part of Collection</span>
                </div>
                <div class="banner-view-btn">
                  <span>VIEW</span>
                </div>
              </div>
            </button>
          </div>
        {/if}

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
              <Badge variant="success" size="sm" class="w-full justify-center">
                <span class="material-icons" style="font-size: 13px;">video_library</span>
                IN LIBRARY
              </Badge>
            </div>
          {/if}
          <Button
            icon="manage_search"
            size="md"
            width="100%"
            disabled={loading}
            onclick={handleSmartSearch}>Smart Search</Button
          >
          <Button
            variant="ghost"
            icon="smart_display"
            size="md"
            width="100%"
            disabled={loading}
            onclick={handleWatchTrailer}>Watch Trailer</Button
          >
          <Button
            variant="ghost"
            icon="subtitles"
            size="md"
            width="100%"
            disabled={loading}
            onclick={openSubtitlesModal}>Subtitles (VI/EN)</Button
          >
          {#if !inLibrary && !loading}
            <Button
              variant="ghost"
              icon="library_add"
              size="md"
              width="100%"
              disabled={addingToLibrary}
              onclick={handleAddToLibrary}
              >{addingToLibrary ? 'Adding...' : 'Add to Library'}</Button
            >
          {/if}
        </section>

        <!-- Similar Titles -->
        <section class="related-section">
          <h3 class="section-label">Similar Titles</h3>
          <div class="related-grid">
            {#if loading}
              {#each [1, 2, 3, 4] as idx (idx)}
                <div class="related-card">
                  <div class="related-poster skeleton"></div>
                  <div class="related-info">
                    <div class="skeleton skeleton-small-text"></div>
                    <div class="skeleton skeleton-small-text" style="width: 40%"></div>
                  </div>
                </div>
              {/each}
            {:else if similar.length > 0}
              {#each similar as item (item.id)}
                <MediaCard
                  id={item.id}
                  title={item.title}
                  posterPath={item.poster_path}
                  voteAverage={item.vote_average}
                  releaseDate={item.release_date}
                  overview={item.overview}
                  mediaType="movie"
                />
              {/each}
            {/if}
          </div>
        </section>

        <!-- Recommendations -->
        {#if loading || recommended.length > 0}
          <section class="related-section">
            <h3 class="section-label">Recommended for You</h3>
            <div class="related-grid">
              {#if loading}
                {#each [1, 2, 3, 4] as idx (idx)}
                  <div class="related-card">
                    <div class="related-poster skeleton"></div>
                    <div class="related-info">
                      <div class="skeleton skeleton-small-text"></div>
                      <div class="skeleton skeleton-small-text" style="width: 40%"></div>
                    </div>
                  </div>
                {/each}
              {:else}
                {#each recommended as item (item.id)}
                  <MediaCard
                    id={item.id}
                    title={item.title}
                    posterPath={item.poster_path}
                    voteAverage={item.vote_average}
                    releaseDate={item.release_date}
                    overview={item.overview}
                    mediaType="movie"
                  />
                {/each}
              {/if}
            </div>
          </section>
        {/if}
      </div>

      <!-- Sidebar -->
      <aside class="detail-sidebar">
        <div class="action-panel glass-panel">
          {#if inLibrary}
            <div class="mb-2 w-full">
              <Badge variant="success" size="sm" class="w-full justify-center">
                <span class="material-icons" style="font-size: 13px;">video_library</span>
                IN LIBRARY
              </Badge>
            </div>
          {/if}
          <Button
            icon="manage_search"
            size="md"
            width="100%"
            disabled={loading}
            onclick={handleSmartSearch}>Smart Search</Button
          >
          <Button
            variant="ghost"
            icon="smart_display"
            size="md"
            width="100%"
            disabled={loading}
            onclick={handleWatchTrailer}>Watch Trailer</Button
          >
          <Button
            variant="ghost"
            icon="subtitles"
            size="md"
            width="100%"
            disabled={loading}
            onclick={openSubtitlesModal}>Subtitles (VI/EN)</Button
          >
          {#if !inLibrary && !loading}
            <Button
              variant="ghost"
              icon="library_add"
              size="md"
              width="100%"
              disabled={addingToLibrary}
              onclick={handleAddToLibrary}
              >{addingToLibrary ? 'Adding...' : 'Add to Library'}</Button
            >
          {/if}
        </div>

        <div class="stats-panel glass-panel">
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
              <div class="info-section-label">Release Dates</div>
              {#each Object.entries(releaseInfo) as [type, date] (type)}
                <div class="info-row">
                  <span class="label sub-label">{type}</span>
                  <span class="value">{date}</span>
                </div>
              {/each}
            {:else}
              <div class="info-row">
                <span class="label">Release Date</span>
                <span class="value">{new Date(movie.release_date).toLocaleDateString()}</span>
              </div>
            {/if}

            <div class="info-section-label">Intelligence Scores</div>
            <div class="info-row">
              <span class="label">TMDB SCORE</span>
              <span class="value">{formatScore(movie.vote_average)}%</span>
            </div>
            {#if movie.external_ids?.imdb_id}
              <div class="info-row">
                <span class="label">IMDB SCORE</span>
                <span class="value">{movie.vote_average.toFixed(1)}</span>
              </div>
            {/if}

            <div class="info-section-label">Financials</div>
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

            <div class="info-row">
              <span class="label">Language</span>
              <span class="value">{movie.original_language.toUpperCase()}</span>
            </div>

            <div class="external-links">
              <a
                href="https://www.themoviedb.org/movie/{movie.id}"
                target="_blank"
                rel="noreferrer"
                class="link-icon"
                title="TMDB"
              >
                <img
                  src="https://www.themoviedb.org/assets/2/v4/logos/v2/blue_square_2-d537fb228cf3ded904ef09b136fe3fec72548ebc1fea3fbbd1ad9e36364db38b.svg"
                  alt="TMDB"
                />
              </a>
              {#if movie.external_ids?.imdb_id}
                <a
                  href="https://www.imdb.com/title/{movie.external_ids.imdb_id}"
                  target="_blank"
                  rel="noreferrer"
                  class="link-icon"
                  title="IMDb"
                >
                  <img
                    src="https://upload.wikimedia.org/wikipedia/commons/6/69/IMDB_Logo_2016.svg"
                    alt="IMDb"
                  />
                </a>
              {/if}
            </div>

            {#if inLibrary && libraryMovie}
              <div class="info-section-label">Library Data</div>
              <div class="info-row">
                <span class="label">Monitored</span>
                <span
                  class="value"
                  class:value-mint={Boolean(libraryMovie.monitored)}
                  class:value-muted={!libraryMovie.monitored}
                >
                  {libraryMovie.monitored ? 'Yes' : 'No'}
                </span>
              </div>
              <div class="info-row">
                <span class="label">File Status</span>
                <span
                  class="value"
                  class:value-mint={Boolean(libraryMovie.hasFile)}
                  class:value-danger={!libraryMovie.hasFile}
                >
                  {libraryMovie.hasFile ? 'Acquired' : 'Missing'}
                </span>
              </div>
              {#if libraryMovie.sizeOnDisk && libraryMovie.sizeOnDisk > 0}
                <div class="info-row">
                  <span class="label">On Disk</span>
                  <span class="value">{formatDiskSize(libraryMovie.sizeOnDisk)}</span>
                </div>
              {/if}
            {/if}
          {/if}
        </div>

        {#if tags.length > 0}
          <div class="keywords-panel">
            {#each tags.slice(0, 10) as tag (tag.id)}
              <span class="keyword-tag">{tag.name}</span>
            {/each}
          </div>
        {/if}
      </aside>
    </div>
  </div>
</div>

<SubtitleModal
  open={subtitleModalOpen}
  onClose={() => (subtitleModalOpen = false)}
  title={subtitleModalTitle}
  fileId={queryFileId}
  movieId={catalogMovieId}
  tmdbId={Number(movieId) || null}
  hasFile={Boolean(libraryMovie?.hasFile)}
/>

{#if trailerModalOpen}
  <TrailerPreviewModal
    open={trailerModalOpen}
    title={movie?.title || 'Movie'}
    youtubeKey={trailerKey}
    onClose={() => (trailerModalOpen = false)}
  />
{/if}

<style>
  .media-detail-view {
    width: 100%;
    min-height: calc(100dvh - 80px);
    padding-bottom: max(2rem, env(safe-area-inset-bottom));
    background: var(--cui-surface-1);
    color: var(--cui-text-primary);
  }
  .detail-back {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: var(--cui-touch-min);
    margin: 0.75rem 2rem 0;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--cui-glass-border);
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
  .skeleton-bg {
    position: relative;
    overflow: hidden;
  }
  .skeleton-bg::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
    animation: shimmer 2s infinite linear;
  }
  .skeleton {
    position: relative;
    overflow: hidden;
  }
  .skeleton::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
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
  .skeleton-tagline {
    width: 200px;
    height: 1rem;
    margin-bottom: 0.5rem;
  }
  .skeleton-title {
    width: 400px;
    height: 3.5rem;
    margin-bottom: 1rem;
  }
  .skeleton-meta {
    width: 300px;
    height: 1.2rem;
  }
  .skeleton-text {
    width: 100%;
    height: 1rem;
    margin-bottom: 0.75rem;
  }
  .skeleton-small-text {
    width: 80%;
    height: 0.8rem;
    margin-bottom: 0.4rem;
  }
  .detail-container {
    display: flex;
    flex-direction: column;
  }
  @media (min-width: 768px) {
    .detail-back {
      display: none;
    }
  }
  .detail-hero {
    height: 450px;
    background-size: cover;
    background-position: center;
    position: relative;
    display: flex;
    align-items: flex-end;
    padding: 0 2rem 3rem;
  }
  .hero-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--cui-surface-1) 25%, transparent),
      var(--cui-surface-1)
    );
  }
  .hero-content {
    position: relative;
    z-index: 1;
    display: flex;
    gap: 2.5rem;
    align-items: flex-end;
    width: 100%;
    max-width: 1400px;
    margin: 0 auto;
  }
  .detail-poster {
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .detail-poster.loaded {
    opacity: 1;
  }
  .backdrop-real {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center;
    opacity: 0;
    transition: opacity var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .backdrop-real.loaded {
    opacity: 1;
  }
  .hidden-loader {
    display: none;
  }
  .poster-container {
    width: 220px;
    aspect-ratio: 2/3;
    overflow: hidden;
    box-shadow: var(--cui-shadow-glass);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
    background-image: url(/images/placeholder-poster.svg);
    background-size: cover;
    background-position: center;
  }
  .hero-info {
    flex: 1;
    padding-bottom: 1rem;
  }
  .detail-tagline {
    font-size: var(--cui-text-base);
    font-weight: 500;
    color: var(--cui-text-secondary);
    margin: -0.5rem 0 0.85rem;
    font-family: var(--cui-font-body);
    overflow-wrap: anywhere;
  }
  .detail-title {
    font-size: 3.5rem;
    font-weight: 800;
    margin: 0 0 1rem;
    line-height: 1.1;
    overflow-wrap: anywhere;
    text-shadow: 0 2px 12px color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
  }
  .detail-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 1rem;
    font-size: 0.9rem;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .meta-year {
    color: var(--cui-text-primary);
  }
  .meta-rating {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--cui-gold);
  }
  .meta-rating .material-icons {
    font-size: 16px;
  }
  .detail-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 350px;
    gap: 3rem;
    padding: 3rem 2rem;
    max-width: 1400px;
    margin: 0 auto;
    width: 100%;
  }
  .main-content {
    min-width: 0;
  }
  .subtitles-telemetry-strip {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
    margin-bottom: 2.25rem;
    background: var(--cui-glass);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    overflow: hidden;
  }
  .strip-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }
  .strip-info {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .strip-heading {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .strip-path {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: min(460px, 100%);
  }
  .section-label {
    text-transform: uppercase;
    letter-spacing: 0.15em;
    font-size: 0.75rem;
    color: var(--cui-primary);
    margin-bottom: 1.5rem;
    font-weight: 800;
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .overview-text {
    font-size: 1.1rem;
    line-height: 1.8;
    color: var(--cui-text-secondary);
    margin-bottom: 4rem;
    max-width: 68ch;
  }
  .related-section {
    margin-bottom: 4rem;
  }
  .related-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 1.1rem;
    width: 100%;
    max-width: 100%;
  }
  .detail-sidebar {
    position: relative;
    z-index: 5;
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }
  .mobile-action-panel {
    display: none;
  }
  @media (max-width: 768px) {
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
      gap: 1rem;
    }
    .detail-sidebar {
      display: none;
    }
    .mobile-action-panel {
      display: flex;
      flex-direction: column;
      gap: 0.6rem;
      margin: 0 0 1.25rem;
      padding: 0.9rem;
      border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
      background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-2));
    }
    .mobile-action-panel-late {
      display: none;
    }
    .related-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.9rem;
    }
    .overview-text {
      font-size: 0.95rem;
      line-height: 1.6;
      margin-bottom: 1.5rem;
    }
  }
  .action-panel {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 1.5rem;
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-glass));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    position: relative;
    overflow: hidden;
  }
  .stats-panel {
    padding: 0.5rem 0;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    overflow: hidden;
    position: relative;
  }
  .stats-panel::after {
    content: '';
    position: absolute;
    bottom: 0;
    right: 0;
    width: 20px;
    height: 20px;
    background: linear-gradient(
      135deg,
      transparent 50%,
      color-mix(in srgb, var(--cui-primary) 22%, transparent) 50%
    );
    pointer-events: none;
  }
  .info-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.9rem 1.5rem;
    border-bottom: 1px solid var(--cui-glass-border);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      padding-left var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .info-row:hover {
    background: var(--cui-surface-focus);
    padding-left: 1.75rem;
  }
  .info-row:last-child {
    border-bottom: none;
  }
  .info-row .label {
    font-size: 0.65rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.15em;
    font-family: var(--cui-font-mono);
  }
  .info-row .value {
    font-size: 0.9rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .info-row .value.value-primary {
    color: var(--cui-primary);
  }
  .info-row .value.value-mint {
    color: var(--cui-secondary);
  }
  .info-row .value.value-muted {
    color: var(--cui-text-secondary);
  }
  .info-row .value.value-danger {
    color: var(--cui-danger);
  }
  .external-links {
    display: flex;
    justify-content: center;
    gap: 1.5rem;
    padding: 1.5rem;
    border-top: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
  }
  .link-icon {
    width: 40px;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0.5;
    transition:
      opacity var(--cui-duration-base) var(--cui-ease-standard),
      filter var(--cui-duration-base) var(--cui-ease-standard),
      transform var(--cui-duration-base) var(--cui-ease-standard);
    filter: grayscale(1);
  }
  .link-icon:hover {
    opacity: 1;
    filter: grayscale(0);
    transform: scale(1.1);
  }
  .link-icon img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .collection-intro {
    margin-bottom: 2.5rem;
  }
  .collection-banner {
    width: 100%;
    height: 120px;
    position: relative;
    display: flex;
    align-items: center;
    padding: 0 2.5rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
    overflow: hidden;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      transform var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
    text-align: left;
    clip-path: polygon(
      0% 0%,
      calc(100% - 20px) 0%,
      100% 20px,
      100% 100%,
      20px 100%,
      0% calc(100% - 20px)
    );
  }
  .collection-banner:hover {
    border-color: var(--cui-primary);
    transform: translateY(-2px);
    box-shadow: var(--cui-shadow-glass-hover);
  }
  .banner-bg {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center 30%;
    opacity: 0.65;
    transition: transform var(--cui-duration-glacial) var(--cui-ease-emphasized);
    filter: saturate(1.2) contrast(1.1);
  }
  .collection-banner:hover .banner-bg {
    transform: scale(1.08);
    opacity: 0.8;
  }
  .banner-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      90deg,
      var(--cui-surface-0),
      color-mix(in srgb, var(--cui-surface-0) 80%, transparent) 35%,
      color-mix(in srgb, var(--cui-primary) 8%, transparent)
    );
  }
  .banner-content {
    position: relative;
    z-index: 1;
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .banner-text {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .banner-tag {
    font-size: 0.6rem;
    color: var(--cui-primary);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    font-weight: 800;
    font-family: var(--cui-font-mono);
    opacity: 0.9;
  }
  .collection-title {
    margin: 0;
    font-size: 1.8rem;
    font-weight: 900;
    color: var(--cui-text-primary);
    text-transform: uppercase;
    letter-spacing: 0.02em;
  }
  .banner-view-btn {
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    padding: 0.6rem 1.4rem;
    font-size: 0.65rem;
    font-weight: 900;
    letter-spacing: 0.15em;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    transition:
      background var(--cui-duration-base) var(--cui-ease-standard),
      color var(--cui-duration-base) var(--cui-ease-standard),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
  }
  .collection-banner:hover .banner-view-btn {
    background: var(--cui-primary);
    color: var(--cui-surface-0);
    border-color: var(--cui-primary);
    box-shadow: var(--cui-glow-primary-strong);
  }
  .info-section-label {
    padding: 1rem 1.5rem 0.5rem;
    font-size: 0.6rem;
    font-weight: 900;
    color: var(--cui-primary);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    background: var(--cui-surface-focus);
    border-top: 1px solid color-mix(in srgb, var(--cui-primary) 16%, var(--cui-glass-border));
  }
  .info-row .sub-label {
    font-weight: 500;
    opacity: 0.8;
    padding-left: 0.5rem;
  }
  .keywords-panel {
    margin-top: 1.5rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.5rem;
  }
  .keyword-tag {
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    padding: 0.35rem 0.75rem;
    font-size: 0.65rem;
    font-weight: 600;
    color: var(--cui-text-tertiary);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
    cursor: default;
    clip-path: polygon(
      4px 0%,
      100% 0%,
      100% calc(100% - 4px),
      calc(100% - 4px) 100%,
      0% 100%,
      0% 4px
    );
  }
  .keyword-tag:hover {
    background: var(--cui-surface-active);
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
  }
  @media (max-width: 1024px) {
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
    }
    @media (min-width: 768px) {
      .detail-back {
        display: none;
      }
    }
    .detail-hero {
      height: 350px;
    }
    .detail-title {
      font-size: 2.5rem;
    }
    .collection-banner {
      height: 80px;
      padding: 0 1.5rem;
    }
    .collection-title {
      font-size: 1rem;
    }
  }
  @media (max-width: 768px) {
    .detail-back {
      margin: 0.5rem 1rem 0;
    }
    .detail-meta {
      gap: 0.35rem 0.65rem;
    }
    .meta-divider {
      display: none;
    }
    @media (min-width: 768px) {
      .detail-back {
        display: none;
      }
    }
    .detail-hero {
      height: 350px;
      padding: 0 1rem 2rem;
    }
    .poster-container {
      display: none;
    }
    .detail-title {
      font-size: 2rem;
    }
    .detail-grid {
      padding: 2rem 1rem;
    }
  }
</style>
