<script lang="ts">
  import { ArrowRight, Play, Star } from 'lucide-svelte';
  import { onDestroy } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, type BadgeVariant } from '@media-set/core-ui';
  import { fetchTrailer, shouldSuppressHoverPreview } from '$lib/api/p0';
  import TrailerPreviewModal from '$lib/components/media/TrailerPreviewModal.svelte';
  import { getBackdropUrl, getPosterUrl } from '$lib/services/tmdb';
  import { downloadStore, onDownloadEvent } from '$lib/stores/downloads.svelte';
  import { fetchLibraryOverview } from '$lib/stores/arr';

  type StatusColor = 'blue' | 'yellow' | 'red' | 'green' | 'purple' | 'gray';

  interface Props {
    id: number;
    title: string;
    posterPath?: string | null;
    backdropPath?: string | null;
    mode?: 'poster' | 'banner';
    voteAverage?: number;
    releaseDate?: string;
    overview?: string;
    mediaType?: 'movie' | 'tv';
    badge?: { text: string; variant?: BadgeVariant; color?: string };
    /** Library status colour; drawn as a thin bar across the top of the card. */
    statusType?: StatusColor | string | null;
    /** Library status text shown above the title. */
    statusLabel?: string | null;
    onClick?: () => void;
    hideDetailsButton?: boolean;
  }

  let {
    id,
    title,
    posterPath = null,
    backdropPath = null,
    mode = 'poster',
    voteAverage = 0,
    releaseDate = '',
    overview = '',
    mediaType = 'movie',
    badge,
    statusType,
    statusLabel,
    onClick,
    hideDetailsButton = true,
  }: Props = $props();

  let loaded = $state(false);
  let hoverPreviewKey = $state<string | null>(null);
  let modalTrailerKey = $state<string | null>(null);
  let trailerModalOpen = $state(false);
  let hoverTimer: ReturnType<typeof setTimeout> | null = null;

  function clearHoverTimer() {
    if (hoverTimer) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
  }

  function handlePointerEnter(e: PointerEvent) {
    if (e.pointerType !== 'mouse' || shouldSuppressHoverPreview()) return;
    clearHoverTimer();
    hoverTimer = setTimeout(async () => {
      const kind = mediaType === 'tv' ? 'tv' : 'movie';
      const tr = await fetchTrailer(kind, id);
      if (tr?.youtube_key && hoverTimer !== null) {
        hoverPreviewKey = tr.youtube_key;
      }
    }, 850);
  }

  function handlePointerLeave() {
    clearHoverTimer();
    hoverPreviewKey = null;
  }

  async function openTrailerModal(e: MouseEvent) {
    e.stopPropagation();
    e.preventDefault();
    handlePointerLeave();
    const kind = mediaType === 'tv' ? 'tv' : 'movie';
    const tr = await fetchTrailer(kind, id);
    modalTrailerKey = tr?.youtube_key ?? null;
    trailerModalOpen = true;
  }

  onDestroy(() => {
    clearHoverTimer();
  });

  const hasLibraryStatus = $derived(
    Boolean(statusType && statusType !== 'gray' && statusLabel && statusLabel !== 'NOT IN LIBRARY'),
  );

  function getImageUrl(path: string | null): string {
    if (mode === 'poster') {
      return getPosterUrl(path, 'w342') || '/images/placeholder-poster.svg';
    }
    return getBackdropUrl(path, 'w780') || '/images/placeholder-banner.png';
  }

  function getYear(date: string): string {
    return date?.substring(0, 4) || 'N/A';
  }

  const cardHref = $derived(
    mediaType === 'tv'
      ? resolve('/tv/[id]', { id: String(id) })
      : resolve('/movie/[id]', { id: String(id) }),
  );

  function statusColor(): string {
    switch (statusType) {
      case 'blue':
        return 'var(--cui-info)';
      case 'yellow':
        return 'var(--cui-warning)';
      case 'red':
        return 'var(--cui-danger)';
      case 'green':
        return 'var(--cui-success)';
      case 'purple':
        return 'var(--cui-accent)';
      case 'gray':
        return 'var(--cui-text-tertiary)';
      default:
        return 'transparent';
    }
  }

  function cardTmdbId(): number | null {
    const value = Number(id);
    return Number.isFinite(value) && value > 0 ? value : null;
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

  // Live status: follow download events for this title.
  $effect(() => {
    const tmdbId = cardTmdbId();
    if (!tmdbId) return;

    const offUpdated = onDownloadEvent('TASK_UPDATED', (event) => {
      const task = event.detail;
      const taskId = taskTmdbId(task);
      if (!taskId || taskId !== tmdbId) return;
      const state = String(task?.state || '').toUpperCase();
      statusType = state === 'COMPLETED' ? 'green' : 'purple';
      statusLabel = state === 'COMPLETED' ? 'DOWNLOADED · MONITORED' : 'DOWNLOADING';
    });

    const offCompleted = onDownloadEvent('TASK_COMPLETED', (event) => {
      const task = event.detail;
      const taskId = taskTmdbId(task);
      if (!taskId || taskId !== tmdbId) return;
      statusType = 'green';
      statusLabel = 'DOWNLOADED · MONITORED';
      fetchLibraryOverview().catch(() => {});
      downloadStore.fetchAll().catch(() => {});
    });

    return () => {
      offUpdated();
      offCompleted();
    };
  });
</script>

<div
  class="media-card-v3 mode-{mode}"
  onpointerenter={handlePointerEnter}
  onpointerleave={handlePointerLeave}
>
  <div class="card-inner">
    {#if onClick}
      <button
        type="button"
        class="card-primary-hit"
        {title}
        aria-label={`${title}${releaseDate ? ` (${getYear(releaseDate)})` : ''}`}
        onclick={onClick}
      ></button>
    {:else}
      <a
        href={cardHref}
        class="card-primary-hit"
        {title}
        aria-label={`${title}${releaseDate ? ` (${getYear(releaseDate)})` : ''}`}
      ></a>
    {/if}

    <div class="card-image-wrapper">
      {#if hasLibraryStatus}
        <div
          class="library-status-bar"
          style={`background:${statusColor()}`}
          title={statusLabel || statusType}
        ></div>
      {/if}
      <img
        src={getImageUrl(mode === 'poster' ? posterPath : backdropPath)}
        alt=""
        loading="lazy"
        class:loaded
        onload={() => (loaded = true)}
      />
      {#if hoverPreviewKey}
        <iframe
          class="hover-trailer-frame"
          src={`https://www.youtube-nocookie.com/embed/${encodeURIComponent(hoverPreviewKey)}?autoplay=1&mute=1&controls=0&loop=1&playlist=${encodeURIComponent(hoverPreviewKey)}&modestbranding=1&rel=0`}
          title={`${title} trailer preview`}
          tabindex="-1"
          aria-hidden="true"
          allow="autoplay; encrypted-media"
        ></iframe>
      {/if}
    </div>

    {#if hasLibraryStatus && statusLabel}
      <span class="card-status-corner" style={`--st-col:${statusColor()}`}>{statusLabel}</span>
    {/if}

    <button
      type="button"
      class="trailer-pill-btn"
      aria-label={`Watch ${title} trailer`}
      title="Watch trailer"
      onclick={openTrailerModal}
    >
      <Play size={18} aria-hidden="true" />
    </button>

    <div class="card-overlay">
      <div class="overlay-main">
        {#if badge}
          <div class="badge-container">
            <Badge text={badge.text} variant={badge.variant} color={badge.color} />
          </div>
        {/if}

        <div class="card-title-row">
          <h3 class="card-title">{title}</h3>
        </div>

        <div class="card-stats">
          {#if releaseDate}
            <span class="card-year">{getYear(releaseDate)}</span>
          {/if}

          {#if voteAverage && voteAverage > 0}
            <div class="stat-item rating">
              <Star size={14} aria-hidden="true" />
              <span>{voteAverage.toFixed(1)}</span>
            </div>
          {/if}
          {#if mediaType}
            <span>{mediaType === 'tv' ? 'TV' : 'Movie'}</span>
          {/if}
        </div>
      </div>

      {#if overview}
        <div class="overlay-expand">
          <p class="expand-overview {mode === 'banner' ? 'clamp-2' : ''}">
            {overview}
          </p>
          {#if !hideDetailsButton}
            <div class="expand-actions">
              <div class="btn-more">
                DETAILS
                <ArrowRight size={16} aria-hidden="true" />
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

{#if trailerModalOpen}
  <TrailerPreviewModal
    open={trailerModalOpen}
    {title}
    youtubeKey={modalTrailerKey}
    onClose={() => (trailerModalOpen = false)}
  />
{/if}

<style>
  .media-card-v3 {
    position: relative;
    width: 100%;
    aspect-ratio: 2 / 3;
    container: poster / inline-size;
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-2) url(/images/placeholder-poster.svg) center / cover;
  }
  .mode-banner {
    aspect-ratio: 16 / 9;
    background-image: url(/images/placeholder-banner.png);
  }
  .card-inner,
  .card-primary-hit,
  .card-image-wrapper,
  .card-overlay {
    position: absolute;
    inset: 0;
    border-radius: inherit;
  }
  .card-inner {
    overflow: hidden;
    isolation: isolate;
    border: 1px solid var(--cui-glass-border);
  }
  .card-primary-hit {
    z-index: 4;
    border: 0;
    padding: 0;
    background: transparent;
    cursor: pointer;
  }
  .card-primary-hit:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .hover-trailer-frame {
    position: absolute;
    inset: -8%;
    width: 116%;
    height: 116%;
    border: 0;
    pointer-events: none;
    background: var(--cui-surface-0);
  }
  .library-status-bar {
    position: absolute;
    inset: 0 0 auto;
    height: 3px;
    z-index: 3;
  }
  .card-image-wrapper img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity var(--cui-duration-fast) var(--cui-ease-out);
  }
  .card-image-wrapper img.loaded {
    opacity: 1;
  }
  .card-status-corner,
  .trailer-pill-btn {
    position: absolute;
    top: var(--cui-space-xs);
    background: var(--cui-glass-heavy);
    border-radius: var(--cui-radius-sm);
  }
  .card-status-corner {
    right: var(--cui-space-xs);
    max-width: calc(100% - var(--cui-touch-min) - 24px);
    z-index: 3;
    padding: 4px 6px;
    border: 1px solid color-mix(in srgb, var(--st-col) 60%, transparent);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    line-height: 1.3;
    font-weight: 600;
    overflow-wrap: anywhere;
    text-align: end;
  }
  .trailer-pill-btn {
    left: var(--cui-space-xs);
    z-index: 5;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-primary);
    display: grid;
    place-items: center;
    cursor: pointer;
  }
  .trailer-pill-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .card-overlay {
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: clamp(8px, 6cqi, 16px);
    background: linear-gradient(
      to top,
      var(--cui-surface-0),
      color-mix(in srgb, var(--cui-surface-0) 82%, transparent) 24%,
      transparent 59%
    );
    pointer-events: none;
  }
  .overlay-main {
    display: grid;
    gap: 6px;
  }
  .badge-container :global(.badge) {
    background: var(--cui-glass-heavy);
  }
  .card-title {
    margin: 0;
    font: 700 var(--cui-text-lg)/1.18 var(--cui-font-heading);
    color: var(--cui-text-primary);
    text-shadow: 0 1px 3px var(--cui-surface-0);
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .card-title,
  .expand-overview {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .card-stats,
  .stat-item,
  .btn-more {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .stat-item {
    gap: 4px;
    color: var(--cui-gold);
  }
  .overlay-expand {
    display: none;
    margin-top: var(--cui-space-xs);
  }
  .expand-overview {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-primary);
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }
  .expand-overview.clamp-2 {
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .btn-more {
    margin-top: 6px;
    color: var(--cui-primary);
  }
  .media-card-v3:focus-within .overlay-expand {
    display: block;
  }
  .media-card-v3:focus-within .card-overlay {
    background: linear-gradient(to top, var(--cui-surface-0), var(--cui-glass) 55%, transparent);
  }
  @media (hover: hover) {
    .media-card-v3:hover .card-inner {
      border-color: var(--cui-glass-border-active);
    }
    .media-card-v3:hover .overlay-expand {
      display: block;
    }
    .media-card-v3:hover .card-overlay {
      background: linear-gradient(to top, var(--cui-surface-0), var(--cui-glass) 55%, transparent);
    }
    .trailer-pill-btn:hover {
      background: var(--cui-primary);
      color: var(--cui-surface-0);
    }
  }
  @container poster (width < 175px) {
    .card-status-corner {
      font-size: var(--cui-text-xs);
      text-transform: lowercase;
      padding: 3px;
    }
    .card-status-corner::first-letter {
      text-transform: uppercase;
    }
  }
  @container poster (width < 190px) {
    .card-title {
      font-size: var(--cui-text-base);
    }
    .expand-overview {
      -webkit-line-clamp: 1;
      line-clamp: 1;
    }
  }
</style>
