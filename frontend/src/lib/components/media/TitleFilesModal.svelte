<script lang="ts">
  import { X } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import { formatDiskSize } from '$lib/stores/arr';
  import TitleFilesPanel, { type FilesModalMode } from './TitleFilesPanel.svelte';
  import type { LibraryTitleController } from './libraryTitleController.svelte';

  interface Props {
    open: boolean;
    initialMode?: FilesModalMode;
    controller: LibraryTitleController;
    title: string;
    tmdbId?: number | null;
    onClose: () => void;
    onChooseRelease?: (target?: { season?: number; episode?: number }) => void;
    onFilesChanged?: () => void;
  }

  let {
    open,
    initialMode = 'files',
    controller,
    title,
    tmdbId = null,
    onClose,
    onChooseRelease,
    onFilesChanged,
  }: Props = $props();

  let activeMode = $state<FilesModalMode>('files');

  $effect(() => {
    if (open) {
      activeMode = initialMode;
    }
  });

  const totalBytes = $derived(controller.files.reduce((sum, f) => sum + (f.size_bytes || 0), 0));
</script>

<Modal {open} {onClose} maxWidth="920px" ariaLabel={`Manage files and rename for ${title}`}>
  {#snippet header()}
    <div>
      <h2 class="modal-title">Files and manual import</h2>
      <p class="modal-subtitle">{title}</p>
    </div>
    <button
      type="button"
      class="cui-icon-button"
      aria-label="Close files manager"
      onclick={onClose}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <TitleFilesPanel
    {controller}
    {title}
    {tmdbId}
    bind:mode={activeMode}
    inModal
    onCloseParentModal={onClose}
    {onChooseRelease}
    {onFilesChanged}
  />

  {#snippet footer()}
    <span class="footer-summary">
      {controller.files.length}
      {controller.files.length === 1 ? 'file tracked' : 'files tracked'}{totalBytes > 0
        ? ` · ${formatDiskSize(totalBytes)}`
        : ''}
    </span>
    <Button variant="secondary" onclick={onClose}>Done</Button>
  {/snippet}
</Modal>

<style>
  .footer-summary {
    margin-inline-end: auto;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    font-variant-numeric: tabular-nums;
  }
</style>
