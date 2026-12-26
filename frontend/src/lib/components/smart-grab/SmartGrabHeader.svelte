<script lang="ts">
  import { ArrowLeft, X } from 'lucide-svelte';
  import { Button } from '@media-set/core-ui';
  import LucianSwitch from '$lib/components/ui/LucianSwitch.svelte';

  interface Props {
    title: string;
    downloadedCount: number;
    skipDownloaded: boolean;
    disabled?: boolean;
    onSkipToggle: (skip: boolean) => void;
    onBack?: () => void;
    onClose?: () => void;
  }

  let {
    title,
    downloadedCount,
    skipDownloaded,
    disabled = false,
    onSkipToggle,
    onBack,
    onClose,
  }: Props = $props();
</script>

<div class="sg-header">
  <div class="header-top">
    <div class="header-info">
      {#if onBack}
        <Button variant="ghost" size="sm" onclick={onBack} {disabled}>
          <ArrowLeft size={14} aria-hidden="true" /> Back to results
        </Button>
      {/if}
      <div class="title-block">
        <h2 class="modal-title">{title}</h2>
        <p class="modal-subtitle">
          Smart Grab · Multi-source cherry-pick{downloadedCount > 0
            ? ` · ${downloadedCount} already downloaded`
            : ''}
        </p>
      </div>
    </div>
    <button
      class="cui-icon-button close-btn"
      type="button"
      onclick={onClose}
      aria-label="Close Smart Grab"
    >
      <X size={18} aria-hidden="true" />
    </button>
  </div>

  {#if downloadedCount > 0}
    <div class="skip-switch-wrap">
      <LucianSwitch
        checked={skipDownloaded}
        {disabled}
        label="Episode filter"
        offText="Grab all episodes"
        onText="Missing episodes only"
        onchange={onSkipToggle}
      />
    </div>
  {/if}
</div>

<style>
  .sg-header {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .header-top {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: start;
    gap: var(--cui-space-sm);
  }
  .header-info {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs) var(--cui-space-sm);
    min-width: 0;
  }
  .title-block {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .modal-title {
    margin: 0;
    font-size: 1.2rem;
    line-height: 1.25;
  }
  .modal-subtitle {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
  }
  .skip-switch-wrap {
    max-width: 340px;
  }
  .close-btn {
    min-width: 38px;
    min-height: 38px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
  }
  @media (pointer: coarse) {
    .close-btn {
      min-width: 44px;
      min-height: 44px;
    }
  }
</style>
