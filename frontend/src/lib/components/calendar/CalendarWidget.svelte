<script lang="ts">
  /**
   * CalendarWidget — compact upcoming-releases widget for the home page (M7-3).
   * Shows the next N calendar items from both Sonarr and Radarr.
   */

  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';

  interface Props {
    items: LibraryItemDto[];
    maxItems?: number;
  }

  let { items, maxItems = 5 }: Props = $props();

  const visibleItems = $derived(items.slice(0, maxItems));

  function posterThumb(item: LibraryItemDto): string | null {
    if (!item.poster) return null;
    if (item.poster.startsWith('http') || item.poster.startsWith('/api/'))
      return item.poster;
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
    <div class="widget-item">
      {#if posterThumb(item)}
        <img
          class="widget-poster"
          src={posterThumb(item)!}
          alt={item.title}
          loading="lazy"
        />
      {:else}
        <div class="widget-poster-placeholder">
          <span class="material-icons">
            {isSonarr(item) ? 'tv' : 'movie'}
          </span>
        </div>
      {/if}
      <div class="widget-info">
        <span class="widget-title">{item.title}</span>
        <span class="widget-meta">
          <span class="widget-badge" class:sonarr={isSonarr(item)} class:radarr={!isSonarr(item)}>
            {isSonarr(item) ? 'TV' : 'MOVIE'}
          </span>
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
    gap: var(--cui-space-xs, 0.35rem);
  }

  .widget-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs, 0.4rem) var(--cui-space-sm);
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.02));
    border-radius: var(--cui-radius-md, 8px);
    transition: background var(--cui-duration-fast, 0.15s);
  }

  .widget-item:hover {
    background: var(--cui-bg-hover, rgba(255, 255, 255, 0.04));
  }

  .widget-poster {
    width: 24px;
    height: 34px;
    object-fit: cover;
    border-radius: var(--cui-radius-sm, 3px);
    flex-shrink: 0;
  }

  .widget-poster-placeholder {
    width: 24px;
    height: 34px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.05));
    border-radius: var(--cui-radius-sm, 3px);
    flex-shrink: 0;
    color: var(--cui-text-tertiary, #6b7280);
  }

  .widget-poster-placeholder .material-icons {
    font-size: 0.9rem;
  }

  .widget-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .widget-title {
    font-size: var(--cui-text-sm, 0.75rem);
    font-weight: 700;
    color: var(--cui-text-primary, #fff);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .widget-meta {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs, 0.35rem);
  }

  .widget-badge {
    font-family: var(--font-mono, monospace);
    font-size: 0.45rem;
    font-weight: 800;
    letter-spacing: 0.05em;
    padding: 1px 3px;
    border-radius: var(--cui-radius-sm, 3px);
  }

  .widget-badge.sonarr {
    background: color-mix(in srgb, var(--cui-info, #3b82f6) 20%, transparent);
    color: var(--cui-info, #3b82f6);
  }

  .widget-badge.radarr {
    background: color-mix(
      in srgb,
      var(--cui-warning, #f59e0b) 20%,
      transparent
    );
    color: var(--cui-warning, #f59e0b);
  }

  .widget-date {
    font-size: 0.55rem;
    color: var(--cui-text-tertiary, #6b7280);
  }

  .widget-countdown {
    font-family: var(--font-mono, monospace);
    font-size: var(--cui-text-xs, 0.6rem);
    font-weight: 700;
    color: var(--cui-secondary, #34d399);
    white-space: nowrap;
  }

  .widget-empty {
    padding: var(--cui-space-md);
    text-align: center;
    color: var(--cui-text-tertiary, #6b7280);
    font-size: var(--cui-text-xs, 0.7rem);
  }

  @media (prefers-reduced-motion: reduce) {
    .widget-item {
      transition: none;
    }
  }
</style>
