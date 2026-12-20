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
  import { fetchTrailer } from '$lib/api/p0';
  import TrailerPreviewModal from '$lib/components/media/TrailerPreviewModal.svelte';
  import TVDetailHero from '$lib/components/media/TVDetailHero.svelte';
  import TVActionPanel from '$lib/components/media/TVActionPanel.svelte';
  import TVEpisodeList from '$lib/components/media/TVEpisodeList.svelte';
  import TitleManagementDeck from '$lib/components/media/TitleManagementDeck.svelte';
  import { realExternalId } from '$lib/components/media/libraryCrud';
  import { tvArrController } from '$lib/components/media/libraryTitleController.svelte';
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

  // Library integration & modal state
  let librarySeries = $state<SonarrSeries | null>(null);
  let sonarrEpisodes = $state<SonarrEpisode[]>([]);
  let inLibrary = $derived(librarySeries !== null);
  let loadError = $state<string | null>(null);
  let trailerModalOpen = $state(false);
  let trailerKey = $state<string | null>(null);
  let filesModalOpen = $state(false);
  let editModalOpen = $state(false);
  let addModalOpen = $state(false);

  async function handleWatchTrailer() {
    const idForTrailer = realExternalId(legacyTmdbId ?? tv?.id ?? Number(routeId));
    if (idForTrailer === null) return;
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
        const resolvableId = realExternalId(numericId);
        const route = resolvableId !== null ? await resolveTvRoute(resolvableId) : null;
        if (seq !== loadSeq) return;
        if (route) {
          resolvedTvdbId = route.canonical_tvdb_id > 0 ? route.canonical_tvdb_id : null;
          resolvedTmdbId = route.legacy_tmdb_id > 0 ? route.legacy_tmdb_id : null;
          shouldCanonicalize = Boolean(
            !route.is_canonical_tv_route && resolvedTvdbId && resolvedTvdbId !== numericId,
          );
          matchedSeries = findSeriesInList(allSeries, resolvedTvdbId, resolvedTmdbId);
        } else {
          resolvedTmdbId = resolvableId;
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

  async function reloadLibraryState() {
    const allSeries = await fetchAllSeries();
    const matched = findSeriesInList(allSeries, canonicalTvdbId, legacyTmdbId ?? tv?.id ?? null);
    librarySeries = matched;
    sonarrEpisodes = matched ? await fetchEpisodesBySonarrId(matched.id) : [];
    if (sonarrEpisodes.length > 0) {
      await applySonarrSeasons(sonarrEpisodes);
    }
    if (selectedSeason !== null) {
      await loadSeason(selectedSeason);
    }
  }

  async function handleLibraryAdded(libraryId: number | null) {
    await reloadLibraryState();
    if (!librarySeries && libraryId && tv) {
      librarySeries = { id: libraryId, title: tv.name, monitored: true } as SonarrSeries;
    }
  }

  async function handleLibraryRemoved() {
    librarySeries = null;
    sonarrEpisodes = [];
    await reloadLibraryState();
  }

  function handleFilesChanged() {
    void reloadLibraryState();
  }

  const regularSeasons = $derived(
    (tv?.seasons ?? []).map((s) => s.season_number).filter((n) => n > 0),
  );

  const addTmdbId = $derived(
    realExternalId(verifiedTmdbId ?? legacyTmdbId ?? (tv && tv.id > 0 ? tv.id : null)),
  );
  const addTvdbId = $derived(realExternalId(canonicalTvdbId ?? tv?.external_ids?.tvdb_id ?? null));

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
        filesModalOpen = false;
        editModalOpen = false;
        addModalOpen = false;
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
      <div class="top-deck-wrap">
        <TitleManagementDeck
          controller={tvArrController}
          {inLibrary}
          {loading}
          title={tv?.name ?? librarySeries?.title ?? 'TV Series'}
          tmdbId={addTmdbId}
          tvdbId={addTvdbId}
          seasons={regularSeasons}
          episodeProgress={libraryProgress}
          bind:filesModalOpen
          bind:editModalOpen
          bind:addModalOpen
          onChooseRelease={handleSmartSearch}
          onWatchTrailer={addTmdbId !== null ? handleWatchTrailer : undefined}
          onLibraryAdded={handleLibraryAdded}
          onRemoved={handleLibraryRemoved}
          onFilesChanged={handleFilesChanged}
        />
      </div>

      <TVDetailHero {tv} {loading} {libraryProgress} bind:posterLoaded bind:backdropLoaded />

      <div class="detail-grid">
        <div class="main-content">
          <section class="overview-section">
            <h3 class="section-label">Overview</h3>
            {#if loading}
              <div class="skeleton skeleton-text"></div>
              <div class="skeleton skeleton-text"></div>
              <div class="skeleton skeleton-text" style="width:60%"></div>
            {:else if tv}
              <p class="overview-text">
                {tv.overview || tvArrController.overview || 'No overview available.'}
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
            librarySeriesId={librarySeries?.id ?? null}
            onFilesChanged={handleFilesChanged}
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
          {loading}
          {inLibrary}
          {librarySeries}
          {libraryProgress}
          {contentRating}
          {tags}
          {tv}
          onWatchTrailer={addTmdbId !== null ? handleWatchTrailer : undefined}
          onOpenAddModal={() => (addModalOpen = true)}
          onOpenEditModal={() => (editModalOpen = true)}
          onOpenFilesModal={() => (filesModalOpen = true)}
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
  .top-deck-wrap {
    width: 100%;
    max-width: 1400px;
    margin: 0 auto;
    padding: 1rem 2rem 0.75rem;
  }
  .top-deck-wrap :global(.title-deck) {
    margin-bottom: 0;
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
  @media (max-width: 1024px) {
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (max-width: 768px) {
    .detail-back {
      margin: 0.5rem 1rem 0;
    }
    .top-deck-wrap {
      padding: 0.75rem 1rem 0.65rem;
    }
    .detail-grid {
      grid-template-columns: minmax(0, 1fr);
      gap: 1.5rem;
      padding: 1.5rem 1rem;
    }
    .overview-text {
      font-size: 0.95rem;
      line-height: 1.6;
      margin-bottom: 1.75rem;
    }
  }
  @media (max-width: 480px) {
    .detail-grid {
      padding: 1.25rem 0.75rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton::after {
      animation: none;
    }
  }
</style>
