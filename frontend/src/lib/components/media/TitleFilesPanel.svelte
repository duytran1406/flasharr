<script lang="ts">
  import {
    ArrowLeftRight,
    Captions,
    Copy,
    FilePenLine,
    Files,
    FolderInput,
    FolderOpen,
    HardDrive,
    Plus,
    RefreshCw,
    Search,
    TextSearch,
    Trash2,
    X,
  } from 'lucide-svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import type { ImportedFileDto } from '$lib/api/generated/ImportedFileDto';
  import type { LibraryFileDto } from '$lib/api/generated/LibraryFileDto';
  import MediaTracksBadges from '$lib/components/subtitles/MediaTracksBadges.svelte';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import { formatDiskSize } from '$lib/stores/arr';
  import { toasts } from '$lib/stores/toasts';
  import DeleteFileDialog from './DeleteFileDialog.svelte';
  import { episodeKey, formatPlacedKind } from './libraryCrud';
  import type { LibraryTitleController } from './libraryTitleController.svelte';

  export type FilesModalMode = 'files' | 'import';

  interface Props {
    controller: LibraryTitleController;
    title: string;
    tmdbId?: number | null;
    mode?: FilesModalMode;
    inModal?: boolean;
    onChooseRelease?: (target?: { season?: number; episode?: number }) => void;
    onFilesChanged?: () => void;
  }

  let {
    controller,
    title,
    tmdbId = null,
    mode = $bindable<FilesModalMode>('files'),
    inModal = false,
    onChooseRelease,
    onFilesChanged,
  }: Props = $props();

  const uid = $props.id();

  let importFolder = $state('');
  let importFileInput = $state('');
  let importFiles = $state<string[]>([]);
  let importUpgrade = $state(true);
  let lastImported = $state<ImportedFileDto[] | null>(null);

  let deletingFile = $state<LibraryFileDto | null>(null);
  let subtitleFile = $state<LibraryFileDto | null>(null);

  let previousTitleId: number | null = null;
  $effect(() => {
    const activeId = controller.titleId;
    if (activeId !== previousTitleId) {
      previousTitleId = activeId;
      importFolder = '';
      importFileInput = '';
      importFiles = [];
      lastImported = null;
      deletingFile = null;
      subtitleFile = null;
    }
  });

  const isSeries = $derived(controller.kind === 'series');
  const totalBytes = $derived(controller.files.reduce((sum, f) => sum + (f.size_bytes || 0), 0));
  const renameNeededCount = $derived(controller.filesNeedingRenameCount);
  const pathLooksAbsolute = (p: string) => /^(\/|[a-zA-Z]:[\\/])/.test(p.trim());
  const folderInvalid = $derived(importFolder.trim() !== '' && !pathLooksAbsolute(importFolder));
  const canImport = $derived(
    !controller.importing &&
      !folderInvalid &&
      (importFolder.trim().length > 0 || importFiles.length > 0),
  );

  function formatFileScope(file: LibraryFileDto): string {
    if (!isSeries || file.season === null) return 'Movie File';
    if (file.episodes.length === 0) {
      return `Season ${String(file.season).padStart(2, '0')}`;
    }
    if (file.episodes.length === 1) {
      return episodeKey(file.season, file.episodes[0]);
    }
    const first = file.episodes[0];
    const last = file.episodes[file.episodes.length - 1];
    return `${episodeKey(file.season, first)}-E${String(last).padStart(2, '0')}`;
  }

  function formatTimestamp(ms: number): string {
    if (!Number.isFinite(ms) || ms <= 0) return 'Unknown date';
    return new Date(ms).toLocaleDateString(undefined, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    });
  }

  function addImportFile() {
    const clean = importFileInput.trim();
    if (!clean) return;
    if (!importFiles.includes(clean)) {
      importFiles = [...importFiles, clean];
    }
    importFileInput = '';
  }

  function removeImportFile(path: string) {
    importFiles = importFiles.filter((p) => p !== path);
  }

  async function submitManualImport() {
    if (!canImport) return;
    const res = await controller.manualImportForTitle(importFolder, importFiles, importUpgrade);
    if (res) {
      lastImported = res;
      if (res.length > 0) {
        importFolder = '';
        importFiles = [];
        onFilesChanged?.();
      }
    }
  }

  async function handleOrganizeRename() {
    await controller.rename();
    onFilesChanged?.();
  }

  async function handleRescan() {
    await controller.refresh();
    onFilesChanged?.();
  }

  async function confirmDeleteFile() {
    if (!deletingFile) return;
    const label = isSeries ? `${title} (${formatFileScope(deletingFile)})` : title;
    if (await controller.deleteFile(deletingFile.id, label)) {
      deletingFile = null;
      onFilesChanged?.();
    }
  }

  async function copyPath(path: string) {
    try {
      await navigator.clipboard.writeText(path);
      toasts.success('File path copied to clipboard');
    } catch {
      toasts.info(path);
    }
  }

  function handleModeKeydown(e: KeyboardEvent, current: FilesModalMode) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    const next: FilesModalMode =
      e.key === 'Home'
        ? 'files'
        : e.key === 'End'
          ? 'import'
          : current === 'files'
            ? 'import'
            : 'files';
    mode = next;
    const container = (e.currentTarget as HTMLElement).parentElement;
    queueMicrotask(() => {
      container?.querySelector<HTMLButtonElement>(`[data-files-tab="${next}"]`)?.focus();
    });
  }
</script>

<section
  class="files-panel"
  class:in-modal={inModal}
  class:glass-panel={!inModal}
  aria-label="On-disk media files and manual import"
>
  {#if !inModal}
    <div class="panel-halftone" aria-hidden="true"></div>
  {/if}

  <div class="files-top-bar">
    <div class="mode-tabs" role="tablist" aria-label="File management view">
      <button
        type="button"
        role="tab"
        data-files-tab="files"
        aria-selected={mode === 'files'}
        tabindex={mode === 'files' ? 0 : -1}
        class="mode-tab"
        class:active={mode === 'files'}
        onclick={() => (mode = 'files')}
        onkeydown={(e) => handleModeKeydown(e, 'files')}
      >
        <Files size={16} aria-hidden="true" />
        <span>Tracked Files &amp; Rename</span>
        <span class="tab-count" class:warn={renameNeededCount > 0}>
          {renameNeededCount > 0
            ? `${controller.files.length} · ${renameNeededCount} rename`
            : controller.files.length}
        </span>
      </button>
      <button
        type="button"
        role="tab"
        data-files-tab="import"
        aria-selected={mode === 'import'}
        tabindex={mode === 'import' ? 0 : -1}
        class="mode-tab"
        class:active={mode === 'import'}
        onclick={() => (mode = 'import')}
        onkeydown={(e) => handleModeKeydown(e, 'import')}
      >
        <FolderInput size={16} aria-hidden="true" />
        <span>Manual Import</span>
      </button>
    </div>

    <div class="files-toolbar">
      {#if controller.files.length > 0 && mode === 'files'}
        <Button
          size="sm"
          variant={renameNeededCount > 0 ? 'primary' : 'secondary'}
          loading={controller.renaming}
          disabled={controller.renaming}
          title="Rename files and folders on disk to match Flasharr canonical Jellyfin/Plex naming"
          onclick={handleOrganizeRename}
          ><FilePenLine size={16} aria-hidden="true" />
          {renameNeededCount > 0 ? `Organize & Rename (${renameNeededCount})` : 'Organize & Rename'}
        </Button>
      {/if}
      <Button
        size="sm"
        variant="ghost"
        loading={controller.refreshing}
        disabled={controller.refreshing}
        onclick={handleRescan}
        ><RefreshCw size={16} aria-hidden="true" />
        Rescan Disk
      </Button>
    </div>
  </div>

  <div class="files-summary-row">
    <div class="files-summary-pills">
      <Badge variant={controller.files.length > 0 ? 'success' : 'warning'} size="xs">
        {controller.files.length}
        {controller.files.length === 1 ? 'file on disk' : 'files on disk'}
      </Badge>
      {#if totalBytes > 0}
        <Badge variant="default" size="xs">{formatDiskSize(totalBytes)}</Badge>
      {/if}
      {#if controller.files.length > 0}
        <Badge variant={controller.cutoffMet ? 'success' : 'primary'} size="xs">
          {controller.cutoffMet ? 'Cutoff Met' : 'Upgrade Eligible'}
        </Badge>
      {/if}
      {#if renameNeededCount > 0}
        <Badge variant="warning" size="xs">
          {renameNeededCount}
          {renameNeededCount === 1 ? 'file ready to rename' : 'files ready to rename'}
        </Badge>
      {:else if controller.files.length > 0}
        <Badge variant="default" size="xs">Naming Organized</Badge>
      {/if}
    </div>

    {#if controller.titlePath}
      <div class="folder-strip">
        <FolderOpen size={16} aria-hidden="true" />
        <span class="folder-path" title={controller.titlePath}>{controller.titlePath}</span>
        <button
          type="button"
          class="copy-btn"
          aria-label="Copy title folder path"
          onclick={() => controller.titlePath && copyPath(controller.titlePath)}
        >
          <Copy size={16} aria-hidden="true" />
          Copy
        </button>
      </div>
    {/if}
  </div>

  {#if mode === 'import'}
    <div class="import-view" role="region" aria-label="Import video files into {title}">
      <div class="import-head">
        <h4>Import Video Files into {title}</h4>
        <p>
          Link existing video files on disk directly to this {isSeries ? 'series' : 'movie'}.
          Flasharr places files using hardlinks when on the same mount, probes media tracks, and
          records quality metadata.
        </p>
      </div>

      <div class="import-grid">
        <div class="field-col">
          <label class="field-label" for="{uid}-folder">Source Folder (container path)</label>
          <input
            id="{uid}-folder"
            type="text"
            class="text-input"
            bind:value={importFolder}
            placeholder="/downloads/complete"
            autocomplete="off"
            spellcheck="false"
            aria-invalid={folderInvalid}
          />
          {#if folderInvalid}
            <p class="field-error" role="alert">
              Enter an absolute path inside the container starting with /.
            </p>
          {:else}
            <p class="field-hint">
              Scans every video file inside this folder, or leave blank to pick exact file paths.
            </p>
          {/if}
        </div>

        <div class="field-col">
          <label class="field-label" for="{uid}-file">Specific Video File Paths (optional)</label>
          <div class="file-add-row">
            <input
              id="{uid}-file"
              type="text"
              class="text-input"
              bind:value={importFileInput}
              placeholder={isSeries
                ? '/downloads/Show.S01E01.2160p.WEB-DL.mkv'
                : '/downloads/Movie.2024.2160p.BluRay.mkv'}
              autocomplete="off"
              spellcheck="false"
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  addImportFile();
                }
              }}
            />
            <Button
              size="sm"
              variant="secondary"
              disabled={!importFileInput.trim()}
              onclick={addImportFile}
              ><Plus size={16} aria-hidden="true" />
              Add
            </Button>
          </div>

          {#if importFiles.length > 0}
            <ul class="picked-files">
              {#each importFiles as path (path)}
                <li>
                  <span title={path}>{path}</span>
                  <button
                    type="button"
                    aria-label="Remove {path}"
                    onclick={() => removeImportFile(path)}
                  >
                    <X size={20} aria-hidden="true" />
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      </div>

      <div class="import-footer">
        <label class="upgrade-check" for="{uid}-upgrade">
          <input id="{uid}-upgrade" type="checkbox" bind:checked={importUpgrade} />
          <span>Replace existing lower-quality files (Quality Upgrade)</span>
        </label>

        <div class="import-actions">
          {#if controller.files.length > 0}
            <Button
              size="sm"
              variant="ghost"
              disabled={controller.importing}
              onclick={() => (mode = 'files')}
            >
              Back to Files
            </Button>
          {/if}
          <Button
            size="sm"
            variant="primary"
            loading={controller.importing}
            disabled={!canImport}
            onclick={submitManualImport}
            ><FolderInput size={16} aria-hidden="true" />
            Import into {isSeries ? 'Series' : 'Movie'}
          </Button>
        </div>
      </div>

      {#if lastImported}
        <div class="import-outcome" aria-live="polite">
          {#if lastImported.length === 0}
            <span>
              No files were imported. Check that the video path exists inside the container{isSeries
                ? ' and carries an SxxEyy episode tag'
                : ''}.
            </span>
          {:else}
            <span>
              Imported {lastImported.length}
              {lastImported.length === 1 ? 'file' : 'files'}:
              {lastImported.map((f) => `${f.path}${f.quality ? ` (${f.quality})` : ''}`).join(', ')}
            </span>
          {/if}
        </div>
      {/if}
    </div>
  {:else if controller.files.length === 0}
    <div class="empty-files">
      <span class="empty-icon" aria-hidden="true"><HardDrive size={32} aria-hidden="true" /></span>
      <div class="empty-copy">
        <h4>No video files on disk yet</h4>
        <p>
          {controller.monitored
            ? 'This title is monitored. Search for a release or import a file from disk.'
            : 'Monitoring is off. You can still search for a release or import a file from disk.'}
        </p>
        <div class="empty-actions">
          <Button
            size="sm"
            variant="primary"
            loading={controller.searching}
            disabled={controller.searching}
            onclick={() => controller.autoSearch()}
            ><Search size={16} aria-hidden="true" />
            {isSeries ? 'Auto-Search Missing Episodes' : 'Auto-Search Release Now'}
          </Button>
          {#if onChooseRelease}
            <Button size="sm" variant="secondary" onclick={() => onChooseRelease()}
              ><TextSearch size={16} aria-hidden="true" />
              Choose Release (Smart Search)
            </Button>
          {/if}
          <Button size="sm" variant="ghost" onclick={() => (mode = 'import')}
            ><FolderInput size={16} aria-hidden="true" />
            Import Existing File
          </Button>
        </div>
      </div>
    </div>
  {:else}
    <div class="file-list">
      {#each controller.files as file (file.id)}
        {@const scopeLabel = formatFileScope(file)}
        <article class="file-card" class:needs-rename={file.needs_rename}>
          <div class="file-card-top">
            <div class="file-identity">
              <span class="scope-pill">{scopeLabel}</span>
              <span class="file-relpath" title={file.absolute_path}>{file.relative_path}</span>
              <button
                type="button"
                class="copy-btn"
                aria-label="Copy path for {file.relative_path}"
                onclick={() => copyPath(file.absolute_path)}
              >
                <Copy size={16} aria-hidden="true" />
              </button>
            </div>

            <div class="file-actions">
              <Button size="sm" variant="ghost" onclick={() => (subtitleFile = file)}
                ><Captions size={16} aria-hidden="true" />
                Subtitles
              </Button>
              {#if onChooseRelease}
                <Button
                  size="sm"
                  variant="ghost"
                  onclick={() =>
                    onChooseRelease(
                      isSeries && file.season !== null
                        ? { season: file.season, episode: file.episodes[0] }
                        : undefined,
                    )}
                  ><ArrowLeftRight size={16} aria-hidden="true" />
                  Replace
                </Button>
              {/if}
              <Button
                size="sm"
                variant="ghost"
                accent="var(--cui-danger)"
                onclick={() => (deletingFile = file)}
                ><Trash2 size={16} aria-hidden="true" />
                Delete File
              </Button>
            </div>
          </div>

          <div class="file-specs">
            <Badge variant="quality" size="xs">{file.quality_name || 'Unknown Quality'}</Badge>
            {#if file.custom_format_score !== 0}
              <Badge variant={file.custom_format_score > 0 ? 'primary' : 'warning'} size="xs">
                {file.custom_format_score > 0 ? '+' : ''}{file.custom_format_score} CF pts
              </Badge>
            {/if}
            <span class="spec-chip">{formatDiskSize(file.size_bytes)}</span>
            <span class="spec-chip">{formatPlacedKind(file.placed_kind)}</span>
            {#if file.resolution}
              <span class="spec-chip">{file.resolution}</span>
            {/if}
            {#if file.video_codec}
              <span class="spec-chip">{file.video_codec}</span>
            {/if}
            {#each file.hdr_flags as hdr (hdr)}
              <span class="spec-chip is-hdr">{hdr}</span>
            {/each}
            {#if file.audio_codec}
              <span class="spec-chip">{file.audio_codec}</span>
            {/if}
            {#if file.release_group}
              <span class="spec-chip">Group: {file.release_group}</span>
            {/if}
            <span class="spec-date">Imported {formatTimestamp(file.imported_at)}</span>
          </div>

          {#if file.original_release}
            <div class="orig-release" title={file.original_release}>
              Original release: <span>{file.original_release}</span>
            </div>
          {/if}

          {#if file.needs_rename && file.expected_relative_path}
            <div class="rename-preview">
              <FilePenLine size={16} aria-hidden="true" />
              <span class="rename-label">Rename preview:</span>
              <code>{file.expected_relative_path}</code>
            </div>
          {/if}

          <div class="file-tracks-row">
            <MediaTracksBadges fileId={file.id} hasFile onOpenModal={() => (subtitleFile = file)} />
          </div>
        </article>
      {/each}
    </div>
  {/if}
</section>

<DeleteFileDialog
  open={deletingFile !== null}
  label={deletingFile ? `${title} · ${formatFileScope(deletingFile)}` : title}
  path={deletingFile?.absolute_path ?? null}
  busy={controller.deletingFileId !== null}
  monitored={controller.monitored}
  onCancel={() => (deletingFile = null)}
  onConfirm={confirmDeleteFile}
/>

<SubtitleModal
  open={subtitleFile !== null}
  onClose={() => (subtitleFile = null)}
  title={subtitleFile ? (isSeries ? `${title} · ${formatFileScope(subtitleFile)}` : title) : title}
  fileId={subtitleFile?.id ?? null}
  movieId={!isSeries ? controller.titleId : null}
  {tmdbId}
  seriesId={isSeries ? controller.titleId : null}
  season={isSeries ? (subtitleFile?.season ?? null) : null}
  episode={isSeries ? (subtitleFile?.episodes[0] ?? null) : null}
  hasFile={subtitleFile !== null}
/>

<style>
  .files-panel {
    position: relative;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1.25rem;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
  }
  .files-panel.in-modal {
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    overflow: visible;
  }
  .panel-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 72%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 72%);
  }
  .files-top-bar {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
  }
  .mode-tabs {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 3px;
    padding: 3px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
  }
  .mode-tab {
    min-height: 36px;
    padding: 0 0.85rem;
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.04em;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .mode-tab :global(svg) {
    font-size: 16px;
  }
  .mode-tab:hover:not(.active) {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }
  .mode-tab.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 45%, transparent);
    color: var(--cui-primary);
  }
  .tab-count {
    padding: 1px 7px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .tab-count.warn {
    border-color: color-mix(in srgb, var(--cui-gold) 45%, transparent);
    background: color-mix(in srgb, var(--cui-gold) 14%, var(--cui-surface-2));
    color: var(--cui-gold);
  }
  .files-summary-row {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.65rem 1rem;
  }
  .files-summary-pills,
  .files-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
  .folder-strip {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    max-width: 100%;
    min-width: 0;
    flex: 1 1 260px;
    padding: 0.4rem 0.65rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .folder-strip > :global(svg) {
    font-size: 16px;
    color: var(--cui-primary);
    flex-shrink: 0;
  }
  .folder-path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .copy-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    min-height: 28px;
    padding: 0.2rem 0.5rem;
    border-radius: var(--cui-radius-control, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
    flex-shrink: 0;
  }
  @media (hover: hover) {
    .copy-btn:hover {
      border-color: var(--cui-primary);
      color: var(--cui-primary);
    }
  }
  .copy-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .copy-btn :global(svg) {
    font-size: 14px;
  }
  .import-view {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1.1rem;
    border-radius: var(--cui-radius-control, 10px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    background: var(--cui-surface-1);
  }
  .import-head h4 {
    margin: 0 0 0.25rem;
    font-family: var(--cui-font-heading);
    font-size: 0.98rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .import-head p {
    margin: 0;
    font-size: 0.78rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }
  .import-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(260px, 100%), 1fr));
    gap: 0.9rem;
  }
  .field-col {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    min-width: 0;
  }
  .field-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }
  .text-input {
    min-height: 40px;
    width: 100%;
    padding: 0.45rem 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
  }
  .text-input:focus-visible {
    border-color: var(--cui-primary);
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .field-hint {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    line-height: 1.4;
  }
  .field-error {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }
  .file-add-row {
    display: flex;
    gap: 0.45rem;
  }
  .file-add-row .text-input {
    flex: 1;
    min-width: 0;
  }
  .picked-files {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .picked-files li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.35rem 0.6rem;
    border-radius: var(--cui-radius-control, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .picked-files li span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .picked-files li button {
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    flex-shrink: 0;
  }
  .picked-files li button:hover {
    color: var(--cui-danger);
  }
  .import-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
  }
  .upgrade-check {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.78rem;
    color: var(--cui-text-primary);
    cursor: pointer;
  }
  .upgrade-check input {
    width: 16px;
    height: 16px;
    accent-color: var(--cui-primary);
    flex-shrink: 0;
  }
  .import-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .import-outcome {
    padding: 0.5rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .empty-files {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: flex-start;
    gap: 1rem;
    padding: 1.25rem;
    border-radius: var(--cui-radius-control, 10px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .empty-icon {
    font-size: 2rem;
    color: var(--cui-gold);
    flex-shrink: 0;
  }
  .empty-copy {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    min-width: 0;
  }
  .empty-copy h4 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.98rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .empty-copy p {
    margin: 0;
    font-size: 0.82rem;
    line-height: 1.5;
    color: var(--cui-text-secondary);
    max-width: 62ch;
  }
  .empty-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin-top: 0.35rem;
  }
  .file-list {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .file-card {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.95rem 1rem;
    border-radius: var(--cui-radius-control, 10px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .file-card.needs-rename {
    border-color: color-mix(in srgb, var(--cui-gold) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 5%, var(--cui-surface-1));
  }
  .file-card-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
  }
  .file-identity {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
    flex: 1 1 220px;
  }
  .scope-pill {
    padding: 2px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.06em;
    flex-shrink: 0;
  }
  .file-relpath {
    font-family: var(--cui-font-mono);
    font-size: 0.8rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .file-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .file-specs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .spec-chip {
    padding: 2px 8px;
    border-radius: var(--cui-radius-control, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }
  .spec-chip.is-hdr {
    border-color: color-mix(in srgb, var(--cui-gold) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-2));
    color: var(--cui-gold);
  }
  .spec-date {
    margin-left: auto;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .orig-release {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    overflow-wrap: anywhere;
  }
  .orig-release span {
    color: var(--cui-text-secondary);
  }
  .rename-preview {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    padding: 0.45rem 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 9%, var(--cui-surface-2));
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }
  .rename-preview :global(svg) {
    font-size: 16px;
    color: var(--cui-gold);
  }
  .rename-label {
    font-weight: 700;
    color: var(--cui-gold);
  }
  .rename-preview code {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .file-tracks-row {
    display: flex;
    align-items: center;
    padding-top: 0.2rem;
  }
  @media (max-width: 640px) {
    .files-panel:not(.in-modal) {
      padding: 0.9rem;
    }
    .empty-files {
      flex-direction: column;
    }
    .spec-date {
      margin-left: 0;
      width: 100%;
    }
  }
</style>
