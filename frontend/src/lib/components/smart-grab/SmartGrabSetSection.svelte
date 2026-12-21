<script lang="ts">
  import { ChevronDown, ChevronUp, Layers, Server, Video } from 'lucide-svelte';
  import { Badge, type BadgeVariant } from '@media-set/core-ui';
  import SmartGrabSetCard from './SmartGrabSetCard.svelte';
  import type { SmartGrabSet } from './smartGrabUtils';

  interface Props {
    title: string;
    icon: string;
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
    icon,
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
</script>

<div class="grab-section" class:expanded>
  <button class="section-header" type="button" aria-expanded={expanded} onclick={onToggle}>
    <div class="section-left">
      <span class="section-icon" aria-hidden="true"
        >{#if icon === 'high_quality'}<Video size={18} />{:else if icon === 'group_work'}<Layers
            size={18}
          />{:else}<Server size={18} />{/if}</span
      >
      <span class="section-title">{title}</span>
      {#if badgeText}
        <Badge text={badgeText} variant={badgeVariant} size="xs" />
      {/if}
    </div>
    <div class="section-right">
      <span class="section-meta">{meta}</span>
      <span class="chevron" aria-hidden="true"
        >{#if expanded}<ChevronUp size={18} />{:else}<ChevronDown size={18} />{/if}</span
      >
    </div>
  </button>
  {#if expanded}
    <div class="section-content">
      {#if sets.length === 0}
        <div class="section-empty" role="status">No eligible {title.toLowerCase()} groups.</div>
      {:else}
        {#each sets as set (set.id)}
          <SmartGrabSetCard
            {set}
            expanded={expandedSetId === set.id}
            {isGrabbing}
            {downloadedCount}
            badgeVariant={title === 'BY QUALITY'
              ? 'quality'
              : title === 'BY RELEASE GROUP'
                ? 'source'
                : 'purple'}
            onToggleFiles={() => onToggleSet(set.id)}
            onGrab={() => onGrabSet(set)}
          />
        {/each}
      {/if}
    </div>
  {/if}
</div>

<style>
  .grab-section {
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .grab-section.expanded .section-header {
    background: var(--cui-surface-selected);
  }
  .section-header {
    width: 100%;
    min-height: var(--cui-touch-min);
    padding: var(--cui-space-sm);
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
    background: transparent;
    border: none;
    display: flex;
    justify-content: space-between;
    align-items: center;
    cursor: pointer;
    color: var(--cui-text-primary);
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .section-header:hover {
    background: var(--cui-surface-hover);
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
    font-family: var(--cui-font-body);
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-primary);
  }

  .section-meta {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    color: var(--cui-text-secondary);
  }

  .chevron {
    display: flex;
    color: var(--cui-text-tertiary);
  }

  .section-empty {
    padding: 1rem;
    text-align: center;
    color: var(--cui-text-tertiary);
    font-size: 0.78rem;
  }

  @media (max-width: 768px) {
    .section-header {
      min-height: 48px;
      padding: 0.75rem;
    }
    .section-title {
      font-size: 0.75rem;
    }
  }
</style>
