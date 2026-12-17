<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
  import type { ScheduledTaskDto } from '$lib/api/generated/ScheduledTaskDto';

  interface Props {
    item: ScheduledTaskDto;
    onRun: (name: string) => void;
  }

  let { item, onRun }: Props = $props();

  function fmt(ms: number | null): string {
    if (ms === null || !Number.isFinite(ms)) return '-';
    return new Date(ms).toLocaleString([], {
      year: 'numeric',
      month: 'short',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
      hour12: false,
    });
  }
</script>

<tr>
  <td class="name">{item.name}</td>
  <td>
    {#if item.interval}
      <Badge variant="default" size="xs">{item.interval}</Badge>
    {:else}
      <span class="mono-cell">-</span>
    {/if}
  </td>
  <td class="mono-cell">{fmt(item.last_execution)}</td>
  <td class="mono-cell">{fmt(item.next_execution)}</td>
  <td class="actions">
    <Button variant="primary" size="sm" icon="play_arrow" onclick={() => onRun(item.name)}>
      Run Now
    </Button>
  </td>
</tr>

<style>
  .name {
    font-family: var(--cui-font-heading);
    color: var(--cui-text-primary);
    font-weight: 600;
  }
  .mono-cell {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
  .actions {
    text-align: right;
    white-space: nowrap;
  }
</style>
