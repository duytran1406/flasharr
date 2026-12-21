<script lang="ts">
  import { CircleCheck, Clock, TriangleAlert } from 'lucide-svelte';
  import type { CalendarEntry } from '$lib/stores/arr';
  import { Badge } from '@media-set/core-ui';

  interface Props {
    loading: boolean;
    viewMode: 'week' | 'month';
    /** Entries keyed by local `YYYY-MM-DD`, one key per day in the visible range. */
    groupedByDate: Record<string, CalendarEntry[]>;
    formatDayOfWeek: (dateStr: string) => string;
    formatDayNum: (dateStr: string) => string;
    isToday: (dateStr: string) => boolean;
    isPast: (dateStr: string) => boolean;
    formatEpCode: (season: number, episode: number) => string;
  }

  let {
    loading,
    viewMode,
    groupedByDate,
    formatDayOfWeek,
    formatDayNum,
    isToday,
    isPast,
    formatEpCode,
  }: Props = $props();

  function entryKey(dateStr: string, entry: CalendarEntry, idx: number): string {
    return `${dateStr}:${entry.id ?? idx}:${entry.seasonNumber}:${entry.episodeNumber}`;
  }
</script>

<div class="cal-grid" aria-busy={loading} class:month-view={viewMode === 'month'}>
  {#each Object.entries(groupedByDate) as [dateStr, dayEntries] (dateStr)}
    <div class="cal-day" class:today={isToday(dateStr)} class:past={isPast(dateStr)}>
      <!-- Day Header -->
      <div class="day-header">
        <time datetime={dateStr} class="day-num" class:today={isToday(dateStr)}>
          {formatDayNum(dateStr)}
        </time>
        <div class="day-label">
          <span class="day-name">{formatDayOfWeek(dateStr)}</span>
          {#if isToday(dateStr)}<span class="today-label">Today</span>{/if}
        </div>
        {#if !loading && dayEntries.length > 0}
          <Badge variant="count" size="xs">{dayEntries.length}</Badge>
        {/if}
      </div>

      <!-- Episodes -->
      <div class="day-episodes">
        {#if loading}
          <div class="placeholder" aria-hidden="true"></div>
        {:else}
          {#each dayEntries as entry, idx (entryKey(dateStr, entry, idx))}
            <div class="cal-episode">
              <div class="ep-content">
                <div class="ep-series">
                  {entry.series?.title || 'Unknown'}
                </div>
                <div class="ep-meta">
                  <span class="ep-code"
                    >{formatEpCode(entry.seasonNumber, entry.episodeNumber)}</span
                  >
                  {#if entry.title}
                    <span class="ep-name">{entry.title}</span>
                  {/if}
                </div>
              </div>
              <div
                class="ep-status"
                class:acquired={entry.hasFile}
                class:overdue={!entry.hasFile && isPast(dateStr)}
              >
                {#if entry.hasFile}
                  <CircleCheck size={16} aria-hidden="true" /> Acquired
                {:else if isPast(dateStr)}
                  <TriangleAlert size={16} aria-hidden="true" /> Overdue
                {:else}
                  <Clock size={16} aria-hidden="true" /> Scheduled
                {/if}
              </div>
            </div>
          {:else}
            <div class="no-episodes">
              <span>No episodes</span>
            </div>
          {/each}
        {/if}
      </div>
    </div>
  {/each}
</div>

<style>
  .cal-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--cui-space-xs);
    padding: var(--cui-space-md);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .cal-grid.month-view {
    grid-template-columns: repeat(7, minmax(0, 1fr));
  }

  .cal-day {
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }

  .cal-day.today {
    border-color: var(--cui-glass-border-active);
  }

  .day-header,
  .day-label,
  .ep-meta,
  .cal-episode,
  .ep-status {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .day-header {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .today .day-header {
    background: var(--cui-surface-selected);
  }

  .past .day-header {
    color: var(--cui-text-secondary);
  }
  .day-num {
    font: 700 var(--cui-text-base) var(--cui-font-mono);
  }
  .day-num.today,
  .today-label {
    color: var(--cui-primary);
  }
  .day-label {
    flex: 1;
    gap: var(--cui-space-xxs) var(--cui-space-xs);
  }

  .day-episodes {
    padding-inline: var(--cui-space-sm);
    overflow-wrap: anywhere;
  }
  .cal-episode,
  .no-episodes {
    padding-block: var(--cui-space-sm);
  }
  .cal-episode + .cal-episode {
    border-top: 1px solid var(--cui-glass-border);
  }
  .ep-content {
    flex: 1 1 12rem;
    min-width: 0;
  }
  .ep-series {
    font: 600 var(--cui-text-sm)/1.4 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .ep-meta {
    margin-block-start: var(--cui-space-xxs);
    gap: var(--cui-space-xxs) var(--cui-space-xs);
  }
  .ep-code {
    font-family: var(--cui-font-mono);
  }
  .ep-status {
    gap: var(--cui-space-xxs);
  }
  .ep-status.acquired {
    color: var(--cui-secondary);
  }
  .ep-status.overdue {
    color: var(--cui-danger);
  }
  .placeholder {
    height: 2rem;
    margin-block: var(--cui-space-sm);
    background: var(--cui-surface-3);
    border-radius: var(--cui-radius-sm);
  }

  @container calendar (width < 1190px) {
    .cal-grid.month-view {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }
  @container calendar (width < 768px) {
    .cal-grid {
      padding: var(--cui-space-sm);
    }
    .cal-grid.month-view {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @container calendar (width < 440px) {
    .cal-grid.month-view {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
