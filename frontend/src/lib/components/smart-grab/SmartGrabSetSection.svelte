<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { Disclosure, navigateDisclosure } from '@media-set/core-ui';
  import type { ChevronDown } from 'lucide-svelte';
  import { Badge, type BadgeVariant } from '@media-set/core-ui';
  import SmartGrabSetCard from './SmartGrabSetCard.svelte';
  import type { SmartGrabSet } from './smartGrabUtils';

  interface Props {
    title: string;
    icon: typeof ChevronDown;
    meta: string;
    sets: SmartGrabSet[];
    expanded: boolean;
    expandedSetId: string | null;
    isGrabbing: boolean;
    downloadedCount?: number;
    badgeText?: string;
    badgeVariant?: BadgeVariant;
    onToggle?: () => void;
    onToggleSet: (id: string) => void;
    onGrabSet: (set: SmartGrabSet) => void;
  }

  let {
    title,
    icon: Icon,
    meta,
    sets,
    expanded,
    expandedSetId,
    isGrabbing,
    downloadedCount = 0,
    badgeText,
    badgeVariant = 'info',
    onToggle,
    onToggleSet,
    onGrabSet,
  }: Props = $props();
  const panelId = $props.id();
</script>

<div class="grab-section" class:expanded>
  <button
    class="section-header u044-q"
    type="button"
    id="{panelId}-trigger"
    aria-controls={panelId}
    onkeydown={navigateDisclosure}
    aria-expanded={expanded}
    onclick={onToggle}
  >
    <div class="section-left">
      <span class="section-icon" aria-hidden="true"><Icon size={18} /></span>
      <span class="section-title">{title}</span>
      {#if badgeText}
        <Badge text={badgeText} variant={badgeVariant} size="xs" />
      {/if}
    </div>
    <div class="section-right">
      <span class="section-meta">{meta}</span>
      <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
    </div>
  </button>
  <Disclosure bodyOnly id={panelId} open={expanded}>
    <div class="section-content u044-group">
      {#if sets.length === 0}
        <div class="section-empty" role="status">No eligible {title.toLowerCase()} groups.</div>
      {:else}
        {#each sets as set (set.id)}
          <SmartGrabSetCard
            {set}
            expanded={expandedSetId === set.id}
            {isGrabbing}
            {downloadedCount}
            badgeVariant={title === 'By quality'
              ? 'quality'
              : title === 'By release group'
                ? 'source'
                : 'purple'}
            onToggleFiles={() => onToggleSet(set.id)}
            onGrab={() => onGrabSet(set)}
          />
        {/each}
      {/if}
    </div>
  </Disclosure>
</div>

<style>
  .grab-section {
    border-bottom: 1px solid var(--cui-line, var(--cui-glass-border));
  }
  .grab-section.expanded .section-header {
    background: var(--cui-surface-selected);
  }
  .section-header {
    width: 100%;
    min-height: var(--cui-row-height, 56px);
    padding: var(--cui-space-sm) var(--cui-space-xs);
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
    background: transparent;
    border: none;
    display: flex;
    justify-content: space-between;
    align-items: center;
    cursor: pointer;
    color: var(--cui-text-primary);
    transition: background-color 0.4s var(--ux-ease);
  }
  @media (hover: hover) {
    .section-header:hover {
      background: var(--cui-surface-hover);
    }
  }
  .section-header:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .section-left,
  .section-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }
  .section-icon {
    display: flex;
    color: var(--cui-text-secondary);
  }
  .section-title {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .section-meta {
    font: 400 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .section-empty {
    padding: var(--cui-space-md);
    text-align: center;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-sm);
  }
  @media (prefers-reduced-motion: reduce) {
    .section-header {
      transition: none;
    }
  }
</style>
