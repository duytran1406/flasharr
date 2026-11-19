<script lang="ts">
  import { formatDiskSize } from "$lib/stores/arr";
  import MediaCardPoster from "./MediaCardPoster.svelte";
  import type { MediaCardItem } from "./media-card.types";

  interface Props {
    item: MediaCardItem;
    isSeries: boolean;
    epCount: number;
    epFileCount: number;
    progress: number;
    missing: number;
    statusColor: string;
    resolvedStatusType: string | null;
    resolvedStatusLabel: string | null;
    showTopStatusBar: boolean;
    showTopProgress: boolean;
    linkHref: string;
    onclick?: () => void;
  }

  let {
    item,
    isSeries,
    epCount,
    epFileCount,
    progress,
    missing,
    statusColor,
    resolvedStatusType,
    resolvedStatusLabel,
    showTopStatusBar,
    showTopProgress,
    linkHref,
    onclick,
  }: Props = $props();
</script>

<a
  href={linkHref}
  class="media-card list-view"
  onclick={(e) => {
    e.preventDefault();
    onclick?.();
  }}
>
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
  <div class="list-poster-wrap">
    <MediaCardPoster url={item.posterUrl} title={item.title} placeholderIcon={isSeries ? "live_tv" : "movie"} />
  </div>
  <div class="card-info">
    <div class="card-title-row">
      <div class="card-title" title={item.title}>{item.title}</div>
    </div>
    <div class="card-meta-row">
      {#if item.year}
        <span class="meta-item">{item.year}</span>
      {/if}
      {#if isSeries}
        {#if item.seasonCount}
          <span class="meta-item">·</span>
          <span class="meta-item">{item.seasonCount}S</span>
        {/if}
        {#if epCount > 0}
          <span class="meta-item">·</span>
          <span class="meta-item">{epFileCount}/{epCount}</span>
        {/if}
      {:else if item.runtime}
        <span class="meta-item">·</span>
        <span class="meta-item">{item.runtime}m</span>
      {/if}
      {#if item.sizeOnDisk !== undefined && item.sizeOnDisk > 0}
        <span class="meta-item">·</span>
        <span class="meta-item size-meta">
          {formatDiskSize(item.sizeOnDisk)}
        </span>
      {/if}
    </div>
    <div class="card-indicators">
      {#if isSeries && progress > 0}
        <div class="progress-bar-mini">
          <div class="progress-fill" style="width: {progress}%; background: {statusColor}"></div>
        </div>
      {/if}
      {#if isSeries && missing > 0}
        <span class="indicator-badge missing">{missing} missing</span>
      {/if}
      {#if item.monitored}
        <span class="indicator-badge monitored">Monitored</span>
      {/if}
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
  .media-card.list-view {
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr);
    gap: var(--cui-space-xs);
    align-items: center;
    padding: var(--cui-space-xs);
    width: 100%;
    max-width: 100%;
    min-width: 0;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-space-xs);
    overflow: hidden;
    transition: transform var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .media-card.list-view:hover {
    transform: translate(4px);
    background: var(--cui-surface-focus);
    border-color: var(--cui-glass-border-active);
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
  .list-poster-wrap {
    width: 56px;
    height: 84px;
    border-radius: 6px;
    overflow: hidden;
    flex-shrink: 0;
    background: var(--cui-surface-hover);
  }
  .card-info {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
    overflow: hidden;
  }
  .card-title-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }
  .card-title {
    font-size: var(--cui-text-xs);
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
    gap: var(--cui-space-xxs);
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .meta-item {
    font-size: 10px;
    color: var(--cui-text-tertiary);
    opacity: 0.78;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .size-meta {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
    opacity: 0.85;
  }
  .card-indicators {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    min-width: 0;
    flex-wrap: wrap;
  }
  .indicator-badge {
    font-size: 9px;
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
    background: var(--cui-surface-active);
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
      gap: var(--cui-space-xs);
      padding: var(--cui-space-xxs);
    }
    .list-poster-wrap {
      width: 48px;
      height: 72px;
    }
    .card-title {
      font-size: 11px;
    }
    .indicator-badge,
    .meta-item {
      font-size: 9px;
    }
    .progress-bar-mini {
      width: 56px;
    }
  }
</style>
