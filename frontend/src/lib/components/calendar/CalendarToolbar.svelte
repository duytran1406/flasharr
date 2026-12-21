<script lang="ts">
  import {
    CalendarDays,
    CalendarRange,
    ChevronLeft,
    ChevronRight,
    Copy,
    Rss,
    X,
  } from 'lucide-svelte';
  import { Modal } from '@media-set/core-ui';
  import { fetchCalendarFeedToken } from '$lib/api/p0';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';

  interface Props {
    loading: boolean;
    viewMode: 'week' | 'month';
    totalEpisodes: number;
    acquiredCount: number;
    rangeLabel: string;
    onSwitchView: (mode: 'week' | 'month') => void;
    onPrevious: () => void;
    onToday: () => void;
    onNext: () => void;
  }

  let {
    loading,
    viewMode,
    totalEpisodes,
    acquiredCount,
    rangeLabel,
    onSwitchView,
    onPrevious,
    onToday,
    onNext,
  }: Props = $props();

  let icsOpen = $state(false);
  let icsLoading = $state(false);
  let icsUrl = $state('');

  async function toggleIcsFeed() {
    if (icsOpen) {
      icsOpen = false;
      return;
    }
    icsOpen = true;
    if (icsUrl || icsLoading) return;
    icsLoading = true;
    try {
      const res = await fetchCalendarFeedToken();
      const origin = typeof window !== 'undefined' ? window.location.origin : '';
      icsUrl = `${origin}${res.ics_path}`;
    } catch {
      toasts.error('Could not generate scoped .ics calendar feed token.');
      icsOpen = false;
    } finally {
      icsLoading = false;
    }
  }

  async function copyIcsUrl() {
    if (!icsUrl) return;
    if (!(await copyToClipboard(icsUrl))) {
      toasts.error('Could not copy the feed URL. Select and copy it manually.');
      return;
    }
    toasts.success('Calendar .ics feed URL copied to clipboard.');
  }
</script>

<div class="cal-toolbar">
  <div class="cal-toolbar-left">
    <div class="view-toggle" role="group" aria-label="Calendar view mode">
      <button
        type="button"
        class:active={viewMode === 'week'}
        aria-pressed={viewMode === 'week'}
        onclick={() => onSwitchView('week')}
      >
        <CalendarRange size={18} aria-hidden="true" />
        <span>Week</span>
      </button>
      <button
        type="button"
        class:active={viewMode === 'month'}
        aria-pressed={viewMode === 'month'}
        onclick={() => onSwitchView('month')}
      >
        <CalendarDays size={18} aria-hidden="true" />
        <span>Month</span>
      </button>
    </div>

    <div class="range-controls" role="group" aria-label="Calendar range">
      <button type="button" onclick={onPrevious} aria-label="Previous range">
        <ChevronLeft size={18} aria-hidden="true" />
        <span>Previous</span>
      </button>
      <button type="button" class="today-button" onclick={onToday}>Today</button>
      <button type="button" onclick={onNext} aria-label="Next range">
        <span>Next</span>
        <ChevronRight size={18} aria-hidden="true" />
      </button>
    </div>

    <span class="range-label" aria-live="polite">{rangeLabel}</span>
  </div>

  <div class="cal-toolbar-right">
    {#if loading}
      <span role="status">Loading calendar…</span>
    {:else}
      <span>Episodes <strong>{totalEpisodes}</strong></span>
      <span>Acquired <strong class="acquired">{acquiredCount}</strong></span>
      <span>Pending <strong class="pending">{totalEpisodes - acquiredCount}</strong></span>
    {/if}
    <button type="button" class="ics-btn" aria-haspopup="dialog" onclick={toggleIcsFeed}>
      <Rss size={16} aria-hidden="true" /> Subscribe .ics
    </button>
  </div>
</div>

<Modal
  open={icsOpen}
  onClose={() => (icsOpen = false)}
  ariaLabel="iCalendar subscription URL"
  maxWidth="440px"
>
  {#snippet header()}
    <h2>Subscribe to calendar</h2>
    <button type="button" aria-label="Close" onclick={() => (icsOpen = false)}>
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}
  <p>
    Paste this private, read-only feed URL into Apple Calendar, Google Calendar or Outlook. Anyone
    with the URL can read the schedule.
  </p>
  {#if icsLoading}
    <span role="status">Preparing feed URL…</span>
  {:else}
    <div class="ics-url-row">
      <input type="text" readonly value={icsUrl} aria-label="Calendar .ics feed URL" />
      <button type="button" class="ics-copy" onclick={copyIcsUrl}
        ><Copy size={16} aria-hidden="true" /> Copy</button
      >
    </div>
  {/if}
</Modal>

<style>
  .cal-toolbar,
  .cal-toolbar-left,
  .cal-toolbar-right,
  .range-controls,
  .view-toggle,
  .ics-url-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs) var(--cui-space-md);
    flex-wrap: wrap;
    min-width: 0;
  }
  .cal-toolbar {
    justify-content: space-between;
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-bottom: 1px solid var(--cui-glass-border);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .range-controls,
  .view-toggle {
    gap: 0;
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-2);
  }
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xxs);
    min-height: 36px;
    padding: 0 var(--cui-space-xs);
    border-radius: var(--cui-radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs) var(--cui-font-body);
    cursor: pointer;
  }
  button.active,
  .ics-copy {
    background: var(--cui-surface-active);
    color: var(--cui-primary);
  }
  .today-button,
  strong {
    color: var(--cui-text-primary);
  }
  .ics-btn {
    border-color: var(--cui-glass-border);
    color: var(--cui-primary);
  }
  strong {
    font-family: var(--cui-font-mono);
    margin-inline-start: var(--cui-space-xxs);
  }
  .acquired {
    color: var(--cui-secondary);
  }
  .pending {
    color: var(--cui-warning);
  }
  .range-label {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  h2 {
    margin: 0;
    font: 600 var(--cui-text-lg) var(--cui-font-heading);
  }
  p {
    margin: 0 0 var(--cui-space-md);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }
  .ics-url-row {
    gap: var(--cui-space-xs);
  }
  input {
    min-width: 0;
    flex: 1;
    padding: var(--cui-space-xs);
    font: var(--cui-text-base) var(--cui-font-mono);
    color: var(--cui-text-primary);
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-glass-border-active);
    border-radius: var(--cui-radius-sm);
  }
  button:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  @media (hover: hover) {
    button:hover {
      background: var(--cui-surface-hover);
      color: var(--cui-text-primary);
    }
  }
  @media (pointer: coarse), (max-width: 768px) {
    button {
      min-height: var(--cui-touch-min);
      min-width: var(--cui-touch-min);
    }
  }
  @container calendar (width < 768px) {
    .cal-toolbar {
      padding: var(--cui-space-sm);
    }
    .cal-toolbar-left,
    .cal-toolbar-right {
      width: 100%;
      justify-content: space-between;
      gap: var(--cui-space-xs);
    }
    .range-label {
      flex-basis: 100%;
    }
    .range-controls button:not(.today-button) span {
      display: none;
    }
    .range-controls button {
      padding: 0 var(--cui-space-xxs);
    }
  }
  @container calendar (width < 350px) {
    .cal-toolbar-left {
      justify-content: center;
    }
    .range-label {
      text-align: center;
    }
  }
</style>
