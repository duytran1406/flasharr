<script lang="ts">
  import { Film, Tv } from 'lucide-svelte';
  /**
   * CalendarWidget - compact upcoming-releases widget for the home page (M7-3).
   * Shows the next N calendar items from both Sonarr and Radarr.
   */
  import { Badge } from '@media-set/core-ui';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';

  interface Props {
    items: LibraryItemDto[];
    maxItems?: number;
  }

  let { items, maxItems = 5 }: Props = $props();

  const visibleItems = $derived(items.slice(0, maxItems));

  function posterThumb(item: LibraryItemDto): string | null {
    if (!item.poster) return null;
    if (item.poster.startsWith('http') || item.poster.startsWith('/api/')) return item.poster;
    return `/api/images/w92/${item.poster.replace(/^\//, '')}`;
  }

  function isSonarr(item: LibraryItemDto): boolean {
    return item.library === 'sonarr';
  }

  function formatDate(airDate: bigint | null): string {
    if (airDate == null) return '';
    const d = new Date(Number(airDate));
    return d.toLocaleDateString('en-US', {
      month: 'short',
      day: 'numeric',
    });
  }

  function daysUntil(airDate: bigint | null): string {
    if (airDate == null) return '';
    const now = Date.now();
    const diff = Number(airDate) - now;
    const days = Math.ceil(diff / 86_400_000);
    if (days < 0) return 'past';
    if (days === 0) return 'today';
    if (days === 1) return 'tomorrow';
    return `in ${days}d`;
  }
</script>

<div class="cal-widget">
  {#each visibleItems as item (item.library_id)}
    {@const thumb = posterThumb(item)}
    <div class="widget-item">
      {#if thumb}
        <img class="widget-poster" src={thumb} alt={item.title} loading="lazy" />
      {:else}
        <div class="widget-poster-placeholder">
          {#if isSonarr(item)}<Tv size={16} aria-hidden="true" />{:else}<Film
              size={16}
              aria-hidden="true"
            />{/if}
        </div>
      {/if}
      <div class="widget-info">
        <span class="widget-title">{item.title}</span>
        <span class="widget-meta">
          <Badge variant={isSonarr(item) ? 'primary' : 'warning'} size="xs">
            {isSonarr(item) ? 'TV' : 'MOVIE'}
          </Badge>
          <span class="widget-date">{formatDate(item.air_date)}</span>
        </span>
      </div>
      <span class="widget-countdown">{daysUntil(item.air_date)}</span>
    </div>
  {:else}
    <div class="widget-empty">
      <span>No upcoming releases</span>
    </div>
  {/each}
</div>

<style>
  .cal-widget {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .widget-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .widget-item:hover {
    background: var(--cui-surface-hover);
    border-color: var(--cui-glass-border-active);
  }

  .widget-poster {
    width: 26px;
    height: 38px;
    object-fit: cover;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .widget-poster-placeholder {
    width: 26px;
    height: 38px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-surface-3);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    flex-shrink: 0;
    color: var(--cui-text-tertiary);
  }

  .widget-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .widget-title {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .widget-meta {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .widget-date {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .widget-countdown {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--cui-secondary);
    white-space: nowrap;
  }

  .widget-empty {
    padding: var(--cui-space-md);
    text-align: center;
    font-family: var(--cui-font-mono);
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }

  @media (prefers-reduced-motion: reduce) {
    .widget-item {
      transition: none;
    }
  }
</style>
