<script lang="ts">
  import { CircleCheck, FilePenLine, FolderOpen, HardDrive, X } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import type { LibraryFileDto } from '$lib/api/generated/LibraryFileDto';
  import { episodeKey } from '$lib/services/libraryCrud';
  import type { LibraryTitleController } from './libraryTitleController.svelte';

  interface Props {
    open: boolean;
    controller: LibraryTitleController;
    title: string;
    onClose: () => void;
    onFilesChanged?: () => void;
  }

  let { open, controller, title, onClose, onFilesChanged }: Props = $props();

  const isSeries = $derived(controller.kind === 'series');
  const pendingFiles = $derived(
    controller.files.filter((f) => f.needs_rename && Boolean(f.expected_relative_path)),
  );
  const organizedFiles = $derived(controller.files.filter((f) => !f.needs_rename));

  function scopeFor(file: LibraryFileDto): string {
    if (!isSeries || file.season === null) return 'Movie';
    if (file.episodes.length === 0) return `S${String(file.season).padStart(2, '0')}`;
    if (file.episodes.length === 1) return episodeKey(file.season, file.episodes[0]);
    const first = file.episodes[0];
    const last = file.episodes[file.episodes.length - 1];
    return `${episodeKey(file.season, first)}-E${String(last).padStart(2, '0')}`;
  }

  async function handleOrganize() {
    await controller.rename();
    onFilesChanged?.();
  }
</script>

<Modal {open} {onClose} maxWidth="780px" ariaLabel={`Preview rename for ${title}`}>
  {#snippet header()}
    <div>
      <h2 class="modal-title">Preview file names</h2>
      <p class="modal-subtitle">{title}</p>
    </div>
    <button
      type="button"
      class="cui-icon-button"
      aria-label="Close rename preview"
      onclick={onClose}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="rename-body">
    {#if controller.titlePath}
      <div class="root-bar">
        <FolderOpen size={18} aria-hidden="true" />
        <span class="root-path" title={controller.titlePath}>{controller.titlePath}</span>
        {#if isSeries}
          <Badge variant="default" size="xs">
            {controller.seasonFolder ? 'Season folders' : 'Flat folder'}
          </Badge>
        {/if}
      </div>
    {/if}

    {#if controller.files.length === 0}
      <div class="state-row">
        <span class="state-icon warn" aria-hidden="true"
          ><HardDrive size={24} aria-hidden="true" /></span
        >
        <div class="state-copy">
          <h3>No tracked files on disk</h3>
          <p>Download or import a video file to preview its new name.</p>
        </div>
      </div>
    {:else if pendingFiles.length === 0}
      <div class="state-row">
        <span class="state-icon ok" aria-hidden="true"
          ><CircleCheck size={24} aria-hidden="true" /></span
        >
        <div class="state-copy">
          <h3>File names match your settings</h3>
          <p>
            {controller.files.length}
            {controller.files.length === 1 ? 'file is' : 'files are'} already organized.
          </p>
        </div>
      </div>

      <div class="organized-list" aria-label="Organized files">
        {#each organizedFiles as file (file.id)}
          <div class="organized-row">
            <span class="scope-tag">{scopeFor(file)}</span>
            <code title={file.absolute_path}>{file.relative_path}</code>
          </div>
        {/each}
      </div>
    {:else}
      <p class="lead-note">
        {pendingFiles.length}
        {pendingFiles.length === 1 ? 'file' : 'files'} will be renamed in the title folder:
      </p>

      <div class="diff-list">
        {#each pendingFiles as file (file.id)}
          <div class="diff-row">
            <div class="diff-head">
              <span class="scope-tag">{scopeFor(file)}</span>
              {#if file.quality_name}
                <Badge variant="quality" size="xs">{file.quality_name}</Badge>
              {/if}
            </div>
            <div class="diff-line">
              <span>Current</span>
              <code>{file.relative_path}</code>
            </div>
            <div class="diff-line is-new">
              <span>New</span>
              <code>{file.expected_relative_path}</code>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <span class="footer-summary">
      {#if pendingFiles.length > 0}
        {pendingFiles.length}
        {pendingFiles.length === 1 ? 'file ready to rename' : 'files ready to rename'}
      {:else}
        {controller.files.length}
        {controller.files.length === 1 ? 'file organized' : 'files organized'}
      {/if}
    </span>

    <Button variant="ghost" disabled={controller.renaming} onclick={onClose}>Close</Button>
    {#if controller.files.length > 0}
      <Button
        variant={pendingFiles.length > 0 ? 'primary' : 'secondary'}
        loading={controller.renaming}
        disabled={controller.renaming}
        onclick={handleOrganize}
        ><FilePenLine size={18} aria-hidden="true" />
        {pendingFiles.length > 0 ? `Organize & Rename (${pendingFiles.length})` : 'Re-run Organize'}
      </Button>
    {/if}
  {/snippet}
</Modal>

<style>
  .rename-body {
    display: grid;
    gap: var(--cui-space-md);
    overflow-wrap: anywhere;
    font-size: var(--cui-text-sm);
  }
  .root-bar,
  .state-row,
  .organized-row,
  .diff-head {
    display: flex;
    gap: var(--cui-space-sm);
    align-items: center;
  }
  .root-bar,
  .state-copy p,
  .lead-note,
  .diff-line,
  .footer-summary {
    color: var(--cui-text-secondary);
  }
  .root-bar :global(svg),
  .scope-tag {
    flex-shrink: 0;
  }
  .state-row {
    padding-block: var(--cui-space-sm);
  }
  .state-icon.warn {
    color: var(--cui-warning);
  }
  .state-icon.ok,
  .is-new {
    color: var(--cui-success);
  }
  h3 {
    font: 700 var(--cui-text-xl)/1.3 var(--cui-font-heading);
    margin: 0 0 var(--cui-space-xxs);
  }
  p {
    margin: 0;
  }
  .diff-row,
  .organized-row {
    border-block-start: 1px solid var(--cui-line);
    padding-block: var(--cui-space-sm);
  }
  .organized-row {
    min-height: var(--cui-row-height);
  }
  .diff-line {
    display: grid;
    grid-template-columns: 5em minmax(0, 1fr);
    gap: var(--cui-space-xs);
    margin-block-start: var(--cui-space-xs);
  }
  code,
  .root-path,
  .scope-tag {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }
  .scope-tag {
    color: var(--cui-primary);
  }
  .footer-summary {
    margin-inline-end: auto;
    font-size: var(--cui-text-sm);
    font-variant-numeric: tabular-nums;
  }
</style>
