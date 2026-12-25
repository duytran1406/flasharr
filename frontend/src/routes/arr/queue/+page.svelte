<!-- Lucian UX/UI Prompt #019 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#019 -->
<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
  import { authStore } from '$lib/stores/auth.svelte';
  import {
    BrushCleaning,
    CircleAlert,
    CloudDownload,
    FunnelX,
    ListChecks,
    ListFilter,
    RefreshCw,
    Trash2,
    X,
    Zap,
  } from 'lucide-svelte';
  import '../operations.css';
  /**
   * Library Ops · Activity Queue (`/arr/queue`).
   * Authentic Sonarr/Radarr `Activity -> Queue` layout:
   *   - Left Operations Cluster: Refresh, Sweep Stale, live WS & transfer counters
   *   - Right Filter & Options Cluster: Media Type pills + Search
   *   - Clean scannable table + `<Modal>` detail inspector & `<Modal>` remove confirmation
   *   - Syncs reactively via `/api/ws` `acquisition` topic (`realtime()`) — zero timers.
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, ErrorState, Modal } from '@media-set/core-ui';
  import type { QueueItemDto } from '$lib/api/generated/QueueItemDto';
  import { realtime } from '$lib/api/socket';
  import {
    extractReleaseTraits,
    formatArrMediaKind,
    formatQueueBytes,
    formatQueueEta,
    humanizeQueueStage,
  } from '$lib/components/arr/arrOpsHelpers';
  import QueueRow from '$lib/components/arr/QueueRow.svelte';
  import {
    computeTableSlots,
    OPS_PAGE_SIZE_DEFAULT,
    OPS_PAGE_SIZE_OPTIONS,
    paginateWantedRows,
  } from '$lib/components/arr/wantedHelpers';
  import LucianPagination from '$lib/components/ui/LucianPagination.svelte';
  import admin, {
    itemRowKey,
    matchesLibraryScope,
    type LibraryScopeFilter,
  } from '$lib/stores/arr-admin.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import {
    ensureRealtimeStatusSync,
    isRealtimeConnected,
    realtimeConnectionIndicator,
  } from '$lib/stores/system';

  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');
  let currentPage = $state(1);
  let pageSize = $state<number>(OPS_PAGE_SIZE_DEFAULT);
  let inspectedItem = $state<QueueItemDto | null>(null);
  let pendingRemove = $state<QueueItemDto | null>(null);

  const SCOPE_OPTIONS: readonly { id: LibraryScopeFilter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'movies', label: 'Movies' },
    { id: 'series', label: 'Series' },
  ];

  const activeTransferCount = $derived(
    admin.queue.filter((item) =>
      ['downloading', 'resolving', 'placing', 'importing'].includes(item.status.toLowerCase()),
    ).length,
  );

  const heldGateCount = $derived(
    admin.queue.filter((item) =>
      ['held', 'searching', 'waiting', 'queued'].includes(item.status.toLowerCase()),
    ).length,
  );

  const movieCount = $derived(
    admin.queue.filter((item) => matchesLibraryScope(item.library, 'movies')).length,
  );

  const seriesCount = $derived(
    admin.queue.filter((item) => matchesLibraryScope(item.library, 'series')).length,
  );

  const filteredQueue = $derived.by(() => {
    const term = query.trim().toLowerCase();
    return admin.queue.filter((item) => {
      if (!matchesLibraryScope(item.library, scope)) return false;
      if (!term) return true;
      const stage = humanizeQueueStage(item.status, item.progress);
      return (
        item.title.toLowerCase().includes(term) ||
        stage.label.toLowerCase().includes(term) ||
        formatArrMediaKind(item.library).label.toLowerCase().includes(term)
      );
    });
  });

  const paged = $derived(paginateWantedRows(filteredQueue, currentPage, pageSize));
  const tableSlots = $derived(computeTableSlots(pageSize, paged.totalItems, paged.totalPages));

  let prevFilterSig = '';
  $effect(() => {
    const sig = `${scope}|${query}|${pageSize}`;
    if (prevFilterSig && sig !== prevFilterSig) {
      currentPage = 1;
    }
    prevFilterSig = sig;
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'downloading',
      title: 'Activity queue',
      accent: 'var(--cui-primary)',
    });
    ensureRealtimeStatusSync();
    void admin.fetchQueue();

    const unsubscribe = realtime().subscribe('acquisition', {
      onEvents: (items) => admin.handleAcquisitionEvents(items),
      onResync: () => {
        void admin.fetchQueue({ silent: true });
      },
    });

    return () => {
      unsubscribe();
    };
  });
</script>

<svelte:head>
  <title>Library Ops · Activity Queue - Flasharr</title>
</svelte:head>

<section class="ops-page glass-panel" aria-label="Automation Queue">
  <div class="arr-toolbar" role="toolbar" aria-label="Queue operations and filters">
    <div class="ops-cluster" role="group" aria-label="Queue operations">
      <Button
        variant="secondary"
        size="sm"
        loading={admin.loading}
        onclick={() => admin.fetchQueue()}
        ><RefreshCw size={16} aria-hidden="true" />
        Refresh
      </Button>

      {#if !authStore.isViewer}
        <Button
          variant="ghost"
          size="sm"
          loading={admin.queueBusy}
          disabled={admin.queueBusy || admin.loading}
          onclick={() => admin.sweepQueue()}
          title="Remove stale or completed entries from the queue"
          ><BrushCleaning size={16} aria-hidden="true" />
          Sweep Stale
        </Button>
      {/if}

      <span class="ws-pill" class:live={$isRealtimeConnected}>
        <span class="ws-dot" aria-hidden="true"></span>
        {$isRealtimeConnected ? 'WS LIVE' : $realtimeConnectionIndicator.text}
      </span>

      <div class="mini-counters" aria-label="Queue counters">
        <span>Active: <b class="cyan">{activeTransferCount}</b></span>
        <span>·</span>
        <span>Held: <b class="gold">{heldGateCount}</b></span>
      </div>
    </div>

    <div class="filter-cluster" role="group" aria-label="Queue filters">
      <div class="pill-group u019" role="group" aria-label="Filter media type">
        {#each SCOPE_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="pill-btn"
            class:active={scope === opt.id}
            aria-pressed={scope === opt.id}
            onclick={() => (scope = opt.id)}
          >
            <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
            <span>{opt.label}</span>
            <span class="pill-count">
              {opt.id === 'all'
                ? admin.queue.length
                : opt.id === 'movies'
                  ? movieCount
                  : seriesCount}
            </span>
          </button>
        {/each}
      </div>

      <label class="search-field">
        <ListFilter size={18} aria-hidden="true" />
        <input
          type="search"
          bind:value={query}
          placeholder="Filter release or stage…"
          aria-label="Filter active releases"
        />
      </label>
    </div>
  </div>

  {#if admin.error && admin.queue.length === 0}
    <ErrorState
      title="Activity queue could not be loaded"
      message={admin.error}
      showRetry
      onRetry={() => admin.fetchQueue()}
    />
  {:else if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <CircleAlert size={16} aria-hidden="true" />
        <div>
          <strong>Activity queue refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" onclick={() => admin.fetchQueue()}
        ><RefreshCw size={16} aria-hidden="true" />
        Retry
      </Button>
    </div>
  {/if}

  {#if admin.loading && admin.queue.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3] as idx (idx)}
          <div class="skeleton-row">
            <span class="sk sk-wide"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-bar"></span>
            <span class="sk sk-num"></span>
          </div>
        {/each}
      </div>
    </div>
  {:else if !admin.error && filteredQueue.length === 0}
    <div class="empty-panel">
      <span class="empty-icon"><Zap size={26} aria-hidden="true" /></span>
      {#if admin.queue.length === 0}
        <h3>Activity queue is clear</h3>
        <p>No automated transfers or delay-held releases are active right now.</p>
        <div class="empty-links">
          <Button href={resolve('/arr/wanted')} variant="primary" size="sm"
            ><ListChecks size={16} aria-hidden="true" />
            Wanted &amp; Upgrades
          </Button>
          <Button href={resolve('/downloads')} variant="ghost" size="sm"
            ><CloudDownload size={16} aria-hidden="true" />
            All Downloads
          </Button>
        </div>
      {:else}
        <h3>No queue entries match the active filter</h3>
        <div class="empty-links">
          <Button
            variant="ghost"
            size="sm"
            onclick={() => {
              scope = 'all';
              query = '';
            }}
            ><FunnelX size={16} aria-hidden="true" />
            Reset Filters
          </Button>
        </div>
      {/if}
    </div>
  {:else if filteredQueue.length > 0}
    <div class="table-shell" style={`--cui-table-slots: ${tableSlots};`}>
      <table>
        <thead>
          <tr>
            <th scope="col">Release</th>
            <th scope="col">Type</th>
            <th scope="col">Stage</th>
            <th scope="col">Progress</th>
            <th scope="col">Size</th>
            <th scope="col">Time Left</th>
            <th scope="col" class="col-actions">Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each paged.items as item (itemRowKey(item.library, item.id))}
            <QueueRow
              {item}
              onGrab={(id, lib) => admin.grabQueueItem(id, lib)}
              onRemove={(id, lib) => admin.removeQueueItem(id, lib)}
              onInspect={(target) => (inspectedItem = target)}
              onRequestRemove={(target) => (pendingRemove = target)}
            />
          {/each}
        </tbody>
      </table>
    </div>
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
        ariaLabel="Queue table pagination"
      />
    </div>
  {/if}
</section>

<!-- Queue Release Details Modal -->
<Modal
  open={inspectedItem !== null}
  onClose={() => (inspectedItem = null)}
  maxWidth="580px"
  accent="var(--cui-primary)"
  ariaLabel="Queue Release Details"
>
  {#snippet header()}
    <div class="ops-modal-head">
      <div>
        <h3 class="modal-title">Queue Transfer Details</h3>
        <p class="ops-modal-sub">Live acquisition &amp; library import state</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close queue details"
        onclick={() => (inspectedItem = null)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if inspectedItem}
    {@const stage = humanizeQueueStage(inspectedItem.status, inspectedItem.progress)}
    {@const kindMeta = formatArrMediaKind(inspectedItem.library)}
    {@const traits = extractReleaseTraits(inspectedItem.title)}
    <div class="ops-inspector inspect-stack">
      <div class="inspect-box">
        <small>Release title</small>
        <code class="full-title">{inspectedItem.title}</code>
        {#if traits.length > 0}
          <div class="traits-row">
            {#each traits as t (t)}
              <span class="trait-pill">{t}</span>
            {/each}
          </div>
        {/if}
      </div>

      <div class="inspect-grid">
        <div class="inspect-box">
          <small>Media type</small>
          <b>{kindMeta.label} (#{inspectedItem.id})</b>
        </div>
        <div class="inspect-box">
          <small>Current stage</small>
          <Badge variant={stage.variant} size="xs">{stage.label}</Badge>
        </div>
        <div class="inspect-box">
          <small>Remaining / total</small>
          <b>
            {formatQueueBytes(inspectedItem.size_left)} / {formatQueueBytes(inspectedItem.size)}
          </b>
        </div>
        <div class="inspect-box">
          <small>Eta</small>
          <b>{formatQueueEta(inspectedItem.eta, inspectedItem.status)}</b>
        </div>
      </div>

      <p class="stage-explain">{stage.detail}</p>
    </div>
  {/if}

  {#snippet footer()}
    {#if inspectedItem}
      {@const current = inspectedItem}
      {@const stage = humanizeQueueStage(current.status, current.progress)}
      <div class="ops-modal-footer">
        <div>
          <Button
            variant="danger"
            size="sm"
            onclick={() => {
              const target = current;
              inspectedItem = null;
              pendingRemove = target;
            }}
            ><Trash2 size={16} aria-hidden="true" />
            Remove from Queue
          </Button>
        </div>
        <div class="ops-footer-actions">
          {#if stage.isHeld}
            <Button
              variant="primary"
              size="sm"
              onclick={async () => {
                const target = current;
                await admin.grabQueueItem(target.id, target.library);
                inspectedItem = null;
              }}
              ><Zap size={16} aria-hidden="true" />
              Grab Now (Skip Hold)
            </Button>
          {/if}
          <Button variant="ghost" size="sm" onclick={() => (inspectedItem = null)}>Close</Button>
        </div>
      </div>
    {/if}
  {/snippet}
</Modal>

<!-- Remove Queue Item Confirmation Modal -->
<Modal
  open={pendingRemove !== null}
  onClose={() => (pendingRemove = null)}
  maxWidth="460px"
  accent="var(--cui-danger)"
  ariaLabel="Remove from Activity Queue"
>
  {#snippet header()}
    <div class="ops-modal-head">
      <div>
        <h3 class="modal-title">Remove from Queue</h3>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close remove dialog"
        onclick={() => (pendingRemove = null)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if pendingRemove}
    <p class="confirm-copy">
      Stop and remove <strong>{pendingRemove.title}</strong> from the activity queue?
    </p>
  {/if}

  {#snippet footer()}
    <div class="ops-modal-footer">
      <div></div>
      <div class="ops-footer-actions">
        <Button variant="ghost" size="sm" onclick={() => (pendingRemove = null)}>Cancel</Button>
        <Button
          variant="danger"
          size="sm"
          loading={admin.queueBusy}
          onclick={async () => {
            const target = pendingRemove;
            if (target) {
              await admin.removeQueueItem(target.id, target.library);
              pendingRemove = null;
            }
          }}
        >
          <Trash2 size={16} aria-hidden="true" /> Remove from Queue
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .ws-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--cui-control-height);
    font-size: var(--cui-text-xs);
    font-weight: 500;
    color: var(--cui-text-tertiary);
  }

  .ws-pill.live {
    color: var(--cui-success);
  }

  .ws-dot {
    width: 6px;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: currentColor;
  }

  .mini-counters {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 6px;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .mini-counters b.cyan {
    color: var(--cui-primary);
  }

  .mini-counters b.gold {
    color: var(--cui-warning);
  }

  .skeleton-row {
    display: grid;
    grid-template-columns: 2fr 0.8fr 1fr 1fr 0.8fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: 4px 0;
  }

  /* ── Modals ── */

  .full-title {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .stage-explain,
  .confirm-copy {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }

  .confirm-copy strong {
    color: var(--cui-text-primary);
  }
</style>
