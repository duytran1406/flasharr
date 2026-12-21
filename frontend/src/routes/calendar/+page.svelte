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
    return `${rangeStart.toLocaleDateString('en-US', format)} - ${rangeEnd.toLocaleDateString('en-US', format)}`;
  });

  async function loadCalendar() {
    loading = true;
    error = null;
    try {
      entries = await fetchCalendar(rangeDays, rangeStart);
    } catch (e) {
      console.error('Failed to load calendar:', e);
      error = 'Could not refresh the calendar.';
    } finally {
      loading = false;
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
    viewMode = mode;
    loadCalendar();
  }

  function shiftRange(direction: -1 | 1) {
    rangeStart = addDays(rangeStart, direction * rangeDays);
    loadCalendar();
  }

  function goToToday() {
    rangeStart = startOfDay(new Date());
    loadCalendar();
  }
</script>

<svelte:head>
  <title>Calendar - Flasharr</title>
</svelte:head>

<div class="calendar-page">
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

  {#if !hasSonarr && !loading}
    <div class="cal-empty-panel">
      <CalendarDays size={36} color="var(--cui-primary)" aria-hidden="true" />
      <h2>Track upcoming episodes</h2>
      <p>
        Set up a series root folder or add monitored series from Discover to see air dates here.
      </p>
      <div class="empty-actions">
        <Button href={resolve('/arr/settings')} variant="primary" size="sm">
          <FolderCog size={16} aria-hidden="true" />
          Configure Series Roots
        </Button>
        <Button href={resolve('/discover')} variant="ghost" size="sm">
          <Compass size={16} aria-hidden="true" />
          Discover Series
        </Button>
      </div>
    </div>
  {:else if error && entries.length === 0}
    <ErrorState title="Calendar unavailable" message={error} showRetry onRetry={loadCalendar} />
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

<style>
  .calendar-page {
    display: flex;
    flex-direction: column;
    flex: none;
    container: calendar / inline-size;
  }

  .cal-empty-panel {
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
    font-size: var(--cui-text-lg);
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
