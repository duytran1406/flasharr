<script lang="ts" module>
  let nextVerdictPanelUid = 0;
</script>

<script lang="ts">
  import { Button } from '@media-set/core-ui';
  import {
    classifyDeliveryTier,
    isSingleFileRelease,
    releaseSummary,
    summarizeVerdict,
    type RawSearchResult,
  } from './resultUtils';

  interface Props {
    file: RawSearchResult;
    rank?: number;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
  }

  let { file, rank, onDownload, onDetails }: Props = $props();

  const panelId = `verdict-breakdown-${nextVerdictPanelUid++}`;
  let breakdownOpen = $state(false);

  const summary = $derived(releaseSummary(file));
  // Whole-season package rows are informational: only single files can be grabbed directly.
  const canDownload = $derived(isSingleFileRelease(file));
  const verdict = $derived(file.verdict ?? null);
  const delivery = $derived(classifyDeliveryTier(file, verdict));
  const verdictSummary = $derived(summarizeVerdict(file, verdict, rank));
  const isRejected = $derived(verdict !== null && !verdict.accepted);
  const fullReleaseTitle = $derived(file.raw_title ?? file.name ?? 'Unnamed release');

  // Split filename tokens after dots/underscores/hyphens so long scene names wrap at token
  // boundaries instead of breaking a word like "WEB-DL" into "W / EB-DL".
  const filenameSegments = $derived.by(() => {
    const raw = file.name ?? 'Unnamed release';
    return raw.split(/(?<=[._\-\s])/).filter((seg) => seg.length > 0);
  });

  const displayQuality = $derived(
    verdictSummary?.qualityLabel && summary.quality === 'Unknown'
      ? verdictSummary.qualityLabel
      : summary.quality,
  );

  const inlineTraits = $derived.by(() => {
    if (!verdictSummary) return [];
    const sorted = verdictSummary.allTraits.toSorted(
      (a, b) => Math.abs(b.points) - Math.abs(a.points),
    );
    return sorted.slice(0, 4);
  });
</script>

<div
  class="release-row"
  class:is-recommended={verdictSummary?.kind === 'recommended'}
  class:is-rejected={isRejected}
>
  <div class="release-header">
    <div class="release-title-block">
      <div class="release-heading">
        {#if rank}<span class="rank">#{rank}</span>{/if}
        <span class="filename" title={file.name}>
          {#each filenameSegments as seg, idx (`${idx}-${seg}`)}{seg}{#if idx < filenameSegments.length - 1}<wbr
              />{/if}{/each}
        </span>
      </div>

      {#if verdictSummary?.primaryReason}
        <p class="verdict-reason" class:reason-rejected={isRejected}>
          {verdictSummary.primaryReason}
        </p>
      {:else}
        <p class="verdict-reason">{delivery.hint}</p>
      {/if}
    </div>

    <div class="actions">
      <Button
        size="sm"
        icon="info_outline"
        variant="ghost"
        aria-label={`Details for ${file.name ?? 'release'}`}
        onclick={() => onDetails?.(file)}>Details</Button
      >
      {#if canDownload}
        {#if isRejected}
          <Button
            size="sm"
            variant="ghost"
            accent="var(--cui-gold)"
            icon="warning_amber"
            title="Overrides profile rejection and downloads this release anyway"
            onclick={(event: MouseEvent) => onDownload?.(file, event)}>Force Grab</Button
          >
        {:else}
          <Button
            size="sm"
            icon="download"
            onclick={(event: MouseEvent) => onDownload?.(file, event)}>Grab</Button
          >
        {/if}
      {/if}
    </div>
  </div>

  <div class="verdict-strip" aria-label="Delivery speed and release verdict">
    <span
      class="delivery-pill"
      class:tone-gold={delivery.tone === 'gold'}
      class:tone-mint={delivery.tone === 'mint'}
      class:tone-cyan={delivery.tone === 'cyan'}
      class:tone-purple={delivery.tone === 'purple'}
      class:tone-warn={delivery.tone === 'warn'}
      title={delivery.hint}
    >
      {delivery.badge}
    </span>

    {#if verdictSummary}
      <span
        class="verdict-pill"
        class:recommended={verdictSummary.kind === 'recommended'}
        class:upgrade={verdictSummary.kind === 'upgrade'}
        class:eligible={verdictSummary.kind === 'eligible'}
        class:rejected={verdictSummary.kind === 'rejected'}
      >
        {verdictSummary.pillText}
      </span>

      {#if !isRejected}
        {#each inlineTraits as trait (`${trait.rawLabel}-${trait.points}`)}
          <span class="trait-chip" class:neg={trait.points < 0}>
            {trait.formattedPoints}
            {trait.label}
          </span>
        {/each}
      {:else if verdictSummary.rejections.length > 1}
        <span class="trait-chip neg">
          +{verdictSummary.rejections.length - 1} more rule{verdictSummary.rejections.length - 1 ===
          1
            ? ''
            : 's'}
        </span>
      {/if}

      {#if verdictSummary.hasBreakdown}
        <button
          type="button"
          class="why-btn"
          aria-expanded={breakdownOpen}
          aria-controls={panelId}
          onclick={() => (breakdownOpen = !breakdownOpen)}
        >
          <span>{breakdownOpen ? 'Hide Why' : 'Why?'}</span>
          <span class="material-icons" aria-hidden="true">
            {breakdownOpen ? 'expand_less' : 'expand_more'}
          </span>
        </button>
      {/if}
    {/if}
  </div>

  <div class="signal-grid" aria-label="Release attributes">
    <div class="signal">
      <span>Source</span>
      <strong>{summary.fit}</strong>
    </div>
    <div class="signal">
      <span>Quality</span>
      <strong>{displayQuality}</strong>
    </div>
    <div class="signal">
      <span>Speed</span>
      <strong>{summary.health}</strong>
    </div>
    <div class="signal">
      <span>Size</span>
      <strong>{summary.size}</strong>
    </div>
  </div>

  {#if breakdownOpen && verdictSummary}
    <div id={panelId} class="breakdown-panel" role="region" aria-label="Release score breakdown">
      <div class="breakdown-header">
        <div class="breakdown-meta">
          <span class="meta-chip">
            Quality: <strong>{verdictSummary.qualityLabel || displayQuality}</strong>
          </span>
          <span class="meta-chip">
            Delivery: <strong>{delivery.badge}</strong>
          </span>
          <span class="meta-chip">
            Total Score: <strong>{verdictSummary.scoreText}</strong>
          </span>
        </div>
        <span class="delivery-hint">{delivery.hint}</span>
      </div>

      <div class="full-release-name" aria-label="Full release filename">
        {fullReleaseTitle}
      </div>

      {#if verdictSummary.allTraits.length > 0}
        <div class="breakdown-section">
          <span class="section-heading">Quality &amp; Custom-Format Points</span>
          <div class="points-grid">
            {#each verdictSummary.allTraits as trait (`bd-${trait.rawLabel}-${trait.points}`)}
              <div class="point-item" class:is-neg={trait.points < 0}>
                <span class="point-label">{trait.label}</span>
                <strong class="point-val">{trait.formattedPoints} pts</strong>
              </div>
            {/each}
          </div>
        </div>
      {/if}

      {#if verdictSummary.rejections.length > 0}
        <div class="breakdown-section rejection-section">
          <span class="section-heading">Why Profile Rejected This Release</span>
          <ul class="rejection-list">
            {#each verdictSummary.rejections as reason (reason)}
              <li>{reason}</li>
            {/each}
          </ul>
          {#if canDownload}
            <p class="override-note">
              Need this specific copy? Select <strong>Force Grab</strong> to override your Quality Profile
              for this download.
            </p>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .release-row {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.85rem 1rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control-lg, 10px);
    background: var(--cui-input-bg);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .release-row.is-recommended {
    border-color: color-mix(in srgb, var(--cui-secondary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 5%, var(--cui-input-bg));
  }

  .release-row.is-rejected {
    border-color: color-mix(in srgb, var(--cui-danger) 30%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 4%, var(--cui-input-bg));
  }

  @media (hover: hover) {
    .release-row:hover {
      border-color: color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    }
    .release-row.is-recommended:hover {
      border-color: color-mix(in srgb, var(--cui-secondary) 55%, var(--cui-glass-border));
    }
    .release-row.is-rejected:hover {
      border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    }
  }

  .release-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .release-title-block {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .release-heading {
    display: flex;
    gap: var(--cui-space-xs);
    min-width: 0;
    align-items: baseline;
  }

  .rank {
    color: var(--cui-primary);
    font: 800 var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }

  .filename {
    min-width: 0;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    line-height: 1.35;
    overflow-wrap: break-word;
  }

  .verdict-reason {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.38;
  }

  .verdict-reason.reason-rejected {
    color: color-mix(in srgb, var(--cui-danger) 82%, var(--cui-text-primary));
  }

  .actions {
    display: flex;
    gap: var(--cui-space-xs);
    align-items: center;
    flex-shrink: 0;
  }

  .verdict-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .delivery-pill,
  .verdict-pill,
  .trait-chip {
    display: inline-flex;
    align-items: center;
    padding: 2px 9px;
    border-radius: var(--cui-radius-full);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.03em;
    font-variant-numeric: tabular-nums;
  }

  .delivery-pill.tone-gold {
    background: color-mix(in srgb, var(--cui-gold) 15%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 44%, transparent);
    color: var(--cui-gold);
  }

  .delivery-pill.tone-mint {
    background: color-mix(in srgb, var(--cui-secondary) 15%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 44%, transparent);
    color: var(--cui-secondary);
  }

  .delivery-pill.tone-cyan {
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, transparent);
    color: var(--cui-primary);
  }

  .delivery-pill.tone-purple {
    background: color-mix(in srgb, var(--cui-accent) 18%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-accent) 45%, var(--cui-glass-border));
    color: color-mix(in srgb, var(--cui-accent) 35%, var(--cui-text-primary));
  }

  .delivery-pill.tone-warn {
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-gold) 38%, var(--cui-glass-border));
    color: var(--cui-gold);
  }

  .verdict-pill.recommended {
    background: color-mix(in srgb, var(--cui-secondary) 18%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 48%, transparent);
    color: var(--cui-secondary);
  }

  .verdict-pill.upgrade {
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 46%, transparent);
    color: var(--cui-primary);
  }

  .verdict-pill.eligible {
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    color: var(--cui-text-primary);
  }

  .verdict-pill.rejected {
    background: color-mix(in srgb, var(--cui-danger) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, transparent);
    color: var(--cui-danger);
  }

  .trait-chip {
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, transparent);
    color: var(--cui-primary);
  }

  .trait-chip.neg {
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-danger) 36%, transparent);
    color: var(--cui-danger);
  }

  .why-btn {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px 9px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .why-btn .material-icons {
    font-size: 13px;
  }

  @media (hover: hover) {
    .why-btn:hover {
      color: var(--cui-primary);
      border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
      background: var(--cui-surface-hover);
    }
  }

  .why-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .signal-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .signal {
    min-width: 0;
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 8px;
    padding: 5px 10px;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-hover);
    border: 1px solid transparent;
  }

  .signal span {
    color: var(--cui-text-tertiary);
    font-size: 0.68rem;
    font-weight: 600;
    flex-shrink: 0;
  }

  .signal strong {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    overflow-wrap: break-word;
  }

  .breakdown-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }

  .breakdown-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .breakdown-meta {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .meta-chip {
    padding: 3px 8px;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
  }

  .meta-chip strong {
    color: var(--cui-text-primary);
  }

  .delivery-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .full-release-name {
    padding: 6px 10px;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .breakdown-section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .section-heading {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .points-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 6px;
  }

  .point-item {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 6px 10px;
    border-radius: var(--cui-radius-control, 6px);
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 26%, var(--cui-glass-border));
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.7rem;
  }

  .point-item.is-neg {
    background: color-mix(in srgb, var(--cui-danger) 9%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-danger) 30%, var(--cui-glass-border));
  }

  .point-label {
    color: var(--cui-text-primary);
    line-height: 1.35;
    overflow-wrap: break-word;
  }

  .point-val {
    color: var(--cui-secondary);
    flex-shrink: 0;
  }

  .point-item.is-neg .point-val {
    color: var(--cui-danger);
  }

  .rejection-section {
    padding: 8px 10px;
    border-radius: var(--cui-radius-control, 6px);
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 28%, var(--cui-glass-border));
  }

  .rejection-section .section-heading {
    color: var(--cui-danger);
  }

  .rejection-list {
    margin: 0;
    padding-left: 1.1rem;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    line-height: 1.45;
  }

  .override-note {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .override-note strong {
    color: var(--cui-gold);
  }

  @media (max-width: 720px) {
    .release-header {
      flex-direction: column;
      align-items: stretch;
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
    .why-btn {
      min-height: 32px;
      padding: 4px 10px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .release-row,
    .why-btn {
      transition: none;
    }
  }
</style>
