<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
  /**
   * Embedded Automation Queue (`/arr/queue`).
   *
   * Syncs reactively via `/api/ws` `acquisition` topic (`realtime()`) plus
   * explicit manual Refresh - zero background timers.
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, ErrorState, type BadgeVariant } from '@media-set/core-ui';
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
    if (!Number.isFinite(bytes) || bytes <= 0) return '-';
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
    const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
    const scaled = bytes / Math.pow(1024, index);
    return `${scaled >= 100 ? scaled.toFixed(0) : scaled.toFixed(1)} ${units[index]}`;
  }

  function fmtEta(seconds: number, status: string): string {
    if (!Number.isFinite(seconds) || seconds <= 0) {
      return status.toLowerCase() === 'held' ? 'Delay hold' : '-';
    }
    const total = Math.round(seconds);
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    const secs = total % 60;
    if (hours > 0) return `${hours}h ${String(minutes).padStart(2, '0')}m`;
    if (minutes > 0) return `${minutes}m ${String(secs).padStart(2, '0')}s`;
    return `${secs}s`;
  }

  function stageBadgeVariant(status: string): BadgeVariant {
    const s = status.toLowerCase();
    if (s === 'failed' || s === 'cancelled') return 'danger';
    if (s === 'completed') return 'success';
    if (s === 'paused') return 'grey';
    if (s === 'held' || s === 'waiting') return 'warning';
    return 'primary';
  }

  function isHeldCandidate(status: string): boolean {
    const s = status.toLowerCase();
    return s === 'held' || s === 'searching' || s === 'waiting';
  }

  function isTerminalStage(status: string): boolean {
    const s = status.trim().toLowerCase();
    return s === 'completed' || s === 'failed' || s === 'cancelled' || s === 'paused';
  }

  function clampPercent(value: number): number {
    if (!Number.isFinite(value)) return 0;
    return Math.max(0, Math.min(100, value));
  }
</script>

<svelte:head>
  <title>Automation Queue - Flasharr</title>
</svelte:head>

<section class="ops-page" aria-label="Automation Queue">
  <header class="ops-deck">
    <div class="deck-heading">
      <div class="title-row">
        <span class="deck-tag">Automation Queue</span>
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
      <Button
        variant="ghost"
        size="sm"
        icon="cleaning_services"
        loading={admin.queueBusy}
        disabled={admin.queueBusy || admin.loading}
        onclick={() => admin.sweepQueue()}
      >
        {admin.queueBusy ? 'Sweeping…' : 'Sweep Stale'}
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="refresh"
        loading={admin.loading}
        onclick={() => admin.fetchQueue()}
      >
        {admin.loading ? 'Refreshing…' : 'Refresh'}
      </Button>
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

  {#if admin.error && admin.queue.length === 0}
    <ErrorState
      title="Automation queue could not be loaded"
      message={admin.error}
      showRetry
      onRetry={() => admin.fetchQueue()}
    />
  {:else if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Automation queue refresh failed.</strong>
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
  {:else if !admin.error && filteredQueue.length === 0}
    <div class="empty-panel">
      <span class="material-icons empty-icon" aria-hidden="true">bolt</span>
      {#if admin.queue.length === 0}
        <h3>Embedded automation queue is clear</h3>
        <p>
          Monitored Movies and Series grab automatically from Fshare VIP, TorBox Cached Debrid, and
          BitTorrent as new releases arrive.
        </p>
        <div class="empty-links">
          <Button
            href={resolve('/arr/wanted')}
            variant="primary"
            size="sm"
            icon="playlist_add_check"
          >
            Inspect Wanted Titles
          </Button>
          <Button href={resolve('/downloads')} variant="ghost" size="sm" icon="downloading">
            Open Unified Downloads
          </Button>
        </div>
      {:else}
        <h3>No queue entries match the active filter</h3>
        <p>Clear the search query or switch back to All Engines to inspect every queued item.</p>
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
            {@const terminal = isTerminalStage(item.status)}
            {@const isDone = item.status.trim().toLowerCase() === 'completed' || pct >= 100}
            {@const isDeterminate = pct > 0 || terminal}
            {@const isMovie = item.library.toLowerCase() === 'radarr'}
            <tr>
              <td class="cell-title">
                <span class="release-title" title={item.title}>{item.title}</span>
                <span class="release-id">#{item.id}</span>
              </td>
              <td>
                <Badge variant={isMovie ? 'success' : 'primary'} size="xs">
                  {formatLibraryLabel(item.library)}
                </Badge>
              </td>
              <td>
                <Badge variant={stageBadgeVariant(item.status)} size="xs">
                  <span class="u083-stage-dot" class:is-live={!terminal} aria-hidden="true"></span>
                  <span>{item.status}</span>
                </Badge>
              </td>
              <td class="cell-progress">
                <div
                  class="progress-track u083-trk"
                  class:is-det={isDeterminate}
                  class:is-done={isDone}
                  role="progressbar"
                  aria-label={`${item.title} progress`}
                  aria-valuenow={isDeterminate ? Math.round(pct) : undefined}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  style:--p={pct / 100}
                >
                  <span class="u083-seg a" aria-hidden="true"></span>
                  <span class="u083-seg b" aria-hidden="true"></span>
                  <span class="u083-fill" aria-hidden="true"></span>
                </div>
                <span class="progress-pct">
                  {isDeterminate ? `${pct.toFixed(pct > 0 && pct < 100 ? 1 : 0)}%` : 'QUEUED'}
                </span>
              </td>
              <td class="cell-mono">
                {#if item.size > 0}
                  <span>{fmtBytes(item.size)}</span>
                  <span class="muted-sep">/</span>
                  <span class="muted-val">{fmtBytes(item.size_left)} left</span>
                {:else}
                  <span class="muted-val">-</span>
                {/if}
              </td>
              <td class="cell-mono">{fmtEta(item.eta, item.status)}</td>
              <td class="cell-actions">
                <Button
                  variant={held ? 'primary' : 'ghost'}
                  size="sm"
                  icon={held ? 'bolt' : 'download'}
                  onclick={() => admin.grabQueueItem(item.id, item.library)}
                  title={held
                    ? 'Bypass delay hold and grab immediately'
                    : 'Promote candidate to active grab'}
                >
                  {held ? 'Grab Now' : 'Grab'}
                </Button>
                <Button
                  variant="danger"
                  size="sm"
                  icon="close"
                  onclick={() => admin.removeQueueItem(item.id, item.library)}
                  title="Cancel and remove from queue"
                >
                  Remove
                </Button>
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
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-md);
    padding: var(--cui-space-sm) var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-top-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .ops-deck::before {
    content: '';
    position: absolute;
    top: 0;
    left: 5%;
    right: 5%;
    height: 1px;
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--cui-primary) 55%, transparent) 30% 70%,
      transparent 100%
    );
    pointer-events: none;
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

  .deck-tag {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-primary);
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
    padding: 4px 10px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    clip-path: polygon(
      3px 0,
      calc(100% - 3px) 0,
      100% 3px,
      100% calc(100% - 3px),
      calc(100% - 3px) 100%,
      3px 100%,
      0 calc(100% - 3px),
      0 3px
    );
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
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
    width: 7px;
    height: 7px;
    border-radius: var(--cui-radius-full);
    background: currentColor;
  }

  .ws-pill.live .ws-dot {
    animation: u083-blink 1.2s ease-in-out infinite;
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
    max-width: 100%;
    min-width: 0;
  }

  .scope-group {
    display: inline-flex;
    flex-wrap: wrap;
    max-width: 100%;
    padding: 3px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    gap: 2px;
  }

  .scope-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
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
    flex: 1 1 11rem;
    max-width: 100%;
    min-width: 0;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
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
    width: 100%;
    min-width: 0;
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

  .cell-progress {
    min-width: 10.5rem;
    white-space: nowrap;
  }

  .u083-stage-dot {
    width: 6px;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: currentColor;
    flex: none;
  }

  .u083-stage-dot.is-live {
    animation: u083-blink 1.2s ease-in-out infinite;
  }

  @keyframes u083-blink {
    50% {
      opacity: 0.3;
    }
  }

  .progress-track {
    position: relative;
    display: inline-block;
    width: 6.25rem;
    height: 7px;
    vertical-align: middle;
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    overflow: hidden;
  }

  .u083-seg {
    position: absolute;
    top: 0;
    bottom: 0;
    background: var(--cui-primary);
    transition: opacity var(--cui-duration-slow) var(--cui-ease-emphasized);
  }

  .u083-seg.a {
    animation: u083-a 1.6s cubic-bezier(0.65, 0.05, 0.35, 1) infinite;
  }

  .u083-seg.b {
    animation: u083-b 1.6s cubic-bezier(0.25, 0.6, 0.4, 1) 0.55s infinite;
  }

  @keyframes u083-a {
    0% {
      left: -35%;
      right: 100%;
    }
    60%,
    100% {
      left: 100%;
      right: -90%;
    }
  }

  @keyframes u083-b {
    0% {
      left: -200%;
      right: 100%;
    }
    60%,
    100% {
      left: 107%;
      right: -8%;
    }
  }

  .u083-fill {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 100%;
    background: linear-gradient(90deg, var(--cui-primary), var(--cui-secondary));
    transform-origin: 0 50%;
    transform: scaleX(var(--p, 0));
    opacity: 0;
    transition:
      transform 0.5s var(--cui-ease-emphasized),
      opacity 0.3s var(--cui-ease-emphasized),
      background 0.4s var(--cui-ease-emphasized);
  }

  .u083-trk.is-det .u083-seg {
    opacity: 0;
    animation-play-state: paused;
  }

  .u083-trk.is-det .u083-fill {
    opacity: 1;
  }

  .u083-trk.is-done .u083-fill {
    background: var(--cui-secondary);
  }

  @media (prefers-reduced-motion: reduce) {
    .ws-pill.live .ws-dot,
    .u083-stage-dot.is-live,
    .u083-seg.a,
    .u083-seg.b,
    .sk {
      animation: none;
    }
    .u083-seg.a {
      left: 15%;
      right: 45%;
    }
    .u083-seg.b {
      display: none;
    }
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
    border-radius: var(--cui-radius-sm);
    background: linear-gradient(
      90deg,
      var(--cui-surface-2) 0%,
      var(--cui-surface-hover) 50%,
      var(--cui-surface-2) 100%
    );
    background-size: 200% 100%;
    animation: sk-shimmer 1.5s var(--cui-ease-standard) infinite;
  }

  .sk-wide {
    height: 16px;
  }

  @keyframes sk-shimmer {
    0% {
      background-position: 100% 0;
    }
    100% {
      background-position: -100% 0;
    }
  }

  @media (max-width: 768px) {
    .ops-page {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-md)
      );
    }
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
