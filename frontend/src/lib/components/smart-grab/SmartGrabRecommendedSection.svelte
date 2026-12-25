<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { Disclosure, navigateDisclosure } from '@media-set/core-ui';
  import { ListChecks } from 'lucide-svelte';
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
      <span class="section-icon" aria-hidden="true"><ListChecks size={18} /></span><span
        class="section-title">Recommended</span
      ><Badge text="Balanced" variant="best" size="xs" />
    </div>
    <div class="section-right">
      <span class="section-meta">{balancedSet.episodeCount}/{plan.totalAvailableEpisodes}</span
      ><span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
    </div>
  </button>
  <Disclosure bodyOnly id={panelId} open={expanded}>
    <div class="section-content u044-group">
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
  h3 {
    margin: var(--cui-space-md) 0 var(--cui-space-xs);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .facts {
    padding-block: var(--cui-space-sm);
    color: var(--cui-text-secondary);
    font: 400 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .facts span {
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    border: 1px solid var(--cui-line, var(--cui-glass-border));
  }
  .facts .warning {
    color: var(--cui-warning);
    border-color: color-mix(in srgb, var(--cui-warning) 30%, var(--cui-glass-border));
  }
  @media (prefers-reduced-motion: reduce) {
    .section-header {
      transition: none;
    }
  }
</style>
