<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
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
    Library,
    TextSearch,
    Pencil,
    Radar,
    RefreshCw,
    Search,
    SlidersHorizontal,
    Trash2,
  } from 'lucide-svelte';
  import type { Snippet } from 'svelte';
  import { Badge, Button, Disclosure } from '@media-set/core-ui';
  import { formatDiskSize } from '$lib/stores/arr';
  import RemoveTitleDialog from './RemoveTitleDialog.svelte';
  import TitleActivityModal from './TitleActivityModal.svelte';
  import LibraryAddModal from '../library/LibraryAddModal.svelte';
  import LibraryEditModal from '../library/LibraryEditModal.svelte';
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
    onOpenSubtitles,
    onOpenMonitorSeasons,
    onLibraryAdded,
    onRemoved,
    onFilesChanged,
  }: Props = $props();

  const isSeries = $derived(controller.kind === 'series');
  const deckId = $props.id();
  let openPanels = $state({
    search: true,
    files: true,
    library: true,
  });

  function togglePanel(key: keyof typeof openPanels) {
    openPanels[key] = !openPanels[key];
  }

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
      <div
        class="command-grid glass-panel u044-group"
        data-disclosure-group
        role="group"
        aria-label="{title} operations"
      >
        <!-- Panel 1: Search & Monitoring -->
        <section
          class="cmd-panel"
          class:is-open={openPanels.search}
          role="group"
          aria-label="Refresh and search"
        >
          <Disclosure
            id="{deckId}-search"
            open={openPanels.search}
            onToggle={() => togglePanel('search')}
          >
            {#snippet trigger()}
              <div class="cmd-trigger-row">
                <span class="cmd-heading">
                  <Radar size={16} aria-hidden="true" />
                  <span>Search and scan</span>
                </span>
                <Badge variant={controller.monitored ? 'success' : 'default'} size="xs">
                  {controller.monitored ? 'Monitored' : 'Unmonitored'}
                </Badge>
              </div>
            {/snippet}

            <div class="cmd-body">
              <div class="cmd-actions">
                {#if onChooseRelease}
                  <button
                    type="button"
                    class="cui-button is-span-2"
                    data-variant="primary"
                    title="Interactive search — compare releases, Debrid cache, and profile scores"
                    onclick={() => onChooseRelease()}
                  >
                    <TextSearch size={16} aria-hidden="true" />
                    <span>Interactive search</span>
                  </button>
                {/if}
                <button
                  type="button"
                  class="cui-button"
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
                        ? 'Search monitored'
                        : 'Auto search'}</span
                  >
                </button>
                <button
                  type="button"
                  class="cui-button"
                  disabled={controller.refreshing}
                  title="Refresh metadata and rescan disk folder"
                  onclick={runQuickRefresh}
                >
                  <RefreshCw size={16} aria-hidden="true" />
                  <span>{controller.refreshing ? 'Refreshing…' : 'Refresh and scan'}</span>
                </button>
                <button
                  type="button"
                  class="cui-button monitor-btn is-span-2"
                  class:is-on={controller.monitored}
                  aria-pressed={controller.monitored}
                  aria-disabled={controller.togglingMonitor}
                  title={controller.monitored
                    ? 'Stop monitoring this title'
                    : 'Monitor this title'}
                  onclick={() => !controller.togglingMonitor && handleToggleMonitored()}
                >
                  <Bookmark
                    size={16}
                    fill={controller.monitored ? 'currentColor' : 'none'}
                    aria-hidden="true"
                  />
                  <span>{controller.monitored ? 'Monitored' : 'Unmonitored'}</span>
                </button>
              </div>
            </div>
          </Disclosure>
        </section>

        <!-- Panel 2: Files & Storage -->
        <section
          class="cmd-panel"
          class:is-open={openPanels.files}
          role="group"
          aria-label="Files and rename"
        >
          <Disclosure
            id="{deckId}-files"
            open={openPanels.files}
            onToggle={() => togglePanel('files')}
          >
            {#snippet trigger()}
              <div class="cmd-trigger-row">
                <span class="cmd-heading">
                  <FolderOpen size={16} aria-hidden="true" />
                  <span>Files and storage</span>
                </span>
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
                    {controller.cutoffMet ? 'Cutoff met' : 'Upgradeable'}
                  </Badge>
                {:else}
                  <Badge variant={controller.monitored ? 'warning' : 'default'} size="xs">
                    Missing
                  </Badge>
                {/if}
              </div>
            {/snippet}

            <div class="cmd-body">
              <div class="cmd-actions">
                <button type="button" class="cui-button" onclick={() => openFiles('files')}>
                  <Files size={16} aria-hidden="true" />
                  <span>Manage files</span>
                  {#if fileCount > 0}
                    <span class="cmd-count">{fileCount}</span>
                  {/if}
                </button>
                <button type="button" class="cui-button" onclick={() => openFiles('import')}>
                  <FolderInput size={16} aria-hidden="true" />
                  <span>Manual import</span>
                </button>
                <button
                  type="button"
                  class="cui-button is-span-2"
                  class:is-accent={renameCount > 0}
                  onclick={() => (renameModalOpen = true)}
                >
                  <FilePenLine size={16} aria-hidden="true" />
                  <span>Preview rename</span>
                  {#if renameCount > 0}
                    <span class="cmd-count is-warn">{renameCount}</span>
                  {/if}
                </button>
              </div>

              {#if sizeBytes > 0 || displayPath}
                <div class="cmd-storage-meta">
                  {#if sizeBytes > 0}
                    <div class="size-tag">{formatDiskSize(sizeBytes)}</div>
                  {/if}
                  {#if displayPath}
                    <div class="cmd-path" title={displayPath}>
                      <CornerDownRight size={14} aria-hidden="true" />
                      <span>{displayPath}</span>
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
          </Disclosure>
        </section>

        <!-- Panel 3: Library Controls -->
        <section
          class="cmd-panel"
          class:is-open={openPanels.library}
          role="group"
          aria-label="History, edit and delete"
        >
          <Disclosure
            id="{deckId}-library"
            open={openPanels.library}
            onToggle={() => togglePanel('library')}
          >
            {#snippet trigger()}
              <div class="cmd-trigger-row">
                <span class="cmd-heading">
                  <SlidersHorizontal size={16} aria-hidden="true" />
                  <span>Library</span>
                </span>
                {#if controller.activeProfileName}
                  <span class="profile" title={controller.activeProfileName}>
                    {controller.activeProfileName}
                  </span>
                {/if}
              </div>
            {/snippet}

            <div class="cmd-body">
              <div class="cmd-actions">
                <button
                  type="button"
                  class="cui-button"
                  onclick={() => (activityModalOpen = true)}
                >
                  <History size={16} aria-hidden="true" />
                  <span>History</span>
                  {#if activityCount > 0}
                    <span class="cmd-count">{activityCount}</span>
                  {/if}
                </button>
                <button type="button" class="cui-button" onclick={() => (editModalOpen = true)}>
                  <Pencil size={16} aria-hidden="true" />
                  <span>Edit</span>
                </button>
                {#if onOpenMonitorSeasons}
                  <button type="button" class="cui-button" onclick={onOpenMonitorSeasons}>
                    <Eye size={16} aria-hidden="true" />
                    <span>Monitor seasons</span>
                  </button>
                {/if}
                <button
                  type="button"
                  class="cui-button"
                  data-variant="danger"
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
          </Disclosure>
        </section>
      </div>
    {:else}
      <div
        class="discovery-grid action-panel glass-panel"
        role="group"
        aria-label="{title} discovery actions"
      >
        <div class="library-status-row">
          <Badge tone="neutral" size="sm">
            <Library size={13} aria-hidden="true" /> Not in Library
          </Badge>
        </div>
        {#if onChooseRelease}
          <Button
            size="md"
            width="100%"
            aria-label="Smart Search (Interactive Search)"
            onclick={() => onChooseRelease()}
            ><TextSearch size={18} aria-hidden="true" /> Smart Search</Button
          >
        {/if}
        {#if onOpenSubtitles}
          <Button variant="ghost" size="md" width="100%" onclick={onOpenSubtitles}
            ><Captions size={18} aria-hidden="true" /> Subtitles (VI/EN)</Button
          >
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

  <LibraryEditModal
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
  <LibraryAddModal
    open={addModalOpen}
    kind={controller.kind}
    {title}
    {tmdbId}
    {tvdbId}
    onClose={() => (addModalOpen = false)}
    onAdded={(libraryId) => onLibraryAdded(libraryId)}
  />
{/if}

<style>
  .title-deck {
    container-type: inline-size;
    width: 100%;
    margin-bottom: 0;
  }
  .command-grid {
    display: flex;
    flex-direction: column;
    padding: 0;
    overflow: hidden;
  }
  .cmd-panel {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .cmd-panel + .cmd-panel {
    border-top: 1px solid var(--cui-line);
  }
  .cmd-panel :global(.cui-disclosure-trigger) {
    padding: var(--cui-space-sm) var(--cui-space-md);
    min-height: 48px;
    transition: background var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .cmd-panel :global(.cui-disclosure-trigger:hover) {
      background: var(--cui-surface-hover);
    }
  }
  .cmd-trigger-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .cmd-heading {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font: 700 var(--cui-text-sm)/1.3 var(--cui-font-heading);
    color: var(--cui-text-primary);
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .cmd-heading :global(svg) {
    color: var(--cui-primary);
  }
  .cmd-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: 0 var(--cui-space-md) var(--cui-space-md);
  }
  .cmd-storage-meta {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-line);
  }
  .cmd-path {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
  }
  .profile {
    font: 500 var(--cui-text-xs)/1.4 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    max-width: 11rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .size-tag,
  .cmd-count,
  .cmd-path {
    font: 500 var(--cui-text-xs)/1.5 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }
  .cmd-count {
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }
  .is-warn,
  .cui-button.is-accent {
    color: var(--cui-gold);
  }
  .cmd-actions {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }
  .action-panel {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--cui-space-sm);
    padding: var(--cui-space-lg);
  }
  .library-status-row {
    display: flex;
    justify-content: center;
  }
  .is-span-2 {
    grid-column: 1 / -1;
  }
  .cui-button {
    font-size: 0.8125rem;
    min-height: 40px;
    min-width: 0;
    padding-inline: var(--cui-space-xs);
    white-space: normal;
    overflow-wrap: anywhere;
    line-height: 1.3;
  }
  .title-deck :global(svg) {
    flex-shrink: 0;
  }
  .monitor-btn.is-on {
    color: var(--cui-success);
  }
  @media (max-width: 1024px) {
    .discovery-grid {
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 13rem), 1fr));
      padding: var(--cui-space-sm);
    }
  }
  @container (max-width: 17rem) {
    .cmd-actions {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cmd-panel :global(.cui-disclosure-trigger) {
      transition: none;
    }
  }
</style>
