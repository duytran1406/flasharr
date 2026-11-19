<script lang="ts">
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import { Badge } from '@media-set/core-ui';

  interface Props {
    viewMode: 'week' | 'month';
    /** Items keyed by local `YYYY-MM-DD`, one key per day in the visible range. */
    groupedByDate: Record<string, LibraryItemDto[]>;
    formatDayOfWeek: (dateStr: string) => string;
    formatDayNum: (dateStr: string) => string;
    isToday: (dateStr: string) => boolean;
    isPast: (dateStr: string) => boolean;
  }

  let {
    viewMode,
    groupedByDate,
    formatDayOfWeek,
    formatDayNum,
    isToday,
    isPast,
  }: Props = $props();

  function posterThumb(item: LibraryItemDto): string | null {
    if (!item.poster) return null;
    if (item.poster.startsWith('http') || item.poster.startsWith('/api/'))
      return item.poster;
    return `/api/images/w92/${item.poster.replace(/^\//, '')}`;
  }

  function isSonarr(item: LibraryItemDto): boolean {
    return item.library === 'sonarr';
  }

  function formatTime(airDate: bigint | null): string {
    if (airDate == null) return '';
    const d = new Date(Number(airDate));
    return d.toLocaleTimeString('en-US', {
      hour: 'numeric',
      minute: '2-digit',
    });
  }
</script>

<div class="cal-grid" class:month-view={viewMode === 'month'}>
  {#each Object.entries(groupedByDate) as [dateStr, dayItems] (dateStr)}
    <div
      class="cal-day"
      class:today={isToday(dateStr)}
      class:past={isPast(dateStr)}
      class:has-items={dayItems.length > 0}
    >
      <!-- Day Header -->
      <div class="day-header">
        <div class="day-num" class:today={isToday(dateStr)}>
          {formatDayNum(dateStr)}
        </div>
        <div class="day-label">
          <span class="day-name">{formatDayOfWeek(dateStr)}</span>
          {#if isToday(dateStr)}
            <Badge variant="success" size="xs" noDot>TODAY</Badge>
          {/if}
        </div>
        {#if dayItems.length > 0}
          <span class="day-count">{dayItems.length}</span>
        {/if}
      </div>

      <!-- Items (episodes + movie releases) -->
      <div class="day-items">
        {#each dayItems as item (item.library_id)}
          <div class="cal-item" class:acquired={item.has_file}>
            <div class="item-accent" class:acquired={item.has_file}></div>
            {#if posterThumb(item)}
              <img
                class="item-poster"
                src={posterThumb(item)!}
                alt={item.title}
                loading="lazy"
              />
            {:else}
              <div class="item-poster-placeholder">
                <span class="material-icons">
                  {isSonarr(item) ? 'tv' : 'movie'}
                </span>
              </div>
            {/if}
            <div class="item-content">
              <div class="item-title">{item.title}</div>
              <div class="item-meta">
                {#if isSonarr(item)}
                  <span class="item-badge sonarr">TV</span>
                  {#if item.status}
                    <span class="item-status">{item.status}</span>
                  {/if}
                {:else}
                  <span class="item-badge radarr">MOVIE</span>
                  {#if item.runtime_minutes}
                    <span class="item-runtime">{item.runtime_minutes}m</span>
                  {/if}
                {/if}
                {#if item.air_date}
                  <span class="item-time">{formatTime(item.air_date)}</span>
                {/if}
              </div>
            </div>
            <div class="item-icon">
              {#if item.has_file}
                <span class="material-icons acquired">check_circle</span>
              {:else if isPast(dateStr)}
                <span class="material-icons overdue">warning</span>
              {:else}
                <span class="material-icons pending">schedule</span>
              {/if}
            </div>
          </div>
        {:else}
          <div class="no-items">
            <span>No releases</span>
          </div>
        {/each}
      </div>
    </div>
  {/each}
</div>

<style>
  .cal-grid {
    flex: 1;
    min-width: 0;
    min-height: 0;
    max-height: 100%;
    box-sizing: border-box;
    overflow: auto;
    padding: var(--cui-space-lg);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .cal-grid.month-view {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: var(--cui-space-sm);
    align-content: flex-start;
  }

  /* Day Card */
  .cal-day {
    min-width: 0;
    flex-shrink: 0;
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.015));
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.03));
    border-radius: var(--cui-radius-sm, 4px);
    overflow: hidden;
    transition: all var(--cui-duration-fast, 0.2s);
    position: relative;
  }

  .cal-day.today {
    border-color: color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 20%,
      transparent
    );
    border-left: 1px solid
      color-mix(in srgb, var(--cui-secondary, #34d399) 50%, transparent);
    background: linear-gradient(
      110deg,
      color-mix(in srgb, var(--cui-secondary, #34d399) 3%, transparent) 0%,
      var(--cui-bg-elevated, rgba(255, 255, 255, 0.015)) 35%
    );
  }

  .cal-day.today::after {
    content: '';
    position: absolute;
    top: 5%;
    bottom: 5%;
    left: -20px;
    width: 80px;
    background: radial-gradient(
      ellipse at 0% 50%,
      color-mix(in srgb, var(--cui-secondary, #34d399) 50%, transparent) 0%,
      transparent 65%
    );
    opacity: 0.18;
    pointer-events: none;
    z-index: 0;
  }

  .cal-day.past:not(.today) {
    opacity: 0.5;
  }

  .cal-day.has-items {
    border-color: var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
  }

  /* Day Header */
  .day-header {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
    min-height: 38px;
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-bottom: 1px solid
      var(--cui-border-subtle, rgba(255, 255, 255, 0.03));
  }

  .day-num {
    font-family: var(--font-mono, monospace);
    font-size: 1.1rem;
    font-weight: 900;
    color: var(--cui-text-tertiary, #6b7280);
    min-width: 28px;
  }

  .day-num.today {
    color: var(--cui-secondary, #34d399);
  }

  .day-label {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    flex: 1;
  }

  .day-name {
    font-size: var(--cui-text-xs, 0.6rem);
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary, #6b7280);
    opacity: 0.6;
  }

  .day-count {
    font-family: var(--font-mono, monospace);
    font-size: 0.55rem;
    font-weight: 800;
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.05));
    color: var(--cui-text-tertiary, #6b7280);
    padding: 1px 5px;
    border-radius: var(--cui-radius-sm, 3px);
  }

  /* Items */
  .day-items {
    min-width: 0;
    padding: var(--cui-space-xs, 0.4rem);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs, 0.25rem);
  }

  .cal-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
    min-height: 42px;
    box-sizing: border-box;
    padding: var(--cui-space-xs, 0.4rem) var(--cui-space-sm);
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.02));
    border-radius: var(--cui-radius-sm, 3px);
    transition: all var(--cui-duration-fast, 0.2s);
  }

  .cal-item:hover {
    background: var(--cui-bg-hover, rgba(255, 255, 255, 0.05));
  }

  .cal-item.acquired {
    border-left: 2px solid
      color-mix(in srgb, var(--cui-secondary, #34d399) 40%, transparent);
  }

  .item-accent {
    width: 2px;
    height: 20px;
    background: var(--cui-border-subtle, rgba(255, 255, 255, 0.1));
    border-radius: 2px;
    flex-shrink: 0;
  }

  .item-accent.acquired {
    background: color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 50%,
      transparent
    );
  }

  .item-poster {
    width: 28px;
    height: 40px;
    object-fit: cover;
    border-radius: var(--cui-radius-sm, 3px);
    flex-shrink: 0;
  }

  .item-poster-placeholder {
    width: 28px;
    height: 40px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.05));
    border-radius: var(--cui-radius-sm, 3px);
    flex-shrink: 0;
    color: var(--cui-text-tertiary, #6b7280);
  }

  .item-poster-placeholder .material-icons {
    font-size: 1rem;
  }

  .item-content {
    flex: 1;
    min-width: 0;
  }

  .item-title {
    font-size: var(--cui-text-sm, 0.7rem);
    font-weight: 700;
    color: var(--cui-text-primary, #fff);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .item-meta {
    display: flex;
    gap: var(--cui-space-xs, 0.4rem);
    align-items: center;
    margin-top: 2px;
  }

  .item-badge {
    font-family: var(--font-mono, monospace);
    font-size: 0.5rem;
    font-weight: 800;
    letter-spacing: 0.05em;
    padding: 1px 4px;
    border-radius: var(--cui-radius-sm, 3px);
  }

  .item-badge.sonarr {
    background: color-mix(in srgb, var(--cui-info, #3b82f6) 20%, transparent);
    color: var(--cui-info, #3b82f6);
  }

  .item-badge.radarr {
    background: color-mix(
      in srgb,
      var(--cui-warning, #f59e0b) 20%,
      transparent
    );
    color: var(--cui-warning, #f59e0b);
  }

  .item-status,
  .item-runtime,
  .item-time {
    font-size: 0.55rem;
    color: var(--cui-text-tertiary, #6b7280);
  }

  .item-time {
    font-family: var(--font-mono, monospace);
  }

  .item-icon .material-icons {
    font-size: 16px;
  }

  .item-icon .acquired {
    color: var(--cui-secondary, #34d399);
  }

  .item-icon .overdue {
    color: var(--cui-danger, #ef4444);
  }

  .item-icon .pending {
    color: var(--cui-text-tertiary, #6b7280);
    opacity: 0.4;
  }

  .no-items {
    padding: var(--cui-space-sm);
    text-align: center;
  }

  .no-items span {
    font-size: 0.55rem;
    color: var(--cui-text-tertiary, #6b7280);
    opacity: 0.3;
  }

  /* Scrollbar */
  .cal-grid::-webkit-scrollbar {
    width: 4px;
  }

  .cal-grid::-webkit-scrollbar-track {
    background: transparent;
  }

  .cal-grid::-webkit-scrollbar-thumb {
    background: var(--cui-border-subtle, rgba(255, 255, 255, 0.08));
    border-radius: 2px;
  }

  /* Month view adaptations */
  .cal-grid.month-view .day-header {
    padding: var(--cui-space-xs, 0.3rem) var(--cui-space-sm);
  }

  .cal-grid.month-view .day-num {
    font-size: 0.85rem;
    min-width: 20px;
  }

  .cal-grid.month-view .item-title {
    font-size: 0.6rem;
  }

  .cal-grid.month-view .item-meta {
    display: none;
  }

  .cal-grid.month-view .item-poster,
  .cal-grid.month-view .item-poster-placeholder {
    display: none;
  }

  /* Responsive */
  @media (max-width: 768px) {
    .cal-grid.month-view {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .cal-day,
    .cal-item {
      transition: none;
    }
  }
</style>
