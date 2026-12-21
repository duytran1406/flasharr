<script lang="ts">
  import { Check, CircleAlert, FolderOpen, SlidersHorizontal, X } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import type { TagDto } from '$lib/api/generated/TagDto';
  import LibrarySettingsFields from './LibrarySettingsFields.svelte';
  import TagPicker from './TagPicker.svelte';
  import ToggleRow from './ToggleRow.svelte';
  import {
    buildEditRequest,
    libraryActions,
    loadLibraryOptions,
    matchProfileId,
    matchRootFolderId,
    type EditDraft,
    type LibraryRow,
  } from './libraryCrud';

  /**
   * Edit one library title: Auto-Grab, quality profile, library folder
   * (optionally moving files) and tags. Sends only what changed.
   */
  interface Props {
    open: boolean;
    /** The title being edited; the dialog renders nothing useful without it. */
    row: Pick<
      LibraryRow,
      'id' | 'kind' | 'title' | 'monitored' | 'qualityProfile' | 'rootFolderPath' | 'path' | 'tags'
    > | null;
    onClose: () => void;
    onSaved?: () => void;
  }

  let { open, row, onClose, onSaved }: Props = $props();

  let monitored = $state(true);
  let qualityProfileId = $state<number | null>(null);
  let rootFolderId = $state<number | null>(null);
  let tags = $state<string[]>([]);
  let moveFiles = $state(true);
  let initial = $state<EditDraft | null>(null);

  let rootFolders = $state<RootFolderDto[]>([]);
  let profiles = $state<QualityProfileDto[]>([]);
  let knownTags = $state<TagDto[]>([]);
  let loading = $state(false);
  let loadError = $state<string | null>(null);
  let busy = $state(false);

  const noun = $derived(row?.kind === 'movies' ? 'Movie' : 'Series');
  const draft = $derived<EditDraft>({ monitored, qualityProfileId, rootFolderId, tags, moveFiles });
  const patch = $derived(initial ? buildEditRequest(initial, draft) : null);
  const folderChanged = $derived(
    initial !== null && rootFolderId !== null && rootFolderId !== initial.rootFolderId,
  );

  $effect(() => {
    if (!open || !row) return;
    const target = row;
    monitored = target.monitored;
    tags = [...target.tags];
    moveFiles = true;
    qualityProfileId = null;
    rootFolderId = null;
    initial = null;
    loading = true;
    loadError = null;

    let cancelled = false;
    void loadLibraryOptions(target.kind).then((opts) => {
      if (cancelled) return;
      rootFolders = opts.rootFolders;
      profiles = opts.profiles;
      knownTags = opts.tags;
      loadError = opts.error;
      qualityProfileId = matchProfileId(opts.profiles, target.qualityProfile);
      rootFolderId = matchRootFolderId(opts.rootFolders, target.rootFolderPath, target.path);
      initial = {
        monitored: target.monitored,
        qualityProfileId,
        rootFolderId,
        tags: [...target.tags],
        moveFiles: true,
      };
      loading = false;
    });
    return () => {
      cancelled = true;
    };
  });

  async function handleSave() {
    if (!row || !patch || busy) return;
    busy = true;
    const ok = await libraryActions.edit(row.kind, row.id, patch, row.title);
    busy = false;
    if (!ok) return;
    onSaved?.();
    onClose();
  }
</script>

<Modal {open} {onClose} ariaLabel="Edit {noun.toLowerCase()}" maxWidth="520px">
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"
        ><SlidersHorizontal size={20} aria-hidden="true" /></span
      >
      <h2 class="modal-title">Edit {noun}</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <X size={16} aria-hidden="true" />
    </button>
  {/snippet}

  {#if row}
    <div class="edit-body">
      <p class="title-display">{row.title}</p>

      {#if loadError}
        <div class="callout" role="alert">
          <CircleAlert size={16} aria-hidden="true" />
          <span>{loadError}</span>
        </div>
      {/if}

      <ToggleRow
        bind:checked={monitored}
        label="Monitor this title"
        description={monitored
          ? 'Tracks missing releases and upgrades. Automatic downloads require Auto-Grab.'
          : 'Keeps existing files and skips automatic searches.'}
        disabled={busy}
      />

      <LibrarySettingsFields
        bind:rootFolderId
        bind:qualityProfileId
        {rootFolders}
        {profiles}
        {loading}
        disabled={busy}
      />

      {#if folderChanged}
        <ToggleRow
          bind:checked={moveFiles}
          label="Move existing files"
          description={moveFiles
            ? 'Files on disk move to the new library folder.'
            : 'Files stay where they are; only new downloads use the new folder.'}
          disabled={busy}
        />
      {/if}

      <TagPicker bind:tags suggestions={knownTags.map((t) => t.label)} disabled={busy} />

      {#if row.path}
        <p class="path-readout" title={row.path}>
          <FolderOpen size={16} aria-hidden="true" />
          <span>{row.path}</span>
        </p>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    <div class="modal-actions">
      <span class="change-note" aria-live="polite">
        {!loading && !patch ? 'No changes yet' : ''}
      </span>
      <Button variant="ghost" size="sm" onclick={onClose} disabled={busy}>Cancel</Button>
      <Button
        variant="primary"
        size="sm"
        onclick={handleSave}
        disabled={busy || loading || !patch}
        loading={busy}
      >
        <Check size={16} aria-hidden="true" /> Save Changes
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
    color: var(--cui-text-primary);
  }
  .modal-icon {
    display: inline-flex;
    flex: none;
    color: var(--cui-primary);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .change-note {
    margin-right: auto;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }
  .edit-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }
  .title-display {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .callout {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 38%, var(--cui-glass-border));
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }
  .callout :global(svg) {
    font-size: 18px;
    color: var(--cui-danger);
  }
  .path-readout {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    overflow: hidden;
  }
  .path-readout span:last-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
