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
    <li class="stat-pill" class:is-warn={cell.warn}>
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
    gap: 0.45rem 0.65rem;
    margin: 0.25rem var(--cui-space-md) 0;
    padding: 0.45rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    list-style: none;
    overflow: hidden;
  }
  .stat-pill {
    display: inline-flex;
    align-items: baseline;
    gap: 0.4rem;
    padding-inline-end: 0.65rem;
    border-inline-end: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .stat-pill:last-child {
    padding-inline-end: 0;
    border-inline-end: none;
  }
  .stat-label {
    font-size: 0.64rem;
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }
  .stat-value {
    font-size: 0.78rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .stat-pill.is-warn .stat-label,
  .stat-pill.is-warn .stat-value {
    color: var(--cui-score-suboptimal);
  }
  @media (max-width: 768px) {
    .stats-strip {
      margin: 0.25rem 0.75rem 0;
      padding: 0.45rem 0.65rem;
      gap: 0.35rem 0.55rem;
    }
    .stat-pill {
      padding-inline-end: 0.55rem;
    }
  }
</style>
