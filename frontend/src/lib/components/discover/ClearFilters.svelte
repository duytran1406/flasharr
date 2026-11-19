<script lang="ts">
  interface Props {
    active: boolean;
    onclick: () => void;
  }

  let { active, onclick }: Props = $props();
</script>

{#if active}
  <button type="button" class="clear-all" {onclick}>
    <span class="material-icons" aria-hidden="true">refresh</span>
    <span>Clear filters</span>
  </button>
{/if}

<style>
  .clear-all {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs, 6px);
    padding: 0 var(--cui-space-sm, 10px);
    min-height: var(--cui-touch-min, 36px);
    background: transparent;
    border: 1px dashed var(--cui-border-subtle, rgba(255, 255, 255, 0.1));
    border-radius: var(--cui-radius-md, 8px);
    color: var(--cui-text-secondary, #9ca3af);
    font-size: var(--cui-text-sm, 0.875rem);
    font-weight: 500;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast, 120ms) ease,
      border-color var(--cui-duration-fast, 120ms) ease;
  }
  .clear-all:hover {
    color: var(--cui-danger, #ef4444);
    border-color: var(--cui-danger, #ef4444);
  }
  .material-icons {
    font-size: 1rem;
  }
</style>
