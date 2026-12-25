<!-- Lucian UX/UI Prompt #019 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#019 -->
<script lang="ts">
  import { CircleAlert, CirclePause, Play, RefreshCw, X, Zap } from 'lucide-svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import '../operations.css';
  /**
   * Library Ops · System Scheduled Tasks (`/arr/tasks`).
   * Authentic Sonarr/Radarr `System -> Tasks` layout:
   *   - Left Operations Cluster (`ops-deck` compatible): Refresh + `{jobRows.length} supervised jobs` badge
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
  import TaskRow, { type TaskRowModel } from '$lib/components/arr/TaskRow.svelte';
  import {
    computeTableSlots,
    OPS_PAGE_SIZE_DEFAULT,
    OPS_PAGE_SIZE_OPTIONS,
    paginateWantedRows,
  } from '$lib/components/arr/wantedHelpers';
  import LucianPagination from '$lib/components/ui/LucianPagination.svelte';
  import admin, {
    canonicalAutomationJobKey,
    EMBEDDED_AUTOMATION_JOBS,
  } from '$lib/stores/arr-admin.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  type TaskDomainFilter = 'all' | 'acquisition' | 'library';

  let domainFilter = $state<TaskDomainFilter>('all');
  let currentPage = $state(1);
  let pageSize = $state<number>(OPS_PAGE_SIZE_DEFAULT);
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

  const paged = $derived(paginateWantedRows(visibleJobs, currentPage, pageSize));
  const tableSlots = $derived(computeTableSlots(pageSize, paged.totalItems, paged.totalPages));

  let prevFilterSig = '';
  $effect(() => {
    const sig = `${domainFilter}|${pageSize}`;
    if (prevFilterSig && sig !== prevFilterSig) {
      currentPage = 1;
    }
    prevFilterSig = sig;
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'schedule',
      title: 'Scheduled tasks',
      accent: 'var(--cui-primary)',
    });
    void admin.fetchTasks();
    void admin.fetchAutoGrab();
  });
</script>

<svelte:head>
  <title>Library Ops · Scheduled Tasks - Flasharr</title>
</svelte:head>

<section class="ops-page glass-panel" aria-label="Automation Tasks">
  <header class="ops-deck arr-toolbar" aria-label="Scheduled task operations and filters">
    <div class="ops-cluster" role="group" aria-label="Task operations">
      <Button
        variant="secondary"
        size="sm"
        loading={admin.loading}
        onclick={() => admin.fetchTasks()}
        ><RefreshCw size={16} aria-hidden="true" />
        Refresh
      </Button>
      <Badge variant="primary" size="sm">{jobRows.length} supervised jobs</Badge>
      {#if !authStore.isViewer}
        <Button
          variant={admin.autoGrabEnabled ? 'primary' : 'secondary'}
          size="sm"
          loading={admin.autoGrabBusy}
          onclick={() => admin.setAutoGrabEnabled(!admin.autoGrabEnabled)}
          >{#if admin.autoGrabEnabled}<Zap size={16} aria-hidden="true" />{:else}<CirclePause
              size={16}
              aria-hidden="true"
            />{/if}
          Auto-Grab: {admin.autoGrabEnabled ? 'On' : 'Off'}
        </Button>
      {/if}
    </div>

    <div class="filter-cluster" role="group" aria-label="Task domain filter">
      <div class="pill-group u019">
        <button
          type="button"
          class="pill-btn"
          class:active={domainFilter === 'all'}
          aria-pressed={domainFilter === 'all'}
          onclick={() => (domainFilter = 'all')}
        >
          <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
          All ({jobRows.length})
        </button>
        <button
          type="button"
          class="pill-btn"
          class:active={domainFilter === 'acquisition'}
          aria-pressed={domainFilter === 'acquisition'}
          onclick={() => (domainFilter = 'acquisition')}
        >
          <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
          Search &amp; RSS
        </button>
        <button
          type="button"
          class="pill-btn"
          class:active={domainFilter === 'library'}
          aria-pressed={domainFilter === 'library'}
          onclick={() => (domainFilter = 'library')}
        >
          <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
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
        <CircleAlert size={16} aria-hidden="true" />
        <div>
          <strong>Scheduled task refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" onclick={() => admin.fetchTasks()}
        ><RefreshCw size={16} aria-hidden="true" />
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
    <div class="table-shell" style={`--cui-table-slots: ${tableSlots};`}>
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
          {#each paged.items as job (job.displayKey)}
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
    {#if visibleJobs.length > 0}
      <div class="ops-pagination-footer">
        <div class="ops-page-meta">
          <span class="ops-page-range">
            Showing {paged.start}–{paged.end} of {paged.totalItems} items
          </span>
          <label class="ops-page-size">
            <span class="sr-only">Rows per page</span>
            <select
              class="cui-field ops-page-size-select"
              aria-label="Rows per page"
              value={String(pageSize)}
              onchange={(e) => {
                pageSize =
                  Number((e.currentTarget as HTMLSelectElement).value) || OPS_PAGE_SIZE_DEFAULT;
              }}
            >
              {#each OPS_PAGE_SIZE_OPTIONS as opt (opt)}
                <option value={String(opt)}>{opt} / page</option>
              {/each}
            </select>
          </label>
        </div>
        <LucianPagination
          currentPage={paged.currentPage}
          totalPages={paged.totalPages}
          onPage={(p) => (currentPage = p)}
          ariaLabel="Tasks table pagination"
        />
      </div>
    {/if}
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
    <div class="ops-modal-head">
      <div>
        <h3 class="modal-title">{inspectedJob?.title ?? 'Scheduled Task'}</h3>
        <p class="ops-modal-sub">Supervised background automation job</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close task details"
        onclick={() => (inspectedJob = null)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if inspectedJob}
    <div class="ops-inspector inspect-stack">
      <p class="summary-copy">{inspectedJob.summary}</p>

      <div class="inspect-grid">
        <div class="inspect-box">
          <small>Scope</small>
          <b>{inspectedJob.scope}</b>
        </div>
        <div class="inspect-box">
          <small>Interval</small>
          <b>{inspectedJob.interval}</b>
        </div>
        <div class="inspect-box">
          <small>Last run</small>
          <b>{formatRelativeTime(inspectedJob.lastExecution)}</b>
          <span class="sub-ts">{formatExactTimestamp(inspectedJob.lastExecution)}</span>
        </div>
        <div class="inspect-box">
          <small>Next run</small>
          <b>{formatRelativeFuture(inspectedJob.nextExecution)}</b>
          <span class="sub-ts">{formatExactTimestamp(inspectedJob.nextExecution)}</span>
        </div>
      </div>
    </div>
  {/if}

  {#snippet footer()}
    {#if inspectedJob}
      {@const current = inspectedJob}
      <div class="ops-modal-footer">
        <div></div>
        <div class="ops-footer-actions">
          <Button variant="ghost" size="sm" onclick={() => (inspectedJob = null)}>Close</Button>
          {#if !authStore.isViewer}
            <Button
              variant="primary"
              size="sm"
              loading={admin.isTaskRunning(current.wireName) ||
                admin.isTaskRunning(current.displayKey)}
              onclick={async () => {
                const target = current;
                await admin.runTask(target.wireName);
                inspectedJob = null;
              }}
              ><Play size={16} aria-hidden="true" />
              Run Now
            </Button>
          {/if}
        </div>
      </div>
    {/if}
  {/snippet}
</Modal>

<style>
  .skeleton-row {
    display: grid;
    grid-template-columns: 2.6fr 0.8fr 1fr 1fr 0.8fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: 4px 0;
  }

  /* ── Modal ── */

  .summary-copy {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }

  .sub-ts {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
</style>
