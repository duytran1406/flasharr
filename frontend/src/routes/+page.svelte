<script lang="ts">
  import { ArrowRight, CalendarRange, Pause, Play, Star, Flame } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';
  import { onMount, untrack } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import { appendTvTmdbSource } from '$lib/utils/tvRoute';
  import Carousel3D from '$lib/components/discover/Carousel3D.svelte';
  import ActiveQueueCard from '$lib/components/dashboard/ActiveQueueCard.svelte';
  import CalendarWidget from '$lib/components/dashboard/CalendarWidget.svelte';
  import DashboardStatusStrip from '$lib/components/dashboard/DashboardStatusStrip.svelte';
  import RecentlyAdded from '$lib/components/dashboard/RecentlyAdded.svelte';
  import NetflowStats from '$lib/components/dashboard/NetflowStats.svelte';
  import {
    mixHeroDiscoveryItems,
    normalizeMediaLookupKey,
    parseQueueMediaInfo,
    summarizeDashboardProviders,
    type HeroDiscoveryItem,
  } from '$lib/components/dashboard/dashboardHelpers';
  import { engineStats, downloadStore, type DownloadTask } from '$lib/stores/downloads.svelte';
  import { get } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
  import type { SystemDoctorReportDto } from '$lib/api/generated/SystemDoctorReportDto';
  import {
    getBackdropUrlOrPlaceholder,
    getMovieDetails,
    getPosterUrl,
    getTVShowDetails,
    searchTMDB,
  } from '$lib/services/tmdb';
  import {
    fetchLibraryOverview,
    onLibraryRefresh,
    libraryOverview,
    fetchArrStatus,
    arrStatus,
    fetchAllMovies,
    fetchAllSeries,
    getMoviePoster,
    getSeriesPoster,
    type RadarrMovie,
    type SonarrSeries,
  } from '$lib/stores/arr';
  import { arrConfigured as hasAnyArrConfig } from '$lib/stores/system';
  import { accountStore } from '$lib/stores/account.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  // Mixed Trending + Popular carousel state
  let allTrendingItems = $state<HeroDiscoveryItem[]>([]);
  let heroIndex = $state(0);
  let autoplay = $state(true);
  let trendingLoading = $state(true);
  let discoveryUnavailable = $state(false);
  let showWeek = $state(true);
  let weekToggle = $state<HTMLButtonElement>();

  // Shared library cache for poster lookup + RecentlyAdded shelf
  let libraryMovies = $state<RadarrMovie[] | null>(null);
  let librarySeries = $state<SonarrSeries[] | null>(null);
  let resolvedQueuePosters = $state<Record<string, string>>({});
  const attemptedPosterLookups = new SvelteSet<string>();

  let doctorReport = $state<SystemDoctorReportDto | null>(null);

  // Speed history for graph (30-second rolling live telemetry)
  let speedHistory = $state<number[]>(Array.from({ length: 30 }, () => 0));
  let sessionPeak = $state(0);
  let sessionTotalBytes = $state(0);

  // Engine stats from WebSocket (with active task fallback before first WS tick)
  let stats = $derived($engineStats);

  let effectiveSpeedBps = $derived.by(() => {
    if (stats.total_speed && stats.total_speed > 0) return stats.total_speed;
    let fallback = 0;
    for (const d of $downloadStore.downloads.values()) {
      if (d.state === 'DOWNLOADING' && d.speed && d.speed > 0) fallback += d.speed;
    }
    return fallback;
  });

  let speedValueParts = $derived.by(() => {
    const bytes = effectiveSpeedBps;
    if (bytes === 0) return { v: '0.0', u: 'MB/s' };
    const k = 1024;
    const sizes = ['B/s', 'KB/s', 'MB/s', 'GB/s', 'TB/s'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    const val = parseFloat((bytes / Math.pow(k, i)).toFixed(i >= 2 ? 1 : 0));
    return { v: val.toString(), u: sizes[i] };
  });

  // Library stats - reactive from store
  let libraryStats = $derived($libraryOverview);

  let sonarrConnected = $derived(
    $arrStatus?.sonarr?.connected ?? libraryStats?.sonarr_connected ?? false,
  );
  let radarrConnected = $derived(
    $arrStatus?.radarr?.connected ?? libraryStats?.radarr_connected ?? false,
  );

  let movieCoverage = $derived(
    libraryStats && libraryStats.movie_count > 0
      ? Math.round(
          ((libraryStats.movie_count - libraryStats.movies_missing) / libraryStats.movie_count) *
            100,
        )
      : 0,
  );
  let episodeCoverage = $derived(
    libraryStats && libraryStats.episodes_with_files + libraryStats.episodes_missing > 0
      ? Math.round(
          (libraryStats.episodes_with_files /
            (libraryStats.episodes_with_files + libraryStats.episodes_missing)) *
            100,
        )
      : 0,
  );

  let avgCoverage = $derived.by(() => {
    if (!libraryStats) return 0;
    const hasMovies = libraryStats.movie_count > 0;
    const hasEps = libraryStats.episodes_with_files + libraryStats.episodes_missing > 0;
    if (hasMovies && hasEps) return Math.round((movieCoverage + episodeCoverage) / 2);
    if (hasMovies) return movieCoverage;
    if (hasEps) return episodeCoverage;
    return 100;
  });

  let hasArrIntegration = $derived($hasAnyArrConfig);

  // Active downloads for queue (standalone + batch items)
  let activeDownloads = $derived.by(() => {
    const state = $downloadStore;
    const ACTIVE_STATES = new Set([
      'DOWNLOADING',
      'IMPORTING',
      'EXTRACTING',
      'STARTING',
      'WAITING',
      'QUEUED',
    ]);

    const standalone = Array.from(state.downloads.values()).filter((d) =>
      ACTIVE_STATES.has(d.state),
    );

    const fromBatches: DownloadTask[] = [];
    for (const items of state.batchItems.values()) {
      for (const item of items) {
        if (ACTIVE_STATES.has(item.state)) fromBatches.push(item);
      }
    }

    const seen = new SvelteSet<string>();
    const all = [...standalone, ...fromBatches].filter((d) => {
      if (seen.has(d.id)) return false;
      seen.add(d.id);
      return true;
    });

    return all
      .sort((a, b) => {
        const priority = (s: string) =>
          s === 'DOWNLOADING' || s === 'IMPORTING' || s === 'EXTRACTING'
            ? 0
            : s === 'STARTING'
              ? 1
              : s === 'WAITING'
                ? 2
                : 3;
        return priority(a.state) - priority(b.state);
      })
      .slice(0, 6);
  });

  // Unified Fshare + Debrid + Indexers provider summary
  let account = $derived(accountStore.primaryFormatted);
  let isAccountVip = $derived(accountStore.isVip);
  let providerSummary = $derived(
    summarizeDashboardProviders(
      account,
      isAccountVip,
      pluginsStore.instances,
      pluginsStore.statuses,
    ),
  );

  // Resolve poster URL synchronously from Library + Trending + Discovery cache
  function queuePosterFor(dl: DownloadTask): string | null {
    const parsed = parseQueueMediaInfo(dl);
    const titleKey = normalizeMediaLookupKey(parsed.cleanTitle);

    if (libraryMovies) {
      const m = libraryMovies.find(
        (movie) =>
          (dl.tmdb_id && movie.tmdbId === dl.tmdb_id) ||
          (titleKey.length >= 2 && normalizeMediaLookupKey(movie.title) === titleKey),
      );
      if (m) {
        const url = getMoviePoster(m);
        if (url) return url;
      }
    }

    if (librarySeries) {
      const s = librarySeries.find(
        (series) =>
          (dl.tvdb_id && series.tvdbId === dl.tvdb_id) ||
          (dl.tmdb_id && series.tmdbId === dl.tmdb_id) ||
          (titleKey.length >= 2 && normalizeMediaLookupKey(series.title) === titleKey),
      );
      if (s) {
        const url = getSeriesPoster(s);
        if (url) return url;
      }
    }

    const trendingHit = allTrendingItems.find(
      (item) =>
        (dl.tmdb_id && item.id === dl.tmdb_id) ||
        (titleKey.length >= 2 && normalizeMediaLookupKey(item.title) === titleKey),
    );
    if (trendingHit?.poster_path) {
      const url = getPosterUrl(trendingHit.poster_path, 'w185');
      if (url) return url;
    }

    const cacheKey = dl.tmdb_id
      ? `id:${parsed.kind}:${dl.tmdb_id}`
      : `q:${parsed.kind}:${titleKey}`;
    return resolvedQueuePosters[cacheKey] || null;
  }

  // Lazy one-time TMDB poster resolution for active queue items not yet in the library
  $effect(() => {
    if (discoveryUnavailable) return;
    const queueSnapshot = activeDownloads;
    for (const dl of queueSnapshot) {
      if (queuePosterFor(dl)) continue;
      const parsed = parseQueueMediaInfo(dl);
      const titleKey = normalizeMediaLookupKey(parsed.cleanTitle);
      if (!dl.tmdb_id && titleKey.length < 2) continue;
      const cacheKey = dl.tmdb_id
        ? `id:${parsed.kind}:${dl.tmdb_id}`
        : `q:${parsed.kind}:${titleKey}`;
      if (attemptedPosterLookups.has(cacheKey)) continue;
      attemptedPosterLookups.add(cacheKey);

      untrack(async () => {
        try {
          let posterPath: string | null = null;
          if (dl.tmdb_id && dl.tmdb_id > 0) {
            if (parsed.kind === 'tv') {
              const tv = await getTVShowDetails(dl.tmdb_id);
              posterPath = tv?.poster_path ?? null;
            } else {
              const movie = await getMovieDetails(dl.tmdb_id);
              posterPath = movie?.poster_path ?? null;
            }
          }
          if (!posterPath && parsed.cleanTitle.length >= 2) {
            const results = await searchTMDB(
              parsed.cleanTitle,
              parsed.kind === 'tv' ? 'tv' : 'movie',
            );
            posterPath = results[0]?.poster_path ?? null;
          }
          const url = getPosterUrl(posterPath, 'w185');
          if (url) {
            resolvedQueuePosters = { ...resolvedQueuePosters, [cacheKey]: url };
          }
        } catch {
          // Best-effort poster lookup; monogram fallback remains clean.
        }
      });
    }
  });

  // Immediate peak capture on WebSocket bursts
  $effect(() => {
    const speedMBps = effectiveSpeedBps / (1024 * 1024);
    if (speedMBps > sessionPeak) {
      untrack(() => {
        sessionPeak = speedMBps;
      });
    }
  });

  onMount(() => {
    pageHeader.set({ kind: 'title', icon: 'dashboard', title: 'Dashboard' });

    // Steady 1-second telemetry clock for accurate session bytes & smooth 30s waveform
    let lastSampleAt = performance.now();
    const telemetryTimer = setInterval(() => {
      const now = performance.now();
      const dtSec = Math.max(0.2, Math.min(3, (now - lastSampleAt) / 1000));
      lastSampleAt = now;
      const bytesPerSec = effectiveSpeedBps;
      const speedMBps = bytesPerSec / (1024 * 1024);
      speedHistory = [...speedHistory.slice(1), speedMBps];
      if (speedMBps > sessionPeak) sessionPeak = speedMBps;
      sessionTotalBytes += Math.round(bytesPerSec * dtSec);
    }, 1000);

    if (!pluginsStore.loaded) {
      pluginsStore.load().catch(() => {});
    }

    const loadLibraryData = () => {
      fetchLibraryOverview();
      fetchArrStatus();
      fetchAllMovies()
        .then((movies) => {
          libraryMovies = movies;
        })
        .catch(() => {});
      fetchAllSeries()
        .then((series) => {
          librarySeries = series;
        })
        .catch(() => {});
    };

    if (hasArrIntegration) {
      loadLibraryData();
    }
    const stopLibraryRefresh = onLibraryRefresh(loadLibraryData);

    get<SystemDoctorReportDto>('/api/system/doctor')
      .then((rep) => {
        doctorReport = rep;
      })
      .catch(() => {});

    // Fetch mixed Trending + Popular Movies and Series for the featured hero stage
    (async () => {
      let unavailableCount = 0;
      let failedCount = 0;
      const fetchList = async (
        path: '/api/discovery/trending' | '/api/discovery/popular',
        kind: 'movie' | 'series',
      ): Promise<HeroDiscoveryItem[]> => {
        try {
          const page = await get<DiscoveryPageDto>(path, { query: { kind, page: 1 } });
          return page.items.map((item) => ({
            id: item.tmdb_id,
            title: item.title,
            backdrop_path: item.backdrop_path ?? item.poster_path,
            poster_path: item.poster_path,
            vote_average: item.vote_average,
            release_date: item.release_date ?? '',
            overview: item.overview ?? '',
            media_type: kind === 'series' ? 'tv' : 'movie',
          }));
        } catch (err) {
          failedCount += 1;
          if (err instanceof ApiError && err.code === 'unavailable') unavailableCount += 1;
          return [];
        }
      };

      try {
        const [trendingMovies, trendingSeries, popularMovies, popularSeries] = await Promise.all([
          fetchList('/api/discovery/trending', 'movie'),
          fetchList('/api/discovery/trending', 'series'),
          fetchList('/api/discovery/popular', 'movie'),
          fetchList('/api/discovery/popular', 'series'),
        ]);
        if (failedCount === 4 && unavailableCount === 4) {
          discoveryUnavailable = true;
        }
        const mixed = mixHeroDiscoveryItems(
          [trendingMovies, trendingSeries, popularMovies, popularSeries],
          16,
        );
        untrack(() => {
          allTrendingItems = mixed;
        });
      } finally {
        trendingLoading = false;
      }
    })();

    return () => {
      clearInterval(telemetryTimer);
      stopLibraryRefresh();
    };
  });

  // React if integrations finish loading after initial mount
  $effect(() => {
    if (hasArrIntegration && !libraryStats) {
      untrack(() => {
        fetchLibraryOverview();
        fetchArrStatus();
        fetchAllMovies()
          .then((movies) => {
            libraryMovies = movies;
          })
          .catch(() => {});
        fetchAllSeries()
          .then((series) => {
            librarySeries = series;
          })
          .catch(() => {});
      });
    }
  });
</script>

<svelte:head>
  <title>Dashboard - Flasharr</title>
</svelte:head>

<div class="dashboard-page">
  <div class="column-a">
    <section class="hero-section" aria-label="Popular and trending movies and series">
      <div class="hero-header">
        <Flame size={18} aria-hidden="true" />
        <h2 class="hero-title">Trending &amp; Popular</h2>
        <div class="hero-right-cluster">
          {#if allTrendingItems.length > 1}
            {#if !prefersReducedMotion.current}
              <button
                type="button"
                class="cui-icon-button"
                aria-label={autoplay ? 'Pause slideshow' : 'Play slideshow'}
                onclick={() => (autoplay = !autoplay)}
              >
                {#if autoplay}<Pause size={16} aria-hidden="true" />{:else}<Play
                    size={16}
                    aria-hidden="true"
                  />{/if}
              </button>
            {/if}
            <span class="hero-slide-counter">
              {String((heroIndex % allTrendingItems.length) + 1).padStart(2, '0')} / {String(
                allTrendingItems.length,
              ).padStart(2, '0')}
            </span>
          {/if}
        </div>
        <a href={resolve('/discover')} class="view-all" aria-label="Explore more">
          <span>Explore more</span>
          <ArrowRight size={14} aria-hidden="true" />
        </a>
      </div>

      <div class="carousel-viewport" id="hero-panel">
        {#if trendingLoading}
          <div class="hero-skeleton" role="status" aria-label="Loading trending titles">
            Loading trending titles…
          </div>
        {:else if allTrendingItems.length > 0}
          <Carousel3D items={allTrendingItems} {autoplay} bind:currentIndex={heroIndex}>
            {#snippet children(item, current)}
              <!-- eslint-disable svelte/no-navigation-without-resolve -- preserving source=tmdb query on resolved /tv/[id] route -->
              <a
                draggable="false"
                tabindex={current ? 0 : -1}
                href={item.media_type === 'tv'
                  ? appendTvTmdbSource(resolve('/tv/[id]', { id: String(item.id) }))
                  : resolve('/movie/[id]', { id: String(item.id) })}
                class="banner-card"
              >
              <!-- eslint-enable svelte/no-navigation-without-resolve -->
                <img
                  src={getBackdropUrlOrPlaceholder(item.backdrop_path, 'w780')}
                  alt=""
                  draggable="false"
                  onerror={(event) => {
                    event.currentTarget.setAttribute('hidden', '');
                  }}
                />
                <div class="banner-overlay" class:has-overview={item.overview}>
                  <div class="overlay-main">
                    <div class="title-row">
                      <h3 class="banner-title" title={item.title}>{item.title}</h3>
                      <span class="banner-year">{item.release_date?.substring(0, 4) || ''}</span>
                    </div>
                    <div class="banner-stats">
                      {#if item.vote_average}
                        <div class="stat-rating">
                          <Star size={14} fill="currentColor" aria-hidden="true" />
                          <span>{item.vote_average.toFixed(1)}</span>
                        </div>
                      {/if}
                      <Badge variant="default" size="xs" noDot>
                        {item.media_type === 'tv' ? 'Series' : 'Movie'}
                      </Badge>
                    </div>
                  </div>
                  {#if item.overview}
                    <p class="expand-overview">{item.overview}</p>
                  {/if}
                </div>
              </a>
            {/snippet}
          </Carousel3D>
        {:else if discoveryUnavailable}
          <div class="hero-empty">
            <strong>Discovery metadata is not configured yet</strong>
            <a href={resolve('/settings')}>Add a TMDB or TheTVDB key in Settings under General</a>
          </div>
        {:else}
          <div class="hero-empty">
            <strong>No trending titles available right now</strong>
            <a href={resolve('/discover')}
              >Open Discover <ArrowRight size={16} aria-hidden="true" /></a
            >
          </div>
        {/if}
      </div>
    </section>

    <DashboardStatusStrip
      {libraryStats}
      {account}
      {isAccountVip}
      {avgCoverage}
      {providerSummary}
      {radarrConnected}
      {sonarrConnected}
      {doctorReport}
      instances={pluginsStore.instances}
      statuses={pluginsStore.statuses}
    />

    <RecentlyAdded
      enabled={sonarrConnected || radarrConnected}
      prefetchedMovies={libraryMovies}
      prefetchedSeries={librarySeries}
    />
  </div>
  <div class="column-b">
    <section class="upcoming-panel bento-card" aria-label="Upcoming schedule">
      <div class="bento-head">
        <button
          class="cui-icon-button"
          type="button"
          bind:this={weekToggle}
          aria-label="Filter schedule by day"
          aria-expanded={showWeek}
          onclick={() => (showWeek = !showWeek)}
        >
          <CalendarRange size={18} aria-hidden="true" />
        </button>
        <h2 class="panel-title">Upcoming</h2>
        <a href={resolve('/calendar')} class="cui-icon-button" aria-label="Open calendar">
          <ArrowRight size={18} aria-hidden="true" />
        </a>
      </div>
      <CalendarWidget
        {showWeek}
        {weekToggle}
        compact
        enabled={sonarrConnected || radarrConnected}
      />
    </section>
    <NetflowStats
      {speedHistory}
      {sessionPeak}
      {sessionTotalBytes}
      currentSpeedValue={speedValueParts.v}
      currentSpeedUnit={speedValueParts.u}
      activeStreams={stats.active_downloads ||
        activeDownloads.filter((d) => d.state === 'DOWNLOADING').length}
    />
    <ActiveQueueCard {activeDownloads} resolvePoster={queuePosterFor} />
  </div>
</div>

<style>
  .dashboard-page {
    display: grid;
    grid-template-columns: minmax(0, 1fr) clamp(280px, 31%, 420px);
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-screen-margin);
    height: 100%;
    min-height: 0;
  }

  .column-a,
  .column-b {
    display: grid;
    gap: var(--cui-space-sm);
    min-width: 0;
    min-height: 0;
    padding-block: 0;
  }
  .column-a {
    container: stage / inline-size;
    grid-template-rows: minmax(220px, 1fr) auto auto;
    overflow: visible;
  }
  .column-b {
    grid-template-rows: minmax(244px, 1.2fr) auto minmax(182px, 1fr);
    overflow: hidden;
  }
  .upcoming-panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .panel-title {
    flex: 1;
  }
  .hero-section {
    min-height: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .hero-header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    min-height: 36px;
    gap: var(--cui-space-xs);
    color: var(--cui-primary);
  }
  .hero-title {
    margin: 0;
    font: 700 var(--cui-text-xl)/1.2 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .hero-right-cluster,
  .view-all {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .hero-right-cluster {
    margin-inline-start: auto;
  }
  .hero-slide-counter {
    font: var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .view-all {
    min-height: var(--cui-control-height);
    margin-inline-start: var(--cui-space-sm);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .carousel-viewport {
    flex: 1;
    min-height: 0;
  }
  .hero-skeleton,
  .hero-empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding-inline: var(--cui-space-md);
    text-align: center;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }
  .hero-empty strong {
    color: var(--cui-text-primary);
  }
  .hero-empty a {
    display: inline-flex;
    align-items: center;
    min-height: var(--cui-control-height);
    gap: var(--cui-space-xxs);
    color: var(--cui-primary);
    font-weight: 600;
  }
  .banner-card {
    position: relative;
    display: block;
    height: 100%;
    overflow: hidden;
    border-radius: inherit;
    background: var(--cui-surface-3);
  }
  .banner-card img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 25%;
  }
  .banner-card:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -4px;
  }
  .banner-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: var(--cui-space-md);
    border-radius: inherit;
    background: linear-gradient(
      to top,
      var(--cui-surface-0),
      color-mix(in srgb, var(--cui-surface-0) 82%, transparent) 27%,
      color-mix(in srgb, var(--cui-surface-0) 60%, transparent) 47%,
      transparent 83%
    );
    box-shadow: inset 0 0 0 1px var(--cui-glass-border);
    transition: background-color var(--cui-duration-base) var(--cui-ease-out);
  }
  .title-row,
  .banner-stats,
  .stat-rating {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
  }
  .title-row {
    margin-bottom: var(--cui-space-xs);
    justify-content: space-between;
  }
  .banner-title,
  .expand-overview {
    margin: 0;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .banner-title {
    font: 700 var(--cui-text-xl)/1.15 var(--cui-font-heading);
    color: var(--cui-text-primary);
    letter-spacing: -0.02em;
    text-shadow: 0 2px 4px var(--cui-surface-0);
  }
  .banner-year {
    font: 600 var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
  }
  .stat-rating {
    gap: var(--cui-space-xxs);
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-gold);
    font-variant-numeric: tabular-nums;
  }
  .expand-overview {
    position: absolute;
    inset: auto var(--cui-space-md) var(--cui-space-md);
    font-size: var(--cui-text-sm);
    line-height: 1.4;
    color: var(--cui-text-primary);
    opacity: 0;
    transform: translateY(var(--cui-space-xs));
  }
  .overlay-main,
  .expand-overview {
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      opacity var(--cui-duration-base) var(--cui-ease-out);
  }
  .banner-card:focus-visible .has-overview {
    background-color: color-mix(in srgb, var(--cui-surface-0) 65%, transparent);
  }
  .banner-card:focus-visible .has-overview .overlay-main {
    transform: translateY(-3.1rem);
  }
  .banner-card:focus-visible .expand-overview {
    opacity: 1;
    transform: none;
  }
  @media (hover: hover) and (pointer: fine) {
    .view-all:hover {
      color: var(--cui-text-primary);
    }
    .banner-card:hover .has-overview {
      background-color: color-mix(in srgb, var(--cui-surface-0) 65%, transparent);
    }
    .banner-card:hover .has-overview .overlay-main {
      transform: translateY(-3.1rem);
    }
    .banner-card:hover .expand-overview {
      opacity: 1;
      transform: none;
    }
  }
  @container stage (width < 670px) {
    .view-all {
      margin: 0;
      min-width: var(--cui-control-height);
      justify-content: center;
    }
    .view-all span {
      display: none;
    }
  }
  @container stage (width < 585px) {
    .hero-title {
      font-size: var(--cui-text-lg);
    }
    .banner-title {
      font-size: var(--cui-text-base);
    }
    .banner-overlay {
      padding: var(--cui-space-sm);
    }
  }
  @media (max-width: 1080px), (max-height: 739px) {
    .dashboard-page {
      height: auto;
      flex: none;
    }
    .column-a {
      display: flex;
      flex-direction: column;
      overflow: visible;
    }
    .hero-section {
      flex: none;
      height: clamp(276px, 38dvh, 360px);
    }
    .column-b {
      overflow: visible;
      grid-template-rows: minmax(240px, auto) auto minmax(180px, auto);
    }
  }
  @media (max-width: 960px) {
    .dashboard-page {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .banner-overlay,
    .overlay-main,
    .expand-overview {
      transition: none;
    }
  }
</style>
