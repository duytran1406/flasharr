<script lang="ts">
  import { resolve } from '$app/paths';
  import { SvelteMap } from 'svelte/reactivity';
  import { home } from '$lib/stores/home.svelte';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';

  let state = $derived(home.calendar);
  let items = $derived(state.items);

  interface GroupedDay {
    label: string;
    isToday: boolean;
    items: LibraryItemDto[];
  }

  let grouped = $derived.by((): GroupedDay[] => {
    const groups = new SvelteMap<string, LibraryItemDto[]>();
    const today = new Date().toDateString();

    for (const item of items) {
      if (!item.air_date) continue;
      const d = new Date(Number(item.air_date));
      const key = d.toLocaleDateString('en-US', {
        weekday: 'short',
        month: 'short',
        day: 'numeric',
      });
      const existing = groups.get(key);
      if (existing) {
        existing.push(item);
      } else {
        groups.set(key, [item]);
      }
    }

    const result: GroupedDay[] = [];
    for (const [label, dayItems] of groups) {
      const firstDate = dayItems[0]?.air_date
        ? new Date(Number(dayItems[0].air_date)).toDateString()
        : '';
      result.push({
        label,
        isToday: firstDate === today,
        items: dayItems,
      });
    }
    return result;
  });

  function relativeLabel(g: GroupedDay): string {
    if (g.isToday) return 'TODAY';
    return g.label.toUpperCase();
  }
</script>

<div class="drawer-card premium-card">
  <div class="card-header-premium">
    <span class="material-icons">calendar_month</span>
    <span class="label-text">UPCOMING SCHEDULE</span>
    <a href={resolve('/calendar')} class="view-link-premium">
      <span class="material-icons">arrow_forward</span>
    </a>
  </div>
  <div class="card-body-premium">
    {#if state.loading}
      <div class="calendar-loading">
        <div class="pulse-ring"></div>
        <span>SCANNING SCHEDULE...</span>
      </div>
    {:else if grouped.length === 0}
      <div class="calendar-empty">
        <span class="material-icons">event_available</span>
        <p>NO UPCOMING EPISODES</p>
      </div>
    {:else}
      <div class="calendar-timeline">
        {#each grouped as group (group.label)}
          <div class="timeline-group">
            <div class="timeline-date" class:today={group.isToday}>
              <div class="date-marker"></div>
              <span>{relativeLabel(group)}</span>
            </div>
            {#each group.items as item (item.library_id)}
              <div class="timeline-entry" class:has-file={item.has_file}>
                <div class="entry-accent"></div>
                <div class="entry-body">
                  <div class="entry-title">{item.title}</div>
                  <div class="entry-meta">
                    <span class="meta-library">{item.library.toUpperCase()}</span>
                    {#if item.year}
                      <span class="meta-year">{item.year}</span>
                    {/if}
                  </div>
                </div>
                <div class="entry-status">
                  {#if item.has_file}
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
</div>

<style>
  .drawer-card {
    display: flex;
    flex-direction: column;
    border-radius: var(--cui-radius-md, 12px);
    overflow: hidden;
    min-height: 0;
  }

  .premium-card {
    background: var(--cui-glass, rgba(8, 10, 15, 0.8));
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid var(--cui-glass-border, rgba(255, 255, 255, 0.08));
    border-left: 1px solid var(--card-accent, var(--cui-primary));
    border-radius: var(--cui-radius-md, 12px);
    position: relative;
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    min-height: 0;
    box-shadow: var(--cui-shadow-glass, 0 4px 24px rgba(0, 0, 0, 0.4));
  }

  :global(.card-header-premium) {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin-bottom: 1.25rem;
    padding: 0 0.5rem;
    flex-shrink: 0;
  }

  :global(.card-header-premium .material-icons) {
    font-size: 1.1rem;
    color: var(--cui-text-secondary);
    opacity: 0.8;
  }

  :global(.card-header-premium .label-text) {
    font-size: 0.65rem;
    font-weight: 900;
    letter-spacing: 0.2rem;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono, monospace);
  }

  :global(.view-link-premium) {
    margin-left: auto;
    color: var(--cui-text-secondary);
    text-decoration: none;
    transition: color 0.2s;
    display: flex;
    align-items: center;
  }

  :global(.view-link-premium:hover) {
    color: var(--cui-primary);
  }

  :global(.card-body-premium) {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
  }

  .calendar-loading,
  .calendar-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    padding: 2rem;
    color: var(--cui-text-secondary);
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
    border-top-color: var(--cui-primary);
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
    color: var(--cui-text-secondary);
    padding: 4px 0;
    margin-top: 4px;
  }

  .timeline-date.today {
    color: var(--cui-primary);
  }

  .date-marker {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-surface-active);
    flex-shrink: 0;
  }

  .timeline-date.today .date-marker {
    background: var(--cui-primary);
    box-shadow: 0 0 8px var(--cui-primary);
  }

  .timeline-entry {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.75rem;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: 3px;
    margin-left: 12px;
    transition: all 0.2s;
  }

  .timeline-entry:hover {
    background: color-mix(in srgb, var(--cui-primary) 3%, transparent);
    border-color: color-mix(in srgb, var(--cui-primary) 15%, transparent);
  }

  .timeline-entry.has-file {
    border-left: 2px solid color-mix(in srgb, var(--cui-secondary) 40%, transparent);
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

  .entry-title {
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .entry-meta {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    margin-top: 2px;
  }

  .meta-library {
    font-family: var(--cui-font-mono, monospace);
    font-size: 0.55rem;
    font-weight: 800;
    color: var(--cui-primary);
    opacity: 0.8;
  }

  .meta-year {
    font-size: 0.6rem;
    color: var(--cui-text-secondary);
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
    color: var(--cui-text-secondary);
    opacity: 0.4;
  }

  :global(.card-body-premium::-webkit-scrollbar) {
    width: 3px;
  }

  :global(.card-body-premium::-webkit-scrollbar-track) {
    background: transparent;
  }

  :global(.card-body-premium::-webkit-scrollbar-thumb) {
    background: var(--cui-surface-active);
    border-radius: 2px;
  }
</style>
