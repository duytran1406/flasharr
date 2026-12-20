<script lang="ts">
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
  import LibraryOpsNav from '$lib/components/arr/LibraryOpsNav.svelte';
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

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'history',
      title: 'Import & Upgrade History',
      accent: 'var(--cui-secondary)',
    });
    void admin.fetchHistory();
  });
</script>

<svelte:head>
  <title>Library Ops · Import &amp; Upgrade History - Flasharr</title>
</svelte:head>

<section class="ops-page" aria-label="Release and Upgrade History">
  <LibraryOpsNav active="history" />

  <div class="arr-toolbar" role="toolbar" aria-label="History operations and filters">
    <div class="ops-cluster" role="group" aria-label="History operations">
      <Button
        variant="secondary"
        size="sm"
        icon="refresh"
        loading={admin.loading}
        onclick={() => admin.fetchHistory()}
      >
        Refresh
      </Button>

      <Button href={resolve('/arr/blocklist')} variant="ghost" size="sm" icon="block">
        Blocklist
      </Button>
    </div>

    <div class="filter-cluster" role="group" aria-label="History filters">
      <div class="pill-group" role="group" aria-label="Filter by history event">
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
            <span>{opt.label}</span>
            <span class="pill-count">{count}</span>
          </button>
        {/each}
      </div>

      <div class="pill-group" role="group" aria-label="Filter media type">
        {#each SCOPE_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="pill-btn"
            class:active={scope === opt.id}
            aria-pressed={scope === opt.id}
            onclick={() => (scope = opt.id)}
          >
            {opt.label}
          </button>
        {/each}
      </div>

      <label class="search-field">
        <span class="material-icons" aria-hidden="true">search</span>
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
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Import history refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" icon="refresh" onclick={() => admin.fetchHistory()}>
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
      <span class="material-icons empty-icon" aria-hidden="true">history</span>
      {#if admin.history.length === 0}
        <h3>No grabs or imports recorded yet</h3>
        <p>
          Automated grabs, verified imports, quality upgrades, and failures appear here as they run.
        </p>
        <div class="empty-links">
          <Button
            href={resolve('/arr/wanted')}
            variant="primary"
            size="sm"
            icon="playlist_add_check"
          >
            Wanted &amp; Upgrades
          </Button>
          <Button href={resolve('/search')} variant="ghost" size="sm" icon="manage_search">
            Smart Search
          </Button>
        </div>
      {:else}
        <h3>No history events match your current filter</h3>
        <div class="empty-links">
          <Button
            variant="ghost"
            size="sm"
            icon="filter_alt_off"
            onclick={() => {
              eventFilter = 'all';
              scope = 'all';
              query = '';
            }}
          >
            Reset Filters
          </Button>
        </div>
      {/if}
    </div>
  {:else if filteredHistory.length > 0}
    <div class="table-shell">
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
          {#each filteredHistory as item (itemRowKey(item.library, item.id))}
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
  {/if}
</section>

<!-- History Event Inspector Modal -->
<Modal
  open={inspectedItem !== null}
  onClose={() => (inspectedItem = null)}
  maxWidth="580px"
  accent="var(--cui-secondary)"
  ariaLabel="History Event Details"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>History Event Details</h3>
        <p class="modal-sub">Automated grab, import, or failover audit record</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close history details"
        onclick={() => (inspectedItem = null)}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  {#if inspectedItem}
    {@const kindMeta = formatArrMediaKind(inspectedItem.library)}
    {@const eventMeta = humanizeHistoryEvent(inspectedItem.event_type, inspectedItem.failed)}
    {@const traits = extractReleaseTraits(inspectedItem.title)}
    <div class="inspect-stack">
      <div class="inspect-box">
        <small>RELEASE TITLE</small>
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
          <small>MEDIA TYPE</small>
          <b>{kindMeta.label} (#{inspectedItem.id})</b>
        </div>
        <div class="inspect-box">
          <small>EVENT</small>
          <Badge variant={eventMeta.variant} size="xs">{eventMeta.label}</Badge>
        </div>
        <div class="inspect-box">
          <small>QUALITY TIER</small>
          <b>{inspectedItem.quality ?? 'Auto-detected'}</b>
        </div>
      </div>

      {#if inspectedItem.downloaded}
        <div class="inspect-box">
          <small>PLACED FILE / ACQUISITION</small>
          <code class="full-code">{inspectedItem.downloaded}</code>
        </div>
      {/if}

      <p class="explain-copy">{eventMeta.explanation}</p>
    </div>
  {/if}

  {#snippet footer()}
    {#if inspectedItem}
      {@const current = inspectedItem}
      <div class="modal-footer-bar">
        <div>
          <Button
            variant="danger"
            size="sm"
            icon="report_problem"
            loading={admin.isHistoryResolving(current.id, current.library)}
            onclick={async () => {
              const target = current;
              await admin.resolveFailedImport(target.id, target.library);
              inspectedItem = null;
            }}
          >
            Block &amp; Search Again (Mark Failed)
          </Button>
        </div>
        <div class="footer-right">
          <Button variant="primary" size="sm" onclick={() => (inspectedItem = null)}>Close</Button>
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
    min-width: 0;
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

  .pill-btn.danger-chip {
    color: var(--cui-danger);
  }

  .pill-btn.danger-chip.active {
    color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 14%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-danger) 45%, transparent);
  }

  .pill-count {
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .pill-btn.active .pill-count {
    color: currentColor;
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
    width: 12rem;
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
    color: var(--cui-secondary);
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
    grid-template-columns: 2fr 0.7fr 0.9fr 0.8fr 1.3fr 0.9fr;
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

  .sk-pill {
    width: 5rem;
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
    gap: var(--cui-space-sm);
  }

  .inspect-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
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

  .full-code {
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

  .explain-copy {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    color: var(--cui-text-secondary);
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
