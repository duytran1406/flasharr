<script lang="ts">
  import { ArrowRight, Bookmark, Captions, ExternalLink, Play, Star } from 'lucide-svelte';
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

<div class="media-detail-view" data-view="movie">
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
          <div class="poster-container glass-panel" class:skeleton={loading}>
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
                      ? 'Stop monitoring this title'
                      : 'Monitor this title'}
                    disabled={movieArrController.togglingMonitor}
                    onclick={() => movieArrController.toggleMonitored()}
                  >
                    <Bookmark
                      size={20}
                      fill={movieArrController.monitored ? 'currentColor' : 'none'}
                      aria-hidden="true"
                    />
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
                      <Star size={16} aria-hidden="true" />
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

      {#snippet titleDeck()}
        <div class="top-deck-wrap" class:discovery-deck={!inLibrary}>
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
      {/snippet}
      {#if inLibrary}{@render titleDeck()}{/if}

      <!-- Content Grid -->
      <div class="detail-grid">
        <!-- Structured Media & Details Sidebar -->
        <aside class="detail-sidebar">
          {#if inLibrary}
            <div class="action-panel glass-panel">
              <div class="sidebar-card-title">Media</div>
              {#if realTmdbId !== null}
                <Button
                  variant="ghost"
                  size="sm"
                  width="100%"
                  disabled={loading}
                  onclick={handleWatchTrailer}
                  ><Play size={16} aria-hidden="true" /> Watch Trailer</Button
                >
              {/if}

              <Button
                variant="ghost"
                size="sm"
                width="100%"
                disabled={loading}
                onclick={openSubtitlesModal}
                ><Captions size={16} aria-hidden="true" /> Subtitles (VI/EN)</Button
              >
            </div>
          {:else}
            {@render titleDeck()}
          {/if}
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

              {#if movie.vote_average > 0}
                <div class="info-row">
                  <span class="label">{ratingSource} rating</span>
                  <span class="value">{movie.vote_average.toFixed(1)} / 10</span>
                </div>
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
                      class="ext-link-pill"
                      aria-label="Open on TMDB"
                    >
                      <span>TMDB</span>
                      <ExternalLink size={16} aria-hidden="true" />
                    </a>
                  {/if}
                  {#if effectiveImdbId}
                    <a
                      href="https://www.imdb.com/title/{effectiveImdbId}"
                      target="_blank"
                      rel="noreferrer"
                      class="ext-link-pill is-gold"
                      aria-label="Open on IMDb"
                    >
                      <span>IMDb</span>
                      <ExternalLink size={16} aria-hidden="true" />
                    </a>
                  {/if}
                </div>
              {/if}

              {#if inLibrary && libraryMovie}
                <div class="info-section-label">IN LIBRARY</div>
                <div class="info-row">
                  <span class="label">Monitoring</span>
                  <span
                    class="value"
                    class:value-mint={movieMonitored}
                    class:value-muted={!movieMonitored}
                  >
                    {movieMonitored ? 'On' : 'Off'}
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
        <div class="main-content">
          {#if !loading && (inLibrary || effectiveFileId !== null)}
            <section
              class="media-file-card glass-panel"
              aria-label="Movie files and streams summary"
            >
              <div class="card-head">
                <div class="strip-title-line">
                  <span class="card-head-title">Media File &amp; Streams</span>
                  <Badge variant={effectiveHasFile ? 'success' : 'warning'} size="xs">
                    {effectiveHasFile ? 'On Disk' : 'Missing'}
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
              </div>
              {#if effectiveFilePath}
                <div class="strip-path" title={effectiveFilePath}>{effectiveFilePath}</div>
              {:else}
                <div class="strip-path">
                  {effectiveHasFile
                    ? 'Media file tracked in Embedded Library'
                    : 'No file on disk. Search for a release or import a local file.'}
                </div>
              {/if}
              <div class="strip-controls">
                <MediaTracksBadges
                  fileId={effectiveFileId}
                  hasFile={effectiveHasFile}
                  onOpenModal={openSubtitlesModal}
                />
              </div>
            </section>
          {/if}

          <section class="overview-card glass-panel">
            <h2 class="section-label">Overview</h2>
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
                    <h2 class="collection-title">
                      {movie.belongs_to_collection.name}
                    </h2>
                  </div>
                  <span class="banner-view-btn">
                    <span>View Collection</span>
                    <ArrowRight size={16} aria-hidden="true" />
                  </span>
                </div>
              </a>
            </div>
          {/if}

          <!-- Similar Titles -->
          {#if loading || similar.length > 0}
            <section class="related-section">
              <h2 class="section-label">Similar Titles</h2>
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
              <h2 class="section-label">Recommended for You</h2>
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
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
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
    width: min(100%, 200px);
    height: 1rem;
    margin-bottom: 0.5rem;
  }
  .skeleton-title {
    width: min(100%, 400px);
    height: 3.5rem;
    margin-bottom: 1rem;
  }
  .skeleton-meta {
    width: min(100%, 300px);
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
    padding: 1.5rem 2rem 0;
  }
  .top-deck-wrap.discovery-deck {
    padding: 0;
  }
  .top-deck-wrap :global(.title-deck) {
    margin-bottom: 0;
  }
  .detail-hero {
    min-height: 450px;
    background-size: cover;
    background-position: center;
    position: relative;
    display: flex;
    align-items: flex-end;
    padding: 3rem 2rem;
  }
  .hero-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      rgba(1, 2, 3, 0.35),
      rgba(1, 2, 3, 0.85),
      var(--cui-surface-0)
    );
  }
  .hero-content {
    position: relative;
    z-index: 1;
    display: flex;
    gap: 2.25rem;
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
    background-position: center 22%;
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
    clip-path: none;
    box-shadow: 0 20px 50px var(--ux-shadow-strong);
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
    font: 800 clamp(2rem, 4vw, 3.5rem)/1.1 var(--cui-font-heading);
    margin: 0;
    overflow-wrap: anywhere;
    text-shadow: 0 2px 12px color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
  }
  .detail-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.75rem;
    overflow-wrap: anywhere;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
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
  .detail-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 350px;
    gap: 1.75rem;
    padding: 1.5rem 2rem 3rem;
    max-width: 1400px;
    margin: 0 auto;
    width: 100%;
    align-items: start;
  }
  .main-content {
    grid-area: 1 / 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
  }
  .media-file-card,
  .overview-card {
    padding: clamp(1rem, 2vw, 1.5rem);
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: var(--cui-space-sm);
    overflow-wrap: anywhere;
  }
  .card-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem 0.75rem;
  }
  .card-head-title {
    font-size: 0.78rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-primary);
  }
  .strip-title-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }
  .strip-size {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }
  .strip-path {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    overflow-wrap: anywhere;
    min-width: 0;
  }
  .strip-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
  .section-label {
    font: 800 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.13em;
    margin: 0 0 0.75rem;
    color: var(--cui-primary);
  }
  .overview-card .section-label {
    margin: 0;
  }
  .overview-text {
    font-size: 0.98rem;
    line-height: 1.7;
    color: var(--cui-text-secondary);
    margin: 0;
    max-width: 68ch;
  }
  .related-section {
    container-type: inline-size;
    margin-top: 0.5rem;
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
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    min-width: 0;
  }
  .action-panel {
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .action-panel::before {
    inset: 0 auto 0 0;
    width: 4px;
    height: auto;
    background: var(--cui-primary);
    box-shadow: 0 0 15px var(--cui-primary);
  }
  .action-panel :global(.flasharr-btn) {
    width: 100%;
    min-height: var(--cui-touch-min);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 25%, var(--cui-glass-border));
  }
  .sidebar-card-title,
  .info-section-label {
    font: 800 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.13em;
    color: var(--cui-primary);
    margin: 0;
  }
  .stats-panel {
    padding: 0.5rem 1.25rem;
  }
  .info-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    padding: 0.625rem 0;
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .info-row:last-child {
    border-bottom: none;
  }
  .info-row .label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }
  .info-row .value {
    font-size: 0.84rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    text-align: end;
    overflow-wrap: anywhere;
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
  .info-section-label {
    padding: var(--cui-space-md) 0 var(--cui-space-xxs);
    font-variant-caps: all-small-caps;
    letter-spacing: 0.03em;
  }
  .external-links {
    display: flex;
    gap: 0.6rem;
    padding: 0.75rem 0;
    flex-wrap: wrap;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 40%, transparent);
  }
  .ext-link-pill {
    flex: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-height: var(--cui-touch-min);
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-primary);
    text-decoration: none;
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
    font-weight: 700;
    transition:
      border-color 150ms var(--cui-ease-standard),
      background 150ms var(--cui-ease-standard);
  }
  .ext-link-pill.is-gold {
    color: var(--cui-gold);
  }
  .ext-link-pill:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  @media (hover: hover) {
    .ext-link-pill:hover {
      border-color: var(--cui-primary);
      background: var(--cui-surface-hover);
    }
  }
  .collection-intro {
    margin: 0;
  }
  .collection-banner {
    text-decoration: none;
    width: 100%;
    min-height: 104px;
    position: relative;
    display: flex;
    align-items: center;
    padding: 1.15rem 1.5rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
    overflow: hidden;
    cursor: pointer;
    text-align: start;
    transition:
      border-color 150ms var(--cui-ease-standard),
      transform 150ms var(--cui-ease-standard);
  }
  .collection-banner:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  @media (hover: hover) {
    .collection-banner:hover {
      border-color: var(--cui-primary);
      transform: translateY(-1px);
    }
    .collection-banner:hover .banner-bg {
      transform: scale(1.04);
      opacity: 0.65;
    }
    .collection-banner:hover .banner-view-btn {
      background: var(--cui-primary);
      color: var(--cui-surface-0);
      border-color: var(--cui-primary);
    }
  }
  .banner-bg {
    position: absolute;
    inset: 0;
    background-size: cover;
    background-position: center 30%;
    opacity: 0.5;
    transition:
      transform 300ms var(--cui-ease-standard),
      opacity 300ms var(--cui-ease-standard);
  }
  .banner-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-surface-0) 94%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 72%, transparent) 55%,
      color-mix(in srgb, var(--cui-surface-0) 35%, transparent) 100%
    );
  }
  .banner-content {
    position: relative;
    z-index: 1;
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }
  .banner-text {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    min-width: 0;
  }

  .collection-title {
    margin: 0;
    font-size: 1.2rem;
    overflow-wrap: anywhere;
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .banner-view-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
    padding: 0.45rem 0.9rem;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-surface-2) 90%, transparent);
    border: 1px solid var(--cui-glass-border);
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    transition:
      background 150ms var(--cui-ease-standard),
      color 150ms var(--cui-ease-standard),
      border-color 150ms var(--cui-ease-standard);
  }
  .info-row .sub-label {
    font-weight: 500;
    padding-inline-start: 0.45rem;
  }
  .keywords-panel {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .keyword-tag {
    overflow-wrap: anywhere;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    padding: 0.25rem 0.65rem;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  @media (max-width: 1024px) {
    .detail-sidebar {
      display: contents;
    }
    .main-content {
      grid-row: 2;
    }
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
    }
    .poster-container {
      width: 160px;
    }
    .detail-hero {
      min-height: 320px;
    }
    .detail-title {
      font-size: 2.35rem;
    }
  }
  @media (max-width: 768px) {
    .top-deck-wrap {
      padding: 1rem 1rem 0;
    }
    .detail-meta {
      gap: 0.35rem 0.65rem;
    }
    .meta-divider {
      display: none;
    }
    .detail-hero {
      min-height: 260px;
      padding: 2rem 1rem 1.5rem;
    }
    .poster-container {
      display: none;
    }
    .detail-title {
      font-size: 1.85rem;
    }
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
      gap: 1.25rem;
      padding: 1.25rem 1rem 2rem;
    }
    .banner-content {
      flex-direction: column;
      align-items: flex-start;
    }
  }
  @container (max-width: 39rem) {
    .related-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.85rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton-bg::after,
    .skeleton::after,
    .detail-poster,
    .backdrop-real,
    .ext-link-pill,
    .collection-banner,
    .banner-bg,
    .banner-view-btn {
      animation: none;
      transition: none;
    }
  }
</style>
