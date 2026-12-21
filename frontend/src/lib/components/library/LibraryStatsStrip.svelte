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
  }

  let { activeTab, seriesStats, movieStats, collectionsCount, collectionMovieCount }: Props =
    $props();

  interface StatCell {
    label: string;
    value: string;
    warn?: boolean;
  }

  const cells = $derived.by<StatCell[]>(() => {
    if (activeTab === 'tv') {
      const base: StatCell[] = [
        { label: 'Series', value: String(seriesStats.count) },
        { label: 'Episodes', value: `${seriesStats.fileEps} / ${seriesStats.totalEps}` },
        { label: 'Missing', value: String(seriesStats.missing), warn: seriesStats.missing > 0 },
      ];
      if (typeof seriesStats.monitored === 'number') {
        base.push({ label: 'Monitored', value: String(seriesStats.monitored) });
      }
      base.push({ label: 'On Disk', value: formatDiskSize(seriesStats.totalSize) });
      return base;
    }
    if (activeTab === 'movies') {
      const base: StatCell[] = [
        { label: 'Movies', value: String(movieStats.count) },
        { label: 'On Disk', value: String(movieStats.withFile) },
        { label: 'Missing', value: String(movieStats.missing), warn: movieStats.missing > 0 },
      ];
      if (typeof movieStats.monitored === 'number') {
        base.push({ label: 'Monitored', value: String(movieStats.monitored) });
      }
      base.push({ label: 'Size', value: formatDiskSize(movieStats.totalSize) });
      return base;
    }
    return [
      { label: 'Collections', value: String(collectionsCount) },
      { label: 'Movies', value: String(collectionMovieCount) },
    ];
  });
</script>

<ul class="stats-strip" aria-label="Library summary metrics">
  {#each cells as cell (cell.label)}
    <li class="stat-chip" class:is-warn={cell.warn}>
      <span class="stat-label">{cell.label}</span>
      <span class="stat-value">{cell.value}</span>
    </li>
  {/each}
</ul>

<style>
  .stats-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    margin: 0;
    padding: var(--cui-space-sm) var(--cui-space-md) var(--cui-space-xxs);
    list-style: none;
    font-size: var(--cui-text-xs);
  }
  .stat-chip {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    padding: 0.45rem 0.8rem;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control-lg);
    gap: var(--cui-space-xs);
    color: var(--cui-text-secondary);
  }
  .stat-label {
    font-size: 0.64rem;
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.1em;
  }
  .stat-value {
    color: var(--cui-text-primary);
    font: 600 var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .stat-chip.is-warn {
    border-color: color-mix(in srgb, var(--cui-warning) 30%, transparent);
  }
  .stat-chip.is-warn .stat-value {
    color: var(--cui-warning);
  }
  @media (max-width: 768px) {
    .stats-strip {
      padding-inline: var(--cui-space-sm);
      gap: var(--cui-space-xxs);
    }
    .stat-chip {
      gap: var(--cui-space-xxs);
      padding: var(--cui-space-xxs) var(--cui-space-xs);
    }
  }
</style>
