<script lang="ts">
  import type { ScheduledTaskDto } from '$lib/api/generated/ScheduledTaskDto';

  interface Props {
    item: ScheduledTaskDto;
    onRun: (name: string) => void;
  }

  let { item, onRun }: Props = $props();

  function fmt(ms: number | null): string {
    if (ms === null) return '—';
    return new Date(ms).toLocaleString();
  }
</script>

<tr>
  <td class="name">{item.name}</td>
  <td>{item.interval ?? '—'}</td>
  <td>{fmt(item.last_execution)}</td>
  <td>{fmt(item.next_execution)}</td>
  <td class="actions">
    <button onclick={() => onRun(item.name)}>Run now</button>
  </td>
</tr>

<style>
  .name {
    color: var(--cui-text-primary);
    font-weight: 500;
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
