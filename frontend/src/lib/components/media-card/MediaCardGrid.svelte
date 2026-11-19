<script lang="ts">
  import MediaCardPoster from "./MediaCardPoster.svelte";
  import MediaCardBadges from "./MediaCardBadges.svelte";
  import type { MediaCardBadge, MediaCardItem } from "./media-card.types";

  interface Props {
    item: MediaCardItem;
    badge?: MediaCardBadge;
    isSeries: boolean;
    epCount: number;
    epFileCount: number;
    progress: number;
    statusColor: string;
    resolvedStatusType: string | null;
    resolvedStatusLabel: string | null;
    showTopStatusBar: boolean;
    showTopProgress: boolean;
    showScrimProgress: boolean;
    linkHref: string;
    onclick?: () => void;
  }

  let {
    item,
    badge,
    isSeries,
    epCount,
    epFileCount,
    progress,
    statusColor,
    resolvedStatusType,
    resolvedStatusLabel,
    showTopStatusBar,
    showTopProgress,
    showScrimProgress,
    linkHref,
    onclick,
  }: Props = $props();
</script>

<a
  href={linkHref}
  class="media-card poster-card"
  onclick={(e) => {
    e.preventDefault();
    onclick?.();
  }}
>
  <div class="poster-wrap">
    {#if showTopStatusBar}
      <div
        class="library-status-bar"
        style="background: {statusColor}"
        title={resolvedStatusLabel || resolvedStatusType || undefined}
      ></div>
    {:else if showTopProgress}
      <div
        class="series-top-progress"
        title={resolvedStatusLabel || undefined}
        aria-label="Series fill rate {progress}%"
      >
        <div class="series-top-progress-track">
          <div
            class="series-top-progress-fill"
            style="width: {progress}%; background: {statusColor}"
          ></div>
        </div>
        <span
          class="series-top-progress-count"
          style="color: {statusColor}"
          title="{epFileCount} of {epCount} episodes acquired"
        >
          {epFileCount}/{epCount}
        </span>
      </div>
    {/if}

    <MediaCardPoster url={item.posterUrl} title={item.title} placeholderIcon={isSeries ? "live_tv" : "movie"} />

    {#if badge}
      <div class="badge-container">
        <MediaCardBadges {badge} />
      </div>
    {/if}

    <div class="card-scrim">
      {#if showScrimProgress}
        <div class="scrim-progress">
          <div class="scrim-progress-bar">
            <div class="scrim-progress-fill" style="width: {progress}%; background: {statusColor}"></div>
          </div>
          <span class="scrim-ep-count">{epFileCount}/{epCount}</span>
        </div>
      {/if}
      <div class="scrim-title" title={item.title}>{item.title}</div>
      <div class="scrim-meta">
        {#if item.year}
          <span>{item.year}</span>
        {/if}
        {#if isSeries && item.seasonCount}
          <span>· {item.seasonCount}S</span>
        {:else if !isSeries && item.runtime}
          <span>· {item.runtime}m</span>
        {/if}
      </div>
    </div>
  </div>
</a>

<style>
  .media-card {
    text-decoration: none;
    color: inherit;
    display: block;
    position: relative;
    cursor: pointer;
  }
  .poster-wrap {
    position: relative;
    aspect-ratio: 2 / 3;
    border-radius: var(--cui-space-sm);
    overflow: hidden;
    background: var(--cui-surface-hover);
    box-shadow: var(--cui-shadow-glass);
    transition: transform var(--cui-duration-base) var(--cui-ease-emphasized),
      box-shadow var(--cui-duration-base) var(--cui-ease-emphasized);
    will-change: transform;
  }
  .poster-card:hover .poster-wrap {
    transform: translateY(-5px) scale(1.02);
    box-shadow: var(--cui-shadow-glass-hover);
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
  .badge-container {
    position: absolute;
    top: var(--cui-space-sm);
    left: var(--cui-space-sm);
    z-index: var(--cui-z-raised);
  }
  .card-scrim {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    background: linear-gradient(
      to top,
      var(--cui-glass-heavy) 0%,
      color-mix(in srgb, var(--cui-glass-heavy) 75%, transparent) 45%,
      transparent 100%
    );
    padding: var(--cui-space-sm) var(--cui-space-xs) var(--cui-space-xs);
    display: flex;
    flex-direction: column;
    gap: 3px;
    z-index: var(--cui-z-base);
  }
  .scrim-title {
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1.2;
    text-shadow: 0 1px 4px #000000cc;
  }
  .scrim-meta {
    font-size: 10px;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .scrim-progress {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    margin-bottom: 2px;
  }
  .scrim-progress-bar {
    flex: 1;
    height: 4px;
    background: color-mix(in srgb, var(--cui-surface-1) 72%, transparent);
    border-radius: var(--cui-radius-full);
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--cui-surface-hover);
  }
  .scrim-progress-fill {
    height: 100%;
    border-radius: inherit;
    transition: width var(--cui-duration-slow) var(--cui-ease-standard);
  }
  .scrim-ep-count {
    font-size: 9px;
    font-weight: 700;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    white-space: nowrap;
    flex-shrink: 0;
  }
  .series-top-progress {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    z-index: var(--cui-z-raised);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: var(--cui-space-xxs) 6px 0;
  }
  .series-top-progress-track {
    flex: 1;
    height: 4px;
    background: color-mix(in srgb, var(--cui-surface-1) 72%, transparent);
    border-radius: var(--cui-radius-full);
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--cui-surface-hover);
  }
  .series-top-progress-fill {
    height: 100%;
    border-radius: inherit;
    transition: width var(--cui-duration-slow) var(--cui-ease-standard);
  }
  .series-top-progress-count {
    font-size: 10px;
    font-weight: 800;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    white-space: nowrap;
    line-height: 1;
    text-shadow: 0 1px 3px #000000b3;
    flex-shrink: 0;
  }
  @media (hover: none), (pointer: coarse) {
    .poster-card:hover .poster-wrap {
      transform: none;
    }
  }
</style>
