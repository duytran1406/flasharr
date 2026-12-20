<script lang="ts">
  import { resolve } from '$app/paths';
  import {
    getSeriesPoster,
    getMoviePoster,
    formatDiskSize,
    fetchLibraryOverview,
    type SonarrSeries,
    type RadarrMovie,
  } from '$lib/stores/arr';
  import { downloadStore, onDownloadEvent } from '$lib/stores/downloads.svelte';
  import { resolveMediaIdentity } from '$lib/utils/mediaIdentity';

  type LibraryCardItem = (SonarrSeries | RadarrMovie) & {
    tmdb_id?: number;
    runtime?: number;
    sizeOnDisk?: number;
    hasFile?: boolean;
    statistics?: {
      episodeCount?: number;
      episodeFileCount?: number;
      seasonCount?: number;
      sizeOnDisk?: number;
    };
  };

  interface Props {
    item: LibraryCardItem;
    type: 'series' | 'movie';
    viewMode?: 'grid' | 'list';
    /** Hide the top status bar; series then show their progress inside the scrim. */
    disableTopStatusBar?: boolean;
  }

  let { item, type, viewMode = 'grid', disableTopStatusBar = false }: Props = $props();

  const isSeries = $derived(type === 'series');
  let isDownloading = $state(false);

  const epCount = $derived((isSeries && item.statistics?.episodeCount) || 0);
  const epFileCount = $derived((isSeries && item.statistics?.episodeFileCount) || 0);
  const missing = $derived(
    isSeries ? Math.max(0, epCount - epFileCount) : item.hasFile === false ? 1 : 0,
  );
  const progress = $derived(
    isSeries && epCount > 0 ? Math.round((epFileCount / epCount) * 100) : 0,
  );
  const posterUrl = $derived(
    isSeries ? getSeriesPoster(item as SonarrSeries) : getMoviePoster(item as RadarrMovie),
  );
  let posterFailed = $state(false);
  $effect(() => {
    void posterUrl;
    posterFailed = false;
  });
  const identity = $derived(resolveMediaIdentity({ ...item, type: isSeries ? 'tv' : 'movie' }));

  type MovieStatus =
    'downloading' | 'downloaded_monitored' | 'missing_monitored' | 'missing_unmonitored';
  type SeriesStatus =
    | 'downloading'
    | 'continuing_full'
    | 'monitored_incomplete'
    | 'upcoming'
    | 'ended'
    | 'continuing'
    | 'unknown';

  function itemTmdbId(): number | null {
    const raw = item?.tmdbId ?? item?.tmdb_id;
    const value = Number(raw);
    return Number.isFinite(value) && value > 0 ? value : null;
  }

  function movieStatus(): MovieStatus {
    if (isDownloading) return 'downloading';
    const monitored = item.monitored === true;
    const hasFile = item.hasFile === true;
    if (hasFile && monitored) return 'downloaded_monitored';
    if (!hasFile && monitored) return 'missing_monitored';
    return 'missing_unmonitored';
  }

  function seriesStatus(): SeriesStatus {
    if (isDownloading) return 'downloading';
    const monitored = item.monitored === true;
    const complete = epCount > 0 && epFileCount >= epCount;
    const status = String(item.status || '').toLowerCase();
    if (monitored && epCount > 0 && epFileCount < epCount) {
      return 'monitored_incomplete';
    }
    if (status.includes('continuing') && complete) return 'continuing_full';
    if (status.includes('upcoming')) return 'upcoming';
    if (status.includes('ended')) return 'ended';
    if (status.includes('continuing')) return 'continuing';
    return 'unknown';
  }

  function movieStatusColor(): string {
    const status = movieStatus();
    if (status === 'downloading') return 'var(--cui-accent)';
    if (status === 'downloaded_monitored') return 'var(--cui-success)';
    if (status === 'missing_monitored') return 'var(--cui-danger)';
    return 'var(--cui-warning)';
  }

  function seriesStatusColor(): string {
    const status = seriesStatus();
    if (status === 'downloading') return 'var(--cui-accent)';
    if (status === 'continuing_full') return 'var(--cui-primary)';
    if (status === 'monitored_incomplete') return 'var(--cui-danger)';
    if (status === 'ended') return 'var(--cui-success)';
    return 'var(--cui-warning)';
  }

  function statusColor(): string {
    return isSeries ? seriesStatusColor() : movieStatusColor();
  }

  function statusLabel(): string {
    if (!isSeries) {
      const status = movieStatus();
      if (status === 'downloading') return 'DOWNLOADING';
      if (status === 'downloaded_monitored') return 'DOWNLOADED · MONITORED';
      if (status === 'missing_monitored') return 'MISSING · MONITORED';
      return 'MISSING · UNMONITORED';
    }
    const status = seriesStatus();
    if (status === 'downloading') return 'DOWNLOADING';
    if (status === 'continuing_full') return 'CONTINUING · FULLY CAUGHT UP';
    if (status === 'monitored_incomplete') return 'MONITORED · INCOMPLETE';
    if (status === 'upcoming') return 'UPCOMING';
    if (status === 'ended') return 'ENDED';
    if (status === 'continuing') return 'CONTINUING';
    return 'UNKNOWN';
  }

  function showStatusBar(): boolean {
    return !disableTopStatusBar && !isSeries;
  }

  function showSeriesTopProgress(): boolean {
    return !disableTopStatusBar && isSeries && epCount > 0;
  }

  function showScrimProgress(): boolean {
    return disableTopStatusBar && isSeries && epCount > 0;
  }

  function showFillRate(): boolean {
    return isSeries && progress > 0;
  }

  function seriesProgressTitle(): string {
    return `${statusLabel()} · ${epFileCount}/${epCount} episodes`;
  }

  function seriesProgressLabel(): string {
    return `Series fill rate ${progress}%`;
  }

  function taskTmdbId(task: unknown): number | null {
    const rec = (task ?? {}) as Record<string, unknown>;
    const direct = Number(rec.tmdb_id ?? rec.tmdbId);
    if (Number.isFinite(direct) && direct > 0) return direct;
    const match = String(rec.info_path || rec.infoPath || '').match(/\/(movie|tv)\/(\d+)/i);
    if (match?.[2]) {
      const parsed = Number(match[2]);
      if (Number.isFinite(parsed) && parsed > 0) return parsed;
    }
    return null;
  }

  function isActiveTaskFor(task: unknown, tmdbId: number): boolean {
    const taskId = taskTmdbId(task);
    if (!taskId || taskId !== tmdbId) return false;
    const rec = (task ?? {}) as Record<string, unknown>;
    const state = String(rec.state || '').toUpperCase();
    return (
      state !== 'COMPLETED' && state !== 'FAILED' && state !== 'CANCELLED' && state !== 'SKIPPED'
    );
  }

  $effect(() => {
    const tmdbId = itemTmdbId();
    if (!tmdbId) return;

    isDownloading = Array.from(downloadStore.downloads.values()).some((task) =>
      isActiveTaskFor(task, tmdbId),
    );
    for (const tasks of downloadStore.batchItems.values()) {
      if (tasks.some((task) => isActiveTaskFor(task, tmdbId))) {
        isDownloading = true;
        break;
      }
    }

    // Store may still be loading: watch it briefly.
    if (!isDownloading) {
      const unsubscribe = downloadStore.subscribe((state) => {
        const inDownloads = Array.from(state.downloads.values()).some((task) =>
          isActiveTaskFor(task, tmdbId),
        );
        const inBatches = Array.from(state.batchItems.values()).some((tasks) =>
          tasks.some((task) => isActiveTaskFor(task, tmdbId)),
        );
        isDownloading = inDownloads || inBatches;
      });
      setTimeout(unsubscribe, 2000);
    }

    const offUpdated = onDownloadEvent('TASK_UPDATED', (event) => {
      const task = event.detail;
      const taskId = taskTmdbId(task);
      if (!taskId || taskId !== tmdbId) return;
      const state = String(task?.state || '').toUpperCase();
      isDownloading = state !== 'COMPLETED';
    });

    const offCompleted = onDownloadEvent('TASK_COMPLETED', (event) => {
      const task = event.detail;
      const taskId = taskTmdbId(task);
      if (!taskId || taskId !== tmdbId) return;
      isDownloading = false;
      item.hasFile = true;
      item.monitored = true;
      fetchLibraryOverview().catch(() => {});
      downloadStore.fetchAll().catch(() => {});
    });

    return () => {
      offUpdated();
      offCompleted();
    };
  });
</script>

<!-- ─── LIST VIEW ─── -->
{#if viewMode === 'list'}
  <a
    href={identity?.type === 'tv'
      ? resolve('/tv/[id]', { id: String(identity.tvdbId) })
      : identity?.type === 'movie'
        ? resolve('/movie/[id]', { id: String(identity.tmdbId) })
        : isSeries && item.id
          ? resolve('/library/series/[id]', { id: String(item.id) })
          : !isSeries && item.id
            ? resolve('/movie/[id]', { id: `lib-${item.id}` })
            : resolve('/library')}
    class="media-card list-view"
  >
    {#if showStatusBar()}
      <div
        class="library-status-bar"
        style={`background:${statusColor()}`}
        title={statusLabel()}
      ></div>
    {:else if showSeriesTopProgress()}
      <div
        class="series-top-progress"
        title={seriesProgressTitle()}
        aria-label={seriesProgressLabel()}
      >
        <div class="series-top-progress-track">
          <div
            class="series-top-progress-fill"
            style={`width:${progress}%; background:${statusColor()}`}
          ></div>
        </div>
        <span
          class="series-top-progress-count"
          style={`color:${statusColor()}`}
          title={`${epFileCount} of ${epCount} episodes acquired`}>{epFileCount}/{epCount}</span
        >
      </div>
    {/if}
    <div class="list-poster-wrap">
      {#if posterUrl && !posterFailed}
        <img
          src={posterUrl}
          alt={item.title}
          class="poster"
          loading="lazy"
          onerror={() => {
            posterFailed = true;
          }}
        />
      {:else}
        <div class="poster placeholder">
          <span class="material-icons" aria-hidden="true">{isSeries ? 'live_tv' : 'movie'}</span>
        </div>
      {/if}
    </div>
    <div class="card-info">
      <div class="card-title-row">
        <div class="card-title" title={item.title}>{item.title}</div>
      </div>
      <div class="card-meta-row">
        {#if item.year}<span class="meta-item">{item.year}</span>{/if}
        {#if isSeries}
          {#if item.statistics?.seasonCount}<span class="meta-item">·</span><span class="meta-item"
              >{item.statistics.seasonCount}S</span
            >{/if}
          {#if item.statistics?.episodeCount}<span class="meta-item">·</span><span class="meta-item"
              >{epFileCount}/{epCount}</span
            >{/if}
        {:else if item.runtime}<span class="meta-item">·</span><span class="meta-item"
            >{item.runtime}m</span
          >{/if}
        <span class="meta-item">·</span>
        <span class="meta-item size-meta"
          >{formatDiskSize(
            isSeries ? item.statistics?.sizeOnDisk || 0 : item.sizeOnDisk || 0,
          )}</span
        >
      </div>
      <div class="card-indicators">
        {#if isSeries}
          {#if showFillRate()}
            <div class="progress-bar-mini">
              <div
                class="progress-fill"
                style={`width:${progress}%; background:${statusColor()}`}
              ></div>
            </div>
          {/if}
          {#if missing > 0}
            <span class="indicator-badge missing">{missing} missing</span>
          {/if}
          {#if item.monitored}
            <span class="indicator-badge monitored">Monitored</span>
          {/if}
        {:else if item.monitored}
          <span class="indicator-badge monitored">Monitored</span>
        {/if}
      </div>
    </div>
  </a>

  <!-- ─── GRID / POSTER CARD VIEW ─── -->
{:else}
  <a
    href={identity?.type === 'tv'
      ? resolve('/tv/[id]', { id: String(identity.tvdbId) })
      : identity?.type === 'movie'
        ? resolve('/movie/[id]', { id: String(identity.tmdbId) })
        : isSeries && item.id
          ? resolve('/library/series/[id]', { id: String(item.id) })
          : !isSeries && item.id
            ? resolve('/movie/[id]', { id: `lib-${item.id}` })
            : resolve('/library')}
    class="media-card poster-card"
  >
    <div class="poster-wrap">
      {#if posterUrl && !posterFailed}
        <img
          src={posterUrl}
          alt={item.title}
          class="poster"
          loading="lazy"
          onerror={() => {
            posterFailed = true;
          }}
        />
      {:else}
        <div class="poster placeholder">
          <span class="material-icons" aria-hidden="true">{isSeries ? 'live_tv' : 'movie'}</span>
        </div>
      {/if}
      {#if showStatusBar()}
        <div
          class="library-status-bar"
          style={`background:${statusColor()}`}
          title={statusLabel()}
        ></div>
      {:else if showSeriesTopProgress()}
        <div
          class="series-top-progress"
          title={seriesProgressTitle()}
          aria-label={seriesProgressLabel()}
        >
          <div class="series-top-progress-track">
            <div
              class="series-top-progress-fill"
              style={`width:${progress}%; background:${statusColor()}`}
            ></div>
          </div>
          <span
            class="series-top-progress-count"
            style={`color:${statusColor()}`}
            title={`${epFileCount} of ${epCount} episodes acquired`}>{epFileCount}/{epCount}</span
          >
        </div>
      {/if}

      <!-- Bottom gradient scrim — title lives here, never cropped -->
      <div class="card-scrim">
        {#if showScrimProgress()}
          <div class="scrim-progress">
            <div class="scrim-progress-bar">
              <div
                class="scrim-progress-fill"
                style={`width:${progress}%; background:${statusColor()}`}
              ></div>
            </div>
            <span class="scrim-ep-count">{epFileCount}/{epCount}</span>
          </div>
        {/if}
        <div class="scrim-title" title={item.title}>{item.title}</div>
        <div class="scrim-meta">
          {#if item.year}<span>{item.year}</span>{/if}
          {#if isSeries && item.statistics?.seasonCount}
            <span>· {item.statistics.seasonCount}S</span>
          {:else if !isSeries && item.runtime}
            <span>· {item.runtime}m</span>
          {/if}
        </div>
      </div>
    </div>
  </a>
{/if}

<style>
  .media-card {
    text-decoration: none;
    color: inherit;
    display: block;
    border-radius: var(--cui-radius-surface, 10px);
    cursor: pointer;
    position: relative;
  }
  .media-card:where(.poster-card) {
    display: block;
    width: 100%;
    height: auto;
  }
  .media-card:where(.poster-card):focus-visible,
  .media-card.list-view:focus-visible {
    width: 100%;
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .poster-wrap {
    position: relative;
    aspect-ratio: 2/3;
    border-radius: var(--cui-radius-surface, 10px);
    overflow: hidden;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      box-shadow var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-emphasized);
    will-change: transform;
  }

  /* Halftone bleed on hover — one authored reveal, not a decoration everywhere */
  .poster-wrap::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0;
    pointer-events: none;
    z-index: 2;
    mask-image: linear-gradient(to top, black 0%, transparent 65%);
    -webkit-mask-image: linear-gradient(to top, black 0%, transparent 65%);
    transition: opacity var(--cui-duration-base) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .media-card.poster-card:hover .poster-wrap {
      transform: translateY(-5px) scale(1.02);
      border-color: color-mix(in srgb, var(--cui-primary) 40%, transparent);
      box-shadow: var(--cui-shadow-glass-hover), var(--cui-glow-primary);
    }

    .media-card.poster-card:hover .poster-wrap::after {
      opacity: 0.06;
    }
    .media-card.poster-card:hover .poster {
      filter: brightness(1.08);
    }
  }
  .library-status-bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 4px;
    z-index: 3;
    overflow: visible;
    box-shadow: 0 1px 6px var(--cui-glass);
  }
  .library-status-bar:before {
    content: '';
    position: absolute;
    inset: 0;
    background: inherit;
  }
  .library-status-bar:after {
    content: '';
    position: absolute;
    inset: -2px 0 0;
    background: inherit;
    opacity: 0.65;
    filter: blur(8px);
    z-index: -1;
  }
  .media-card:hover .library-status-bar:after {
    opacity: 0.85;
  }
  .media-card:hover .library-status-bar:before {
    filter: brightness(1.08);
  }
  .library-status-bar[style*='var(--cui-info)'] {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-info) 95%, transparent),
      color-mix(in srgb, var(--cui-info) 75%, var(--cui-text-primary))
    ) !important;
  }
  .library-status-bar[style*='var(--cui-warning)'] {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-warning) 95%, transparent),
      color-mix(in srgb, var(--cui-warning) 75%, var(--cui-text-primary))
    ) !important;
  }
  .library-status-bar[style*='var(--cui-danger)'] {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-danger) 95%, transparent),
      color-mix(in srgb, var(--cui-danger) 75%, var(--cui-text-primary))
    ) !important;
  }
  .library-status-bar[style*='var(--cui-success)'] {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-success) 95%, transparent),
      color-mix(in srgb, var(--cui-success) 75%, var(--cui-text-primary))
    ) !important;
  }
  .library-status-bar[style*='var(--cui-text-tertiary)'] {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-text-tertiary) 95%, transparent),
      color-mix(in srgb, var(--cui-text-secondary) 85%, transparent)
    ) !important;
  }
  .poster {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: filter var(--cui-duration-base) var(--cui-ease-standard);
  }
  .poster.placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--cui-text-tertiary);
    background: var(--cui-surface-hover);
    width: 100%;
    height: 100%;
  }
  .card-scrim {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-surface-0) 98%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 84%, transparent) 52%,
      transparent 100%
    );
    padding: 1.15rem 0.65rem 0.55rem;
    display: flex;
    flex-direction: column;
    gap: 3px;
    z-index: 1;
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .media-card.poster-card:hover .card-scrim {
    background: linear-gradient(
      to top,
      var(--cui-surface-0) 0%,
      color-mix(in srgb, var(--cui-surface-0) 84%, transparent) 50%,
      transparent 100%
    );
  }
  .scrim-title {
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1.2;
    text-shadow: 0 1px 4px color-mix(in srgb, var(--cui-surface-0) 85%, transparent);
  }
  .scrim-meta {
    font-size: 0.6rem;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .series-top-progress {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px 0;
  }
  .series-top-progress-track,
  .scrim-progress-bar {
    flex: 1;
    height: 4px;
    background: color-mix(in srgb, var(--cui-surface-1) 75%, transparent);
    border-radius: var(--cui-radius-full);
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--cui-surface-hover);
  }
  .series-top-progress-fill,
  .scrim-progress-fill {
    height: 100%;
    border-radius: inherit;
    transition: width var(--cui-duration-slow) var(--cui-ease-standard);
  }
  .series-top-progress-count {
    font-size: 0.58rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    line-height: 1;
    text-shadow: 0 1px 3px color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
    flex-shrink: 0;
  }
  .scrim-progress {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 2px;
  }
  .scrim-ep-count {
    font-size: 0.5rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .media-card.list-view {
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr);
    gap: 0.65rem;
    align-items: center;
    padding: 0.55rem;
    width: 100%;
    max-width: 100%;
    min-width: 0;
    box-sizing: border-box;
    background: color-mix(in srgb, var(--cui-text-primary) 2%, transparent);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    overflow: hidden;
    transition:
      transform var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .media-card.list-view:hover {
    transform: translate(4px);
    background: var(--cui-surface-hover);
    border-color: var(--cui-glass-border-active);
  }
  .list-poster-wrap {
    width: 56px;
    height: 84px;
    border-radius: var(--cui-radius-sm);
    overflow: hidden;
    flex-shrink: 0;
    background: var(--cui-surface-hover);
  }
  .list-poster-wrap .poster {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .card-info {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    width: 100%;
    overflow: hidden;
  }
  .card-title-row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .card-title {
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1.25;
    flex: 1;
    min-width: 0;
  }
  .card-meta-row {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .meta-item {
    font-size: 0.62rem;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .size-meta {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
    opacity: 0.88;
  }
  .card-indicators {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
    flex-wrap: wrap;
  }
  .indicator-badge {
    font-size: 0.52rem;
    font-weight: 700;
    line-height: 1;
    padding: 3px 6px;
    border-radius: var(--cui-radius-full);
    border: 1px solid transparent;
    white-space: nowrap;
  }
  .indicator-badge.missing {
    color: var(--cui-warning);
    background: color-mix(in srgb, var(--cui-warning) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-warning) 35%, transparent);
  }
  .indicator-badge.monitored {
    color: var(--cui-info);
    background: color-mix(in srgb, var(--cui-info) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-info) 35%, transparent);
  }
  .progress-bar-mini {
    width: 72px;
    max-width: 100%;
    height: 3px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-glass-border);
    overflow: hidden;
    flex-shrink: 0;
  }
  .progress-fill {
    height: 100%;
    border-radius: var(--cui-radius-full);
  }
  @media (max-width: 420px) {
    .media-card.list-view {
      grid-template-columns: 48px minmax(0, 1fr);
      gap: 0.55rem;
      padding: 0.45rem;
    }
    .list-poster-wrap {
      width: 48px;
      height: 72px;
    }
    .card-title {
      font-size: 0.72rem;
    }
    .indicator-badge,
    .meta-item {
      font-size: 0.5rem;
    }
    .progress-bar-mini {
      width: 56px;
    }
    .series-top-progress {
      gap: 4px;
      padding: 4px 5px 0;
    }
    .series-top-progress-count {
      font-size: 0.52rem;
    }
  }
</style>
