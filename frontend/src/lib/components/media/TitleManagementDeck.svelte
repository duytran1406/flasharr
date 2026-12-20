<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Badge } from '@media-set/core-ui';
  import { formatDiskSize } from '$lib/stores/arr';
  import RemoveTitleDialog from './RemoveTitleDialog.svelte';
  import TitleActivityModal from './TitleActivityModal.svelte';
  import TitleAddModal from './TitleAddModal.svelte';
  import TitleEditModal from './TitleEditModal.svelte';
  import TitleFilesModal from './TitleFilesModal.svelte';
  import TitleRenameModal from './TitleRenameModal.svelte';
  import type { FilesModalMode } from './TitleFilesPanel.svelte';
  import type { LibraryTitleController } from './libraryTitleController.svelte';

  interface EpisodeProgressSummary {
    acquired: number;
    total: number;
  }

  interface Props {
    controller: LibraryTitleController;
    inLibrary: boolean;
    loading?: boolean;
    title: string;
    tmdbId?: number | null;
    tvdbId?: number | null;
    seasons?: number[];
    episodeProgress?: EpisodeProgressSummary | null;
    renameModalOpen?: boolean;
    filesModalOpen?: boolean;
    filesModalMode?: FilesModalMode;
    activityModalOpen?: boolean;
    editModalOpen?: boolean;
    addModalOpen?: boolean;
    removeModalOpen?: boolean;
    overview?: Snippet;
    onChooseRelease?: (target?: { season?: number; episode?: number }) => void;
    onWatchTrailer?: () => void;
    onOpenSubtitles?: () => void;
    onOpenMonitorSeasons?: () => void;
    onLibraryAdded?: (libraryId: number | null) => void | Promise<void>;
    onRemoved?: () => void;
    onFilesChanged?: () => void;
  }

  let {
    controller,
    inLibrary,
    loading = false,
    title,
    tmdbId = null,
    tvdbId = null,
    seasons = [],
    episodeProgress = null,
    renameModalOpen = $bindable(false),
    filesModalOpen = $bindable(false),
    filesModalMode = $bindable<FilesModalMode>('files'),
    activityModalOpen = $bindable(false),
    editModalOpen = $bindable(false),
    addModalOpen = $bindable(false),
    removeModalOpen = $bindable(false),
    overview,
    onChooseRelease,
    onWatchTrailer,
    onOpenSubtitles,
    onOpenMonitorSeasons,
    onLibraryAdded,
    onRemoved,
    onFilesChanged,
  }: Props = $props();

  const isSeries = $derived(controller.kind === 'series');
  const fileCount = $derived(controller.files.length);
  const hasAnyFile = $derived(controller.hasFile || fileCount > 0);
  const renameCount = $derived(controller.filesNeedingRenameCount);
  const heldCount = $derived(controller.wanted.filter((w) => w.state === 'held').length);
  const activityCount = $derived(
    controller.history.length + controller.blocklist.length + heldCount,
  );
  const sizeBytes = $derived(
    controller.sizeOnDisk ?? controller.files.reduce((sum, f) => sum + (f.size_bytes || 0), 0),
  );
  const displayPath = $derived(controller.titlePath ?? controller.rootFolderPath);
  const canAddToLibrary = $derived(
    Boolean(onLibraryAdded) && (isSeries ? Boolean(tvdbId || tmdbId) : Boolean(tmdbId)),
  );

  function openFiles(mode: FilesModalMode = 'files') {
    filesModalMode = mode;
    filesModalOpen = true;
  }

  async function runQuickRefresh() {
    await controller.refresh();
    onFilesChanged?.();
  }

  async function handleToggleMonitored() {
    await controller.toggleMonitored();
    onFilesChanged?.();
  }

  async function confirmRemove(options: { deleteFiles: boolean; addExclusion: boolean }) {
    if (await controller.remove(options)) {
      removeModalOpen = false;
      onRemoved?.();
    }
  }
</script>

{#if !loading}
  <section
    class="title-deck glass-panel"
    data-testid="title-management-deck"
    aria-label="{title} toolbar and library status"
  >
    <div class="cmd-halftone" aria-hidden="true"></div>

    {#if inLibrary && controller.titleId !== null}
      <!-- Sonarr v4 / Radarr v5 Top Operational Toolbar (3 clear functional clusters on 1 row on desktop) -->
      <div class="action-clusters" role="toolbar" aria-label="{title} operations">
        <div class="action-cluster" role="group" aria-label="Refresh and search">
          <div class="cluster-btns">
            <button
              type="button"
              class="tb-btn"
              disabled={controller.refreshing}
              title="Refresh metadata and rescan disk folder"
              onclick={runQuickRefresh}
            >
              <span
                class="material-icons"
                class:is-spin={controller.refreshing}
                aria-hidden="true">sync</span
              >
              <span>Refresh &amp; Scan</span>
            </button>
            <button
              type="button"
              class="tb-btn is-primary"
              disabled={controller.searching}
              title={isSeries
                ? 'Search indexers automatically for all monitored missing episodes'
                : 'Search indexers automatically and grab the best release'}
              onclick={() => controller.autoSearch()}
            >
              <span class="material-icons" aria-hidden="true">search</span>
              <span>{isSeries ? 'Search Monitored' : 'Search Movie'}</span>
            </button>
            {#if onChooseRelease}
              <button
                type="button"
                class="tb-btn is-secondary"
                title="Interactive Search — compare releases and custom-format scores"
                onclick={() => onChooseRelease()}
              >
                <span class="material-icons" aria-hidden="true">manage_search</span>
                <span>Interactive Search</span>
              </button>
            {/if}
          </div>
        </div>

        <div class="action-cluster" role="group" aria-label="Files and rename">
          <div class="cluster-btns">
            <button
              type="button"
              class="tb-btn"
              class:is-accent={renameCount > 0}
              onclick={() => (renameModalOpen = true)}
            >
              <span class="material-icons" aria-hidden="true">drive_file_rename_outline</span>
              <span>Preview Rename</span>
              {#if renameCount > 0}
                <span class="tb-count is-warn">{renameCount}</span>
              {/if}
            </button>
            <button type="button" class="tb-btn" onclick={() => openFiles('files')}>
              <span class="material-icons" aria-hidden="true">folder_special</span>
              <span>Manage Files</span>
              {#if fileCount > 0}
                <span class="tb-count">{fileCount}</span>
              {/if}
            </button>
            <button type="button" class="tb-btn" onclick={() => openFiles('import')}>
              <span class="material-icons" aria-hidden="true">drive_folder_upload</span>
              <span>Manual Import</span>
            </button>
          </div>
        </div>

        <div class="action-cluster cluster-end" role="group" aria-label="History, edit and delete">
          <div class="cluster-btns">
            <button
              type="button"
              class="tb-btn"
              onclick={() => (activityModalOpen = true)}
            >
              <span class="material-icons" aria-hidden="true">history</span>
              <span>History</span>
              {#if activityCount > 0}
                <span class="tb-count">{activityCount}</span>
              {/if}
            </button>
            {#if onOpenMonitorSeasons}
              <button type="button" class="tb-btn" onclick={onOpenMonitorSeasons}>
                <span class="material-icons" aria-hidden="true">visibility</span>
                <span>Monitor</span>
              </button>
            {/if}
            <button type="button" class="tb-btn" onclick={() => (editModalOpen = true)}>
              <span class="material-icons" aria-hidden="true">tune</span>
              <span>Edit</span>
            </button>
            <button
              type="button"
              class="tb-btn is-danger"
              disabled={controller.removing}
              aria-label="Delete {title} from library"
              onclick={() => (removeModalOpen = true)}
            >
              <span class="material-icons" aria-hidden="true">delete_outline</span>
              <span>Delete</span>
            </button>
          </div>
        </div>
      </div>

      <!-- Concise Sonarr/Radarr Metadata & Bookmark Status Strip -->
      <div class="status-summary-strip">
        <button
          type="button"
          class="bookmark-pill"
          class:is-on={controller.monitored}
          aria-pressed={controller.monitored}
          disabled={controller.togglingMonitor}
          title={controller.monitored
            ? 'Monitored (Auto-Grab On) — click to pause'
            : 'Unmonitored (Paused) — click to monitor'}
          onclick={handleToggleMonitored}
        >
          <span class="material-icons" aria-hidden="true">
            {controller.monitored ? 'bookmark' : 'bookmark_border'}
          </span>
          <span>{controller.monitored ? 'Monitored' : 'Unmonitored'}</span>
        </button>

        {#if displayPath}
          <span class="meta-chip path-chip" title={displayPath}>
            <span class="material-icons" aria-hidden="true">folder_open</span>
            <span class="path-text">{displayPath}</span>
          </span>
        {/if}

        {#if controller.activeProfileName}
          <Badge variant="quality" size="xs">{controller.activeProfileName}</Badge>
        {/if}

        {#if isSeries && episodeProgress && episodeProgress.total > 0}
          <Badge
            variant={episodeProgress.acquired >= episodeProgress.total
              ? 'success'
              : controller.monitored
                ? 'warning'
                : 'default'}
            size="xs"
          >
            {episodeProgress.acquired} / {episodeProgress.total} Episodes
          </Badge>
        {:else if hasAnyFile}
          <Badge variant={controller.cutoffMet ? 'success' : 'primary'} size="xs">
            {controller.cutoffMet ? 'On Disk · Cutoff Met' : 'On Disk · Upgrade Wanted'}
          </Badge>
        {:else}
          <Badge variant={controller.monitored ? 'warning' : 'default'} size="xs">Missing</Badge>
        {/if}

        {#if sizeBytes > 0}
          <span class="meta-chip">{formatDiskSize(sizeBytes)}</span>
        {/if}
      </div>
    {:else}
      <!-- HolyArrs Streaming-Style Discovery Toolbar when not yet in library -->
      <div class="action-clusters" role="toolbar" aria-label="{title} discovery actions">
        {#if canAddToLibrary}
          <div class="action-cluster" role="group" aria-label="Library">
            <div class="cluster-btns">
              <button
                type="button"
                class="tb-btn is-primary"
                onclick={() => (addModalOpen = true)}
              >
                <span class="material-icons" aria-hidden="true">library_add</span>
                <span>+ Add to Library</span>
              </button>
            </div>
          </div>
        {/if}

        <div class="action-cluster" role="group" aria-label="Search and preview">
          <div class="cluster-btns">
            {#if onChooseRelease}
              <button
                type="button"
                class="tb-btn"
                class:is-secondary={canAddToLibrary}
                class:is-primary={!canAddToLibrary}
                onclick={() => onChooseRelease()}
              >
                <span class="material-icons" aria-hidden="true">manage_search</span>
                <span>Interactive Search</span>
              </button>
            {/if}
            {#if onWatchTrailer}
              <button type="button" class="tb-btn" onclick={onWatchTrailer}>
                <span class="material-icons" aria-hidden="true">smart_display</span>
                <span>Watch Trailer</span>
              </button>
            {/if}
            {#if onOpenSubtitles}
              <button type="button" class="tb-btn" onclick={onOpenSubtitles}>
                <span class="material-icons" aria-hidden="true">subtitles</span>
                <span>Subtitles (VI/EN)</span>
              </button>
            {/if}
          </div>
        </div>
      </div>
    {/if}
  </section>
{/if}

{#if overview}
  {@render overview()}
{/if}

{#if inLibrary && controller.titleId !== null}
  <TitleRenameModal
    open={renameModalOpen}
    {controller}
    {title}
    onClose={() => (renameModalOpen = false)}
    {onFilesChanged}
  />

  <TitleFilesModal
    open={filesModalOpen}
    initialMode={filesModalMode}
    {controller}
    {title}
    {tmdbId}
    onClose={() => (filesModalOpen = false)}
    {onChooseRelease}
    {onFilesChanged}
  />

  <TitleActivityModal
    open={activityModalOpen}
    {controller}
    {title}
    onClose={() => (activityModalOpen = false)}
    onChanged={onFilesChanged}
  />

  <TitleEditModal
    open={editModalOpen}
    {controller}
    {title}
    {seasons}
    onClose={() => (editModalOpen = false)}
    onRequestDelete={() => (removeModalOpen = true)}
    {onFilesChanged}
  />

  <RemoveTitleDialog
    open={removeModalOpen}
    kind={controller.kind}
    {title}
    sizeOnDisk={sizeBytes > 0 ? sizeBytes : null}
    busy={controller.removing}
    onCancel={() => (removeModalOpen = false)}
    onConfirm={confirmRemove}
  />
{:else if onLibraryAdded}
  <TitleAddModal
    open={addModalOpen}
    kind={controller.kind}
    {title}
    {tmdbId}
    {tvdbId}
    onClose={() => (addModalOpen = false)}
    onAdded={onLibraryAdded}
  />
{/if}

<style>
  .title-deck {
    position: relative;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin-bottom: 1.25rem;
    padding: 0.55rem 0.55rem;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-glass));
  }
  .cmd-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }
  .action-clusters {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem 0.3rem;
  }
  .action-cluster {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .cluster-end {
    margin-inline-start: auto;
  }
  .cluster-btns {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 1px;
    padding: 2px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 45%, var(--cui-surface-2));
  }
  .tb-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.22rem;
    min-height: 31px;
    padding: 0 0.37rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: 0.72rem;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .tb-btn .material-icons {
    font-size: 15px;
    color: var(--cui-text-secondary);
    flex-shrink: 0;
  }
  .tb-btn .material-icons.is-spin {
    animation: tb-spin 1s linear infinite;
  }
  @keyframes tb-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .tb-btn:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  @media (hover: hover) {
    .tb-btn:hover:not(:disabled) {
      background: var(--cui-surface-hover);
      border-color: var(--cui-glass-border);
      color: var(--cui-primary);
    }
    .tb-btn:hover:not(:disabled) .material-icons {
      color: var(--cui-primary);
    }
  }
  .tb-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .tb-btn.is-primary {
    background: var(--cui-primary);
    border-color: var(--cui-primary);
    color: var(--cui-surface-0);
    font-weight: 700;
  }
  .tb-btn.is-primary .material-icons {
    color: var(--cui-surface-0);
  }
  @media (hover: hover) {
    .tb-btn.is-primary:hover:not(:disabled) {
      background: color-mix(in srgb, var(--cui-primary) 86%, var(--cui-text-primary));
      border-color: var(--cui-primary);
      color: var(--cui-surface-0);
    }
    .tb-btn.is-primary:hover:not(:disabled) .material-icons {
      color: var(--cui-surface-0);
    }
  }
  .tb-btn.is-secondary {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    color: var(--cui-primary);
  }
  .tb-btn.is-secondary .material-icons {
    color: var(--cui-primary);
  }
  .tb-btn.is-accent {
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-gold) 38%, var(--cui-glass-border));
    color: var(--cui-gold);
  }
  .tb-btn.is-accent .material-icons {
    color: var(--cui-gold);
  }
  .tb-btn.is-danger {
    color: var(--cui-danger);
  }
  .tb-btn.is-danger .material-icons {
    color: var(--cui-danger);
  }
  @media (hover: hover) {
    .tb-btn.is-danger:hover:not(:disabled) {
      background: color-mix(in srgb, var(--cui-danger) 14%, var(--cui-surface-2));
      border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
      color: var(--cui-danger);
    }
    .tb-btn.is-danger:hover:not(:disabled) .material-icons {
      color: var(--cui-danger);
    }
  }
  .tb-count {
    padding: 0 6px;
    min-height: 17px;
    display: inline-flex;
    align-items: center;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .tb-count.is-warn {
    border-color: color-mix(in srgb, var(--cui-gold) 45%, transparent);
    background: color-mix(in srgb, var(--cui-gold) 16%, var(--cui-surface-1));
    color: var(--cui-gold);
  }
  .status-summary-strip {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.55rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--cui-glass-border);
    min-width: 0;
  }
  .bookmark-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    min-height: 26px;
    padding: 0.15rem 0.6rem;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    cursor: pointer;
    flex-shrink: 0;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .bookmark-pill:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .bookmark-pill .material-icons {
    font-size: 15px;
  }
  .bookmark-pill.is-on {
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 14%, var(--cui-surface-2));
    color: var(--cui-secondary);
  }
  @media (hover: hover) {
    .bookmark-pill:hover:not(:disabled) {
      border-color: var(--cui-primary);
    }
  }
  .meta-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    min-height: 24px;
    padding: 0.15rem 0.55rem;
    border-radius: var(--cui-radius-control, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.69rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
  }
  .path-chip {
    max-width: min(380px, 100%);
    min-width: 0;
  }
  .path-chip .material-icons {
    font-size: 14px;
    color: var(--cui-primary);
    flex-shrink: 0;
  }
  .path-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  @media (max-width: 1080px) {
    .cluster-end {
      margin-inline-start: 0;
    }
  }
  @media (max-width: 768px) {
    .title-deck {
      padding: 0.6rem 0.75rem;
      margin-bottom: 1rem;
    }
    .tb-btn {
      min-height: 36px;
    }
    .path-chip {
      width: 100%;
      max-width: 100%;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .tb-btn,
    .bookmark-pill,
    .tb-btn .material-icons.is-spin {
      transition: none;
      animation: none;
    }
  }
</style>
