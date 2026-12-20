<script lang="ts">
  import { untrack } from 'svelte';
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
  import { MediaCard } from '$lib/components';
  import MediaTracksBadges from '$lib/components/subtitles/MediaTracksBadges.svelte';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import { Button, Badge, ErrorState } from '@media-set/core-ui';
  import {
    fetchAllMovies,
    formatDiskSize,
    findMovieInList,
    getMoviePoster,
    type RadarrMovie,
  } from '$lib/stores/arr';
  import { fetchTrailer } from '$lib/api/p0';
  import TrailerPreviewModal from '$lib/components/media/TrailerPreviewModal.svelte';
  import TitleManagementDeck from '$lib/components/media/TitleManagementDeck.svelte';
  import type { FilesModalMode } from '$lib/components/media/TitleFilesPanel.svelte';
  import {
    parseLibraryRouteId,
    realExternalId,
    resolveMediaBackdropSrc,
    resolveMediaPosterSrc,
  } from '$lib/components/media/libraryCrud';
  import { movieArrController } from '$lib/components/media/libraryTitleController.svelte';

  const movieId = $derived(page.params.id as string);
  const directLibraryId = $derived(parseLibraryRouteId(movieId));
  const numericMovieId = $derived(directLibraryId === null ? Number(movieId) : 0);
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
    const src = resolveMediaBackdropSrc(movie?.backdrop_path, 'original');
    return src && src !== failedBackdropSrc ? src : null;
  });

  // Library integration & modal state
  let libraryMovie = $state<RadarrMovie | null>(null);
  let inLibrary = $derived(libraryMovie !== null);
  let subtitleModalOpen = $state(false);
  let trailerModalOpen = $state(false);
  let trailerKey = $state<string | null>(null);
  let filesModalOpen = $state(false);
  let filesModalMode = $state<FilesModalMode>('files');
  let renameModalOpen = $state(false);
  let editModalOpen = $state(false);
  let addModalOpen = $state(false);

  const realTmdbId = $derived(realExternalId(libraryMovie?.tmdbId || numericMovieId));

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

  const catalogMovieId = $derived(
    libraryMovie && Number.isFinite(libraryMovie.id) && libraryMovie.id > 0
      ? libraryMovie.id
      : null,
  );

  const subtitleModalTitle = $derived.by(() => {
    if (!movie) return libraryMovie?.title || 'Movie Subtitles';
    const yr = getYear(movie.release_date) || libraryMovie?.year;
    return yr ? `${movie.title} (${yr})` : movie.title;
  });

  async function refreshLibraryMatch(
    tmdbIdNum: number,
    byLibraryId: number | null = directLibraryId,
  ): Promise<RadarrMovie | null> {
    try {
      const allMovies = await fetchAllMovies();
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

      let activeDetails = details;
      let activeRelated = relatedList;

      const matchedRealTmdb = realExternalId(matched?.tmdbId);
      if (!activeDetails && tmdbQueryId === null && matchedRealTmdb !== null) {
        [activeDetails, activeRelated] = await Promise.all([
          getMovieDetails(matchedRealTmdb),
          getSimilar('movie', matchedRealTmdb),
        ]);
      }

      movie = activeDetails;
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
      console.error('Failed to load movie data:', error);
      loadError = 'Unable to load movie details. Check your connection and try again.';
      toasts.error('Unable to load movie details. Check your connection and try again.');
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'movie',
      title: movie?.title || 'Movie Details',
      backHref: inLibrary ? '/library' : '/discover',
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
        filesModalOpen = false;
        renameModalOpen = false;
        editModalOpen = false;
        addModalOpen = false;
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

  $effect(() => {
    const lm = libraryMovie;
    if (lm && lm.id > 0) {
      movieArrController.sync({
        id: lm.id,
        title: lm.title,
        monitored: lm.monitored,
        path: lm.path,
        qualityProfileId: lm.qualityProfileId,
      });
    } else {
      movieArrController.sync(null);
    }
  });

  const managedMovie = $derived(
    libraryMovie !== null && libraryMovie.id > 0 && movieArrController.titleId === libraryMovie.id,
  );
  const movieMonitored = $derived(
    managedMovie ? movieArrController.monitored : Boolean(libraryMovie?.monitored),
  );
  const effectiveFileId = $derived(
    queryFileId ?? (managedMovie ? (movieArrController.primaryFile?.id ?? null) : null),
  );
  const effectiveFilePath = $derived(
    (managedMovie
      ? (movieArrController.primaryFile?.relative_path ??
          movieArrController.primaryFile?.absolute_path ??
          movieArrController.titlePath)
      : null) ??
      libraryMovie?.path ??
      null,
  );
  const effectiveHasFile = $derived(
    managedMovie
      ? movieArrController.hasFile ||
          movieArrController.files.length > 0 ||
          Boolean(libraryMovie?.hasFile)
      : Boolean(libraryMovie?.hasFile),
  );
  const effectiveSizeOnDisk = $derived(
    (managedMovie
      ? (movieArrController.primaryFile?.size_bytes ?? movieArrController.sizeOnDisk)
      : null) ??
      libraryMovie?.sizeOnDisk ??
      null,
  );
  const effectiveQualityName = $derived(
    managedMovie ? (movieArrController.primaryFile?.quality_name ?? null) : null,
  );
  const effectiveOverview = $derived(
    movie?.overview || (managedMovie ? movieArrController.overview : null) || '',
  );
  const effectiveImdbId = $derived(
    movie?.external_ids?.imdb_id || (managedMovie ? movieArrController.imdbId : null) || null,
  );

  async function handleMovieAdded() {
    await refreshLibraryMatch(numericMovieId, directLibraryId);
  }

  async function handleMovieRemoved() {
    libraryMovie = null;
    if (directLibraryId !== null) {
      void goto(resolve('/library'));
      return;
    }
    await refreshLibraryMatch(numericMovieId, directLibraryId);
  }

  function handleMovieFilesChanged() {
    void refreshLibraryMatch(numericMovieId, directLibraryId);
  }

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

  function openSubtitlesModal() {
    subtitleModalOpen = true;
  }

  function openFilesManager(mode: FilesModalMode = 'files') {
    filesModalMode = mode;
    filesModalOpen = true;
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
      <!-- Radarr v5 Full-Width Top Operational Bar -->
      <div class="top-deck-wrap">
        <TitleManagementDeck
          controller={movieArrController}
          {inLibrary}
          {loading}
          title={movie?.title ?? libraryMovie?.title ?? 'Movie'}
          tmdbId={realTmdbId}
          bind:renameModalOpen
          bind:filesModalOpen
          bind:filesModalMode
          bind:editModalOpen
          bind:addModalOpen
          onChooseRelease={() => handleSmartSearch()}
          onWatchTrailer={realTmdbId !== null ? handleWatchTrailer : undefined}
          onOpenSubtitles={openSubtitlesModal}
          onLibraryAdded={handleMovieAdded}
          onRemoved={handleMovieRemoved}
          onFilesChanged={handleMovieFilesChanged}
        />
      </div>

      <!-- Hero Section -->
      <div
        class="detail-hero"
        class:skeleton-bg={loading}
        style="background-image: url(/images/placeholder-banner.png)"
      >
      {#if movieBackdropSrc}
        <div
          class="backdrop-real"
          class:loaded={backdropLoaded}
          style={`background-image: url(${movieBackdropSrc})`}
        ></div>
        <img
          src={movieBackdropSrc}
          alt=""
          class="hidden-loader"
          onload={() => (backdropLoaded = true)}
          onerror={() => {
            failedBackdropSrc = movieBackdropSrc;
            backdropLoaded = false;
          }}
        />
      {/if}
      <div class="hero-overlay"></div>
      <div class="hero-content">
        <div class="poster-container glass-panel" class:skeleton={loading}>
          {#if moviePosterSrc}
            <img
              src={moviePosterSrc}
              alt={movie?.title || 'Movie Poster'}
              class="detail-poster"
              class:loaded={posterLoaded}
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
            <div class="hero-title-row">
              {#if inLibrary && managedMovie}
                <button
                  type="button"
                  class="hero-bookmark-btn"
                  class:is-on={movieArrController.monitored}
                  aria-pressed={movieArrController.monitored}
                  aria-label={movieArrController.monitored
                    ? `Unmonitor ${movie?.title ?? 'movie'}`
                    : `Monitor ${movie?.title ?? 'movie'}`}
                  title={movieArrController.monitored
                    ? 'Monitored (Auto-Grab On) — click to pause'
                    : 'Unmonitored (Paused) — click to monitor'}
                  disabled={movieArrController.togglingMonitor}
                  onclick={() => movieArrController.toggleMonitored()}
                >
                  <span class="material-icons" aria-hidden="true">
                    {movieArrController.monitored ? 'bookmark' : 'bookmark_border'}
                  </span>
                </button>
              {/if}
              <h1 class="detail-title">{movie?.title || libraryMovie?.title || 'Movie'}</h1>
            </div>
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
              {/if}
            </div>
          {/if}
        </div>
      </div>
    </div>

    <!-- Content Grid -->
    <div class="detail-grid">
      <!-- Main Content: Concise File Strip + Movie Info -->
      <div class="main-content">
        {#if !loading && (inLibrary || effectiveFileId !== null)}
          <section class="subtitles-telemetry-strip" aria-label="Movie files and streams summary">
            <div class="strip-halftone" aria-hidden="true"></div>
            <div class="strip-info">
              <div class="strip-title-line">
                <span class="strip-heading">Files</span>
                <Badge variant={effectiveHasFile ? 'success' : 'warning'} size="xs">
                  {effectiveHasFile ? 'Acquired' : 'Missing'}
                </Badge>
                {#if effectiveQualityName}
                  <Badge variant="quality" size="xs">{effectiveQualityName}</Badge>
                {/if}
                {#if managedMovie && effectiveHasFile}
                  <Badge variant={movieArrController.cutoffMet ? 'success' : 'primary'} size="xs">
                    {movieArrController.cutoffMet ? 'Cutoff Met' : 'Upgrade Wanted'}
                  </Badge>
                {/if}
                {#if effectiveSizeOnDisk && effectiveSizeOnDisk > 0}
                  <span class="strip-size">{formatDiskSize(effectiveSizeOnDisk)}</span>
                {/if}
              </div>
              {#if effectiveFilePath}
                <span class="strip-path" title={effectiveFilePath}>{effectiveFilePath}</span>
              {:else}
                <span class="strip-path">
                  {effectiveHasFile
                    ? 'Media file tracked in Embedded Library'
                    : 'No video file on disk yet · run Interactive Search or Manual Import'}
                </span>
              {/if}
            </div>

            <div class="strip-controls">
              <MediaTracksBadges
                fileId={effectiveFileId}
                hasFile={effectiveHasFile}
                onOpenModal={openSubtitlesModal}
              />
              <Button
                size="sm"
                variant="ghost"
                icon="manage_search"
                onclick={() => handleSmartSearch()}
              >
                Interactive Search
              </Button>
              {#if inLibrary}
                <Button
                  size="sm"
                  variant="ghost"
                  icon="folder_special"
                  onclick={() => openFilesManager('files')}
                >
                  Manage Files
                </Button>
              {/if}
            </div>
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
              {effectiveOverview || 'No synopsis is available for this movie yet.'}
            </p>
          {/if}
        </section>

        <!-- Similar Titles -->
        {#if loading || similar.length > 0}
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
              {:else}
                {#each similar as item, idx (item.id || `sim-${idx}`)}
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
                {#each recommended as item, idx (item.id || `rec-${idx}`)}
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

      <!-- Compact Metadata & Media Sidebar -->
      <aside class="detail-sidebar">
        <div class="action-panel glass-panel">
          {#if inLibrary}
            <div class="sidebar-badge-wrap">
              <Badge variant="success" size="sm" class="w-full justify-center">
                <span class="material-icons" style="font-size: 13px;" aria-hidden="true"
                  >video_library</span
                >
                IN LIBRARY
              </Badge>
            </div>
          {:else if !loading && movie && realTmdbId !== null}
            <Button
              icon="library_add"
              size="md"
              width="100%"
              onclick={() => (addModalOpen = true)}
            >
              Add to Library
            </Button>
          {/if}

          {#if realTmdbId !== null}
            <Button
              variant="ghost"
              icon="smart_display"
              size="sm"
              width="100%"
              disabled={loading}
              onclick={handleWatchTrailer}>Watch Trailer</Button
            >
          {/if}

          <Button
            variant="ghost"
            icon="subtitles"
            size="sm"
            width="100%"
            disabled={loading}
            onclick={openSubtitlesModal}>Subtitles (VI/EN)</Button
          >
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
                <span class="value"
                  >{formatReleaseDate(movie.release_date, libraryMovie?.year)}</span
                >
              </div>
            {/if}

            {#if movie.vote_average > 0 || effectiveImdbId}
              <div class="info-section-label">Community Ratings</div>
              {#if movie.vote_average > 0}
                <div class="info-row">
                  <span class="label">TMDB SCORE</span>
                  <span class="value">{formatScore(movie.vote_average)}%</span>
                </div>
              {/if}
              {#if effectiveImdbId && movie.vote_average > 0}
                <div class="info-row">
                  <span class="label">IMDB SCORE</span>
                  <span class="value">{movie.vote_average.toFixed(1)}</span>
                </div>
              {/if}
            {/if}

            {#if movie.budget > 0 || movie.revenue > 0}
              <div class="info-section-label">Box Office</div>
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
                    title="Open on TMDB"
                  >
                    <img
                      src="https://www.themoviedb.org/assets/2/v4/logos/v2/blue_square_2-d537fb228cf3ded904ef09b136fe3fec72548ebc1fea3fbbd1ad9e36364db38b.svg"
                      alt="TMDB"
                    />
                  </a>
                {/if}
                {#if effectiveImdbId}
                  <a
                    href="https://www.imdb.com/title/{effectiveImdbId}"
                    target="_blank"
                    rel="noreferrer"
                    class="link-icon"
                    aria-label="Open on IMDb"
                    title="Open on IMDb"
                  >
                    <img
                      src="https://upload.wikimedia.org/wikipedia/commons/6/69/IMDB_Logo_2016.svg"
                      alt="IMDb"
                    />
                  </a>
                {/if}
              </div>
            {/if}

            {#if inLibrary && libraryMovie}
              <div class="info-section-label">Library Status</div>
              <div class="info-row">
                <span class="label">Auto-Grab</span>
                <span
                  class="value"
                  class:value-mint={movieMonitored}
                  class:value-muted={!movieMonitored}
                >
                  {movieMonitored ? 'Active' : 'Paused'}
                </span>
              </div>
              <div class="info-row">
                <span class="label">File Status</span>
                <span
                  class="value"
                  class:value-mint={effectiveHasFile}
                  class:value-danger={!effectiveHasFile}
                >
                  {effectiveHasFile ? 'Acquired' : 'Missing'}
                </span>
              </div>
              {#if effectiveSizeOnDisk && effectiveSizeOnDisk > 0}
                <div class="info-row">
                  <span class="label">On Disk</span>
                  <span class="value">{formatDiskSize(effectiveSizeOnDisk)}</span>
                </div>
              {/if}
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

<SubtitleModal
  open={subtitleModalOpen}
  onClose={() => (subtitleModalOpen = false)}
  title={subtitleModalTitle}
  fileId={effectiveFileId}
  movieId={catalogMovieId}
  tmdbId={realTmdbId}
  hasFile={effectiveHasFile}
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
  .detail-error-wrap {
    max-width: 720px;
    width: 100%;
    margin: 3rem auto;
    padding: 0 1.5rem;
  }
  .top-deck-wrap {
    width: 100%;
    max-width: 1400px;
    margin: 0 auto;
    padding: 1rem 2rem 0.75rem;
  }
  .top-deck-wrap :global(.title-deck) {
    margin-bottom: 0;
  }
  @media (min-width: 768px) {
    .detail-back {
      display: none;
    }
  }
  .detail-hero {
    height: 430px;
    background-size: cover;
    background-position: center;
    position: relative;
    display: flex;
    align-items: flex-end;
    padding: 0 2rem 2.75rem;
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
    width: 210px;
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
    min-width: 0;
    padding-bottom: 0.75rem;
  }
  .detail-tagline {
    font-size: var(--cui-text-base);
    font-weight: 500;
    color: var(--cui-text-secondary);
    margin: -0.4rem 0 0.85rem;
    font-family: var(--cui-font-body);
    overflow-wrap: anywhere;
  }
  .hero-title-row {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    margin-bottom: 0.9rem;
  }
  .hero-bookmark-btn {
    display: inline-grid;
    place-items: center;
    width: var(--cui-touch-min, 44px);
    height: var(--cui-touch-min, 44px);
    padding: 0;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 70%, var(--cui-glass));
    color: var(--cui-text-tertiary);
    cursor: pointer;
    flex-shrink: 0;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .hero-bookmark-btn .material-icons {
    font-size: 1.55rem;
  }
  .hero-bookmark-btn.is-on {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
  }
  @media (hover: hover) {
    .hero-bookmark-btn:hover:not(:disabled) {
      border-color: var(--cui-primary);
      color: var(--cui-primary);
    }
  }
  .detail-title {
    font-size: 3.25rem;
    font-weight: 800;
    margin: 0;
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
    grid-template-columns: minmax(0, 1fr) 330px;
    gap: 2.5rem;
    padding: 2.25rem 2rem 3rem;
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
    gap: var(--cui-space-sm) var(--cui-space-md);
    padding: 0.85rem 1.05rem;
    margin-bottom: 2rem;
    border-radius: var(--cui-radius-card, 12px);
    background: var(--cui-glass);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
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
    gap: 4px;
    min-width: 0;
    flex: 1 1 240px;
  }
  .strip-title-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
  .strip-heading {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .strip-size {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
  }
  .strip-path {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: min(520px, 100%);
  }
  .strip-controls {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
  .section-label {
    text-transform: uppercase;
    letter-spacing: 0.15em;
    font-size: 0.75rem;
    color: var(--cui-primary);
    margin-bottom: 1.25rem;
    font-weight: 800;
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .overview-text {
    font-size: 1.05rem;
    line-height: 1.75;
    color: var(--cui-text-secondary);
    margin-bottom: 3rem;
    max-width: 68ch;
  }
  .related-section {
    margin-bottom: 3.5rem;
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
    gap: 1.25rem;
    min-width: 0;
  }
  .action-panel {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 1.15rem;
    border-radius: var(--cui-radius-card, 12px);
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-glass));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    position: relative;
    overflow: hidden;
  }
  .sidebar-badge-wrap {
    width: 100%;
    display: flex;
  }
  .sidebar-badge-wrap :global(.badge) {
    width: 100%;
    justify-content: center;
  }
  .stats-panel {
    padding: 0.5rem 0;
    border-radius: var(--cui-radius-card, 12px);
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
    gap: 0.75rem;
    padding: 0.85rem 1.35rem;
    border-bottom: 1px solid var(--cui-glass-border);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      padding-left var(--cui-duration-fast) var(--cui-ease-standard);
  }
  @media (hover: hover) {
    .info-row:hover {
      background: var(--cui-surface-focus);
      padding-left: 1.55rem;
    }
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
    flex-shrink: 0;
  }
  .info-row .value {
    font-size: 0.86rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    text-align: right;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    padding: 1.25rem;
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
    margin-bottom: 2.25rem;
  }
  .collection-banner {
    width: 100%;
    height: 112px;
    position: relative;
    display: flex;
    align-items: center;
    padding: 0 2.25rem;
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
    gap: 0.35rem;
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
    font-size: 1.65rem;
    font-weight: 900;
    color: var(--cui-text-primary);
    text-transform: uppercase;
    letter-spacing: 0.02em;
  }
  .banner-view-btn {
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    padding: 0.55rem 1.25rem;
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
    padding: 0.9rem 1.35rem 0.45rem;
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
    margin-top: 0.5rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.25rem;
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
    .top-deck-wrap {
      padding: 0.75rem 1rem 0.65rem;
    }
    .detail-meta {
      gap: 0.35rem 0.65rem;
    }
    .meta-divider {
      display: none;
    }
    .detail-hero {
      height: 320px;
      padding: 0 1rem 1.75rem;
    }
    .poster-container {
      display: none;
    }
    .detail-title {
      font-size: 2rem;
    }
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
      gap: 1.5rem;
      padding: 1.5rem 1rem;
    }
    .action-panel {
      display: none;
    }
    .related-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.9rem;
    }
    .overview-text {
      font-size: 0.95rem;
      line-height: 1.6;
      margin-bottom: 1.75rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton-bg::after,
    .skeleton::after,
    .detail-poster,
    .backdrop-real,
    .info-row,
    .link-icon,
    .collection-banner,
    .banner-bg,
    .banner-view-btn,
    .keyword-tag {
      animation: none;
      transition: none;
    }
  }
</style>
