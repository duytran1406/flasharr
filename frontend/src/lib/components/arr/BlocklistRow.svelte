<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
  import type { BlocklistItemDto } from '$lib/api/generated/BlocklistItemDto';

  interface Props {
    item: BlocklistItemDto;
    onRemove: (id: number) => void;
  }

  let { item, onRemove }: Props = $props();
  const isMovie = $derived(item.library.trim().toLowerCase() === 'radarr');
</script>

<tr>
  <td class="title" title={item.title}>{item.title}</td>
  <td>
    <Badge variant={isMovie ? 'success' : 'primary'} size="xs">{item.library}</Badge>
  </td>
  <td>
    {#if item.quality}
      <Badge variant="warning" size="xs">{item.quality}</Badge>
    {:else}
      <span class="mono-muted">-</span>
    {/if}
  </td>
  <td class="actions">
    <Button
      variant="danger"
      size="sm"
      icon="remove_circle_outline"
      onclick={() => onRemove(item.id)}
    >
      Remove
    </Button>
  </td>
</tr>

<style>
  .title {
    max-width: 22rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    font-weight: 500;
  }
  .mono-muted {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .actions {
    text-align: right;
    white-space: nowrap;
  }
</style>
