<script lang="ts">
  import { Button, Modal } from '@media-set/core-ui';
  import { libraryWrite } from '$lib/stores/library-write.svelte';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';

  /**
   * Props for DeleteDialog component.
   * @property open - Whether the dialog is visible
   * @property kind - Library kind: 'series' or 'movies'
   * @property id - Library ID
   * @property title - Display title
   * @property onClose - Callback when dialog closes
   */
  interface Props {
    open: boolean;
    kind: LibraryKindDto;
    id: number | bigint;
    title?: string;
    onClose: () => void;
  }

  let { open, kind, id, title = '', onClose }: Props = $props();

  let deleteFiles = $state(false);
  let addExclusion = $state(false);

  $effect(() => {
    if (open) {
      deleteFiles = false;
      addExclusion = false;
    }
  });

  async function handleDelete() {
    const result = await libraryWrite.deleteTitle(kind, id, deleteFiles, addExclusion);
    if (result) onClose();
  }
</script>

<Modal {open} {onClose} ariaLabel="Delete title" accent="var(--cui-danger)" maxWidth="440px">
  {#snippet header()}
    <span class="modal-icon material-icons danger">delete_forever</span>
    <h2 class="modal-title">Delete {kind === 'series' ? 'Series' : 'Movie'}?</h2>
    <button class="close-btn" aria-label="Close" onclick={onClose}>
      <span class="material-icons">close</span>
    </button>
  {/snippet}

  {#if title}
    <p class="title-display">{title}</p>
  {/if}

  <p class="muted-text">This will remove the title from your library.</p>

  <label class="check-row danger">
    <input type="checkbox" bind:checked={deleteFiles} />
    Also permanently delete files
  </label>

  {#if deleteFiles}
    <p class="warning" role="alert">Files will be permanently deleted. This cannot be undone.</p>
  {/if}

  <label class="check-row">
    <input type="checkbox" bind:checked={addExclusion} />
    Add to import list exclusion
  </label>

  <p class="hint">Prevents the title from being re-added automatically.</p>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" onclick={onClose} disabled={libraryWrite.busy}>Cancel</Button>
      <Button
        variant="danger"
        onclick={handleDelete}
        disabled={libraryWrite.busy}
        loading={libraryWrite.busy}
      >
        {deleteFiles ? 'Delete Files' : 'Remove from Library'}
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

  .title-display {
    font-size: 1rem;
    font-weight: 600;
    color: var(--cui-text-primary, #fff);
    margin: 0 0 0.75rem 0;
  }

  .check-row {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    color: var(--cui-text-secondary, #cbd5e1);
    margin: 0.75rem 0;
    cursor: pointer;
  }

  .check-row.danger {
    color: var(--cui-danger);
  }

  .muted-text {
    color: var(--cui-text-secondary, #94a3b8);
    font-size: 0.85rem;
    margin: 0;
  }

  .warning {
    color: var(--cui-danger);
    font-weight: 700;
    font-size: 0.8rem;
    margin: 0.5rem 0;
  }

  .hint {
    color: var(--cui-text-tertiary, #64748b);
    font-size: 0.75rem;
    margin: 0;
    font-style: italic;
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

  input[type='checkbox'] {
    width: 18px;
    height: 18px;
    cursor: pointer;
  }
</style>
