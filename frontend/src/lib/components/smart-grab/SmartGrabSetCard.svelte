<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { Disclosure, navigateDisclosure } from '@media-set/core-ui';
  import { Download, Info } from 'lucide-svelte';
  import { Badge, Button, PrimaryButton, type BadgeVariant } from '@media-set/core-ui';
  import SmartGrabFileList from './SmartGrabFileList.svelte';
  import { uniqueGrabFiles, type SmartGrabSet } from './smartGrabUtils';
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
  const panelId = $props.id();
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
          class:complete={set.coverageKnown !== false &&
            !set.missingEpisodes.length &&
            set.coverage >= 100 &&
            !set.isUncut}
          class:uncut={set.isUncut}
          style:width={(set.coverageKnown === false ? 0 : Math.min(100, set.coverage)) + '%'}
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
    <button
      class="expand-files-btn cui-button u044-q"
      data-variant="ghost"
      type="button"
      id="{panelId}-trigger"
      aria-controls={panelId}
      onkeydown={navigateDisclosure}
      aria-expanded={expanded}
      onclick={onToggleFiles}
    >
      <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
      {set.files.length} episode{set.files.length === 1 ? '' : 's'} · {releases.length} release{releases.length ===
      1
        ? ''
        : 's'}
    </button>
    {#if quick}
      <PrimaryButton loading={isGrabbing} size="md" onclick={onGrab} disabled={isGrabbing}>
        <Download size={16} aria-hidden="true" /> Grab {releases.length} release{releases.length ===
        1
          ? ''
          : 's'}{downloadedCount > 0 ? ' · Missing' : ''}
      </PrimaryButton>
    {:else}
      <Button
        variant="primary"
        loading={isGrabbing}
        size="md"
        onclick={onGrab}
        disabled={isGrabbing}
      >
        <Download size={16} aria-hidden="true" /> Grab {releases.length} release{releases.length ===
        1
          ? ''
          : 's'}{downloadedCount > 0 ? ' · Missing' : ''}
      </Button>
    {/if}
  </div>

  <Disclosure bodyOnly id={panelId} open={expanded}>
    <SmartGrabFileList files={set.files} />
  </Disclosure>
</div>

<style>
  .set-card {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md) 0;
    border-top: 1px solid var(--cui-line, var(--cui-glass-border));
    overflow-wrap: anywhere;
  }
  .quick-card {
    border-top: 0;
  }
  .uncut-card {
    background: color-mix(in srgb, var(--cui-warning) 5%, transparent);
  }
  .set-header {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }
  .set-header :global(.badge) {
    max-width: 100%;
    white-space: normal;
    line-height: 1.35;
  }
  .set-info {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .coverage-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
  }
  .coverage-bar-container {
    flex: 1;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-3);
    overflow: hidden;
  }
  .coverage-bar {
    height: 100%;
    border-radius: inherit;
    background: var(--cui-primary);
    transition: width var(--cui-duration-base) var(--cui-ease-out);
  }
  .coverage-bar.complete {
    background: var(--cui-success);
  }
  .coverage-bar.uncut {
    background: var(--cui-warning);
  }
  .coverage-text {
    font: 600 var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
    min-width: 4ch;
    text-align: right;
  }
  .set-stats {
    font: 400 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }
  .dot {
    color: var(--cui-text-tertiary);
  }
  .missing-section {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }
  .missing-label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-danger);
  }
  .missing-tags {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
  }
  .missing-more {
    font: 400 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }
  .uncut-warning {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-size: var(--cui-text-xs);
    color: var(--cui-warning);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: color-mix(in srgb, var(--cui-warning) 8%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-warning) 24%, transparent);
    border-radius: var(--cui-radius-control);
  }
  .set-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .expand-files-btn {
    font: 500 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  @media (max-width: 768px) {
    .set-actions {
      flex-direction: column;
      align-items: stretch;
    }
    .set-actions :global(button) {
      width: 100%;
      white-space: normal;
    }
    .expand-files-btn {
      justify-content: center;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .expand-files-btn,
    .coverage-bar {
      transition: none;
    }
  }
</style>
