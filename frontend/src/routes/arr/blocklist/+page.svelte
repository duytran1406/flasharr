<!-- Lucian UX/UI Prompt #019 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#019 -->
<script lang="ts">
  import { authStore } from '$lib/stores/auth.svelte';
  import {
    CircleAlert,
    FunnelX,
    History,
    ListChecks,
    LockOpen,
    RefreshCw,
    Search,
    ShieldCheck,
    Trash2,
    X,
  } from 'lucide-svelte';
  import '../operations.css';
  /**
   * Library Ops · Activity Blocklist (`/arr/blocklist`).
   * Authentic Sonarr/Radarr `Activity -> Blocklist` layout:
   *   - Left Operations Cluster: Refresh, Unblock Selected, Clear Blocklist (Modal confirmation)
   *   - Right Filter & Options Cluster: Media Type pills + Search
   *   - Clean scannable table + `<Modal>` Release Block Inspector
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Button, ErrorState, Modal, Tag } from '@media-set/core-ui';
  import type { BlocklistItemDto } from '$lib/api/generated/BlocklistItemDto';
  import {
    extractReleaseTraits,
    formatArrMediaKind,
    humanizeBlocklistReason,
  } from '$lib/components/arr/arrOpsHelpers';
  import BlocklistRow from '$lib/components/arr/BlocklistRow.svelte';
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

  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');
  let currentPage = $state(1);
  let pageSize = $state<number>(OPS_PAGE_SIZE_DEFAULT);
  let selectedKeys = $state<Record<string, boolean>>({});
  let confirmClearAll = $state(false);
  let inspectedItem = $state<BlocklistItemDto | null>(null);

  const SCOPE_OPTIONS: readonly { id: LibraryScopeFilter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'movies', label: 'Movies' },
    { id: 'series', label: 'Series' },
  ];

  const movieCount = $derived(
    admin.blocklist.filter((item) => matchesLibraryScope(item.library, 'movies')).length,
  );

  const seriesCount = $derived(
    admin.blocklist.filter((item) => matchesLibraryScope(item.library, 'series')).length,
  );

  const filteredBlocklist = $derived.by(() => {
    const term = query.trim().toLowerCase();
    return admin.blocklist.filter((item) => {
      if (!matchesLibraryScope(item.library, scope)) return false;
      if (!term) return true;
      return (
        item.title.toLowerCase().includes(term) ||
        (item.quality ?? '').toLowerCase().includes(term) ||
        formatArrMediaKind(item.library).label.toLowerCase().includes(term)
      );
    });
  });

  const paged = $derived(paginateWantedRows(filteredBlocklist, currentPage, pageSize));
  const tableSlots = $derived(computeTableSlots(pageSize, paged.totalItems, paged.totalPages));

  let prevFilterSig = '';
  $effect(() => {
    const sig = `${scope}|${query}|${pageSize}`;
    if (prevFilterSig && sig !== prevFilterSig) {
      currentPage = 1;
    }
    prevFilterSig = sig;
  });

  const selectedItems = $derived(
    admin.blocklist.filter((item) => Boolean(selectedKeys[itemRowKey(item.library, item.id)])),
  );

  const allVisibleSelected = $derived(
    paged.items.length > 0 &&
      paged.items.every((item) => Boolean(selectedKeys[itemRowKey(item.library, item.id)])),
  );

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'block',
      title: 'Blocked releases',
      accent: 'var(--cui-warning)',
    });
    void admin.fetchBlocklist();
  });

  function toggleRow(key: string): void {
    const next = { ...selectedKeys };
    if (next[key]) delete next[key];
    else next[key] = true;
    selectedKeys = next;
  }

  function toggleSelectAllVisible(): void {
    const next = { ...selectedKeys };
    if (allVisibleSelected) {
      for (const item of paged.items) {
        delete next[itemRowKey(item.library, item.id)];
      }
    } else {
      for (const item of paged.items) {
        next[itemRowKey(item.library, item.id)] = true;
      }
    }
    selectedKeys = next;
  }

  async function handleRemoveSingle(id: number, library: string): Promise<void> {
    const key = itemRowKey(library, id);
    await admin.removeBlocklistItem(id, library);
    if (selectedKeys[key]) {
      const next = { ...selectedKeys };
      delete next[key];
      selectedKeys = next;
    }
  }

  async function handleRemoveSelected(): Promise<void> {
    if (selectedItems.length === 0) return;
    const targets = selectedItems.map((item) => ({ id: item.id, library: item.library }));
    await admin.removeBlocklistItems(targets);
    selectedKeys = {};
  }

  async function handleConfirmClearAll(): Promise<void> {
    await admin.clearBlocklist();
    selectedKeys = {};
    confirmClearAll = false;
  }
</script>

<svelte:head>
  <title>Library Ops · Blocked Releases - Flasharr</title>
</svelte:head>

<section class="ops-page glass-panel" aria-label="Release Blocklist">
  <div class="arr-toolbar" role="toolbar" aria-label="Blocklist operations and filters">
    <div class="ops-cluster" role="group" aria-label="Blocklist operations">
      <Button
        variant="secondary"
        size="sm"
        loading={admin.loading}
        onclick={() => admin.fetchBlocklist()}
        ><RefreshCw size={16} aria-hidden="true" />
        Refresh
      </Button>

      {#if !authStore.isViewer}
        <Button
          variant="ghost"
          size="sm"
          disabled={selectedItems.length === 0 || admin.bulkBlocklistBusy}
          onclick={handleRemoveSelected}
          ><LockOpen size={16} aria-hidden="true" />
          {selectedItems.length > 0
            ? `Unblock Selected (${selectedItems.length})`
            : 'Unblock Selected'}
        </Button>

        <Button
          variant="danger"
          size="sm"
          disabled={admin.blocklist.length === 0 || admin.bulkBlocklistBusy}
          onclick={() => (confirmClearAll = true)}
          ><Trash2 size={16} aria-hidden="true" />
          Clear Blocklist
        </Button>
      {/if}
    </div>

    <div class="filter-cluster" role="group" aria-label="Blocklist filters">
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
                ? admin.blocklist.length
                : opt.id === 'movies'
                  ? movieCount
                  : seriesCount}
            </span>
          </button>
        {/each}
      </div>

      <label class="search-field">
        <Search size={18} aria-hidden="true" />
        <input
          type="search"
          bind:value={query}
          placeholder="Filter blocked releases…"
          aria-label="Filter blocklisted releases"
        />
      </label>
    </div>
  </div>

  {#if admin.error && admin.blocklist.length === 0}
    <ErrorState
      title="Blocked releases could not be loaded"
      message={admin.error}
      showRetry
      onRetry={() => admin.fetchBlocklist()}
    />
  {:else if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <CircleAlert size={16} aria-hidden="true" />
        <div>
          <strong>Blocklist refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" onclick={() => admin.fetchBlocklist()}
        ><RefreshCw size={16} aria-hidden="true" />
        Retry
      </Button>
    </div>
  {/if}

  {#if admin.loading && admin.blocklist.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3] as idx (idx)}
          <div class="skeleton-row">
            <span class="sk sk-check"></span>
            <span class="sk"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-btn"></span>
          </div>
        {/each}
      </div>
    </div>
  {:else if !admin.error && filteredBlocklist.length === 0}
    <div class="empty-panel">
      <span class="empty-icon"><ShieldCheck size={26} aria-hidden="true" /></span>
      {#if admin.blocklist.length === 0}
        <h3>No releases are blocked</h3>
        <p>
          Bad or corrupt releases recorded after an import failure appear here so automatic searches
          skip them.
        </p>
        <div class="empty-links">
          <Button href={resolve('/arr/history')} variant="ghost" size="sm"
            ><History size={16} aria-hidden="true" />
            Import History
          </Button>
          <Button href={resolve('/arr/wanted')} variant="ghost" size="sm"
            ><ListChecks size={16} aria-hidden="true" />
            Wanted &amp; Upgrades
          </Button>
        </div>
      {:else}
        <h3>No blocked releases match your current filter</h3>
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
  {:else if filteredBlocklist.length > 0}
    <div class="table-shell" style={`--cui-table-slots: ${tableSlots};`}>
      <table>
        <thead>
          <tr>
            <th scope="col" class="col-select">
              <label class="checkbox-hit">
                <input
                  type="checkbox"
                  class="row-checkbox"
                  checked={allVisibleSelected}
                  onchange={toggleSelectAllVisible}
                  aria-label="Select all visible blocklisted releases"
                />
              </label>
            </th>
            <th scope="col">Blocked Release</th>
            <th scope="col">Type</th>
            <th scope="col">Quality</th>
            <th scope="col" class="col-actions">Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each paged.items as item (itemRowKey(item.library, item.id))}
            {@const key = itemRowKey(item.library, item.id)}
            <BlocklistRow
              {item}
              checked={Boolean(selectedKeys[key])}
              removing={admin.isBlocklistRemoving(item.id, item.library)}
              disabled={admin.bulkBlocklistBusy}
              onToggleSelect={() => toggleRow(key)}
              onRemove={handleRemoveSingle}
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
        ariaLabel="Blocklist table pagination"
      />
    </div>
  {/if}
</section>

<!-- Clear All Blocklist Confirmation Modal -->
<Modal
  open={confirmClearAll}
  onClose={() => {
    if (!admin.bulkBlocklistBusy) confirmClearAll = false;
  }}
  maxWidth="460px"
  accent="var(--cui-danger)"
  ariaLabel="Clear Entire Blocklist"
>
  {#snippet header()}
    <div class="ops-modal-head">
      <div>
        <h3 class="modal-title">Clear Blocklist</h3>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close clear blocklist dialog"
        disabled={admin.bulkBlocklistBusy}
        onclick={() => (confirmClearAll = false)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <p class="confirm-copy">
    Clear all <strong>{admin.blocklist.length}</strong> blocked
    {admin.blocklist.length === 1 ? 'release' : 'releases'}? Every suppressed release will become
    eligible for future RSS syncs and Wanted searches again.
  </p>

  {#snippet footer()}
    <div class="ops-modal-footer">
      <div></div>
      <div class="ops-footer-actions">
        <Button
          variant="ghost"
          size="sm"
          disabled={admin.bulkBlocklistBusy}
          onclick={() => (confirmClearAll = false)}
        >
          Cancel
        </Button>
        <Button
          variant="danger"
          size="sm"
          loading={admin.bulkBlocklistBusy}
          onclick={handleConfirmClearAll}
          ><Trash2 size={16} aria-hidden="true" />
          Clear Blocklist
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<!-- Blocked Release Inspector Modal -->
<Modal
  open={inspectedItem !== null}
  onClose={() => (inspectedItem = null)}
  maxWidth="560px"
  accent="var(--cui-warning)"
  ariaLabel="Blocked Release Details"
>
  {#snippet header()}
    <div class="ops-modal-head">
      <div>
        <h3 class="modal-title">Blocked Release Details</h3>
        <p class="ops-modal-sub">Skipped automatically by RSS and Wanted searches</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close blocked release details"
        onclick={() => (inspectedItem = null)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if inspectedItem}
    {@const kindMeta = formatArrMediaKind(inspectedItem.library)}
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
          <small>Quality</small>
          <Tag variant="format" size="xs" label={inspectedItem.quality ?? 'Any tier'} />
        </div>
      </div>

      <div class="inspect-box">
        <small>Block reason</small>
        <p class="reason-copy">{humanizeBlocklistReason(inspectedItem.quality)}</p>
      </div>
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
            loading={admin.isBlocklistRemoving(current.id, current.library)}
            onclick={async () => {
              const target = current;
              await handleRemoveSingle(target.id, target.library);
              inspectedItem = null;
            }}
            ><LockOpen size={16} aria-hidden="true" />
            Unblock Release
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
  .skeleton-row {
    display: grid;
    grid-template-columns: 2.5rem 2.4fr 0.8fr 0.8fr 0.8fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: 4px 0;
  }

  /* ── Modals ── */

  .confirm-copy,
  .reason-copy {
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
