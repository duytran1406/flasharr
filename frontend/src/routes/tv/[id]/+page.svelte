<script lang="ts">
  import '$lib/components/media/title-stage.css';
  import { onMount, untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { ErrorState } from '@media-set/core-ui';
  import {
    getTVShowDetails,
    getSeasonDetails,
    getYear,
    getSimilar,
    resolveTvRoute,
    type TMDBEpisode,
    type TMDBTVShowDetails,
    type TMDBTVShow,
    type TMDBSeasonDetails,
  } from '$lib/services/tmdb';
  import { toasts } from '$lib/stores/toasts';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';
  import {
    fetchCardLibraryItems,
    mapToSeries,
    onLibraryRefresh,
    fetchEpisodesBySonarrId,
    findSeriesInList,
    getSeriesPoster,
    type SonarrSeries,
    type SonarrEpisode,
  } from '$lib/stores/arr';
  import { fetchTrailer } from '$lib/api/p0';
  import TrailerPreviewModal from '$lib/components/media/TrailerPreviewModal.svelte';
  import TVDetailHero from '$lib/components/media/TVDetailHero.svelte';
  import TVActionPanel from '$lib/components/media/TVActionPanel.svelte';
  import TVEpisodeList from '$lib/components/media/TVEpisodeList.svelte';
  import { realExternalId } from '$lib/services/libraryCrud';
  import {
    isTmdbRouteSource,
    resolveInitialTvRouteIds,
    tvRouteKey,
  } from '$lib/utils/tvRoute';
  import RelatedMediaSection from '$lib/components/media/RelatedMediaSection.svelte';

  // The /tv/:id route is keyed by TVDB id; legacy TMDB ids are resolved and redirected.
  // Links originating from TMDB-only surfaces pass ?source=tmdb to avoid TVDB/TMDB ID collisions.
  const routeId = $derived(page.params.id as string);
  const routeSource = $derived(page.url.searchParams.get('source'));
  const routeKey = $derived(tvRouteKey(routeId, routeSource));

  let tv = $state<TMDBTVShowDetails | null>(null);
  let ratingSource = $state('TMDB');
  let canonicalTvdbId = $state<number | null>(null);
  let legacyTmdbId = $state<number | null>(null);
  let similar = $state<TMDBTVShow[]>([]);
  let recommended = $state<TMDBTVShow[]>([]);
  let selectedSeason = $state<number | null>(null);
  let seasonDetails = $state<TMDBSeasonDetails | null>(null);
  let loading = $state(true);
  let loadingSeason = $state(false);
  let posterLoaded = $state(false);
  let backdropLoaded = $state(false);

  // Library integration & modal state
  let librarySeries = $state<SonarrSeries | null>(null);
  let sonarrEpisodes = $state<SonarrEpisode[]>([]);
  let inLibrary = $derived(librarySeries !== null);
  let loadError = $state<string | null>(null);
  let trailerModalOpen = $state(false);
  let trailerKey = $state<string | null>(null);

  async function handleWatchTrailer() {
    const idForTrailer = realExternalId(legacyTmdbId ?? tv?.id ?? Number(routeId));
    if (idForTrailer === null) return;
    const tr = await fetchTrailer('tv', idForTrailer);
    trailerKey = tr?.youtube_key ?? null;
    trailerModalOpen = true;
  }

  let loadSeq = 0;
  let seasonLoadSeq = 0;
  let redirectedToKey: string | null = null;
  let verifiedTmdbId = $state<number | null>(null);
  let tmdbSeasonNumbers: number[] = [];

  function formatSeriesStatus(raw?: string): string {
    if (!raw) return 'In Library';
    return raw.charAt(0).toUpperCase() + raw.slice(1);
  }

  function buildLibraryFallbackTv(
    series: SonarrSeries,
    episodes: SonarrEpisode[],
  ): TMDBTVShowDetails {
    const bySeason = new SvelteMap<number, number>();
    let earliestAir = '';
    for (const ep of episodes) {
      if (ep.seasonNumber > 0) {
        bySeason.set(ep.seasonNumber, (bySeason.get(ep.seasonNumber) ?? 0) + 1);
      }
      if (ep.airDateUtc && (!earliestAir || ep.airDateUtc < earliestAir)) {
        earliestAir = ep.airDateUtc;
      }
    }

    let seasons = [...bySeason.entries()]
      .sort(([a], [b]) => a - b)
      .map(([seasonNumber, count]) => ({
        id: seasonNumber,
        name: `Season ${seasonNumber}`,
        overview: '',
        poster_path: null,
        season_number: seasonNumber,
        episode_count: count,
      }));

    if (seasons.length === 0 && (series.statistics?.seasonCount ?? 0) > 0) {
      const count = series.statistics?.seasonCount ?? 0;
      seasons = Array.from({ length: count }, (_, idx) => ({
        id: idx + 1,
        name: `Season ${idx + 1}`,
        overview: '',
        poster_path: null,
        season_number: idx + 1,
        episode_count: 0,
      }));
    }

    const totalEps =
      [...bySeason.values()].reduce((sum, n) => sum + n, 0) || series.statistics?.episodeCount || 0;

    return {
      id: series.tmdbId ?? 0,
      name: series.title,
      poster_path: getSeriesPoster(series),
      backdrop_path: null,
      vote_average: series.rating ?? 0,
      vote_count: 0,
      first_air_date: earliestAir || (series.year ? `${series.year}-01-01` : ''),
      overview: series.overview || '',
      tagline: null,
      genres: (series.genres ?? []).map((name, idx) => ({ id: idx + 1, name })),
      status: formatSeriesStatus(series.status),
      original_language: '',
      number_of_seasons: seasons.length || series.statistics?.seasonCount || 0,
      number_of_episodes: totalEps,
      episode_run_time: [],
      seasons,
      external_ids: {
        imdb_id: null,
        tvdb_id: series.tvdbId ?? null,
        facebook_id: null,
        instagram_id: null,
        twitter_id: null,
      },
    };
  }

  async function loadData(currentRouteId: string, currentRouteSource: string | null) {
    const seq = ++loadSeq;
    loading = true;
    loadError = null;
    tv = null;
    canonicalTvdbId = null;
    legacyTmdbId = null;
    similar = [];
    recommended = [];
    selectedSeason = null;
    seasonDetails = null;
    librarySeries = null;
    sonarrEpisodes = [];
    verifiedTmdbId = null;
    tmdbSeasonNumbers = [];

    const numericId = Number(currentRouteId);
    if (!Number.isFinite(numericId) || numericId <= 0) {
      loadError = 'Invalid series identifier.';
      loading = false;
      return;
    }

    const isTmdbSource = isTmdbRouteSource(currentRouteSource);

    try {
      let allSeries: SonarrSeries[] = [];
      try {
        allSeries = (await fetchCardLibraryItems('series')).map(mapToSeries);
      } catch {
        // Library is optional
      }
      if (seq !== loadSeq) return;

      const initial = await resolveInitialTvRouteIds({
        numericId,
        isTmdbSource,
        allSeries,
        resolveTvRoute,
        findSeriesInList,
      });
      if (seq !== loadSeq) return;

      let matchedSeries = initial.matchedSeries;
      let resolvedTvdbId = initial.resolvedTvdbId;
      const resolvedTmdbId = initial.resolvedTmdbId;
      const shouldCanonicalize = initial.shouldCanonicalize;

      canonicalTvdbId = resolvedTvdbId;
      legacyTmdbId = resolvedTmdbId;
      librarySeries = matchedSeries;

      if (!isTmdbSource && shouldCanonicalize && resolvedTvdbId) {
        redirectedToKey = tvRouteKey(String(resolvedTvdbId), null);
        goto(resolve('/tv/[id]', { id: String(resolvedTvdbId) }), {
          replaceState: true,
          noScroll: true,
        });
      }

      let [fetchedTv, fetchedEpisodes] = await Promise.all([
        resolvedTmdbId ? getTVShowDetails(resolvedTmdbId) : Promise.resolve(null),
        matchedSeries ? fetchEpisodesBySonarrId(matchedSeries.id) : Promise.resolve([]),
      ]);
      if (seq !== loadSeq) return;

      if (isTmdbSource) {
        if (!resolvedTvdbId) {
          resolvedTvdbId = realExternalId(fetchedTv?.external_ids?.tvdb_id ?? null);
        }
        if (!matchedSeries && resolvedTvdbId !== null) {
          matchedSeries = findSeriesInList(allSeries, resolvedTvdbId, resolvedTmdbId);
          if (matchedSeries) {
            fetchedEpisodes = await fetchEpisodesBySonarrId(matchedSeries.id);
            if (seq !== loadSeq) return;
          }
        }
        canonicalTvdbId = resolvedTvdbId;
        legacyTmdbId = resolvedTmdbId;
        librarySeries = matchedSeries;
        if (resolvedTvdbId !== null) {
          redirectedToKey = tvRouteKey(String(resolvedTvdbId), null);
          goto(resolve('/tv/[id]', { id: String(resolvedTvdbId) }), {
            replaceState: true,
            noScroll: true,
          });
        }
      }

      const activeTmdbId = fetchedTv && fetchedTv.id > 0 ? fetchedTv.id : null;
      verifiedTmdbId = activeTmdbId;
      tmdbSeasonNumbers =
        activeTmdbId && fetchedTv ? fetchedTv.seasons.map((s) => s.season_number) : [];

      sonarrEpisodes = fetchedEpisodes;
      ratingSource = fetchedTv?.vote_average ? 'TMDB' : 'Library';
      const effectiveTv =
        fetchedTv ??
        (matchedSeries ? buildLibraryFallbackTv(matchedSeries, fetchedEpisodes) : null);

      if (!effectiveTv) {
        loadError = 'This TV series could not be found in your library or metadata providers.';
        return;
      }

      if (matchedSeries) {
        if (!effectiveTv.poster_path) {
          effectiveTv.poster_path = getSeriesPoster(matchedSeries);
        }
        if (!effectiveTv.status) {
          effectiveTv.status = formatSeriesStatus(matchedSeries.status);
        }
        if (!effectiveTv.vote_average && matchedSeries.rating) {
          effectiveTv.vote_average = matchedSeries.rating;
        }
        if (effectiveTv.genres.length === 0 && matchedSeries.genres?.length) {
          effectiveTv.genres = matchedSeries.genres.map((name, idx) => ({ id: idx + 1, name }));
        }
      }

      tv = effectiveTv;
      if (fetchedEpisodes.length > 0) {
        applySonarrSeasons(fetchedEpisodes);
      }

      const firstSeason = tv.seasons.find((s) => s.season_number > 0) || tv.seasons[0];
      selectedSeason = firstSeason ? firstSeason.season_number : null;
      if (selectedSeason !== null) {
        applySonarrSeason(selectedSeason);
      }

      if (activeTmdbId) {
        const relatedData = await getSimilar('tv', activeTmdbId);
        if (seq !== loadSeq) return;
        similar = relatedData.slice(0, 4);
        const simIds = new Set(similar.map((s) => s.id));
        recommended = relatedData.filter((r: TMDBTVShow) => !simIds.has(r.id)).slice(0, 4);
      }
    } catch (error) {
      if (seq !== loadSeq) return;
      console.error('Failed to load TV data:', error);
      loadError = 'Failed to load TV series details.';
      toasts.error('Unable to load series details. Check your connection and try again.');
    } finally {
      if (seq === loadSeq) {
        loading = false;
      }
    }
  }

  async function loadSeason(seasonNumber: number) {
    const seq = ++seasonLoadSeq;
    loadingSeason = true;
    try {
      const fromSonarr = applySonarrSeason(seasonNumber);
      const canQueryTmdbSeason =
        verifiedTmdbId !== null && verifiedTmdbId > 0 && tmdbSeasonNumbers.includes(seasonNumber);
      const tmdbSeason =
        canQueryTmdbSeason && verifiedTmdbId !== null
          ? await getSeasonDetails(verifiedTmdbId, seasonNumber)
          : null;
      if (seq !== seasonLoadSeq) return;
      if (fromSonarr) {
        if (tmdbSeason) enrichSeasonFromTmdb(tmdbSeason);
        return;
      }
      seasonDetails = tmdbSeason;
    } catch (error) {
      if (seq !== seasonLoadSeq) return;
      console.error('Failed to load season:', error);
      toasts.error(`Unable to load Season ${seasonNumber}. Try selecting it again.`);
    } finally {
      if (seq === seasonLoadSeq) {
        loadingSeason = false;
      }
    }
  }

  function enrichSeasonFromTmdb(tmdbSeason: TMDBSeasonDetails) {
    if (!seasonDetails || tmdbSeason.episodes.length === 0) return;
    const byNumber = new SvelteMap<number, TMDBEpisode>();
    for (const episode of tmdbSeason.episodes) {
      byNumber.set(episode.episode_number, episode);
    }
    seasonDetails = {
      ...seasonDetails,
      episodes: seasonDetails.episodes.map((episode) => {
        const tmdbEpisode = byNumber.get(episode.episode_number);
        if (!tmdbEpisode) return episode;
        return {
          ...episode,
          still_path: episode.still_path ?? tmdbEpisode.still_path,
          overview:
            episode.overview && episode.overview.trim() ? episode.overview : tmdbEpisode.overview,
        };
      }),
    };
  }

  async function applySonarrSeasons(episodes: SonarrEpisode[]) {
    if (!tv || episodes.length === 0) return;
    const bySeason = new SvelteMap<number, SonarrEpisode[]>();
    for (const episode of episodes) {
      if (episode.seasonNumber > 0) {
        const list = bySeason.get(episode.seasonNumber) ?? [];
        list.push(episode);
        bySeason.set(episode.seasonNumber, list);
      }
    }
    if (bySeason.size === 0) return;

    const seasons = [...bySeason.entries()]
      .sort(([a], [b]) => a - b)
      .map(([seasonNumber, list]) => ({
        id: seasonNumber,
        name: `Season ${seasonNumber}`,
        overview: '',
        poster_path: null,
        season_number: seasonNumber,
        episode_count: list.length,
      }));

    tv = {
      ...tv,
      seasons,
      number_of_seasons: seasons.length,
      number_of_episodes: [...bySeason.values()].reduce((sum, list) => sum + list.length, 0),
    } as TMDBTVShowDetails;
  }

  function applySonarrSeason(seasonNumber: number): boolean {
    if (sonarrEpisodes.length === 0) return false;
    const episodes = sonarrEpisodes
      .filter((ep) => ep.seasonNumber === seasonNumber)
      .sort((a, b) => a.episodeNumber - b.episodeNumber)
      .map((ep) => ({
        id: ep.id,
        name: ep.title || `Episode ${ep.episodeNumber}`,
        overview: ep.overview || '',
        still_path: null,
        air_date: ep.airDateUtc || '',
        episode_number: ep.episodeNumber,
        season_number: ep.seasonNumber,
        vote_average: 0,
      }));
    if (episodes.length === 0) return false;
    seasonDetails = {
      id: seasonNumber,
      name: `Season ${seasonNumber}`,
      overview: '',
      poster_path: null,
      season_number: seasonNumber,
      episodes,
    } as TMDBSeasonDetails;
    return true;
  }

  onMount(() =>
    onLibraryRefresh(() => {
      void reloadLibraryState().catch(() => {});
    }),
  );

  async function reloadLibraryState() {
    const requestRoute = routeKey;
    const allSeries = (await fetchCardLibraryItems('series')).map(mapToSeries);
    if (requestRoute !== routeKey) return;
    const matched = findSeriesInList(allSeries, canonicalTvdbId, legacyTmdbId ?? tv?.id ?? null);
    const episodes = matched ? await fetchEpisodesBySonarrId(matched.id) : [];
    if (requestRoute !== routeKey) return;
    librarySeries = matched;
    sonarrEpisodes = episodes;
    if (sonarrEpisodes.length > 0) {
      await applySonarrSeasons(sonarrEpisodes);
    }
    if (selectedSeason !== null) {
      await loadSeason(selectedSeason);
    }
  }

  function tvdbIdForSearch(show: TMDBTVShowDetails): string | undefined {
    const clean = realExternalId(canonicalTvdbId ?? show.external_ids?.tvdb_id ?? null);
    return clean ? String(clean) : undefined;
  }

  function tmdbIdForSearch(show: TMDBTVShowDetails): string {
    const candidate = realExternalId(
      verifiedTmdbId ?? legacyTmdbId ?? (show.id > 0 ? show.id : null),
    );
    return candidate ? String(candidate) : '';
  }

  function handleSmartSearch(target?: { season?: number; episode?: number }) {
    if (!tv) return;
    if (target?.season !== undefined && target?.episode !== undefined) {
      ui.openSmartSearch(
        {
          tmdbId: tmdbIdForSearch(tv),
          tvdbId: tvdbIdForSearch(tv),
          imdbId: tv.external_ids?.imdb_id || undefined,
          type: 'tv',
          title: tv.name,
          year: getYear(tv.first_air_date) ?? undefined,
          season: target.season,
          episode: target.episode,
        },
        { mode: 'target' },
      );
      return;
    }
    ui.openSmartSearch(
      {
        tmdbId: tmdbIdForSearch(tv),
        tvdbId: tvdbIdForSearch(tv),
        imdbId: tv.external_ids?.imdb_id || undefined,
        type: 'tv',
        title: tv.name,
        year: getYear(tv.first_air_date) ?? undefined,
        season: target?.season ?? selectedSeason ?? 1,
      },
      { mode: 'season' },
    );
  }

  function handleEpisodeSearch(episode: TMDBEpisode) {
    if (!tv) return;
    ui.openSmartSearch(
      {
        tmdbId: tmdbIdForSearch(tv),
        tvdbId: tvdbIdForSearch(tv),
        imdbId: tv.external_ids?.imdb_id || undefined,
        type: 'tv',
        title: tv.name,
        year: getYear(tv.first_air_date) ?? undefined,
        season: episode.season_number,
        episode: episode.episode_number,
      },
      { mode: 'target' },
    );
  }

  function getEpisodeAcquisition(seasonNum: number, episodeNum: number): boolean | null {
    if (!inLibrary || sonarrEpisodes.length === 0) return null;
    const ep = sonarrEpisodes.find(
      (e) => e.seasonNumber === seasonNum && e.episodeNumber === episodeNum,
    );
    return ep ? ep.hasFile : null;
  }

  let libraryProgress = $derived.by(() => {
    if (!librarySeries?.statistics) return null;
    const stats = librarySeries.statistics;
    if (!stats.episodeCount || stats.episodeCount === 0) return null;
    return {
      acquired: stats.episodeFileCount || 0,
      total: stats.episodeCount,
      pct: Math.round(((stats.episodeFileCount || 0) / stats.episodeCount) * 100),
      sizeOnDisk: stats.sizeOnDisk || 0,
    };
  });

  let contentRating = $derived.by(() => {
    if (!tv?.content_ratings) return 'N/A';
    const us = tv.content_ratings.results.find((r) => r.iso_3166_1 === 'US');
    return us ? us.rating : 'NR';
  });

  let tags = $derived(tv?.keywords?.results || []);

  $effect(() => {
    void routeKey;
    pageHeader.set({
      kind: 'title',
      icon: 'tv',
      title: tv?.name || 'Series Details',
      backHref: '/discover',
    });
  });

  $effect(() => {
    const id = routeId;
    const source = routeSource;
    const key = routeKey;
    if (id) {
      const skippedRedirect = redirectedToKey;
      redirectedToKey = null;
      if (skippedRedirect === key) {
        return;
      }
      untrack(() => {
        posterLoaded = false;
        backdropLoaded = false;
        void loadData(id, source);
      });
    }
  });

  $effect(() => {
    const season = selectedSeason;
    const ready = !loading && season !== null && tv !== null;
    if (ready && season !== null) {
      untrack(() => {
        void loadSeason(season);
      });
    }
  });
</script>

<svelte:head>
  <title>{tv?.name ? `${tv.name} - Flasharr` : 'TV Series - Flasharr'}</title>
</svelte:head>

<div class="media-detail-view title-view" data-view="tv" aria-busy={loading || loadingSeason}>
  <div class="detail-container">
    {#if !loading && loadError && !tv}
      <div class="detail-error-wrap">
        <ErrorState
          title="TV series unavailable"
          message={loadError}
          showRetry
          onRetry={() => loadData(routeId, routeSource)}
        />
      </div>
    {:else}
      <TVDetailHero
        {tv}
        {loading}
        onWatchTrailer={realExternalId(verifiedTmdbId ?? legacyTmdbId ?? (tv && tv.id > 0 ? tv.id : null)) !== null
          ? handleWatchTrailer
          : undefined}
        bind:posterLoaded
        bind:backdropLoaded
      />

      <div class="detail-grid">
        <div class="main-content">
          <section class="overview-section">
            <h2 class="section-label cui-heading">Overview</h2>
            {#if loading}
              <div class="skeleton skeleton-text"></div>
              <div class="skeleton skeleton-text"></div>
              <div class="skeleton skeleton-text" style="width:60%"></div>
            {:else if tv}
              <p class="overview-text">
                {tv.overview || 'No overview available.'}
              </p>
            {/if}
          </section>

          <TVEpisodeList
            {tv}
            {loading}
            {loadingSeason}
            {seasonDetails}
            onSeasonChange={(season) => {
              selectedSeason = season;
            }}
            onEpisodeSearch={handleEpisodeSearch}
            {getEpisodeAcquisition}
            bind:selectedSeason
          />

          <RelatedMediaSection
            title="Similar Titles"
            items={similar.map((s) => ({
              ...s,
              title: s.name,
              release_date: s.first_air_date,
            }))}
            mediaType="tv"
            {loading}
          />

          {#if loading || recommended.length > 0}
            <RelatedMediaSection
              title="Recommended for You"
              items={recommended.map((r) => ({
                ...r,
                title: r.name,
                release_date: r.first_air_date,
              }))}
              mediaType="tv"
              {loading}
            />
          {/if}
        </div>
        <TVActionPanel
          onSmartSearch={() => handleSmartSearch()}
          {loading}
          {inLibrary}
          {librarySeries}
          {libraryProgress}
          {contentRating}
          {tags}
          {tv}
          {ratingSource}
        />
      </div>
    {/if}
  </div>
</div>

{#if trailerModalOpen}
  <TrailerPreviewModal
    open={trailerModalOpen}
    title={tv?.name || 'TV Series'}
    youtubeKey={trailerKey}
    onClose={() => (trailerModalOpen = false)}
  />
{/if}

<style>
  .skeleton {
    position: relative;
    overflow: hidden;
    max-width: 100%;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  .skeleton:after {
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
  .skeleton-text {
    width: 100%;
    height: 1rem;
    margin-bottom: var(--cui-space-sm);
  }
  .detail-error-wrap {
    max-width: 720px;
    width: 100%;
    margin: var(--cui-space-xl) auto;
    padding: 0 var(--cui-screen-margin);
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton::after {
      animation: none;
    }
  }
</style>
