<script lang="ts">
  import { Button, Modal } from '@media-set/core-ui';

  interface Props {
    open: boolean;
    /** e.g. "S01E02 · Pilot" or the movie title */
    label: string;
    path?: string | null;
    busy?: boolean;
    autoGrabOn?: boolean;
    onCancel: () => void;
    onConfirm: () => void;
  }

  let {
    open,
    label,
    path = null,
    busy = false,
    autoGrabOn = true,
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
      <span class="material-icons" aria-hidden="true">delete_forever</span>
      <h2 class="dialog-title">Delete File from Disk</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" disabled={busy} onclick={onCancel}>
      <span class="material-icons" aria-hidden="true">close</span>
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
      {autoGrabOn
        ? 'Auto-Grab is on, so Flasharr will search for a replacement copy.'
        : 'Auto-Grab is paused, so no replacement will download until you search for one.'}
    </p>
  </div>

  {#snippet footer()}
    <div class="dialog-actions">
      <Button variant="ghost" size="sm" disabled={busy} onclick={onCancel}>Keep File</Button>
      <Button
        variant="danger"
        size="sm"
        icon="delete_forever"
        loading={busy}
        disabled={busy}
        onclick={onConfirm}>Delete File</Button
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
  .dialog-head .material-icons {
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
    font-size: 0.72rem;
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
