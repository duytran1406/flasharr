<script lang="ts">
  import { untrack } from 'svelte';
  import { SvelteDate } from 'svelte/reactivity';
  import { fetchCalendar, type CalendarEntry } from '$lib/stores/arr';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    compact?: boolean;
    enabled?: boolean;
  }

  let { compact = false, enabled = true }: Props = $props();

  let entries = $state<CalendarEntry[]>([]);
  let loading = $state(true);

  $effect(() => {
    if (enabled) {
      untrack(async () => {
        try {
          const calendar = await fetchCalendar(14);
          entries = calendar.sort(
            (a, b) =>
              new Date(a.airDateUtc || '').getTime() - new Date(b.airDateUtc || '').getTime(),
          );
        } catch (e: unknown) {
          console.error('Failed to load Calendar:', e);
          const message = e instanceof Error ? e.message : String(e);
          toasts.error(`Calendar Error: ${message}`);
        } finally {
          loading = false;
        }
      });
    } else {
      loading = false;
    }
  });

  // Group entries by date
  let groupedByDate = $derived(() => {
    const groups: Record<string, CalendarEntry[]> = {};
    for (const entry of entries) {
      const date = entry.airDateUtc
        ? new Date(entry.airDateUtc).toLocaleDateString('en-US', {
            weekday: 'short',
            month: 'short',
            day: 'numeric',
          })
        : 'Unknown';
      if (!groups[date]) groups[date] = [];
      groups[date].push(entry);
    }
    return groups;
  });

  function formatEpCode(s: number, e: number): string {
    return `S${String(s).padStart(2, '0')}E${String(e).padStart(2, '0')}`;
  }

  function isToday(dateStr?: string): boolean {
    if (!dateStr) return false;
    const d = new Date(dateStr);
    const today = new Date();
    return d.toDateString() === today.toDateString();
  }

  function isTomorrow(dateStr?: string): boolean {
    if (!dateStr) return false;
    const d = new Date(dateStr);
    const tomorrow = new SvelteDate();
    tomorrow.setDate(tomorrow.getDate() + 1);
    return d.toDateString() === tomorrow.toDateString();
  }

  function relativeLabel(dateStr: string): string {
    // Extract the first entry date for comparison
    const firstEntry = entries.find((e) => {
      const d = e.airDateUtc
        ? new Date(e.airDateUtc).toLocaleDateString('en-US', {
            weekday: 'short',
            month: 'short',
            day: 'numeric',
          })
        : '';
      return d === dateStr;
    });
    if (firstEntry?.airDateUtc) {
      if (isToday(firstEntry.airDateUtc)) return 'TODAY';
      if (isTomorrow(firstEntry.airDateUtc)) return 'TOMORROW';
    }
    return dateStr.toUpperCase();
  }
</script>

<div class="calendar-widget" class:compact>
  {#if loading}
    <div class="calendar-loading">
      <div class="pulse-ring"></div>
      <span>SCANNING SCHEDULE...</span>
    </div>
  {:else if entries.length === 0 && !enabled}
    <div class="calendar-empty">
      <span class="material-icons">event_note</span>
      <p>EMBEDDED SERIES SCHEDULE READY</p>
    </div>
  {:else if entries.length === 0}
    <div class="calendar-empty">
      <span class="material-icons">event_available</span>
      <p>NO UPCOMING EPISODES</p>
    </div>
  {:else}
    <div class="calendar-timeline">
      {#each Object.entries(groupedByDate()) as [date, items] (date)}
        <div class="timeline-group">
          <div
            class="timeline-date"
            class:today={items[0]?.airDateUtc && isToday(items[0].airDateUtc)}
          >
            <div class="date-marker"></div>
            <span>{relativeLabel(date)}</span>
          </div>
          {#each items as entry, idx (`${entry.id ?? entry.episodeNumber}-${idx}`)}
            <div class="timeline-entry" class:has-file={entry.hasFile}>
              <div class="entry-accent"></div>
              <div class="entry-body">
                <div class="entry-series">
                  {entry.series?.title || 'Unknown Series'}
                </div>
                <div class="entry-episode">
                  <span class="ep-code"
                    >{formatEpCode(entry.seasonNumber, entry.episodeNumber)}</span
                  >
                  <span class="ep-title">{entry.title || ''}</span>
                </div>
              </div>
              <div class="entry-status">
                {#if entry.hasFile}
                  <span class="material-icons status-icon acquired">check_circle</span>
                {:else}
                  <span class="material-icons status-icon pending">schedule</span>
                {/if}
              </div>
            </div>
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
    min-height: 0;
  }

  .calendar-loading,
  .calendar-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    padding: 2rem;
    color: var(--text-muted);
    flex: 1;
  }

  .calendar-empty .material-icons {
    font-size: 36px;
    opacity: 0.25;
  }

  .calendar-empty p,
  .calendar-loading span {
    font-size: 0.6rem;
    font-weight: 800;
    letter-spacing: 0.15em;
    opacity: 0.5;
  }

  .pulse-ring {
    width: 24px;
    height: 24px;
    border: 2px solid color-mix(in srgb, var(--cui-primary) 30%, transparent);
    border-top-color: var(--color-primary);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .calendar-timeline {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .timeline-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .timeline-date {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.55rem;
    font-weight: 900;
    letter-spacing: 0.15em;
    color: var(--text-muted);
    padding: 4px 0;
    margin-top: 4px;
  }

  .timeline-date.today {
    color: var(--color-primary);
  }

  .date-marker {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-surface-active);
    flex-shrink: 0;
  }

  .timeline-date.today .date-marker {
    background: var(--color-primary);
    box-shadow: 0 0 8px var(--color-primary);
  }

  .timeline-entry {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.75rem;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    margin-left: 12px;
    min-width: 0;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .timeline-entry:hover {
    background: color-mix(in srgb, var(--cui-primary) 4%, transparent);
    border-color: color-mix(in srgb, var(--cui-primary) 18%, var(--cui-glass-border));
  }

  .timeline-entry.has-file {
    background: color-mix(in srgb, var(--cui-secondary) 5%, var(--cui-surface-hover));
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
  }

  .entry-accent {
    width: 2px;
    height: 24px;
    background: var(--cui-surface-active);
    border-radius: 2px;
    flex-shrink: 0;
  }

  .timeline-entry.has-file .entry-accent {
    background: color-mix(in srgb, var(--cui-secondary) 40%, transparent);
  }

  .entry-body {
    flex: 1;
    min-width: 0;
  }

  .entry-series {
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .entry-episode {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    margin-top: 2px;
  }

  .ep-code {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.6rem;
    font-weight: 800;
    color: var(--cui-primary);
    opacity: 0.85;
  }

  .ep-title {
    font-size: 0.6rem;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .entry-status {
    flex-shrink: 0;
  }

  .status-icon {
    font-size: 16px;
  }

  .status-icon.acquired {
    color: var(--cui-secondary);
    opacity: 0.7;
  }

  .status-icon.pending {
    color: var(--text-muted);
    opacity: 0.4;
  }

  /* Scrollbar */
  .calendar-widget::-webkit-scrollbar {
    width: 3px;
  }
  .calendar-widget::-webkit-scrollbar-track {
    background: transparent;
  }
  .calendar-widget::-webkit-scrollbar-thumb {
    background: var(--cui-surface-active);
    border-radius: 2px;
  }
</style>
