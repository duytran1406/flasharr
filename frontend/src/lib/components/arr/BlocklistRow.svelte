<script lang="ts">
  import type { BlocklistItemDto } from '$lib/api/generated/BlocklistItemDto';

  interface Props {
    item: BlocklistItemDto;
    onRemove: (id: number) => void;
  }

  let { item, onRemove }: Props = $props();
</script>

<tr>
  <td class="title" title={item.title}>{item.title}</td>
  <td><span class="badge">{item.library}</span></td>
  <td>{item.quality ?? '—'}</td>
  <td class="actions">
    <button class="danger" onclick={() => onRemove(item.id)}>Remove</button>
  </td>
</tr>

<style>
  .title {
    max-width: 22rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    display: inline-block;
    padding: 0.1rem 0.45rem;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font-size: 0.72rem;
  }
  button {
    min-height: var(--cui-touch-min);
    padding: 0.25rem 0.55rem;
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    cursor: pointer;
  }
  button.danger {
    color: var(--cui-danger);
  }
</style>
