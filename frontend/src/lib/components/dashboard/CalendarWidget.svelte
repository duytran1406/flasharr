<script lang="ts">
  import { untrack } from 'svelte';
  import { resolve } from '$app/paths';
  import {
    fetchCalendar,
    getSeriesPoster,
    type CalendarEntry,
    type SonarrSeries,
  } from '$lib/stores/arr';
  import {
    buildCalendarWeekStrip,
    entryDateKey,
    formatCalendarEntryCode,
    groupCalendarByDate,
    makeMonogram,
  } from './dashboardHelpers';

  interface Props {
    compact?: boolean;
    enabled?: boolean;
  }

  let { compact = false, enabled = true }: Props = $props();

  let entries = $state<CalendarEntry[]>([]);
  let loading = $state(true);
  let selectedDayKey = $state<string | 'ALL'>('ALL');
  let failedPosters = $state<Record<string, boolean>>({});

  $effect(() => {
    if (enabled) {
      untrack(async () => {
        try {
          const start = new Date();
          start.setDate(start.getDate() - 1);
          const calendar = await fetchCalendar(22, start);
          entries = calendar.toSorted(
            (a, b) =>
              new Date(a.airDateUtc || '').getTime() - new Date(b.airDateUtc || '').getTime(),
          );
        } catch (e: unknown) {
          console.error('Failed to load Calendar:', e);
        } finally {
          loading = false;
        }
      });
    } else {
      loading = false;
    }
  });

  let weekStrip = $derived(buildCalendarWeekStrip(entries));
  let focusableDayIndex = $derived.by(() => {
    if (selectedDayKey !== 'ALL') {
      const idx = weekStrip.findIndex((s) => s.key === selectedDayKey);
      if (idx >= 0) return idx;
    }
    const todayIdx = weekStrip.findIndex((s) => s.isToday);
    return todayIdx >= 0 ? todayIdx : 0;
  });
  let visibleEntries = $derived(
    selectedDayKey === 'ALL'
      ? entries
      : entries.filter((entry) => entryDateKey(entry.airDateUtc) === selectedDayKey),
  );
  let dayGroups = $derived(groupCalendarByDate(visibleEntries));

  function posterOf(entry: CalendarEntry): string | null {
    if (!entry.series?.images?.length) return null;
    return getSeriesPoster(entry.series as SonarrSeries);
  }

  function hrefFor(entry: CalendarEntry): string {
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

<div class="calendar-widget" class:compact>
  <!-- Unified 7-Day Horizon Bar (zero calculator-box clutter) -->
  <div class="week-horizon" role="tablist" aria-label="7-day release horizon">
    {#each weekStrip as slot, idx (slot.key)}
      <button
        type="button"
        role="tab"
        aria-selected={selectedDayKey === slot.key}
        tabindex={focusableDayIndex === idx ? 0 : -1}
        class="horizon-day"
        class:today={slot.isToday}
        class:has-events={slot.count > 0}
        class:selected={selectedDayKey === slot.key}
        onclick={() => (selectedDayKey = selectedDayKey === slot.key ? 'ALL' : slot.key)}
        onkeydown={(e) => {
          const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
          if (!keys.includes(e.key) || weekStrip.length === 0) return;
          e.preventDefault();
          const len = weekStrip.length;
          const next =
            e.key === 'Home'
              ? 0
              : e.key === 'End'
                ? len - 1
                : e.key === 'ArrowRight'
                  ? (idx + 1) % len
                  : (idx - 1 + len) % len;
          const nextSlot = weekStrip[next];
          if (nextSlot) {
            selectedDayKey = nextSlot.key;
            const parent = e.currentTarget.parentElement;
            queueMicrotask(() =>
              parent?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[next]?.focus(),
            );
          }
        }}
        title={slot.count > 0
          ? `${slot.shortWeekday} ${slot.dayNum}: ${slot.count} scheduled`
          : `${slot.shortWeekday} ${slot.dayNum}: Nothing scheduled`}
      >
        <span class="h-weekday">{slot.shortWeekday}</span>
        <span class="h-num">{slot.dayNum}</span>
        <span
          class="h-dot"
          class:visible={slot.count > 0}
          class:ready={slot.allReady}
          aria-hidden="true"
        ></span>
      </button>
    {/each}
  </div>

  {#if selectedDayKey !== 'ALL'}
    <div class="filter-bar">
      <span class="filter-caption">Filtered to selected day</span>
      <button type="button" class="filter-reset" onclick={() => (selectedDayKey = 'ALL')}>
        Show full window ({entries.length})
      </button>
    </div>
  {/if}

  <!-- Date-Grouped Release Timeline -->
  {#if loading}
    <div class="timeline-skeleton" aria-hidden="true">
      {#each [1, 2, 3] as row (row)}
        <div class="skel-row"></div>
      {/each}
    </div>
  {:else if dayGroups.length === 0}
    <div class="calendar-quiet">
      <div class="quiet-body">
        <span class="quiet-title">
          {#if !enabled}
            No monitored library titles yet
          {:else if selectedDayKey !== 'ALL'}
            No releases on this date
          {:else}
            No releases in the next 3 weeks
          {/if}
        </span>
        <span class="quiet-sub">
          {#if selectedDayKey !== 'ALL'}
            Tap the highlighted date again to return to the full 21-day schedule.
          {:else}
            Upcoming episodes and movie releases from your monitored library appear here.
          {/if}
        </span>
      </div>
      {#if selectedDayKey !== 'ALL'}
        <button type="button" class="quiet-action" onclick={() => (selectedDayKey = 'ALL')}>
          All dates
        </button>
      {:else}
        <a href={resolve('/discover')} class="quiet-action">Discover →</a>
      {/if}
    </div>
  {:else}
    <div class="calendar-timeline">
      {#each dayGroups as group (group.dateKey)}
        <div class="timeline-group" class:is-today={group.isToday} class:is-past={group.isPast}>
          <div class="timeline-date" class:today={group.isToday} class:tomorrow={group.isTomorrow}>
            <span class="date-marker" aria-hidden="true"></span>
            <span class="date-heading">{group.heading}</span>
            {#if group.isToday || group.isTomorrow}
              <span class="date-caption">{group.dateCaption}</span>
            {/if}
            <span class="date-count">{group.items.length}</span>
          </div>

          <div class="timeline-items">
            {#each group.items as entry, idx (`${entry.id}-${idx}`)}
              {@const seriesTitle = entry.series?.title || entry.title || 'Untitled'}
              {@const epSubtitle =
                entry.title && entry.title !== seriesTitle ? entry.title : undefined}
              {@const poster = posterOf(entry)}
              {@const posterKey = `${entry.seriesId}-${entry.id}-${idx}`}
              <a
                href={hrefFor(entry)}
                class="timeline-entry"
                class:has-file={entry.hasFile}
                class:is-movie={entry.mediaKind === 'movie'}
              >
                <div class="entry-poster">
                  {#if poster && !failedPosters[posterKey]}
                    <img
                      src={poster}
                      alt={seriesTitle}
                      loading="lazy"
                      onerror={() => {
                        failedPosters = { ...failedPosters, [posterKey]: true };
                      }}
                    />
                  {:else}
                    <span class="poster-monogram">{makeMonogram(seriesTitle)}</span>
                  {/if}
                </div>

                <div class="entry-body">
                  <div class="entry-series" title={seriesTitle}>{seriesTitle}</div>
                  <div class="entry-episode">
                    <span class="ep-code" class:movie-code={entry.mediaKind === 'movie'}>
                      {formatCalendarEntryCode(entry)}
                    </span>
                    {#if epSubtitle}
                      <span class="ep-title" title={epSubtitle}>{epSubtitle}</span>
                    {/if}
                  </div>
                </div>

                <span
                  class="entry-pill"
                  class:acquired={entry.hasFile}
                  title={entry.hasFile ? 'In library' : 'Scheduled'}
                >
                  {entry.hasFile ? 'READY' : group.isPast ? 'AIRED' : 'SOON'}
                </span>
              </a>
            {/each}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .calendar-widget {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  /* Unified 7-day strip inside one continuous recessed glass bar */
  .week-horizon {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 2px;
    padding: 3px;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-surface-0) 55%, transparent);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .horizon-day {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    padding: 0.26rem 0.1rem 0.24rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    min-width: 0;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .horizon-day:hover {
      background: var(--cui-surface-hover);
      color: var(--cui-text-primary);
    }
  }

  .horizon-day.today {
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
    border-color: color-mix(in srgb, var(--cui-primary) 26%, transparent);
  }

  .horizon-day.selected {
    background: color-mix(in srgb, var(--cui-primary) 18%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 55%, transparent);
    box-shadow: 0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent);
  }

  .h-weekday {
    font-family: var(--cui-font-mono);
    font-size: 0.52rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    color: var(--cui-text-tertiary);
    line-height: 1;
  }

  .horizon-day.today .h-weekday,
  .horizon-day.selected .h-weekday {
    color: var(--cui-primary);
  }

  .h-num {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    font-weight: 800;
    color: var(--cui-text-secondary);
    line-height: 1.15;
  }

  .horizon-day.has-events .h-num,
  .horizon-day.today .h-num,
  .horizon-day.selected .h-num {
    color: var(--cui-text-primary);
  }

  .h-dot {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: transparent;
  }

  .h-dot.visible {
    background: var(--cui-primary);
    box-shadow: 0 0 6px color-mix(in srgb, var(--cui-primary) 75%, transparent);
  }

  .h-dot.visible.ready {
    background: var(--cui-secondary);
    box-shadow: 0 0 6px color-mix(in srgb, var(--cui-secondary) 75%, transparent);
  }

  .filter-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0 0.15rem;
    flex-shrink: 0;
  }

  .filter-caption {
    font-family: var(--cui-font-mono);
    font-size: 0.58rem;
    color: var(--cui-text-tertiary);
  }

  .filter-reset {
    background: none;
    border: none;
    padding: 0;
    font-family: var(--cui-font-mono);
    font-size: 0.58rem;
    font-weight: 700;
    color: var(--cui-primary);
    cursor: pointer;
  }

  /* Date-grouped timeline (origin/main DNA + poster clarity) */
  .calendar-timeline {
    --timeline-scrollbar-thumb: var(--cui-surface-active);
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: var(--timeline-scrollbar-thumb) transparent;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding-right: 2px;
  }

  .timeline-group {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .timeline-group.is-past {
    opacity: 0.78;
  }

  .timeline-date {
    display: flex;
    align-items: center;
    gap: 0.42rem;
    padding: 0.05rem 0.1rem;
  }

  .date-marker {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .timeline-date.today .date-marker {
    background: var(--cui-primary);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 80%, transparent);
  }

  .timeline-date.tomorrow .date-marker {
    background: var(--cui-secondary);
  }

  .date-heading {
    font-family: var(--cui-font-mono);
    font-size: 0.58rem;
    font-weight: 800;
    letter-spacing: 0.11em;
    color: var(--cui-text-secondary);
  }

  .timeline-date.today .date-heading {
    color: var(--cui-primary);
  }

  .date-caption {
    font-family: var(--cui-font-mono);
    font-size: 0.54rem;
    font-weight: 600;
    color: var(--cui-text-tertiary);
  }

  .date-count {
    margin-left: auto;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.54rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
  }

  .timeline-items {
    display: flex;
    flex-direction: column;
    gap: 0.32rem;
    padding-left: 0.55rem;
    border-left: 1px solid color-mix(in srgb, var(--cui-text-primary) 9%, transparent);
    margin-left: 2px;
  }

  .timeline-group.is-today .timeline-items {
    border-left-color: color-mix(in srgb, var(--cui-primary) 32%, transparent);
  }

  .timeline-entry {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0.35rem 0.5rem;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-surface-0) 45%, transparent);
    border: 1px solid var(--cui-glass-border);
    text-decoration: none;
    color: inherit;
    min-width: 0;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .timeline-entry:hover {
      background: var(--cui-surface-hover);
      border-color: color-mix(in srgb, var(--cui-primary) 36%, transparent);
    }
  }

  .timeline-entry.has-file {
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 4%, transparent);
  }

  .entry-poster {
    width: 25px;
    height: 37px;
    border-radius: 4px;
    overflow: hidden;
    flex-shrink: 0;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .entry-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .poster-monogram {
    font-family: var(--cui-font-mono);
    font-size: 0.52rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .entry-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .entry-series {
    font-size: 0.74rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1.22;
  }

  .entry-episode {
    display: flex;
    align-items: center;
    gap: 0.38rem;
    min-width: 0;
  }

  .ep-code {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.6rem;
    font-weight: 800;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .ep-code.movie-code {
    color: var(--cui-gold);
  }

  .ep-title {
    font-size: 0.64rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .entry-pill {
    font-family: var(--cui-font-mono);
    font-size: 0.52rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    padding: 2px 6px;
    border-radius: var(--cui-radius-full);
    color: var(--cui-text-tertiary);
    background: color-mix(in srgb, var(--cui-text-primary) 5%, transparent);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }

  .entry-pill.acquired {
    color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
    border-color: color-mix(in srgb, var(--cui-secondary) 30%, transparent);
  }

  /* Compact quiet state — never stretches into a giant dead box */
  .calendar-quiet {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.65rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-surface-0) 45%, transparent);
    border: 1px solid var(--cui-glass-border);
  }

  .quiet-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .quiet-title {
    font-size: 0.74rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .quiet-sub {
    font-size: 0.64rem;
    color: var(--cui-text-secondary);
    line-height: 1.35;
  }

  .quiet-action {
    flex-shrink: 0;
    padding: 0.32rem 0.62rem;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, transparent);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 700;
    text-decoration: none;
    cursor: pointer;
    white-space: nowrap;
  }

  .timeline-skeleton {
    display: flex;
    flex-direction: column;
    gap: 0.38rem;
  }

  .skel-row {
    height: 44px;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-surface-0) 45%, transparent);
    border: 1px solid var(--cui-glass-border);
  }

  @supports not (scrollbar-color: auto) {
    .calendar-timeline {
      scrollbar-width: auto;
    }

    .calendar-timeline::-webkit-scrollbar {
      width: 3px;
    }

    .calendar-timeline::-webkit-scrollbar-track {
      background: transparent;
    }

    .calendar-timeline::-webkit-scrollbar-thumb {
      background: var(--timeline-scrollbar-thumb);
      border-radius: 2px;
    }
  }
</style>
