<script lang="ts">
  import type { WantedItemDto } from '$lib/api/generated/WantedItemDto';

  interface Props {
    item: WantedItemDto;
  }

  let { item }: Props = $props();
</script>

<tr>
  <td class="title" title={item.title}>{item.title}</td>
  <td>{item.year ?? '—'}</td>
  <td><span class="badge">{item.library}</span></td>
  <td>
    {#if item.monitored}<span class="tag-on">Monitored</span>{:else}<span class="tag-off">Unmonitored</span>{/if}
  </td>
  <td>{item.has_file ? 'Yes' : 'No'}</td>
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
  .tag-on {
    color: var(--cui-success);
    font-size: 0.8rem;
  }
  .tag-off {
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
  }
</style>
