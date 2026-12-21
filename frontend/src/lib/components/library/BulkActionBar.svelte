<script lang="ts">
  import {
    Bookmark,
    Check,
    CircleCheck,
    FolderOpen,
    ListChecks,
    MonitorPlay,
    Search,
    SlidersHorizontal,
    Tag,
    Trash2,
    TriangleAlert,
    X,
  } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import type { TagDto } from '$lib/api/generated/TagDto';
  import LibrarySettingsFields from './LibrarySettingsFields.svelte';
  import TagPicker from './TagPicker.svelte';
  import ToggleRow from './ToggleRow.svelte';
  import {
    buildBulkDeleteRequest,
    buildBulkEditRequest,
    hasBulkChanges,
    kindNoun,
    libraryActions,
    loadLibraryOptions,
    type BulkPatch,
    type LibraryKind,
  } from './libraryCrud';

  export type MassEditFocusSection = 'all' | 'monitored' | 'profile' | 'folder' | 'tags';

  /**
   * Sonarr v4 / Radarr v5 Sticky Bottom Mass Edit Bar + Modal Pickers on `/library`.
   * Keeps the top header clean and delegates multi-field edits and bulk deletes
   * to dedicated `<Modal>` dialogs instead of cramming inline dropdowns into the bar.
   */
  interface Props {
    kind: LibraryKind;
    selectMode?: boolean;
    selectedIds: number[];
    totalFilteredCount?: number;
    onSelectAll?: () => void;
    onClear: () => void;
    onExitSelectMode?: () => void;
    onRefresh?: () => void;
  }

  let {
    kind,
    selectMode = false,
    selectedIds,
    totalFilteredCount = 0,
    onSelectAll,
    onClear,
    onExitSelectMode,
    onRefresh,
  }: Props = $props();

  const uid = $props.id();
  const count = $derived(selectedIds.length);
  const canSelectMore = $derived(Boolean(onSelectAll) && totalFilteredCount > count);
  const visible = $derived(selectMode || count > 0);

  let busy = $state(false);
  let showEditModal = $state(false);
  let editFocus = $state<MassEditFocusSection>('all');
  let editBodyEl = $state<HTMLDivElement | null>(null);
  let showDeleteModal = $state(false);

  // Bulk edit form state
  let monitoredChoice = $state<'keep' | 'on' | 'off'>('keep');
  let rootFolderId = $state<number | null>(null);
  let qualityProfileId = $state<number | null>(null);
  let moveFiles = $state(true);
  let tagMode = $state<'keep' | 'set' | 'clear'>('keep');
  let tags = $state<string[]>([]);

  let rootFolders = $state<RootFolderDto[]>([]);
  let profiles = $state<QualityProfileDto[]>([]);
  let knownTags = $state<TagDto[]>([]);
  let optionsLoading = $state(false);

  // Bulk delete two-step state
  let deleteFiles = $state(false);
  let addExclusion = $state(false);
  let deleteConfirmText = $state('');

  const bulkPatch = $derived<BulkPatch>({
    monitored: monitoredChoice === 'keep' ? null : monitoredChoice === 'on',
    qualityProfileId,
    rootFolderId,
    tags: tagMode === 'keep' ? null : tagMode === 'clear' ? [] : tags,
    moveFiles,
  });

  const canApplyEdit = $derived(!busy && !optionsLoading && hasBulkChanges(bulkPatch));
  const deleteConfirmed = $derived(
    !deleteFiles || deleteConfirmText.trim().toUpperCase() === 'DELETE',
  );

  function focusTargetedControl(section: MassEditFocusSection) {
    if (!editBodyEl || section === 'all') return;
    if (section === 'monitored') {
      editBodyEl
        .querySelector<HTMLInputElement>(
          `input[name="${uid}-mon"]:checked, input[name="${uid}-mon"]`,
        )
        ?.focus();
      return;
    }
    if (section === 'folder' || section === 'profile') {
      const selects = editBodyEl.querySelectorAll<HTMLSelectElement>('.lsf-select');
      const targetSelect = section === 'folder' ? selects[0] : selects[1];
      targetSelect?.focus();
      return;
    }
    if (section === 'tags') {
      editBodyEl.querySelector<HTMLInputElement>('.tp-input')?.focus();
    }
  }

  function openEditModal(section: MassEditFocusSection = 'all') {
    editFocus = section;
    monitoredChoice = 'keep';
    rootFolderId = null;
    qualityProfileId = null;
    moveFiles = true;
    tagMode = section === 'tags' ? 'set' : 'keep';
    tags = [];
    showEditModal = true;
    optionsLoading = true;
    void loadLibraryOptions(kind).then((opts) => {
      rootFolders = opts.rootFolders;
      profiles = opts.profiles;
      knownTags = opts.tags;
      optionsLoading = false;
      queueMicrotask(() => focusTargetedControl(section));
    });
    queueMicrotask(() => {
      requestAnimationFrame(() => focusTargetedControl(section));
    });
  }

  function openDeleteModal() {
    deleteFiles = false;
    addExclusion = false;
    deleteConfirmText = '';
    showDeleteModal = true;
  }

  async function handleBulkSearch() {
    if (busy || count === 0) return;
    busy = true;
    await libraryActions.bulkSearch(kind, selectedIds);
    busy = false;
  }

  async function handleApplyEdit() {
    if (!canApplyEdit || count === 0) return;
    busy = true;
    const req = buildBulkEditRequest(selectedIds, bulkPatch);
    const changed = await libraryActions.bulkEdit(kind, req);
    busy = false;
    if (changed !== null) {
      showEditModal = false;
      onClear();
      onRefresh?.();
    }
  }

  async function handleConfirmDelete() {
    if (busy || !deleteConfirmed || count === 0) return;
    busy = true;
    const req = buildBulkDeleteRequest(selectedIds, deleteFiles, addExclusion);
    const res = await libraryActions.bulkRemove(kind, req);
    busy = false;
    if (res) {
      showDeleteModal = false;
      onClear();
      onRefresh?.();
    }
  }

  function handleDone() {
    if (onExitSelectMode) {
      onExitSelectMode();
    } else {
      onClear();
    }
  }
</script>

{#if visible}
  <div class="bulk-dock" role="region" aria-label="Mass Edit selected titles">
    <div class="selection-summary">
      <span class="check-icon" aria-hidden="true"
        >{#if count > 0}<CircleCheck size={18} />{:else}<ListChecks size={18} />{/if}</span
      >
      <span class="count" aria-live="polite">
        {count > 0 ? `${count} selected` : 'Select titles'}
      </span>
      <Badge variant="primary" size="xs">{kind === 'series' ? 'TV Series' : 'Movies'}</Badge>
      {#if canSelectMore && onSelectAll}
        <button type="button" class="link-btn" onclick={onSelectAll} disabled={busy}>
          Select All ({totalFilteredCount})
        </button>
      {/if}
      {#if count > 0}
        <button type="button" class="link-btn subtle" onclick={onClear} disabled={busy}>
          Clear
        </button>
      {/if}
    </div>

    <div class="dock-actions">
      <Button
        variant="ghost"
        size="sm"
        onclick={() => openEditModal('monitored')}
        disabled={busy || count === 0}
      >
        <Bookmark size={16} aria-hidden="true" /> Monitored
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => openEditModal('profile')}
        disabled={busy || count === 0}
      >
        <MonitorPlay size={16} aria-hidden="true" /> Quality Profile
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => openEditModal('folder')}
        disabled={busy || count === 0}
      >
        <FolderOpen size={16} aria-hidden="true" /> Root Folder
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => openEditModal('tags')}
        disabled={busy || count === 0}
      >
        <Tag size={16} aria-hidden="true" /> Tags
      </Button>
      <Button variant="ghost" size="sm" onclick={handleBulkSearch} disabled={busy || count === 0}>
        <Search size={16} aria-hidden="true" /> Search Selected
      </Button>
      <Button variant="danger" size="sm" onclick={openDeleteModal} disabled={busy || count === 0}>
        <Trash2 size={16} aria-hidden="true" /> Delete
      </Button>
      <Button variant="ghost" size="sm" onclick={handleDone} disabled={busy}>
        <X size={16} aria-hidden="true" /> Done
      </Button>
    </div>
  </div>
{/if}

<Modal
  open={showEditModal}
  onClose={() => (showEditModal = false)}
  ariaLabel="Mass edit selected titles"
  maxWidth="560px"
>
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"
        ><SlidersHorizontal size={20} aria-hidden="true" /></span
      >
      <h2 class="modal-title">
        Mass Edit {count}
        {count === 1 ? kindNoun(kind) : kindNoun(kind, true)}
      </h2>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close"
      onclick={() => (showEditModal = false)}
    >
      <X size={16} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="modal-body" bind:this={editBodyEl}>
    <p class="lead-copy">
      Only the fields you change below are updated across the {count} selected
      {count === 1 ? 'title' : 'titles'}.
    </p>

    <div class="field-block" class:is-focused={editFocus === 'monitored'}>
      <span class="field-label" id="{uid}-mon">Monitoring</span>
      <div class="seg-row" role="radiogroup" aria-labelledby="{uid}-mon">
        <label class:active={monitoredChoice === 'keep'}>
          <input type="radio" name="{uid}-mon" value="keep" bind:group={monitoredChoice} />
          No Change
        </label>
        <label class:active={monitoredChoice === 'on'}>
          <input type="radio" name="{uid}-mon" value="on" bind:group={monitoredChoice} />
          Monitored
        </label>
        <label class:active={monitoredChoice === 'off'}>
          <input type="radio" name="{uid}-mon" value="off" bind:group={monitoredChoice} />
          Unmonitored
        </label>
      </div>
    </div>

    <div class="field-block" class:is-focused={editFocus === 'profile' || editFocus === 'folder'}>
      <LibrarySettingsFields
        bind:rootFolderId
        bind:qualityProfileId
        {rootFolders}
        {profiles}
        loading={optionsLoading}
        allowUnchanged
        disabled={busy}
      />

      {#if rootFolderId !== null}
        <ToggleRow
          bind:checked={moveFiles}
          label="Move existing files to new Root Folder"
          description={moveFiles
            ? 'Moves downloaded files on disk into the selected library folder.'
            : 'Leaves existing files in place and uses the new folder for future downloads.'}
          disabled={busy}
        />
      {/if}
    </div>

    <div class="field-block" class:is-focused={editFocus === 'tags'}>
      <span class="field-label" id="{uid}-tags">Tags</span>
      <div class="seg-row" role="radiogroup" aria-labelledby="{uid}-tags">
        <label class:active={tagMode === 'keep'}>
          <input type="radio" name="{uid}-tags" value="keep" bind:group={tagMode} />
          No Change
        </label>
        <label class:active={tagMode === 'set'}>
          <input type="radio" name="{uid}-tags" value="set" bind:group={tagMode} />
          Apply Tags
        </label>
        <label class:active={tagMode === 'clear'}>
          <input type="radio" name="{uid}-tags" value="clear" bind:group={tagMode} />
          Remove All Tags
        </label>
      </div>
      {#if tagMode === 'set'}
        <TagPicker bind:tags suggestions={knownTags.map((t) => t.label)} disabled={busy} />
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <div class="dialog-actions">
      <Button
        variant="ghost"
        size="sm"
        accent="var(--cui-danger)"
        disabled={busy}
        onclick={() => {
          showEditModal = false;
          openDeleteModal();
        }}
      >
        <Trash2 size={16} aria-hidden="true" /> Delete Selected…
      </Button>
      <div class="dialog-actions-right">
        <Button variant="ghost" size="sm" onclick={() => (showEditModal = false)} disabled={busy}>
          Cancel
        </Button>
        <Button
          variant="primary"
          size="sm"
          onclick={handleApplyEdit}
          disabled={!canApplyEdit}
          loading={busy}
        >
          <Check size={16} aria-hidden="true" /> Apply Changes ({count})
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<Modal
  open={showDeleteModal}
  onClose={() => (showDeleteModal = false)}
  ariaLabel="Delete selected titles from library"
  accent="var(--cui-danger)"
  maxWidth="480px"
>
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon danger" aria-hidden="true"
        ><Trash2 size={20} aria-hidden="true" /></span
      >
      <h2 class="modal-title">
        Delete {count}
        {count === 1 ? 'Title' : 'Titles'} from Library?
      </h2>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close"
      onclick={() => (showDeleteModal = false)}
    >
      <X size={16} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="modal-body" bind:this={editBodyEl}>
    <p class="lead-copy">
      Flasharr stops tracking these {count}
      {count === 1 ? 'title' : 'titles'}. Files on disk are kept unless you turn on file deletion
      below.
    </p>

    <ToggleRow
      bind:checked={deleteFiles}
      tone="danger"
      label="Also delete all files from disk"
      description="Permanently deletes downloaded media files for every selected title."
      disabled={busy}
      onchange={() => (deleteConfirmText = '')}
    />

    {#if deleteFiles}
      <div class="danger-callout" role="alert">
        <TriangleAlert size={16} aria-hidden="true" />
        <div class="danger-copy">
          <span>
            Permanent disk deletion cannot be undone. Type <strong>DELETE</strong> to unlock:
          </span>
          <input
            class="confirm-input"
            type="text"
            bind:value={deleteConfirmText}
            placeholder="DELETE"
            aria-label="Type DELETE to confirm permanent file deletion"
            autocomplete="off"
            spellcheck="false"
          />
        </div>
      </div>
    {/if}

    <ToggleRow
      bind:checked={addExclusion}
      label="Add Import List Exclusion"
      description="Prevents Trakt, TMDB or MDBList syncs from re-adding these titles automatically."
      disabled={busy}
    />
  </div>

  {#snippet footer()}
    <div class="dialog-actions">
      <div></div>
      <div class="dialog-actions-right">
        <Button variant="ghost" size="sm" onclick={() => (showDeleteModal = false)} disabled={busy}>
          Cancel
        </Button>
        <Button
          variant="danger"
          size="sm"
          onclick={handleConfirmDelete}
          disabled={busy || !deleteConfirmed}
          loading={busy}
        >
          <Trash2 size={16} aria-hidden="true" />
          {deleteFiles ? `Delete & Remove Files (${count})` : `Remove from Library (${count})`}
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .bulk-dock {
    position: sticky;
    bottom: var(--cui-space-sm);
    z-index: var(--cui-z-sticky);
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    margin: 0 var(--cui-space-md) var(--cui-space-md);
    padding: 0.65rem 1rem;
    border-radius: var(--cui-radius-card, 12px);
    background: color-mix(in srgb, var(--cui-surface-2) 95%, var(--cui-surface-0));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 48%, var(--cui-glass-border));
    box-shadow: var(--cui-shadow-glass);
  }
  .selection-summary {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .check-icon {
    display: inline-flex;
    color: var(--cui-primary);
    font-size: 1.2rem;
  }
  .count {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }
  .link-btn {
    min-height: 28px;
    padding: 3px 8px;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
  }
  .link-btn.subtle {
    border-color: var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
  }
  .link-btn:hover,
  .link-btn:focus-visible {
    background: color-mix(in srgb, var(--cui-primary) 22%, transparent);
    color: var(--cui-primary);
  }
  .dock-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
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
    text-transform: capitalize;
  }
  .modal-icon {
    display: inline-flex;
    flex: none;
    color: var(--cui-primary);
  }
  .modal-icon.danger {
    color: var(--cui-danger);
  }
  .modal-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }
  .lead-copy {
    margin: 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }
  .field-block {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: 0.65rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .field-block.is-focused {
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-1));
  }
  .field-label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }
  .seg-row {
    display: inline-flex;
    flex-wrap: wrap;
    padding: 3px;
    gap: 2px;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
  }
  .seg-row label {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    padding: 0 0.8rem;
    border-radius: var(--cui-radius-sm, 6px);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }
  .seg-row label.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
  }
  .seg-row label:focus-within {
    outline: 2px solid var(--cui-primary);
  }
  .seg-row input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
    pointer-events: none;
  }
  .danger-callout {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }
  .danger-callout :global(svg) {
    color: var(--cui-danger);
    font-size: 20px;
  }
  .danger-copy {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .confirm-input {
    min-height: 36px;
    padding: 0.4rem 0.65rem;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-input-bg);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
  }
  .confirm-input:focus {
    outline: 2px solid var(--cui-danger);
  }
  .dialog-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }
  .dialog-actions-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  @media (max-width: 768px) {
    .bulk-dock {
      bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-xs)
      );
      margin: 0 var(--cui-space-xs) var(--cui-space-sm);
      padding: 0.45rem 0.65rem;
      gap: 0.35rem;
    }
    .link-btn {
      min-height: var(--cui-touch-min);
    }
    .selection-summary {
      width: 100%;
      gap: 0.35rem;
    }
    .dock-actions {
      width: 100%;
      flex-wrap: nowrap;
      overflow-x: auto;
      scrollbar-width: none;
      padding-bottom: 2px;
    }
    .dock-actions > :global(*) {
      flex-shrink: 0;
    }
    @supports not (scrollbar-width: none) {
      .dock-actions::-webkit-scrollbar {
        display: none;
      }
    }
  }
</style>
