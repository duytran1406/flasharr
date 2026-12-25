<!-- Lucian UX/UI Prompt #431 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#431 -->
<script lang="ts">
  import { ArrowRight, CalendarCheck, CircleCheck, Clock, Unplug } from 'lucide-svelte';
  import { tick, untrack } from 'svelte';
  import { SvelteDate } from 'svelte/reactivity';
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
    showWeek?: boolean;
    enabled?: boolean;
    weekToggle?: HTMLButtonElement;
  }

  let { compact = false, enabled = true, showWeek = true, weekToggle }: Props = $props();

  let entries = $state<CalendarEntry[]>([]);
  let loading = $state(true);
  let selectedDayKey = $state<string | 'ALL'>('ALL');
  let failedPosters = $state<Record<string, boolean>>({});

  $effect(() => {
    if (enabled) {
      untrack(async () => {
        try {
          const start = new SvelteDate();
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

  async function resetDay(event: MouseEvent) {
    const widget = (event.currentTarget as HTMLElement).closest('.calendar-widget');
    selectedDayKey = 'ALL';
    await tick();
    (widget?.querySelector<HTMLButtonElement>('.horizon-day[tabindex="0"]') ?? weekToggle)?.focus();
  }

  function posterOf(entry: CalendarEntry): string | null {
    if (!entry.series?.images?.length) return null;
    return getSeriesPoster(entry.series as SonarrSeries);
  }

  // Group headings use the same casing as the rest of the dashboard.
  function sentenceCase(text: string): string {
    return text.toLowerCase().replace(/\b\w/g, (c) => c.toUpperCase());
  }
</script>

<div class="calendar-widget" class:compact>
  {#if showWeek}
    <div class="week-horizon ux u431" role="group" aria-label="7-day release horizon">
      <span
        class="u431-sel"
        class:visible={selectedDayKey !== 'ALL'}
        aria-hidden="true"
        style:transform={`translateX(${focusableDayIndex * 100}%)`}
      ></span>
      {#each weekStrip as slot, idx (slot.key)}
        <button
          type="button"
          aria-pressed={selectedDayKey === slot.key}
          aria-current={slot.isToday ? 'date' : undefined}
          aria-label={`${slot.weekday} ${slot.dayNum}, ${slot.count} scheduled`}
          tabindex={focusableDayIndex === idx ? 0 : -1}
          class="horizon-day"
          class:today={slot.isToday}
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
                parent?.querySelectorAll<HTMLButtonElement>('button')[next]?.focus(),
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
  {/if}
  {#if selectedDayKey !== 'ALL'}
    <div class="filter-bar">
      <span class="filter-caption" role="status">Showing selected day only</span>
      <button type="button" class="filter-reset" onclick={resetDay}>
        Show all ({entries.length})
      </button>
    </div>
  {/if}

  {#if loading}
    <div class="calendar-loading" role="status"><span>Loading schedule…</span></div>
  {:else if dayGroups.length === 0}
    <div class="calendar-empty">
      {#if !enabled}<Unplug size={32} aria-hidden="true" />
        <p>Library not connected</p>
      {:else}<CalendarCheck size={32} aria-hidden="true" />
        <p>{selectedDayKey !== 'ALL' ? 'No releases on this day' : 'No upcoming releases'}</p>{/if}
      {#if selectedDayKey === 'ALL'}<a href={resolve('/discover')} class="quiet-action"
          >Discover <ArrowRight size={14} aria-hidden="true" /></a
        >{/if}
    </div>
  {:else}
    <div class="calendar-timeline">
      {#each dayGroups as group (group.dateKey)}
        <div class="timeline-group">
          <div
            class="timeline-date"
            class:today={group.isToday}
            title={sentenceCase(group.dateCaption)}
          >
            <div class="date-marker"></div>
            <span>{sentenceCase(group.heading)}</span>
          </div>
          {#each group.items as entry, idx (`${entry.id}-${idx}`)}
            {@const seriesTitle = entry.series?.title || entry.title || 'Untitled'}
            {@const epSubtitle =
              entry.title && entry.title !== seriesTitle ? entry.title : undefined}
            {@const poster = posterOf(entry)}
            {@const posterKey = `${entry.seriesId}-${entry.id}-${idx}`}
            <a
              href={entry.mediaKind === 'movie' && entry.tmdbId
                ? resolve('/movie/[id]', { id: String(entry.tmdbId) })
                : entry.mediaKind === 'series' && entry.tvdbId
                  ? resolve('/tv/[id]', { id: String(entry.tvdbId) })
                  : entry.mediaKind === 'series' && entry.seriesId
                    ? resolve('/library/series/[id]', { id: String(entry.seriesId) })
                    : resolve('/calendar')}
              class="timeline-entry"
              class:has-file={entry.hasFile}
              class:is-movie={entry.mediaKind === 'movie'}
            >
              <div class="entry-poster" aria-hidden="true">
                {#if poster && !failedPosters[posterKey]}
                  <img
                    src={poster}
                    alt=""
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

              <div
                class="entry-status"
                title={entry.hasFile ? 'In library' : group.isPast ? 'Aired' : 'Scheduled'}
              >
                <span
                  class="status-icon"
                  class:acquired={entry.hasFile}
                  class:pending={!entry.hasFile}
                >
                  {#if entry.hasFile}<CircleCheck size={18} aria-hidden="true" />{:else}<Clock
                      size={18}
                      aria-hidden="true"
                    />{/if}
                  <span class="sr-only"
                    >{entry.hasFile ? 'In library' : group.isPast ? 'Aired' : 'Scheduled'}</span
                  >
                </span>
              </div>
            </a>
          {/each}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .calendar-widget {
    display: flex;
    flex-direction: column;
    flex: 1;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    min-height: 0;
    min-width: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
  }

  .calendar-loading,
  .calendar-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm);
    color: var(--cui-text-tertiary);
    flex: 1;
  }

  .calendar-empty > :global(svg) {
    color: var(--cui-text-secondary);
  }

  .calendar-empty p,
  .calendar-loading span {
    margin: 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }

  .week-horizon {
    position: relative;
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    flex: none;
    padding-block: var(--cui-space-xs);
  }
  .horizon-day {
    position: relative;
    display: grid;
    place-items: center;
    gap: var(--cui-space-xxs);
    padding: 0;
    background: none;
    border: 0;
    border-radius: var(--cui-radius-md);
    color: var(--ux-ink-2);
    font-size: var(--cui-text-xs);
    line-height: 16px;
    font-weight: 600;
    cursor: pointer;
  }
  .horizon-day:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 2px;
  }
  .u431-sel {
    position: absolute;
    pointer-events: none;
    left: 0;
    top: calc(var(--cui-space-xs) + 20px);
    width: calc(100% / 7);
    display: grid;
    place-items: center;
    opacity: 0;
  }
  .u431-sel.visible {
    opacity: 1;
    transition: transform 0.5s cubic-bezier(0.3, 1.45, 0.5, 1);
  }
  .u431-sel::before {
    content: '';
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--ux-accent);
    box-shadow: 0 6px 14px -6px var(--ux-accent);
  }
  .h-num {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    font-size: var(--cui-text-sm);
    font-variant-numeric: tabular-nums;
    color: var(--ux-ink);
    transition:
      color 0.2s var(--ux-ease),
      background-color 0.15s;
  }
  .today .h-num,
  .today .h-weekday,
  .selected .h-weekday {
    color: var(--ux-accent);
  }
  .selected .h-num {
    color: var(--ux-accent-ink);
    transition: color 0.2s var(--ux-ease) 0.12s;
  }
  @media (hover: hover) and (pointer: fine) {
    .horizon-day:hover:not(.selected) .h-num {
      background: var(--cui-surface-hover);
    }
  }
  .h-dot {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: transparent;
  }
  .h-dot.visible {
    background: var(--cui-primary);
  }
  .h-dot.visible.ready {
    background: var(--cui-success);
  }

  .filter-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xxs) 0;
    flex-shrink: 0;
  }

  .filter-caption {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .filter-reset {
    min-height: var(--cui-control-height);
    background: none;
    border: none;
    padding: 0;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-primary);
    cursor: pointer;
  }

  .filter-reset:hover {
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .filter-reset:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .quiet-action {
    min-height: var(--cui-control-height);
    display: inline-flex;
    gap: var(--cui-space-xxs);
    align-items: center;
    color: var(--cui-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }

  .quiet-action:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .calendar-timeline {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .timeline-group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .timeline-date {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.05em;
    color: var(--cui-text-tertiary);
    padding: var(--cui-space-xxs) 0;
    margin-top: var(--cui-space-xxs);
  }

  .timeline-date.today {
    color: var(--cui-primary);
  }

  .date-marker {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-line, var(--cui-glass-border));
    flex-shrink: 0;
  }

  .timeline-date.today .date-marker {
    background: var(--cui-primary);
  }

  .timeline-entry {
    text-decoration: none;
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-control, 6px);
    margin-left: var(--cui-space-sm);
    min-width: 0;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .calendar-widget.compact .timeline-entry {
    padding: var(--cui-space-xxs) var(--cui-space-xs);
  }

  @media (hover: hover) {
    .timeline-entry:hover {
      background: var(--cui-surface-hover);
    }
  }

  .timeline-entry:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .timeline-entry.has-file {
    background: color-mix(in srgb, var(--cui-success) 6%, transparent);
  }

  .entry-poster {
    flex: none;
    width: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .entry-poster img {
    width: 24px;
    height: 36px;
    object-fit: cover;
    border-radius: var(--cui-radius-sm, 4px);
    outline: 1px solid var(--cui-line, var(--cui-glass-border));
    outline-offset: -1px;
  }

  .poster-monogram {
    width: 24px;
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-surface-2);
    border-radius: var(--cui-radius-sm, 4px);
    font: 700 9px var(--cui-font-mono);
    letter-spacing: 0.02em;
    color: var(--cui-text-tertiary);
  }

  .entry-body {
    flex: 1;
    min-width: 0;
  }

  .entry-series {
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .entry-episode {
    display: flex;
    gap: var(--cui-space-xs);
    align-items: center;
    margin-top: 2px;
    min-width: 0;
  }

  .ep-code {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-primary);
    white-space: nowrap;
  }

  .ep-code.movie-code {
    color: var(--cui-warning);
  }

  .ep-title {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .entry-status {
    flex-shrink: 0;
    display: flex;
  }

  .status-icon {
    display: flex;
  }

  .status-icon.acquired {
    color: var(--cui-success);
  }

  .status-icon.pending {
    color: var(--cui-text-tertiary);
  }

  @media (prefers-reduced-motion: reduce) {
    .u431-sel.visible,
    .h-num,
    .selected .h-num {
      transition: none;
    }
  }
</style>
