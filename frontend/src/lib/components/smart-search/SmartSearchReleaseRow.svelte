<script lang="ts">
  import { Button } from '@media-set/core-ui';
  import { isSingleFileRelease, releaseSummary, type RawSearchResult } from './resultUtils';

  interface Props {
    file: RawSearchResult;
    rank?: number;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
  }

  let { file, rank, onDownload, onDetails }: Props = $props();

  const summary = $derived(releaseSummary(file));
  // Whole-season package rows are informational: only single files can be grabbed directly.
  const canDownload = $derived(isSingleFileRelease(file));
  const verdict = $derived(file.verdict ?? null);
  const isRejected = $derived(verdict?.outcome === 'rejected');
</script>

<div class="release-row" class:is-rejected={isRejected}>
  <div class="release-main">
    <div class="release-heading">
      {#if rank}<span class="rank">#{rank}</span>{/if}
      <span class="filename" title={file.name}>{file.name}</span>
    </div>
    {#if verdict}
      <div class="verdict-strip" aria-label="Explainable release verdict">
        <span
          class="verdict-pill"
          class:chosen={verdict.outcome === 'chosen'}
          class:held={verdict.outcome === 'held'}
          class:rejected={verdict.outcome === 'rejected'}
          title={verdict.summary}
        >
          {#if verdict.outcome === 'rejected'}
            REJECTED
          {:else if verdict.total_score !== null}
            {verdict.outcome.toUpperCase()} · {verdict.total_score} PTS
          {:else}
            {verdict.outcome.toUpperCase()}
          {/if}
        </span>
        {#if verdict.source_tier && verdict.source_bonus}
          <span class="trait-chip source-chip">
            +{verdict.source_bonus}
            {verdict.source_tier.replace(/_/g, ' ')}
          </span>
        {/if}
        {#each verdict.trait_scores.slice(0, 4) as ts (ts.trait_name)}
          <span class="trait-chip" class:neg={ts.points < 0}>
            {ts.points >= 0 ? `+${ts.points}` : ts.points}
            {ts.trait_name.replace(/_/g, ' ')}
          </span>
        {/each}
        {#each verdict.rejections.slice(0, 2) as reason (reason)}
          <span class="trait-chip neg">{reason}</span>
        {/each}
      </div>
    {/if}
  </div>
  <div class="signal-grid" aria-label="Release signals">
    <div class="signal"><span>Fit</span><strong>{summary.fit}</strong></div>
    <div class="signal"><span>Quality</span><strong>{summary.quality}</strong></div>
    <div class="signal"><span>Health</span><strong>{summary.health}</strong></div>
    <div class="signal"><span>Size</span><strong>{summary.size}</strong></div>
  </div>
  <div class="actions">
    <Button size="sm" icon="info_outline" variant="ghost" onclick={() => onDetails?.(file)}
      >Details</Button
    >
    {#if canDownload}
      <Button size="sm" icon="download" onclick={(event: MouseEvent) => onDownload?.(file, event)}
        >Get</Button
      >
    {/if}
  </div>
</div>

<style>
  .release-row {
    display: grid;
    grid-template-columns: minmax(0, 1.5fr) minmax(360px, 2fr) auto;
    gap: var(--cui-space-md);
    align-items: center;
    padding: var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control-lg, 10px);
    background: var(--cui-input-bg);
  }

  .release-row.is-rejected {
    border-color: color-mix(in srgb, var(--cui-danger) 28%, var(--cui-glass-border));
    opacity: 0.84;
  }

  .release-main {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .verdict-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .verdict-pill,
  .trait-chip {
    display: inline-flex;
    align-items: center;
    padding: 2px 7px;
    border-radius: var(--cui-radius-full);
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    letter-spacing: 0.04em;
    font-variant-numeric: tabular-nums;
    text-transform: uppercase;
  }

  .verdict-pill.chosen {
    background: color-mix(in srgb, var(--cui-secondary) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 45%, transparent);
    color: var(--cui-secondary);
  }

  .verdict-pill.held {
    background: color-mix(in srgb, var(--cui-warning) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-warning) 45%, transparent);
    color: var(--cui-warning);
  }

  .verdict-pill.rejected {
    background: color-mix(in srgb, var(--cui-danger) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, transparent);
    color: var(--cui-danger);
  }

  .trait-chip {
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, transparent);
    color: var(--cui-primary);
  }

  .trait-chip.source-chip {
    background: color-mix(in srgb, var(--cui-gold) 14%, transparent);
    border-color: color-mix(in srgb, var(--cui-gold) 38%, transparent);
    color: var(--cui-gold);
  }

  .trait-chip.neg {
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-danger) 35%, transparent);
    color: var(--cui-danger);
    text-transform: none;
  }

  .release-heading {
    display: flex;
    gap: var(--cui-space-sm);
    min-width: 0;
    align-items: baseline;
  }

  .rank {
    color: var(--cui-primary);
    font: 800 var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .filename {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }

  .signal-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .signal {
    min-width: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-hover);
  }

  .signal span,
  .signal strong {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .signal span {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }

  .signal strong {
    margin-top: 2px;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
  }

  .actions {
    display: flex;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 760px) {
    .release-row {
      grid-template-columns: 1fr;
    }
    .filename {
      white-space: normal;
      word-break: break-word;
    }
    .signal-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .actions {
      justify-content: stretch;
    }
    .actions :global(button) {
      flex: 1;
      min-height: var(--cui-touch-min);
    }
  }
</style>
