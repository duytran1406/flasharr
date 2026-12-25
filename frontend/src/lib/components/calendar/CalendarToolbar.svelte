<!-- Lucian UX/UI Prompt #431 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#431 -->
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
    <div class="view-toggle" role="tablist" aria-label="Calendar view mode">
      <button
        type="button"
        role="tab"
        id="cal-week"
        aria-controls="cal-panel"
        tabindex={viewMode === 'week' ? 0 : -1}
        aria-selected={viewMode === 'week'}
        class:active={viewMode === 'week'}
        onclick={() => onSwitchView('week')}
      >
        <CalendarRange size={15} aria-hidden="true" />
        <span>Week</span>
      </button>
      <button
        type="button"
        role="tab"
        id="cal-month"
        aria-controls="cal-panel"
        tabindex={viewMode === 'month' ? 0 : -1}
        aria-selected={viewMode === 'month'}
        class:active={viewMode === 'month'}
        onclick={() => onSwitchView('month')}
      >
        <CalendarDays size={15} aria-hidden="true" />
        <span>Month</span>
      </button>
    </div>

    <div class="range-controls u431" role="group" aria-label="Calendar range">
      <button
        type="button"
        class="u431-nav"
        onclick={onPrevious}
        aria-label="Previous range"
      >
        <ChevronLeft size={15} aria-hidden="true" />
        <span class="nav-label">Previous</span>
      </button>
      <button type="button" class="today-button u431-nav" onclick={onToday}>Today</button>
      <button
        type="button"
        class="u431-nav"
        onclick={onNext}
        aria-label="Next range"
      >
        <span class="nav-label">Next</span>
        <ChevronRight size={15} aria-hidden="true" />
      </button>
    </div>

    <span class="range-label" aria-live="polite">{rangeLabel}</span>
  </div>

  <div class="cal-toolbar-right">
    {#if loading}
      <span class="cal-status" role="status">Loading calendar…</span>
    {:else}
      <div class="cal-stat">
        <span class="csl">EPISODES</span><span class="csv">{totalEpisodes}</span>
      </div>
      <div class="cal-stat">
        <span class="csl">ACQUIRED</span><span class="csv acquired">{acquiredCount}</span>
      </div>
      <div class="cal-stat">
        <span class="csl">PENDING</span><span class="csv pending"
          >{totalEpisodes - acquiredCount}</span
        >
      </div>
    {/if}
    <button
      type="button"
      class="ics-btn"
      aria-haspopup="dialog"
      onclick={toggleIcsFeed}
    >
      <Rss size={14} aria-hidden="true" />
      <span>Subscribe .ics</span>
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
    <button
      class="cui-icon-button"
      type="button"
      aria-label="Close"
      onclick={() => (icsOpen = false)}
    >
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
      <input
        type="text"
        class="cui-field"
        readonly
        value={icsUrl}
        aria-label="Calendar .ics feed URL"
      />
      <button type="button" class="cui-button" data-variant="primary" onclick={copyIcsUrl}
        ><Copy size={18} aria-hidden="true" /> Copy</button
      >
    </div>
  {/if}
</Modal>

<style>
  .cal-toolbar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.55rem 1rem;
    background: var(--cui-toolbar-bg);
    border-bottom: 1px solid var(--cui-control-border);
    flex-shrink: 0;
    gap: 0.5rem 1rem;
    flex-wrap: wrap;
  }

  .cal-toolbar-left,
  .cal-toolbar-right,
  .view-toggle,
  .range-controls,
  .ics-url-row {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    min-width: 0;
  }

  .cal-toolbar-left,
  .cal-toolbar-right {
    flex-wrap: wrap;
  }

  .view-toggle,
  .range-controls {
    gap: 4px;
  }

  .view-toggle button,
  .range-controls button,
  .ics-btn {
    --cal-edge: var(--cui-control-border);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.4rem;
    min-height: 32px;
    padding: 0 0.7rem;
    background:
      linear-gradient(135deg, var(--cal-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--cal-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-bg);
    background-origin: border-box;
    border: 1px solid var(--cal-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    color: var(--cui-text-secondary);
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    font-family: var(--cui-font-mono);
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      transform 0.35s cubic-bezier(0.34, 1.7, 0.5, 1);
  }

  .view-toggle button.active,
  .today-button {
    --cal-edge: color-mix(in srgb, var(--cui-primary) 42%, transparent);
    background:
      linear-gradient(135deg, var(--cal-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--cal-edge) 0 5.5px, transparent 5.8px),
      color-mix(in srgb, var(--cui-primary) 13%, var(--cui-surface-2));
    background-origin: border-box;
    border-color: var(--cal-edge);
    color: var(--cui-primary);
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 22%, transparent));
  }

  @media (hover: hover) {
    .view-toggle button:hover:not(.active),
    .range-controls button:hover:not(.today-button),
    .ics-btn:hover {
      --cal-edge: var(--cui-line-strong);
      background:
        linear-gradient(135deg, var(--cal-edge) 0 5.5px, transparent 5.8px),
        linear-gradient(315deg, var(--cal-edge) 0 5.5px, transparent 5.8px),
        var(--cui-control-hover);
      background-origin: border-box;
      border-color: var(--cal-edge);
      color: var(--cui-text-primary);
    }
  }

  @media (prefers-reduced-motion: no-preference) {
    .range-controls .u431-nav:active:not(:disabled) {
      transform: scale(0.92);
      transition: transform 0.1s var(--ux-ease);
    }
  }

  .view-toggle button:focus-visible,
  .range-controls button:focus-visible,
  .ics-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .range-label {
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .cal-status {
    font-size: var(--cui-text-xs);
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }

  .cal-stat {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    font-family: var(--cui-font-mono);
  }

  .csl {
    color: var(--cui-text-tertiary);
  }
  .csv {
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }
  .csv.acquired {
    color: var(--cui-success);
  }
  .csv.pending {
    color: var(--cui-warning);
  }

  h2 {
    margin: 0;
    font: 700 var(--cui-text-xl) var(--cui-font-heading);
    letter-spacing: -0.01em;
  }
  p {
    margin: 0 0 var(--cui-space-md);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }
  input {
    min-width: 0;
    flex: 1;
    font: var(--cui-text-sm) var(--cui-font-mono);
  }

  @container calendar (width < 768px) {
    .cal-toolbar {
      align-items: stretch;
      padding: 0.75rem;
    }
    .cal-toolbar-left {
      width: 100%;
      flex-wrap: wrap;
      gap: 0.5rem;
    }
    .range-controls .nav-label {
      display: none;
    }
    .range-controls button {
      padding: 0 0.55rem;
    }
    .range-label {
      flex-basis: 100%;
    }
    .cal-toolbar-right {
      width: 100%;
      justify-content: space-between;
    }
  }
  @container calendar (width < 450px) {
    .view-toggle :global(svg) {
      display: none;
    }
    .cal-stat {
      font-size: 0.62rem;
    }
  }
  @media (pointer: coarse) {
    .view-toggle button,
    .range-controls button,
    .ics-btn {
      min-height: var(--cui-touch-min);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .view-toggle button,
    .range-controls button,
    .ics-btn {
      transition: none;
    }
  }
</style>
