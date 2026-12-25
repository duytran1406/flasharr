<!-- Lucian UX/UI Prompt #178 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#178 -->
<script lang="ts">
  import { onMount } from 'svelte';

  export interface LucianBulkAction {
    id: string;
    label: string;
    primary?: boolean;
    disabled?: boolean;
  }

  interface Props {
    selectedCount: number;
    totalCount?: number;
    countLabel?: string;
    actions: LucianBulkAction[];
    alwaysVisible?: boolean;
    undoLabel?: string;
    showUndo?: boolean;
    onaction?: (actionId: string) => void;
    onundo?: () => void;
  }

  let {
    selectedCount,
    totalCount = 0,
    countLabel,
    actions,
    alwaysVisible = true,
    undoLabel = 'Undo',
    showUndo = false,
    onaction,
    onundo,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let visible = $derived(alwaysVisible || selectedCount > 0);
  let displayCount = $derived(
    countLabel ?? (totalCount > 0 ? `${selectedCount}/${totalCount}` : `${selectedCount}`)
  );

  onMount(() => {
    return () => {};
  });
</script>

<div bind:this={root} class="ux u178" data-state="selected-{selectedCount}">
  {#if visible}
    <div class="dock" class:active={selectedCount > 0}>
      <span class="count" aria-live="polite">{displayCount}</span>
      <div class="dock-actions">
        {#each actions as act (act.id)}
          <button
            type="button"
            class:primary={act.primary}
            disabled={act.disabled}
            onclick={() => onaction?.(act.id)}
          >
            {act.label}
          </button>
        {/each}
      </div>
    </div>
  {/if}
  {#if showUndo}
    <button type="button" class="restore" onclick={() => onundo?.()}>
      {undoLabel} ↶
    </button>
  {/if}
</div>

<style>
  :global(.u178) {
    width: 100%;
    max-width: 100%;
    font-size: 13px;
    line-height: 1.4;
    position: relative;
    font-variant-numeric: tabular-nums;
  }
  :global(.u178 button) {
    border: 1px solid var(--ux-line-2);
    background: var(--ux-surface);
    border-radius: 9px;
    padding: 6px 10px;
    min-height: 34px;
    transition:
      background 0.2s,
      transform 0.3s,
      color 0.2s;
    color: var(--ux-ink);
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }
  :global(.u178 button:hover:not(:disabled)) {
    background: var(--ux-surface-3);
  }
  :global(.u178 button:active:not(:disabled)) {
    transform: translateY(1px);
  }
  :global(.u178 button:disabled) {
    opacity: 0.4;
    cursor: default;
  }
  :global(.u178 button.primary) {
    background: var(--ux-accent);
    color: var(--ux-accent-ink);
    border-color: transparent;
  }
  :global(.u178 :focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  :global(.u178 .dock) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 12px;
    border-radius: 14px;
    background: var(--ux-surface-2);
    border: 1px solid var(--ux-line);
    color: var(--ux-ink);
    transform: translateY(4px);
    opacity: 0.85;
    transition:
      transform 0.35s var(--ux-ease),
      opacity 0.3s var(--ux-ease),
      border-color 0.3s;
  }
  :global(.u178 .dock.active) {
    transform: none;
    opacity: 1;
    border-color: var(--ux-line-2);
  }
  :global(.u178 .count) {
    font-size: 12px;
    font-weight: 700;
    color: var(--ux-ink-2);
  }
  :global(.u178 .dock-actions) {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  :global(.u178 .restore) {
    border: 0;
    background: none;
    font-size: 12px;
    padding: 0;
    min-height: 28px;
    display: block;
    margin: 8px auto 0;
    color: var(--ux-accent);
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u178 *),
    :global(.u178 *::before),
    :global(.u178 *::after) {
      animation: none !important;
      transition: none !important;
    }
  }
</style>
