<script lang="ts">
  import { DISCOVER_LISTS, type DiscoverList } from '$lib/stores/discover.svelte';

  interface Props {
    list: DiscoverList;
    onchange: (list: DiscoverList) => void;
  }

  let { list, onchange }: Props = $props();
</script>

<label class="list-filter">
  <span class="material-icons" aria-hidden="true">sort</span>
  <select
    class="list-select"
    value={list}
    onchange={(e) => onchange((e.currentTarget as HTMLSelectElement).value as DiscoverList)}
  >
    {#each DISCOVER_LISTS as opt (opt.value)}
      <option value={opt.value}>{opt.label}</option>
    {/each}
  </select>
</label>

<style>
  .list-filter {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs, 6px);
    padding: 0 var(--cui-space-sm, 10px);
    min-height: var(--cui-touch-min, 36px);
    background: var(--cui-surface-elevated, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    border-radius: var(--cui-radius-md, 8px);
    color: var(--cui-text-secondary, #9ca3af);
  }
  .list-filter:focus-within {
    border-color: var(--cui-primary, #a78bfa);
  }
  .material-icons {
    font-size: 1rem;
  }
  .list-select {
    appearance: none;
    background: transparent;
    border: none;
    color: var(--cui-text-primary, #fff);
    font-size: var(--cui-text-sm, 0.875rem);
    font-weight: 600;
    padding: 0.2rem 1.4rem 0.2rem 0;
    cursor: pointer;
    background-image:
      linear-gradient(45deg, transparent 50%, currentColor 50%),
      linear-gradient(135deg, currentColor 50%, transparent 50%);
    background-position:
      calc(100% - 6px) 50%,
      calc(100%) 50%;
    background-size:
      4px 4px,
      4px 4px;
    background-repeat: no-repeat;
  }
  .list-select option {
    background: var(--cui-surface-elevated, #111827);
  }
</style>
