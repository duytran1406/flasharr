<script lang="ts">
  import {
    Bookmark,
    Captions,
    CornerDownRight,
    Eye,
    FilePenLine,
    Files,
    FolderInput,
    FolderOpen,
    History,
    TextSearch,
    ListPlus,
    Pencil,
    Play,
    Radar,
    RefreshCw,
    Search,
    SlidersHorizontal,
    Trash2,
  } from 'lucide-svelte';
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
    class="title-deck"
    data-testid="title-management-deck"
    aria-label="{title} command panels and library status"
  >
    {#if inLibrary && controller.titleId !== null}
      <div class="command-grid" role="group" aria-label="{title} operations">
        <!-- Panel 1: Search & Monitoring -->
        <div class="cmd-panel glass-panel" role="group" aria-label="Refresh and search">
          <div class="cmd-panel-head">
            <h2>
              <Radar size={18} aria-hidden="true" />
              Search &amp; Scan
            </h2>
            <button
              type="button"
              class="monitor-btn"
              class:is-on={controller.monitored}
              aria-pressed={controller.monitored}
              disabled={controller.togglingMonitor}
              title={controller.monitored ? 'Stop monitoring this title' : 'Monitor this title'}
              onclick={handleToggleMonitored}
            >
              <Bookmark
                size={18}
                fill={controller.monitored ? 'currentColor' : 'none'}
                aria-hidden="true"
              />
              <span>{controller.monitored ? 'Monitored' : 'Unmonitored'}</span>
            </button>
          </div>

          <div class="cmd-actions">
            {#if onChooseRelease}
              <button
                type="button"
                class="cmd-btn is-primary is-span-2"
                title="Interactive Search — compare releases, Debrid cache, and profile scores"
                onclick={() => onChooseRelease()}
              >
                <TextSearch size={16} aria-hidden="true" />
                <span>Interactive Search</span>
              </button>
            {/if}
            <button
              type="button"
              class="cmd-btn"
              disabled={controller.searching}
              title={isSeries
                ? 'Search indexers automatically for all monitored missing episodes'
                : 'Search indexers automatically and grab the best release'}
              onclick={() => controller.autoSearch()}
            >
              <Search size={16} aria-hidden="true" />
              <span
                >{controller.searching
                  ? 'Searching…'
                  : isSeries
                    ? 'Search Monitored'
                    : 'Auto Search'}</span
              >
            </button>
            <button
              type="button"
              class="cmd-btn"
              disabled={controller.refreshing}
              title="Refresh metadata and rescan disk folder"
              onclick={runQuickRefresh}
            >
              <RefreshCw size={16} aria-hidden="true" />
              <span>{controller.refreshing ? 'Refreshing…' : 'Refresh & Scan'}</span>
            </button>
          </div>
        </div>

        <!-- Panel 2: Files & Storage -->
        <div class="cmd-panel glass-panel" role="group" aria-label="Files and rename">
          <div class="cmd-panel-head">
            <h2>
              <FolderOpen size={18} aria-hidden="true" />
              Files &amp; Storage
            </h2>
            <div class="cmd-head-badges">
              {#if isSeries && episodeProgress && episodeProgress.total > 0}
                <Badge
                  variant={episodeProgress.acquired >= episodeProgress.total
                    ? 'success'
                    : controller.monitored
                      ? 'warning'
                      : 'default'}
                  size="xs"
                >
                  {episodeProgress.acquired}/{episodeProgress.total} Ep
                </Badge>
              {:else if hasAnyFile}
                <Badge variant={controller.cutoffMet ? 'success' : 'primary'} size="xs">
                  {controller.cutoffMet ? 'Cutoff Met' : 'Upgradeable'}
                </Badge>
              {:else}
                <Badge variant={controller.monitored ? 'warning' : 'default'} size="xs">
                  Missing
                </Badge>
              {/if}
              {#if sizeBytes > 0}
                <span class="size-tag">{formatDiskSize(sizeBytes)}</span>
              {/if}
            </div>
          </div>

          <div class="cmd-actions">
            <button type="button" class="cmd-btn" onclick={() => openFiles('files')}>
              <Files size={16} aria-hidden="true" />
              <span>Manage Files</span>
              {#if fileCount > 0}
                <span class="cmd-count">{fileCount}</span>
              {/if}
            </button>
            <button type="button" class="cmd-btn" onclick={() => openFiles('import')}>
              <FolderInput size={16} aria-hidden="true" />
              <span>Manual Import</span>
            </button>
            <button
              type="button"
              class="cmd-btn is-span-2"
              class:is-accent={renameCount > 0}
              onclick={() => (renameModalOpen = true)}
            >
              <FilePenLine size={16} aria-hidden="true" />
              <span>Preview Rename</span>
              {#if renameCount > 0}
                <span class="cmd-count is-warn">{renameCount}</span>
              {/if}
            </button>
          </div>

          {#if displayPath}
            <div class="cmd-path" title={displayPath}>
              <CornerDownRight size={16} aria-hidden="true" />
              <span>{displayPath}</span>
            </div>
          {/if}
        </div>

        <!-- Panel 3: Library Controls -->
        <div class="cmd-panel glass-panel" role="group" aria-label="History, edit and delete">
          <div class="cmd-panel-head">
            <h2>
              <SlidersHorizontal size={18} aria-hidden="true" />
              Library
            </h2>
            {#if controller.activeProfileName}
              <span class="profile">{controller.activeProfileName}</span>
            {/if}
          </div>

          <div class="cmd-actions">
            <button type="button" class="cmd-btn" onclick={() => (activityModalOpen = true)}>
              <History size={16} aria-hidden="true" />
              <span>History</span>
              {#if activityCount > 0}
                <span class="cmd-count">{activityCount}</span>
              {/if}
            </button>
            <button type="button" class="cmd-btn" onclick={() => (editModalOpen = true)}>
              <Pencil size={16} aria-hidden="true" />
              <span>Edit</span>
            </button>
            {#if onOpenMonitorSeasons}
              <button type="button" class="cmd-btn" onclick={onOpenMonitorSeasons}>
                <Eye size={20} aria-hidden="true" />
                <span>Monitor Seasons</span>
              </button>
            {/if}
            <button
              type="button"
              class="cmd-btn is-danger"
              class:is-span-2={!onOpenMonitorSeasons}
              disabled={controller.removing}
              aria-label="Delete {title} from library"
              onclick={() => (removeModalOpen = true)}
            >
              <Trash2 size={16} aria-hidden="true" />
              <span>Delete</span>
            </button>
          </div>
        </div>
      </div>
    {:else}
      <div
        class="discovery-grid action-panel glass-panel"
        role="group"
        aria-label="{title} discovery actions"
      >
        {#if canAddToLibrary}
          <button type="button" class="cmd-btn is-primary" onclick={() => (addModalOpen = true)}>
            <ListPlus size={18} aria-hidden="true" /> Add to Library
          </button>
        {/if}
        {#if onChooseRelease}
          <button
            type="button"
            class="cmd-btn"
            aria-label="Smart Search (Interactive Search)"
            class:is-primary={!canAddToLibrary}
            onclick={() => onChooseRelease()}
          >
            <TextSearch size={18} aria-hidden="true" /> Smart Search
          </button>
        {/if}
        {#if onWatchTrailer}
          <button type="button" class="cmd-btn" onclick={onWatchTrailer}>
            <Play size={18} aria-hidden="true" /> Watch Trailer
          </button>
        {/if}
        {#if onOpenSubtitles}
          <button type="button" class="cmd-btn" onclick={onOpenSubtitles}>
            <Captions size={18} aria-hidden="true" /> Subtitles (VI/EN)
          </button>
        {/if}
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
    container-type: inline-size;
    width: 100%;
    margin-bottom: 1.5rem;
  }
  .command-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }
  .cmd-panel {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
  }
  .cmd-panel-head,
  .cmd-head-badges,
  h2,
  .cmd-path {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .cmd-panel-head {
    justify-content: space-between;
    flex-wrap: wrap;
    min-height: var(--cui-touch-min);
  }
  h2 {
    margin: 0;
    font: 800 var(--cui-text-xs)/1.25 var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.1em;
    color: var(--cui-text-primary);
  }
  h2 :global(svg) {
    color: var(--cui-primary);
  }
  .cmd-head-badges {
    flex-wrap: wrap;
  }
  .size-tag,
  .cmd-count,
  .cmd-path,
  .profile {
    font: 500 var(--cui-text-xs)/1.5 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }
  .cmd-path {
    align-items: flex-start;
  }
  .cmd-count {
    color: var(--cui-primary);
  }
  .is-warn,
  .cmd-btn.is-accent {
    color: var(--cui-gold);
  }
  .cmd-actions,
  .discovery-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }
  .discovery-grid {
    grid-template-columns: minmax(0, 1fr);
    padding: 1.25rem;
  }
  .action-panel::before {
    inset: 0 auto 0 0;
    width: 4px;
    height: auto;
    background: var(--cui-primary);
    box-shadow: 0 0 15px var(--cui-primary);
  }
  .is-span-2 {
    grid-column: 1 / -1;
  }
  .cmd-btn,
  .monitor-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.375rem;
    min-width: 0;
    min-height: var(--cui-touch-min);
    padding: 0.375rem 0.5rem;
    border: 1px solid color-mix(in srgb, var(--cui-text-secondary) 26%, transparent);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-3);
    color: var(--cui-text-primary);
    font: 600 var(--cui-text-sm)/1.35 var(--cui-font-body);
    cursor: pointer;
    overflow-wrap: anywhere;
  }
  .title-deck :global(svg) {
    flex-shrink: 0;
  }
  .monitor-btn {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .monitor-btn.is-on {
    color: var(--cui-secondary);
  }
  .cmd-btn.is-primary {
    background: var(--cui-primary);
    border-color: var(--cui-primary);
    color: var(--cui-surface-0);
  }
  .cmd-btn.is-danger {
    color: var(--cui-danger);
  }
  button:disabled {
    opacity: 0.6;
    cursor: not-allowed;
  }
  button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  @media (hover: hover) and (pointer: fine) {
    button:hover:enabled {
      border-color: var(--cui-primary);
      background: var(--cui-surface-active);
    }
    .cmd-btn.is-primary:hover {
      background: color-mix(in srgb, var(--cui-primary) 80%, var(--cui-text-primary));
    }
    .cmd-btn.is-danger:hover {
      border-color: currentColor;
      background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
    }
  }
  @media (max-width: 1024px) {
    .discovery-grid {
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 13rem), 1fr));
      padding: 0.75rem;
    }
  }
  @container (max-width: 65rem) {
    .command-grid {
      grid-template-columns: minmax(0, 1fr);
    }
    .cmd-panel {
      gap: var(--cui-space-xs);
      padding: var(--cui-space-sm);
    }
    .cmd-actions {
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 10.5rem), 1fr));
    }
    .is-span-2 {
      grid-column: auto;
    }
  }
  @container (max-width: 35rem) {
    .cmd-actions {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .is-span-2 {
      grid-column: 1 / -1;
    }
    .cmd-btn {
      font-size: var(--cui-text-xs);
    }
  }
  @container (max-width: 20rem) {
    .cmd-actions {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
