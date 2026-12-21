<script lang="ts">
  import { SearchX } from 'lucide-svelte';
  import type { SourceRow } from '$lib/stores/search.reducer';
  import type { SmartSearchResponseLike } from './resultUtils';

  interface Props {
    results?: SmartSearchResponseLike | null;
    sourceStatuses?: SourceRow[];
  }

  let { results = null, sourceStatuses = [] }: Props = $props();

  /** Torrent-side providers that did not answer cleanly, e.g. "Prowlarr: timeout". */
  const sourceIssues = $derived(
    (['torrent', 'torbox'] as const).flatMap((key) => {
      const status = results?.sources?.[key];
      return status && typeof status === 'object' && status.state !== 'ok'
        ? [
            `${key === 'torrent' ? 'Trackers & Indexers' : 'TorBox'}: ${status.message || status.state}`,
          ]
        : [];
    }),
  );
</script>

<div class="empty-state" role="status" aria-live="polite">
  <SearchX size={32} aria-hidden="true" />
  <p>No matching releases found yet.</p>
  <span class="hint"
    >Try switching source tabs, checking indexer connections in Settings, or pasting a direct link.</span
  >
  {#if sourceStatuses.length > 0}
    <div class="live-sources" aria-label="Queried search sources">
      {#each sourceStatuses as src (src.source)}
        <span
          class="src-pill"
          class:failed={src.state === 'failed'}
          class:done={src.state === 'done'}
        >
          {src.label}: {src.state === 'failed' ? (src.message ?? 'failed') : `${src.count ?? 0}`}
        </span>
      {/each}
    </div>
  {/if}
  {#if sourceIssues.length > 0}
    <span class="source-status">{sourceIssues.join(' · ')}</span>
  {/if}
</div>

<style>
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 300px;
    gap: var(--cui-space-md);
    color: var(--cui-text-secondary);
    text-align: center;
  }

  p {
    margin: 0;
  }

  .hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .source-status {
    color: var(--cui-gold);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .live-sources {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
    max-width: 90%;
  }

  .src-pill {
    overflow-wrap: anywhere;
    padding: 3px 9px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }

  .src-pill.done {
    border-color: color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .src-pill.failed {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    color: var(--cui-danger);
  }
</style>
