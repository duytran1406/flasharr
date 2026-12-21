<script lang="ts">
  import { Files, X } from 'lucide-svelte';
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
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"><Files size={20} aria-hidden="true" /></span>
      <div class="header-copy">
        <h2 class="modal-title">Files, Rename &amp; Manual Import</h2>
        <p class="modal-subtitle">{title}</p>
      </div>
    </div>
    <button type="button" class="close-btn" aria-label="Close files manager" onclick={onClose}>
      <X size={20} aria-hidden="true" />
    </button>
  {/snippet}

  <TitleFilesPanel
    {controller}
    {title}
    {tmdbId}
    bind:mode={activeMode}
    inModal
    {onChooseRelease}
    {onFilesChanged}
  />

  {#snippet footer()}
    <div class="footer-row">
      <span class="footer-summary">
        {controller.files.length}
        {controller.files.length === 1 ? 'file tracked' : 'files tracked'}{totalBytes > 0
          ? ` · ${formatDiskSize(totalBytes)}`
          : ''}
      </span>
      <Button variant="primary" size="sm" onclick={onClose}>Done</Button>
    </div>
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    min-width: 0;
  }
  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.35rem;
    flex-shrink: 0;
  }
  .header-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .modal-subtitle {
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .footer-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.75rem;
    width: 100%;
  }
  .footer-summary {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
</style>
