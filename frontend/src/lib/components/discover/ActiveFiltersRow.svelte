<script lang="ts">
  import { Tag, Button } from '@media-set/core-ui';

  interface FilterPick {
    id: string;
    label: string;
    onRemove: () => void;
  }

  interface Props {
    picks: FilterPick[];
    onClearAll: () => void;
  }

  let { picks, onClearAll }: Props = $props();
</script>

{#if picks.length > 0}
  <div class="active-filters-row" role="group" aria-label="Active filters">
    {#each picks as pick (pick.id)}
      <Tag label={pick.label} variant="filter" size="sm" removable onRemove={pick.onRemove} />
    {/each}
    <Button variant="ghost" size="sm" onClick={onClearAll}>Clear picks</Button>
  </div>
{/if}

<style>
  .active-filters-row {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 0 var(--cui-screen-margin) var(--cui-space-xs);
  }
</style>
