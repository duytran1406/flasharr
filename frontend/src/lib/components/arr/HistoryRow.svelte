<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
  import type { HistoryItemDto } from '$lib/api/generated/HistoryItemDto';

  interface Props {
    item: HistoryItemDto;
    onMarkFailed: (id: number) => void;
  }

  let { item, onMarkFailed }: Props = $props();
  const isMovie = $derived(item.library.trim().toLowerCase() === 'radarr');
</script>

<tr class:failed={item.failed}>
  <td class="title" title={item.title}>{item.title}</td>
  <td>
    <Badge variant={isMovie ? 'success' : 'primary'} size="xs">{item.library}</Badge>
  </td>
  <td>
    <Badge variant={item.failed ? 'danger' : 'default'} size="xs">{item.event_type}</Badge>
  </td>
  <td>
    {#if item.quality}
      <Badge variant="quality" size="xs">{item.quality}</Badge>
    {:else}
      <span class="mono-muted">-</span>
    {/if}
  </td>
  <td class="source-cell">
    {#if item.downloaded}
      <span class="mono-source" title={item.downloaded}>{item.downloaded}</span>
    {:else}
      <span class="mono-muted">-</span>
    {/if}
  </td>
  <td class="actions">
    {#if item.failed}
      <Badge variant="danger" size="xs">Failed</Badge>
    {:else}
      <Button variant="ghost" size="sm" icon="report_problem" onclick={() => onMarkFailed(item.id)}>
        Mark Failed
      </Button>
    {/if}
  </td>
</tr>

<style>
  tr.failed {
    background: color-mix(in srgb, var(--cui-danger) 6%, transparent);
  }
  .title {
    max-width: 22rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    font-weight: 500;
  }
  .source-cell {
    max-width: 18rem;
  }
  .mono-source {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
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
