<!-- Lucian UX/UI Prompt #178 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#178 -->
<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { libraryWrite } from '$lib/stores/library-write.svelte';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import type { BulkEditRequest } from '$lib/api/generated/BulkEditRequest';
  import type { BulkDeleteRequest } from '$lib/api/generated/BulkDeleteRequest';

  /**
   * BulkActionBar - appears when several library items are selected.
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
  <div class="bulk-action-bar u178-dock" role="region" aria-label="Bulk selection actions">
    <div class="selection-info">
      <span class="material-icons" aria-hidden="true">check_circle</span>
      <span class="count" aria-live="polite">{count} selected</span>
      <Badge variant="primary" size="xs">{kind === 'series' ? 'Series' : 'Movies'}</Badge>
    </div>

    <div class="actions">
      <Button variant="ghost" size="sm" icon="edit" onclick={openEdit} disabled={libraryWrite.busy}>
        Edit
      </Button>
      <Button
        variant="danger"
        size="sm"
        icon="delete"
        onclick={openDelete}
        disabled={libraryWrite.busy}
      >
        Delete
      </Button>
      <Button variant="ghost" size="sm" onclick={onClear}>Clear</Button>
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
    <div class="header-lead">
      <span class="modal-icon material-icons" aria-hidden="true">edit</span>
      <h2 class="modal-title">Bulk Edit {count} Title{count === 1 ? '' : 's'}</h2>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close"
      onclick={() => (showEditDialog = false)}
    >
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  <div class="form-section">
    <span class="label">Monitoring</span>
    <div class="radio-group" role="radiogroup" aria-label="Monitoring state">
      <label class="u433-row radio-row">
        <input class="u433-in" type="radio" bind:group={editMonitored} value={true} />
        <span class="u433-rd" aria-hidden="true"></span>
        <span>Monitored</span>
      </label>
      <label class="u433-row radio-row">
        <input class="u433-in" type="radio" bind:group={editMonitored} value={false} />
        <span class="u433-rd" aria-hidden="true"></span>
        <span>Unmonitored</span>
      </label>
      <label class="u433-row radio-row">
        <input class="u433-in" type="radio" bind:group={editMonitored} value={null} />
        <span class="u433-rd" aria-hidden="true"></span>
        <span>No change</span>
      </label>
    </div>
  </div>

  {#snippet footer()}
    <div class="dialog-actions">
      <Button
        variant="ghost"
        size="sm"
        onclick={() => (showEditDialog = false)}
        disabled={libraryWrite.busy}
      >
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="check"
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
    <div class="header-lead">
      <span class="modal-icon material-icons danger" aria-hidden="true">delete</span>
      <h2 class="modal-title">Delete {count} Title{count === 1 ? '' : 's'}?</h2>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close"
      onclick={() => (showDeleteDialog = false)}
    >
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  <p class="warning">This will remove the selected titles from your library.</p>

  <label class="u433-row check-row danger">
    <input class="u433-in" type="checkbox" bind:checked={deleteFiles} />
    <span class="u433-cb danger" aria-hidden="true">
      <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
    </span>
    <span>Also permanently delete files</span>
  </label>

  {#if deleteFiles}
    <div class="danger-callout" role="alert">
      <span class="material-icons" aria-hidden="true">warning_amber</span>
      <span>Files will be permanently deleted from disk.</span>
    </div>
  {/if}

  <label class="u433-row check-row">
    <input class="u433-in" type="checkbox" bind:checked={addExclusion} />
    <span class="u433-cb" aria-hidden="true">
      <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
    </span>
    <span>Add to import list exclusion</span>
  </label>

  {#snippet footer()}
    <div class="dialog-actions">
      <Button
        variant="ghost"
        size="sm"
        onclick={() => (showDeleteDialog = false)}
        disabled={libraryWrite.busy}
      >
        Cancel
      </Button>
      <Button
        variant="danger"
        size="sm"
        icon="delete_forever"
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
  /* Lucian #178 spring bulk-selection dock */
  .bulk-action-bar {
    position: relative;
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border-active);
    box-shadow: var(--cui-shadow-glass), var(--cui-glow-primary);
    padding: var(--cui-space-sm) var(--cui-space-md);
    margin-bottom: var(--cui-space-md);
    overflow: hidden;
    animation: u178-dock-in 0.42s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .bulk-action-bar::before {
    content: '';
    position: absolute;
    top: 0;
    left: 5%;
    right: 5%;
    height: 1px;
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--cui-primary) 65%, transparent) 30% 70%,
      transparent 100%
    );
    pointer-events: none;
  }

  .bulk-action-bar::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 65%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 65%);
  }

  @keyframes u178-dock-in {
    from {
      opacity: 0;
      transform: translateY(10px) scale(0.985);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .selection-info {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    color: var(--cui-primary);
  }

  .selection-info .material-icons {
    font-size: 1.2rem;
  }

  .count {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    font-variant-numeric: tabular-nums;
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .actions {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }

  .modal-icon.danger {
    color: var(--cui-danger);
  }

  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }

  .form-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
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

  .radio-group {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .radio-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-primary);
    cursor: pointer;
    -webkit-user-select: none;
    user-select: none;
  }

  .check-row {
    display: flex;
    gap: var(--cui-space-sm);
    align-items: center;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    margin: var(--cui-space-xs) 0;
    cursor: pointer;
    -webkit-user-select: none;
    user-select: none;
  }

  .check-row.danger {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 30%, var(--cui-glass-border));
  }

  /* Lucian #433 bouncy SVG checkbox & spring radio */
  .u433-in {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }

  .u433-cb,
  .u433-rd {
    position: relative;
    flex: none;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    background: var(--cui-surface-2);
    box-shadow: inset 0 0 0 1.75px color-mix(in srgb, var(--cui-text-primary) 22%, transparent);
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-emphasized),
      box-shadow var(--cui-duration-fast) var(--cui-ease-emphasized),
      transform var(--cui-duration-instant) var(--cui-ease-emphasized);
  }

  .u433-cb {
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-surface-0);
  }

  .u433-rd {
    border-radius: var(--cui-radius-full);
  }

  .u433-rd::after {
    content: '';
    width: 9px;
    height: 9px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-0);
    transform: scale(0);
    transition: transform var(--cui-duration-fast) var(--cui-ease-emphasized);
  }

  .u433-row:hover .u433-cb,
  .u433-row:hover .u433-rd {
    box-shadow: inset 0 0 0 1.75px color-mix(in srgb, var(--cui-text-primary) 42%, transparent);
  }

  .u433-row:hover .u433-cb.danger {
    box-shadow: inset 0 0 0 1.75px color-mix(in srgb, var(--cui-danger) 60%, transparent);
  }

  .u433-row:active .u433-cb,
  .u433-row:active .u433-rd {
    transform: scale(0.88);
  }

  .u433-cb svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u433-cb path {
    stroke-dasharray: 22;
    stroke-dashoffset: 22;
    transition: stroke-dashoffset 0.12s var(--cui-ease-emphasized);
  }

  .u433-in:checked + .u433-cb {
    background: var(--cui-primary);
    box-shadow: inset 0 0 0 1.75px var(--cui-primary);
    animation: u433-bounce 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u433-in:checked + .u433-cb.danger {
    background: var(--cui-danger);
    box-shadow: inset 0 0 0 1.75px var(--cui-danger);
  }

  .u433-in:checked + .u433-cb path {
    stroke-dashoffset: 0;
    transition: stroke-dashoffset 0.32s var(--cui-ease-emphasized) 0.08s;
  }

  .u433-in:checked + .u433-rd {
    background: var(--cui-primary);
    box-shadow: inset 0 0 0 1.75px var(--cui-primary);
  }

  .u433-in:checked + .u433-rd::after {
    transform: scale(1);
    transition: transform 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u433-in:focus-visible + .u433-cb,
  .u433-in:focus-visible + .u433-rd {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .u433-in:focus-visible + .u433-cb.danger {
    outline-color: var(--cui-danger);
  }

  @keyframes u433-bounce {
    0% {
      transform: scale(0.8);
    }
    45% {
      transform: scale(1.14);
    }
    100% {
      transform: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .bulk-action-bar,
    .u433-in:checked + .u433-cb {
      animation: none;
    }
    .u433-in:checked + .u433-rd::after {
      transition: none;
    }
  }

  .warning {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    margin: 0 0 var(--cui-space-sm) 0;
  }

  .danger-callout {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    margin: var(--cui-space-xs) 0;
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
    font-weight: 700;
  }

  .danger-callout .material-icons {
    font-size: 1rem;
  }

  .dialog-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
</style>
