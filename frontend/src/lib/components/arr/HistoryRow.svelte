<script lang="ts">
  import type { HistoryItemDto } from '$lib/api/generated/HistoryItemDto';

  interface Props {
    item: HistoryItemDto;
    onMarkFailed: (id: number) => void;
  }

  let { item, onMarkFailed }: Props = $props();
</script>

<tr class:failed={item.failed}>
  <td class="title" title={item.title}>{item.title}</td>
  <td><span class="badge">{item.library}</span></td>
  <td>{item.event_type}</td>
  <td>{item.quality ?? '—'}</td>
  <td>{item.downloaded ?? '—'}</td>
  <td>
    {#if item.failed}
      <span class="tag-fail">Failed</span>
    {:else}
      <button onclick={() => onMarkFailed(item.id)}>Mark failed</button>
    {/if}
  </td>
</tr>

<style>
  tr.failed {
    opacity: 0.75;
  }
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
  .tag-fail {
    color: var(--cui-danger);
    font-size: 0.8rem;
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
</style>
