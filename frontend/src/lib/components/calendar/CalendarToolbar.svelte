<script lang="ts">
  import { fetchCalendarFeedToken } from '$lib/api/p0';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';

  interface Props {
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
    if (icsUrl) return;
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
    await copyToClipboard(icsUrl);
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
        <span class="material-icons" aria-hidden="true">view_week</span>
        <span>Week</span>
      </button>
      <button
        type="button"
        class:active={viewMode === 'month'}
        aria-pressed={viewMode === 'month'}
        onclick={() => onSwitchView('month')}
      >
        <span class="material-icons" aria-hidden="true">calendar_view_month</span>
        <span>Month</span>
      </button>
    </div>

    <div class="range-controls" role="group" aria-label="Calendar range">
      <button type="button" onclick={onPrevious} aria-label="Previous range">
        <span class="material-icons" aria-hidden="true">chevron_left</span>
        <span>Previous</span>
      </button>
      <button type="button" class="today-button" onclick={onToday}>Today</button>
      <button type="button" onclick={onNext} aria-label="Next range">
        <span>Next</span>
        <span class="material-icons" aria-hidden="true">chevron_right</span>
      </button>
    </div>

    <span class="range-label" aria-live="polite">{rangeLabel}</span>
  </div>

  <div class="cal-toolbar-right">
    <div class="cal-stat">
      <span class="csl">EPISODES</span>
      <span class="csv">{totalEpisodes}</span>
    </div>
    <div class="cal-stat">
      <span class="csl">ACQUIRED</span>
      <span class="csv acquired">{acquiredCount}</span>
    </div>
    <div class="cal-stat">
      <span class="csl">PENDING</span>
      <span class="csv pending">{totalEpisodes - acquiredCount}</span>
    </div>
    <div class="ics-wrap">
      <button type="button" class="ics-btn" aria-expanded={icsOpen} onclick={toggleIcsFeed}>
        <span class="material-icons" aria-hidden="true">rss_feed</span>
        <span>Subscribe .ics</span>
      </button>
      {#if icsOpen}
        <div class="ics-popover" role="dialog" aria-label="iCalendar subscription URL">
          <p class="ics-title">Scoped Read-Only Calendar Feed (.ics)</p>
          <p class="ics-sub">
            Paste into Apple Calendar, Google Calendar, or Outlook. Scoped via HMAC so your admin
            API key is never exposed.
          </p>
          {#if icsLoading}
            <span class="ics-loading">Deriving feed URL...</span>
          {:else}
            <div class="ics-url-row">
              <input type="text" readonly value={icsUrl} aria-label="Calendar .ics feed URL" />
              <button type="button" class="ics-copy" onclick={copyIcsUrl}>Copy</button>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .cal-toolbar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: var(--cui-space-sm) var(--cui-space-lg);
    background: var(--cui-surface-1);
    border-bottom: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
    gap: var(--cui-space-md);
    flex-wrap: wrap;
  }

  .cal-toolbar-left,
  .cal-toolbar-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    flex-wrap: wrap;
    min-width: 0;
  }

  .view-toggle,
  .range-controls {
    display: inline-flex;
    align-items: center;
    min-height: 38px;
    padding: 4px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    flex-wrap: wrap;
    max-width: 100%;
  }

  .view-toggle button,
  .range-controls button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    height: 30px;
    min-height: 30px;
    padding: 0 0.72rem;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm, 6px);
    color: var(--cui-text-tertiary);
    font-size: 0.72rem;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    font-family: var(--cui-font-mono);
  }

  .view-toggle button .material-icons,
  .range-controls .material-icons {
    font-size: 0.96rem;
  }

  .view-toggle button:hover:not(.active),
  .range-controls button:hover:not(.today-button) {
    color: var(--cui-text-secondary);
  }

  .view-toggle button.active,
  .range-controls button.today-button {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
    box-shadow:
      0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 15%, transparent);
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .range-controls button.today-button:hover {
    background: color-mix(in srgb, var(--cui-primary) 22%, var(--cui-surface-2));
  }

  .view-toggle button:focus-visible,
  .range-controls button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .range-label {
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .cal-stat {
    display: inline-flex;
    align-items: center;
    height: 38px;
    gap: 6px;
    padding: 0 12px;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
  }

  .ics-wrap {
    position: relative;
  }

  .ics-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 38px;
    min-height: 38px;
    padding: 0 12px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    cursor: pointer;
  }

  .ics-btn:hover {
    background: color-mix(in srgb, var(--cui-primary) 20%, var(--cui-surface-2));
  }

  .ics-btn .material-icons {
    font-size: 1rem;
  }

  .ics-popover {
    position: absolute;
    right: 0;
    top: calc(100% + 8px);
    z-index: 300;
    width: min(380px, 88vw);
    padding: 0.9rem 1rem;
    border-radius: var(--cui-radius-card, 12px);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border-active);
    box-shadow: var(--cui-shadow-glass);
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .ics-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.85rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .ics-sub {
    margin: 0;
    font-size: 0.72rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .ics-loading {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    color: var(--cui-text-tertiary);
  }

  .ics-url-row {
    display: flex;
    gap: 0.4rem;
  }

  .ics-url-row input {
    flex: 1;
    min-width: 0;
    padding: 0.45rem 0.6rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
  }

  .ics-copy {
    padding: 0 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 800;
    text-transform: uppercase;
    cursor: pointer;
  }

  .csl {
    color: var(--cui-text-tertiary);
  }

  .csv {
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .csv.acquired {
    color: var(--cui-secondary);
  }

  .csv.pending {
    color: var(--cui-gold);
  }

  @media (max-width: 768px) {
    .cal-toolbar {
      align-items: stretch;
      padding: var(--cui-space-sm);
    }
    .cal-toolbar-left {
      gap: var(--cui-space-xs);
    }
    .range-controls button {
      padding: 0 0.5rem;
    }
    .range-label {
      flex-basis: 100%;
      text-align: center;
    }
    .cal-toolbar-right {
      justify-content: space-between;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .view-toggle button,
    .range-controls button {
      transition: none;
    }
  }
</style>
