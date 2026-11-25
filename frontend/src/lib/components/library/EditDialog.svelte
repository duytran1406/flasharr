<script lang="ts">
  import { Button, Modal } from '@media-set/core-ui';
  import { libraryWrite } from '$lib/stores/library-write.svelte';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import type { EditTitleRequest } from '$lib/api/generated/EditTitleRequest';

  /**
   * Props for EditDialog component.
   * @property open - Whether the dialog is visible
   * @property kind - Library kind: 'series' or 'movies'
   * @property id - Library ID
   * @property title - Display title
   * @property currentMonitored - Current monitored state
   * @property currentQualityProfileId - Current quality profile ID
   * @property currentRootFolderId - Current root folder ID
   * @property currentTags - Current tags
   * @property onClose - Callback when dialog closes
   */
  interface Props {
    open: boolean;
    kind: LibraryKindDto;
    id: number | bigint;
    title?: string;
    currentMonitored?: boolean;
    currentQualityProfileId?: number | bigint | null;
    currentRootFolderId?: number | bigint | null;
    currentTags?: string[];
    onClose: () => void;
  }

  let {
    open,
    kind,
    id,
    title = '',
    currentMonitored = true,
    currentQualityProfileId = null,
    currentRootFolderId = null,
    currentTags = [],
    onClose,
  }: Props = $props();

  let monitored = $state(true);
  let qualityProfileId = $state<bigint | null>(null);
  let rootFolderId = $state<bigint | null>(null);
  let tags = $state<string[]>([]);
  let tagInput = $state('');
  let moveFiles = $state(false);

  $effect(() => {
    if (open) {
      monitored = currentMonitored;
      qualityProfileId = currentQualityProfileId == null ? null : BigInt(currentQualityProfileId);
      rootFolderId = currentRootFolderId == null ? null : BigInt(currentRootFolderId);
      tags = [...currentTags];
      tagInput = '';
      moveFiles = false;
    }
  });

  function addTag() {
    const tag = tagInput.trim();
    if (tag && !tags.includes(tag)) {
      tags = [...tags, tag];
      tagInput = '';
    }
  }

  function removeTag(tag: string) {
    tags = tags.filter((t) => t !== tag);
  }

  async function handleSave() {
    const body: EditTitleRequest = {
      monitored,
      quality_profile_id: qualityProfileId,
      root_folder_id: rootFolderId,
      tags,
      move_files: moveFiles,
    };

    const result = await libraryWrite.editTitle(kind, id, body);
    if (result) onClose();
  }
</script>

<Modal {open} {onClose} ariaLabel="Edit title" maxWidth="480px">
  {#snippet header()}
    <span class="modal-icon material-icons">edit</span>
    <h2 class="modal-title">Edit {kind === 'series' ? 'Series' : 'Movie'}</h2>
    <button class="close-btn" aria-label="Close" onclick={onClose}>
      <span class="material-icons">close</span>
    </button>
  {/snippet}

  {#if title}
    <p class="title-display">{title}</p>
  {/if}

  <div class="form-grid">
    <label class="form-row">
      <span class="label">Monitored</span>
      <input type="checkbox" bind:checked={monitored} />
    </label>
  </div>

  <div class="tags-section">
    <span class="label">Tags</span>
    <div class="tag-input-row">
      <input
        bind:value={tagInput}
        onkeydown={(e) => e.key === 'Enter' && addTag()}
        placeholder="Add tag..."
      />
      <Button variant="ghost" onclick={addTag} disabled={!tagInput.trim()}>Add</Button>
    </div>
    {#if tags.length > 0}
      <div class="tag-list">
        {#each tags as tag (tag)}
          <span class="tag">
            {tag}
            <button onclick={() => removeTag(tag)} aria-label="Remove {tag}">
              <span class="material-icons">close</span>
            </button>
          </span>
        {/each}
      </div>
    {/if}
  </div>

  <label class="form-row move-files">
    <span class="label">Move files to new folder</span>
    <input type="checkbox" bind:checked={moveFiles} />
  </label>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" onclick={onClose} disabled={libraryWrite.busy}>Cancel</Button>
      <Button
        variant="primary"
        onclick={handleSave}
        disabled={libraryWrite.busy}
        loading={libraryWrite.busy}
      >
        Save Changes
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

  .title-display {
    font-size: 1rem;
    font-weight: 600;
    color: var(--cui-text-primary, #fff);
    margin: 0 0 1rem 0;
  }

  .form-grid {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    margin-bottom: 1rem;
  }

  .form-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .move-files {
    margin-top: 1rem;
    padding-top: 1rem;
    border-top: 1px solid var(--cui-border-subtle, var(--cui-glass-border));
  }

  .label {
    color: var(--cui-text-secondary, #94a3b8);
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 600;
  }

  input[type='checkbox'] {
    width: 18px;
    height: 18px;
    cursor: pointer;
  }

  .tags-section {
    margin-bottom: 1rem;
  }

  .tag-input-row {
    display: flex;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .tag-input-row input {
    flex: 1;
    background: rgba(0, 0, 0, 0.3);
    border: 1px solid var(--cui-border-subtle, var(--cui-glass-border));
    border-radius: 8px;
    color: var(--cui-text-primary, #fff);
    padding: 0.5rem 0.75rem;
    font-size: 0.85rem;
  }

  .tag-list {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin-top: 0.75rem;
  }

  .tag {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    background: var(--cui-surface-elevated, var(--cui-glass-border));
    border: 1px solid var(--cui-border-subtle, var(--cui-glass-border));
    border-radius: 6px;
    padding: 0.25rem 0.5rem;
    font-size: 0.75rem;
    color: var(--cui-text-secondary, #94a3b8);
  }

  .tag button {
    background: none;
    border: 0;
    color: var(--cui-text-tertiary, #64748b);
    cursor: pointer;
    padding: 0;
    line-height: 1;
    display: inline-flex;
    align-items: center;
  }

  .tag button:hover {
    color: var(--cui-danger, var(--cui-danger));
  }

  .tag .material-icons {
    font-size: 14px;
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
