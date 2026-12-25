<!-- Lucian UX/UI Prompt #431 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#431 -->
<script lang="ts">
  import { CalendarDays, Compass, FolderCog } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Button, ErrorState } from '@media-set/core-ui';
  import { fetchCalendar, type CalendarEntry } from '$lib/stores/arr';
  import { sonarrConfigured as hasSonarrConfig } from '$lib/stores/system';
  import CalendarToolbar from '$lib/components/calendar/CalendarToolbar.svelte';
  import CalendarGrid from '$lib/components/calendar/CalendarGrid.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  type ViewMode = 'week' | 'month';

  let viewMode = $state<ViewMode>('week');
  let slide = $state(0);
  let request = 0;
  let entries = $state<CalendarEntry[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  let hasSonarr = $derived($hasSonarrConfig);

  onMount(async () => {
    pageHeader.set({
      kind: 'title',
      icon: 'calendar_month',
      title: 'Calendar',
      accent: 'var(--cui-primary)',
    });

    if (hasSonarr) {
      await loadCalendar();
    } else {
      loading = false;
    }
  });

  function startOfDay(date: Date): Date {
    return new Date(date.getFullYear(), date.getMonth(), date.getDate(), 0, 0, 0, 0);
  }

  function addDays(date: Date, offsetDays: number): Date {
    return new Date(date.getFullYear(), date.getMonth(), date.getDate() + offsetDays, 0, 0, 0, 0);
  }

  function toDateKey(date: Date): string {
    const y = date.getFullYear();
    const m = String(date.getMonth() + 1).padStart(2, '0');
    const d = String(date.getDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
  }

  // First day of the visible range (week view: 7 days, month view: 30 days)
  let rangeStart = $state(startOfDay(new Date()));
  const rangeDays = $derived(viewMode === 'week' ? 7 : 30);
  const rangeLabel = $derived.by(() => {
    const rangeEnd = addDays(rangeStart, rangeDays - 1);
    const format: Intl.DateTimeFormatOptions = {
      month: 'short',
      day: 'numeric',
      year: 'numeric',
    };
    return `${rangeStart.toLocaleDateString('en-US', format)} – ${rangeEnd.toLocaleDateString('en-US', format)}`;
  });

  async function loadCalendar() {
    const id = ++request;
    loading = true;
    error = null;
    try {
      const results = await fetchCalendar(rangeDays, rangeStart);
      if (id === request) entries = results;
    } catch (e) {
      if (id !== request) return;
      console.error('Failed to load calendar:', e);
      error = 'Could not refresh the calendar. Check Sonarr in Settings, then retry.';
    } finally {
      if (id === request) loading = false;
    }
  }

  // Group entries by date string, one bucket per day in the visible range
  let groupedByDate = $derived.by(() => {
    const groups: Record<string, CalendarEntry[]> = {};

    for (let i = 0; i < rangeDays; i++) {
      groups[toDateKey(addDays(rangeStart, i))] = [];
    }

    for (const entry of entries) {
      if (!entry.airDateUtc) continue;
      const key = entry.airDateUtc.split('T')[0];
      if (groups[key]) groups[key].push(entry);
    }

    return groups;
  });

  function formatDayOfWeek(dateStr: string): string {
    return new Date(dateStr + 'T00:00:00').toLocaleDateString('en-US', {
      weekday: 'short',
    });
  }

  function formatDayNum(dateStr: string): string {
    return new Date(dateStr + 'T00:00:00').getDate().toString();
  }

  function isToday(dateStr: string): boolean {
    return new Date(dateStr + 'T00:00:00').toDateString() === new Date().toDateString();
  }

  function isPast(dateStr: string): boolean {
    const d = new Date(dateStr + 'T00:00:00');
    const today = startOfDay(new Date());
    return d < today;
  }

  function formatEpCode(s: number, e: number): string {
    if (s <= 0 && e <= 0) return 'MOVIE';
    return `S${String(s).padStart(2, '0')}E${String(e).padStart(2, '0')}`;
  }

  function totalEpisodes(): number {
    return entries.length;
  }

  function acquiredCount(): number {
    return entries.filter((e) => e.hasFile).length;
  }

  function switchView(mode: ViewMode) {
    if (mode === viewMode) return;
    slide = 0;
    viewMode = mode;
    loadCalendar();
  }

  function shiftRange(direction: -1 | 1) {
    slide = direction;
    rangeStart = addDays(rangeStart, direction * rangeDays);
    loadCalendar();
  }

  function goToToday() {
    const today = startOfDay(new Date());
    slide = Math.sign(today.getTime() - rangeStart.getTime());
    rangeStart = today;
    loadCalendar();
  }
</script>

<svelte:head>
  <title>Calendar - Flasharr</title>
</svelte:head>

<div class="calendar-page">
  <section class="calendar-surface bento-card" aria-label="Release schedule">
    <CalendarToolbar
      {viewMode}
      {loading}
      totalEpisodes={totalEpisodes()}
      acquiredCount={acquiredCount()}
      {rangeLabel}
      onSwitchView={switchView}
      onPrevious={() => shiftRange(-1)}
      onToday={goToToday}
      onNext={() => shiftRange(1)}
    />

    {#key rangeStart}
      <div
        id="cal-panel"
        role="tabpanel"
        tabindex="0"
        aria-labelledby={`cal-${viewMode}`}
        class="u431-g"
        class:forward={slide > 0}
        class:backward={slide < 0}
      >
        {#if !hasSonarr && !loading}
          <div class="cal-empty-panel">
            <CalendarDays size={36} color="var(--cui-primary)" aria-hidden="true" />
            <h2>Track upcoming episodes</h2>
            <p>
              Set up a series root folder or add monitored series from Discover to see air dates
              here.
            </p>
            <div class="empty-actions">
              <Button href={resolve('/arr/settings')} variant="primary" size="sm">
                <FolderCog size={16} aria-hidden="true" />
                Configure series roots
              </Button>
              <Button href={resolve('/discover')} variant="ghost" size="sm">
                <Compass size={16} aria-hidden="true" />
                Discover series
              </Button>
            </div>
          </div>
        {:else if error && entries.length === 0}
          <ErrorState
            title="Calendar unavailable"
            message={error}
            showRetry
            onRetry={loadCalendar}
          />
        {:else}
          {#if error}
            <ErrorState
              title="Calendar refresh failed"
              message={error}
              showRetry
              onRetry={loadCalendar}
            />
          {/if}
          <CalendarGrid
            {loading}
            {viewMode}
            {groupedByDate}
            {formatDayOfWeek}
            {formatDayNum}
            {isToday}
            {isPast}
            {formatEpCode}
          />
        {/if}
      </div>
    {/key}
  </section>
</div>

<style>
  .calendar-page {
    height: 100%;
    min-height: 0;
    padding: var(--cui-space-sm) var(--cui-screen-margin);
    container: calendar / inline-size;
  }
  .calendar-surface,
  .u431-g {
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-height: 0;
  }
  .u431-g:focus-visible {
    outline-offset: -3px;
  }
  @media (prefers-reduced-motion: no-preference) {
    .u431-g.forward,
    .u431-g.backward {
      animation: reveal-range 0.42s cubic-bezier(0.25, 1, 0.4, 1);
    }
    .u431-g.backward {
      --slide: -44px;
    }
    @keyframes reveal-range {
      from {
        opacity: 0;
        transform: translateX(var(--slide, 44px));
      }
    }
  }
  @media (max-height: 540px) {
    .calendar-page {
      min-height: 500px;
    }
  }

  .cal-empty-panel {
    flex: 1;
    overflow: auto;
    justify-content: safe center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xxl) var(--cui-space-md);
    text-align: center;
  }

  .cal-empty-panel h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--cui-text-primary);
  }

  .cal-empty-panel p {
    margin: 0;
    max-width: 56ch;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }

  .empty-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
  }
</style>
