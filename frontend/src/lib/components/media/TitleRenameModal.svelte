<script lang="ts">
  import { CircleCheck, FilePenLine, FolderOpen, HardDrive, X } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import type { LibraryFileDto } from '$lib/api/generated/LibraryFileDto';
  import { episodeKey } from './libraryCrud';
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
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"><FilePenLine size={20} aria-hidden="true" /></span
      >
      <div class="header-copy">
        <h2 class="modal-title">Organize &amp; Preview Rename</h2>
        <p class="modal-subtitle">{title}</p>
      </div>
    </div>
    <button type="button" class="close-btn" aria-label="Close rename preview" onclick={onClose}>
      <X size={20} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="rename-body">
    {#if controller.titlePath}
      <div class="root-bar">
        <FolderOpen size={16} aria-hidden="true" />
        <span class="root-path" title={controller.titlePath}>{controller.titlePath}</span>
        {#if isSeries}
          <Badge variant="default" size="xs">
            {controller.seasonFolder ? 'Season Folders' : 'Flat Folder'}
          </Badge>
        {/if}
      </div>
    {/if}

    {#if controller.files.length === 0}
      <div class="state-card">
        <span class="state-icon warn" aria-hidden="true"
          ><HardDrive size={32} aria-hidden="true" /></span
        >
        <div class="state-copy">
          <h3>No tracked files on disk</h3>
          <p>Download or manually import video files first to preview canonical file naming.</p>
        </div>
      </div>
    {:else if pendingFiles.length === 0}
      <div class="state-card is-ok">
        <span class="state-icon ok" aria-hidden="true"
          ><CircleCheck size={32} aria-hidden="true" /></span
        >
        <div class="state-copy">
          <h3>All files match your canonical naming format</h3>
          <p>
            {controller.files.length}
            {controller.files.length === 1 ? 'file is' : 'files are'} already organized cleanly for Jellyfin,
            Emby, and Plex.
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
        The following {pendingFiles.length}
        {pendingFiles.length === 1 ? 'file' : 'files'} will be renamed in-place inside the title folder:
      </p>

      <div class="diff-list">
        {#each pendingFiles as file (file.id)}
          <div class="diff-card">
            <div class="diff-head">
              <span class="scope-tag">{scopeFor(file)}</span>
              {#if file.quality_name}
                <Badge variant="quality" size="xs">{file.quality_name}</Badge>
              {/if}
            </div>
            <div class="diff-line is-old">
              <span class="diff-sign" aria-label="Current filename">−</span>
              <code>{file.relative_path}</code>
            </div>
            <div class="diff-line is-new">
              <span class="diff-sign" aria-label="New filename">+</span>
              <code>{file.expected_relative_path}</code>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="footer-row">
      <span class="footer-summary">
        {#if pendingFiles.length > 0}
          {pendingFiles.length}
          {pendingFiles.length === 1 ? 'file ready to rename' : 'files ready to rename'}
        {:else}
          {controller.files.length}
          {controller.files.length === 1 ? 'file organized' : 'files organized'}
        {/if}
      </span>
      <div class="footer-actions">
        <Button variant="ghost" size="sm" disabled={controller.renaming} onclick={onClose}>
          Close
        </Button>
        {#if controller.files.length > 0}
          <Button
            variant={pendingFiles.length > 0 ? 'primary' : 'secondary'}
            size="sm"
            loading={controller.renaming}
            disabled={controller.renaming}
            onclick={handleOrganize}
            ><FilePenLine size={16} aria-hidden="true" />
            {pendingFiles.length > 0
              ? `Organize & Rename (${pendingFiles.length})`
              : 'Re-run Organize'}
          </Button>
        {/if}
      </div>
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
  .rename-body {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }
  .root-bar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
    color: var(--cui-text-secondary);
  }
  .root-bar :global(svg) {
    font-size: 16px;
    color: var(--cui-primary);
    flex-shrink: 0;
  }
  .root-path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .lead-note {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .state-card {
    display: flex;
    align-items: flex-start;
    gap: 0.75rem;
    padding: 1rem;
    border-radius: var(--cui-radius-control, 10px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .state-card.is-ok {
    border-color: color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 6%, var(--cui-surface-1));
  }
  .state-icon {
    font-size: 1.5rem;
    flex-shrink: 0;
  }
  .state-icon.ok {
    color: var(--cui-secondary);
  }
  .state-icon.warn {
    color: var(--cui-gold);
  }
  .state-copy h3 {
    margin: 0 0 0.2rem;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .state-copy p {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.45;
  }
  .organized-list,
  .diff-list {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .organized-row {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.5rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .organized-row code {
    font-family: var(--cui-font-mono);
    font-size: 0.73rem;
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }
  .scope-tag {
    padding: 2px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    font-weight: 800;
    flex-shrink: 0;
  }
  .diff-card {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.75rem 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .diff-head {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }
  .diff-line {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    padding: 0.35rem 0.55rem;
    border-radius: var(--cui-radius-sm, 6px);
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
  }
  .diff-line.is-old {
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    color: var(--cui-text-secondary);
  }
  .diff-line.is-new {
    background: color-mix(in srgb, var(--cui-secondary) 11%, var(--cui-surface-2));
    color: var(--cui-text-primary);
  }
  .diff-sign {
    font-weight: 900;
    flex-shrink: 0;
  }
  .diff-line.is-old .diff-sign {
    color: var(--cui-danger);
  }
  .diff-line.is-new .diff-sign {
    color: var(--cui-secondary);
  }
  .diff-line code {
    overflow-wrap: anywhere;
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
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .footer-actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
</style>
