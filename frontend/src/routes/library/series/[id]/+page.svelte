<script lang="ts">
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { Badge, Button, ErrorState } from '@media-set/core-ui';
  import { get } from '$lib/api/client';
  import type { EpisodeDto } from '$lib/api/generated/EpisodeDto';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
  import MediaTracksBadges from '$lib/components/subtitles/MediaTracksBadges.svelte';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import { getPosterUrl } from '$lib/services/tmdb';
  import { formatDiskSize } from '$lib/stores/arr';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  const seriesId = $derived(Number(page.params.id));

  let series = $state<LibraryItemDto | null>(null);
  let episodes = $state<EpisodeDto[]>([]);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let activeSeason = $state<number | 'all'>('all');
  let activeEpisode = $state<EpisodeDto | null>(null);
  let posterFailed = $state(false);
  const resolvedPoster = $derived(getPosterUrl(series?.poster ?? null, 'w500'));

  function toPositiveId(val: bigint | number | null | undefined): number | null {
    if (val === null || val === undefined) return null;
    const num = Number(val);
    return Number.isFinite(num) && num > 0 ? num : null;
  }

  async function loadSeries(targetId: number) {
    if (!Number.isFinite(targetId) || targetId <= 0) {
      series = null;
      episodes = [];
      loadError = 'Invalid series identifier.';
      loading = false;
      return;
    }

    loading = true;
    loadError = null;
    try {
      const detail = await get<SeriesDetailDto>(`/api/library/series/${targetId}`);
      series = detail.series;
      episodes = detail.episodes;
      pageHeader.set({
        kind: 'title',
        icon: 'tv',
        title: detail.series.title || 'Series Detail',
        accent: 'var(--cui-accent)',
        backHref: '/library',
      });
    } catch (err) {
      loadError =
        err instanceof Error ? err.message : 'Could not load series details from Embedded Library.';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    const id = seriesId;
    activeSeason = 'all';
    activeEpisode = null;
    posterFailed = false;
    pageHeader.set({
      kind: 'title',
      icon: 'tv',
      title: 'Series Detail',
      accent: 'var(--cui-accent)',
      backHref: '/library',
    });
    void loadSeries(id);
  });

  const seasons = $derived.by(() => {
    const seen: Record<number, true> = {};
    const list: number[] = [];
    for (const ep of episodes) {
      if (!seen[ep.season]) {
        seen[ep.season] = true;
        list.push(ep.season);
      }
    }
    return list.sort((a, b) => a - b);
  });

  const filteredEpisodes = $derived.by(() => {
    if (activeSeason === 'all') return episodes;
    return episodes.filter((ep) => ep.season === activeSeason);
  });

  const seasonStats = $derived.by(() => {
    const total = filteredEpisodes.length;
    const withFile = filteredEpisodes.filter((ep) => ep.has_file).length;
    return { total, withFile, missing: total - withFile };
  });

  const totalEpisodesCount = $derived(series?.total_episode_count ?? episodes.length);
  const acquiredEpisodesCount = $derived(
    series?.episode_file_count ?? episodes.filter((ep) => ep.has_file).length,
  );

  const overallProgress = $derived.by(() => {
    if (totalEpisodesCount <= 0) return 0;
    return Math.min(100, Math.round((acquiredEpisodesCount / totalEpisodesCount) * 100));
  });

  const modalTitle = $derived.by(() => {
    const base = series?.title || 'Series';
    if (!activeEpisode) return base;
    const code = `S${String(activeEpisode.season).padStart(2, '0')}E${String(activeEpisode.episode).padStart(2, '0')}`;
    return activeEpisode.title ? `${base} - ${code} · ${activeEpisode.title}` : `${base} - ${code}`;
  });

  function formatAirDate(ms: bigint | number | null | undefined): string {
    if (ms === null || ms === undefined) return '-';
    const num = Number(ms);
    if (!Number.isFinite(num) || num <= 0) return '-';
    return new Date(num).toLocaleDateString('en-US', {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    });
  }

  function fileBasename(filePath: string | null | undefined): string | null {
    if (!filePath) return null;
    const parts = filePath.split(/[/\\]/);
    return parts[parts.length - 1] || null;
  }

  function getStatusLabel(status?: string | null): string {
    if (!status) return 'UNKNOWN';
    if (status === 'continuing') return 'CONTINUING';
    if (status === 'ended') return 'ENDED';
    if (status === 'upcoming') return 'UPCOMING';
    return status.toUpperCase();
  }

  function episodeRowKey(ep: EpisodeDto): string {
    return `${ep.season}:${ep.episode}:${ep.file_id ?? 'nofile'}`;
  }
</script>

<svelte:head>
  <title>{series?.title || 'Series'} - Library - Flasharr</title>
</svelte:head>

<div class="series-detail">
  {#if loading}
    <div class="skeleton-shell" aria-label="Loading series details">
      <div class="skeleton-hero">
        <div class="sk-poster"></div>
        <div class="sk-info">
          <div class="sk-line sk-title"></div>
          <div class="sk-line sk-meta"></div>
          <div class="sk-line sk-bar"></div>
        </div>
      </div>
      <div class="skeleton-rows">
        {#each [1, 2, 3, 4, 5] as row (row)}
          <div class="sk-ep-row"></div>
        {/each}
      </div>
    </div>
  {:else if loadError}
    <ErrorState
      title="Series unavailable"
      message={loadError}
      showRetry
      onRetry={() => loadSeries(seriesId)}
    />
  {:else if series}
    <!-- Hero Section -->
    <div
      class="hero"
      style={resolvedPoster && !posterFailed
        ? `background-image: url('${resolvedPoster}')`
        : undefined}
    >
      <div class="hero-overlay"></div>
      <div class="hero-halftone" aria-hidden="true"></div>
      <div class="hero-content">
        <div class="hero-poster">
          {#if resolvedPoster && !posterFailed}
            <img
              src={resolvedPoster}
              alt={series.title}
              onerror={() => {
                posterFailed = true;
              }}
            />
          {:else}
            <div class="poster-placeholder">
              <span class="material-icons" aria-hidden="true">live_tv</span>
            </div>
          {/if}
        </div>
        <div class="hero-info">
          <h1>{series.title}</h1>
          <div class="hero-meta">
            <Badge
              variant={series.status === 'continuing'
                ? 'success'
                : series.status === 'upcoming'
                  ? 'warning'
                  : 'default'}
              size="xs"
            >
              {getStatusLabel(series.status)}
            </Badge>
            {#if series.year}
              <span class="meta-item">{series.year}</span>
            {/if}
            {#if (series.season_count ?? seasons.length) > 0}
              <span class="meta-item">{series.season_count ?? seasons.length} Seasons</span>
            {/if}
            {#if series.quality_profile}
              <Badge variant="quality" size="xs">{series.quality_profile}</Badge>
            {/if}
          </div>

          <div class="hero-stats">
            <div class="h-stat">
              <span class="hl">EPISODES</span>
              <span class="hv">{acquiredEpisodesCount}/{totalEpisodesCount}</span>
            </div>
            <div class="h-stat">
              <span class="hl">SIZE</span>
              <span class="hv">{formatDiskSize(series.size_on_disk ?? 0)}</span>
            </div>
            <div class="h-stat">
              <span class="hl">PROGRESS</span>
              <span class="hv">{overallProgress}%</span>
            </div>
          </div>

          <div
            class="hero-progress"
            role="progressbar"
            aria-valuenow={overallProgress}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            <div class="hero-progress-fill" style="width: {overallProgress}%"></div>
          </div>

          {#if series.path}
            <div class="series-root-path" title={series.path}>
              <span class="material-icons" aria-hidden="true">folder_open</span>
              <span>{series.path}</span>
            </div>
          {/if}
        </div>
      </div>
    </div>

    <!-- Season Tabs -->
    <div class="season-bar">
      <div class="season-tabs" role="tablist" aria-label="Seasons">
        <button
          type="button"
          role="tab"
          aria-selected={activeSeason === 'all'}
          class="season-tab"
          class:active={activeSeason === 'all'}
          onclick={() => (activeSeason = 'all')}
        >
          ALL
        </button>
        {#each seasons as sn (sn)}
          <button
            type="button"
            role="tab"
            aria-selected={activeSeason === sn}
            class="season-tab"
            class:active={activeSeason === sn}
            onclick={() => (activeSeason = sn)}
          >
            S{String(sn).padStart(2, '0')}
          </button>
        {/each}
      </div>
      <div class="season-stats">
        <span>{seasonStats.withFile}/{seasonStats.total} episodes</span>
        {#if seasonStats.missing > 0}
          <span class="missing-count">{seasonStats.missing} missing</span>
        {/if}
      </div>
    </div>

    <!-- Episode List -->
    <div class="episode-list">
      {#each filteredEpisodes as ep (episodeRowKey(ep))}
        {@const epFileId = toPositiveId(ep.file_id)}
        {@const fname = fileBasename(ep.file_path)}
        <div class="episode-row" class:has-file={ep.has_file} class:missing={!ep.has_file}>
          <div class="ep-number">
            <span>
              S{String(ep.season).padStart(2, '0')}E{String(ep.episode).padStart(2, '0')}
            </span>
          </div>

          <div class="ep-info">
            <div class="ep-title">{ep.title || 'TBA'}</div>
            <div class="ep-submeta">
              <span class="ep-date">{formatAirDate(ep.air_date)}</span>
              {#if fname}
                <span class="ep-dot" aria-hidden="true">·</span>
                <span class="ep-filename" title={ep.file_path ?? fname}>{fname}</span>
              {/if}
            </div>
          </div>

          <div class="ep-tracks">
            <MediaTracksBadges
              fileId={epFileId}
              hasFile={ep.has_file}
              compact
              onOpenModal={() => (activeEpisode = ep)}
            />
          </div>

          <div
            class="ep-status"
            title={ep.has_file ? 'File acquired on disk' : 'Missing episode file'}
          >
            {#if ep.has_file}
              <span class="material-icons status-acquired" aria-label="Acquired">check_circle</span>
            {:else}
              <span class="material-icons status-missing" aria-label="Missing">cancel</span>
            {/if}
          </div>
        </div>
      {:else}
        <div class="empty-episodes">
          <span class="material-icons" aria-hidden="true">playlist_remove</span>
          <p>No episodes found for this season filter</p>
        </div>
      {/each}
    </div>
  {:else}
    <div class="not-found-state">
      <span class="material-icons" aria-hidden="true">error_outline</span>
      <span class="not-found-label">SERIES NOT FOUND</span>
      <Button href={resolve('/library')} variant="ghost" size="sm" icon="arrow_back">
        Back to Library
      </Button>
    </div>
  {/if}
</div>

<SubtitleModal
  open={activeEpisode !== null}
  onClose={() => (activeEpisode = null)}
  title={modalTitle}
  fileId={toPositiveId(activeEpisode?.file_id)}
  seriesId={toPositiveId(series?.library_id) ?? (Number.isFinite(seriesId) ? seriesId : null)}
  season={activeEpisode?.season ?? null}
  episode={activeEpisode?.episode ?? null}
  hasFile={Boolean(activeEpisode?.has_file)}
/>

<style>
  .series-detail {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow-y: auto;
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
  }

  /* Skeleton & Not Found */
  .skeleton-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
    padding: var(--cui-space-xl);
  }

  .skeleton-hero {
    display: flex;
    gap: var(--cui-space-lg);
    align-items: flex-start;
  }

  .sk-poster {
    width: 140px;
    aspect-ratio: 2/3;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .sk-info {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding-top: var(--cui-space-xs);
  }

  .sk-line,
  .sk-ep-row {
    background: linear-gradient(
      90deg,
      var(--cui-surface-2) 0%,
      var(--cui-surface-hover) 50%,
      var(--cui-surface-2) 100%
    );
    background-size: 200% 100%;
    animation: series-sk-shimmer 1.5s var(--cui-ease-standard) infinite;
    border: 1px solid var(--cui-glass-border);
  }

  .sk-title {
    width: 280px;
    height: 28px;
  }
  .sk-meta {
    width: 200px;
    height: 16px;
  }
  .sk-bar {
    width: 340px;
    height: 12px;
  }

  .skeleton-rows {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .sk-ep-row {
    height: 54px;
  }

  @keyframes series-sk-shimmer {
    0% {
      background-position: 100% 0;
    }
    100% {
      background-position: -100% 0;
    }
  }

  .not-found-state {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-sm);
    padding: 4rem;
    color: var(--cui-text-tertiary);
    flex: 1;
    overflow: hidden;
  }

  .not-found-state::after,
  .empty-episodes::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .not-found-state .material-icons {
    font-size: 42px;
    opacity: 0.35;
  }

  .not-found-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.15em;
  }

  /* Hero */
  .hero {
    position: relative;
    min-height: 260px;
    background-color: var(--cui-surface-2);
    background-size: cover;
    background-position: center;
    border-bottom: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
    overflow: hidden;
  }

  .hero-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-surface-1) 96%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-1) 88%, transparent) 45%,
      color-mix(in srgb, var(--cui-surface-1) 75%, transparent) 100%
    );
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
  }

  .hero-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 65%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 65%);
  }

  .hero-content {
    position: relative;
    z-index: 1;
    display: flex;
    gap: 1.5rem;
    padding: 2rem;
    align-items: flex-start;
  }

  .hero-poster {
    width: 140px;
    flex-shrink: 0;
    overflow: hidden;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-3);
    box-shadow: var(--cui-shadow-glass);
  }

  .hero-poster img {
    width: 100%;
    display: block;
  }

  .poster-placeholder {
    aspect-ratio: 2/3;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-surface-2);
    color: var(--cui-text-tertiary);
  }

  .poster-placeholder .material-icons {
    font-size: 44px;
    opacity: 0.4;
  }

  .hero-info {
    flex: 1;
    min-width: 0;
  }

  .hero-info h1 {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-2xl);
    font-weight: 800;
    margin: 0 0 0.55rem;
    color: var(--cui-text-primary);
  }

  .hero-meta {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    margin-bottom: 1rem;
    flex-wrap: wrap;
  }

  .meta-item {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }

  .hero-stats {
    display: flex;
    gap: 1.75rem;
    margin-bottom: 0.75rem;
  }

  .h-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .h-stat .hl {
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.12em;
    color: var(--cui-text-tertiary);
  }

  .h-stat .hv {
    font-family: var(--cui-font-mono);
    font-size: 0.9rem;
    font-weight: 800;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .hero-progress {
    height: 4px;
    background: var(--cui-surface-hover);
    overflow: hidden;
    margin-bottom: 0.85rem;
    max-width: 420px;
  }

  .hero-progress-fill {
    height: 100%;
    background: linear-gradient(90deg, var(--cui-primary), var(--cui-accent));
    transition: width var(--cui-duration-glacial) var(--cui-ease-emphasized);
  }

  .series-root-path {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-family: var(--cui-font-mono);
    font-size: 11px;
    color: var(--cui-text-tertiary);
    max-width: 100%;
  }

  .series-root-path .material-icons {
    font-size: 14px;
    color: var(--cui-primary);
    opacity: 0.75;
  }

  .series-root-path span:last-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Season Bar */
  .season-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.75rem 1.5rem;
    background: var(--cui-surface-1);
    border-bottom: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
    gap: 1rem;
  }

  .season-tabs {
    display: flex;
    gap: 4px;
    overflow-x: auto;
    flex: 1;
  }

  .season-tab {
    min-height: 32px;
    padding: 0.35rem 0.85rem;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font-size: 11px;
    font-weight: 800;
    letter-spacing: 0.08em;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    white-space: nowrap;
    font-family: var(--cui-font-mono);
  }

  .season-tab.active {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }

  .season-tab:hover:not(.active) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .season-stats {
    display: flex;
    gap: 0.75rem;
    font-size: 11px;
    font-weight: 800;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .missing-count {
    color: var(--cui-gold);
  }

  /* Episode List */
  .episode-list {
    flex: 1;
    overflow-y: auto;
    padding: 0.5rem 1.5rem 2rem;
  }

  .episode-row {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .episode-row:hover {
    background: var(--cui-surface-hover);
  }

  .episode-row.missing {
    opacity: 0.72;
  }

  .episode-row.missing:hover {
    opacity: 1;
  }

  .ep-number {
    font-family: var(--cui-font-mono);
    font-size: 0.75rem;
    font-weight: 800;
    color: var(--cui-primary);
    min-width: 72px;
    font-variant-numeric: tabular-nums;
  }

  .episode-row.missing .ep-number {
    color: var(--cui-text-tertiary);
  }

  .ep-info {
    flex: 1 1 220px;
    min-width: 0;
  }

  .ep-title {
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .episode-row.missing .ep-title {
    color: var(--cui-text-secondary);
  }

  .ep-submeta {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 3px;
    min-width: 0;
  }

  .ep-date,
  .ep-dot,
  .ep-filename {
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    color: var(--cui-text-tertiary);
  }

  .ep-date {
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
  }

  .ep-filename {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ep-tracks {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-shrink: 0;
  }

  .ep-status {
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }

  .ep-status .material-icons {
    font-size: 18px;
  }

  .status-acquired {
    color: var(--cui-secondary);
  }

  .status-missing {
    color: var(--cui-danger);
    opacity: 0.55;
  }

  .empty-episodes {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    padding: 3rem;
    color: var(--cui-text-tertiary);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    overflow: hidden;
  }

  .empty-episodes .material-icons {
    font-size: 36px;
    opacity: 0.35;
  }

  .empty-episodes p {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  /* Scrollbar */
  .episode-list::-webkit-scrollbar,
  .series-detail::-webkit-scrollbar {
    width: 4px;
  }
  .episode-list::-webkit-scrollbar-track,
  .series-detail::-webkit-scrollbar-track {
    background: transparent;
  }
  .episode-list::-webkit-scrollbar-thumb,
  .series-detail::-webkit-scrollbar-thumb {
    background: var(--cui-glass-border);
  }

  /* Mobile */
  @media (max-width: 900px) {
    .episode-row {
      flex-wrap: wrap;
    }

    .ep-tracks {
      width: 100%;
      justify-content: flex-start;
      padding-left: 88px;
    }
  }

  @media (max-width: 768px) {
    .hero-content {
      flex-direction: column;
      align-items: center;
      text-align: center;
    }

    .hero-poster {
      width: 104px;
    }
    .hero-info h1 {
      font-size: var(--cui-text-xl);
    }
    .hero-meta,
    .hero-stats {
      justify-content: center;
    }
    .hero-progress {
      max-width: 100%;
    }

    .season-bar {
      flex-direction: column;
      align-items: flex-start;
    }
    .season-tabs {
      width: 100%;
    }

    .ep-tracks {
      padding-left: 0;
    }

    .episode-list {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-lg)
      );
    }
  }
</style>
