<script lang="ts">
  import { Badge } from '@media-set/core-ui';
  import type { WantedItemDto } from '$lib/api/generated/WantedItemDto';

  interface Props {
    item: WantedItemDto;
  }

  let { item }: Props = $props();
  const isMovie = $derived(item.library.trim().toLowerCase() === 'radarr');
</script>

<tr>
  <td class="title" title={item.title}>{item.title}</td>
  <td class="mono-cell">{item.year ?? '-'}</td>
  <td>
    <Badge variant={isMovie ? 'success' : 'primary'} size="xs">{item.library}</Badge>
  </td>
  <td>
    <Badge variant={item.monitored ? 'success' : 'grey'} size="xs">
      {item.monitored ? 'Monitored' : 'Unmonitored'}
    </Badge>
  </td>
  <td>
    <Badge variant={item.has_file ? 'warning' : 'primary'} size="xs">
      {item.has_file ? 'Cutoff Unmet' : 'Missing'}
    </Badge>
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
  .mono-cell {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
</style>
