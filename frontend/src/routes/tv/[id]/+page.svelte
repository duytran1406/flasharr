<script lang="ts">
  import { untrack } from 'svelte';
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
    getRecommendations,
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
    fetchAllSeries,
    fetchEpisodesBySonarrId,
    findSeriesInList,
    getSeriesPoster,
    type SonarrSeries,
    type SonarrEpisode,
  } from '$lib/stores/arr';
  import { post } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { fetchTrailer } from '$lib/api/p0';
  import TrailerPreviewModal from '$lib/components/media/TrailerPreviewModal.svelte';
  import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';
  import TVDetailHero from '$lib/components/media/TVDetailHero.svelte';
  import TVActionPanel from '$lib/components/media/TVActionPanel.svelte';
  import TVEpisodeList from '$lib/components/media/TVEpisodeList.svelte';
  import RelatedMediaSection from '$lib/components/media/RelatedMediaSection.svelte';

  // The /tv/:id route is keyed by TVDB id; legacy TMDB ids are resolved and redirected.
  const routeId = $derived(page.params.id as string);

  let tv = $state<TMDBTVShowDetails | null>(null);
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

  // Library integration
  let librarySeries = $state<SonarrSeries | null>(null);
  let sonarrEpisodes = $state<SonarrEpisode[]>([]);
  let inLibrary = $derived(librarySeries !== null);
  let addingToLibrary = $state(false);
  let loadError = $state<string | null>(null);
  let trailerModalOpen = $state(false);
  let trailerKey = $state<string | null>(null);

  async function handleWatchTrailer() {
    const idForTrailer = legacyTmdbId ?? tv?.id ?? Number(routeId);
    const tr = await fetchTrailer('tv', idForTrailer);
    trailerKey = tr?.youtube_key ?? null;
    trailerModalOpen = true;
  }

  let loadSeq = 0;
  let seasonLoadSeq = 0;
  let redirectedToId: string | null = null;
  let verifiedTmdbId: number | null = null;
  let tmdbSeasonNumbers: number[] = [];

  function formatSeriesStatus(raw?: string): string {
    if (!raw) return 'In Library';
    return raw.charAt(0).toUpperCase() + raw.slice(1);
  }

  /** Synthesize detail metadata from the Embedded Library catalog when TMDB has no record. */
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

  async function loadData(currentRouteId: string) {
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

    try {
      let allSeries: SonarrSeries[] = [];
      try {
        allSeries = await fetchAllSeries();
      } catch {
        // Library is optional
      }
      if (seq !== loadSeq) return;

      let matchedSeries: SonarrSeries | null = null;
      let resolvedTvdbId: number | null = null;
      let resolvedTmdbId: number | null = null;
      let shouldCanonicalize = false;

      const byTvdb = allSeries.find((s) => s.tvdbId === numericId) ?? null;
      const byTmdb = !byTvdb ? (allSeries.find((s) => s.tmdbId === numericId) ?? null) : null;

      if (byTvdb) {
        matchedSeries = byTvdb;
        resolvedTvdbId = byTvdb.tvdbId ?? numericId;
        resolvedTmdbId = byTvdb.tmdbId && byTvdb.tmdbId > 0 ? byTvdb.tmdbId : null;
      } else if (byTmdb) {
        matchedSeries = byTmdb;
        resolvedTvdbId = byTmdb.tvdbId ?? null;
        resolvedTmdbId = numericId;
        shouldCanonicalize = Boolean(resolvedTvdbId && resolvedTvdbId !== numericId);
      } else {
        const route = await resolveTvRoute(numericId);
        if (seq !== loadSeq) return;
        if (route) {
          resolvedTvdbId = route.canonical_tvdb_id > 0 ? route.canonical_tvdb_id : null;
          resolvedTmdbId = route.legacy_tmdb_id > 0 ? route.legacy_tmdb_id : null;
          shouldCanonicalize = Boolean(
            !route.is_canonical_tv_route && resolvedTvdbId && resolvedTvdbId !== numericId,
          );
          matchedSeries = findSeriesInList(allSeries, resolvedTvdbId, resolvedTmdbId);
        } else {
          resolvedTmdbId = numericId;
        }
      }

      canonicalTvdbId = resolvedTvdbId;
      legacyTmdbId = resolvedTmdbId;
      librarySeries = matchedSeries;

      if (shouldCanonicalize && resolvedTvdbId) {
        redirectedToId = String(resolvedTvdbId);
        goto(resolve('/tv/[id]', { id: redirectedToId }), {
          replaceState: true,
          noScroll: true,
        });
      }

      const [fetchedTv, fetchedEpisodes] = await Promise.all([
        resolvedTmdbId ? getTVShowDetails(resolvedTmdbId) : Promise.resolve(null),
        matchedSeries ? fetchEpisodesBySonarrId(matchedSeries.id) : Promise.resolve([]),
      ]);
      if (seq !== loadSeq) return;

      const activeTmdbId = fetchedTv && fetchedTv.id > 0 ? fetchedTv.id : null;
      verifiedTmdbId = activeTmdbId;
      tmdbSeasonNumbers =
        activeTmdbId && fetchedTv ? fetchedTv.seasons.map((s) => s.season_number) : [];

      sonarrEpisodes = fetchedEpisodes;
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
        const [similarData, recommendedData] = await Promise.all([
          getSimilar('tv', activeTmdbId),
          getRecommendations('tv', activeTmdbId),
        ]);
        if (seq !== loadSeq) return;
        similar = similarData.slice(0, 4);
        const simIds = new Set(similar.map((s) => s.id));
        recommended = recommendedData.filter((r) => !simIds.has(r.id)).slice(0, 4);
      }
    } catch (error) {
      if (seq !== loadSeq) return;
      console.error('Failed to load TV data:', error);
      loadError = 'Failed to load TV series details.';
      toasts.error('Failed to load TV intelligence brief');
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
      toasts.error(`Failed to load Season ${seasonNumber}`);
    } finally {
      if (seq === seasonLoadSeq) {
        loadingSeason = false;
      }
    }
  }

  /** Fill stills/overviews missing from the Sonarr episode list with TMDB data. */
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

  /** Sonarr (TVDB ordering) is authoritative for the season list once the series is in the library. */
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

  /** Build the season view from Sonarr episodes; returns false when Sonarr has none. */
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

  async function handleAddToLibrary() {
    if (!tv || addingToLibrary) return;
    addingToLibrary = true;
    try {
      const effectiveTmdb =
        verifiedTmdbId ??
        (legacyTmdbId && legacyTmdbId > 0 ? legacyTmdbId : null) ??
        (tv.id > 0 ? tv.id : null);
      const ticket = await post<CommandTicketDto>('/api/library/series', {
        tvdb_id: canonicalTvdbId ?? tv?.external_ids?.tvdb_id ?? null,
        tmdb_id: effectiveTmdb,
      });
      toasts.success(`"${tv.name}" added to Sonarr library`);
      librarySeries = { id: Number(ticket.id), title: tv.name } as SonarrSeries;
    } catch (e) {
      if (e instanceof ApiError && e.code === 'conflict') {
        toasts.info(`"${tv.name}" is already in your Sonarr library`);
      } else {
        const message = e instanceof Error ? e.message : String(e);
        toasts.error(`Failed to add to library: ${message}`);
      }
    } finally {
      addingToLibrary = false;
    }
  }

  function tvdbIdForSearch(show: TMDBTVShowDetails): string | undefined {
    if (canonicalTvdbId) return String(canonicalTvdbId);
    return show.external_ids?.tvdb_id ? String(show.external_ids.tvdb_id) : undefined;
  }

  function handleSmartSearch() {
    if (!tv) return;
    ui.openSmartSearch(
      {
        tmdbId: String(legacyTmdbId ?? tv.id),
        tvdbId: tvdbIdForSearch(tv),
        type: 'tv',
        title: tv.name,
        year: getYear(tv.first_air_date) ?? undefined,
        season: selectedSeason || 1,
      },
      { mode: 'season' },
    );
  }

  function handleEpisodeSearch(episode: TMDBEpisode) {
    if (!tv) return;
    ui.openSmartSearch(
      {
        tmdbId: String(legacyTmdbId ?? tv.id),
        tvdbId: tvdbIdForSearch(tv),
        type: 'tv',
        title: tv.name,
        year: getYear(tv.first_air_date) ?? undefined,
        season: episode.season_number,
        episode: episode.episode_number,
      },
      { mode: 'target' },
    );
  }

  /** true = has file, false = missing, null = unknown / not in library. */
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
    pageHeader.set({
      kind: 'title',
      icon: 'tv',
      title: tv?.name || 'Series Details',
      backHref: inLibrary ? '/library' : '/discover',
    });
    return () => {
      pageHeader.set(null);
    };
  });

  $effect(() => {
    const id = routeId;
    if (id) {
      const skippedRedirect = redirectedToId;
      redirectedToId = null;
      if (skippedRedirect === id) {
        return;
      }
      untrack(() => {
        posterLoaded = false;
        backdropLoaded = false;
        void loadData(id);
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

  function goBack() {
    window.history.back();
  }
</script>

<svelte:head>
  <title>{tv?.name ? `${tv.name} - Flasharr` : 'TV Series - Flasharr'}</title>
</svelte:head>

<div class="media-detail-view" data-view="tv">
  <div class="detail-container">
    <button class="detail-back" type="button" onclick={goBack}>
      <span class="material-icons" aria-hidden="true">arrow_back</span>
      Back
    </button>

    {#if !loading && loadError && !tv}
      <div class="detail-error-wrap">
        <ErrorState
          title="TV series unavailable"
          message={loadError}
          showRetry
          onRetry={() => loadData(routeId)}
        />
      </div>
    {:else}
      <TVDetailHero {tv} {loading} {libraryProgress} bind:posterLoaded bind:backdropLoaded />

      <div class="detail-grid">
        <div class="main-content">
          <div class="mobile-action-panel mobile-action-panel-first">
            <TVActionPanel
              {loading}
              {inLibrary}
              {addingToLibrary}
              {librarySeries}
              {libraryProgress}
              {contentRating}
              {tags}
              {tv}
              compact
              onSmartSearch={handleSmartSearch}
              onWatchTrailer={handleWatchTrailer}
              onAddToLibrary={handleAddToLibrary}
            />
          </div>

          <section class="overview-section">
            <h3 class="section-label">Overview</h3>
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

          <div class="mobile-action-panel mobile-action-panel-late">
            <TVActionPanel
              {loading}
              {inLibrary}
              {addingToLibrary}
              {librarySeries}
              {libraryProgress}
              {contentRating}
              {tags}
              {tv}
              compact
              onSmartSearch={handleSmartSearch}
              onWatchTrailer={handleWatchTrailer}
              onAddToLibrary={handleAddToLibrary}
            />
          </div>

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
          {loading}
          {inLibrary}
          {addingToLibrary}
          {librarySeries}
          {libraryProgress}
          {contentRating}
          {tags}
          {tv}
          onSmartSearch={handleSmartSearch}
          onWatchTrailer={handleWatchTrailer}
          onAddToLibrary={handleAddToLibrary}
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
  .detail-error-wrap {
    max-width: 720px;
    width: 100%;
    margin: 3rem auto;
    padding: 0 1.5rem;
  }
  .media-detail-view {
    width: 100%;
    min-height: calc(100dvh - 80px);
    padding-bottom: max(2rem, env(safe-area-inset-bottom));
    background: var(--cui-surface-1);
    color: var(--cui-text-primary);
  }
  .detail-container {
    display: flex;
    flex-direction: column;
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
    border-radius: var(--cui-radius-md);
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
  @media (min-width: 768px) {
    .detail-back {
      display: none;
    }
  }
  .detail-back:hover,
  .detail-back:focus-visible {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }
  .detail-back .material-icons {
    font-size: 1rem;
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
  .overview-section {
    margin-bottom: 0;
  }
  .skeleton {
    position: relative;
    overflow: hidden;
    border-radius: var(--cui-radius-md);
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
  .skeleton-text {
    width: 100%;
    height: 1rem;
    margin-bottom: 0.75rem;
  }
  .mobile-action-panel {
    display: none;
  }
  @media (max-width: 1024px) {
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (max-width: 768px) {
    @media (min-width: 768px) {
      .detail-back {
        display: none;
      }
    }
    .detail-back {
      margin: 0.5rem 1rem 0;
    }
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
      gap: 1rem;
      padding: 2rem 1rem;
    }
    .mobile-action-panel {
      display: flex;
      flex-direction: column;
      gap: 0.6rem;
      margin: 0 0 1.25rem;
      padding: 0.9rem;
      border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
      background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-2));
      border-radius: var(--cui-radius-md);
    }
    .mobile-action-panel-late {
      display: none;
    }
  }
  @media (max-width: 480px) {
    .detail-grid {
      padding: 1.5rem 0.75rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton::after {
      animation: none;
    }
  }
</style>
