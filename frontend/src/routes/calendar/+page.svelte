<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteDate } from 'svelte/reactivity';
  import { ErrorState } from '@media-set/core-ui';
  import { library } from '$lib/stores/library.svelte';
  import CalendarToolbar from '$lib/components/calendar/CalendarToolbar.svelte';
  import CalendarGrid from '$lib/components/calendar/CalendarGrid.svelte';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';

  type ViewMode = 'week' | 'month';

  let viewMode = $state<ViewMode>('week');

  // First day of the visible range
  let rangeStart = $state(startOfDay(new SvelteDate()));
  const rangeDays = $derived(viewMode === 'week' ? 7 : 30);

  const rangeLabel = $derived.by(() => {
    const rangeEnd = new SvelteDate(rangeStart);
    rangeEnd.setDate(rangeEnd.getDate() + rangeDays - 1);
    const format: Intl.DateTimeFormatOptions = {
      month: 'short',
      day: 'numeric',
      year: 'numeric',
    };
    return `${rangeStart.toLocaleDateString('en-US', format)} – ${rangeEnd.toLocaleDateString('en-US', format)}`;
  });

  onMount(() => {
    library.start();
    void loadCalendar();
  });

  function startOfDay(date: SvelteDate): SvelteDate {
    const d = new SvelteDate(date);
    d.setHours(0, 0, 0, 0);
    return d;
  }

  function toDateKey(date: SvelteDate | Date): string {
    return date.toISOString().split('T')[0];
  }

  function toStartParam(date: SvelteDate): string {
    return date.toISOString().split('T')[0];
  }

  function toEndParam(date: SvelteDate): string {
    const end = new SvelteDate(date);
    end.setDate(end.getDate() + rangeDays - 1);
    return end.toISOString().split('T')[0];
  }

  async function loadCalendar() {
    await library.loadCalendar(
      toStartParam(rangeStart),
      toEndParam(rangeStart),
    );
  }

  // Group items by date string, one bucket per day in the visible range
  const groupedByDate = $derived.by(() => {
    const groups: Record<string, LibraryItemDto[]> = {};

    for (let i = 0; i < rangeDays; i++) {
      const d = new SvelteDate(rangeStart);
      d.setDate(d.getDate() + i);
      groups[toDateKey(d)] = [];
    }

    for (const item of library.calendar) {
      if (item.air_date == null) continue;
      const d = new SvelteDate(Number(item.air_date));
      const key = d.toISOString().split('T')[0];
      if (groups[key]) groups[key].push(item);
    }

    return groups;
  });

  function formatDayOfWeek(dateStr: string): string {
    return new SvelteDate(dateStr + 'T00:00:00').toLocaleDateString('en-US', {
      weekday: 'short',
    });
  }

  function formatDayNum(dateStr: string): string {
    return new SvelteDate(dateStr + 'T00:00:00').getDate().toString();
  }

  function isToday(dateStr: string): boolean {
    return (
      new SvelteDate(dateStr + 'T00:00:00').toDateString() ===
      new SvelteDate().toDateString()
    );
  }

  function isPast(dateStr: string): boolean {
    const d = new Date(dateStr + 'T00:00:00');
    const today = new SvelteDate();
    today.setHours(0, 0, 0, 0);
    return d < today;
  }

  const totalItems = $derived(library.calendar.length);
  const acquiredCount = $derived(
    library.calendar.filter((item) => item.has_file).length,
  );

  // Determine disconnected state: 503 from the backend
  const isDisconnected = $derived(
    library.loaded && library.disconnected,
  );

  function switchView(mode: ViewMode) {
    viewMode = mode;
    void loadCalendar();
  }

  function shiftRange(direction: -1 | 1) {
    const next = new SvelteDate(rangeStart);
    next.setDate(next.getDate() + direction * rangeDays);
    rangeStart = next;
    void loadCalendar();
  }

  function goToToday() {
    rangeStart = startOfDay(new SvelteDate());
    void loadCalendar();
  }
</script>

<svelte:head>
  <title>Calendar - Flasharr</title>
</svelte:head>

<div class="calendar-page">
  <CalendarToolbar
    {viewMode}
    totalEpisodes={totalItems}
    {acquiredCount}
    {rangeLabel}
    onSwitchView={switchView}
    onPrevious={() => shiftRange(-1)}
    onToday={goToToday}
    onNext={() => shiftRange(1)}
  />

  {#if library.loading && !library.loaded}
    <div class="cal-loading">
      <div class="pulse-ring"></div>
      <span>Loading calendar...</span>
    </div>
  {:else if isDisconnected}
    <div class="cal-loading">
      <span class="material-icons disconnect-icon">link_off</span>
      <span>SONARR / RADARR NOT CONNECTED</span>
    </div>
  {:else if library.error && library.calendar.length === 0}
    <ErrorState
      title="Calendar unavailable"
      message={library.error}
      showRetry
      onRetry={loadCalendar}
    />
  {:else}
    {#if library.error}
      <ErrorState
        title="Calendar refresh failed"
        message={library.error}
        showRetry
        onRetry={loadCalendar}
      />
    {/if}
    <CalendarGrid
      {viewMode}
      {groupedByDate}
      {formatDayOfWeek}
      {formatDayNum}
      {isToday}
      {isPast}
    />
  {/if}
</div>

<style>
  .calendar-page {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
  }

  .cal-loading {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-md);
    padding: var(--cui-space-xxl, 3rem);
    color: var(--cui-text-tertiary, #6b7280);
    flex: 1;
  }

  .cal-loading span {
    font-size: var(--cui-text-xs, 0.65rem);
    font-weight: 800;
    letter-spacing: 0.15em;
    opacity: 0.5;
  }

  .disconnect-icon {
    font-size: 48px;
    opacity: 0.15;
  }

  .pulse-ring {
    width: 28px;
    height: 28px;
    border: 2px solid
      color-mix(in srgb, var(--cui-secondary, #34d399) 30%, transparent);
    border-top-color: var(--cui-secondary, #34d399);
    border-radius: var(--cui-radius-full, 999px);
    animation: spin var(--cui-duration-slow, 1s) linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (max-width: 768px) {
    .calendar-page {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height, 56px) +
        var(--cui-mobile-safe-area-bottom, 0px)
      );
      box-sizing: border-box;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse-ring {
      animation: none;
    }
  }
</style>
