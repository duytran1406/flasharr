<script lang="ts">
  import { ArrowRight, CalendarDays, Pause, Play, Star, TrendingUp } from 'lucide-svelte';
  import { onMount, untrack } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import Carousel3D from '$lib/components/Carousel3D.svelte';
  import ActiveQueueCard from '$lib/components/dashboard/ActiveQueueCard.svelte';
  import CalendarWidget from '$lib/components/dashboard/CalendarWidget.svelte';
  import DashboardStatusStrip from '$lib/components/dashboard/DashboardStatusStrip.svelte';
  import RecentlyAdded from '$lib/components/dashboard/RecentlyAdded.svelte';
  import NetflowStats from '$lib/components/dashboard/NetflowStats.svelte';
  import {
    computeHeroCarouselDimensions,
    normalizeMediaLookupKey,
    parseQueueMediaInfo,
    summarizeDashboardProviders,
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

  interface TrendingHeroItem {
    id: number | null;
    title: string;
    backdrop_path: string | null;
    poster_path: string | null;
    vote_average: number | null;
    release_date: string;
    overview: string;
    media_type: 'movie' | 'tv';
  }

  type HeroFilter = 'all' | 'movie' | 'tv';

  // Trending carousel state & live stage size
  let allTrendingItems = $state<TrendingHeroItem[]>([]);
  let heroFilter = $state<HeroFilter>('all');
  let heroIndex = $state(0);
  let autoplay = $state(true);
  let trendingLoading = $state(true);
  let discoveryUnavailable = $state(false);
  let heroStageW = $state(960);
  let heroStageH = $state(284);
  let heroDims = $derived(computeHeroCarouselDimensions(heroStageW, heroStageH));

  let trendingItems = $derived(
    heroFilter === 'all'
      ? allTrendingItems
      : allTrendingItems.filter((item) => item.media_type === heroFilter),
  );

  function selectHeroFilter(next: HeroFilter) {
    if (heroFilter === next) return;
    heroFilter = next;
    heroIndex = 0;
  }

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

    get<SystemDoctorReportDto>('/api/system/doctor')
      .then((rep) => {
        doctorReport = rep;
      })
      .catch(() => {});

    // Fetch interleaved Trending Movies + Series for open 3D coverflow stage
    (async () => {
      try {
        const [moviesPage, seriesPage] = await Promise.all([
          get<DiscoveryPageDto>('/api/discovery/trending', {
            query: { kind: 'movie', page: 1 },
          }),
          get<DiscoveryPageDto>('/api/discovery/trending', {
            query: { kind: 'series', page: 1 },
          }).catch(() => ({ items: [], page: 1, total_pages: 1, header: null })),
        ]);

        const mappedMovies: TrendingHeroItem[] = moviesPage.items.slice(0, 8).map((item) => ({
          id: item.tmdb_id,
          title: item.title,
          backdrop_path: item.backdrop_path ?? item.poster_path,
          poster_path: item.poster_path,
          vote_average: item.vote_average,
          release_date: item.release_date ?? '',
          overview: item.overview ?? '',
          media_type: 'movie',
        }));
        const mappedSeries: TrendingHeroItem[] = seriesPage.items.slice(0, 8).map((item) => ({
          id: item.tmdb_id,
          title: item.title,
          backdrop_path: item.backdrop_path ?? item.poster_path,
          poster_path: item.poster_path,
          vote_average: item.vote_average,
          release_date: item.release_date ?? '',
          overview: item.overview ?? '',
          media_type: 'tv',
        }));

        const interleaved: TrendingHeroItem[] = [];
        const maxLen = Math.max(mappedMovies.length, mappedSeries.length);
        for (let idx = 0; idx < maxLen && interleaved.length < 14; idx += 1) {
          if (mappedMovies[idx]) interleaved.push(mappedMovies[idx]!);
          if (mappedSeries[idx] && interleaved.length < 14) interleaved.push(mappedSeries[idx]!);
        }

        untrack(() => {
          allTrendingItems = interleaved;
        });
      } catch (e) {
        discoveryUnavailable = e instanceof ApiError && e.code === 'unavailable';
      } finally {
        trendingLoading = false;
      }
    })();

    return () => {
      clearInterval(telemetryTimer);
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
    <section class="hero-section" aria-label="Trending movies and series">
      <div class="hero-header">
        <div class="hero-title-cluster">
          <h2><TrendingUp size={18} aria-hidden="true" /> Trending</h2>

          {#if allTrendingItems.length > 0}
            <div class="hero-filter-pills" role="tablist" aria-label="Filter trending media">
              {#each [{ id: 'all', label: 'All' }, { id: 'movie', label: 'Movies' }, { id: 'tv', label: 'Series' }] as pill, idx (pill.id)}
                <button
                  type="button"
                  role="tab"
                  aria-selected={heroFilter === pill.id}
                  tabindex={heroFilter === pill.id ? 0 : -1}
                  class="hero-pill"
                  class:active={heroFilter === pill.id}
                  onclick={() => selectHeroFilter(pill.id as 'all' | 'movie' | 'tv')}
                  onkeydown={(e) => {
                    const order = ['all', 'movie', 'tv'] as const;
                    const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
                    if (!keys.includes(e.key)) return;
                    e.preventDefault();
                    const next =
                      e.key === 'Home'
                        ? 0
                        : e.key === 'End'
                          ? order.length - 1
                          : e.key === 'ArrowRight'
                            ? (idx + 1) % order.length
                            : (idx - 1 + order.length) % order.length;
                    selectHeroFilter(order[next]);
                    const parent = e.currentTarget.parentElement;
                    queueMicrotask(() =>
                      parent?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[next]?.focus(),
                    );
                  }}
                >
                  {pill.label}
                </button>
              {/each}
            </div>
          {/if}
        </div>

        <div class="hero-right-cluster">
          {#if trendingItems.length > 1}
            {#if !prefersReducedMotion.current}
              <button
                type="button"
                class="hero-pill"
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
              {String((heroIndex % trendingItems.length) + 1).padStart(2, '0')} / {String(
                trendingItems.length,
              ).padStart(2, '0')}
            </span>
          {/if}
          <a href={resolve('/discover')} class="view-all"
            >Discover <ArrowRight size={16} aria-hidden="true" /></a
          >
        </div>
      </div>

      <div class="carousel-viewport" bind:clientWidth={heroStageW} bind:clientHeight={heroStageH}>
        {#if trendingLoading}
          <div class="hero-skeleton" role="status">Loading trending titles…</div>
        {:else if trendingItems.length > 0}
          <Carousel3D
            items={trendingItems}
            {autoplay}
            bind:currentIndex={heroIndex}
            height={heroDims.height}
            width={Math.min(heroDims.width, heroStageW)}
            space={heroDims.space}
          >
            {#snippet children(item, current)}
              <a
                tabindex={current ? 0 : -1}
                href={item.media_type === 'tv'
                  ? resolve('/tv/[id]', { id: String(item.id ?? 0) })
                  : resolve('/movie/[id]', { id: String(item.id ?? 0) })}
                class="banner-card"
                style="background-image: url('{getBackdropUrlOrPlaceholder(
                  item.backdrop_path,
                  'w1280',
                )}')"
              >
                <div class="banner-overlay">
                  <div class="overlay-main">
                    <div class="title-row">
                      <h4 class="banner-title" title={item.title}>{item.title}</h4>
                      {#if item.release_date}
                        <span class="banner-year">{item.release_date.substring(0, 4)}</span>
                      {/if}
                    </div>
                    <div class="banner-stats">
                      {#if item.vote_average && item.vote_average > 0}
                        <span class="stat-rating"
                          ><Star size={16} aria-hidden="true" />
                          {item.vote_average.toFixed(1)}</span
                        >
                      {/if}
                      <span class="media-badge" class:is-tv={item.media_type === 'tv'}>
                        {item.media_type === 'tv' ? 'SERIES' : 'MOVIE'}
                      </span>
                    </div>
                  </div>
                  {#if item.overview}
                    <div class="overlay-expand">
                      <p class="expand-overview">{item.overview}</p>
                    </div>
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
      {avgCoverage}
      {providerSummary}
      {radarrConnected}
      {sonarrConnected}
      {doctorReport}
    />

    <section class="library-section">
      <RecentlyAdded
        enabled={sonarrConnected || radarrConnected}
        prefetchedMovies={libraryMovies}
        prefetchedSeries={librarySeries}
      />
    </section>
  </div>

  <div class="column-b">
    <section
      class="drawer-card premium-card schedule-card no-hover-lift"
      aria-label="Upcoming release schedule"
    >
      <div class="card-header-premium">
        <CalendarDays size={18} aria-hidden="true" />
        <h2 class="label-text">Upcoming schedule</h2>
        <a href={resolve('/calendar')} class="view-link-premium"
          >Calendar <ArrowRight size={16} aria-hidden="true" /></a
        >
      </div>

      <div class="card-body-premium">
        <CalendarWidget compact enabled={sonarrConnected || radarrConnected} />
      </div>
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
    grid-template-columns: minmax(0, 7fr) minmax(320px, 3fr);
    min-height: 0;
    height: 100%;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md);
    overflow: auto;
  }
  .column-a,
  .column-b {
    display: grid;
    gap: var(--cui-space-md);
    min-width: 0;
  }
  .column-a {
    grid-template-rows: minmax(320px, 47fr) auto minmax(210px, 37fr);
  }
  .column-b {
    grid-template-rows: repeat(3, minmax(204px, 1fr));
  }
  .dashboard-page :global(.premium-card) {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-xl);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }
  .dashboard-page :global(.card-header-premium),
  .hero-header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    flex: none;
  }
  .dashboard-page :global(.card-header-premium > svg) {
    color: var(--cui-primary);
  }
  .hero-header :global(h2 svg) {
    color: var(--cui-gold);
  }
  .dashboard-page :global(.card-header-premium .label-text),
  .hero-header h2 {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    margin: 0;
    font: 800 0.69rem/1.3 var(--cui-font-mono);
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .hero-header h2 {
    font-size: 0.8rem;
    color: var(--cui-text-primary);
  }
  .dashboard-page :global(.header-count-pill) {
    padding: 1px 6px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border-active);
    background: var(--cui-surface-active);
  }
  .dashboard-page :global(.header-count-pill),
  .hero-slide-counter {
    font: 500 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .dashboard-page :global(.view-link-premium),
  .view-all {
    margin-inline-start: auto;
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    min-height: 32px;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
    text-decoration: none;
  }
  .dashboard-page :global(.card-body-premium) {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .hero-section {
    display: flex;
    flex-direction: column;
    min-height: 0;
    gap: var(--cui-space-xxs);
    overflow: hidden;
  }
  .hero-header {
    justify-content: space-between;
  }
  .hero-title-cluster,
  .hero-right-cluster {
    display: flex;
    align-items: center;
    gap: var(--cui-space-md);
  }
  .hero-filter-pills {
    display: flex;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
  }
  .hero-pill {
    display: inline-grid;
    place-items: center;
    min-height: 34px;
    padding: 0 var(--cui-space-sm);
    border-radius: var(--cui-radius-full);
    border: none;
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs) var(--cui-font-body);
    cursor: pointer;
  }
  .hero-pill.active {
    background: var(--cui-surface-active);
    color: var(--cui-primary);
  }
  @media (hover: hover) {
    .hero-pill:hover,
    .view-all:hover,
    .dashboard-page :global(.view-link-premium:hover) {
      color: var(--cui-primary);
    }
  }
  .dashboard-page :global(:is(button, a):focus-visible) {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .carousel-viewport {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .hero-skeleton,
  .hero-empty {
    width: 100%;
    height: 100%;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    text-align: center;
    padding: 1rem;
  }

  .hero-empty strong {
    font-size: 0.85rem;
    color: var(--cui-text-primary);
  }

  .hero-empty a {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    padding: 2px 6px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
  }

  .banner-card {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: var(--cui-radius-xl);
    border: 1px solid color-mix(in srgb, var(--cui-text-primary) 16%, transparent);
    background-size: cover;
    background-position: center 22%;
    position: relative;
    overflow: hidden;
    text-decoration: none;
    box-shadow: 0 18px 42px color-mix(in srgb, var(--cui-surface-0) 82%, transparent);
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
  }

  :global(.carousel-3d-item:not(.current)) .banner-overlay {
    opacity: 0;
  }

  :global(.carousel-3d-item.current) .banner-card {
    border-color: color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
  }

  @media (hover: hover) {
    :global(.carousel-3d-item.current) .banner-card:hover {
      transform: scale(1.015);
      border-color: var(--cui-glass-border-active);
      box-shadow:
        0 20px 46px color-mix(in srgb, var(--cui-surface-0) 88%, transparent),
        0 0 32px color-mix(in srgb, var(--cui-primary) 26%, transparent);
    }
  }

  .banner-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 1rem 1.2rem;
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-surface-0) 95%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 64%, transparent) 34%,
      color-mix(in srgb, var(--cui-surface-0) 14%, transparent) 68%,
      transparent 100%
    );
    transition:
      opacity var(--cui-duration-base) var(--cui-ease-standard),
      background var(--cui-duration-base) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .banner-card:hover .banner-overlay {
      background: linear-gradient(
        to top,
        color-mix(in srgb, var(--cui-surface-0) 98%, transparent) 0%,
        color-mix(in srgb, var(--cui-surface-0) 82%, transparent) 52%,
        color-mix(in srgb, var(--cui-surface-0) 28%, transparent) 100%
      );
    }
  }

  .overlay-main {
    display: flex;
    flex-direction: column;
    gap: 0.32rem;
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.75rem;
    min-width: 0;
  }

  .banner-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 1.22rem;
    font-weight: 800;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
    line-height: 1.18;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    min-width: 0;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-shadow: 0 2px 10px color-mix(in srgb, var(--cui-surface-0) 90%, transparent);
  }

  .banner-year {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .banner-stats {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .stat-rating {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-gold);
  }

  .media-badge {
    padding: 2px 7px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--cui-text-primary) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-text-primary) 18%, transparent);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
  }

  .media-badge.is-tv {
    background: color-mix(in srgb, var(--cui-score-elite) 20%, transparent);
    border-color: color-mix(in srgb, var(--cui-score-elite) 42%, transparent);
    color: var(--cui-text-primary);
  }

  .overlay-expand {
    block-size: 0;
    overflow: hidden;
    opacity: 0;
    interpolate-size: allow-keywords;
    transition:
      block-size var(--cui-duration-slow) var(--cui-ease-emphasized),
      opacity var(--cui-duration-base) var(--cui-ease-standard),
      margin-top var(--cui-duration-base) var(--cui-ease-standard);
  }

  .banner-card:hover .overlay-expand,
  .banner-card:focus-visible .overlay-expand {
    block-size: auto;
    opacity: 1;
    margin-top: 0.45rem;
  }

  @supports not (interpolate-size: allow-keywords) {
    .overlay-expand {
      block-size: auto;
      max-block-size: 0;
      transition:
        max-block-size var(--cui-duration-slow) var(--cui-ease-emphasized),
        opacity var(--cui-duration-base) var(--cui-ease-standard),
        margin-top var(--cui-duration-base) var(--cui-ease-standard);
    }

    .banner-card:hover .overlay-expand,
    .banner-card:focus-visible .overlay-expand {
      max-block-size: 58px;
    }
  }

  .expand-overview {
    margin: 0;
    font-size: 0.73rem;
    line-height: 1.44;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .library-section {
    min-height: 0;
    min-width: 0;
    height: 100%;
    overflow: hidden;
  }

  .drawer-card {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    min-height: 0;
    overflow: hidden;
  }

  @media (pointer: coarse), (max-width: 768px) {
    .hero-pill,
    .view-all,
    .dashboard-page :global(.view-link-premium) {
      min-height: var(--cui-touch-min);
    }
  }
  @media (min-width: 1025px) {
    .column-a,
    .column-b {
      min-height: 0;
      overflow-y: auto;
      overflow-x: hidden;
    }
  }
  @media (max-width: 1024px) {
    .dashboard-page {
      grid-template-columns: minmax(0, 1fr);
      flex: none;
      height: auto;
      overflow: visible;
      padding: var(--cui-space-sm);
    }
    .column-a {
      grid-template-rows: 320px auto auto;
    }
    .column-b {
      grid-template-rows: minmax(248px, auto) minmax(220px, auto) auto;
    }
    .dashboard-page :global(.premium-card) {
      padding-inline: var(--cui-space-sm);
    }
  }
  @media (max-width: 540px) {
    .column-a {
      grid-template-rows: 324px auto auto;
    }
    .hero-title-cluster {
      flex-wrap: wrap;
      gap: var(--cui-space-xs);
    }
    .hero-right-cluster {
      width: 100%;
    }
    .hero-header {
      gap: 0;
    }
    .hero-pill {
      padding-inline: var(--cui-space-xs);
      min-width: var(--cui-touch-min);
    }
    .banner-title {
      font-size: var(--cui-text-base);
    }
    .banner-overlay {
      padding: var(--cui-space-sm);
    }
  }
  @media (max-width: 340px) {
    .column-a {
      grid-template-rows: 356px auto auto;
    }
  }
</style>
