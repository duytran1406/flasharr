<script lang="ts">
  import { Trash2, X } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';

  interface Props {
    open: boolean;
    /** e.g. "S01E02 · Pilot" or the movie title */
    label: string;
    path?: string | null;
    busy?: boolean;
    monitored?: boolean;
    onCancel: () => void;
    onConfirm: () => void;
  }

  let {
    open,
    label,
    path = null,
    busy = false,
    monitored = true,
    onCancel,
    onConfirm,
  }: Props = $props();
</script>

<Modal
  {open}
  onClose={onCancel}
  maxWidth="500px"
  accent="var(--cui-danger)"
  ariaLabel={`Delete file for ${label}`}
>
  {#snippet header()}
    <div class="dialog-head">
      <Trash2 size={20} aria-hidden="true" />
      <h2 class="dialog-title">Delete File from Disk</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" disabled={busy} onclick={onCancel}>
      <X size={20} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="dialog-body">
    <p class="lead">
      Permanently deletes the video file for <strong>{label}</strong>. This cannot be undone.
    </p>
    {#if path}
      <code class="path" title={path}>{path}</code>
    {/if}
    <p class="note">
      {monitored
        ? 'This title is monitored. Flasharr may replace this file if Auto-Grab is enabled in settings.'
        : 'This title is unmonitored. You can search manually for a replacement.'}
    </p>
  </div>

  {#snippet footer()}
    <div class="dialog-actions">
      <Button variant="ghost" size="sm" disabled={busy} onclick={onCancel}>Keep File</Button>
      <Button variant="danger" size="sm" loading={busy} disabled={busy} onclick={onConfirm}
        ><Trash2 size={16} aria-hidden="true" /> Delete File</Button
      >
    </div>
  {/snippet}
</Modal>

<style>
  .dialog-head {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
  }
  .dialog-head :global(svg) {
    color: var(--cui-danger);
    font-size: 1.25rem;
    flex-shrink: 0;
  }
  .dialog-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .dialog-body {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .lead,
  .note {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }
  .note {
    font-size: var(--cui-text-xs);
  }
  .lead strong {
    color: var(--cui-text-primary);
  }
  .path {
    display: block;
    padding: 0.5rem 0.7rem;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }
  .dialog-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 0.6rem;
    width: 100%;
  }
</style>
