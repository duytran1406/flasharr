<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import { countUp, animateRing, revealOnScroll } from '$lib/animations';
  import Carousel3D from '$lib/components/Carousel3D.svelte';
  import CalendarWidget from '$lib/components/dashboard/CalendarWidget.svelte';
  import RecentlyAdded from '$lib/components/dashboard/RecentlyAdded.svelte';
  import NetflowStats from '$lib/components/dashboard/NetflowStats.svelte';
  import { engineStats, downloadStore, type DownloadTask } from '$lib/stores/downloads.svelte';
  import { get } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
  import type { SystemDoctorReportDto } from '$lib/api/generated/SystemDoctorReportDto';
  import { getBackdropUrlOrPlaceholder } from '$lib/services/tmdb';
  import {
    fetchLibraryOverview,
    libraryOverview,
    fetchArrStatus,
    arrStatus,
  } from '$lib/stores/arr';
  import { arrConfigured as hasAnyArrConfig } from '$lib/stores/system';
  import { accountStore } from '$lib/stores/account.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { Badge } from '@media-set/core-ui';

  interface TrendingHeroItem {
    id: number | null;
    title: string;
    backdrop_path: string | null;
    vote_average: number | null;
    release_date: string;
    overview: string;
    media_type: 'movie' | 'tv';
  }

  // Trending carousel state
  let trendingItems = $state<TrendingHeroItem[]>([]);
  let trendingLoading = $state(true);
  // Set when the server has no metadata provider: discovery is optional, so this
  // renders an "configure TMDB/TVDB" hint instead of an error.
  let discoveryUnavailable = $state(false);
  let doctorReport = $state<SystemDoctorReportDto | null>(null);

  // Speed history for graph (last 30 readings)
  let speedHistory = $state<number[]>(Array.from({ length: 30 }, () => 0));
  let sessionPeak = $state(0);
  let sessionTotalBytes = $state(0);

  // Engine stats from WebSocket
  let stats = $derived($engineStats);

  let speedValueParts = $derived.by(() => {
    const bytes = stats.total_speed || 0;
    if (bytes === 0) return { v: '0.0', u: 'MB/s' };
    const k = 1024;
    const sizes = ['B/s', 'KB/s', 'MB/s', 'GB/s', 'TB/s'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    const val = parseFloat((bytes / Math.pow(k, i)).toFixed(i >= 2 ? 1 : 0));
    return { v: val.toString(), u: sizes[i] };
  });

  // Library stats - reactive from store
  let libraryStats = $derived($libraryOverview);

  // Real-time connection status from /api/arr/health endpoint
  // Provides genuinely accurate ONLINE/OFFLINE state (not just "is configured")
  let sonarrConnected = $derived(
    $arrStatus?.sonarr?.connected ?? libraryStats?.sonarr_connected ?? false,
  );
  let radarrConnected = $derived(
    $arrStatus?.radarr?.connected ?? libraryStats?.radarr_connected ?? false,
  );

  // Calculate coverage for library summary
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

  // Sonarr or Radarr is enabled with a URL and an API key
  let hasArrIntegration = $derived($hasAnyArrConfig);

  // Active downloads for queue — must read both standalone downloads AND batch items
  // because TASK_BATCH_UPDATE only inserts batch tasks into batchItems, not downloads.
  let activeDownloads = $derived.by(() => {
    const state = $downloadStore;
    const ACTIVE_STATES = new Set(['DOWNLOADING', 'QUEUED', 'STARTING', 'WAITING']);

    // Collect from standalone downloads
    const standalone = Array.from(state.downloads.values()).filter((d) =>
      ACTIVE_STATES.has(d.state),
    );

    // Collect from all expanded batch items
    const fromBatches: DownloadTask[] = [];
    for (const items of state.batchItems.values()) {
      for (const item of items) {
        if (ACTIVE_STATES.has(item.state)) fromBatches.push(item);
      }
    }

    // Merge + deduplicate by task id, sort DOWNLOADING first
    const seen = new SvelteSet<string>();
    const all = [...standalone, ...fromBatches].filter((d) => {
      if (seen.has(d.id)) return false;
      seen.add(d.id);
      return true;
    });

    return all
      .sort((a, b) => {
        const priority = (s: string) =>
          s === 'DOWNLOADING' ? 0 : s === 'STARTING' ? 1 : s === 'WAITING' ? 2 : 3;
        return priority(a.state) - priority(b.state);
      })
      .slice(0, 5);
  });

  // Account details for dashboard
  let account = $derived(accountStore.primaryFormatted);
  let isAccountVip = $derived(accountStore.isVip);

  // Update speed history when stats change
  $effect(() => {
    const speed = stats.total_speed;
    const speedMBps = speed / (1024 * 1024);

    untrack(() => {
      speedHistory = [...speedHistory.slice(1), speedMBps];
      if (speedMBps > sessionPeak) {
        sessionPeak = speedMBps;
      }
      sessionTotalBytes += speed;
    });
  });

  onMount(async () => {
    // Set dynamic header
    pageHeader.set({ kind: 'title', icon: 'dashboard', title: 'Dashboard' });

    // Reactively fetch library stats + real connection status when integrations load
    $effect(() => {
      if (hasArrIntegration) {
        untrack(() => {
          fetchLibraryOverview();
          fetchArrStatus(); // fetch real ONLINE/OFFLINE status per service
        });
      }
    });

    // If integrations were already loaded before this $effect ran, kick off immediately
    if (hasArrIntegration) {
      fetchLibraryOverview();
      fetchArrStatus();
    }

    get<SystemDoctorReportDto>('/api/system/doctor')
      .then((rep) => {
        doctorReport = rep;
      })
      .catch(() => {});

    // Fetch trending content for hero carousel from TMDB
    try {
      const data = await get<DiscoveryPageDto>('/api/discovery/trending', {
        query: { kind: 'movie', page: 1 },
      });
      untrack(() => {
        trendingItems = data.items.slice(0, 10).map((item) => ({
          id: item.tmdb_id,
          title: item.title,
          backdrop_path: item.backdrop_path ?? item.poster_path,
          vote_average: item.vote_average,
          release_date: item.release_date ?? '',
          overview: item.overview ?? '',
          media_type: 'movie',
        }));
      });
    } catch (e) {
      // No metadata provider configured is a setup hint, not an error; other
      // failures fall back to the empty state without logging.
      discoveryUnavailable = e instanceof ApiError && e.code === 'unavailable';
    } finally {
      trendingLoading = false;
    }
  });
</script>

<svelte:head>
  <title>Dashboard - Flasharr</title>
</svelte:head>

<div class="dashboard-page">
  <!-- COLUMN A (70%) -->
  <div class="column-a">
    <!-- Row 1: Hero Banner with 3D Carousel (50%) -->
    <section class="hero-section">
      <div class="hero-header">
        <span class="material-icons">local_fire_department</span>
        <h3>TRENDING</h3>
        <a href={resolve('/discover')} class="view-all">
          Explore More
          <span class="material-icons">arrow_forward</span>
        </a>
      </div>

      <div class="carousel-viewport">
        {#if trendingLoading}
          <div class="hero-skeleton">
            <div class="shimmer"></div>
          </div>
        {:else if trendingItems.length > 0}
          <Carousel3D items={trendingItems} height={180} width={600} space={320}>
            {#snippet children(item)}
              <a
                href={item.media_type === 'tv'
                  ? resolve('/tv/[id]', { id: String(item.id ?? 0) })
                  : resolve('/movie/[id]', { id: String(item.id ?? 0) })}
                class="banner-card"
                style="background-image: url('{getBackdropUrlOrPlaceholder(
                  item.backdrop_path,
                  'w780',
                )}')"
              >
                <!-- Gradient overlay -->
                <div class="banner-overlay">
                  <!-- Title row (always visible) -->
                  <div class="overlay-main">
                    <div class="title-row">
                      <h3 class="banner-title">{item.title}</h3>
                      <span class="banner-year">{item.release_date?.substring(0, 4) || ''}</span>
                    </div>
                    <div class="banner-stats">
                      {#if item.vote_average}
                        <div class="stat-rating">
                          <span class="material-icons">star</span>
                          <span>{item.vote_average.toFixed(1)}</span>
                        </div>
                      {/if}
                      <Badge variant="default" size="xs" noDot>
                        {item.media_type?.toUpperCase() || 'MOVIE'}
                      </Badge>
                    </div>
                  </div>
                  <!-- Expandable overview (on hover) -->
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
          <div
            class="hero-empty hero-setup"
            title="Add a TMDB or TheTVDB API key in Settings → General to enable Discovery"
          >
            <span class="material-icons">travel_explore</span>
            <p>Trending needs a metadata provider</p>
            <a href={resolve('/settings')}>Add a TMDB / TheTVDB key in Settings → General</a>
          </div>
        {:else}
          <div class="hero-empty">
            <span class="material-icons">movie_filter</span>
            <p>No trending content</p>
          </div>
        {/if}
      </div>
    </section>

    <!-- Row 2: Status Cards (15%) -->
    <section class="status-section">
      <!-- Library Summary -->
      <a
        href={resolve('/library')}
        class="status-card-v5 card-library"
        use:revealOnScroll={{ y: 20, delay: 0 }}
      >
        <div class="sc-head">
          <span class="material-icons sc-icon">video_library</span>
          <span class="sc-label">LIBRARY SUMMARY</span>
        </div>
        <div class="sc-banner purple-banner">
          <div class="banner-dots"></div>
          {#if libraryStats}
            <div class="library-stats-row">
              <div class="library-stat">
                <span class="stat-value" use:countUp={libraryStats.movie_count}
                  >{libraryStats.movie_count}</span
                >
                <span class="stat-label">MOVIES</span>
              </div>
              <div class="library-stat">
                <span class="stat-value" use:countUp={libraryStats.total_episodes}
                  >{libraryStats.total_episodes}</span
                >
                <span class="stat-label">EPISODES</span>
              </div>
              <div class="coverage-ring">
                <svg viewBox="0 0 56 56" class="ring-svg">
                  <circle cx="28" cy="28" r="23" class="ring-track" />
                  <circle
                    cx="28"
                    cy="28"
                    r="23"
                    class="ring-fill"
                    use:animateRing={{
                      progress: Math.round((movieCoverage + episodeCoverage) / 2),
                    }}
                  />
                </svg>
                <div class="ring-text">
                  <span class="ring-value">{Math.round((movieCoverage + episodeCoverage) / 2)}</span
                  >
                  <span class="ring-pct">%</span>
                </div>
              </div>
            </div>
          {:else}
            <div class="sc-disconnected">
              <span class="material-icons">cloud_off</span>
              <span>DISCONNECTED</span>
            </div>
          {/if}
        </div>
      </a>

      <!-- Account Status -->
      <a
        href={resolve('/settings')}
        class="status-card-v5 card-account"
        class:card-warn={!isAccountVip}
        use:revealOnScroll={{ y: 20, delay: 80 }}
      >
        <div class="sc-head">
          <span class="material-icons sc-icon"
            >{isAccountVip ? 'verified_user' : 'warning_amber'}</span
          >
          <span class="sc-label">ACCOUNT STATUS</span>
        </div>
        <div class="sc-banner red-banner">
          <div class="banner-dots"></div>
          <div class="account-info-v5">
            <div class="acc-email-v5">{account.email}</div>
            <div class="acc-badges">
              <Badge text={account.rank} variant={isAccountVip ? 'vip' : 'danger'} size="sm" />
              {#if !isAccountVip}
                <Badge text="No VIP" variant="warning" size="xs" />
              {/if}
              <span class="acc-expiry-v5">{account.expiry}</span>
            </div>
          </div>
        </div>
      </a>

      <!-- System Health -->
      <a
        href={resolve('/settings')}
        class="status-card-v5 card-system"
        class:card-warn={doctorReport?.overall_status === 'WARN'}
        class:card-fail={doctorReport?.overall_status === 'FAIL'}
        use:revealOnScroll={{ y: 20, delay: 160 }}
      >
        <div class="sc-head">
          <span class="material-icons sc-icon">monitor_heart</span>
          <span class="sc-label">SYSTEM HEALTH</span>
        </div>
        <div class="sc-banner green-banner">
          <div class="banner-dots"></div>
          <div class="health-nodes">
            <div class="health-node" class:online={radarrConnected} title="Embedded Movies Engine">
              <div class="node-icon-wrap">
                <span class="material-icons node-glyph" aria-hidden="true">movie</span>
                <span class="pulse-dot"></span>
              </div>
              <span class="node-service">MOVIES</span>
              <span class="node-label">{radarrConnected ? 'ONLINE' : 'OFFLINE'}</span>
            </div>
            <div class="health-node" class:online={sonarrConnected} title="Embedded Series Engine">
              <div class="node-icon-wrap">
                <span class="material-icons node-glyph" aria-hidden="true">live_tv</span>
                <span class="pulse-dot"></span>
              </div>
              <span class="node-service">SERIES</span>
              <span class="node-label">{sonarrConnected ? 'ONLINE' : 'OFFLINE'}</span>
            </div>
            <div
              class="health-node"
              class:online={!doctorReport || doctorReport.overall_status === 'OK'}
              class:warn={doctorReport?.overall_status === 'WARN'}
              class:fail={doctorReport?.overall_status === 'FAIL'}
              title={doctorReport
                ? `System Doctor: ${doctorReport.summary.ok} OK, ${doctorReport.summary.warn} Warn, ${doctorReport.summary.fail} Fail`
                : 'System Doctor'}
            >
              <div class="node-icon-wrap">
                <span class="material-icons node-glyph" aria-hidden="true">health_and_safety</span>
                <span class="pulse-dot"></span>
              </div>
              <span class="node-service">DOCTOR</span>
              <span class="node-label"
                >{doctorReport?.overall_status === 'FAIL'
                  ? `${doctorReport.summary.fail} FAIL`
                  : doctorReport?.overall_status === 'WARN'
                    ? `${doctorReport.summary.warn} WARN`
                    : 'HEALTHY'}</span
              >
            </div>
          </div>
        </div>
      </a>
    </section>

    <!-- Row 3: Recent Library (35%) -->
    <section class="library-section">
      <RecentlyAdded enabled={sonarrConnected || radarrConnected} />
    </section>
  </div>

  <!-- COLUMN B (30%) - Card Drawer -->
  <div class="column-b">
    <!-- Mini Calendar -->
    <div class="drawer-card premium-card">
      <div class="card-header-premium">
        <span class="material-icons">calendar_month</span>
        <span class="label-text">UPCOMING SCHEDULE</span>
        <a href={resolve('/calendar')} class="view-link-premium" aria-label="View full calendar">
          <span class="material-icons" aria-hidden="true">arrow_forward</span>
        </a>
      </div>
      <div class="card-body-premium">
        <CalendarWidget compact enabled={sonarrConnected || radarrConnected} />
      </div>
    </div>

    <!-- Netflow Widget -->
    <NetflowStats
      {speedHistory}
      {sessionPeak}
      {sessionTotalBytes}
      currentSpeedValue={speedValueParts.v}
      currentSpeedUnit={speedValueParts.u}
    />

    <!-- Download Queue -->
    <div class="drawer-card premium-card">
      <div class="card-header-premium">
        <span class="material-icons">download</span>
        <span class="label-text">ACTIVE QUEUE</span>
        <a href={resolve('/downloads')} class="view-link-premium" aria-label="View downloads queue">
          <span class="material-icons" aria-hidden="true">arrow_forward</span>
        </a>
      </div>
      <div class="card-body-premium">
        {#if activeDownloads.length > 0}
          {#each activeDownloads as dl (dl.id)}
            <div class="queue-item">
              <div class="queue-info">
                <span class="queue-name" title={dl.filename}>{dl.filename}</span>
                <div class="queue-progress-bar">
                  <div class="progress-fill" style="width: {dl.progress || 0}%"></div>
                </div>
              </div>
              <span class="queue-percent">{(dl.progress || 0).toFixed(0)}%</span>
            </div>
          {/each}
        {:else}
          <div class="queue-empty">
            <span class="material-icons">check_circle</span>
            <span>No active downloads</span>
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .dashboard-page {
    display: grid;
    grid-template-columns: minmax(0, 7fr) minmax(0, 3fr);
    /* Fill whatever .view-container gives us — don't recompute 100vh here.
       The parent already subtracts the header; we just need to fill it. */
    height: 100%;
    gap: 1rem;
    padding: 1rem;
    overflow: hidden;
    box-sizing: border-box;
  }

  /* COLUMN A — scrolls its own content */
  .column-a {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .hero-section {
    flex: 0 0 auto;
    min-height: 320px;
    display: flex;
    flex-direction: column;
    margin-bottom: 0.15rem;
    position: relative;
    overflow: hidden;
  }

  .carousel-viewport {
    flex: 1;
    overflow: hidden;
    position: relative;
    padding-top: 3.5%;
    mask-image: linear-gradient(to right, transparent, black 5%, black 95%, transparent);
  }

  .hero-header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-bottom: 0.75rem;
    padding: 0 0.5rem;
  }

  .hero-header .material-icons {
    color: var(--cui-gold);
    font-size: 1.25rem;
  }

  .hero-header h3 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 800;
    letter-spacing: 0.1em;
    color: var(--text-primary);
  }

  .hero-header .view-all {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.7rem;
    font-weight: 600;
    color: var(--text-muted);
    text-decoration: none;
    transition: color 0.2s;
  }

  .hero-header .view-all:hover {
    color: var(--color-primary);
  }

  .hero-header .view-all .material-icons {
    font-size: 14px;
    color: inherit;
  }

  .hero-skeleton {
    flex: 1;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    position: relative;
    overflow: hidden;
  }

  .hero-skeleton .shimmer {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
    animation: shimmer 1.5s infinite;
  }

  @keyframes shimmer {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(100%);
    }
  }

  .hero-empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    opacity: 0.5;
  }

  .hero-empty .material-icons {
    font-size: 48px;
    margin-bottom: 0.5rem;
  }

  .hero-setup {
    opacity: 1;
    gap: 0.25rem;
  }

  .hero-setup p {
    margin: 0;
  }

  .hero-setup a {
    color: var(--color-primary);
    font-size: 0.85rem;
  }

  /* Banner Card Styles */
  .banner-card {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-glass-border);
    background-size: cover;
    background-position: center;
    position: relative;
    overflow: hidden;
    text-decoration: none;
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
  }

  .banner-card:hover {
    transform: scale(1.02);
    border-color: var(--cui-glass-border-active);
    box-shadow: 0 8px 32px color-mix(in srgb, var(--cui-primary) 28%, transparent);
  }

  /* Banner overlay (gradient background) */
  .banner-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 1rem;
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-surface-0) 95%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 62%, transparent) 30%,
      color-mix(in srgb, var(--cui-surface-0) 22%, transparent) 60%,
      transparent 100%
    );
    border-radius: var(--cui-radius-md);
    transition: background var(--cui-duration-slow) var(--cui-ease-standard);
  }

  .banner-card:hover .banner-overlay {
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-surface-0) 98%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 80%, transparent) 50%,
      color-mix(in srgb, var(--cui-surface-0) 40%, transparent) 100%
    );
  }

  .overlay-main {
    transform: translateY(0);
    transition: transform 0.4s ease;
  }

  .title-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 0.75rem;
    margin-bottom: 0.5rem;
  }

  .banner-title {
    margin: 0;
    font-size: 1rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    line-height: 1.2;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-shadow: 0 2px 4px color-mix(in srgb, var(--cui-surface-0) 60%, transparent);
  }

  .banner-year {
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    opacity: 0.9;
    flex-shrink: 0;
  }

  .banner-stats {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .stat-rating {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--cui-gold);
  }

  .stat-rating .material-icons {
    font-size: 14px;
  }

  /* Expandable overview (hidden by default, expands on hover) */
  .overlay-expand {
    max-height: 0;
    overflow: hidden;
    opacity: 0;
    transition: all 0.4s cubic-bezier(0.4, 0, 0.2, 1);
  }

  .banner-card:hover .overlay-expand {
    max-height: 100px;
    opacity: 1;
    margin-top: 0.75rem;
  }

  .expand-overview {
    margin: 0;
    font-size: 0.75rem;
    line-height: 1.5;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .status-section {
    flex: 0 0 15%;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 1rem;
    min-height: 0;
  }

  .library-section {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  /* ══════════════════════════════════════════════
     STATUS CARDS V5 — Enhanced Glassmorphism
     Design System: MASTER.md compliant
     ══════════════════════════════════════════════ */

  .status-card-v5 {
    position: relative;
    display: flex;
    flex-direction: column;
    background: var(--cui-glass);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid
      color-mix(in srgb, var(--card-accent, var(--cui-primary)) 26%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    padding: 0;
    overflow: hidden;
    text-decoration: none;
    color: inherit;
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-slow) var(--cui-ease-standard);
    box-shadow: var(--cui-shadow-glass);
  }

  .status-card-v5:hover {
    transform: translateY(-3px);
    border-color: color-mix(
      in srgb,
      var(--card-accent, var(--cui-primary)) 65%,
      var(--cui-glass-border)
    );
    box-shadow:
      var(--cui-shadow-glass),
      0 0 28px color-mix(in srgb, var(--card-accent, var(--cui-primary)) 24%, transparent);
  }

  /* Card accent variants */
  .card-library {
    --card-accent: var(--cui-accent);
  }
  .card-account {
    --card-accent: var(--cui-danger);
  }
  .card-system {
    --card-accent: var(--cui-success);
  }

  /* Card head overlays the top of banner */
  .sc-head {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0.55rem 0.85rem;
    flex-shrink: 0;
    position: relative;
    z-index: 2;
    border-bottom: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-hover);
  }
  .sc-icon {
    font-size: 1rem;
    color: var(--card-accent, var(--cui-primary));
    filter: drop-shadow(0 0 6px var(--card-accent, var(--cui-primary)));
  }
  .sc-label {
    font-size: 0.58rem;
    font-weight: 900;
    letter-spacing: 0.16em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
  }

  /* ── Banner: fills remaining card space, contains data ── */
  .sc-banner {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 0.75rem 0.9rem;
    gap: 0.5rem;
    z-index: 1;
  }
  .sc-banner .banner-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      circle,
      var(--card-accent, var(--cui-primary)) 1px,
      transparent 1px
    );
    background-size: 8px 8px;
    opacity: 0.04;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
    pointer-events: none;
  }
  /* Top separator line in banner accent color */
  .sc-banner::before {
    content: '';
    position: absolute;
    top: 0;
    left: 8%;
    right: 8%;
    height: 1px;
    background: var(--card-accent, var(--cui-primary));
    opacity: 0.25;
  }

  /* Banner color variants */
  .sc-banner.purple-banner {
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--cui-accent) 22%, transparent) 0%,
      color-mix(in srgb, var(--cui-accent) 8%, transparent) 55%,
      transparent 100%
    );
  }
  .sc-banner.red-banner {
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--card-accent, var(--cui-danger)) 20%, transparent) 0%,
      color-mix(in srgb, var(--card-accent, var(--cui-danger)) 7%, transparent) 55%,
      transparent 100%
    );
  }
  .sc-banner.green-banner {
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--cui-success) 20%, transparent) 0%,
      color-mix(in srgb, var(--cui-success) 7%, transparent) 55%,
      transparent 100%
    );
  }

  .sc-disconnected {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--cui-text-tertiary);
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    font-family: var(--font-mono, monospace);
    opacity: 0.5;
  }

  .sc-disconnected .material-icons {
    font-size: 16px;
  }

  /* ── LIBRARY CARD ──────────────────────────── */

  .library-stats-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .library-stat {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
  }

  .stat-value {
    font-size: 1.35rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.05em;
    line-height: 1;
  }

  .stat-label {
    font-size: 0.5rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  /* Coverage Ring */
  .coverage-ring {
    position: relative;
    width: 56px;
    height: 56px;
    margin-left: auto;
    flex-shrink: 0;
  }

  .ring-svg {
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
  }

  .ring-track {
    fill: none;
    stroke: var(--cui-glass-border);
    stroke-width: 3;
  }

  .ring-fill {
    fill: none;
    stroke: var(--card-accent, var(--cui-accent));
    stroke-width: 3;
    stroke-linecap: round;
    stroke-dasharray: 144.5;
    transition: stroke-dashoffset 0.6s cubic-bezier(0.16, 1, 0.3, 1);
    filter: drop-shadow(0 0 4px var(--card-accent, var(--cui-accent)));
  }

  .ring-text {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 1px;
  }

  .ring-value {
    font-size: 0.78rem;
    font-weight: 900;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    text-shadow: 0 0 10px color-mix(in srgb, var(--card-accent, var(--cui-accent)) 45%, transparent);
    line-height: 1;
  }

  .ring-pct {
    font-size: 0.48rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
    opacity: 0.85;
    line-height: 1;
    margin-top: 0.08rem;
  }

  /* ── ACCOUNT CARD ─────────────────────────── */

  .account-info-v5 {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .acc-email-v5 {
    font-size: 0.8rem;
    color: var(--cui-text-primary);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .acc-badges {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  /* Card warn: amber accent on the account card */
  .card-account.card-warn {
    --card-accent: var(--cui-warning);
    border-color: color-mix(in srgb, var(--cui-warning) 24%, var(--cui-glass-border));
    box-shadow:
      var(--cui-shadow-glass),
      0 0 0 1px color-mix(in srgb, var(--cui-warning) 10%, transparent) inset;
  }

  .acc-expiry-v5 {
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  /* ── SYSTEM HEALTH CARD ───────────────────── */

  .card-system.card-warn {
    --card-accent: var(--cui-warning);
  }
  .card-system.card-fail {
    --card-accent: var(--cui-danger);
  }

  .health-nodes {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    align-items: center;
    gap: 0.4rem;
    padding: 0.1rem 0;
  }

  .health-node {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.18rem;
    transition: all 0.3s var(--cui-ease-standard);
  }

  .health-node:not(.online):not(.warn):not(.fail) {
    filter: grayscale(1);
    opacity: 0.45;
  }

  .node-icon-wrap {
    position: relative;
    width: 32px;
    height: 32px;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-surface-0) 45%, transparent);
    border: 1px solid var(--cui-glass-border);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .node-glyph {
    font-size: 1.05rem;
    color: var(--cui-text-secondary);
    transition:
      transform var(--cui-duration-base) var(--cui-ease-standard),
      color var(--cui-duration-base) var(--cui-ease-standard);
  }

  .health-node.online .node-glyph {
    color: var(--cui-success);
    filter: drop-shadow(0 0 6px color-mix(in srgb, var(--cui-success) 45%, transparent));
  }

  .health-node.warn .node-glyph {
    color: var(--cui-warning);
  }

  .health-node.fail .node-glyph {
    color: var(--cui-danger);
  }

  .health-node:hover .node-glyph {
    transform: scale(1.1);
  }

  .node-service {
    font-size: 0.5rem;
    font-weight: 800;
    letter-spacing: 0.1em;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
  }

  /* Pulsing status dot */
  .pulse-dot {
    position: absolute;
    bottom: -2px;
    right: -2px;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--cui-danger);
    border: 2px solid var(--cui-surface-2);
    box-shadow: 0 0 5px color-mix(in srgb, var(--cui-danger) 45%, transparent);
  }

  .health-node.online .pulse-dot {
    background: var(--cui-success);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-success) 60%, transparent);
    animation: pulse-glow 2s ease-in-out infinite;
  }

  .health-node.warn .pulse-dot {
    background: var(--cui-warning);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-warning) 60%, transparent);
  }

  @keyframes pulse-glow {
    0%,
    100% {
      box-shadow: 0 0 4px color-mix(in srgb, var(--cui-success) 30%, transparent);
    }
    50% {
      box-shadow: 0 0 14px color-mix(in srgb, var(--cui-success) 80%, transparent);
    }
  }

  .node-label {
    font-size: 0.5rem;
    font-weight: 900;
    letter-spacing: 0.08em;
    color: var(--cui-danger);
    font-family: var(--cui-font-mono);
  }

  .health-node.online .node-label {
    color: var(--cui-success);
  }

  .health-node.warn .node-label {
    color: var(--cui-warning);
  }

  /* ══════════════════════════════════════════════
     COLUMN B / QUEUE / PREMIUM-CARD (unchanged)
     ══════════════════════════════════════════════ */

  /* COLUMN B — fills its grid cell, no independent 100vh math */
  .column-b {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    box-sizing: border-box;
  }

  /* Every direct child (drawer-card + netflow section) gets equal share */
  .column-b > :global(*) {
    flex: 1 1 0 !important; /* 0 basis → equal thirds regardless of content */
    min-height: 0;
    overflow: hidden;
  }

  .drawer-card {
    display: flex;
    flex-direction: column;
    border-radius: var(--cui-radius-card, 12px);
    overflow: hidden;
    min-height: 0;
  }

  /* Queue Styles */
  .queue-item {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .queue-info {
    flex: 1;
    min-width: 0;
  }

  .queue-name {
    display: block;
    font-size: 0.7rem;
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-bottom: 0.25rem;
  }

  .queue-progress-bar {
    height: 4px;
    background: var(--cui-surface-active);
    border-radius: 2px;
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    background: var(--color-primary);
    transition: width 0.3s;
  }

  .queue-percent {
    font-size: 0.7rem;
    font-weight: 800;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
  }

  .queue-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    padding: 2rem;
    color: var(--text-muted);
    opacity: 0.5;
  }

  .queue-empty .material-icons {
    font-size: 32px;
  }

  .queue-empty span:not(.material-icons) {
    font-size: 0.75rem;
  }

  /* Premium Unified Card Style (Column B & Recently Added cards — restored origin/main depth) */
  :global(.premium-card) {
    background: var(--cui-glass);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid var(--cui-glass-border);
    border-left: 1px solid
      color-mix(in srgb, var(--card-accent, var(--cui-primary)) 65%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    position: relative;
    padding: 1.15rem;
    display: flex;
    flex-direction: column;
    min-height: 0;
    transition:
      transform var(--cui-duration-base) var(--cui-ease-standard),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-slow) var(--cui-ease-standard);
    overflow: hidden;
    text-decoration: none;
    color: inherit;
    box-shadow: var(--cui-shadow-glass);
  }

  :global(.premium-card::before) {
    content: '';
    position: absolute;
    top: 5%;
    bottom: 5%;
    left: 0;
    width: 1px;
    background: linear-gradient(
      180deg,
      transparent 0%,
      var(--card-accent, var(--cui-primary)) 25%,
      var(--card-accent, var(--cui-primary)) 75%,
      transparent 100%
    );
    filter: blur(0.5px);
    opacity: 0.72;
    z-index: 2;
  }

  /* Novu radial halftone dissolution glow from left border (origin/main signature) */
  :global(.premium-card::after) {
    content: '';
    position: absolute;
    top: -20px;
    bottom: -20px;
    left: -60px;
    width: 280px;
    background-image: radial-gradient(
      circle,
      var(--card-accent, var(--cui-primary)) 1.15px,
      transparent 1.15px
    );
    background-size: 8px 8px;
    opacity: 0.16;
    pointer-events: none;
    z-index: 0;
    transition: opacity var(--cui-duration-base) var(--cui-ease-standard);
    mask-image: radial-gradient(
      ellipse at 0% 50%,
      black 0%,
      rgb(0 0 0 / 0.5) 8%,
      rgb(0 0 0 / 0.15) 25%,
      rgb(0 0 0 / 0.03) 45%,
      transparent 60%
    );
    -webkit-mask-image: radial-gradient(
      ellipse at 0% 50%,
      black 0%,
      rgb(0 0 0 / 0.5) 8%,
      rgb(0 0 0 / 0.15) 25%,
      rgb(0 0 0 / 0.03) 45%,
      transparent 60%
    );
  }

  :global(.premium-card:hover:not(.no-hover-lift)) {
    transform: translateY(-3px);
    border-color: color-mix(
      in srgb,
      var(--card-accent, var(--cui-primary)) 40%,
      var(--cui-glass-border)
    );
    border-left-color: var(--card-accent, var(--cui-primary));
    box-shadow:
      var(--cui-shadow-glass),
      0 0 25px color-mix(in srgb, var(--card-accent, var(--cui-primary)) 22%, transparent);
  }

  :global(.premium-card:hover::before) {
    opacity: 1;
  }

  :global(.premium-card:hover::after) {
    opacity: 0.28;
  }

  :global(.card-header-premium) {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin-bottom: 1.25rem;
    padding: 0 0.5rem;
    flex-shrink: 0;
  }

  :global(.card-header-premium .material-icons) {
    font-size: 1.1rem;
    color: var(--text-muted);
    opacity: 0.8;
  }

  :global(.card-header-premium .label-text) {
    font-size: 0.65rem;
    font-weight: 900;
    letter-spacing: 0.2rem;
    text-transform: uppercase;
    color: var(--text-muted);
    font-family: var(--font-mono, monospace);
  }

  :global(.view-link-premium) {
    margin-left: auto;
    color: var(--text-muted);
    text-decoration: none;
    transition: color 0.2s;
    display: flex;
    align-items: center;
  }

  :global(.view-link-premium:hover) {
    color: var(--color-primary);
  }

  :global(.card-body-premium) {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  :global(.card-header-premium.no-margin) {
    margin-bottom: 0.5rem;
  }

  /* Mobile Responsive */
  @media (max-width: 1024px) {
    .dashboard-page {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto;
      height: auto;
      min-height: 100%;
      overflow-y: auto;
      overflow-x: hidden;
    }

    .column-a {
      order: 1;
      min-width: 0;
      overflow-x: hidden;
      overflow-y: visible;
    }

    .column-b {
      order: 2;
      min-width: 0;
      height: auto;
      overflow: visible;
      flex-direction: row;
      flex-wrap: wrap;
    }

    .column-b > :global(*) {
      flex: 1 1 calc(50% - 0.5rem) !important;
      min-height: 220px;
      overflow: visible;
    }

    .drawer-card {
      flex: 1 1 calc(50% - 0.5rem);
      min-width: 200px;
    }

    .hero-section {
      flex: 0 0 300px;
    }

    .status-section {
      flex: 0 0 auto;
    }

    .library-section {
      flex: 0 0 auto;
    }
  }

  @media (max-width: 768px) {
    .status-section {
      grid-template-columns: minmax(0, 1fr);
    }

    .column-b {
      flex-direction: column;
    }

    .column-b > :global(*) {
      flex: 0 0 auto !important;
      width: 100%;
      min-height: 200px;
    }

    .drawer-card {
      flex: 0 0 auto;
      min-height: 200px;
    }
  }
</style>
