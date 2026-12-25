<script lang="ts">
  import { Modal, FilterPill } from '@media-set/core-ui';

  interface Option {
    id: string;
    label: string;
    selected: boolean;
    spanFull?: boolean;
    onSelect: () => void;
  }

  interface Props {
    open: boolean;
    title: string;
    options: Option[];
    twoCol?: boolean;
    onClose: () => void;
  }

  let { open, title, options, twoCol = false, onClose }: Props = $props();
</script>

<Modal {open} {onClose} presentation="sheet" size="md" {title} ariaLabel={title}>
  <div class="sheet-options" class:two-col={twoCol}>
    {#each options as option (option.id)}
      <div class:span-full={option.spanFull}>
        <FilterPill
          label={option.label}
          variant="chip"
          selected={option.selected}
          onClick={option.onSelect}
          class="sheet-pill"
        />
      </div>
    {/each}
  </div>
</Modal>

<style>
  .sheet-options {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }
  .sheet-options.two-col {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .span-full {
    grid-column: 1 / -1;
  }
  .sheet-options :global(.sheet-pill),
  .sheet-options :global(.sheet-pill .cui-pill) {
    width: 100%;
    justify-content: center;
  }
</style>
