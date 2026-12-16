<script lang="ts">
  /**
   * Embedded Automation Queue (`/arr/queue`).
   *
   * Syncs reactively via `/api/ws` `acquisition` topic (`realtime()`) plus
   * explicit manual Refresh — zero background timers.
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { realtime } from '$lib/api/socket';
  import admin, {
    formatLibraryLabel,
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

  const SCOPE_OPTIONS: readonly { id: LibraryScopeFilter; label: string }[] = [
    { id: 'all', label: 'All Engines' },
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
      return (
        item.title.toLowerCase().includes(term) ||
        item.status.toLowerCase().includes(term) ||
        formatLibraryLabel(item.library).toLowerCase().includes(term)
      );
    });
  });

  const syncClockLabel = $derived.by(() => {
    if (admin.lastQueueSyncAt === null) return 'Awaiting sync';
    return new Date(admin.lastQueueSyncAt).toLocaleTimeString([], {
      hour12: false,
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'queue',
      title: 'Automation Queue',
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

  function fmtBytes(bytes: number): string {
    if (!Number.isFinite(bytes) || bytes <= 0) return '—';
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
    const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
    const scaled = bytes / Math.pow(1024, index);
    return `${scaled >= 100 ? scaled.toFixed(0) : scaled.toFixed(1)} ${units[index]}`;
  }

  function fmtEta(seconds: number, status: string): string {
    if (!Number.isFinite(seconds) || seconds <= 0) {
      return status.toLowerCase() === 'held' ? 'Delay hold' : '—';
    }
    const total = Math.round(seconds);
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    const secs = total % 60;
    if (hours > 0) return `${hours}h ${String(minutes).padStart(2, '0')}m`;
    if (minutes > 0) return `${minutes}m ${String(secs).padStart(2, '0')}s`;
    return `${secs}s`;
  }

  function statusTone(status: string): 'active' | 'held' | 'paused' | 'failed' | 'done' {
    const s = status.toLowerCase();
    if (s === 'failed' || s === 'cancelled') return 'failed';
    if (s === 'completed') return 'done';
    if (s === 'paused') return 'paused';
    if (s === 'held' || s === 'waiting') return 'held';
    return 'active';
  }

  function isHeldCandidate(status: string): boolean {
    const s = status.toLowerCase();
    return s === 'held' || s === 'searching' || s === 'waiting';
  }

  function clampPercent(value: number): number {
    if (!Number.isFinite(value)) return 0;
    return Math.max(0, Math.min(100, value));
  }
</script>

<section class="ops-page" aria-label="Automation Queue">
  <header class="ops-deck">
    <div class="deck-heading">
      <div class="title-row">
        <h2 class="deck-title">Automation Queue</h2>
        <span class="ws-pill" class:live={$isRealtimeConnected}>
          <span class="ws-dot" aria-hidden="true"></span>
          {$isRealtimeConnected ? 'WS LIVE' : $realtimeConnectionIndicator.text}
        </span>
      </div>
      <p class="deck-subtitle">
        Built-in Embedded Movies &amp; Series pipeline · live updates via <code>/api/ws</code>
        <code>acquisition</code> feed · synced <span class="mono-inline">{syncClockLabel}</span>
      </p>
    </div>

    <div class="deck-actions">
      <button
        type="button"
        class="btn"
        onclick={() => admin.sweepQueue()}
        disabled={admin.queueBusy || admin.loading}
      >
        <span class="material-icons" aria-hidden="true">cleaning_services</span>
        <span>{admin.queueBusy ? 'Sweeping…' : 'Sweep Stale'}</span>
      </button>
      <button
        type="button"
        class="btn btn-primary"
        onclick={() => admin.fetchQueue()}
        disabled={admin.loading}
      >
        <span class="material-icons" aria-hidden="true">refresh</span>
        <span>{admin.loading ? 'Refreshing…' : 'Refresh'}</span>
      </button>
    </div>
  </header>

  <div class="telemetry-bar">
    <div class="stat-group" aria-label="Queue telemetry">
      <div class="stat-chip">
        <span class="stat-label">Queued</span>
        <span class="stat-value">{admin.queue.length}</span>
      </div>
      <div class="stat-chip">
        <span class="stat-label">Active Transfers</span>
        <span class="stat-value accent-cyan">{activeTransferCount}</span>
      </div>
      <div class="stat-chip">
        <span class="stat-label">Delay / Gate Hold</span>
        <span class="stat-value accent-gold">{heldGateCount}</span>
      </div>
    </div>

    <div class="filter-controls">
      <div class="scope-group" role="group" aria-label="Filter by library engine">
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
          placeholder="Filter active releases…"
          aria-label="Filter active releases"
        />
      </label>
    </div>
  </div>

  {#if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Automation queue could not be loaded.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <button type="button" class="btn" onclick={() => admin.fetchQueue()}>Retry</button>
    </div>
  {/if}

  {#if admin.loading && admin.queue.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3] as row (row)}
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
  {:else if filteredQueue.length === 0}
    <div class="empty-panel">
      <span class="material-icons empty-icon" aria-hidden="true">bolt</span>
      {#if admin.queue.length === 0}
        <h3>Embedded automation queue is clear</h3>
        <p>
          Monitored Movies and Series grab automatically from Fshare VIP, TorBox Cached Debrid, and
          BitTorrent as new releases arrive.
        </p>
        <div class="empty-links">
          <a href={resolve('/arr/wanted')} class="btn btn-primary">Inspect Wanted Titles</a>
          <a href={resolve('/downloads')} class="btn">Open Unified Downloads</a>
        </div>
      {:else}
        <h3>No queue entries match the active filter</h3>
        <p>Clear the search query or switch back to All Engines to inspect every queued item.</p>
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
            <th scope="col">Release</th>
            <th scope="col">Engine</th>
            <th scope="col">Stage</th>
            <th scope="col">Progress</th>
            <th scope="col">Payload / Left</th>
            <th scope="col">ETA</th>
            <th scope="col" class="col-actions">Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each filteredQueue as item (itemRowKey(item.library, item.id))}
            {@const pct = clampPercent(item.progress)}
            {@const held = isHeldCandidate(item.status)}
            <tr>
              <td class="cell-title">
                <span class="release-title" title={item.title}>{item.title}</span>
                <span class="release-id">#{item.id}</span>
              </td>
              <td>
                <span class="engine-badge" class:movies={item.library.toLowerCase() === 'radarr'}>
                  {formatLibraryLabel(item.library)}
                </span>
              </td>
              <td>
                <span class={`stage-badge tone-${statusTone(item.status)}`}>
                  {item.status}
                </span>
              </td>
              <td class="cell-progress">
                <div
                  class="progress-track"
                  role="progressbar"
                  aria-label={`${item.title} progress`}
                  aria-valuenow={Math.round(pct)}
                  aria-valuemin={0}
                  aria-valuemax={100}
                >
                  <span class="progress-fill" style:width={`${pct}%`}></span>
                </div>
                <span class="progress-pct">{pct.toFixed(pct > 0 && pct < 100 ? 1 : 0)}%</span>
              </td>
              <td class="cell-mono">
                {#if item.size > 0}
                  <span>{fmtBytes(item.size)}</span>
                  <span class="muted-sep">/</span>
                  <span class="muted-val">{fmtBytes(item.size_left)} left</span>
                {:else}
                  <span class="muted-val">—</span>
                {/if}
              </td>
              <td class="cell-mono">{fmtEta(item.eta, item.status)}</td>
              <td class="cell-actions">
                <button
                  type="button"
                  class="btn btn-compact"
                  class:btn-promote={held}
                  onclick={() => admin.grabQueueItem(item.id, item.library)}
                  title={held
                    ? 'Bypass delay hold and grab immediately'
                    : 'Promote candidate to active grab'}
                >
                  {held ? 'Grab Now' : 'Grab'}
                </button>
                <button
                  type="button"
                  class="btn btn-compact btn-danger"
                  onclick={() => admin.removeQueueItem(item.id, item.library)}
                  title="Cancel and remove from queue"
                >
                  Remove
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
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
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

  .title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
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

  .deck-subtitle code,
  .mono-inline {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }

  .ws-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 6px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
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
    width: 7px;
    height: 7px;
    border-radius: var(--cui-radius-full);
    background: currentColor;
  }

  .deck-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .telemetry-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }

  .stat-group {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .stat-chip {
    display: inline-flex;
    align-items: baseline;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
  }

  .stat-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .stat-value {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-base);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .stat-value.accent-cyan {
    color: var(--cui-primary);
  }

  .stat-value.accent-gold {
    color: var(--cui-gold);
  }

  .filter-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .scope-group {
    display: inline-flex;
    padding: 3px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
    gap: 2px;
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

  tbody tr:last-child td {
    border-bottom: none;
  }

  .cell-title {
    max-width: 26rem;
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
  .stage-badge {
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

  .stage-badge.tone-active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, transparent);
  }

  .stage-badge.tone-held {
    color: var(--cui-gold);
    background: color-mix(in srgb, var(--cui-gold) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 35%, transparent);
  }

  .stage-badge.tone-paused {
    color: var(--cui-text-secondary);
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
  }

  .stage-badge.tone-done {
    color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 35%, transparent);
  }

  .stage-badge.tone-failed {
    color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 35%, transparent);
  }

  .cell-progress {
    min-width: 10.5rem;
    white-space: nowrap;
  }

  .progress-track {
    display: inline-block;
    width: 6.25rem;
    height: 7px;
    vertical-align: middle;
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: 4px;
    overflow: hidden;
  }

  .progress-fill {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, var(--cui-primary), var(--cui-secondary));
    transition: width var(--cui-duration-base) var(--cui-ease-standard);
  }

  .progress-pct {
    margin-left: var(--cui-space-xs);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }

  .cell-mono {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }

  .muted-sep,
  .muted-val {
    color: var(--cui-text-tertiary);
  }

  .col-actions,
  .cell-actions {
    text-align: right;
    white-space: nowrap;
  }

  .cell-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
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
  .btn-promote {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .btn-primary:hover:not(:disabled),
  .btn-promote:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-primary) 22%, transparent);
  }

  .btn-danger {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 32%, transparent);
  }

  .btn-danger:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-danger) 14%, transparent);
    border-color: color-mix(in srgb, var(--cui-danger) 60%, transparent);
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
    color: var(--cui-primary);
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
    grid-template-columns: 2.5fr 0.8fr 0.9fr 1.2fr 0.7fr;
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
    width: 5.5rem;
  }

  .sk-bar {
    height: 10px;
  }

  .sk-num {
    width: 4rem;
    justify-self: end;
  }
</style>
