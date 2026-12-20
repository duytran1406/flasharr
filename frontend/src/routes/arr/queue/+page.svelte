<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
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
  import LibraryOpsNav from '$lib/components/arr/LibraryOpsNav.svelte';
  import QueueRow from '$lib/components/arr/QueueRow.svelte';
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

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'downloading',
      title: 'Activity Queue',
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

<section class="ops-page" aria-label="Automation Queue">
  <LibraryOpsNav active="queue" />

  <div class="arr-toolbar" role="toolbar" aria-label="Queue operations and filters">
    <div class="ops-cluster" role="group" aria-label="Queue operations">
      <Button
        variant="secondary"
        size="sm"
        icon="refresh"
        loading={admin.loading}
        onclick={() => admin.fetchQueue()}
      >
        Refresh
      </Button>

      <Button
        variant="ghost"
        size="sm"
        icon="cleaning_services"
        loading={admin.queueBusy}
        disabled={admin.queueBusy || admin.loading}
        onclick={() => admin.sweepQueue()}
        title="Remove stale or completed entries from the queue"
      >
        Sweep Stale
      </Button>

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
      <div class="pill-group" role="group" aria-label="Filter media type">
        {#each SCOPE_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="pill-btn"
            class:active={scope === opt.id}
            aria-pressed={scope === opt.id}
            onclick={() => (scope = opt.id)}
          >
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
        <span class="material-icons" aria-hidden="true">filter_list</span>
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
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Activity queue refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" icon="refresh" onclick={() => admin.fetchQueue()}>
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
      <span class="material-icons empty-icon" aria-hidden="true">bolt</span>
      {#if admin.queue.length === 0}
        <h3>Activity queue is clear</h3>
        <p>No automated transfers or delay-held releases are active right now.</p>
        <div class="empty-links">
          <Button
            href={resolve('/arr/wanted')}
            variant="primary"
            size="sm"
            icon="playlist_add_check"
          >
            Wanted &amp; Upgrades
          </Button>
          <Button href={resolve('/downloads')} variant="ghost" size="sm" icon="cloud_download">
            All Downloads
          </Button>
        </div>
      {:else}
        <h3>No queue entries match the active filter</h3>
        <div class="empty-links">
          <Button
            variant="ghost"
            size="sm"
            icon="filter_alt_off"
            onclick={() => {
              scope = 'all';
              query = '';
            }}
          >
            Reset Filters
          </Button>
        </div>
      {/if}
    </div>
  {:else if filteredQueue.length > 0}
    <div class="table-shell">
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
          {#each filteredQueue as item (itemRowKey(item.library, item.id))}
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
    <div class="modal-head-wrap">
      <div>
        <h3>Queue Transfer Details</h3>
        <p class="modal-sub">Live acquisition &amp; library import state</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close queue details"
        onclick={() => (inspectedItem = null)}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  {#if inspectedItem}
    {@const stage = humanizeQueueStage(inspectedItem.status, inspectedItem.progress)}
    {@const kindMeta = formatArrMediaKind(inspectedItem.library)}
    {@const traits = extractReleaseTraits(inspectedItem.title)}
    <div class="inspect-stack">
      <div class="inspect-box">
        <small>RELEASE TITLE</small>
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
          <small>MEDIA TYPE</small>
          <b>{kindMeta.label} (#{inspectedItem.id})</b>
        </div>
        <div class="inspect-box">
          <small>CURRENT STAGE</small>
          <Badge variant={stage.variant} size="xs">{stage.label}</Badge>
        </div>
        <div class="inspect-box">
          <small>REMAINING / TOTAL</small>
          <b>
            {formatQueueBytes(inspectedItem.size_left)} / {formatQueueBytes(inspectedItem.size)}
          </b>
        </div>
        <div class="inspect-box">
          <small>ETA</small>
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
      <div class="modal-footer-bar">
        <div>
          <Button
            variant="danger"
            size="sm"
            icon="delete_outline"
            onclick={() => {
              const target = current;
              inspectedItem = null;
              pendingRemove = target;
            }}
          >
            Remove from Queue
          </Button>
        </div>
        <div class="footer-right">
          {#if stage.isHeld}
            <Button
              variant="primary"
              size="sm"
              icon="bolt"
              onclick={async () => {
                const target = current;
                await admin.grabQueueItem(target.id, target.library);
                inspectedItem = null;
              }}
            >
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
    <div class="modal-head-wrap">
      <div>
        <h3>Remove from Queue</h3>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close remove dialog"
        onclick={() => (pendingRemove = null)}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  {#if pendingRemove}
    <p class="confirm-copy">
      Stop and remove <strong>{pendingRemove.title}</strong> from the activity queue?
    </p>
  {/if}

  {#snippet footer()}
    <div class="modal-footer-bar">
      <div></div>
      <div class="footer-right">
        <Button variant="ghost" size="sm" onclick={() => (pendingRemove = null)}>Cancel</Button>
        <Button
          variant="danger"
          size="sm"
          icon="delete_forever"
          loading={admin.queueBusy}
          onclick={async () => {
            const target = pendingRemove;
            if (target) {
              await admin.removeQueueItem(target.id, target.library);
              pendingRemove = null;
            }
          }}
        >
          Remove from Queue
        </Button>
      </div>
    </div>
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
    min-width: 0;
  }

  .ws-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .ws-pill.live {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 35%, transparent);
    background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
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
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
  }

  .mini-counters b.cyan {
    color: var(--cui-primary);
  }

  .mini-counters b.gold {
    color: var(--cui-gold);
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
    gap: 5px;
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

  .pill-count {
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .pill-btn.active .pill-count {
    color: var(--cui-primary);
  }

  .search-field {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 36px;
    padding: 0 0.65rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-tertiary);
  }

  .search-field:focus-within {
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 35%, transparent);
  }

  .search-field .material-icons {
    font-size: 0.95rem;
  }

  .search-field input {
    border: none;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    width: 12.5rem;
    min-height: 28px;
    min-width: 0;
    outline: none;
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

  .empty-panel {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
  }

  .empty-icon {
    font-size: 1.75rem;
    color: var(--cui-primary);
  }

  .empty-panel h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }

  .empty-panel p {
    margin: 0;
    max-width: 60ch;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .empty-links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-top: 4px;
  }

  .skeleton-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-md);
  }

  .skeleton-row {
    display: grid;
    grid-template-columns: 2fr 0.8fr 1fr 1fr 0.8fr;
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

  .sk-bar {
    height: 10px;
  }

  .sk-num {
    width: 4rem;
    justify-self: end;
  }

  /* ── Modals ── */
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
    gap: var(--cui-space-sm);
  }

  .inspect-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .inspect-box {
    display: flex;
    flex-direction: column;
    gap: 5px;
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

  .full-title {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .traits-row {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .trait-pill {
    padding: 1px 6px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-secondary);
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

  .modal-footer-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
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

    .search-field {
      flex: 1 1 100%;
    }

    .search-field input {
      width: 100%;
    }
  }
</style>
