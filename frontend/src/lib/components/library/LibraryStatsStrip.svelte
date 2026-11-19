<script lang="ts">
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import { formatDiskSize } from '$lib/stores/arr';

  interface Props {
    activeTab: 'tv' | 'movies' | 'collections';
    series: LibraryItemDto[];
    movies: LibraryItemDto[];
    collectionsCount: number;
    collectionMovieCount: number;
  }

  let {
    activeTab,
    series,
    movies,
    collectionsCount,
    collectionMovieCount,
  }: Props = $props();

  const seriesStats = $derived.by(() => {
    const totalEps = series.reduce(
      (sum, s) => sum + (s.total_episode_count ?? 0),
      0,
    );
    const fileEps = series.reduce(
      (sum, s) => sum + (s.episode_file_count ?? 0),
      0,
    );
    const totalSize = series.reduce(
      (sum, s) => sum + (s.size_on_disk ?? 0),
      0,
    );
    return {
      count: series.length,
      totalEps,
      fileEps,
      missing: totalEps - fileEps,
      totalSize,
    };
  });

  const movieStats = $derived.by(() => {
    const withFile = movies.filter((m) => m.has_file).length;
    const totalSize = movies.reduce(
      (sum, m) => sum + (m.size_on_disk ?? 0),
      0,
    );
    return {
      count: movies.length,
      withFile,
      missing: movies.length - withFile,
      totalSize,
    };
  });
</script>

<div class="stats-strip">
  {#if activeTab === 'tv'}
    <div class="stat-chip">
      <span class="sl">SERIES</span><span class="sv">{seriesStats.count}</span>
    </div>
    <div class="stat-chip">
      <span class="sl">EPISODES</span>
      <span class="sv">{seriesStats.fileEps}/{seriesStats.totalEps}</span>
    </div>
    <div class="stat-chip warn">
      <span class="sl">MISSING</span>
      <span class="sv">{seriesStats.missing}</span>
    </div>
    <div class="stat-chip">
      <span class="sl">SIZE</span>
      <span class="sv">{formatDiskSize(seriesStats.totalSize)}</span>
    </div>
  {:else if activeTab === 'movies'}
    <div class="stat-chip">
      <span class="sl">MOVIES</span><span class="sv">{movieStats.count}</span>
    </div>
    <div class="stat-chip">
      <span class="sl">DOWNLOADED</span>
      <span class="sv">{movieStats.withFile}</span>
    </div>
    <div class="stat-chip warn">
      <span class="sl">MISSING</span>
      <span class="sv">{movieStats.missing}</span>
    </div>
    <div class="stat-chip">
      <span class="sl">SIZE</span>
      <span class="sv">{formatDiskSize(movieStats.totalSize)}</span>
    </div>
  {:else}
    <div class="stat-chip">
      <span class="sl">COLLECTIONS</span>
      <span class="sv">{collectionsCount}</span>
    </div>
    <div class="stat-chip">
      <span class="sl">MOVIES</span>
      <span class="sv">{collectionMovieCount}</span>
    </div>
  {/if}
</div>

<style>
  .stats-strip {
    display: flex;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
    flex-wrap: wrap;
  }

  .stat-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.03));
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.05));
    border-radius: var(--cui-radius-md, 10px);
  }

  .stat-chip.warn {
    border-color: color-mix(in srgb, var(--cui-warning, #f59e0b) 40%, transparent);
  }

  .sl {
    font-size: var(--cui-text-xs, 0.64rem);
    font-weight: 800;
    letter-spacing: 0.1em;
    color: var(--cui-text-tertiary, #6b7280);
  }

  .sv {
    font-size: var(--cui-text-sm, 0.8rem);
    font-weight: 800;
    color: var(--cui-text-primary, #fff);
    font-family: var(--font-mono, monospace);
  }

  @media (max-width: 768px) {
    .stats-strip {
      display: none;
    }
  }
</style>
