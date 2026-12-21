<script lang="ts">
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

  const knownSizes = $derived(
    uniqueGrabFiles(set.files)
      .map((entry) => entry.file.size ?? 0)
      .filter((size) => size > 0),
  );
  const knownTotal = $derived(knownSizes.reduce((sum, size) => sum + size, 0));
  const unknownSizeCount = $derived(uniqueGrabFiles(set.files).length - knownSizes.length);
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
      <div class="uncut-warning"><span class="material-icons">info</span>{set.uncutReason}</div>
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
      <span class="material-icons">{expanded ? 'expand_less' : 'expand_more'}</span>
      {set.files.length} episodes · {uniqueGrabFiles(set.files).length} releases
    </button>
    <Button
      icon={isGrabbing ? 'sync' : 'download'}
      loading={isGrabbing}
      size="md"
      onclick={onGrab}
      disabled={isGrabbing}
    >
      GRAB {uniqueGrabFiles(set.files).length} RELEASES{downloadedCount > 0 ? ' · MISSING' : ''}
    </Button>
  </div>

  {#if expanded}
    <SmartGrabFileList files={set.files} />
  {/if}
</div>

<style>
  .set-card {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: 16px;
    margin-bottom: 10px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .quick-card {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-accent) 10%, var(--cui-surface-2)),
      color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2))
    );
    border-color: color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
  }

  .uncut-card {
    border-color: color-mix(in srgb, var(--cui-danger) 35%, var(--cui-glass-border)) !important;
    background: color-mix(in srgb, var(--cui-danger) 6%, var(--cui-surface-2)) !important;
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
    transition: width 0.3s ease;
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

  .uncut-warning .material-icons {
    font-size: 16px;
  }

  .set-actions {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-top: 12px;
  }

  .expand-files-btn {
    display: flex;
    align-items: center;
    gap: 4px;
    min-height: 36px;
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

  .expand-files-btn .material-icons {
    font-size: 18px;
  }

  @media (max-width: 768px) {
    .set-card {
      padding: 0.75rem;
    }
    .set-actions {
      flex-direction: column;
      gap: 0.5rem;
    }
    .expand-files-btn {
      min-height: 40px;
      width: 100%;
      justify-content: center;
    }
  }
</style>
