<script lang="ts">
  import { ChevronDown, ChevronUp, Download, Info } from 'lucide-svelte';
  import { Badge, Button, type BadgeVariant } from '@media-set/core-ui';
  import SmartGrabFileList from './SmartGrabFileList.svelte';
  import { coverageGradient, uniqueGrabFiles, type SmartGrabSet } from './smartGrabUtils';
  import { formatResultSize } from '../smart-search/resultUtils';

  interface Props {
    set: SmartGrabSet;
    expanded: boolean;
    isGrabbing: boolean;
    downloadedCount?: number;
    badgeVariant?: BadgeVariant;
    /** The Recommended card of the quick-grab section. */
    quick?: boolean;
    primaryBadgeText?: string;
    onToggleFiles?: () => void;
    onGrab?: () => void;
  }

  let {
    set,
    expanded,
    isGrabbing,
    downloadedCount = 0,
    badgeVariant = 'quality',
    quick = false,
    primaryBadgeText,
    onToggleFiles,
    onGrab,
  }: Props = $props();

  const releases = $derived(uniqueGrabFiles(set.files));
  const knownSizes = $derived(
    releases.map((entry) => entry.file.size ?? 0).filter((size) => size > 0),
  );
  const knownTotal = $derived(knownSizes.reduce((sum, size) => sum + size, 0));
  const unknownSizeCount = $derived(releases.length - knownSizes.length);
</script>

<div class="set-card" class:quick-card={quick} class:uncut-card={set.isUncut}>
  <div class="set-header">
    <Badge
      text={primaryBadgeText ?? set.name}
      variant={badgeVariant}
      size="sm"
      noDot={badgeVariant === 'purple'}
    />
    {#if set.isUncut}
      <Badge text="UNCUT" variant="warning" size="xs" />
    {:else if set.coverageKnown === false}
      <Badge text="Season coverage unknown" variant="warning" size="xs" />
    {:else if set.missingEpisodes.length > 0 || set.coverage < 100}
      <Badge text="Incomplete set" variant="warning" size="xs" />
    {:else if quick}
      <Badge text="Complete episode coverage" variant="success" size="xs" />
    {:else}
      <Badge text="Complete set" variant="success" size="xs" />
    {/if}
  </div>

  {#if set.files.some((entry) => entry.isFallback)}
    <Badge
      text={`+${set.files.filter((entry) => entry.isFallback).length} fallback`}
      variant="warning"
      size="xs"
    />
  {/if}
  <div class="set-info">
    <div class="coverage-row">
      <div class="coverage-bar-container">
        <div
          class="coverage-bar"
          style={`width:${set.coverage}%;background:${set.isUncut ? 'linear-gradient(90deg, var(--cui-gold), color-mix(in srgb, var(--cui-gold) 75%, var(--cui-surface-0)))' : coverageGradient(set.coverage)}`}
        ></div>
      </div>
      <span class="coverage-text"
        >{set.coverageKnown === false ? 'Unknown' : `${set.coverage.toFixed(0)}%`}</span
      >
    </div>
    <div class="set-stats">
      <span
        >{set.episodeCount}/{set.totalEpisodes}
        {set.coverageKnown === false ? 'discovered episodes' : 'episodes'}</span
      >
      <span class="dot">•</span>
      <span
        >{knownSizes.length
          ? `~${formatResultSize(knownTotal / knownSizes.length)} avg known`
          : 'Size unknown'}</span
      >
      <span class="dot">•</span>
      <span
        >{knownSizes.length
          ? `~${formatResultSize(knownTotal)} known total`
          : 'Total unknown'}{unknownSizeCount ? ` · ${unknownSizeCount} unknown` : ''}</span
      >
    </div>
    {#if set.isUncut}
      <div class="uncut-warning"><Info size={16} aria-hidden="true" />{set.uncutReason}</div>
    {:else if set.missingEpisodes.length > 0}
      <div class="missing-section">
        <span class="missing-label">Missing:</span>
        <div class="missing-tags">
          {#each set.missingEpisodes.slice(0, 8) as episode (episode)}
            <Badge text={`E${episode}`} variant="danger" size="xs" />
          {/each}
          {#if set.missingEpisodes.length > 8}
            <span class="missing-more">+{set.missingEpisodes.length - 8} more</span>
          {/if}
        </div>
      </div>
    {/if}
  </div>

  <div class="set-actions">
    <button class="expand-files-btn" type="button" aria-expanded={expanded} onclick={onToggleFiles}>
      {#if expanded}<ChevronUp size={18} aria-hidden="true" />{:else}<ChevronDown
          size={18}
          aria-hidden="true"
        />{/if}
      {set.files.length} episode{set.files.length === 1 ? '' : 's'} · {releases.length} release{releases.length ===
      1
        ? ''
        : 's'}
    </button>
    <Button loading={isGrabbing} size="md" onclick={onGrab} disabled={isGrabbing}>
      <Download size={16} aria-hidden="true" /> Grab {releases.length} release{releases.length === 1
        ? ''
        : 's'}{downloadedCount > 0 ? ' · Missing' : ''}
    </Button>
  </div>

  {#if expanded}
    <SmartGrabFileList files={set.files} />
  {/if}
</div>

<style>
  .set-card {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md) var(--cui-space-sm);
    border-top: 1px solid var(--cui-glass-border);
    overflow-wrap: anywhere;
  }
  .quick-card {
    border-color: var(--cui-glass-border-active);
  }
  .uncut-card {
    background: color-mix(in srgb, var(--cui-gold) 5%, transparent);
  }
  .set-header :global(.badge) {
    max-width: 100%;
    white-space: normal;
    line-height: 1.35;
  }
  .set-header {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .coverage-row {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
  }

  .coverage-bar-container {
    flex: 1;
    height: 6px;
    background: var(--cui-surface-active);
    border-radius: var(--cui-radius-md);
    overflow: hidden;
  }

  .coverage-bar {
    height: 100%;
    border-radius: var(--cui-radius-md);
  }

  .coverage-text {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 13px;
    font-weight: 700;
    color: var(--cui-text-primary);
    min-width: 40px;
    text-align: right;
  }

  .set-stats {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    color: var(--cui-text-secondary);
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .dot {
    color: var(--cui-text-tertiary);
  }

  .missing-section {
    margin-top: 10px;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    flex-wrap: wrap;
  }

  .missing-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--cui-danger);
    padding-top: 2px;
  }

  .missing-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .missing-more {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    color: var(--cui-text-tertiary);
  }

  .uncut-warning {
    margin-top: 10px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--cui-gold);
    font-weight: 500;
    padding: 8px 12px;
    background: color-mix(in srgb, var(--cui-gold) 10%, transparent);
    border-radius: var(--cui-radius-md);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 24%, transparent);
  }

  .set-actions {
    flex-wrap: wrap;
    justify-content: space-between;
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .expand-files-btn {
    display: flex;
    align-items: center;
    gap: 4px;
    min-height: var(--cui-touch-min);
    padding: 8px 12px;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .expand-files-btn:hover {
    background: var(--cui-surface-active);
    border-color: var(--cui-glass-border-active);
    color: var(--cui-text-primary);
  }

  .expand-files-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (max-width: 768px) {
    .set-card {
      padding-inline: 0;
    }
    .set-actions :global(button) {
      width: 100%;
      white-space: normal;
    }
    .set-actions {
      flex-wrap: wrap;
      justify-content: space-between;
      flex-direction: column;
      gap: 0.5rem;
    }
    .expand-files-btn {
      width: 100%;
      justify-content: center;
    }
  }
</style>
