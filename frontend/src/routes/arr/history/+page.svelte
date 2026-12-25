<!-- Lucian UX/UI Prompt #019 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#019 -->
<script lang="ts">
  import {
    Ban,
    CircleAlert,
    FunnelX,
    History,
    ListChecks,
    RefreshCw,
    Search,
    TriangleAlert,
    X,
  } from 'lucide-svelte';
  import '../operations.css';
  /**
   * Library Ops · Activity History (`/arr/history`).
   * Authentic Sonarr/Radarr `Activity -> History` layout:
   *   - Left Operations Cluster: Refresh, Blocklist shortcut
   *   - Right Filter & Options Cluster: Event bucket pills, Media type pills, Search
   *   - Clean scannable table + `<Modal>` History Event Inspector with `Block & Search Again`
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, ErrorState, Modal } from '@media-set/core-ui';
  import type { HistoryItemDto } from '$lib/api/generated/HistoryItemDto';
  import {
    extractReleaseTraits,
    formatArrMediaKind,
    humanizeHistoryEvent,
  } from '$lib/components/arr/arrOpsHelpers';
  import HistoryRow from '$lib/components/arr/HistoryRow.svelte';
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

  type EventFilter = 'all' | 'grabbed' | 'imported' | 'failed';

  let eventFilter = $state<EventFilter>('all');
  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');
  let currentPage = $state(1);
  let pageSize = $state<number>(OPS_PAGE_SIZE_DEFAULT);
  let inspectedItem = $state<HistoryItemDto | null>(null);

  const EVENT_FILTERS: readonly { id: EventFilter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'grabbed', label: 'Grabbed' },
    { id: 'imported', label: 'Imported' },
    { id: 'failed', label: 'Failed' },
  ];

  const SCOPE_OPTIONS: readonly { id: LibraryScopeFilter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'movies', label: 'Movies' },
    { id: 'series', label: 'Series' },
  ];

  const failedCount = $derived(
    admin.history.filter(
      (item) => humanizeHistoryEvent(item.event_type, item.failed).bucket === 'failed',
    ).length,
  );

  const grabbedCount = $derived(
    admin.history.filter(
      (item) => humanizeHistoryEvent(item.event_type, item.failed).bucket === 'grabbed',
    ).length,
  );

  const importedCount = $derived(
    admin.history.filter(
      (item) => humanizeHistoryEvent(item.event_type, item.failed).bucket === 'imported',
    ).length,
  );

  const filteredHistory = $derived.by(() => {
    const term = query.trim().toLowerCase();
    return admin.history.filter((item) => {
      if (!matchesLibraryScope(item.library, scope)) return false;
      const meta = humanizeHistoryEvent(item.event_type, item.failed);
      if (eventFilter !== 'all' && meta.bucket !== eventFilter) return false;
      if (!term) return true;
      return (
        item.title.toLowerCase().includes(term) ||
        meta.label.toLowerCase().includes(term) ||
        (item.quality ?? '').toLowerCase().includes(term) ||
        (item.downloaded ?? '').toLowerCase().includes(term)
      );
    });
  });

  const paged = $derived(paginateWantedRows(filteredHistory, currentPage, pageSize));
  const tableSlots = $derived(computeTableSlots(pageSize, paged.totalItems, paged.totalPages));

  let prevFilterSig = '';
  $effect(() => {
    const sig = `${eventFilter}|${scope}|${query}|${pageSize}`;
    if (prevFilterSig && sig !== prevFilterSig) {
      currentPage = 1;
    }
    prevFilterSig = sig;
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'history',
      title: 'Import & upgrade history',
      accent: 'var(--cui-success)',
    });
    void admin.fetchHistory();
  });
</script>

<svelte:head>
  <title>Library Ops · Import &amp; Upgrade History - Flasharr</title>
</svelte:head>

<section class="ops-page glass-panel" aria-label="Release and Upgrade History">
  <div class="arr-toolbar" role="toolbar" aria-label="History operations and filters">
    <div class="ops-cluster" role="group" aria-label="History operations">
      <Button
        variant="secondary"
        size="sm"
        loading={admin.loading}
        onclick={() => admin.fetchHistory()}
        ><RefreshCw size={16} aria-hidden="true" />
        Refresh
      </Button>

      <Button href={resolve('/arr/blocklist')} variant="ghost" size="sm"
        ><Ban size={16} aria-hidden="true" />
        Blocklist
      </Button>
    </div>

    <div class="filter-cluster" role="group" aria-label="History filters">
      <div class="pill-group u019" role="group" aria-label="Filter by history event">
        {#each EVENT_FILTERS as opt (opt.id)}
          {@const count =
            opt.id === 'all'
              ? admin.history.length
              : opt.id === 'grabbed'
                ? grabbedCount
                : opt.id === 'imported'
                  ? importedCount
                  : failedCount}
          <button
            type="button"
            class="pill-btn"
            class:active={eventFilter === opt.id}
            class:danger-chip={opt.id === 'failed' && failedCount > 0}
            aria-pressed={eventFilter === opt.id}
            onclick={() => (eventFilter = opt.id)}
          >
            <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
            <span>{opt.label}</span>
            <span class="pill-count">{count}</span>
          </button>
        {/each}
      </div>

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
            {opt.label}
          </button>
        {/each}
      </div>

      <label class="search-field">
        <Search size={18} aria-hidden="true" />
        <input
          type="search"
          bind:value={query}
          placeholder="Filter release, quality, path…"
          aria-label="Filter release history"
        />
      </label>
    </div>
  </div>

  {#if admin.error && admin.history.length === 0}
    <ErrorState
      title="Import history could not be loaded"
      message={admin.error}
      showRetry
      onRetry={() => admin.fetchHistory()}
    />
  {:else if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <CircleAlert size={16} aria-hidden="true" />
        <div>
          <strong>Import history refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" onclick={() => admin.fetchHistory()}
        ><RefreshCw size={16} aria-hidden="true" />
        Retry
      </Button>
    </div>
  {/if}

  {#if admin.loading && admin.history.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3, 4] as idx (idx)}
          <div class="skeleton-row">
            <span class="sk"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-pill"></span>
            <span class="sk"></span>
            <span class="sk sk-btn"></span>
          </div>
        {/each}
      </div>
    </div>
  {:else if !admin.error && filteredHistory.length === 0}
    <div class="empty-panel">
      <span class="empty-icon"><History size={26} aria-hidden="true" /></span>
      {#if admin.history.length === 0}
        <h3>No grabs or imports recorded yet</h3>
        <p>
          Automated grabs, verified imports, quality upgrades, and failures appear here as they run.
        </p>
        <div class="empty-links">
          <Button href={resolve('/arr/wanted')} variant="primary" size="sm"
            ><ListChecks size={16} aria-hidden="true" />
            Wanted &amp; Upgrades
          </Button>
          <Button href={resolve('/discover')} variant="ghost" size="sm"
            ><Search size={16} aria-hidden="true" />
            Discover
          </Button>
        </div>
      {:else}
        <h3>No history events match your current filter</h3>
        <div class="empty-links">
          <Button
            variant="ghost"
            size="sm"
            onclick={() => {
              eventFilter = 'all';
              scope = 'all';
              query = '';
            }}
            ><FunnelX size={16} aria-hidden="true" />
            Reset Filters
          </Button>
        </div>
      {/if}
    </div>
  {:else if filteredHistory.length > 0}
    <div class="table-shell" style={`--cui-table-slots: ${tableSlots};`}>
      <table>
        <thead>
          <tr>
            <th scope="col">Release</th>
            <th scope="col">Type</th>
            <th scope="col">Event</th>
            <th scope="col">Quality</th>
            <th scope="col">Destination / Source</th>
            <th scope="col" class="col-actions">Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each paged.items as item (itemRowKey(item.library, item.id))}
            <HistoryRow
              {item}
              resolving={admin.isHistoryResolving(item.id, item.library)}
              onMarkFailed={(id, lib) => admin.resolveFailedImport(id, lib)}
              onInspect={(target) => (inspectedItem = target)}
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
        ariaLabel="History table pagination"
      />
    </div>
  {/if}
</section>

<!-- History Event Inspector Modal -->
<Modal
  open={inspectedItem !== null}
  onClose={() => (inspectedItem = null)}
  maxWidth="580px"
  accent="var(--cui-success)"
  ariaLabel="History Event Details"
>
  {#snippet header()}
    <div class="ops-modal-head">
      <div>
        <h3 class="modal-title">History event details</h3>
        <p class="ops-modal-sub">Automated grab, import, or failover audit record</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close history details"
        onclick={() => (inspectedItem = null)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if inspectedItem}
    {@const kindMeta = formatArrMediaKind(inspectedItem.library)}
    {@const eventMeta = humanizeHistoryEvent(inspectedItem.event_type, inspectedItem.failed)}
    {@const traits = extractReleaseTraits(inspectedItem.title)}
    <div class="ops-inspector inspect-stack">
      <div class="inspect-box">
        <small>Release title</small>
        <code class="full-code">{inspectedItem.title}</code>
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
          <small>Event</small>
          <Badge variant={eventMeta.variant} size="xs">{eventMeta.label}</Badge>
        </div>
        <div class="inspect-box">
          <small>Quality tier</small>
          <b>{inspectedItem.quality ?? 'Auto-detected'}</b>
        </div>
      </div>

      {#if inspectedItem.downloaded}
        <div class="inspect-box">
          <small>Placed file / acquisition</small>
          <code class="full-code">{inspectedItem.downloaded}</code>
        </div>
      {/if}

      <p class="explain-copy">{eventMeta.explanation}</p>
    </div>
  {/if}

  {#snippet footer()}
    {#if inspectedItem}
      {@const current = inspectedItem}
      <div class="ops-modal-footer">
        <div>
          <Button
            variant="danger"
            size="sm"
            loading={admin.isHistoryResolving(current.id, current.library)}
            onclick={async () => {
              const target = current;
              await admin.resolveFailedImport(target.id, target.library);
              inspectedItem = null;
            }}
            ><TriangleAlert size={16} aria-hidden="true" />
            Block &amp; Search Again (Mark Failed)
          </Button>
        </div>
        <div class="ops-footer-actions">
          <Button variant="primary" size="sm" onclick={() => (inspectedItem = null)}>Close</Button>
        </div>
      </div>
    {/if}
  {/snippet}
</Modal>

<style>
  .pill-btn.danger-chip {
    color: var(--cui-danger);
  }

  .pill-btn.danger-chip.active {
    color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 14%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-danger) 45%, transparent);
  }

  .skeleton-row {
    display: grid;
    grid-template-columns: 2fr 0.7fr 0.9fr 0.8fr 1.3fr 0.9fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: 4px 0;
  }

  /* ── Modal ── */

  .explain-copy {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }
</style>
