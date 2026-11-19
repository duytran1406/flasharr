<script lang="ts">
  import MediaCardPoster from "./MediaCardPoster.svelte";
  import MediaCardBadges from "./MediaCardBadges.svelte";
  import MediaCardActions from "./MediaCardActions.svelte";
  import type { MediaCardBadge, MediaCardItem } from "./media-card.types";

  interface Props {
    item: MediaCardItem;
    badge?: MediaCardBadge;
    isSeries: boolean;
    statusColor: string;
    resolvedStatusType: string | null;
    resolvedStatusLabel: string | null;
    showBadges: boolean;
    showActions: boolean;
    hideDetailsButton: boolean;
    linkHref: string;
    onclick?: () => void;
  }

  let {
    item,
    badge,
    isSeries,
    statusColor,
    resolvedStatusType,
    resolvedStatusLabel,
    showBadges,
    showActions,
    hideDetailsButton,
    linkHref,
    onclick,
  }: Props = $props();

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onclick?.();
    }
  }
</script>

<div class="media-card banner-view" role="button" tabindex="0" onclick={onclick} onkeydown={handleKeydown}>
  <div class="banner-image-wrap">
    {#if resolvedStatusType}
      <div
        class="library-status-bar"
        style="background: {statusColor}"
        title={resolvedStatusLabel || resolvedStatusType || undefined}
      ></div>
    {/if}
    <MediaCardPoster
      url={item.backdropUrl ?? item.posterUrl}
      title={item.title}
      placeholderIcon={isSeries ? "live_tv" : "movie"}
    />
    <div class="banner-overlay">
      <div class="banner-content">
        {#if showBadges}
          <div class="badge-row">
            <MediaCardBadges {badge} statusLabel={resolvedStatusLabel} mediaType={item.mediaType} showMediaType />
          </div>
        {/if}
        <div class="banner-title-row">
          <h3 class="card-title">{item.title}</h3>
          {#if item.year}
            <span class="card-year">{item.year}</span>
          {/if}
        </div>
        <div class="card-stats">
          {#if item.voteAverage}
            <div class="stat-item rating">
              <span class="material-icons" aria-hidden="true">star</span>
              <span>{item.voteAverage.toFixed(1)}</span>
            </div>
          {/if}
        </div>
        {#if item.overview}
          <p class="banner-overview">{item.overview}</p>
        {/if}
        {#if showActions && !hideDetailsButton}
          <MediaCardActions href={linkHref} />
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .media-card {
    text-decoration: none;
    color: inherit;
    display: block;
    position: relative;
    cursor: pointer;
  }
  .banner-view {
    border-radius: var(--cui-space-sm);
    overflow: hidden;
    transition: transform var(--cui-duration-base) var(--cui-ease-emphasized),
      box-shadow var(--cui-duration-base) var(--cui-ease-emphasized);
  }
  .banner-view:hover {
    transform: translateY(-4px);
    box-shadow: var(--cui-shadow-glass-hover);
  }
  .banner-image-wrap {
    position: relative;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: var(--cui-space-sm);
    background: var(--cui-surface-hover);
  }
  .library-status-bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 4px;
    z-index: var(--cui-z-raised);
    box-shadow: 0 1px 6px #00000059;
  }
  .banner-overlay {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: var(--cui-space-lg);
    background: linear-gradient(
      to top,
      var(--cui-glass-heavy) 0%,
      color-mix(in srgb, var(--cui-glass-heavy) 60%, transparent) 40%,
      transparent 100%
    );
    border-radius: var(--cui-space-sm);
  }
  .banner-content {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .badge-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }
  .banner-title-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--cui-space-sm);
  }
  .card-title {
    margin: 0;
    font-size: var(--cui-text-lg);
    font-weight: 800;
    color: var(--cui-text-primary);
    line-height: 1.2;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-shadow: 0 2px 4px #00000080;
  }
  .card-year {
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    opacity: 0.9;
    flex-shrink: 0;
  }
  .card-stats {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
  }
  .stat-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  .stat-item.rating {
    color: var(--cui-warning);
  }
  .stat-item.rating .material-icons {
    font-size: 14px;
  }
  .banner-overview {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  @media (hover: none), (pointer: coarse) {
    .banner-view:hover {
      transform: none;
    }
  }
</style>
