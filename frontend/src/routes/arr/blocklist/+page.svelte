<script lang="ts">
  /**
   * Library Ops · Activity Blocklist (`/arr/blocklist`).
   * Authentic Sonarr/Radarr `Activity -> Blocklist` layout:
   *   - Left Operations Cluster: Refresh, Unblock Selected, Clear Blocklist (Modal confirmation)
   *   - Right Filter & Options Cluster: Media Type pills + Search
   *   - Clean scannable table + `<Modal>` Release Block Inspector
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, ErrorState, Modal } from '@media-set/core-ui';
  import type { BlocklistItemDto } from '$lib/api/generated/BlocklistItemDto';
  import {
    extractReleaseTraits,
    formatArrMediaKind,
    humanizeBlocklistReason,
  } from '$lib/components/arr/arrOpsHelpers';
  import BlocklistRow from '$lib/components/arr/BlocklistRow.svelte';
  import LibraryOpsNav from '$lib/components/arr/LibraryOpsNav.svelte';
  import admin, {
    itemRowKey,
    matchesLibraryScope,
    type LibraryScopeFilter,
  } from '$lib/stores/arr-admin.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');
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

  const selectedItems = $derived(
    admin.blocklist.filter((item) => Boolean(selectedKeys[itemRowKey(item.library, item.id)])),
  );

  const allVisibleSelected = $derived(
    filteredBlocklist.length > 0 &&
      filteredBlocklist.every((item) => Boolean(selectedKeys[itemRowKey(item.library, item.id)])),
  );

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'block',
      title: 'Blocked Releases',
      accent: 'var(--cui-gold)',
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
      for (const item of filteredBlocklist) {
        delete next[itemRowKey(item.library, item.id)];
      }
    } else {
      for (const item of filteredBlocklist) {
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

<section class="ops-page" aria-label="Release Blocklist">
  <LibraryOpsNav active="blocklist" />

  <div class="arr-toolbar" role="toolbar" aria-label="Blocklist operations and filters">
    <div class="ops-cluster" role="group" aria-label="Blocklist operations">
      <Button
        variant="secondary"
        size="sm"
        icon="refresh"
        loading={admin.loading}
        onclick={() => admin.fetchBlocklist()}
      >
        Refresh
      </Button>

      <Button
        variant="ghost"
        size="sm"
        icon="lock_open"
        disabled={selectedItems.length === 0 || admin.bulkBlocklistBusy}
        onclick={handleRemoveSelected}
      >
        {selectedItems.length > 0
          ? `Unblock Selected (${selectedItems.length})`
          : 'Unblock Selected'}
      </Button>

      <Button
        variant="danger"
        size="sm"
        icon="delete_sweep"
        disabled={admin.blocklist.length === 0 || admin.bulkBlocklistBusy}
        onclick={() => (confirmClearAll = true)}
      >
        Clear Blocklist
      </Button>
    </div>

    <div class="filter-cluster" role="group" aria-label="Blocklist filters">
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
                ? admin.blocklist.length
                : opt.id === 'movies'
                  ? movieCount
                  : seriesCount}
            </span>
          </button>
        {/each}
      </div>

      <label class="search-field">
        <span class="material-icons" aria-hidden="true">search</span>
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
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Blocklist refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" icon="refresh" onclick={() => admin.fetchBlocklist()}>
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
      <span class="material-icons empty-icon" aria-hidden="true">verified_user</span>
      {#if admin.blocklist.length === 0}
        <h3>No releases are blocked</h3>
        <p>
          Bad or corrupt releases recorded after an import failure appear here so automatic searches
          skip them.
        </p>
        <div class="empty-links">
          <Button href={resolve('/arr/history')} variant="ghost" size="sm" icon="history">
            Import History
          </Button>
          <Button href={resolve('/arr/wanted')} variant="ghost" size="sm" icon="playlist_add_check">
            Wanted &amp; Upgrades
          </Button>
        </div>
      {:else}
        <h3>No blocked releases match your current filter</h3>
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
  {:else if filteredBlocklist.length > 0}
    <div class="table-shell">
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
          {#each filteredBlocklist as item (itemRowKey(item.library, item.id))}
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
    <div class="modal-head-wrap">
      <div>
        <h3>Clear Blocklist</h3>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close clear blocklist dialog"
        disabled={admin.bulkBlocklistBusy}
        onclick={() => (confirmClearAll = false)}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  <p class="confirm-copy">
    Clear all <strong>{admin.blocklist.length}</strong> blocked
    {admin.blocklist.length === 1 ? 'release' : 'releases'}? Every suppressed release will become
    eligible for future RSS syncs and Wanted searches again.
  </p>

  {#snippet footer()}
    <div class="modal-footer-bar">
      <div></div>
      <div class="footer-right">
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
          icon="delete_sweep"
          loading={admin.bulkBlocklistBusy}
          onclick={handleConfirmClearAll}
        >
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
  accent="var(--cui-gold)"
  ariaLabel="Blocked Release Details"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>Blocked Release Details</h3>
        <p class="modal-sub">Skipped automatically by RSS and Wanted searches</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close blocked release details"
        onclick={() => (inspectedItem = null)}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  {#if inspectedItem}
    {@const kindMeta = formatArrMediaKind(inspectedItem.library)}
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
          <small>QUALITY</small>
          <Badge variant="warning" size="xs">{inspectedItem.quality ?? 'Any tier'}</Badge>
        </div>
      </div>

      <div class="inspect-box">
        <small>BLOCK REASON</small>
        <p class="reason-copy">{humanizeBlocklistReason(inspectedItem.quality)}</p>
      </div>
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
            icon="lock_open"
            loading={admin.isBlocklistRemoving(current.id, current.library)}
            onclick={async () => {
              const target = current;
              await handleRemoveSingle(target.id, target.library);
              inspectedItem = null;
            }}
          >
            Unblock Release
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

  .col-select {
    width: 3rem;
    text-align: center;
  }

  .checkbox-hit {
    display: inline-grid;
    place-items: center;
    min-width: 28px;
    min-height: 28px;
    cursor: pointer;
  }

  .row-checkbox {
    width: 24px;
    height: 24px;
    margin: 0;
    accent-color: var(--cui-primary);
    cursor: pointer;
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
    color: var(--cui-gold);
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
    grid-template-columns: 2.5rem 2.4fr 0.8fr 0.8fr 0.8fr;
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

  .sk-check {
    width: 18px;
    height: 18px;
    justify-self: center;
  }

  .sk-pill {
    width: 5rem;
  }

  .sk-btn {
    width: 5.5rem;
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
