<script lang="ts">
  import { ArrowRight, CircleCheck, Download, Plus } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { isActiveState, taskSource } from '$lib/components/downloads/downloadsHelpers';
  import { formatETA, formatSpeed, type DownloadTask } from '$lib/stores/downloads.svelte';
  import { ui } from '$lib/stores/ui.svelte';
  import { parseQueueMediaInfo } from './dashboardHelpers';

  interface Props {
    activeDownloads: DownloadTask[];
    resolvePoster: (dl: DownloadTask) => string | null;
  }

  let { activeDownloads, resolvePoster }: Props = $props();

  let failedPosters = $state<Record<string, boolean>>({});
</script>

<section class="queue-panel bento-card" aria-label="Active download queue">
  <div class="bento-head">
    <Download size={18} aria-hidden="true" />
    <h2 class="panel-title">Active queue</h2>
    {#if activeDownloads.length > 0}
      <span class="panel-count">{activeDownloads.length}</span>
    {:else}
      <button
        type="button"
        class="cui-icon-button"
        aria-label="Add download"
        onclick={() => ui.openAddDownload()}
      >
        <Plus size={16} aria-hidden="true" />
      </button>
    {/if}
    <a href={resolve('/downloads')} class="cui-icon-button" aria-label="Open downloads">
      <ArrowRight size={18} aria-hidden="true" />
    </a>
  </div>

  {#if activeDownloads.length > 0}
    <ul class="queue-list">
      {#each activeDownloads as dl (dl.id)}
        {@const mediaInfo = parseQueueMediaInfo(dl)}
        {@const posterUrl = resolvePoster(dl)}
        {@const source = taskSource(dl)}
        {@const active = isActiveState(dl.state)}
        <li>
          <a
            href={resolve(`/downloads?task=${encodeURIComponent(dl.id)}` as '/downloads')}
            class="queue-item"
          >
            <span class="queue-poster">
              {#if posterUrl && !failedPosters[dl.id]}
                <img
                  src={posterUrl}
                  alt=""
                  loading="lazy"
                  onerror={() => {
                    failedPosters = { ...failedPosters, [dl.id]: true };
                  }}
                />
              {:else}
                <span class="queue-monogram">{mediaInfo.monogram}</span>
              {/if}
            </span>

            <span class="queue-info">
              <span class="queue-name" title={dl.filename}>
                {mediaInfo.cleanTitle}{#if mediaInfo.episodeTag}
                  · {mediaInfo.episodeTag}{:else if mediaInfo.year}
                  ({mediaInfo.year}){/if}
              </span>
              <span class="queue-progress-bar" aria-hidden="true">
                <span
                  class="progress-fill"
                  style:transform={`scaleX(${Math.max(0, Math.min(100, dl.progress || 0)) / 100})`}
                ></span>
              </span>
              <span class="queue-telemetry">
                {source} · {#if active && dl.speed && dl.speed > 0}
                  {formatSpeed(dl.speed)}{#if dl.eta && dl.eta > 0}
                    · {formatETA(dl.eta)}{/if}
                {:else}
                  {dl.state.charAt(0) + dl.state.slice(1).toLowerCase()}
                {/if}
              </span>
            </span>
            <span class="queue-percent">{(dl.progress || 0).toFixed(0)}%</span>
          </a>
        </li>
      {/each}
    </ul>
  {:else}
    <div class="queue-empty">
      <CircleCheck size={28} aria-hidden="true" />
      <span>No active downloads</span>
    </div>
  {/if}
</section>

<style>
  .queue-panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
  }

  .panel-title {
    flex: 1;
  }

  .panel-count {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .queue-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    margin: 0;
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    list-style: none;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
  }

  .queue-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs);
    border-radius: var(--cui-radius-control);
    color: var(--cui-text-primary);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .queue-poster {
    display: grid;
    place-items: center;
    flex: none;
    width: 36px;
    aspect-ratio: 2 / 3;
    overflow: hidden;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }

  .queue-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .queue-monogram {
    font: 700 var(--cui-text-xs)/1 var(--cui-font-heading);
    color: var(--cui-text-tertiary);
  }

  .queue-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .queue-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }

  .queue-progress-bar {
    height: 3px;
    border-radius: 1px;
    background: var(--cui-surface-3);
    overflow: hidden;
  }

  .progress-fill {
    display: block;
    height: 100%;
    background: var(--cui-primary);
    transform-origin: left;
    transition: transform var(--cui-duration-base) var(--cui-ease-out);
  }

  .queue-telemetry {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }

  .queue-percent {
    flex: none;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .queue-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--cui-space-xs);
    flex: 1;
    justify-content: center;
    padding: var(--cui-space-sm) 0;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-sm);
  }

  @media (hover: hover) {
    .queue-item:hover {
      background: var(--cui-surface-hover);
    }
  }

  .queue-item:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .progress-fill,
    .queue-item {
      transition: none;
    }
  }
</style>
