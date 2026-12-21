<script lang="ts">
  import { ChevronDown, ChevronUp, ListChecks } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';
  import SmartGrabSetCard from './SmartGrabSetCard.svelte';
  import {
    uniqueGrabFiles,
    type QuickGrabScenario,
    type SmartGrabFile,
    type SmartGrabPlan,
    type SmartGrabSet,
  } from './smartGrabUtils';

  interface Props {
    plan: SmartGrabPlan;
    expanded: boolean;
    filesExpanded: boolean;
    isGrabbing: boolean;
    onToggle?: () => void;
    onToggleFiles?: () => void;
    onGrab: () => void;
    onGrabScenario: (files: SmartGrabFile[]) => void;
  }

  let {
    plan,
    expanded,
    filesExpanded,
    isGrabbing,
    onToggle,
    onToggleFiles,
    onGrab,
    onGrabScenario,
  }: Props = $props();

  /** Id of the expanded alternative plan card. */
  let expandedAlternativeId = $state<string | null>(null);

  const balanced = $derived(
    plan.quickGrabScenarios.find((scenario) => scenario.kind === 'balanced'),
  );
  // Same-source plans are listed in the BY SOURCE section instead.
  const alternatives = $derived(
    plan.quickGrabScenarios.filter(
      (scenario) => scenario.kind !== 'balanced' && scenario.kind !== 'same_source',
    ),
  );
  const balancedFiles = $derived(balanced?.files ?? plan.quickGrabInfo.files);
  const knownSizes = $derived(
    uniqueGrabFiles(balancedFiles)
      .map((entry) => entry.file.size ?? 0)
      .filter((size) => size > 0),
  );
  const balancedSet = $derived<SmartGrabSet>({
    id: balanced?.id ?? 'balanced',
    name: 'Balanced',
    episodeCount: balancedFiles.length,
    totalEpisodes: plan.totalAvailableEpisodes,
    coverage:
      balanced?.coverage ??
      (plan.totalAvailableEpisodes
        ? (plan.quickGrabInfo.count / plan.totalAvailableEpisodes) * 100
        : 0),
    avgSize: knownSizes.length
      ? knownSizes.reduce((sum, size) => sum + size, 0) / knownSizes.length
      : 0,
    missingEpisodes: balanced?.missingEpisodes ?? [],
    coverageKnown: plan.coverageKnown,
    files: balancedFiles,
  });

  const scenarioSet = (scenario: QuickGrabScenario): SmartGrabSet => ({
    id: scenario.id,
    name: scenario.name,
    episodeCount: scenario.files.length,
    totalEpisodes: plan.totalAvailableEpisodes,
    coverage: scenario.coverage,
    avgSize: 0,
    missingEpisodes: scenario.missingEpisodes,
    coverageKnown: scenario.coverageKnown,
    files: scenario.files,
  });
</script>

<div class="grab-section" class:expanded>
  <button class="section-header" type="button" aria-expanded={expanded} onclick={onToggle}>
    <div class="section-left">
      <span class="section-icon" aria-hidden="true"><ListChecks size={18} /></span><span
        class="section-title">RECOMMENDED</span
      ><Badge text="BALANCED" variant="best" size="xs" />
    </div>
    <div class="section-right">
      <span class="section-meta">{balancedSet.episodeCount}/{plan.totalAvailableEpisodes}</span
      ><span class="chevron" aria-hidden="true"
        >{#if expanded}<ChevronUp size={18} />{:else}<ChevronDown size={18} />{/if}</span
      >
    </div>
  </button>
  {#if expanded}
    <div class="section-content">
      <SmartGrabSetCard
        set={balancedSet}
        quick
        expanded={filesExpanded}
        {isGrabbing}
        downloadedCount={plan.downloadedCount}
        badgeVariant="smart"
        primaryBadgeText="Recommended"
        {onToggleFiles}
        onGrab={() => (balanced ? onGrabScenario(balanced.files) : onGrab())}
      />
      {#if balanced}
        <div class="facts" aria-label="Balanced plan summary">
          <span>{balanced.sourceCount} source{balanced.sourceCount === 1 ? '' : 's'}</span><span
            >{balanced.acquisitionCount} acquisition{balanced.acquisitionCount === 1
              ? ''
              : 's'}</span
          >{#each balanced.warnings as warning (warning)}<span class="warning">{warning}</span
            >{/each}
        </div>
      {/if}
      {#if alternatives.length}
        <h3>Alternative plans</h3>
        {#each alternatives as scenario (scenario.id)}
          <SmartGrabSetCard
            set={scenarioSet(scenario)}
            expanded={expandedAlternativeId === scenario.id}
            {isGrabbing}
            downloadedCount={plan.downloadedCount}
            badgeVariant="source"
            primaryBadgeText={scenario.kind.replaceAll('_', ' ')}
            onToggleFiles={() =>
              (expandedAlternativeId = expandedAlternativeId === scenario.id ? null : scenario.id)}
            onGrab={() => onGrabScenario(scenario.files)}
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
  }

  .section-header:hover {
    background: var(--cui-surface-hover);
  }

  .section-header:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .section-left,
  .section-right,
  .facts {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }

  .section-icon {
    display: flex;
    color: var(--cui-primary);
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

  h3 {
    margin: 1rem 0.25rem 0.5rem;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .facts {
    padding: 0.25rem 0.35rem var(--cui-space-sm);
    flex-wrap: wrap;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
  }

  .facts span {
    padding: 0.2rem 0.5rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-hover);
  }

  .facts .warning {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 30%, var(--cui-glass-border));
  }

  @media (max-width: 768px) {
    .section-header {
      padding: 0.75rem;
    }
    .section-title {
      font-size: 0.75rem;
    }
  }
</style>
