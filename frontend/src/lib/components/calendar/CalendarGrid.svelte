<script lang="ts">
  import { CircleCheck, Clock, TriangleAlert } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';
  import { resolve } from '$app/paths';
  import { getSeriesPoster, type CalendarEntry, type SonarrSeries } from '$lib/stores/arr';
  import { makeMonogram } from '$lib/components/dashboard/dashboardHelpers';
  import { groupCalendarDayEntries } from './calendarHelpers';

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
  }: Props = $props();

  let failedPosters = $state<Record<string, boolean>>({});

  function posterOf(entry: CalendarEntry): string | null {
    if (!entry.series?.images?.length) return null;
    return getSeriesPoster(entry.series as SonarrSeries);
  }

  function entryHref(entry: CalendarEntry): string {
    if (entry.mediaKind === 'movie' && entry.tmdbId) {
      return resolve('/movie/[id]', { id: String(entry.tmdbId) });
    }
    if (entry.mediaKind === 'series' && entry.tvdbId) {
      return resolve('/tv/[id]', { id: String(entry.tvdbId) });
    }
    if (entry.mediaKind === 'series' && entry.seriesId) {
      return resolve('/library/series/[id]', { id: String(entry.seriesId) });
    }
    return resolve('/calendar');
  }
</script>

<div class="cal-grid" aria-busy={loading} class:month-view={viewMode === 'month'}>
  {#each Object.entries(groupedByDate) as [dateStr, dayEntries] (dateStr)}
    <div
      class="cal-day"
      class:today={isToday(dateStr)}
      class:past={isPast(dateStr)}
      class:has-episodes={dayEntries.length > 0}
    >
      <!-- Day Header -->
      <div class="day-header">
        <time datetime={dateStr} class="day-num" class:today={isToday(dateStr)}>
          {formatDayNum(dateStr)}
        </time>
        <div class="day-label">
          <span class="day-name">{formatDayOfWeek(dateStr)}</span>
          {#if isToday(dateStr)}
            <Badge variant="primary" size="xs" noDot>TODAY</Badge>
          {/if}
        </div>
        {#if !loading && dayEntries.length > 0}
          <span class="day-count">{dayEntries.length}</span>
        {/if}
      </div>

      <!-- Episodes -->
      <div class="day-episodes">
        {#if loading}
          <div class="placeholder" aria-hidden="true"></div>
        {:else}
          {@const displayItems = groupCalendarDayEntries(dateStr, dayEntries)}
          {#each displayItems as item (item.key)}
            {@const poster = posterOf(item.primaryEntry)}
            <a
              href={entryHref(item.primaryEntry)}
              class="cal-episode"
              class:acquired={item.allAcquired}
              class:partial={item.partialAcquired}
              class:is-batch={item.kind === 'season_batch'}
              title={item.tooltip}
            >
              <div
                class="ep-accent"
                class:acquired={item.allAcquired}
                class:partial={item.partialAcquired}
              ></div>
              <span class="cal-poster" aria-hidden="true">
                {#if poster && !failedPosters[item.key]}
                  <img
                    src={poster}
                    alt=""
                    loading="lazy"
                    onerror={() => {
                      failedPosters = { ...failedPosters, [item.key]: true };
                    }}
                  />
                {:else}
                  <span class="cal-monogram">{makeMonogram(item.title)}</span>
                {/if}
              </span>
              <div class="ep-content">
                <div class="ep-series">{item.title}</div>
                <div class="ep-meta">
                  <span class="ep-code" class:movie-code={item.kind === 'movie'}>
                    {item.code}
                  </span>
                  {#if item.subtitle}
                    <span class="ep-name">{item.subtitle}</span>
                  {/if}
                </div>
              </div>
              <div class="ep-icon">
                {#if item.allAcquired}
                  <span class="acquired">
                    <CircleCheck size={16} aria-hidden="true" />
                    <span class="sr-only">Acquired</span>
                  </span>
                {:else if item.partialAcquired}
                  <span class="ep-partial-count">
                    {item.acquiredCount}/{item.episodeCount}
                  </span>
                {:else if isPast(dateStr)}
                  <span class="overdue">
                    <TriangleAlert size={16} aria-hidden="true" />
                    <span class="sr-only">Overdue</span>
                  </span>
                {:else}
                  <span class="pending">
                    <Clock size={16} aria-hidden="true" />
                    <span class="sr-only">Scheduled</span>
                  </span>
                {/if}
              </div>
            </a>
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
  /* Calendar Grid — origin/main day-card layout on V3 Obsidian palette */
  .cal-grid {
    flex: 1;
    min-width: 0;
    min-height: 0;
    max-height: 100%;
    box-sizing: border-box;
    overflow: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--cui-primary) 28%, transparent) transparent;
    padding: 0.75rem 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .cal-grid.month-view {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 0.5rem;
    align-content: flex-start;
  }

  /* Day Card */
  .cal-day {
    min-width: 0;
    flex-shrink: 0;
    background: color-mix(in srgb, var(--cui-surface-2) 60%, transparent);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-sm, 4px);
    overflow: hidden;
    transition: border-color var(--cui-duration-fast) var(--cui-ease-out);
    position: relative;
  }

  .cal-grid:not(.month-view) .cal-day {
    flex: 1 0 auto;
    min-height: 84px;
    display: flex;
    flex-direction: column;
  }

  .cal-day.today {
    border-color: color-mix(in srgb, var(--cui-primary) 36%, var(--cui-line));
    box-shadow: inset 2px 0 color-mix(in srgb, var(--cui-primary) 65%, transparent);
    background: linear-gradient(
      110deg,
      color-mix(in srgb, var(--cui-primary) 6%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-2) 60%, transparent) 38%
    );
  }

  /* Subtle V3 primary left-glow bleed on today */
  .cal-day.today::after {
    content: '';
    position: absolute;
    top: 5%;
    bottom: 5%;
    left: -20px;
    width: 80px;
    background: radial-gradient(
      ellipse at 0% 50%,
      color-mix(in srgb, var(--cui-primary) 45%, transparent) 0%,
      transparent 65%
    );
    opacity: 0.2;
    pointer-events: none;
    z-index: 0;
  }

  .cal-day.past:not(.today) {
    opacity: 0.6;
  }

  .cal-day.has-episodes {
    border-color: color-mix(in srgb, var(--cui-line-strong) 75%, transparent);
  }

  /* Day Header */
  .day-header {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
    min-height: 32px;
    padding: 0.3rem 0.75rem;
    border-bottom: 1px solid var(--cui-line);
  }

  .day-num {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.95rem;
    font-weight: 900;
    color: var(--cui-text-secondary);
    min-width: 22px;
  }

  .day-num.today {
    color: var(--cui-primary);
  }

  .day-label {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    flex: 1;
    min-width: 0;
  }

  .day-name {
    font-size: 0.66rem;
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .day-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.6rem;
    font-weight: 800;
    background: var(--cui-surface-3);
    color: var(--cui-text-secondary);
    padding: 1px 6px;
    border-radius: 3px;
  }

  /* Episodes */
  .day-episodes {
    position: relative;
    z-index: 1;
    flex: 1;
    align-content: center;
    min-width: 0;
    padding: 0.35rem 0.65rem;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 0.45rem;
  }

  .cal-grid.month-view .day-episodes {
    display: flex;
    flex-direction: column;
    padding: 0.35rem;
    gap: 0.25rem;
  }

  .cal-episode {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
    min-height: 48px;
    box-sizing: border-box;
    padding: 0.35rem 0.6rem;
    background: color-mix(in srgb, var(--cui-surface-3) 50%, transparent);
    border-radius: 3px;
    text-decoration: none;
    color: inherit;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  @media (hover: hover) {
    .cal-episode:hover {
      background: var(--cui-surface-hover);
    }
  }

  .cal-episode:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .cal-episode.acquired {
    background: color-mix(in srgb, var(--cui-success) 6%, transparent);
    box-shadow: inset 2px 0 color-mix(in srgb, var(--cui-success) 52%, transparent);
  }

  .cal-episode.partial {
    background: color-mix(in srgb, var(--cui-primary) 7%, transparent);
    box-shadow: inset 2px 0 color-mix(in srgb, var(--cui-primary) 55%, transparent);
  }

  .ep-accent {
    width: 2px;
    height: 28px;
    background: var(--cui-line-strong);
    border-radius: 2px;
    flex-shrink: 0;
  }

  .ep-accent.acquired {
    background: color-mix(in srgb, var(--cui-success) 70%, transparent);
  }

  .ep-accent.partial {
    background: color-mix(in srgb, var(--cui-primary) 75%, transparent);
  }

  /* Small poster icon right before item — matching ActiveQueueCard */
  .cal-poster {
    display: grid;
    place-items: center;
    flex: none;
    width: 28px;
    aspect-ratio: 2 / 3;
    overflow: hidden;
    border-radius: var(--cui-radius-sm, 4px);
    background: var(--cui-surface-2);
    outline: 1px solid var(--cui-line);
    outline-offset: -1px;
  }

  .cal-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cal-monogram {
    font: 700 9px / 1 var(--cui-font-mono);
    letter-spacing: 0.02em;
    color: var(--cui-text-tertiary);
  }

  .ep-content {
    flex: 1;
    min-width: 0;
  }

  .ep-series {
    font-size: 0.8125rem;
    line-height: 1.25;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ep-meta {
    display: flex;
    gap: 0.45rem;
    align-items: center;
    margin-top: 2px;
    min-width: 0;
  }

  .ep-code {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.68rem;
    font-weight: 800;
    color: var(--cui-primary);
    white-space: nowrap;
  }

  .ep-code.movie-code {
    color: var(--cui-warning);
  }

  .ep-name {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .ep-icon {
    flex-shrink: 0;
    display: flex;
  }
  .ep-partial-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.65rem;
    font-weight: 800;
    padding: 2px 5px;
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
  }
  .ep-icon .acquired {
    display: flex;
    color: var(--cui-success);
  }
  .ep-icon .overdue {
    display: flex;
    color: var(--cui-danger);
  }
  .ep-icon .pending {
    display: flex;
    color: var(--cui-text-tertiary);
    opacity: 0.7;
  }

  .no-episodes {
    grid-column: 1 / -1;
    padding: 0.18rem 0.35rem;
    text-align: left;
  }

  .cal-grid.month-view .no-episodes {
    padding: 0.5rem;
    text-align: center;
  }

  .no-episodes span {
    font-size: 0.62rem;
    color: var(--cui-text-tertiary);
    opacity: 0.55;
  }

  /* Month view adaptations */
  .cal-grid.month-view .cal-day {
    min-height: 120px;
  }

  .cal-grid.month-view .day-header {
    padding: 0.3rem 0.5rem;
    min-height: 32px;
  }

  .cal-grid.month-view .day-num {
    font-size: 0.85rem;
    min-width: 20px;
  }

  .cal-grid.month-view .cal-episode {
    min-height: 38px;
    padding: 0.25rem 0.4rem;
    gap: 0.35rem;
  }

  .cal-grid.month-view .ep-accent {
    height: 20px;
  }

  .cal-grid.month-view .cal-poster {
    width: 22px;
  }

  .cal-grid.month-view .cal-monogram {
    font-size: 7px;
  }

  .cal-grid.month-view .ep-series {
    font-size: 0.68rem;
  }

  .cal-grid.month-view .ep-meta {
    display: none;
  }

  .cal-grid.month-view .cal-episode.is-batch .ep-meta {
    display: flex;
    margin-top: 1px;
  }

  .cal-grid.month-view .cal-episode.is-batch .ep-code {
    font-size: 0.58rem;
  }

  .cal-grid.month-view .cal-episode.is-batch .ep-name {
    display: none;
  }

  .placeholder {
    height: 2.25rem;
    margin-block: var(--cui-space-xs);
    background: var(--cui-surface-3);
    border-radius: 3px;
  }

  @container calendar (width < 900px) {
    .cal-grid.month-view {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  @container calendar (width < 640px) {
    .cal-grid {
      padding: 0.75rem;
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
  @media (prefers-reduced-motion: reduce) {
    .cal-day,
    .cal-episode {
      transition: none;
    }
  }
</style>
