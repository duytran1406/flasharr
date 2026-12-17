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
    <div class="header-lead">
      <span class="modal-icon material-icons" aria-hidden="true">file_upload</span>
      <h2 class="modal-title">Manual Import</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  <div class="form-section">
    <span class="label">Folder (optional)</span>
    <input
      class="path-input"
      bind:value={folder}
      placeholder="/path/to/media/folder"
      aria-label="Import folder path"
    />
    <p class="hint">Leave empty to use the default import folder.</p>
  </div>

  <div class="form-section">
    <span class="label">Files</span>
    <div class="file-input-row">
      <input
        class="path-input"
        bind:value={fileInput}
        onkeydown={(e) => e.key === 'Enter' && addFile()}
        placeholder="/path/to/file.mkv"
        aria-label="File path to import"
      />
      <Button variant="ghost" size="sm" onclick={addFile} disabled={!fileInput.trim()}>Add</Button>
    </div>
    {#if files.length > 0}
      <div class="file-list">
        {#each files as path (path)}
          <div class="file-row">
            <span class="file-path" title={path}>{path}</span>
            <button type="button" onclick={() => removeFile(path)} aria-label="Remove {path}">
              <span class="material-icons" aria-hidden="true">close</span>
            </button>
          </div>
        {/each}
      </div>
    {:else}
      <p class="empty-message">No files queued for import yet.</p>
    {/if}
  </div>

  <label class="form-row">
    <span class="label">Upgrade existing files</span>
    <input type="checkbox" bind:checked={upgrade} />
  </label>

  <p class="hint">Replace lower-quality files with better versions.</p>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="sm" onclick={onClose} disabled={libraryWrite.busy}>
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="file_upload"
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

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.3rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .form-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    margin-bottom: var(--cui-space-md);
  }

  .form-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    margin-bottom: var(--cui-space-xs);
    cursor: pointer;
  }

  .label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }

  .path-input {
    min-height: var(--cui-touch-min);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    width: 100%;
    min-width: 0;
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .path-input:focus {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    outline: none;
  }

  input[type='checkbox'] {
    width: 18px;
    height: 18px;
    accent-color: var(--cui-primary);
    cursor: pointer;
  }

  .file-input-row {
    display: flex;
    gap: var(--cui-space-xs);
  }

  .file-input-row .path-input {
    flex: 1;
  }

  .file-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    margin-top: var(--cui-space-xs);
    max-height: 240px;
    overflow-y: auto;
  }

  .file-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    padding: 0.5rem 0.75rem;
  }

  .file-path {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
    min-width: 0;
    margin-right: var(--cui-space-xs);
  }

  .file-row button {
    background: none;
    border: 0;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 2px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .file-row button:hover {
    color: var(--cui-danger);
  }

  .file-row .material-icons {
    font-size: 16px;
  }

  .empty-message {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    margin: var(--cui-space-xs) 0 0;
    padding: var(--cui-space-sm);
    border: 1px dashed var(--cui-glass-border);
    text-align: center;
  }

  .hint {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    margin: 0;
  }
</style>
