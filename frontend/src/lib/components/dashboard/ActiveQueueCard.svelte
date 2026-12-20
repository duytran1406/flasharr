<script lang="ts">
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

<section
  class="drawer-card premium-card queue-card no-hover-lift"
  aria-label="Active download queue"
>
  <div class="card-header-premium">
    <span class="header-dot queue-dot" class:active={activeDownloads.length > 0} aria-hidden="true"
    ></span>
    <span class="label-text">ACTIVE QUEUE</span>
    {#if activeDownloads.length > 0}
      <span class="header-count-pill">{activeDownloads.length}</span>
    {/if}
    <a href={resolve('/downloads')} class="view-link-premium">Queue →</a>
  </div>

  <div class="card-body-premium queue-list">
    {#if activeDownloads.length > 0}
      {#each activeDownloads as dl (dl.id)}
        {@const mediaInfo = parseQueueMediaInfo(dl)}
        {@const posterUrl = resolvePoster(dl)}
        {@const source = taskSource(dl)}
        {@const active = isActiveState(dl.state)}
        <a
          href={`${resolve('/downloads')}?task=${encodeURIComponent(dl.id)}`}
          class="queue-row"
          class:is-active={active}
        >
          <div class="queue-poster">
            {#if posterUrl && !failedPosters[dl.id]}
              <img
                src={posterUrl}
                alt={mediaInfo.cleanTitle}
                loading="lazy"
                onerror={() => {
                  failedPosters = { ...failedPosters, [dl.id]: true };
                }}
              />
            {:else}
              <span class="queue-monogram">{mediaInfo.monogram}</span>
            {/if}
          </div>

          <div class="queue-main">
            <div class="queue-top-line">
              <span class="queue-title" title={dl.filename}>
                {mediaInfo.cleanTitle}{#if mediaInfo.episodeTag}
                  <span class="queue-ep">{' · '}{mediaInfo.episodeTag}</span>
                {:else if mediaInfo.year}
                  <span class="queue-year">{' '}({mediaInfo.year})</span>
                {/if}
              </span>
              <span class="queue-pct">{(dl.progress || 0).toFixed(0)}%</span>
            </div>

            <div class="queue-sub-line">
              <span class="src-tag src-{source}">{source}</span>
              <span class="queue-telemetry">
                {#if active && dl.speed && dl.speed > 0}
                  {formatSpeed(dl.speed)}{#if dl.eta && dl.eta > 0}
                    · {formatETA(dl.eta)}{/if}
                {:else}
                  {dl.state.charAt(0) + dl.state.slice(1).toLowerCase()}
                {/if}
              </span>
            </div>

            <div class="queue-track">
              <div
                class="queue-fill"
                class:is-waiting={!active}
                style="width: {Math.max(2, dl.progress || 0)}%"
              ></div>
            </div>
          </div>
        </a>
      {/each}
    {:else}
      <div class="queue-idle">
        <div class="queue-idle-copy">
          <strong>No active transfers</strong>
          <span>Queued Fshare, Debrid, and torrent jobs stream live here.</span>
        </div>
        <button type="button" class="queue-add-btn" onclick={() => ui.openAddDownload()}>
          + Add
        </button>
      </div>
    {/if}
  </div>
</section>

<style>
  .drawer-card {
    --card-accent: var(--cui-primary);
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    min-height: 0;
    overflow: hidden;
  }

  .header-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .queue-dot.active {
    background: var(--cui-primary);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 75%, transparent);
  }

  .queue-list {
    --queue-scrollbar-thumb: var(--cui-surface-active);
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: var(--queue-scrollbar-thumb) transparent;
    gap: 0.42rem;
    padding-right: 2px;
  }

  .queue-row {
    display: flex;
    align-items: center;
    gap: 0.62rem;
    padding: 0.42rem 0.55rem;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-surface-0) 48%, transparent);
    border: 1px solid var(--cui-glass-border);
    text-decoration: none;
    color: inherit;
    min-width: 0;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .queue-row:hover {
      background: var(--cui-surface-hover);
      border-color: color-mix(in srgb, var(--cui-primary) 36%, transparent);
    }
  }

  .queue-row.is-active {
    border-color: color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
  }

  .queue-poster {
    width: 30px;
    height: 45px;
    border-radius: 5px;
    overflow: hidden;
    flex-shrink: 0;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .queue-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .queue-monogram {
    font-family: var(--cui-font-mono);
    font-size: 0.58rem;
    font-weight: 800;
    letter-spacing: 0.04em;
    color: var(--cui-text-tertiary);
  }

  .queue-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.22rem;
  }

  .queue-top-line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.5rem;
    min-width: 0;
  }

  .queue-title {
    font-size: 0.76rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .queue-ep {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    color: var(--cui-primary);
  }

  .queue-year {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 600;
    color: var(--cui-text-tertiary);
  }

  .queue-pct {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.68rem;
    font-weight: 800;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .queue-sub-line {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .src-tag {
    padding: 1px 5px;
    border-radius: 4px;
    font-family: var(--cui-font-mono);
    font-size: 0.54rem;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    flex-shrink: 0;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
  }

  .src-tag.src-debrid {
    background: color-mix(in srgb, var(--cui-secondary) 13%, transparent);
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, transparent);
    color: var(--cui-secondary);
  }

  .src-tag.src-fshare {
    background: color-mix(in srgb, var(--cui-gold) 13%, transparent);
    border-color: color-mix(in srgb, var(--cui-gold) 36%, transparent);
    color: var(--cui-gold);
  }

  .src-tag.src-torrent {
    background: color-mix(in srgb, var(--cui-primary) 13%, transparent);
    border-color: color-mix(in srgb, var(--cui-primary) 36%, transparent);
    color: var(--cui-primary);
  }

  .queue-telemetry {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.63rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .queue-track {
    height: 3px;
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-text-primary) 10%, transparent);
    overflow: hidden;
  }

  .queue-fill {
    height: 100%;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--cui-primary), var(--cui-secondary));
    transition: width var(--cui-duration-base) var(--cui-ease-standard);
  }

  .queue-fill.is-waiting {
    background: var(--cui-text-tertiary);
    opacity: 0.55;
  }

  .queue-idle {
    margin: auto 0;
    padding: 0.68rem 0.78rem;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-surface-0) 45%, transparent);
    border: 1px solid var(--cui-glass-border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
  }

  .queue-idle-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .queue-idle-copy strong {
    font-size: 0.74rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .queue-idle-copy span {
    font-size: 0.64rem;
    color: var(--cui-text-secondary);
    line-height: 1.35;
  }

  .queue-add-btn {
    flex-shrink: 0;
    padding: 0.34rem 0.66rem;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, transparent);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .queue-add-btn:hover {
      background: color-mix(in srgb, var(--cui-primary) 22%, transparent);
      border-color: var(--cui-primary);
    }
  }

  @supports not (scrollbar-color: auto) {
    .queue-list {
      scrollbar-width: auto;
    }

    .queue-list::-webkit-scrollbar {
      width: 3px;
    }

    .queue-list::-webkit-scrollbar-track {
      background: transparent;
    }

    .queue-list::-webkit-scrollbar-thumb {
      background: var(--queue-scrollbar-thumb);
      border-radius: 2px;
    }
  }
</style>
