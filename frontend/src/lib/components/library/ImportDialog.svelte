<script lang="ts">
  import { Button, Modal } from '@media-set/core-ui';
  import { libraryWrite } from '$lib/stores/library-write.svelte';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import type { ManualImportRequest } from '$lib/api/generated/ManualImportRequest';

  /**
   * Props for ImportDialog component.
   * @property open - Whether the dialog is visible
   * @property kind - Library kind: 'series' or 'movies'
   * @property onClose - Callback when dialog closes
   */
  interface Props {
    open: boolean;
    kind: LibraryKindDto;
    onClose: () => void;
  }

  let { open, kind, onClose }: Props = $props();

  let folder = $state('');
  let files = $state<string[]>([]);
  let fileInput = $state('');
  let upgrade = $state(false);

  $effect(() => {
    if (open) {
      folder = '';
      files = [];
      fileInput = '';
      upgrade = false;
    }
  });

  function addFile() {
    const path = fileInput.trim();
    if (path && !files.includes(path)) {
      files = [...files, path];
      fileInput = '';
    }
  }

  function removeFile(path: string) {
    files = files.filter((f) => f !== path);
  }

  const canImport = $derived(files.length > 0);

  async function handleImport() {
    if (!canImport) return;

    const body: ManualImportRequest = {
      folder: folder.trim() || null,
      files,
      upgrade,
    };

    const result = await libraryWrite.manualImport(kind, body);
    if (result) onClose();
  }
</script>

<Modal {open} {onClose} ariaLabel="Manual import" maxWidth="520px">
  {#snippet header()}
    <span class="modal-icon material-icons">file_upload</span>
    <h2 class="modal-title">Manual Import</h2>
    <button class="close-btn" aria-label="Close" onclick={onClose}>
      <span class="material-icons">close</span>
    </button>
  {/snippet}

  <div class="form-section">
    <span class="label">Folder (optional)</span>
    <input bind:value={folder} placeholder="/path/to/media/folder" />
    <p class="hint">Leave empty to use the default import folder.</p>
  </div>

  <div class="form-section">
    <span class="label">Files</span>
    <div class="file-input-row">
      <input
        bind:value={fileInput}
        onkeydown={(e) => e.key === 'Enter' && addFile()}
        placeholder="/path/to/file.mkv"
      />
      <Button variant="ghost" onclick={addFile} disabled={!fileInput.trim()}>Add</Button>
    </div>
    {#if files.length > 0}
      <div class="file-list">
        {#each files as path (path)}
          <div class="file-row">
            <span class="file-path">{path}</span>
            <button onclick={() => removeFile(path)} aria-label="Remove {path}">
              <span class="material-icons">close</span>
            </button>
          </div>
        {/each}
      </div>
    {:else}
      <p class="empty-message">No files added yet.</p>
    {/if}
  </div>

  <label class="form-row">
    <span class="label">Upgrade existing files</span>
    <input type="checkbox" bind:checked={upgrade} />
  </label>

  <p class="hint">Replace lower-quality files with better versions.</p>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" onclick={onClose} disabled={libraryWrite.busy}>Cancel</Button>
      <Button
        variant="primary"
        onclick={handleImport}
        disabled={libraryWrite.busy || !canImport}
        loading={libraryWrite.busy}
      >
        Import {files.length} File{files.length === 1 ? '' : 's'}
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

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
  }

  .form-section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin-bottom: 1.25rem;
  }

  .form-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 1rem;
  }

  .label {
    color: var(--cui-text-secondary, #94a3b8);
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
  }

  input:not([type]) {
    background: rgba(0, 0, 0, 0.3);
    border: 1px solid var(--cui-border-subtle, var(--cui-glass-border));
    border-radius: 8px;
    color: var(--cui-text-primary, #fff);
    padding: 0.55rem 0.75rem;
    font-size: 0.85rem;
    width: 100%;
  }

  input[type='checkbox'] {
    width: 18px;
    height: 18px;
    cursor: pointer;
  }

  .file-input-row {
    display: flex;
    gap: 0.5rem;
  }

  .file-input-row input {
    flex: 1;
  }

  .file-list {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    margin-top: 0.75rem;
    max-height: 240px;
    overflow-y: auto;
  }

  .file-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--cui-surface-elevated, var(--cui-glass-border));
    border: 1px solid var(--cui-border-subtle, var(--cui-glass-border));
    border-radius: 6px;
    padding: 0.5rem 0.75rem;
  }

  .file-path {
    font-family: var(--cui-font-mono, monospace);
    font-size: 0.75rem;
    color: var(--cui-text-secondary, #94a3b8);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
    margin-right: 0.5rem;
  }

  .file-row button {
    background: none;
    border: 0;
    color: var(--cui-text-tertiary, #64748b);
    cursor: pointer;
    padding: 0;
    line-height: 1;
    display: inline-flex;
    align-items: center;
  }

  .file-row button:hover {
    color: var(--cui-danger, var(--cui-danger));
  }

  .file-row .material-icons {
    font-size: 16px;
  }

  .empty-message {
    color: var(--cui-text-tertiary, #64748b);
    font-size: 0.8rem;
    margin: 0.75rem 0;
    text-align: center;
    font-style: italic;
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
</style>
