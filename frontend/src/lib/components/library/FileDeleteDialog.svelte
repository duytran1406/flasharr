<script lang="ts">
  import { Button, Modal } from '@media-set/core-ui';
  import { libraryWrite } from '$lib/stores/library-write.svelte';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';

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
  }

  let { open, kind, fileId, fileName = '', onClose }: Props = $props();

  async function handleDelete() {
    const result = await libraryWrite.deleteFile(kind, fileId);
    if (result) onClose();
  }
</script>

<Modal {open} {onClose} ariaLabel="Delete file" accent="var(--cui-danger)" maxWidth="420px">
  {#snippet header()}
    <span class="modal-icon material-icons danger">delete</span>
    <h2 class="modal-title">Delete File?</h2>
    <button class="close-btn" aria-label="Close" onclick={onClose}>
      <span class="material-icons">close</span>
    </button>
  {/snippet}

  {#if fileName}
    <div class="file-info">
      <span class="label">File</span>
      <p class="file-name">{fileName}</p>
    </div>
  {/if}

  <p class="warning" role="alert">This file will be permanently deleted. This cannot be undone.</p>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" onclick={onClose} disabled={libraryWrite.busy}>Cancel</Button>
      <Button
        variant="danger"
        onclick={handleDelete}
        disabled={libraryWrite.busy}
        loading={libraryWrite.busy}
      >
        Delete File
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .modal-title {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-primary, #fff);
  }

  .modal-icon {
    color: var(--cui-score-elite, var(--cui-primary));
    font-size: 1.3rem;
  }

  .modal-icon.danger {
    color: var(--cui-danger, var(--cui-danger));
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
  }

  .file-info {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    margin-bottom: 1rem;
  }

  .label {
    color: var(--cui-text-secondary, #94a3b8);
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
  }

  .file-name {
    font-family: var(--cui-font-mono, monospace);
    font-size: 0.85rem;
    color: var(--cui-text-primary, #fff);
    background: var(--cui-surface-elevated, var(--cui-glass-border));
    border: 1px solid var(--cui-border-subtle, var(--cui-glass-border));
    border-radius: 6px;
    padding: 0.6rem 0.75rem;
    margin: 0;
    word-break: break-all;
  }

  .warning {
    color: var(--cui-danger);
    font-weight: 700;
    font-size: 0.85rem;
    margin: 0;
  }

  .close-btn {
    background: none;
    border: 0;
    color: var(--cui-text-secondary, #94a3b8);
    cursor: pointer;
    padding: 0;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    border-radius: 8px;
  }

  .close-btn:hover {
    color: var(--cui-score-elite, var(--cui-primary));
  }
</style>
