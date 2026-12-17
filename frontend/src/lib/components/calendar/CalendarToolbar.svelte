<script lang="ts">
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
    padding: 3px;
    gap: 2px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    flex-wrap: wrap;
    max-width: 100%;
  }

  .view-toggle button,
  .range-controls button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    font-family: var(--cui-font-mono);
  }

  .view-toggle button .material-icons,
  .range-controls .material-icons {
    font-size: 1rem;
  }

  .view-toggle button:hover:not(.active),
  .range-controls button:hover:not(.today-button) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .view-toggle button.active,
  .range-controls button.today-button {
    background: color-mix(in srgb, var(--cui-secondary) 14%, transparent);
    border-color: color-mix(in srgb, var(--cui-secondary) 42%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .range-controls button.today-button:hover {
    background: color-mix(in srgb, var(--cui-secondary) 22%, transparent);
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
    align-items: baseline;
    gap: 6px;
    padding: 4px 10px;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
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
