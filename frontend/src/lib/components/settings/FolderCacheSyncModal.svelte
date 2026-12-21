<script lang="ts" module>
  /** GET /api/settings/folder-cache/status → SyncProgress (backend providers/fshare/folder_cache.rs) */
  export interface FolderCacheSyncProgress {
    phase: string;
    total_sources: number;
    completed_sources: number;
    folders_scanned: number;
    items_found: number;
    current_source: string | null;
    current_folder: string | null;
    started_at: string | null;
    completed_at: string | null;
    outcome: string | null;
    errors: string[];
  }

  /** SyncStatus (backend providers/fshare/folder_cache.rs) */
  export interface FolderCacheStatus {
    last_sync: string | null;
    total_items: number;
    folder_count: number;
    file_count: number;
    is_syncing: boolean;
    last_diff_added: number;
    last_diff_removed: number;
    last_diff_changed: number;
    last_sync_report: string | null;
    last_error: string | null;
    progress: FolderCacheSyncProgress;
  }
</script>

<script lang="ts">
  import { CircleAlert, CircleCheck, RefreshCw, X } from 'lucide-svelte';
  import { Modal } from '@media-set/core-ui';

  interface Props {
    open: boolean;
    status: FolderCacheStatus | null;
    onclose: () => void;
  }

  let { open, status, onclose }: Props = $props();

  const PHASE_LABELS: Record<string, string> = {
    fetching_sources: 'Fetching sources',
    scanning: 'Scanning folders',
    updating_cache: 'Updating cache',
    mapping_metadata: 'Mapping metadata',
    complete: 'Sync complete',
    failed: 'Sync failed',
    idle: 'Idle',
  };
</script>

<Modal {open} onClose={onclose} maxWidth="520px" ariaLabel="Folder cache sync">
  {#snippet header()}
    <div class="title">
      <RefreshCw size={16} aria-hidden="true" />
      <div>
        <b>FOLDER CACHE</b><small
          >{PHASE_LABELS[status?.progress.phase ?? 'idle'] ?? status?.progress.phase}</small
        >
      </div>
    </div>
    <button class="close-btn" onclick={onclose} aria-label="Close"
      ><X size={18} aria-hidden="true" /></button
    >
  {/snippet}

  <div class="content" aria-busy={status?.is_syncing ?? false}>
    {#if status?.is_syncing}
      <div class="pulse" aria-hidden="true"><span></span><span></span><span></span></div>
      <p role="status" aria-live="polite">
        {PHASE_LABELS[status.progress.phase] ?? status.progress.phase}: {status.progress
          .completed_sources}/{status.progress.total_sources || '?'} sources · {status.progress
          .folders_scanned} folders scanned · {status.progress.items_found} items found
      </p>
      {#if status.progress.current_source}
        <p class="current">Source: {status.progress.current_source}</p>
      {/if}
      {#if status.progress.current_folder}
        <p class="current mono">Folder: {status.progress.current_folder}</p>
      {/if}
      <p class="hint">You can close this window. Sync continues in background.</p>
    {:else if status?.progress.outcome === 'success'}
      <span class="success"><CircleCheck size={18} aria-hidden="true" /></span>
      <p>Cache updated: {status.folder_count} folders · {status.file_count} files.</p>
      <p class="hint">
        +{status.last_diff_added} added · {status.last_diff_changed} changed · {status.last_diff_removed}
        removed
      </p>
    {:else if status?.progress.outcome === 'failed'}
      <span class="failure"><CircleAlert size={18} aria-hidden="true" /></span>
      <p role="alert">Cache sync failed.</p>
    {:else}
      <p>No cache sync is running.</p>
    {/if}
    {#if status?.progress.errors.length}
      <details open={status.progress.outcome === 'failed'}>
        <summary
          >{status.progress.errors.length} issue{status.progress.errors.length === 1
            ? ''
            : 's'}</summary
        >
        <ul>
          {#each status.progress.errors as error, idx (`${idx}:${error}`)}
            <li>{error}</li>
          {/each}
        </ul>
      </details>
    {/if}
  </div>
</Modal>

<style>
  .title {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    color: var(--cui-text-primary);
  }

  .title > :global(svg) {
    color: var(--cui-primary);
  }

  .title b {
    display: block;
    font-family: var(--cui-font-mono);
    letter-spacing: 0.1em;
    font-size: 0.8rem;
  }

  .title small {
    display: block;
    margin-top: 0.15rem;
    color: var(--cui-text-secondary);
    font-size: 0.72rem;
  }

  .content {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    text-align: center;
    color: var(--cui-text-primary);
  }

  .pulse {
    display: flex;
    justify-content: center;
    gap: 0.4rem;
    margin: 0.5rem 0 0.85rem;
  }

  .pulse span {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: var(--cui-radius-full);
    background: var(--cui-primary);
    animation: pulse 1s ease-in-out infinite;
  }

  .pulse span:nth-child(2) {
    animation-delay: 0.15s;
  }

  .pulse span:nth-child(3) {
    animation-delay: 0.3s;
  }

  @keyframes pulse {
    50% {
      opacity: 0.25;
      transform: translateY(-0.3rem);
    }
  }

  .current {
    margin: 0;
    overflow-wrap: anywhere;
    text-align: left;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-1));
    padding: 0.55rem 0.7rem;
    font-size: 0.78rem;
  }

  .mono {
    font-family: var(--cui-font-mono);
  }

  .hint {
    margin: 0;
    font-size: 0.78rem;
    color: var(--cui-text-tertiary);
  }

  .success,
  .failure {
    font-size: 2rem;
  }

  .success {
    color: var(--cui-secondary);
  }

  .failure {
    color: var(--cui-danger);
  }

  details {
    text-align: left;
    margin-top: 0.75rem;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-1));
    font-size: 0.78rem;
    color: var(--cui-danger);
  }

  summary {
    cursor: pointer;
    font-family: var(--cui-font-mono);
    font-weight: 700;
  }

  ul {
    max-height: 7rem;
    overflow: auto;
    margin: 0.4rem 0 0;
    padding-left: 1.2rem;
    word-break: break-word;
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse span {
      animation: none;
    }
  }
</style>
