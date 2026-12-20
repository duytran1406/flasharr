<script lang="ts">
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
        aria-label={`${title}${releaseDate ? ` (${getYear(releaseDate)})` : ''}`}
        onclick={onClick}
      ></button>
    {:else}
      <a
        href={cardHref}
        class="card-primary-hit"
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
      <div class="card-shine"></div>
    </div>

    {#if badge}
      <div class="badge-container">
        <Badge text={badge.text} variant={badge.variant} color={badge.color} />
      </div>
    {/if}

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
      <span class="material-icons" aria-hidden="true">play_circle</span>
    </button>

    <div class="card-overlay">
      <div class="overlay-main">
        <div class="card-title-row">
          <h3 class="card-title">{title}</h3>
          {#if releaseDate}
            <span class="card-year">{getYear(releaseDate)}</span>
          {/if}
        </div>

        <div class="card-stats">
          {#if voteAverage && voteAverage > 0}
            <div class="stat-item rating">
              <span class="material-icons" aria-hidden="true">star</span>
              <span>{voteAverage.toFixed(1)}</span>
            </div>
          {/if}
          {#if mediaType}
            <Badge text={mediaType.toUpperCase()} variant="source" size="xs" noDot />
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
                <span class="material-icons" aria-hidden="true">arrow_forward</span>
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
    cursor: pointer;
    background: transparent;
    transition: transform var(--cui-duration-slow) var(--cui-ease-emphasized);
    z-index: 1;
    background-image: url(/images/placeholder-poster.svg);
    background-size: cover;
    background-position: center;
    border-radius: var(--cui-radius-surface, 10px);
  }
  .media-card-v3.mode-banner {
    background-image: url(/images/placeholder-banner.png);
  }
  .media-card-v3.mode-poster {
    aspect-ratio: 2/3;
  }
  .media-card-v3.mode-banner {
    aspect-ratio: 16/9;
  }
  .card-inner {
    position: relative;
    width: 100%;
    height: 100%;
    border-radius: var(--cui-radius-surface, 10px);
    overflow: hidden;
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    transition:
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-slow) var(--cui-ease-standard);
    isolation: isolate;
  }
  .card-primary-hit {
    position: absolute;
    inset: 0;
    z-index: 4;
    border: 0;
    padding: 0;
    background: transparent;
    cursor: pointer;
    border-radius: inherit;
    text-decoration: none;
  }
  .card-primary-hit:focus-visible {
    outline: none;
  }
  .media-card-v3:has(.card-primary-hit:focus-visible) .card-inner {
    border-color: var(--cui-primary);
    box-shadow:
      0 0 0 2px var(--cui-primary),
      0 0 18px var(--cui-input-focus);
  }
  .badge-container,
  .card-status-corner,
  .card-overlay {
    pointer-events: none;
  }
  .media-card-v3:hover {
    transform: scale(1.04) translateY(-5px);
    z-index: 50;
  }
  .media-card-v3:hover .card-inner {
    border-color: color-mix(in srgb, var(--cui-primary) 45%, transparent);
    box-shadow:
      0 20px 50px -10px color-mix(in srgb, var(--cui-primary) 20%, transparent),
      0 0 20px color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }
  .card-image-wrapper {
    position: absolute;
    inset: 0;
    z-index: 1;
    overflow: hidden;
    border-radius: var(--cui-radius-surface, 10px);
  }
  .hover-trailer-frame {
    position: absolute;
    inset: -8%;
    width: 116%;
    height: 116%;
    border: 0;
    z-index: 2;
    pointer-events: none;
    background: var(--cui-surface-0);
  }
  .library-status-bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 4px;
    z-index: 3;
    box-shadow: 0 1px 6px var(--cui-glass);
  }
  .card-image-wrapper img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition:
      transform var(--cui-duration-glacial) var(--cui-ease-standard),
      opacity var(--cui-duration-fast) var(--cui-ease-standard);
    opacity: 0;
  }
  .card-image-wrapper img.loaded {
    opacity: 1;
  }
  .media-card-v3:hover img {
    transform: scale(1.08);
  }
  .card-shine {
    position: absolute;
    top: 0;
    left: -100%;
    width: 50%;
    height: 100%;
    background: linear-gradient(to right, transparent, var(--cui-glass-border), transparent);
    transform: skew(-25deg);
    transition: left var(--cui-duration-glacial) var(--cui-ease-standard);
    z-index: 1;
  }
  .media-card-v3:hover .card-shine {
    left: 150%;
  }
  .badge-container {
    position: absolute;
    top: 0.65rem;
    left: 0.65rem;
    z-index: 5;
  }
  .card-status-corner {
    position: absolute;
    top: 0.65rem;
    right: 0.65rem;
    z-index: 5;
    padding: 0.22rem 0.5rem;
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-surface-0) 84%, transparent);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
    border: 1px solid
      color-mix(in srgb, var(--st-col, var(--cui-primary)) 55%, var(--cui-glass-border));
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.56rem;
    font-weight: 800;
    letter-spacing: 0.06em;
  }
  .trailer-pill-btn {
    position: absolute;
    bottom: 0.85rem;
    right: 0.75rem;
    z-index: 6;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-0) 78%, transparent);
    color: var(--cui-primary);
    display: grid;
    place-items: center;
    opacity: 0;
    transform: scale(0.88);
    cursor: pointer;
    transition:
      opacity var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .media-card-v3:hover .trailer-pill-btn,
  .media-card-v3:focus-within .trailer-pill-btn {
    opacity: 1;
    transform: scale(1);
  }
  .trailer-pill-btn:hover {
    background: var(--cui-primary);
    color: var(--cui-surface-0);
  }
  .trailer-pill-btn .material-icons {
    font-size: 18px;
  }
  .card-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 0.95rem 1rem;
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-surface-0) 98%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 78%, transparent) 34%,
      color-mix(in srgb, var(--cui-surface-0) 18%, transparent) 62%,
      transparent 100%
    );
    border-radius: var(--cui-radius-surface, 10px);
    z-index: 2;
    transition: background var(--cui-duration-slow) var(--cui-ease-standard);
  }
  .card-overlay:before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: var(--cui-radius-md);
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    mask-image: linear-gradient(to top, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to top, black 0%, transparent 70%);
    pointer-events: none;
    z-index: 0;
    transition: opacity var(--cui-duration-base) var(--cui-ease-standard);
  }
  .media-card-v3:hover .card-overlay {
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-surface-0) 98%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 76%, transparent) 55%,
      color-mix(in srgb, var(--cui-surface-0) 36%, transparent) 100%
    );
  }
  .media-card-v3:hover .card-overlay:before {
    opacity: 0.06;
  }
  .card-status {
    display: inline-flex;
    width: fit-content;
    margin-bottom: 0.55rem;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--cui-surface-active);
    border-radius: var(--cui-radius-full);
    background: var(--cui-glass-heavy);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.06em;
  }
  .overlay-main {
    transform: translateY(0);
    transition: transform var(--cui-duration-slow) var(--cui-ease-standard);
  }
  .media-card-v3:hover .overlay-main {
    transform: translateY(0);
  }
  .card-title-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 0.75rem;
    margin-bottom: 0.5rem;
  }
  .card-title {
    margin: 0;
    font-size: 1.05rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    line-height: 1.2;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-shadow: 0 2px 4px color-mix(in srgb, var(--cui-surface-0) 65%, transparent);
  }
  .card-year {
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    opacity: 0.9;
    flex-shrink: 0;
  }
  .card-stats {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }
  .stat-item {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-size: 0.75rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .stat-item.rating {
    color: var(--cui-gold);
  }
  .stat-item.rating .material-icons {
    font-size: 14px;
  }
  .overlay-expand {
    block-size: 0;
    overflow: hidden;
    opacity: 0;
    interpolate-size: allow-keywords;
    transition:
      block-size var(--cui-duration-slow) var(--cui-ease-standard),
      opacity var(--cui-duration-slow) var(--cui-ease-standard),
      margin-top var(--cui-duration-slow) var(--cui-ease-standard);
    display: flex;
    flex-direction: column;
  }
  .media-card-v3:hover .overlay-expand,
  .media-card-v3:focus-within .overlay-expand {
    block-size: auto;
    opacity: 1;
    margin-top: 0.75rem;
  }
  @supports not (interpolate-size: allow-keywords) {
    .overlay-expand {
      block-size: auto;
      max-block-size: 0;
      transition:
        max-block-size var(--cui-duration-slow) var(--cui-ease-standard),
        opacity var(--cui-duration-slow) var(--cui-ease-standard),
        margin-top var(--cui-duration-slow) var(--cui-ease-standard);
    }
    .media-card-v3:hover .overlay-expand,
    .media-card-v3:focus-within .overlay-expand {
      max-block-size: 180px;
    }
  }
  .expand-overview {
    margin: 0;
    font-size: 0.8rem;
    line-height: 1.5;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .expand-overview.clamp-2 {
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .expand-actions {
    margin-top: 0.75rem;
    display: flex;
    justify-content: flex-end;
  }
  .btn-more {
    background: color-mix(in srgb, var(--cui-primary) 5%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, transparent);
    color: var(--cui-primary);
    padding: 0.3rem 0.6rem;
    font-size: 0.65rem;
    font-weight: 900;
    letter-spacing: 0.15em;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
    font-family: var(--cui-font-mono);
    clip-path: polygon(
      4px 0%,
      100% 0%,
      100% calc(100% - 4px),
      calc(100% - 4px) 100%,
      0% 100%,
      0% 4px
    );
  }
  .media-card-v3:hover .btn-more {
    border-color: color-mix(in srgb, var(--cui-primary) 60%, transparent);
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
  }
  .btn-more:hover {
    background: var(--cui-primary);
    color: var(--cui-surface-0);
    border-color: var(--cui-primary);
    box-shadow: 0 0 15px color-mix(in srgb, var(--cui-primary) 40%, transparent);
  }
  .btn-more .material-icons {
    font-size: 14px;
  }
  @media (hover: none), (pointer: coarse) {
    .media-card-v3:hover {
      transform: none;
    }
    .card-overlay {
      background: linear-gradient(
        to top,
        var(--cui-surface-0) 0%,
        color-mix(in srgb, var(--cui-surface-0) 84%, transparent) 48%,
        color-mix(in srgb, var(--cui-surface-0) 18%, transparent) 78%,
        transparent 100%
      );
    }
    .card-title {
      font-size: 1.1rem;
      text-shadow: 0 2px 6px var(--cui-surface-0);
    }
    .card-year,
    .stat-item {
      opacity: 1;
    }
  }
  @media (max-width: 768px) {
    .card-overlay {
      padding: 0.75rem;
      background: linear-gradient(
        to top,
        var(--cui-surface-1) 0%,
        color-mix(in srgb, var(--cui-surface-1) 92%, transparent) 44%,
        color-mix(in srgb, var(--cui-surface-1) 24%, transparent) 74%,
        transparent 100%
      );
    }
    .card-title {
      font-size: 0.88rem;
    }
    .card-status {
      color: var(--cui-text-primary);
      background: var(--cui-surface-2);
      border-color: var(--cui-glass-border);
    }
    .stat-item {
      color: var(--cui-text-primary);
    }
  }
</style>
