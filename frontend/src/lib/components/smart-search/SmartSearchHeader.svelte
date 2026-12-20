<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';

  interface Props {
    loading?: boolean;
    title?: string;
    year?: string | number | null;
    canSmartGrab?: boolean;
    onClose?: () => void;
    onSmartGrab?: () => void;
  }

  let {
    loading = false,
    title = 'Results',
    year = null,
    canSmartGrab = false,
    onClose,
    onSmartGrab,
  }: Props = $props();
</script>

<div class="header-main">
  <div class="badge-row">
    <Badge text="SMART SEARCH" variant="smart" size="sm" />
    <span class="header-hint">Ranked by Quality Profile &amp; instant download speed</span>
  </div>
  <h2>
    {loading ? 'Searching VIP catalogs, Debrid cache & indexers…' : title}
    {#if year && !loading}<span class="year">({year})</span>{/if}
  </h2>
</div>
<div class="header-actions">
  {#if canSmartGrab}
    <Button
      icon="auto_awesome"
      size="md"
      title="Automatically pick the highest-scored releases across episodes"
      onclick={() => onSmartGrab?.()}>Auto-Pick Best (Smart Grab)</Button
    >
  {/if}
  <button
    type="button"
    class="close-btn"
    onclick={() => onClose?.()}
    aria-label="Close Smart Search"
  >
    <span class="material-icons" aria-hidden="true">close</span>
  </button>
</div>

<style>
  .header-main {
    flex: 1;
    min-width: 0;
  }

  .badge-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .header-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  h2 {
    margin: var(--cui-space-xs) 0 0;
    font-size: var(--cui-text-xl);
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .year {
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-weight: 500;
    margin-left: var(--cui-space-xs);
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: 1rem;
  }

  .close-btn {
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border-radius: var(--cui-radius-full);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .close-btn:hover {
      background: var(--cui-surface-active);
      border-color: var(--cui-glass-border-active);
      color: var(--cui-text-primary);
    }
  }

  .close-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (max-width: 640px) {
    .header-hint {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .close-btn {
      transition: none;
    }
  }
</style>
