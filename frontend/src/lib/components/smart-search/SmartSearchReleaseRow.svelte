<script lang="ts" module>
  let nextVerdictPanelUid = 0;
</script>

<script lang="ts">
  import { ChevronDown, ChevronUp, Download, Info, TriangleAlert } from 'lucide-svelte';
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

<div class="release-row">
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
        variant="ghost"
        aria-label={`Details for ${file.name ?? 'release'}`}
        onclick={() => onDetails?.(file)}><Info size={16} aria-hidden="true" /> Details</Button
      >
      {#if canDownload}
        {#if isRejected}
          <Button
            size="sm"
            variant="ghost"
            class="force-grab"
            title="Overrides profile rejection and downloads this release anyway"
            onclick={(event: MouseEvent) => onDownload?.(file, event)}
            ><TriangleAlert size={16} aria-hidden="true" /> Force Grab</Button
          >
        {:else}
          <Button size="sm" onclick={(event: MouseEvent) => onDownload?.(file, event)}
            ><Download size={16} aria-hidden="true" /> Grab</Button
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
          aria-controls={breakdownOpen ? panelId : undefined}
          onclick={() => (breakdownOpen = !breakdownOpen)}
        >
          <span>{breakdownOpen ? 'Hide Why' : 'Why?'}</span>
          {#if breakdownOpen}<ChevronUp size={16} aria-hidden="true" />{:else}<ChevronDown
              size={16}
              aria-hidden="true"
            />{/if}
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
    container: release / inline-size;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 6px;
    padding: var(--cui-space-sm) 0;
    border-bottom: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    overflow-wrap: anywhere;
    font-variant-numeric: tabular-nums;
  }
  .release-header,
  .release-heading,
  .actions,
  .verdict-strip,
  .signal-grid,
  .signal,
  .breakdown-meta,
  .point-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .release-header,
  .point-item {
    justify-content: space-between;
  }
  .release-title-block {
    min-width: 0;
  }
  .release-heading {
    align-items: baseline;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .rank {
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    flex-shrink: 0;
  }
  .verdict-reason {
    margin: 3px 0 0;
  }
  .actions :global(.force-grab) {
    color: var(--cui-gold);
  }
  .actions {
    flex-shrink: 0;
  }
  .verdict-strip,
  .signal-grid,
  .signal,
  .breakdown-meta {
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .delivery-pill,
  .verdict-pill {
    font-weight: 700;
  }
  .tone-gold,
  .tone-warn {
    color: var(--cui-gold);
  }
  .tone-cyan,
  .upgrade {
    color: var(--cui-primary);
  }
  .tone-purple {
    color: color-mix(in srgb, var(--cui-score-elite) 40%, var(--cui-text-primary));
  }
  .tone-mint,
  .recommended,
  .eligible,
  .point-val {
    color: var(--cui-secondary);
  }
  .verdict-pill {
    background: color-mix(in srgb, currentColor 9%, transparent);
    border-radius: var(--cui-radius-sm);
    padding: 3px 7px;
  }
  .rejected,
  .reason-rejected,
  .neg,
  .is-neg .point-val,
  .rejection-section .section-heading {
    color: color-mix(in srgb, var(--cui-danger) 80%, var(--cui-text-primary));
  }
  .why-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 32px;
    padding: 0 8px;
    border-radius: var(--cui-radius-sm);
    border: 0;
    background: transparent;
    color: var(--cui-primary);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  @media (hover: hover) {
    .why-btn:hover {
      background: var(--cui-surface-hover);
    }
  }
  .why-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
  }
  .signal {
    gap: 0 5px;
  }
  .signal strong,
  .meta-chip strong,
  .section-heading,
  .rejection-list {
    color: var(--cui-text-primary);
  }
  .breakdown-panel {
    display: grid;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm);
    background: var(--cui-surface-2);
  }
  .full-release-name {
    font-family: var(--cui-font-mono);
    white-space: pre-wrap;
  }
  .section-heading {
    font-weight: 600;
  }
  .points-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
    gap: 0 var(--cui-space-lg);
  }
  .point-item {
    padding-block: 4px;
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .point-val {
    flex-shrink: 0;
  }
  .rejection-list {
    padding-inline-start: 1rem;
    margin-block: 4px;
  }
  .override-note {
    margin: 0;
  }
  .override-note strong {
    color: var(--cui-gold);
  }
  @container release (width < 580px) {
    .release-header {
      flex-direction: column;
      align-items: stretch;
    }
    .actions {
      flex-wrap: wrap;
    }
    .actions :global(button) {
      flex: 1 0 auto;
      min-height: var(--cui-touch-min);
    }
    .signal-grid {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @media (pointer: coarse), (max-width: 720px) {
    .why-btn {
      min-height: var(--cui-touch-min);
    }
  }
</style>
