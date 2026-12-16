<script lang="ts">
  import { onMount } from 'svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { byteStyles, formatBytes } from '$lib/utils/format';
  import type { ActivityEvent, LogEntry as LegacyLogEntry } from '$lib/stores/system';

  type LogLevelFilter = 'ALL' | 'ERROR' | 'WARN' | 'INFO' | 'DEBUG';

  interface ServerLogEntry {
    timestamp_ms: number;
    level: string;
    target: string;
    message: string;
  }

  interface StoragePathInfo {
    key: string;
    label: string;
    path: string;
    resolved_path: string;
    configured: boolean;
    exists: boolean;
    total_bytes: number;
    free_bytes: number;
    available_bytes: number;
  }

  interface Props {
    logs?: LegacyLogEntry[];
    activities?: ActivityEvent[];
    activeCategory?: 'services' | 'system';
  }

  let { logs = [], activities = [], activeCategory = $bindable('services') }: Props = $props();

  const LEVEL_OPTIONS: LogLevelFilter[] = ['ALL', 'ERROR', 'WARN', 'INFO', 'DEBUG'];
  const LEVEL_RANK: Record<string, number> = {
    DEBUG: 1,
    INFO: 2,
    WARN: 3,
    ERROR: 4,
  };

  let entries = $state<ServerLogEntry[]>([]);
  let storagePaths = $state<StoragePathInfo[]>([]);
  let levelFilter = $state<LogLevelFilter>('ALL');
  let searchText = $state('');
  let loading = $state(false);
  let logsError = $state('');
  let storageError = $state('');
  let lastRefreshedAt = $state('');
  let clearedAfterMs = $state<number | null>(null);

  const visibleEntries = $derived.by(() => {
    const minRank = levelFilter === 'ALL' ? 0 : (LEVEL_RANK[levelFilter] ?? 0);
    const needle = searchText.trim().toLowerCase();
    const filtered = entries.filter((entry) => {
      if (clearedAfterMs !== null && entry.timestamp_ms <= clearedAfterMs) {
        return false;
      }
      if (minRank > 0 && (LEVEL_RANK[entry.level.toUpperCase()] ?? 0) < minRank) {
        return false;
      }
      if (needle) {
        const inMessage = entry.message.toLowerCase().includes(needle);
        const inTarget = entry.target.toLowerCase().includes(needle);
        if (!inMessage && !inTarget) return false;
      }
      return true;
    });
    return [...filtered].reverse();
  });

  function formatUtcTimestamp(timestampMs: number): string {
    if (!Number.isFinite(timestampMs) || timestampMs <= 0) return '—';
    const iso = new Date(timestampMs).toISOString();
    return `${iso.slice(11, 23)}Z`;
  }

  function stampRefreshTime(): void {
    lastRefreshedAt = `${new Date().toISOString().slice(11, 19)}Z`;
  }

  async function fetchLogs(level: LogLevelFilter, search: string): Promise<void> {
    try {
      const data = await api.get<ServerLogEntry[]>('/api/system/logs', {
        query: {
          level: level === 'ALL' ? undefined : level,
          limit: 200,
          search: search.trim() || undefined,
        },
      });
      entries = data;
      logsError = '';
    } catch (err) {
      logsError =
        err instanceof ApiError
          ? `Server log fetch failed: ${err.message}`
          : 'Server logs could not be loaded. Click Refresh to retry.';
    }
  }

  async function fetchStorage(): Promise<void> {
    try {
      storagePaths = await api.get<StoragePathInfo[]>('/api/system/storage');
      storageError = '';
    } catch (err) {
      storageError =
        err instanceof ApiError
          ? `Storage readout failed: ${err.message}`
          : 'Disk storage metrics could not be loaded. Click Refresh to retry.';
    }
  }

  async function refreshAll(): Promise<void> {
    loading = true;
    clearedAfterMs = null;
    await Promise.all([fetchLogs(levelFilter, searchText), fetchStorage()]);
    stampRefreshTime();
    loading = false;
  }

  async function selectLevel(next: LogLevelFilter): Promise<void> {
    levelFilter = next;
    loading = true;
    await fetchLogs(next, searchText);
    stampRefreshTime();
    loading = false;
  }

  function handleSearchSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void refreshAll();
  }

  function clearLocalView(): void {
    const newest = entries.reduce((max, item) => Math.max(max, item.timestamp_ms), Date.now());
    clearedAfterMs = newest;
  }

  function usedBytes(item: StoragePathInfo): number {
    return Math.max(0, item.total_bytes - item.free_bytes);
  }

  function usedPercent(item: StoragePathInfo): number {
    if (!item.configured || item.total_bytes <= 0) return 0;
    const consumed = Math.max(0, item.total_bytes - item.available_bytes);
    return Math.min(100, Math.max(0, Math.round((consumed / item.total_bytes) * 100)));
  }

  function meterTone(pct: number): 'healthy' | 'elevated' | 'critical' {
    if (pct >= 92) return 'critical';
    if (pct >= 80) return 'elevated';
    return 'healthy';
  }

  function rootIcon(key: string): string {
    if (key === 'movies_root') return 'movie';
    if (key === 'series_root') return 'live_tv';
    return 'download';
  }

  onMount(() => {
    void refreshAll();
  });
</script>

<div
  class="diagnostics-shell"
  data-category={activeCategory}
  data-legacy-events={logs.length + activities.length}
>
  <section class="storage-strip" aria-label="Filesystem storage capacity">
    {#if storageError}
      <div class="diag-error" role="alert">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <span>{storageError}</span>
        <Button variant="ghost" size="sm" icon="refresh" onclick={() => void refreshAll()}
          >RETRY</Button
        >
      </div>
    {:else}
      <div class="storage-grid">
        {#each storagePaths as item (item.key)}
          {@const pct = usedPercent(item)}
          {@const tone = meterTone(pct)}
          <article class="bento-card storage-tile" aria-label={`${item.label} storage`}>
            <div class="storage-tile-head">
              <div class="storage-title">
                <span class="material-icons" aria-hidden="true">{rootIcon(item.key)}</span>
                <h3>{item.label.toUpperCase()}</h3>
              </div>
              {#if !item.configured}
                <Badge variant="grey" size="xs">UNCONFIGURED</Badge>
              {:else if item.exists}
                <Badge variant="success" size="xs" noDot={false}>MOUNTED</Badge>
              {:else}
                <Badge
                  variant="warning"
                  size="xs"
                  title={`Directory not created yet; probed via ${item.resolved_path}`}
                  >ANCESTOR</Badge
                >
              {/if}
            </div>

            <p class="storage-path" title={item.configured ? item.path : 'Not configured'}>
              {item.configured ? item.path : 'Not configured in Library settings'}
            </p>
            {#if item.configured && !item.exists && item.resolved_path}
              <p class="storage-ancestor" title={item.resolved_path}>
                via {item.resolved_path}
              </p>
            {/if}

            <div
              class="storage-bar"
              role="progressbar"
              aria-label={`${item.label} disk usage`}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={pct}
            >
              <span class={`storage-bar-fill ${tone}`} style={`width:${pct}%`}></span>
            </div>

            <div class="storage-stats">
              {#if item.configured && item.total_bytes > 0}
                <span><b>{formatBytes(item.available_bytes, byteStyles.disk)}</b> AVAIL</span>
                <span
                  >{formatBytes(usedBytes(item), byteStyles.disk)} / {formatBytes(
                    item.total_bytes,
                    byteStyles.disk,
                  )} ({pct}%)</span
                >
              {:else}
                <span>—</span>
                <span>0%</span>
              {/if}
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </section>

  <section class="bento-card log-viewer" aria-labelledby="server-logs-heading">
    <header class="bento-head cyan-accent log-toolbar">
      <div class="log-heading">
        <span class="material-icons" aria-hidden="true">terminal</span>
        <h2 id="server-logs-heading">SERVER LOGS</h2>
        <Badge variant="primary" size="xs">{visibleEntries.length}</Badge>
      </div>

      <div class="log-controls">
        <div class="level-group" role="group" aria-label="Minimum log severity">
          {#each LEVEL_OPTIONS as opt (opt)}
            <button
              type="button"
              class="level-pill"
              class:active={levelFilter === opt}
              aria-pressed={levelFilter === opt}
              onclick={() => void selectLevel(opt)}
            >
              {opt}
            </button>
          {/each}
        </div>

        <form class="search-form" onsubmit={handleSearchSubmit}>
          <span class="material-icons" aria-hidden="true">search</span>
          <input
            type="search"
            class="search-input"
            bind:value={searchText}
            placeholder="Filter target or message…"
            aria-label="Filter logs by target or message"
          />
        </form>

        <div class="toolbar-actions">
          <Button
            variant="ghost"
            size="sm"
            icon="refresh"
            {loading}
            disabled={loading}
            onclick={() => void refreshAll()}
          >
            REFRESH
          </Button>
          <button
            type="button"
            class="clear-btn"
            title="Clear current browser view"
            aria-label="Clear current browser view"
            onclick={clearLocalView}
          >
            <span class="material-icons" aria-hidden="true">delete_sweep</span>
          </button>
        </div>
      </div>
    </header>

    {#if logsError}
      <div class="diag-error diag-error--inline" role="alert">
        <span class="material-icons" aria-hidden="true">warning_amber</span>
        <span>{logsError}</span>
      </div>
    {/if}

    <div class="log-stream" role="log" aria-live="off">
      {#if loading && entries.length === 0}
        <div class="log-empty">
          <span class="material-icons" aria-hidden="true">sync</span>
          <span>Reading server ring buffer…</span>
        </div>
      {:else if visibleEntries.length === 0}
        <div class="log-empty">
          <span class="material-icons" aria-hidden="true">hourglass_empty</span>
          <span>No matching log entries in ring buffer. Click Refresh to fetch latest events.</span>
        </div>
      {:else}
        {#each visibleEntries as entry, index (`${entry.timestamp_ms}-${index}`)}
          {@const lvl = entry.level.toLowerCase()}
          <div class={`log-row level-${lvl}`}>
            <span class="log-ts">{formatUtcTimestamp(entry.timestamp_ms)}</span>
            <span class={`log-badge badge-${lvl}`}>{entry.level}</span>
            <span class="log-target" title={entry.target}>{entry.target}</span>
            <span class="log-msg">{entry.message}</span>
          </div>
        {/each}
      {/if}
    </div>

    <footer class="log-footer">
      <span class="status-indicator" aria-hidden="true"></span>
      <span>
        Ring buffer (1,000 max) · {visibleEntries.length} shown · Last refreshed {lastRefreshedAt ||
          '—'} · Manual refresh
      </span>
    </footer>
  </section>
</div>

<style>
  .diagnostics-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
  }

  .storage-strip {
    flex-shrink: 0;
  }

  .storage-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .storage-tile {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-2);
  }

  .storage-tile-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .storage-title {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .storage-title .material-icons {
    color: var(--cui-primary);
    font-size: 1rem;
  }

  .storage-title h3 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 800 0.72rem/1 var(--cui-font-heading);
    letter-spacing: 0.1em;
  }

  .storage-path,
  .storage-ancestor {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 0.72rem/1.3 var(--cui-font-mono);
  }

  .storage-path {
    color: var(--cui-text-secondary);
  }

  .storage-ancestor {
    color: var(--cui-gold);
    font-size: 0.66rem;
  }

  .storage-bar {
    width: 100%;
    height: 6px;
    background: var(--cui-surface-hover);
    overflow: hidden;
  }

  .storage-bar-fill {
    display: block;
    height: 100%;
    transition: width var(--cui-duration-base) var(--cui-ease-out);
  }

  .storage-bar-fill.healthy {
    background: var(--cui-primary);
    box-shadow: var(--cui-glow-primary);
  }

  .storage-bar-fill.elevated {
    background: var(--cui-gold);
  }

  .storage-bar-fill.critical {
    background: var(--cui-danger);
  }

  .storage-stats {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    color: var(--cui-text-tertiary);
    font: 600 0.68rem/1 var(--cui-font-mono);
  }

  .storage-stats b {
    color: var(--cui-primary);
  }

  .diag-error {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .diag-error--inline {
    border-inline: none;
    border-top: none;
  }

  .diag-error .material-icons {
    font-size: 1.05rem;
  }

  .log-viewer {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--cui-surface-1);
  }

  .log-toolbar {
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }

  .log-heading {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .log-heading h2 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 800 0.75rem/1 var(--cui-font-heading);
    letter-spacing: 0.12em;
  }

  .log-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .level-group {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
  }

  .level-pill {
    min-height: 36px;
    padding: 0 var(--cui-space-xs);
    border: none;
    background: transparent;
    color: var(--cui-text-secondary);
    font: 700 0.68rem/1 var(--cui-font-mono);
    letter-spacing: 0.06em;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast),
      background var(--cui-duration-fast);
  }

  .level-pill:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .level-pill.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
  }

  .search-form {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    min-height: 38px;
    padding: 0 var(--cui-space-xs);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    background: var(--cui-surface-0);
  }

  .search-form .material-icons {
    color: var(--cui-text-tertiary);
    font-size: 0.95rem;
  }

  .search-input {
    width: 190px;
    border: none;
    outline: none;
    background: transparent;
    color: var(--cui-text-primary);
    font: 0.75rem var(--cui-font-mono);
  }

  .search-input::placeholder {
    color: var(--cui-text-tertiary);
  }

  .toolbar-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .clear-btn {
    display: grid;
    width: 38px;
    height: 38px;
    place-items: center;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast),
      border-color var(--cui-duration-fast);
  }

  .clear-btn:hover {
    border-color: var(--cui-danger);
    color: var(--cui-danger);
  }

  .clear-btn .material-icons {
    font-size: 1rem;
  }

  .log-stream {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-0);
    font: 0.73rem/1.55 var(--cui-font-mono);
  }

  .log-empty {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xs);
    height: 100%;
    min-height: 160px;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }

  .log-row {
    display: grid;
    grid-template-columns: auto 54px minmax(120px, 210px) minmax(0, 1fr);
    align-items: baseline;
    gap: var(--cui-space-xs);
    padding: 3px var(--cui-space-xs);
    border-bottom: 1px solid color-mix(in srgb, var(--cui-text-tertiary) 10%, transparent);
  }

  .log-row:hover {
    background: var(--cui-surface-hover);
  }

  .log-row.level-error {
    background: color-mix(in srgb, var(--cui-danger) 7%, transparent);
  }

  .log-row.level-warn {
    background: color-mix(in srgb, var(--cui-gold) 5%, transparent);
  }

  .log-ts {
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }

  .log-badge {
    display: inline-block;
    padding: 1px 4px;
    text-align: center;
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.06em;
  }

  .badge-error {
    background: color-mix(in srgb, var(--cui-danger) 18%, transparent);
    color: var(--cui-danger);
  }

  .badge-warn {
    background: color-mix(in srgb, var(--cui-gold) 18%, transparent);
    color: var(--cui-gold);
  }

  .badge-info {
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    color: var(--cui-primary);
  }

  .badge-debug {
    background: var(--cui-surface-hover);
    color: var(--cui-text-secondary);
  }

  .log-target {
    overflow: hidden;
    color: var(--cui-text-secondary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .log-msg {
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .log-footer {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-md);
    border-top: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-tertiary);
    font: 600 0.66rem/1.3 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }

  .status-indicator {
    width: 6px;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-primary);
    box-shadow: var(--cui-glow-primary);
  }

  @media (max-width: 900px) {
    .storage-grid {
      grid-template-columns: 1fr;
    }

    .log-row {
      grid-template-columns: auto 52px minmax(0, 1fr);
    }

    .log-target {
      grid-column: 1 / -1;
    }

    .log-msg {
      grid-column: 1 / -1;
    }
  }

  @media (max-width: 640px) {
    .search-form,
    .search-input {
      width: 100%;
    }

    .log-controls {
      width: 100%;
    }
  }
</style>
