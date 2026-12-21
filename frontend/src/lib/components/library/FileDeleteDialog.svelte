<script lang="ts">
  import { Trash2, TriangleAlert, X } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import { libraryActions } from './libraryCrud';

  /**
   * Props for FileDeleteDialog component.
   * @property open - Whether the dialog is visible
   * @property kind - Library kind: 'series' or 'movies'
   * @property fileId - File ID to delete
   * @property fileName - Display file name
   * @property onClose - Callback when dialog closes
   */
  interface Props {
    open: boolean;
    kind: LibraryKindDto;
    fileId: number | bigint;
    fileName?: string;
    onClose: () => void;
    /** Called after the file was deleted. */
    onDeleted?: () => void;
  }

  let { open, kind, fileId, fileName = '', onClose, onDeleted }: Props = $props();
  let busy = $state(false);

  const displayName = $derived(fileName.split(/[/\\]/).pop() || fileName);

  async function handleDelete() {
    if (busy) return;
    busy = true;
    const ok = await libraryActions.deleteFile(kind, Number(fileId), displayName);
    busy = false;
    if (!ok) return;
    onDeleted?.();
    onClose();
  }
</script>

<Modal {open} {onClose} ariaLabel="Delete file" accent="var(--cui-danger)" maxWidth="420px">
  {#snippet header()}
    <div class="header-lead">
      <Trash2 size={20} color="var(--cui-danger)" aria-hidden="true" />
      <h2 class="modal-title">Delete File from Disk?</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  {#if fileName}
    <div class="file-info">
      <span class="label">File</span>
      <p class="file-name">{fileName}</p>
    </div>
  {/if}

  <div class="danger-callout" role="alert">
    <TriangleAlert size={16} aria-hidden="true" />
    <span>
      The file is deleted from disk and cannot be restored. The title stays in your library, so
      Auto-Grab can download a replacement.
    </span>
  </div>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="sm" onclick={onClose} disabled={busy}>Cancel</Button>
      <Button variant="danger" size="sm" onclick={handleDelete} disabled={busy} loading={busy}>
        <Trash2 size={16} aria-hidden="true" /> Delete File
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--cui-text-primary);
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .file-info {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    margin-bottom: var(--cui-space-md);
  }

  .label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }

  .file-name {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    padding: 0.6rem 0.75rem;
    margin: 0;
    word-break: break-all;
  }

  .danger-callout {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
    font-weight: 700;
  }

  .danger-callout :global(svg) {
    flex: none;
  }
</style>
