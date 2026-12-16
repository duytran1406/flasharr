<script lang="ts">
  /**
   * Embedded Automation Tasks (`/arr/tasks`).
   *
   * Presents Flasharr's 5 supervised embedded automation jobs (`release_gates`,
   * `rss_sync`, `wanted_search`, `metadata_refresh`, `library_rescan`) with
   * last/next execution timestamps and instant Run Now triggers.
   */
  import { onMount } from 'svelte';
  import admin, {
    canonicalAutomationJobKey,
    EMBEDDED_AUTOMATION_JOBS,
  } from '$lib/stores/arr-admin.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  interface TaskDisplayRow {
    displayKey: string;
    wireName: string;
    title: string;
    scope: string;
    summary: string;
    interval: string;
    lastExecution: number | null;
    nextExecution: number | null;
  }

  const jobRows = $derived.by<TaskDisplayRow[]>(() => {
    const byCanonical: Record<string, (typeof admin.tasks)[number] | undefined> = {};
    const extras: (typeof admin.tasks)[number][] = [];

    for (const item of admin.tasks) {
      const canonical = canonicalAutomationJobKey(item.name);
      if (canonical) {
        byCanonical[canonical] = item;
      } else {
        extras.push(item);
      }
    }

    const builtIn: TaskDisplayRow[] = EMBEDDED_AUTOMATION_JOBS.map((meta) => {
      const live = byCanonical[meta.key];
      return {
        displayKey: meta.key,
        wireName: live?.name ?? meta.defaultWireName,
        title: meta.title,
        scope: meta.scope,
        summary: meta.summary,
        interval: live?.interval ?? meta.defaultInterval,
        lastExecution: live?.last_execution ?? null,
        nextExecution: live?.next_execution ?? null,
      };
    });

    const customRows: TaskDisplayRow[] = extras.map((item) => ({
      displayKey: item.name,
      wireName: item.name,
      title: item.name,
      scope: 'Embedded Engine',
      summary: 'Custom automation routine registered with the embedded scheduler.',
      interval: item.interval ?? 'On demand',
      lastExecution: item.last_execution,
      nextExecution: item.next_execution,
    }));

    return [...builtIn, ...customRows];
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'schedule',
      title: 'Automation Tasks',
      accent: 'var(--cui-primary)',
    });
    void admin.fetchTasks();
  });

  function formatTimestamp(ms: number | null): string {
    if (ms === null || !Number.isFinite(ms)) return '—';
    return new Date(ms).toLocaleString([], {
      year: 'numeric',
      month: 'short',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
      hour12: false,
    });
  }

  function formatRelativeLast(ms: number | null): string {
    if (ms === null || !Number.isFinite(ms)) return 'Awaiting first run';
    const diffSec = Math.round((Date.now() - ms) / 1000);
    if (diffSec < 5) return 'Just now';
    if (diffSec < 60) return `${diffSec}s ago`;
    const diffMin = Math.floor(diffSec / 60);
    if (diffMin < 60) return `${diffMin}m ago`;
    const diffHr = Math.floor(diffMin / 60);
    if (diffHr < 48) return `${diffHr}h ago`;
    return `${Math.floor(diffHr / 24)}d ago`;
  }

  function formatRelativeNext(ms: number | null): string {
    if (ms === null || !Number.isFinite(ms)) return 'Scheduled';
    const diffSec = Math.round((ms - Date.now()) / 1000);
    if (diffSec <= 0) return 'Due on next tick';
    if (diffSec < 60) return `in ${diffSec}s`;
    const diffMin = Math.floor(diffSec / 60);
    if (diffMin < 60) return `in ${diffMin}m`;
    const diffHr = Math.floor(diffMin / 60);
    const remMin = diffMin % 60;
    return remMin > 0 ? `in ${diffHr}h ${remMin}m` : `in ${diffHr}h`;
  }
</script>

<section class="ops-page" aria-label="Automation Tasks">
  <header class="ops-deck">
    <div class="deck-heading">
      <div class="title-row">
        <h2 class="deck-title">Automation Tasks</h2>
        <span class="engine-pill">5 Supervised Jobs</span>
      </div>
      <p class="deck-subtitle">
        In-process background loops supervised by Flasharr’s Embedded Movies &amp; Series scheduler.
        Trigger any job on demand via <strong>Run Now</strong> without waiting for its next interval tick.
      </p>
    </div>

    <div class="deck-actions">
      <button
        type="button"
        class="btn btn-primary"
        onclick={() => admin.fetchTasks()}
        disabled={admin.loading}
      >
        <span class="material-icons" aria-hidden="true">refresh</span>
        <span>{admin.loading ? 'Refreshing…' : 'Refresh'}</span>
      </button>
    </div>
  </header>

  {#if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Automation task status could not be loaded.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <button type="button" class="btn" onclick={() => admin.fetchTasks()}>Retry</button>
    </div>
  {/if}

  {#if admin.loading && admin.tasks.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3, 4] as row (row)}
          <div class="skeleton-row">
            <span class="sk sk-wide"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-time"></span>
            <span class="sk sk-time"></span>
            <span class="sk sk-btn"></span>
          </div>
        {/each}
      </div>
    </div>
  {:else}
    <div class="table-shell">
      <table>
        <thead>
          <tr>
            <th scope="col">Automation Job</th>
            <th scope="col">Cadence</th>
            <th scope="col">Last Execution</th>
            <th scope="col">Next Execution</th>
            <th scope="col" class="col-actions">Trigger</th>
          </tr>
        </thead>
        <tbody>
          {#each jobRows as job (job.displayKey)}
            {@const running =
              admin.isTaskRunning(job.wireName) || admin.isTaskRunning(job.displayKey)}
            <tr>
              <td class="cell-job">
                <div class="job-header">
                  <span class="job-title">{job.title}</span>
                  <code class="job-key">{job.displayKey}</code>
                  <span class="job-scope">{job.scope}</span>
                </div>
                <p class="job-summary">{job.summary}</p>
              </td>

              <td>
                <span class="cadence-badge">{job.interval}</span>
              </td>

              <td class="cell-time">
                <span class="ts-main">{formatTimestamp(job.lastExecution)}</span>
                <span class="ts-sub" class:executed={job.lastExecution !== null}>
                  {formatRelativeLast(job.lastExecution)}
                </span>
              </td>

              <td class="cell-time">
                <span class="ts-main">{formatTimestamp(job.nextExecution)}</span>
                <span class="ts-sub next">{formatRelativeNext(job.nextExecution)}</span>
              </td>

              <td class="cell-actions">
                <button
                  type="button"
                  class="btn btn-compact btn-run"
                  onclick={() => admin.runTask(job.wireName)}
                  disabled={running}
                >
                  <span class="material-icons" aria-hidden="true">
                    {running ? 'sync' : 'play_arrow'}
                  </span>
                  <span>{running ? 'Running…' : 'Run Now'}</span>
                </button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  .ops-page {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg) var(--cui-screen-margin);
    max-width: 1440px;
    width: 100%;
    margin: 0 auto;
  }

  .ops-deck {
    position: relative;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .ops-deck::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .deck-heading {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }

  .deck-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-2xl);
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
  }

  .engine-pill {
    display: inline-flex;
    align-items: center;
    padding: 3px 10px;
    border-radius: 6px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, transparent);
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-primary);
  }

  .deck-subtitle {
    margin: 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    max-width: 68ch;
    line-height: 1.5;
  }

  .deck-subtitle strong {
    color: var(--cui-text-primary);
    font-weight: 600;
  }

  .deck-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .error-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-glass-heavy));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, transparent);
  }

  .error-copy {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    color: var(--cui-text-primary);
  }

  .error-copy .material-icons {
    color: var(--cui-danger);
  }

  .error-copy strong {
    display: block;
    font-size: var(--cui-text-sm);
  }

  .error-copy p {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .table-shell {
    overflow-x: auto;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--cui-text-sm);
  }

  th,
  td {
    padding: var(--cui-space-md);
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    vertical-align: middle;
  }

  th {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    background: color-mix(in srgb, var(--cui-surface-2) 75%, transparent);
    white-space: nowrap;
  }

  tbody tr {
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  tbody tr:hover {
    background: var(--cui-surface-hover);
  }

  tbody tr:last-child td {
    border-bottom: none;
  }

  .cell-job {
    max-width: 34rem;
  }

  .job-header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .job-title {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 600;
    color: var(--cui-text-primary);
  }

  .job-key {
    padding: 2px 7px;
    border-radius: 5px;
    background: color-mix(in srgb, var(--cui-primary) 11%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, transparent);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
  }

  .job-scope {
    padding: 2px 7px;
    border-radius: 5px;
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .job-summary {
    margin: 6px 0 0;
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    color: var(--cui-text-secondary);
    max-width: 64ch;
  }

  .cadence-badge {
    display: inline-flex;
    align-items: center;
    padding: 3px 9px;
    border-radius: 6px;
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }

  .cell-time {
    white-space: nowrap;
  }

  .ts-main {
    display: block;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .ts-sub {
    display: block;
    margin-top: 2px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .ts-sub.executed {
    color: var(--cui-secondary);
  }

  .ts-sub.next {
    color: var(--cui-primary);
  }

  .col-actions,
  .cell-actions {
    text-align: right;
    white-space: nowrap;
  }

  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: 6px;
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-instant) var(--cui-ease-standard);
  }

  .btn .material-icons {
    font-size: 1rem;
  }

  .btn:hover:not(:disabled) {
    background: var(--cui-surface-hover);
    border-color: var(--cui-glass-border-active);
  }

  .btn:active:not(:disabled) {
    transform: translateY(1px);
  }

  .btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .btn-primary,
  .btn-run {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .btn-primary:hover:not(:disabled),
  .btn-run:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-primary) 22%, transparent);
  }

  .btn-compact {
    padding: 0 var(--cui-space-sm);
  }

  .skeleton-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
  }

  .skeleton-row {
    display: grid;
    grid-template-columns: 2.6fr 0.8fr 1fr 1fr 0.8fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: var(--cui-space-xs) 0;
  }

  .sk {
    display: block;
    height: 16px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--cui-text-tertiary) 18%, transparent);
  }

  .sk-wide {
    height: 32px;
  }

  .sk-pill {
    height: 22px;
    width: 5.5rem;
  }

  .sk-time {
    height: 28px;
  }

  .sk-btn {
    height: 36px;
    width: 6.5rem;
    justify-self: end;
  }
</style>
