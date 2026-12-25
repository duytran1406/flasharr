<script lang="ts">
  import { formatDiskSize } from '$lib/stores/arr';

  export interface SeriesLibraryStats {
    count: number;
    monitored?: number;
    totalEps: number;
    fileEps: number;
    missing: number;
    totalSize: number;
  }

  export interface MovieLibraryStats {
    count: number;
    monitored?: number;
    withFile: number;
    missing: number;
    totalSize: number;
  }

  interface Props {
    activeTab: 'tv' | 'movies' | 'collections';
    seriesStats: SeriesLibraryStats;
    movieStats: MovieLibraryStats;
    collectionsCount: number;
    collectionMovieCount: number;
    diskTotalBytes?: number | null;
    diskFreeBytes?: number | null;
  }

  let {
    activeTab,
    seriesStats,
    movieStats,
    collectionsCount,
    collectionMovieCount,
    diskTotalBytes = null,
    diskFreeBytes = null,
  }: Props = $props();

  interface StorageSegment {
    key: 'm' | 's' | 'o' | 'f';
    label: string;
    bytes: number;
    pct: number;
    color: string;
    isFree: boolean;
  }

  const hasDisk = $derived((diskTotalBytes ?? 0) > 0);
  const safeMovies = $derived(Math.max(0, movieStats.totalSize || 0));
  const safeSeries = $derived(Math.max(0, seriesStats.totalSize || 0));
  const mediaTotal = $derived(safeMovies + safeSeries);
  const showStorageMeter = $derived(mediaTotal > 0 || hasDisk);

  const capacityBytes = $derived(hasDisk ? (diskTotalBytes ?? 0) : Math.max(1, mediaTotal));
  const effectiveUsedBytes = $derived.by(() => {
    if (!hasDisk) return mediaTotal;
    const diskUsed =
      diskFreeBytes != null ? Math.max(0, (diskTotalBytes ?? 0) - diskFreeBytes) : mediaTotal;
    return Math.min(capacityBytes, Math.max(mediaTotal, diskUsed));
  });

  const usedPercent = $derived(Math.round((effectiveUsedBytes / capacityBytes) * 100));

  const segments = $derived.by<StorageSegment[]>(() => {
    const cap = capacityBytes;
    const mBytes = Math.min(safeMovies, cap);
    const sBytes = Math.min(safeSeries, Math.max(0, cap - mBytes));
    const list: StorageSegment[] = [
      {
        key: 'm',
        label: 'Movies',
        bytes: mBytes,
        pct: Math.round((mBytes / cap) * 100),
        color: 'var(--cui-gold)',
        isFree: false,
      },
      {
        key: 's',
        label: 'TV Series',
        bytes: sBytes,
        pct: Math.round((sBytes / cap) * 100),
        color: 'var(--cui-primary)',
        isFree: false,
      },
    ];
    if (hasDisk) {
      const otherBytes = Math.max(0, effectiveUsedBytes - mBytes - sBytes);
      const freeBytes = Math.max(0, cap - effectiveUsedBytes);
      list.push(
        {
          key: 'o',
          label: 'Other',
          bytes: otherBytes,
          pct: Math.round((otherBytes / cap) * 100),
          color: 'color-mix(in srgb, var(--cui-text-tertiary) 65%, var(--cui-surface-3))',
          isFree: false,
        },
        {
          key: 'f',
          label: 'Free',
          bytes: freeBytes,
          pct: Math.round((freeBytes / cap) * 100),
          color: 'color-mix(in srgb, var(--cui-text-primary) 10%, transparent)',
          isFree: true,
        },
      );
    }
    return list;
  });

  let hoveredIdx = $state(-1);
  const activeSeg = $derived(hoveredIdx >= 0 ? (segments[hoveredIdx] ?? null) : null);

  function shortSize(bytes: number): string {
    return formatDiskSize(Math.max(0, bytes));
  }
</script>

<div class="stats-strip-wrap">
  <div class="stats-unified" role="group" aria-label="Library summary metrics">
    <div class="stats-strip">
      {#if activeTab === 'tv'}
        <div class="stat-item primary">
          <span class="sl">Series</span><span class="sv">{seriesStats.count}</span>
        </div>
        <div class="stat-item">
          <span class="sl">Episodes</span><span class="sv"
            >{seriesStats.fileEps}/{seriesStats.totalEps}</span
          >
        </div>
        <div class="stat-item" class:warn={seriesStats.missing > 0}>
          <span class="sl">Missing</span><span class="sv">{seriesStats.missing}</span>
        </div>
        {#if !showStorageMeter}
          <div class="stat-item">
            <span class="sl">Size</span><span class="sv">{shortSize(seriesStats.totalSize)}</span>
          </div>
        {/if}
        {#if typeof seriesStats.monitored === 'number'}
          <div class="stat-item">
            <span class="sl">Monitored</span><span class="sv">{seriesStats.monitored}</span>
          </div>
        {/if}
      {:else if activeTab === 'movies'}
        <div class="stat-item primary">
          <span class="sl">Movies</span><span class="sv">{movieStats.count}</span>
        </div>
        <div class="stat-item">
          <span class="sl">Downloaded</span><span class="sv">{movieStats.withFile}</span>
        </div>
        <div class="stat-item" class:warn={movieStats.missing > 0}>
          <span class="sl">Missing</span><span class="sv">{movieStats.missing}</span>
        </div>
        {#if !showStorageMeter}
          <div class="stat-item">
            <span class="sl">Size</span><span class="sv">{shortSize(movieStats.totalSize)}</span>
          </div>
        {/if}
        {#if typeof movieStats.monitored === 'number'}
          <div class="stat-item">
            <span class="sl">Monitored</span><span class="sv">{movieStats.monitored}</span>
          </div>
        {/if}
      {:else}
        <div class="stat-item primary">
          <span class="sl">Collections</span><span class="sv">{collectionsCount}</span>
        </div>
        <div class="stat-item">
          <span class="sl">Movies</span><span class="sv">{collectionMovieCount}</span>
        </div>
      {/if}
    </div>

    {#if showStorageMeter}
      <div class="stats-storage" aria-label="Library storage">
        <div
          class="st-bar"
          role="progressbar"
          aria-label="Library storage used"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={usedPercent}
          onpointerleave={() => (hoveredIdx = -1)}
        >
          {#each segments as seg, idx (seg.key)}
            <button
              type="button"
              class="st-seg"
              class:is-free={seg.isFree}
              class:is-active={hoveredIdx === idx}
              class:is-dim={hoveredIdx >= 0 && hoveredIdx !== idx}
              style:flex-grow={Math.max(seg.isFree ? 0.5 : 0.25, (seg.bytes / capacityBytes) * 100)}
              style:--seg-c={seg.color}
              aria-label={`${seg.label}: ${shortSize(seg.bytes)} (${seg.pct}%)`}
              onpointerenter={() => (hoveredIdx = idx)}
              onfocus={() => (hoveredIdx = idx)}
              onblur={() => (hoveredIdx = -1)}
            ></button>
          {/each}
        </div>
        <span class="st-readout" aria-live="polite">
          {#if activeSeg}
            <i
              class="st-dot"
              style:background={activeSeg.isFree ? 'transparent' : activeSeg.color}
              class:is-free={activeSeg.isFree}
            ></i>
            <span class="st-label">{activeSeg.label}</span>
            <strong class="st-val">{shortSize(activeSeg.bytes)}</strong>
            <span class="st-pct">{activeSeg.pct}%</span>
          {:else}
            <strong class="st-val">{shortSize(effectiveUsedBytes)}</strong>
            {#if hasDisk}
              <span class="st-sep">/</span>
              <span class="st-total">{shortSize(capacityBytes)}</span>
            {/if}
          {/if}
        </span>
      </div>
    {/if}
  </div>
</div>

<style>
  .stats-strip-wrap {
    padding: var(--cui-space-sm) var(--cui-screen-margin);
  }

  .stats-unified {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs) var(--cui-space-md);
    padding: var(--cui-space-xs) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-1);
    min-width: 0;
  }

  .stats-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    min-width: 0;
  }

  .stat-item {
    position: relative;
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
    padding-inline: var(--cui-space-sm);
    white-space: nowrap;
  }

  .stat-item:first-child {
    padding-inline-start: 0;
  }

  .stat-item + .stat-item::before {
    content: '';
    position: absolute;
    inset-inline-start: 0;
    top: 50%;
    transform: translateY(-50%);
    width: 1px;
    height: 12px;
    background: var(--cui-glass-border);
  }

  .sl {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    letter-spacing: 0.02em;
  }

  .sv {
    font: 600 var(--cui-text-xs)/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .stat-item.primary .sv {
    color: var(--cui-primary);
  }

  .stat-item.warn .sv {
    color: var(--cui-warning);
  }

  .stats-storage {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
    margin-inline-start: auto;
  }

  .st-bar {
    display: flex;
    align-items: center;
    gap: 2px;
    width: 164px;
    height: 16px;
    flex: none;
  }

  .st-seg {
    appearance: none;
    border: 0;
    padding: 0;
    min-width: 4px;
    height: 6px;
    border-radius: 2px;
    background: var(--seg-c);
    cursor: pointer;
    transition:
      height 0.18s var(--cui-ease-out),
      opacity 0.18s var(--cui-ease-out);
  }

  .st-seg:first-child {
    border-radius: 4px 2px 2px 4px;
  }

  .st-seg:last-child {
    border-radius: 2px 4px 4px 2px;
  }

  .st-seg.is-active {
    height: 10px;
  }

  .st-seg.is-dim {
    opacity: 0.35;
  }

  .st-seg:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .st-readout {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 7rem;
    justify-content: flex-end;
    font: 500 var(--cui-text-xs)/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .st-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
  }

  .st-dot.is-free {
    box-shadow: inset 0 0 0 1px var(--cui-text-tertiary);
  }

  .st-val {
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .st-label,
  .st-pct,
  .st-sep,
  .st-total {
    color: var(--cui-text-tertiary);
  }

  @media (max-width: 768px) {
    .stats-unified {
      padding: 8px 12px;
      gap: 8px;
    }

    .stat-item {
      padding-inline: 8px;
    }

    .stats-storage {
      width: 100%;
      margin-inline-start: 0;
      padding-top: 6px;
      border-top: 1px solid var(--cui-glass-border);
    }

    .st-bar {
      flex: 1;
      width: auto;
    }

    .st-readout {
      min-width: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .st-seg {
      transition: none;
    }
  }
</style>
