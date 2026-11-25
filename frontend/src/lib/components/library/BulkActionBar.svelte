<script lang="ts">
  import { Button, Modal } from '@media-set/core-ui';
  import { libraryWrite } from '$lib/stores/library-write.svelte';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import type { BulkEditRequest } from '$lib/api/generated/BulkEditRequest';
  import type { BulkDeleteRequest } from '$lib/api/generated/BulkDeleteRequest';

  /**
   * BulkActionBar — appears when several library items are selected.
   * @property kind - Library kind: 'series' or 'movies'
   * @property selectedIds - Array of selected library IDs
   * @property onClear - Callback to clear selection
   * @property onRefresh - Callback to refresh data after changes
   */
  interface Props {
    kind: LibraryKindDto;
    selectedIds: Array<number | bigint>;
    onClear: () => void;
    onRefresh?: () => void;
  }

  let { kind, selectedIds, onClear, onRefresh }: Props = $props();

  let showEditDialog = $state(false);
  let showDeleteDialog = $state(false);

  const count = $derived(selectedIds.length);
  const isVisible = $derived(count > 0);

  let editMonitored = $state<boolean | null>(null);
  let deleteFiles = $state(false);
  let addExclusion = $state(false);

  function openEdit() {
    editMonitored = null;
    showEditDialog = true;
  }

  function openDelete() {
    deleteFiles = false;
    addExclusion = false;
    showDeleteDialog = true;
  }

  async function handleBulkEdit() {
    const body: BulkEditRequest = {
      ids: selectedIds.map((id) => BigInt(id)),
      monitored: editMonitored,
      quality_profile_id: null,
      root_folder_id: null,
      tags: null,
      move_files: null,
    };

    const result = await libraryWrite.bulkEdit(kind, body);
    if (result) {
      showEditDialog = false;
      onClear();
      onRefresh?.();
    }
  }

  async function handleBulkDelete() {
    const body: BulkDeleteRequest = {
      ids: selectedIds.map((id) => BigInt(id)),
      delete_files: deleteFiles,
      add_import_list_exclusion: addExclusion,
    };

    const result = await libraryWrite.bulkDelete(kind, body);
    if (result) {
      showDeleteDialog = false;
      onClear();
      onRefresh?.();
    }
  }
</script>

{#if isVisible}
  <div class="bulk-action-bar">
    <div class="selection-info">
      <span class="material-icons">check_circle</span>
      <span class="count">{count} selected</span>
    </div>

    <div class="actions">
      <Button variant="ghost" onclick={openEdit} disabled={libraryWrite.busy}>
        <span class="material-icons">edit</span>
        Edit
      </Button>
      <Button variant="danger" onclick={openDelete} disabled={libraryWrite.busy}>
        <span class="material-icons">delete</span>
        Delete
      </Button>
      <Button variant="ghost" onclick={onClear}>Clear</Button>
    </div>
  </div>
{/if}

<Modal
  open={showEditDialog}
  onClose={() => (showEditDialog = false)}
  ariaLabel="Bulk edit"
  maxWidth="440px"
>
  {#snippet header()}
    <span class="modal-icon material-icons">edit</span>
    <h2 class="modal-title">Bulk Edit {count} Title{count === 1 ? '' : 's'}</h2>
    <button class="close-btn" aria-label="Close" onclick={() => (showEditDialog = false)}>
      <span class="material-icons">close</span>
    </button>
  {/snippet}

  <div class="form-section">
    <span class="label">Monitoring</span>
    <div class="radio-group">
      <label>
        <input type="radio" bind:group={editMonitored} value={true} />
        Monitored
      </label>
      <label>
        <input type="radio" bind:group={editMonitored} value={false} />
        Unmonitored
      </label>
      <label>
        <input type="radio" bind:group={editMonitored} value={null} />
        No change
      </label>
    </div>
  </div>

  {#snippet footer()}
    <div class="dialog-actions">
      <Button variant="ghost" onclick={() => (showEditDialog = false)} disabled={libraryWrite.busy}>
        Cancel
      </Button>
      <Button
        variant="primary"
        onclick={handleBulkEdit}
        disabled={libraryWrite.busy}
        loading={libraryWrite.busy}
      >
        Apply Changes
      </Button>
    </div>
  {/snippet}
</Modal>

<Modal
  open={showDeleteDialog}
  onClose={() => (showDeleteDialog = false)}
  ariaLabel="Bulk delete"
  accent="var(--cui-danger)"
  maxWidth="440px"
>
  {#snippet header()}
    <span class="modal-icon material-icons danger">delete</span>
    <h2 class="modal-title">Delete {count} Title{count === 1 ? '' : 's'}?</h2>
    <button class="close-btn" aria-label="Close" onclick={() => (showDeleteDialog = false)}>
      <span class="material-icons">close</span>
    </button>
  {/snippet}

  <p class="warning">This will remove the titles from your library.</p>

  <label class="check-row danger">
    <input type="checkbox" bind:checked={deleteFiles} />
    Also permanently delete files
  </label>

  {#if deleteFiles}
    <p class="danger-text" role="alert">Files will be permanently deleted.</p>
  {/if}

  <label class="check-row">
    <input type="checkbox" bind:checked={addExclusion} />
    Add to import list exclusion
  </label>

  {#snippet footer()}
    <div class="dialog-actions">
      <Button
        variant="ghost"
        onclick={() => (showDeleteDialog = false)}
        disabled={libraryWrite.busy}
      >
        Cancel
      </Button>
      <Button
        variant="danger"
        onclick={handleBulkDelete}
        disabled={libraryWrite.busy}
        loading={libraryWrite.busy}
      >
        {deleteFiles ? 'Delete Files' : 'Remove from Library'}
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .bulk-action-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--cui-surface-elevated, var(--cui-glass-border));
    border: 1px solid var(--cui-border-subtle, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    padding: 0.75rem 1rem;
    margin-bottom: 1rem;
  }

  .selection-info {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--cui-score-elite, var(--cui-primary));
  }

  .selection-info .material-icons {
    font-size: 1.2rem;
  }

  .count {
    font-size: 0.85rem;
    font-weight: 600;
  }

  .actions {
    display: flex;
    gap: 0.5rem;
  }

  .actions .material-icons {
    font-size: 1rem;
  }

  .modal-title {
    margin: 0;
    font-size: 1rem;
    font-weight: 800;
    color: var(--cui-text-primary, #fff);
  }

  .form-section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin-bottom: 1rem;
  }

  .label {
    color: var(--cui-text-secondary, #94a3b8);
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
  }

  .radio-group {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .radio-group label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--cui-text-primary, #fff);
    cursor: pointer;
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

  .warning {
    color: var(--cui-text-secondary, #94a3b8);
    font-size: 0.85rem;
    margin: 0 0 0.75rem 0;
  }

  .danger-text {
    color: var(--cui-danger);
    font-weight: 700;
    font-size: 0.8rem;
    margin: 0.5rem 0;
  }

  .dialog-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
  }

  input[type='checkbox'],
  input[type='radio'] {
    width: 18px;
    height: 18px;
    cursor: pointer;
  }
</style>
