<script lang="ts">
  import type { QueueItemDto } from '$lib/api/generated/QueueItemDto';

  interface Props {
    item: QueueItemDto;
    onRemove: (id: number) => void;
    onGrab: (id: number) => void;
  }

  let { item, onRemove, onGrab }: Props = $props();

  const etaText = $derived(item.eta < 0 ? '—' : `${Math.round(item.eta)}s`);
</script>

<tr>
  <td class="title" title={item.title}>{item.title}</td>
  <td><span class="badge">{item.library}</span></td>
  <td>{item.status}</td>
  <td>
    <div class="progress" role="progressbar" aria-valuenow={Math.round(item.progress)} aria-valuemin="0" aria-valuemax="100">
      <span style={`width:${Math.max(0, Math.min(100, item.progress))}%`}></span>
    </div>
    <span class="pct">{Math.round(item.progress)}%</span>
  </td>
  <td>{etaText}</td>
  <td class="actions">
    <button onclick={() => onGrab(item.id)} title="Grab">Grab</button>
    <button class="danger" onclick={() => onRemove(item.id)} title="Remove">Remove</button>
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
  .progress {
    display: inline-block;
    width: 5rem;
    height: 0.45rem;
    vertical-align: middle;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-border);
    overflow: hidden;
  }
  .progress span {
    display: block;
    height: 100%;
    background: var(--cui-accent, var(--cui-primary));
  }
  .pct {
    margin-left: 0.4rem;
    color: var(--cui-text-secondary);
    font-size: 0.8rem;
  }
  .actions {
    display: flex;
    gap: 0.35rem;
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
