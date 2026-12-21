<script lang="ts">
  /**
   * Library Ops · System Scheduled Tasks (`/arr/tasks`).
   * Authentic Sonarr/Radarr `System -> Tasks` layout:
   *   - Left Operations Cluster (`ops-deck` compatible): Refresh + `5 Supervised Jobs` badge
   *   - Right Filter & Options Cluster: Task domain filter pills
   *   - Clean scannable table + `<Modal>` Task Details Inspector
   */
  import { onMount } from 'svelte';
  import { Badge, Button, ErrorState, Modal } from '@media-set/core-ui';
  import {
    formatExactTimestamp,
    formatRelativeFuture,
    formatRelativeTime,
  } from '$lib/components/arr/arrOpsHelpers';
  import LibraryOpsNav from '$lib/components/arr/LibraryOpsNav.svelte';
  import TaskRow, { type TaskRowModel } from '$lib/components/arr/TaskRow.svelte';
  import admin, {
    canonicalAutomationJobKey,
    EMBEDDED_AUTOMATION_JOBS,
  } from '$lib/stores/arr-admin.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  type TaskDomainFilter = 'all' | 'acquisition' | 'library';

  let domainFilter = $state<TaskDomainFilter>('all');
  let inspectedJob = $state<TaskRowModel | null>(null);

  const jobRows = $derived.by<TaskRowModel[]>(() => {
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

    const builtIn: TaskRowModel[] = EMBEDDED_AUTOMATION_JOBS.map((meta) => {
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

    const customRows: TaskRowModel[] = extras.map((item) => ({
      displayKey: item.name,
      wireName: item.name,
      title: item.name
        .split(/[_\s-]+/)
        .filter(Boolean)
        .map((w) => w[0]!.toUpperCase() + w.slice(1))
        .join(' '),
      scope: 'Embedded Engine',
      summary: 'Custom automation routine registered with the embedded scheduler.',
      interval: item.interval ?? 'On demand',
      lastExecution: item.last_execution,
      nextExecution: item.next_execution,
    }));

    return [...builtIn, ...customRows];
  });

  const visibleJobs = $derived.by(() => {
    if (domainFilter === 'all') return jobRows;
    if (domainFilter === 'acquisition') {
      return jobRows.filter((j) =>
        ['release_gates', 'rss_sync', 'wanted_search'].includes(j.displayKey),
      );
    }
    return jobRows.filter(
      (j) => !['release_gates', 'rss_sync', 'wanted_search'].includes(j.displayKey),
    );
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'schedule',
      title: 'Scheduled Tasks',
      accent: 'var(--cui-primary)',
    });
    void admin.fetchTasks();
    void admin.fetchAutoGrab();
  });
</script>

<svelte:head>
  <title>Library Ops · Scheduled Tasks - Flasharr</title>
</svelte:head>

<section class="ops-page" aria-label="Automation Tasks">
  <LibraryOpsNav active="tasks" />

  <header class="ops-deck arr-toolbar" aria-label="Scheduled task operations and filters">
    <div class="ops-cluster" role="group" aria-label="Task operations">
      <Button
        variant="secondary"
        size="sm"
        icon="refresh"
        loading={admin.loading}
        onclick={() => admin.fetchTasks()}
      >
        Refresh
      </Button>
      <Badge variant="primary" size="sm">5 Supervised Jobs</Badge>
      <Button
        variant={admin.autoGrabEnabled ? 'primary' : 'secondary'}
        size="sm"
        icon={admin.autoGrabEnabled ? 'bolt' : 'pause_circle'}
        loading={admin.autoGrabBusy}
        onclick={() => admin.setAutoGrabEnabled(!admin.autoGrabEnabled)}
      >
        Auto-Grab: {admin.autoGrabEnabled ? 'On' : 'Off'}
      </Button>
    </div>

    <div class="filter-cluster" role="group" aria-label="Task domain filter">
      <div class="pill-group">
        <button
          type="button"
          class="pill-btn"
          class:active={domainFilter === 'all'}
          aria-pressed={domainFilter === 'all'}
          onclick={() => (domainFilter = 'all')}
        >
          All ({jobRows.length})
        </button>
        <button
          type="button"
          class="pill-btn"
          class:active={domainFilter === 'acquisition'}
          aria-pressed={domainFilter === 'acquisition'}
          onclick={() => (domainFilter = 'acquisition')}
        >
          Search &amp; RSS
        </button>
        <button
          type="button"
          class="pill-btn"
          class:active={domainFilter === 'library'}
          aria-pressed={domainFilter === 'library'}
          onclick={() => (domainFilter = 'library')}
        >
          Library &amp; Disk
        </button>
      </div>
    </div>
  </header>

  {#if admin.error && admin.tasks.length === 0}
    <ErrorState
      title="Scheduled task status could not be loaded"
      message={admin.error}
      showRetry
      onRetry={() => admin.fetchTasks()}
    />
  {:else if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Scheduled task refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" icon="refresh" onclick={() => admin.fetchTasks()}>
        Retry
      </Button>
    </div>
  {/if}

  {#if admin.loading && admin.tasks.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3, 4] as idx (idx)}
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
            <th scope="col">Task</th>
            <th scope="col">Interval</th>
            <th scope="col">Last Execution</th>
            <th scope="col">Next Execution</th>
            <th scope="col" class="col-actions">Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each visibleJobs as job (job.displayKey)}
            <TaskRow
              {job}
              running={admin.isTaskRunning(job.wireName) || admin.isTaskRunning(job.displayKey)}
              onRun={(wireName) => admin.runTask(wireName)}
              onInspect={(target) => (inspectedJob = target)}
            />
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<!-- Scheduled Task Details Modal -->
<Modal
  open={inspectedJob !== null}
  onClose={() => (inspectedJob = null)}
  maxWidth="560px"
  accent="var(--cui-primary)"
  ariaLabel="Scheduled Task Details"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>{inspectedJob?.title ?? 'Scheduled Task'}</h3>
        <p class="modal-sub">Supervised background automation job</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close task details"
        onclick={() => (inspectedJob = null)}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  {#if inspectedJob}
    <div class="inspect-stack">
      <p class="summary-copy">{inspectedJob.summary}</p>

      <div class="inspect-grid">
        <div class="inspect-box">
          <small>SCOPE</small>
          <b>{inspectedJob.scope}</b>
        </div>
        <div class="inspect-box">
          <small>INTERVAL</small>
          <b>{inspectedJob.interval}</b>
        </div>
        <div class="inspect-box">
          <small>LAST RUN</small>
          <b>{formatRelativeTime(inspectedJob.lastExecution)}</b>
          <span class="sub-ts">{formatExactTimestamp(inspectedJob.lastExecution)}</span>
        </div>
        <div class="inspect-box">
          <small>NEXT RUN</small>
          <b>{formatRelativeFuture(inspectedJob.nextExecution)}</b>
          <span class="sub-ts">{formatExactTimestamp(inspectedJob.nextExecution)}</span>
        </div>
      </div>
    </div>
  {/if}

  {#snippet footer()}
    {#if inspectedJob}
      {@const current = inspectedJob}
      <div class="modal-footer-bar">
        <div></div>
        <div class="footer-right">
          <Button variant="ghost" size="sm" onclick={() => (inspectedJob = null)}>Close</Button>
          <Button
            variant="primary"
            size="sm"
            icon="play_arrow"
            loading={admin.isTaskRunning(current.wireName) ||
              admin.isTaskRunning(current.displayKey)}
            onclick={async () => {
              const target = current;
              await admin.runTask(target.wireName);
              inspectedJob = null;
            }}
          >
            Run Now
          </Button>
        </div>
      </div>
    {/if}
  {/snippet}
</Modal>

<style>
  .ops-page {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md) var(--cui-screen-margin);
    max-width: 1440px;
    width: 100%;
    margin: 0 auto;
  }

  .arr-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-md);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
  }

  .ops-cluster,
  .filter-cluster {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .pill-group {
    display: inline-flex;
    flex-wrap: wrap;
    padding: 3px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .pill-btn {
    display: inline-flex;
    align-items: center;
    min-height: 34px;
    padding: 0 0.7rem;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    cursor: pointer;
  }

  .pill-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .pill-btn.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    border-color: var(--cui-glass-border-active);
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
    border-radius: var(--cui-radius-card, 12px);
  }

  .error-copy {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
  }

  .error-copy .material-icons {
    color: var(--cui-danger);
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
    border-radius: var(--cui-radius-card, 12px);
    box-shadow: var(--cui-shadow-glass);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--cui-text-sm);
  }

  th {
    padding: 0.65rem var(--cui-space-md);
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    background: color-mix(in srgb, var(--cui-surface-2) 75%, transparent);
    white-space: nowrap;
  }

  .col-actions {
    text-align: end;
  }

  .skeleton-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-md);
  }

  .skeleton-row {
    display: grid;
    grid-template-columns: 2.6fr 0.8fr 1fr 1fr 0.8fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: 4px 0;
  }

  .sk {
    display: block;
    height: 16px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }

  .sk-wide {
    height: 28px;
  }

  .sk-pill {
    width: 5rem;
  }

  .sk-time {
    height: 24px;
  }

  .sk-btn {
    width: 6rem;
    justify-self: end;
  }

  /* ── Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-head-wrap h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .inspect-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .summary-copy {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }

  .inspect-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .inspect-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .inspect-box small {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .inspect-box b {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .sub-ts {
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    color: var(--cui-text-tertiary);
  }

  .modal-footer-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
  }

  .footer-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 768px) {
    .ops-page {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-md)
      );
    }

    .inspect-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
