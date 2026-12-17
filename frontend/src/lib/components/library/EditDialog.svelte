<script lang="ts">
  import { Badge, Button, Modal } from '@media-set/core-ui';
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
    <div class="header-lead">
      <span class="modal-icon material-icons" aria-hidden="true">edit</span>
      <h2 class="modal-title">Edit {kind === 'series' ? 'Series' : 'Movie'}</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <span class="material-icons" aria-hidden="true">close</span>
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
        aria-label="New tag"
      />
      <Button variant="ghost" size="sm" onclick={addTag} disabled={!tagInput.trim()}>Add</Button>
    </div>
    {#if tags.length > 0}
      <div class="tag-list">
        {#each tags as tag (tag)}
          <span class="tag-wrap">
            <Badge variant="primary" size="xs">{tag}</Badge>
            <button
              type="button"
              class="tag-remove"
              onclick={() => removeTag(tag)}
              aria-label="Remove {tag}"
            >
              <span class="material-icons" aria-hidden="true">close</span>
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
      <Button variant="ghost" size="sm" onclick={onClose} disabled={libraryWrite.busy}>
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="check"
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

  .title-display {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
    margin: 0 0 var(--cui-space-md) 0;
  }

  .form-grid {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    margin-bottom: var(--cui-space-md);
  }

  .form-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    cursor: pointer;
  }

  .move-files {
    margin-top: var(--cui-space-md);
  }

  .label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }

  input[type='checkbox'] {
    width: 18px;
    height: 18px;
    accent-color: var(--cui-primary);
    cursor: pointer;
  }

  .tags-section {
    margin-bottom: var(--cui-space-md);
  }

  .tag-input-row {
    display: flex;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
  }

  .tag-input-row input {
    flex: 1;
    min-width: 0;
    min-height: var(--cui-touch-min);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-primary);
    padding: 0.5rem 0.75rem;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .tag-input-row input:focus {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    outline: none;
  }

  .tag-list {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-sm);
  }

  .tag-wrap {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .tag-remove {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 3px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .tag-remove:hover {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
  }

  .tag-remove .material-icons {
    font-size: 13px;
  }
</style>
