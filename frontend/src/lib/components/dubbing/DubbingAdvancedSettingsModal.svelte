<script lang="ts">
  import { RotateCcw, SlidersHorizontal, X } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import type { DubbingCapabilitiesResponse, DubbingHealthResponse } from '$lib/api/dubbing';
  import DubbingEngineOverrides from './DubbingEngineOverrides.svelte';
  import {
    buildEngineOverrideDelta,
    countModifiedOverrides,
    type EngineOverrideValues,
    type WizardDerivedDefaults,
  } from './dubbingWizardHelpers';

  interface Props {
    open: boolean;
    draft: EngineOverrideValues;
    defaults: WizardDerivedDefaults;
    capabilities: DubbingCapabilitiesResponse | null;
    health: DubbingHealthResponse | null;
    onChange: (next: EngineOverrideValues) => void;
    onReset: () => void;
    onClose: () => void;
  }

  let {
    open,
    draft,
    defaults,
    capabilities,
    health,
    onChange,
    onReset,
    onClose,
  }: Props = $props();

  const modifiedCount = $derived(
    countModifiedOverrides(buildEngineOverrideDelta(draft, defaults.engine)),
  );
</script>

<Modal
  {open}
  {onClose}
  size="lg"
  noPad
  accent="var(--cui-primary)"
  ariaLabel="Advanced Dubbing Settings"
>
  {#snippet header()}
    <div class="asm-header">
      <div class="asm-title-row">
        <SlidersHorizontal size={16} aria-hidden="true" />
        <h3 class="asm-title">Advanced Settings</h3>
        {#if modifiedCount > 0}
          <Badge tone="warning" size="xs" mono>Modified ({modifiedCount})</Badge>
        {:else}
          <Badge tone="neutral" size="xs">Using Defaults</Badge>
        {/if}
      </div>
      <button type="button" class="cui-icon-button" aria-label="Close" onclick={onClose}>
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <div class="asm-body">
    <DubbingEngineOverrides
      {draft}
      {defaults}
      {capabilities}
      {health}
      embedded
      open
      hideStyleFields
      {onChange}
      {onReset}
    />
  </div>

  {#snippet footer()}
    <div class="asm-footer">
      <Button variant="ghost" size="sm" disabled={modifiedCount === 0} onclick={onReset}>
        <RotateCcw size={13} aria-hidden="true" />
        Reset to Defaults
      </Button>
      <Button variant="primary" size="sm" onclick={onClose}>Done</Button>
    </div>
  {/snippet}
</Modal>

<style>
  .asm-header {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.85rem 1.15rem;
    border-bottom: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }
  .asm-title-row {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--cui-primary);
  }
  .asm-title {
    margin: 0;
    font: 700 var(--cui-text-md) / 1.2 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .asm-body {
    padding: 1rem 1.15rem;
    overflow: visible;
  }
  .asm-footer {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.8rem 1.15rem;
    border-top: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
  }
</style>
