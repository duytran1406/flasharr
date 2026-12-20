<script lang="ts">
  import type { CalendarEntry } from '$lib/stores/arr';
  import { Badge } from '@media-set/core-ui';

  interface Props {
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

<div class="cal-grid" class:month-view={viewMode === 'month'}>
  {#each Object.entries(groupedByDate) as [dateStr, dayEntries] (dateStr)}
    <div
      class="cal-day"
      class:today={isToday(dateStr)}
      class:past={isPast(dateStr)}
      class:has-episodes={dayEntries.length > 0}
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
        {#if dayEntries.length > 0}
          <Badge variant="count" size="xs">{dayEntries.length}</Badge>
        {/if}
      </div>

      <!-- Episodes -->
      <div class="day-episodes">
        {#each dayEntries as entry, idx (entryKey(dateStr, entry, idx))}
          <div class="cal-episode" class:acquired={entry.hasFile}>
            <div class="ep-content">
              <div class="ep-series">
                {entry.series?.title || 'Unknown'}
              </div>
              <div class="ep-meta">
                <span class="ep-code">{formatEpCode(entry.seasonNumber, entry.episodeNumber)}</span>
                {#if entry.title}
                  <span class="ep-name">{entry.title}</span>
                {/if}
              </div>
            </div>
            <div class="ep-icon">
              {#if entry.hasFile}
                <span class="material-icons acquired" aria-label="Acquired">check_circle</span>
              {:else if isPast(dateStr)}
                <span class="material-icons overdue" aria-label="Overdue">warning</span>
              {:else}
                <span class="material-icons pending" aria-label="Scheduled">schedule</span>
              {/if}
            </div>
          </div>
        {:else}
          <div class="no-episodes">
            <span>No episodes</span>
          </div>
        {/each}
      </div>
    </div>
  {/each}
</div>

<style>
  /* Calendar Grid */
  .cal-grid {
    --cal-scrollbar-thumb: var(--cui-glass-border);
    flex: 1;
    min-width: 0;
    min-height: 0;
    max-height: 100%;
    box-sizing: border-box;
    overflow: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: var(--cal-scrollbar-thumb) transparent;
    padding: var(--cui-space-md) var(--cui-space-lg);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .cal-grid.month-view {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: var(--cui-space-xs);
    align-content: flex-start;
  }

  /* Day Card - sharp Cyber-Dark Elite chrome, full tinted border on Today (no one-sided border-left) */
  .cal-day {
    min-width: 0;
    flex-shrink: 0;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    overflow: hidden;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
    position: relative;
  }

  .cal-day.today {
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2)) 0%,
      var(--cui-glass) 55%
    );
  }

  .cal-day.today::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-secondary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .cal-day.past:not(.today) {
    opacity: 0.65;
  }

  /* Day Header */
  .day-header {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
    min-height: 40px;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-2) 65%, transparent);
  }

  .day-num {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-lg);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    min-width: 28px;
  }

  .day-num.today {
    color: var(--cui-secondary);
  }

  .day-label {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex: 1;
    min-width: 0;
  }

  .day-name {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  /* Episodes */
  .day-episodes {
    position: relative;
    z-index: 1;
    min-width: 0;
    padding: var(--cui-space-xs);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .cal-episode {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
    min-height: 42px;
    box-sizing: border-box;
    padding: 0.45rem 0.65rem;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .cal-episode:hover {
    background: var(--cui-surface-hover);
    border-color: var(--cui-glass-border-active);
  }

  .cal-episode.acquired {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 7%, var(--cui-surface-2));
  }

  .ep-content {
    flex: 1;
    min-width: 0;
  }

  .ep-series {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ep-meta {
    display: flex;
    gap: var(--cui-space-xs);
    align-items: center;
    margin-top: 2px;
    min-width: 0;
  }

  .ep-code {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: var(--cui-secondary);
    flex-shrink: 0;
  }

  .ep-name {
    font-size: 11px;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ep-icon {
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }

  .ep-icon .material-icons {
    font-size: 16px;
  }

  .ep-icon .acquired {
    color: var(--cui-secondary);
  }
  .ep-icon .overdue {
    color: var(--cui-danger);
  }
  .ep-icon .pending {
    color: var(--cui-text-tertiary);
  }

  .no-episodes {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    text-align: center;
  }

  .no-episodes span {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  /* Scrollbar */
  @supports not (scrollbar-color: auto) {
    .cal-grid {
      scrollbar-width: auto;
    }
    .cal-grid::-webkit-scrollbar {
      width: 4px;
    }
    .cal-grid::-webkit-scrollbar-track {
      background: transparent;
    }
    .cal-grid::-webkit-scrollbar-thumb {
      background: var(--cal-scrollbar-thumb);
    }
  }

  /* Month view adaptations */
  .cal-grid.month-view .day-header {
    padding: 0.3rem 0.5rem;
  }

  .cal-grid.month-view .day-num {
    font-size: 0.9rem;
    min-width: 22px;
  }

  .cal-grid.month-view .ep-series {
    font-size: 11px;
  }

  .cal-grid.month-view .ep-meta {
    display: none;
  }

  /* Responsive */
  @media (max-width: 1120px) {
    .cal-grid.month-view {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }

  @media (max-width: 768px) {
    .cal-grid {
      padding: var(--cui-space-sm);
    }
    .cal-grid.month-view {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-width: 440px) {
    .cal-grid.month-view {
      grid-template-columns: 1fr;
    }
  }
</style>
