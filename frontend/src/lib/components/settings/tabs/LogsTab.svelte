<!-- Lucian UX/UI Prompt #472 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#472 -->
<!-- Lucian UX/UI Prompt #166 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#166 -->
<!-- Lucian UX/UI Prompt #008 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#008 -->
<script lang="ts">
  import {
    Check,
    CircleAlert,
    Copy,
    Hourglass,
    RefreshCw,
    Search,
    Terminal,
    Trash2,
    TriangleAlert,
    X,
  } from 'lucide-svelte';
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  import { onDestroy, onMount } from 'svelte';
  import { get as getStoreValue } from 'svelte/store';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { SettingsTabId } from '$lib/components/settings/settingsTabs';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';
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
  let storageMounted = $state(false);
  let activeSegmentByKey = $state<Record<string, 'used' | 'avail' | null>>({});
  let selectedLogEntry = $state<ServerLogEntry | null>(null);
  let copiedLog = $state(false);
  let copyLogTimer: ReturnType<typeof setTimeout> | null = null;

  async function copySelectedLog(entry: ServerLogEntry) {
    const iso =
      Number.isFinite(entry.timestamp_ms) && entry.timestamp_ms > 0
        ? new Date(entry.timestamp_ms).toISOString()
        : '--';
    const line = `${iso} [${entry.level}] ${entry.target}: ${entry.message}`;
    const ok = await copyToClipboard(line);
    if (ok) {
      copiedLog = true;
      if (copyLogTimer) clearTimeout(copyLogTimer);
      copyLogTimer = setTimeout(() => {
        copiedLog = false;
        copyLogTimer = null;
      }, 1800);
      toasts.success('Log entry copied to clipboard.');
    } else toasts.error('Clipboard unavailable.');
  }

  onDestroy(() => {
    if (copyLogTimer) clearTimeout(copyLogTimer);
  });

  const errorsOnly = $derived(levelFilter === 'ERROR');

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
    return filtered.toReversed();
  });

  function formatUtcTimestamp(timestampMs: number): string {
    if (!Number.isFinite(timestampMs) || timestampMs <= 0) return '--';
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
      requestAnimationFrame(() => {
        storageMounted = true;
      });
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

  function toggleErrorsOnly(): void {
    void selectLevel(errorsOnly ? 'ALL' : 'ERROR');
  }

  function setSegmentFocus(tileKey: string, seg: 'used' | 'avail' | null): void {
    if ((activeSegmentByKey[tileKey] ?? null) === seg) return;
    activeSegmentByKey = { ...activeSegmentByKey, [tileKey]: seg };
  }

  function rootIcon(key: string): string {
    if (key === 'movies_root') return 'movie';
    if (key === 'series_root') return 'live_tv';
    return 'download';
  }

  function jumpToDownloadTab(event: MouseEvent) {
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey
    ) {
      return;
    }
    const currentHeader = getStoreValue(pageHeader);
    if (currentHeader?.kind === 'tabs' && currentHeader.tabs.some((tab) => tab.id === 'download')) {
      event.preventDefault();
      currentHeader.onSelect('download' as SettingsTabId);
    }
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
        <CircleAlert size={16} aria-hidden="true" />
        <span>{storageError}</span>
        <Button variant="ghost" size="sm" onclick={() => void refreshAll()}
          ><RefreshCw size={16} aria-hidden="true" /> Retry</Button
        >
      </div>
    {:else}
      <div class="storage-grid">
        {#each storagePaths as item, tileIdx (item.key)}
          {@const pct = usedPercent(item)}
          {@const availPct = item.configured && item.total_bytes > 0 ? Math.max(0, 100 - pct) : 0}
          {@const tone = meterTone(pct)}
          {@const hl = activeSegmentByKey[item.key] ?? null}
          <article
            class="bento-card storage-tile ux u472"
            class:is-in={storageMounted}
            class:is-hl={hl !== null}
            aria-label={`${item.label} storage`}
          >
            <div class="storage-tile-head">
              <div class="storage-title">
                <ShellIcon name={rootIcon(item.key)} size={16} />
                <h3>{item.label}</h3>
              </div>
              {#if !item.configured}
                <Badge variant="grey" size="xs">Unconfigured</Badge>
              {:else if item.exists}
                <Badge variant="success" size="xs" noDot={false}>Mounted</Badge>
              {:else}
                <Badge
                  variant="warning"
                  size="xs"
                  title={`Directory not created yet; probed via ${item.resolved_path}`}
                  >Ancestor</Badge
                >
              {/if}
            </div>

            <div class="storage-meta-row">
              {#if item.configured}
                <p class="storage-path" title={item.path}>{item.path}</p>
              {:else}
                <a
                  class="storage-unconfigured-link"
                  href={resolve('/settings?tab=download' as '/settings')}
                  onclick={jumpToDownloadTab}
                >
                  Set path in Download Config →
                </a>
              {/if}
              {#if item.configured && item.total_bytes > 0}
                <div class="u472-sw">
                  <p class="u472-us">
                    <b>{pct}%</b> Used
                  </p>
                  <p class="u472-si" aria-hidden="true">
                    <i class={hl === 'avail' ? 'dot-avail' : `dot-${tone}`}></i>
                    <span>{hl === 'avail' ? 'Avail' : 'Used'}</span>
                    <b>
                      {hl === 'avail'
                        ? formatBytes(item.available_bytes, byteStyles.disk)
                        : formatBytes(usedBytes(item), byteStyles.disk)}
                    </b>
                    <em>· {hl === 'avail' ? availPct : pct}%</em>
                  </p>
                </div>
              {/if}
            </div>
            {#if item.configured && !item.exists && item.resolved_path}
              <p class="storage-ancestor" title={item.resolved_path}>
                via {item.resolved_path}
              </p>
            {/if}

            <div
              class="storage-bar u472-bar"
              role="progressbar"
              aria-label={`${item.label} disk usage`}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={pct}
              onpointerleave={() => setSegmentFocus(item.key, null)}
            >
              <span
                class={`u472-s storage-bar-fill ${tone}`}
                class:is-on={hl === 'used'}
                style={`--u472-i:${tileIdx};--u472-w:${pct}%`}
                onpointerenter={() => {
                  if (item.configured && item.total_bytes > 0) setSegmentFocus(item.key, 'used');
                }}
              ></span>
              <span
                class="u472-s u472-s-avail"
                class:is-on={hl === 'avail'}
                data-k="f"
                style={`--u472-i:${tileIdx + 1}`}
                onpointerenter={() => {
                  if (item.configured && item.total_bytes > 0) setSegmentFocus(item.key, 'avail');
                }}
              ></span>
            </div>

            <div class="storage-stats">
              {#if item.configured && item.total_bytes > 0}
                <ul class="u472-lg" aria-label={`${item.label} breakdown`}>
                  <li>
                    <button
                      type="button"
                      class:is-on={hl === 'used'}
                      onpointerenter={() => setSegmentFocus(item.key, 'used')}
                      onpointerleave={() => setSegmentFocus(item.key, null)}
                      onfocus={() => setSegmentFocus(item.key, 'used')}
                      onblur={() => setSegmentFocus(item.key, null)}
                      onclick={() => setSegmentFocus(item.key, hl === 'used' ? null : 'used')}
                    >
                      <i class={`dot-${tone}`}></i>
                      <span>Used <b>{formatBytes(usedBytes(item), byteStyles.disk)}</b></span>
                    </button>
                  </li>
                  <li>
                    <button
                      type="button"
                      class="u472-free"
                      class:is-on={hl === 'avail'}
                      onpointerenter={() => setSegmentFocus(item.key, 'avail')}
                      onpointerleave={() => setSegmentFocus(item.key, null)}
                      onfocus={() => setSegmentFocus(item.key, 'avail')}
                      onblur={() => setSegmentFocus(item.key, null)}
                      onclick={() => setSegmentFocus(item.key, hl === 'avail' ? null : 'avail')}
                    >
                      <i class="dot-avail"></i>
                      <span><b>{formatBytes(item.available_bytes, byteStyles.disk)}</b> Avail</span>
                    </button>
                  </li>
                </ul>
                <span class="storage-total-cap">
                  of {formatBytes(item.total_bytes, byteStyles.disk)}
                </span>
              {:else}
                <span>n/a</span>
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
      <div class="log-ops-cluster">
        <div class="log-heading">
          <Terminal size={16} aria-hidden="true" />
          <h2 id="server-logs-heading">Server logs</h2>
          <Badge variant="primary" size="xs">{visibleEntries.length}</Badge>
        </div>

        <div class="toolbar-actions">
          <Button
            variant="ghost"
            size="sm"
            {loading}
            disabled={loading}
            onclick={() => void refreshAll()}
            ><RefreshCw size={16} aria-hidden="true" />
            Refresh
          </Button>
          <button
            type="button"
            class="clear-btn"
            title="Clear current browser view"
            aria-label="Clear current browser view"
            onclick={clearLocalView}
          >
            <Trash2 size={16} aria-hidden="true" />
          </button>
        </div>
      </div>

      <div class="log-controls">
        <button
          type="button"
          class="u166-filter"
          aria-pressed={errorsOnly}
          onclick={toggleErrorsOnly}
        >
          <CircleAlert size={16} aria-hidden="true" />
          Errors only
        </button>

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
          <Search size={16} aria-hidden="true" />
          <input
            type="search"
            class="search-input"
            bind:value={searchText}
            placeholder="Filter target or message…"
            aria-label="Filter logs by target or message"
          />
        </form>
      </div>
    </header>

    {#if logsError}
      <div class="diag-error diag-error--inline" role="alert">
        <TriangleAlert size={16} aria-hidden="true" />
        <span>{logsError}</span>
      </div>
    {/if}

    <div class="log-stream" role="log" aria-live="off">
      {#if loading && entries.length === 0}
        <div class="log-empty">
          <RefreshCw size={16} aria-hidden="true" />
          <span>Reading server ring buffer…</span>
        </div>
      {:else if visibleEntries.length === 0}
        <div class="log-empty">
          <Hourglass size={16} aria-hidden="true" />
          <span>No matching log entries in ring buffer. Click Refresh to fetch latest events.</span>
        </div>
      {:else}
        {#each visibleEntries as entry, index (`${entry.timestamp_ms}-${index}`)}
          {@const lvl = entry.level.toLowerCase()}
          <button
            type="button"
            class={`log-row level-${lvl}`}
            title="Inspect full log entry"
            onclick={() => {
              selectedLogEntry = entry;
            }}
          >
            <span class="log-ts">{formatUtcTimestamp(entry.timestamp_ms)}</span>
            <span class={`log-badge badge-${lvl}`}>{entry.level}</span>
            <span class="log-target" title={entry.target}>{entry.target}</span>
            <span class="log-msg">{entry.message}</span>
          </button>
        {/each}
      {/if}
    </div>

    <footer class="log-footer">
      <span class="status-indicator" aria-hidden="true"></span>
      <span class="u166-status" aria-live="polite">
        Showing {visibleEntries.length}
        {visibleEntries.length === 1 ? 'line' : 'lines'}
      </span>
      <span>
        · Click any row to inspect · Ring buffer (1,000 max) · Last refreshed {lastRefreshedAt ||
          'pending'}
      </span>
    </footer>
  </section>
</div>

{#if selectedLogEntry}
  {@const entry = selectedLogEntry}
  {@const lvl = entry.level.toLowerCase()}
  <Modal
    open={true}
    onClose={() => {
      selectedLogEntry = null;
    }}
    maxWidth="660px"
    accent={lvl === 'error'
      ? 'var(--cui-danger)'
      : lvl === 'warn'
        ? 'var(--cui-gold)'
        : 'var(--cui-primary)'}
    ariaLabel="Log entry details"
  >
    {#snippet header()}
      <div class="log-modal-head">
        <span class={`log-badge badge-${lvl}`}>{entry.level}</span>
        <h3>Log entry details</h3>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close log details"
        onclick={() => {
          selectedLogEntry = null;
        }}
      >
        <X size={18} aria-hidden="true" />
      </button>
    {/snippet}

    <div class="log-modal-body">
      <div class="log-meta-pills">
        <span class="log-meta-pill">
          <span>Utc</span>
          <strong>
            {Number.isFinite(entry.timestamp_ms) && entry.timestamp_ms > 0
              ? new Date(entry.timestamp_ms).toISOString()
              : '--'}
          </strong>
        </span>
        <span class="log-meta-pill">
          <span>Target</span>
          <strong>{entry.target}</strong>
        </span>
      </div>

      <pre class="log-detail-pre">{entry.message}</pre>
    </div>

    {#snippet footer()}
      <div class="log-modal-footer">
        <Button
          variant={copiedLog ? 'secondary' : 'ghost'}
          size="sm"
          onclick={() => void copySelectedLog(entry)}
        >
          {#if copiedLog}
            <Check size={15} aria-hidden="true" /> Copied
          {:else}
            <Copy size={15} aria-hidden="true" /> Copy Log Line
          {/if}
        </Button>
        <Button
          variant="primary"
          size="sm"
          onclick={() => {
            selectedLogEntry = null;
          }}
        >
          Close
        </Button>
      </div>
    {/snippet}
  </Modal>
{/if}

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
    gap: 10px;
    padding: 16px 18px;
    border-radius: var(--cui-radius-card, 8px);
    clip-path: none;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    min-width: 0;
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

  .storage-title :global(svg) {
    color: var(--cui-primary);
  }

  .storage-title h3 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 800 var(--cui-text-xs)/1 var(--cui-font-heading);
  }

  .storage-meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .storage-path,
  .storage-ancestor {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: var(--cui-text-xs)/1.3 var(--cui-font-mono);
  }

  .storage-path {
    flex: 1;
    min-width: 0;
    color: var(--cui-text-secondary);
  }

  .storage-unconfigured-link {
    font: 700 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    color: var(--cui-primary);
    text-decoration: none;
  }

  .storage-unconfigured-link:hover {
    text-decoration: underline;
  }

  .storage-unconfigured-link:focus-visible,
  .level-pill:focus-visible,
  .clear-btn:focus-visible,
  .log-row:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }

  .storage-ancestor {
    color: var(--cui-gold);
    font-size: var(--cui-text-xs);
  }

  .u472-sw {
    display: grid;
    justify-items: end;
    align-items: center;
    height: 18px;
    overflow: hidden;
    flex-shrink: 0;
  }

  .u472-sw > p {
    grid-area: 1 / 1;
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 0;
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    transition:
      opacity 0.22s var(--cui-ease-standard),
      transform 0.45s cubic-bezier(0.34, 1.5, 0.5, 1);
  }

  .u472-sw b {
    color: var(--cui-text-primary);
  }

  .u472-si {
    opacity: 0;
    transform: translateY(12px);
  }

  .u472-si em {
    font-style: normal;
    color: var(--cui-text-tertiary);
  }

  .u472.is-hl .u472-us {
    opacity: 0;
    transform: translateY(-12px);
  }

  .u472.is-hl .u472-si {
    opacity: 1;
    transform: none;
  }

  .u472-si i,
  .u472-lg i {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .dot-healthy {
    background: var(--cui-primary);
  }

  .dot-elevated {
    background: var(--cui-gold);
  }

  .dot-critical {
    background: var(--cui-danger);
  }

  .dot-avail {
    background: transparent;
    box-shadow: inset 0 0 0 1.5px var(--cui-text-tertiary);
  }

  .u472-bar {
    position: relative;
    display: flex;
    gap: 2px;
    width: 100%;
    height: 18px;
    background: transparent;
    overflow: visible;
  }

  .u472-s {
    position: relative;
    flex: none;
    width: 0;
    height: 100%;
    min-width: 0;
    background: transparent !important;
    box-shadow: none !important;
    transition:
      width 0.95s cubic-bezier(0.22, 0.9, 0.24, 1),
      opacity 0.3s var(--cui-ease-standard);
    transition-delay: calc(var(--u472-i, 0) * 90ms + 80ms), 0s;
  }

  .u472.is-in .u472-s {
    width: var(--u472-w, 0%);
  }

  .u472-s[data-k='f'] {
    flex: 1;
    width: auto;
  }

  .u472-s::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: 8px;
    margin-top: -4px;
    background: var(--u472-c, var(--cui-primary));
    transition:
      height 0.45s cubic-bezier(0.34, 1.8, 0.5, 1),
      margin-top 0.45s cubic-bezier(0.34, 1.8, 0.5, 1);
  }

  .storage-bar-fill.healthy {
    --u472-c: var(--cui-primary);
  }

  .storage-bar-fill.elevated {
    --u472-c: var(--cui-gold);
  }

  .storage-bar-fill.critical {
    --u472-c: var(--cui-danger);
  }

  .u472-s-avail {
    --u472-c: color-mix(in srgb, var(--cui-text-tertiary) 22%, var(--cui-surface-0));
  }

  .u472.is-hl .u472-s {
    opacity: 0.38;
  }

  .u472.is-hl .u472-s.is-on {
    opacity: 1;
  }

  .u472-s.is-on::before {
    height: 15px;
    margin-top: -7.5px;
  }

  .storage-stats {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    color: var(--cui-text-tertiary);
    font: 600 11px/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    min-width: 0;
  }

  .storage-stats b {
    color: var(--cui-primary);
  }

  .u472-lg {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
  }

  .u472-lg button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 24px;
    padding: 0 5px;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-control, 6px);
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 11px/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color 0.2s var(--cui-ease-standard),
      color 0.2s var(--cui-ease-standard),
      border-color 0.2s var(--cui-ease-standard);
  }

  .u472-lg button:hover,
  .u472-lg button.is-on {
    background: var(--cui-surface-hover);
    border-color: var(--cui-line);
    color: var(--cui-text-primary);
  }

  .u472-lg button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }

  .u472-lg i {
    transition: transform 0.4s cubic-bezier(0.34, 1.8, 0.5, 1);
  }

  .u472-lg button.is-on i {
    transform: scale(1.35);
  }

  .storage-total-cap {
    margin-left: auto;
    white-space: nowrap;
  }

  .diag-error {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .diag-error--inline {
    border-inline: none;
    border-top: none;
  }

  .log-viewer {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-radius: var(--cui-radius-card, 8px);
    clip-path: none;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    overflow: hidden;
  }

  .log-toolbar {
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 12px 16px;
    border-left: none;
    border-bottom: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    clip-path: none;
  }

  .log-toolbar::before,
  .log-toolbar::after {
    display: none;
  }

  .log-ops-cluster {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .log-heading {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .log-heading h2 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-sm)/1 var(--cui-font-heading);
    letter-spacing: -0.01em;
  }

  .log-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .u166-filter {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 11px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-tag, 6px);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs)/1 var(--cui-font-body);
    cursor: pointer;
    transition:
      background 0.2s var(--cui-ease-standard),
      border-color 0.2s var(--cui-ease-standard),
      color 0.2s var(--cui-ease-standard),
      transform 0.2s var(--cui-ease-standard);
  }

  .u166-filter :global(svg) {
    color: var(--cui-danger);
  }

  .u166-filter:hover {
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-line));
    color: var(--cui-text-primary);
  }

  .u166-filter[aria-pressed='true'] {
    background: color-mix(in srgb, var(--cui-danger) 14%, var(--cui-surface-0));
    border-color: color-mix(in srgb, var(--cui-danger) 62%, var(--cui-line));
    color: var(--cui-danger);
  }

  .u166-filter:active {
    transform: scale(0.97);
  }

  .u166-filter:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .level-group {
    display: flex;
    align-items: stretch;
    height: 34px;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-tag, 6px);
    background: var(--cui-surface-0);
  }

  .level-pill {
    display: inline-flex;
    align-items: center;
    padding: 0 9px;
    border: none;
    border-radius: var(--cui-radius-badge, 4px);
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 11px/1 var(--cui-font-mono);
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
    gap: 6px;
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-tag, 6px);
    background: var(--cui-surface-0);
  }

  .search-form:focus-within {
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 24%, transparent);
  }

  .search-form :global(svg) {
    color: var(--cui-text-tertiary);
  }

  .search-input {
    width: 190px;
    min-height: 28px;
    border: none;
    outline: none;
    background: transparent;
    color: var(--cui-text-primary);
    font: var(--cui-text-xs) var(--cui-font-mono);
  }

  .search-input::placeholder {
    color: var(--cui-text-tertiary);
  }

  .toolbar-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .clear-btn {
    display: grid;
    width: 34px;
    height: 34px;
    place-items: center;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-tag, 6px);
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

  .log-stream {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-0);
    font: var(--cui-text-xs)/1.55 var(--cui-font-mono);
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
    gap: 10px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--cui-radius-badge, 4px);
    border-bottom: 1px solid color-mix(in srgb, var(--cui-text-tertiary) 10%, transparent);
    background: transparent;
    font: inherit;
    text-align: left;
    cursor: pointer;
    animation: u166-line 0.3s var(--cui-ease-standard);
  }

  @keyframes u166-line {
    from {
      transform: translateY(10px);
      opacity: 0;
    }
    to {
      transform: translateY(0);
      opacity: 1;
    }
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
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .log-badge {
    display: inline-block;
    padding: 2px 5px;
    border-radius: var(--cui-radius-badge, 4px);
    text-align: center;
    font-size: 11px;
    font-weight: 700;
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
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .log-modal-head {
    display: flex;
    align-items: center;
    gap: 0.55rem;
  }

  .log-modal-head h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .log-modal-body {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .log-meta-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .log-meta-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 3px 9px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    font: 600 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .log-meta-pill span {
    color: var(--cui-text-tertiary);
  }

  .log-detail-pre {
    margin: 0;
    padding: 0.85rem;
    max-height: 320px;
    overflow: auto;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    border-radius: var(--cui-radius-control);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
    font: 400 var(--cui-text-xs)/1.55 var(--cui-font-mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .log-modal-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .log-footer {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-md);
    border-top: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.3 var(--cui-font-mono);
  }

  .status-indicator {
    width: 6px;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-primary);
  }

  .u166-status {
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }

  @media (prefers-reduced-motion: reduce) {
    .u472-sw > p,
    .u472-s,
    .u472-s::before,
    .u472-lg button,
    .u472-lg i,
    .u166-filter {
      transition: none;
    }
    .log-row {
      animation: none;
    }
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
