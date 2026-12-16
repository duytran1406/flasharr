<script lang="ts">
  /**
   * Embedded Release & Upgrade History (`/arr/history`) with failed-import
   * retry and automated release failover (`resolveFailedImport`).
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

  type EventFilter = 'all' | 'grabbed' | 'imported' | 'failed';

  let eventFilter = $state<EventFilter>('all');
  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');

  const EVENT_FILTERS: readonly { id: EventFilter; label: string }[] = [
    { id: 'all', label: 'All Events' },
    { id: 'grabbed', label: 'Grabbed' },
    { id: 'imported', label: 'Imported / Upgraded' },
    { id: 'failed', label: 'Failed' },
  ];

  const SCOPE_OPTIONS: readonly { id: LibraryScopeFilter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'movies', label: 'Movies' },
    { id: 'series', label: 'Series' },
  ];

  function classifyEvent(
    eventType: string,
    failed: boolean,
  ): 'grabbed' | 'imported' | 'failed' | 'other' {
    const normalized = eventType.trim().toLowerCase();
    if (failed || normalized.includes('fail')) return 'failed';
    if (normalized.includes('grab')) return 'grabbed';
    if (normalized.includes('import') || normalized.includes('upgrade')) return 'imported';
    return 'other';
  }

  const failedCount = $derived(
    admin.history.filter((item) => classifyEvent(item.event_type, item.failed) === 'failed').length,
  );

  const grabbedCount = $derived(
    admin.history.filter((item) => classifyEvent(item.event_type, item.failed) === 'grabbed')
      .length,
  );

  const importedCount = $derived(
    admin.history.filter((item) => classifyEvent(item.event_type, item.failed) === 'imported')
      .length,
  );

  const filteredHistory = $derived.by(() => {
    const term = query.trim().toLowerCase();
    return admin.history.filter((item) => {
      if (!matchesLibraryScope(item.library, scope)) return false;
      if (eventFilter !== 'all') {
        const bucket = classifyEvent(item.event_type, item.failed);
        if (bucket !== eventFilter) return false;
      }
      if (!term) return true;
      return (
        item.title.toLowerCase().includes(term) ||
        item.event_type.toLowerCase().includes(term) ||
        (item.quality ?? '').toLowerCase().includes(term) ||
        (item.downloaded ?? '').toLowerCase().includes(term)
      );
    });
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'history',
      title: 'Release & Upgrade History',
      accent: 'var(--cui-secondary)',
    });
    void admin.fetchHistory();
  });
</script>

<section class="ops-page" aria-label="Release and Upgrade History">
  <header class="ops-deck">
    <div class="deck-heading">
      <h2 class="deck-title">Release &amp; Upgrade History</h2>
      <p class="deck-subtitle">
        Audit trail of automated grabs, single-best-edition upgrades, and failed imports across
        Embedded Movies and Series. Trigger failover on any bad release to blocklist it and search
        for the next candidate.
      </p>
    </div>

    <div class="deck-actions">
      <a href={resolve('/arr/blocklist')} class="btn">
        <span class="material-icons" aria-hidden="true">block</span>
        <span>Blocklist</span>
      </a>
      <button
        type="button"
        class="btn btn-primary"
        onclick={() => admin.fetchHistory()}
        disabled={admin.loading}
      >
        <span class="material-icons" aria-hidden="true">refresh</span>
        <span>{admin.loading ? 'Refreshing…' : 'Refresh'}</span>
      </button>
    </div>
  </header>

  <div class="controls-row">
    <div class="event-group" role="group" aria-label="Filter by history event">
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
          class="filter-btn"
          class:active={eventFilter === opt.id}
          class:danger-chip={opt.id === 'failed' && failedCount > 0}
          aria-pressed={eventFilter === opt.id}
          onclick={() => (eventFilter = opt.id)}
        >
          <span>{opt.label}</span>
          <span class="chip-count">{count}</span>
        </button>
      {/each}
    </div>

    <div class="filter-controls">
      <div class="scope-group" role="group" aria-label="Filter Movies versus Series">
        {#each SCOPE_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="scope-btn"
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

  {#if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Release history could not be loaded.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <button type="button" class="btn" onclick={() => admin.fetchHistory()}>Retry</button>
    </div>
  {/if}

  {#if admin.loading && admin.history.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3, 4] as row (row)}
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
  {:else if filteredHistory.length === 0}
    <div class="empty-panel">
      <span class="material-icons empty-icon" aria-hidden="true">history</span>
      {#if admin.history.length === 0}
        <h3>No release or upgrade events recorded yet</h3>
        <p>
          As Flasharr’s embedded automation grabs, probes, imports, and upgrades Movies and Series,
          every release decision appears here.
        </p>
        <div class="empty-links">
          <a href={resolve('/arr/wanted')} class="btn btn-primary">Open Wanted Titles</a>
          <a href={resolve('/search')} class="btn">Open Smart Search</a>
        </div>
      {:else}
        <h3>No history events match the active filter</h3>
        <p>
          Reset the event or library filters to view all {admin.history.length} recorded events.
        </p>
        <div class="empty-links">
          <button
            type="button"
            class="btn"
            onclick={() => {
              eventFilter = 'all';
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
            <th scope="col">Release</th>
            <th scope="col">Library</th>
            <th scope="col">Event</th>
            <th scope="col">Quality</th>
            <th scope="col">Target / Acquisition</th>
            <th scope="col" class="col-actions">Failover</th>
          </tr>
        </thead>
        <tbody>
          {#each filteredHistory as item (itemRowKey(item.library, item.id))}
            {@const bucket = classifyEvent(item.event_type, item.failed)}
            {@const isFailed = bucket === 'failed'}
            {@const resolving = admin.isHistoryResolving(item.id, item.library)}
            <tr class:row-failed={isFailed}>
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
                <span class={`event-badge tone-${bucket}`}>
                  {isFailed ? 'Import Failed' : item.event_type}
                </span>
              </td>
              <td>
                {#if item.quality}
                  <span class="quality-badge">{item.quality}</span>
                {:else}
                  <span class="muted-val">—</span>
                {/if}
              </td>
              <td class="cell-source" title={item.downloaded ?? ''}>
                {#if item.downloaded}
                  <span class="source-mono">{item.downloaded}</span>
                {:else}
                  <span class="muted-val">—</span>
                {/if}
              </td>
              <td class="cell-actions">
                <button
                  type="button"
                  class="btn btn-compact"
                  class:btn-failover={isFailed}
                  onclick={() => admin.resolveFailedImport(item.id, item.library)}
                  disabled={resolving}
                  title="Blocklist this release and trigger automated failover search"
                >
                  <span class="material-icons" aria-hidden="true">
                    {isFailed ? 'autorenew' : 'report_problem'}
                  </span>
                  <span>
                    {#if resolving}
                      Failing Over…
                    {:else if isFailed}
                      Retry &amp; Failover
                    {:else}
                      Mark Failed &amp; Retry
                    {/if}
                  </span>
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
    background-image: radial-gradient(circle, var(--cui-secondary) 1px, transparent 1px);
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

  .event-group,
  .scope-group {
    display: inline-flex;
    flex-wrap: wrap;
    padding: 3px;
    gap: 2px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
  }

  .filter-btn,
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

  .filter-btn:hover,
  .scope-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .filter-btn.active,
  .scope-btn.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
  }

  .filter-btn.danger-chip {
    color: var(--cui-danger);
  }

  .filter-btn.danger-chip.active {
    color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 14%, transparent);
    border-color: color-mix(in srgb, var(--cui-danger) 45%, transparent);
  }

  .chip-count {
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .filter-btn.active .chip-count {
    color: currentColor;
  }

  .filter-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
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

  tbody tr.row-failed {
    background: color-mix(in srgb, var(--cui-danger) 6%, transparent);
  }

  tbody tr:hover {
    background: var(--cui-surface-hover);
  }

  tbody tr.row-failed:hover {
    background: color-mix(in srgb, var(--cui-danger) 11%, transparent);
  }

  tbody tr:last-child td {
    border-bottom: none;
  }

  .cell-title {
    max-width: 24rem;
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
  .event-badge,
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

  .event-badge.tone-grabbed {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, transparent);
  }

  .event-badge.tone-imported {
    color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 32%, transparent);
  }

  .event-badge.tone-failed {
    color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, transparent);
  }

  .event-badge.tone-other,
  .quality-badge {
    color: var(--cui-text-secondary);
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
  }

  .cell-source {
    max-width: 18rem;
  }

  .source-mono {
    display: block;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .btn-primary,
  .btn-failover {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .btn-primary:hover:not(:disabled),
  .btn-failover:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-primary) 22%, transparent);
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
    color: var(--cui-secondary);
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
    grid-template-columns: 2fr 0.7fr 0.8fr 0.8fr 1.4fr 0.9fr;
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

  .sk-pill {
    height: 22px;
    width: 5.2rem;
  }

  .sk-btn {
    height: 32px;
    width: 7rem;
    justify-self: end;
  }
</style>
