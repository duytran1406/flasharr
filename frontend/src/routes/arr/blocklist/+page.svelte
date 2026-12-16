<script lang="ts">
  /**
   * Embedded Release Blocklist (`/arr/blocklist`) supporting single-row
   * removal, multi-select bulk removal, and full blocklist clearing.
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import admin, {
    formatLibraryLabel,
    itemRowKey,
    matchesLibraryScope,
    type LibraryScopeFilter,
  } from '$lib/stores/arr-admin.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');
  let selectedKeys = $state<Record<string, boolean>>({});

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
        formatLibraryLabel(item.library).toLowerCase().includes(term)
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
      title: 'Release Blocklist',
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

  async function handleClearAll(): Promise<void> {
    await admin.clearBlocklist();
    selectedKeys = {};
  }
</script>

<section class="ops-page" aria-label="Release Blocklist">
  <header class="ops-deck">
    <div class="deck-heading">
      <h2 class="deck-title">Release Blocklist</h2>
      <p class="deck-subtitle">
        Releases rejected after import failure or manual failover in Embedded Movies and Series.
        Unblocking a release permits future RSS sync and wanted searches to consider it again.
      </p>
    </div>

    <div class="deck-actions">
      <button
        type="button"
        class="btn btn-danger"
        onclick={handleRemoveSelected}
        disabled={selectedItems.length === 0 || admin.bulkBlocklistBusy}
      >
        <span class="material-icons" aria-hidden="true">playlist_remove</span>
        <span>
          {selectedItems.length > 0
            ? `Remove Selected (${selectedItems.length})`
            : 'Remove Selected'}
        </span>
      </button>

      <button
        type="button"
        class="btn btn-danger"
        onclick={handleClearAll}
        disabled={admin.blocklist.length === 0 || admin.bulkBlocklistBusy}
      >
        <span class="material-icons" aria-hidden="true">delete_sweep</span>
        <span>{admin.bulkBlocklistBusy ? 'Clearing…' : 'Clear All'}</span>
      </button>

      <button
        type="button"
        class="btn btn-primary"
        onclick={() => admin.fetchBlocklist()}
        disabled={admin.loading}
      >
        <span class="material-icons" aria-hidden="true">refresh</span>
        <span>{admin.loading ? 'Refreshing…' : 'Refresh'}</span>
      </button>
    </div>
  </header>

  <div class="controls-row">
    <div class="scope-group" role="group" aria-label="Filter Movies versus Series">
      {#each SCOPE_OPTIONS as opt (opt.id)}
        <button
          type="button"
          class="scope-btn"
          class:active={scope === opt.id}
          aria-pressed={scope === opt.id}
          onclick={() => (scope = opt.id)}
        >
          <span>{opt.label}</span>
          <span class="scope-count">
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
        placeholder="Filter blocklisted releases…"
        aria-label="Filter blocklisted releases"
      />
    </label>
  </div>

  {#if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Release blocklist could not be loaded.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <button type="button" class="btn" onclick={() => admin.fetchBlocklist()}>Retry</button>
    </div>
  {/if}

  {#if admin.loading && admin.blocklist.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3] as row (row)}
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
  {:else if filteredBlocklist.length === 0}
    <div class="empty-panel">
      <span class="material-icons empty-icon" aria-hidden="true">verified_user</span>
      {#if admin.blocklist.length === 0}
        <h3>Release blocklist is empty</h3>
        <p>
          No releases are currently suppressed. Failed downloads or corrupt media containers that
          trigger automatic failover are recorded here to prevent repeat grabs.
        </p>
        <div class="empty-links">
          <a href={resolve('/arr/history')} class="btn">Inspect Release History</a>
        </div>
      {:else}
        <h3>No blocklisted releases match the active filter</h3>
        <p>Reset the filter to view all {admin.blocklist.length} blocklisted releases.</p>
        <div class="empty-links">
          <button
            type="button"
            class="btn"
            onclick={() => {
              scope = 'all';
              query = '';
            }}
          >
            Reset Filters
          </button>
        </div>
      {/if}
    </div>
  {:else}
    <div class="table-shell">
      <table>
        <thead>
          <tr>
            <th scope="col" class="col-select">
              <input
                type="checkbox"
                class="row-checkbox"
                checked={allVisibleSelected}
                onchange={toggleSelectAllVisible}
                aria-label="Select all visible blocklisted releases"
              />
            </th>
            <th scope="col">Release</th>
            <th scope="col">Library</th>
            <th scope="col">Quality</th>
            <th scope="col" class="col-actions">Action</th>
          </tr>
        </thead>
        <tbody>
          {#each filteredBlocklist as item (itemRowKey(item.library, item.id))}
            {@const key = itemRowKey(item.library, item.id)}
            {@const checked = Boolean(selectedKeys[key])}
            {@const removing = admin.isBlocklistRemoving(item.id, item.library)}
            <tr class:row-selected={checked}>
              <td class="col-select">
                <input
                  type="checkbox"
                  class="row-checkbox"
                  {checked}
                  onchange={() => toggleRow(key)}
                  aria-label={`Select ${item.title}`}
                />
              </td>
              <td class="cell-title">
                <span class="release-title" title={item.title}>{item.title}</span>
                <span class="release-id">#{item.id}</span>
              </td>
              <td>
                <span
                  class="engine-badge"
                  class:movies={item.library.trim().toLowerCase() === 'radarr'}
                >
                  {formatLibraryLabel(item.library)}
                </span>
              </td>
              <td>
                {#if item.quality}
                  <span class="quality-badge">{item.quality}</span>
                {:else}
                  <span class="muted-val">—</span>
                {/if}
              </td>
              <td class="cell-actions">
                <button
                  type="button"
                  class="btn btn-compact btn-danger"
                  onclick={() => handleRemoveSingle(item.id, item.library)}
                  disabled={removing || admin.bulkBlocklistBusy}
                >
                  <span class="material-icons" aria-hidden="true">remove_circle_outline</span>
                  <span>{removing ? 'Removing…' : 'Remove'}</span>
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

  .ops-deck::after,
  .empty-panel::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-gold) 1px, transparent 1px);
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

  .deck-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-2xl);
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
  }

  .deck-subtitle {
    margin: 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    max-width: 68ch;
    line-height: 1.5;
  }

  .deck-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .controls-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }

  .scope-group {
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
  }

  .scope-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .scope-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .scope-btn.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
  }

  .scope-count {
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .scope-btn.active .scope-count {
    color: var(--cui-primary);
  }

  .search-field {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
    color: var(--cui-text-tertiary);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .search-field:focus-within {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .search-field .material-icons {
    font-size: 1rem;
  }

  .search-field input {
    border: none;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    min-width: 13rem;
    outline: none;
  }

  .search-field input::placeholder {
    color: var(--cui-text-tertiary);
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
    padding: var(--cui-space-sm) var(--cui-space-md);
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

  tbody tr.row-selected {
    background: var(--cui-surface-selected);
  }

  tbody tr:last-child td {
    border-bottom: none;
  }

  .col-select {
    width: 3rem;
    text-align: center;
  }

  .row-checkbox {
    width: 18px;
    height: 18px;
    accent-color: var(--cui-primary);
    cursor: pointer;
  }

  .cell-title {
    max-width: 28rem;
  }

  .release-title {
    display: block;
    font-weight: 500;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .release-id {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }

  .engine-badge,
  .quality-badge {
    display: inline-flex;
    align-items: center;
    padding: 2px 8px;
    border-radius: 6px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .engine-badge {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, transparent);
  }

  .engine-badge.movies {
    color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-secondary) 30%, transparent);
  }

  .quality-badge {
    color: var(--cui-gold);
    background: color-mix(in srgb, var(--cui-gold) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 30%, transparent);
  }

  .muted-val {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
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
    text-decoration: none;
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

  .btn-primary {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .btn-primary:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-primary) 22%, transparent);
  }

  .btn-danger {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 35%, transparent);
  }

  .btn-danger:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-danger) 14%, transparent);
    border-color: color-mix(in srgb, var(--cui-danger) 62%, transparent);
  }

  .btn-compact {
    padding: 0 var(--cui-space-sm);
  }

  .empty-panel {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xl) var(--cui-space-lg) calc(var(--cui-space-xl) + 6px);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .empty-icon {
    font-size: 2rem;
    color: var(--cui-gold);
  }

  .empty-panel h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .empty-panel p {
    margin: 0;
    max-width: 62ch;
    font-size: var(--cui-text-sm);
    line-height: 1.55;
    color: var(--cui-text-secondary);
  }

  .empty-links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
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
    padding: var(--cui-space-xs) 0;
  }

  .sk {
    display: block;
    height: 14px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--cui-text-tertiary) 18%, transparent);
  }

  .sk-check {
    width: 18px;
    height: 18px;
    justify-self: center;
  }

  .sk-pill {
    height: 22px;
    width: 5.5rem;
  }

  .sk-btn {
    height: 32px;
    width: 5.5rem;
    justify-self: end;
  }
</style>
