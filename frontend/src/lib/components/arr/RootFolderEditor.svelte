<script lang="ts">
  import {
    CircleAlert,
    CircleCheck,
    Film,
    FolderHeart,
    FolderPlus,
    Plus,
    Radar,
    Trash2,
    TriangleAlert,
    Tv,
    X,
  } from 'lucide-svelte';
  /**
   * Authentic Sonarr/Radarr Root Folders Tile Grid + Modal (`RootFolderEditor.svelte`).
   * Renders each configured Root Folder as a compact tile with disk free space bar &
   * health badge, followed by a `+` Add Root Folder tile. Clicking a folder tile opens
   * an inspector `<Modal>` with `Delete` on the left and `Scan Folder` / `Close` on the right;
   * clicking `+` opens the Add Root Folder `<Modal>`.
   */
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { DiskSpaceDto } from '$lib/api/generated/DiskSpaceDto';
  import type { HealthItemDto } from '$lib/api/generated/HealthItemDto';
  import type { LibraryDiskScanResponse } from '$lib/api/generated/LibraryDiskScanResponse';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import { toasts } from '$lib/stores/toasts';
  import { formatQueueBytes } from './arrOpsHelpers';

  interface Props {
    mediaScope: 'movie' | 'series';
    folders: RootFolderDto[];
    diskSpace?: DiskSpaceDto[];
    health?: HealthItemDto[];
    onAdd: (path: string) => Promise<void>;
    onRemove: (folder: RootFolderDto) => Promise<void>;
    onScanComplete?: () => Promise<void> | void;
  }

  let {
    mediaScope,
    folders,
    diskSpace = [],
    health = [],
    onAdd,
    onRemove,
    onScanComplete,
  }: Props = $props();

  const LOW_SPACE_WARN_BYTES = 10 * 1024 * 1024 * 1024; // 10 GiB

  let addModalOpen = $state(false);
  let inspectTarget = $state<RootFolderDto | null>(null);
  let newRootPath = $state('');
  let addingRoot = $state(false);
  let removingRoot = $state(false);
  let confirmingRemove = $state(false);
  let scanningFolder = $state(false);
  let rootError = $state('');
  let scanNotice = $state('');

  $effect(() => {
    void mediaScope;
    rootError = '';
  });

  function extractError(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message;
    if (err instanceof Error && err.message.trim()) return err.message;
    return fallback;
  }

  function validateFolderPath(raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed) {
      return 'Enter an absolute directory path on the server (for example /media/movies).';
    }
    if (!trimmed.startsWith('/')) {
      return 'Root folder path must be an absolute path starting with "/".';
    }
    if (trimmed.split('/').includes('..')) {
      return 'Root folder path must not contain ".." parent traversal segments.';
    }
    return '';
  }

  function matchingDiskSpace(folderPath: string): DiskSpaceDto | undefined {
    return diskSpace.find((d) => d.path === folderPath);
  }

  function diskUsagePercent(space: DiskSpaceDto | undefined): number | null {
    if (!space || space.total_space <= 0) return null;
    const used = Math.max(0, space.total_space - space.free_space);
    return Math.min(100, Math.max(0, Math.round((used / space.total_space) * 100)));
  }

  function folderHealthIssue(folderPath: string): HealthItemDto | undefined {
    return health.find(
      (h) => h.source.toLowerCase().includes('rootfolder') && h.message.includes(folderPath),
    );
  }

  function openAdd(): void {
    newRootPath = '';
    rootError = '';
    addModalOpen = true;
  }

  function openInspect(folder: RootFolderDto): void {
    rootError = '';
    scanNotice = '';
    confirmingRemove = false;
    inspectTarget = folder;
  }

  async function submitNewRootFolder(): Promise<void> {
    rootError = validateFolderPath(newRootPath);
    if (rootError) return;
    addingRoot = true;
    try {
      await onAdd(newRootPath.trim());
      newRootPath = '';
      addModalOpen = false;
    } catch (err) {
      rootError = extractError(
        err,
        'Could not add root folder. Check directory permissions and ensure the path is not already registered.',
      );
    } finally {
      addingRoot = false;
    }
  }

  async function handleRemoveInspected(): Promise<void> {
    const target = inspectTarget;
    if (!target) return;
    rootError = '';
    scanNotice = '';
    removingRoot = true;
    try {
      await onRemove(target);
      confirmingRemove = false;
      inspectTarget = null;
    } catch (err) {
      confirmingRemove = false;
      rootError = extractError(
        err,
        `Could not remove "${target.path}". Reassign titles stored in this folder before removing it.`,
      );
    } finally {
      removingRoot = false;
    }
  }

  async function scanInspectedFolder(): Promise<void> {
    const target = inspectTarget;
    if (!target) return;
    scanningFolder = true;
    rootError = '';
    scanNotice = '';
    try {
      const res = await api.post<LibraryDiskScanResponse>('/api/library/scan', {
        kind: mediaScope,
        path: target.path,
      });
      scanNotice = `Scanned ${target.path}: ${res.files_adopted} files, ${res.subtitles_linked} subtitles adopted.`;
      toasts.success(scanNotice);
      await onScanComplete?.();
    } catch (err) {
      rootError = extractError(err, `Disk scan failed for "${target.path}".`);
    } finally {
      scanningFolder = false;
    }
  }
</script>

<div class="root-list arr-tile-grid" role="group" aria-label="Configured root folders">
  {#each folders as folder (folder.id)}
    {@const space = matchingDiskSpace(folder.path)}
    {@const freeBytes = folder.free_space ?? space?.free_space ?? null}
    {@const totalBytes = space?.total_space ?? null}
    {@const usedPct = diskUsagePercent(space)}
    {@const healthProblem = folderHealthIssue(folder.path)}
    {@const isLowSpace =
      (freeBytes !== null && freeBytes > 0 && freeBytes < LOW_SPACE_WARN_BYTES) ||
      (usedPct !== null && usedPct >= 90)}
    <button
      type="button"
      class="arr-tile"
      class:has-issue={Boolean(healthProblem)}
      onclick={() => openInspect(folder)}
    >
      <div class="tile-top">
        <div class="path-group">
          <span class="folder-icon"
            >{#if mediaScope === 'movie'}<Film size={18} aria-hidden="true" />{:else}<Tv
                size={18}
                aria-hidden="true"
              />{/if}</span
          >
          <strong class="tile-path" title={folder.path}>{folder.path}</strong>
        </div>
        {#if healthProblem}
          <Badge variant="danger" size="xs" text="Missing" />
        {:else if isLowSpace}
          <Badge variant="warning" size="xs" text="Low Space" />
        {:else}
          <Badge variant="success" size="xs" text="Ready" />
        {/if}
      </div>

      <div class="space-block">
        <div class="space-labels">
          <span>Free: <b>{formatQueueBytes(freeBytes)}</b></span>
          {#if totalBytes !== null && totalBytes > 0}
            <span>of {formatQueueBytes(totalBytes)} ({usedPct ?? 0}%)</span>
          {/if}
        </div>
        {#if usedPct !== null}
          <div
            class="space-bar"
            role="progressbar"
            aria-label={`Disk usage for ${folder.path}`}
            aria-valuenow={usedPct}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            <span class="space-bar-fill" class:warn={isLowSpace} style:width={`${usedPct}%`}></span>
          </div>
        {/if}
      </div>
    </button>
  {/each}

  <button
    type="button"
    class="arr-add-tile"
    aria-label={`Add ${mediaScope === 'movie' ? 'Movie' : 'TV Series'} root folder`}
    onclick={openAdd}
  >
    <span class="add-plus"><FolderPlus size={24} aria-hidden="true" /></span>
    <strong>Add Root Folder</strong>
    <span class="add-hint">
      e.g. {mediaScope === 'movie' ? '/media/movies' : '/media/tv'}
    </span>
  </button>
</div>

<!-- Add Root Folder Modal -->
<Modal
  open={addModalOpen}
  onClose={() => {
    if (!addingRoot) addModalOpen = false;
  }}
  maxWidth="540px"
  accent="var(--cui-primary)"
  ariaLabel="Add Root Folder"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><FolderPlus size={18} aria-hidden="true" /></span>
          <h3>Add {mediaScope === 'movie' ? 'Movie' : 'TV Series'} Root Folder</h3>
        </div>
        <p class="modal-sub">
          Enter the container path where finished media lives permanently for Jellyfin, Emby, or
          Plex.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close add root folder dialog"
        disabled={addingRoot}
        onclick={() => (addModalOpen = false)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <form
    class="modal-stack"
    onsubmit={(e) => {
      e.preventDefault();
      void submitNewRootFolder();
    }}
  >
    <label class="field-col" for="new-root-folder-input">
      <span class="field-caption">CONTAINER PATH</span>
      <input
        id="new-root-folder-input"
        class="cyber-input"
        type="text"
        bind:value={newRootPath}
        placeholder={mediaScope === 'movie' ? '/media/movies' : '/media/tv'}
        autocomplete="off"
        required
      />
    </label>

    <p class="helper-note">
      Mount downloads and media under one shared parent volume (e.g. <code>/data/downloads</code>
      and <code>/data/media</code>) for instant zero-copy hardlinks.
    </p>

    {#if rootError}
      <div class="inline-alert" role="alert">
        <TriangleAlert size={16} aria-hidden="true" />
        <span>{rootError}</span>
      </div>
    {/if}
  </form>

  {#snippet footer()}
    <div class="arr-modal-footer">
      <div class="footer-left"></div>
      <div class="footer-right">
        <Button
          variant="ghost"
          size="sm"
          disabled={addingRoot}
          onclick={() => (addModalOpen = false)}
        >
          Cancel
        </Button>
        <Button
          variant="primary"
          size="sm"
          loading={addingRoot}
          onclick={() => void submitNewRootFolder()}
          ><Plus size={16} aria-hidden="true" />
          ADD ROOT FOLDER
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<!-- Inspect / Manage Root Folder Modal -->
<Modal
  open={inspectTarget !== null}
  onClose={() => {
    if (!removingRoot && !scanningFolder) inspectTarget = null;
  }}
  maxWidth="560px"
  accent="var(--cui-primary)"
  ariaLabel={inspectTarget ? `Root Folder ${inspectTarget.path}` : 'Root Folder'}
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><FolderHeart size={18} aria-hidden="true" /></span>
          <h3>Root Folder Details</h3>
        </div>
        <p class="modal-sub">Inspect disk free space, verify health, or scan existing files.</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close root folder details"
        disabled={removingRoot || scanningFolder}
        onclick={() => (inspectTarget = null)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if inspectTarget}
    {@const space = matchingDiskSpace(inspectTarget.path)}
    {@const freeBytes = inspectTarget.free_space ?? space?.free_space ?? null}
    {@const totalBytes = space?.total_space ?? null}
    {@const usedBytes =
      totalBytes !== null && freeBytes !== null && totalBytes > 0
        ? Math.max(0, totalBytes - freeBytes)
        : null}
    {@const healthProblem = folderHealthIssue(inspectTarget.path)}
    <div class="modal-stack">
      <div class="inspect-box">
        <span class="field-caption">MOUNTED PATH</span>
        <code class="inspect-path">{inspectTarget.path}</code>
        <div class="inspect-metrics">
          <span>Free: <b>{formatQueueBytes(freeBytes)}</b></span>
          {#if totalBytes !== null && totalBytes > 0}
            <span>· Used: <b>{formatQueueBytes(usedBytes)}</b></span>
            <span>· Total: <b>{formatQueueBytes(totalBytes)}</b></span>
          {/if}
        </div>
      </div>

      {#if healthProblem}
        <div class="inline-alert" role="alert">
          <CircleAlert size={16} aria-hidden="true" />
          <span>{healthProblem.message}</span>
        </div>
      {/if}

      {#if rootError}
        <div class="inline-alert" role="alert">
          <TriangleAlert size={16} aria-hidden="true" />
          <span>{rootError}</span>
        </div>
      {:else if scanNotice}
        <div class="inline-ok" role="status">
          <CircleCheck size={16} aria-hidden="true" />
          <span>{scanNotice}</span>
        </div>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    <div class="arr-modal-footer">
      <div class="footer-left">
        {#if confirmingRemove}
          <Button
            variant="danger"
            size="sm"
            loading={removingRoot}
            disabled={scanningFolder}
            onclick={() => void handleRemoveInspected()}
            ><Trash2 size={16} aria-hidden="true" />
            Confirm Remove
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={removingRoot || scanningFolder}
            onclick={() => (confirmingRemove = false)}
          >
            Keep
          </Button>
        {:else}
          <Button
            variant="danger"
            size="sm"
            disabled={removingRoot || scanningFolder}
            onclick={() => (confirmingRemove = true)}
            ><Trash2 size={16} aria-hidden="true" />
            Remove Folder
          </Button>
        {/if}
      </div>
      <div class="footer-right">
        <Button
          variant="secondary"
          size="sm"
          loading={scanningFolder}
          disabled={removingRoot}
          onclick={() => void scanInspectedFolder()}
          ><Radar size={16} aria-hidden="true" />
          Scan Folder
        </Button>
        <Button
          variant="primary"
          size="sm"
          disabled={removingRoot || scanningFolder}
          onclick={() => (inspectTarget = null)}
        >
          Close
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .arr-tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 265px), 1fr));
    gap: var(--cui-space-sm);
  }

  .arr-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: stretch;
    gap: 0.65rem;
    min-height: 118px;
    padding: 0.85rem 1rem;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    color: inherit;
    text-align: start;
    cursor: pointer;
    min-width: 0;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-glass));
  }

  .arr-tile.has-issue {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 6%, var(--cui-glass));
  }

  .tile-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .path-group {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1;
  }

  .folder-icon {
    font-size: 1.05rem;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .tile-path {
    font-family: var(--cui-font-mono);
    font-size: 0.84rem;
    color: var(--cui-text-primary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .space-block {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .space-labels {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
  }

  .space-labels b {
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }

  .space-bar {
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    overflow: hidden;
  }

  .space-bar-fill {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, var(--cui-primary), var(--cui-secondary));
  }

  .space-bar-fill.warn {
    background: var(--cui-gold);
  }

  .arr-add-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 118px;
    padding: var(--cui-space-md);
    border-radius: var(--cui-radius-md);
    border: 1px dashed color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-2) 55%, transparent);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-add-tile:hover {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
  }

  .add-plus {
    font-size: 1.5rem;
    color: var(--cui-primary);
  }

  .arr-add-tile strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .add-hint {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
  }

  /* ── Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-title-line {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }

  .modal-title-line h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .modal-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .field-col {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .field-caption {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .cyber-input {
    min-height: var(--cui-touch-min);
    padding: 0 0.8rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .helper-note {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .helper-note code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .inspect-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-surface, 10px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .inspect-path {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .inspect-metrics {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .inspect-metrics b {
    color: var(--cui-primary);
  }

  .inline-alert {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, transparent);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .inline-alert :global(svg) {
    color: var(--cui-danger);
  }

  .inline-ok {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, transparent);
    font-size: var(--cui-text-xs);
    color: var(--cui-secondary);
  }

  .arr-modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    width: 100%;
  }

  .footer-left,
  .footer-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  @media (prefers-reduced-motion: reduce) {
    .arr-tile,
    .arr-add-tile {
      transition: none;
    }
  }
</style>
