<script lang="ts">
  import { FolderUp, Plus, RefreshCw, ScanSearch, Search, X } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { post } from '$lib/api/client';
  import type { AdminCommandDto } from '$lib/api/generated/AdminCommandDto';
  import type { ImportedFileDto } from '$lib/api/generated/ImportedFileDto';
  import type { LibraryDiskScanResponse } from '$lib/api/generated/LibraryDiskScanResponse';
  import { toasts } from '$lib/stores/toasts';
  import { Switch as ToggleRow } from '@media-set/core-ui';
  import { buildImportRequest, libraryActions, type LibraryKind } from '$lib/services/libraryCrud';

  export type LibraryDiskModalMode = 'scan' | 'manual' | 'missing';

  interface Props {
    open: boolean;
    kind: LibraryKind;
    /** Optional specific library title id for title-scoped manual import. */
    libraryId?: number | null;
    defaultMode?: LibraryDiskModalMode;
    missingCount?: number;
    onClose: () => void;
    /** Called after a scan or import changed the library. */
    onImported?: () => void;
  }

  let {
    open,
    kind,
    libraryId = null,
    defaultMode = 'scan',
    missingCount = 0,
    onClose,
    onImported,
  }: Props = $props();

  const uid = $props.id();

  let mode = $state<LibraryDiskModalMode>('scan');
  let target = $state<LibraryKind>('movies');
  let scanAll = $state(true);
  let folder = $state('');
  let files = $state<string[]>([]);
  let fileInput = $state('');
  let upgrade = $state(false);
  let searchCutoffUpgrades = $state(false);
  let busy = $state(false);
  let scanResult = $state<LibraryDiskScanResponse | null>(null);
  let imported = $state<ImportedFileDto[] | null>(null);
  let searchQueued = $state(false);

  $effect(() => {
    if (open) {
      mode = defaultMode;
      target = kind;
      scanAll = true;
      folder = '';
      files = [];
      fileInput = '';
      upgrade = false;
      searchCutoffUpgrades = false;
      scanResult = null;
      imported = null;
      searchQueued = false;
    }
  });

  const pathLooksAbsolute = (p: string) => /^(\/|[a-zA-Z]:[\\/])/.test(p.trim());
  const folderInvalid = $derived(folder.trim() !== '' && !pathLooksAbsolute(folder));
  const request = $derived(buildImportRequest(folder, files, upgrade, libraryId));
  const canSubmit = $derived(
    !busy && (mode === 'scan' || mode === 'missing' ? true : request !== null && !folderInvalid),
  );

  const modalHeading = $derived(
    mode === 'manual'
      ? 'Manual file import'
      : mode === 'missing'
        ? 'Search monitored missing files and upgrades'
        : 'Refresh and scan library folders',
  );

  function addFile() {
    const path = fileInput.trim();
    if (path && !files.includes(path)) files = [...files, path];
    fileInput = '';
  }

  function removeFile(path: string) {
    files = files.filter((f) => f !== path);
  }

  const availableModes = $derived<LibraryDiskModalMode[]>(
    libraryId === null ? ['scan', 'manual', 'missing'] : ['scan', 'manual'],
  );

  function handleTabKeydown(e: KeyboardEvent, current: LibraryDiskModalMode) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    const list = availableModes;
    const idx = list.indexOf(current);
    const nextIdx =
      e.key === 'Home'
        ? 0
        : e.key === 'End'
          ? list.length - 1
          : e.key === 'ArrowRight'
            ? (idx + 1) % list.length
            : (idx - 1 + list.length) % list.length;
    const next = list[nextIdx];
    mode = next;
    const container = (e.currentTarget as HTMLElement).parentElement;
    queueMicrotask(() => {
      container?.querySelector<HTMLButtonElement>(`[data-disk-tab="${next}"]`)?.focus();
    });
  }

  async function submit() {
    if (!canSubmit) return;
    busy = true;
    try {
      if (mode === 'scan') {
        const scope = scanAll ? 'all' : target === 'movies' ? 'movie' : 'series';
        scanResult = await libraryActions.scanDisk(scope);
        await libraryActions.sync();
        onImported?.();
      } else if (mode === 'manual' && request) {
        imported = await libraryActions.manualImport(target, request);
        if (imported && imported.length > 0) onImported?.();
      } else if (mode === 'missing') {
        await post<AdminCommandDto>('/api/arr/wanted/search', { cutoff: searchCutoffUpgrades });
        searchQueued = true;
        toasts.success(
          searchCutoffUpgrades
            ? 'Queued background indexer search for monitored quality upgrades (Cutoff Unmet)'
            : 'Queued background indexer search for all missing monitored titles',
        );
      }
    } catch (err) {
      toasts.error(
        `Unable to complete library operation: ${err instanceof Error ? err.message : 'request failed'}.`,
      );
    } finally {
      busy = false;
    }
  }
  const ModeIcon = $derived(
    mode === 'scan' ? RefreshCw : mode === 'manual' ? FolderUp : ScanSearch,
  );
</script>

<Modal {open} {onClose} ariaLabel={modalHeading} maxWidth="600px">
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"><ModeIcon size={20} /></span>
      <h2 class="modal-title">{modalHeading}</h2>
    </div>
    <button type="button" class="cui-icon-button close-btn" aria-label="Close" onclick={onClose}>
      <X size={16} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="import-body">
    <div class="cui-tabs mode-tabs" role="tablist" aria-label="Library operations">
      <button
        type="button"
        role="tab"
        data-disk-tab="scan"
        aria-selected={mode === 'scan'}
        tabindex={mode === 'scan' ? 0 : -1}
        class="mode-tab"
        class:active={mode === 'scan'}
        onclick={() => (mode = 'scan')}
        onkeydown={(e) => handleTabKeydown(e, 'scan')}
      >
        <RefreshCw size={16} aria-hidden="true" />
        <span>Refresh and scan</span>
      </button>
      <button
        type="button"
        role="tab"
        data-disk-tab="manual"
        aria-selected={mode === 'manual'}
        tabindex={mode === 'manual' ? 0 : -1}
        class="mode-tab"
        class:active={mode === 'manual'}
        onclick={() => (mode = 'manual')}
        onkeydown={(e) => handleTabKeydown(e, 'manual')}
      >
        <FolderUp size={16} aria-hidden="true" />
        <span>Manual import</span>
      </button>
      {#if libraryId === null}
        <button
          type="button"
          role="tab"
          data-disk-tab="missing"
          aria-selected={mode === 'missing'}
          tabindex={mode === 'missing' ? 0 : -1}
          class="mode-tab"
          class:active={mode === 'missing'}
          onclick={() => (mode = 'missing')}
          onkeydown={(e) => handleTabKeydown(e, 'missing')}
        >
          <Search size={16} aria-hidden="true" />
          <span>Search missing</span>
          {#if missingCount > 0}
            <Badge variant="warning" size="xs">{missingCount}</Badge>
          {/if}
        </button>
      {/if}
    </div>

    {#if mode === 'scan'}
      <p class="lead-desc">
        Scans your configured library root folders on disk to adopt newly added video files, probes
        streams and `.srt` subtitles, and syncs metadata.
      </p>

      <ToggleRow
        bind:checked={scanAll}
        label="Scan Movies and TV series together"
        description={scanAll
          ? 'Scans every configured movie and TV library root folder.'
          : `Scans only the ${target === 'movies' ? 'Movies' : 'TV series'} library folders.`}
        disabled={busy}
      />

      {#if !scanAll}
        <div class="kind-row">
          <span class="label" id="{uid}-scan-kind">Target library</span>
          <div class="kind-toggle" role="radiogroup" aria-labelledby="{uid}-scan-kind">
            <label class:active={target === 'movies'}>
              <input type="radio" name="{uid}-scan-kind" value="movies" bind:group={target} />
              Movies
            </label>
            <label class:active={target === 'series'}>
              <input type="radio" name="{uid}-scan-kind" value="series" bind:group={target} />
              TV series
            </label>
          </div>
        </div>
      {/if}

      {#if scanResult}
        <dl class="scan-stats" aria-live="polite">
          <div>
            <dt>Movies adopted</dt>
            <dd>{scanResult.movies_adopted}</dd>
          </div>
          <div>
            <dt>Series adopted</dt>
            <dd>{scanResult.series_adopted}</dd>
          </div>
          <div>
            <dt>Episodes linked</dt>
            <dd>{scanResult.episodes_linked}</dd>
          </div>
          <div>
            <dt>Already tracked</dt>
            <dd>{scanResult.skipped_existing}</dd>
          </div>
        </dl>
        {#if scanResult.unmatched_files.length > 0}
          <p class="hint">
            {scanResult.unmatched_files.length} file{scanResult.unmatched_files.length === 1
              ? ''
              : 's'} could not be matched automatically. Add the title first, then use the Manual import
            tab.
          </p>
        {/if}
      {/if}
    {:else if mode === 'manual'}
      <p class="lead-desc">
        Link video files from any container path to titles in your library using zero-copy hardlinks
        when on the same volume.
      </p>

      {#if libraryId === null}
        <div class="kind-row">
          <span class="label" id="{uid}-kind">Target library</span>
          <div class="kind-toggle" role="radiogroup" aria-labelledby="{uid}-kind">
            <label class:active={target === 'movies'}>
              <input type="radio" name="{uid}-kind" value="movies" bind:group={target} />Movies
            </label>
            <label class:active={target === 'series'}>
              <input type="radio" name="{uid}-kind" value="series" bind:group={target} />TV series
            </label>
          </div>
        </div>
      {/if}

      <div class="form-section">
        <label class="label" for="{uid}-folder">Source folder (container path)</label>
        <input
          id="{uid}-folder"
          class="cui-field path-input"
          bind:value={folder}
          placeholder="/data/downloads/complete"
          autocomplete="off"
          spellcheck="false"
          aria-invalid={folderInvalid}
          aria-describedby="{uid}-folder-hint"
        />
        <p class="hint" class:error={folderInvalid} id="{uid}-folder-hint">
          {folderInvalid
            ? 'Use the full path inside the container, starting with /.'
            : 'Every video file in this folder is imported. Leave empty to list specific files below.'}
        </p>
      </div>

      <div class="form-section">
        <label class="label" for="{uid}-file">Specific files (optional)</label>
        <div class="file-input-row">
          <input
            id="{uid}-file"
            class="cui-field path-input"
            bind:value={fileInput}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                addFile();
              }
            }}
            placeholder="/data/downloads/Movie.2024.1080p.mkv"
            autocomplete="off"
            spellcheck="false"
          />
          <Button variant="ghost" size="md" onclick={addFile} disabled={!fileInput.trim()}>
            <Plus size={16} aria-hidden="true" /> Add
          </Button>
        </div>
        {#if files.length > 0}
          <ul class="file-list">
            {#each files as path (path)}
              <li class="file-row">
                <span class="file-path" title={path}>{path}</span>
                <button
                  type="button"
                  class="cui-icon-button"
                  onclick={() => removeFile(path)}
                  aria-label="Remove {path}"
                >
                  <X size={16} aria-hidden="true" />
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      <ToggleRow
        bind:checked={upgrade}
        label="Replace lower-quality files"
        description="When a title already has a file, replace it if the imported file scores higher."
        disabled={busy}
      />

      {#if imported}
        <p class="hint" aria-live="polite">
          {imported.length === 0
            ? 'Nothing was imported. Make sure the title is in your library and the path is visible inside the container.'
            : `Imported ${imported.length} file${imported.length === 1 ? '' : 's'}.`}
        </p>
      {/if}
    {:else}
      <div class="missing-callout">
        <ScanSearch size={16} aria-hidden="true" />
        <div class="missing-copy">
          <h3>Background wanted search</h3>
          <p>
            Queues searches for monitored titles. Background downloads require Auto-Grab.
            {#if missingCount > 0}
              Currently <strong>{missingCount}</strong> missing
              {kind === 'series' ? 'episodes' : 'movies'} in this view.
            {/if}
          </p>
        </div>
      </div>

      <ToggleRow
        bind:checked={searchCutoffUpgrades}
        label="Search quality upgrades instead of missing files"
        description={searchCutoffUpgrades
          ? 'Searches for higher-quality editions of titles that already have a file below their profile cutoff.'
          : 'Searches only for monitored movies and aired episodes that have no file on disk yet.'}
        disabled={busy}
      />

      {#if searchQueued}
        <p class="hint is-ok" aria-live="polite">
          Search job queued. Automatic downloads require Auto-Grab to be enabled.
        </p>
      {/if}
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="md" onclick={onClose} disabled={busy}>
        {scanResult || imported || searchQueued ? 'Done' : 'Cancel'}
      </Button>
      <Button variant="primary" size="md" onclick={submit} disabled={!canSubmit} loading={busy}>
        <ModeIcon size={16} aria-hidden="true" />
        {mode === 'scan'
          ? 'Refresh and scan now'
          : mode === 'manual'
            ? 'Import files'
            : searchCutoffUpgrades
              ? 'Search quality upgrades'
              : 'Search all missing'}
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .modal-icon {
    display: inline-flex;
    flex: none;
    color: var(--cui-primary);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .import-body {
    display: grid;
    gap: var(--cui-space-lg);
  }
  .mode-tabs {
    flex-wrap: wrap;
  }
  .mode-tab {
    position: relative;
    flex: 1 1 auto;
    justify-content: center;
  }
  .mode-tab.active::after {
    content: '';
    position: absolute;
    bottom: 0;
    height: 2px;
    left: 0;
    right: 0;
    background: var(--cui-primary);
  }
  .lead-desc {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }
  .kind-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    flex-wrap: wrap;
  }
  .kind-toggle {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .kind-toggle label {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-control-height);
    padding: 0 var(--cui-space-sm);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-md);
    font-size: var(--cui-text-sm);
    cursor: pointer;
  }
  .kind-toggle input {
    accent-color: var(--cui-primary);
  }
  .kind-toggle label.active {
    background: var(--cui-surface-selected);
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }
  .form-section {
    display: grid;
    gap: var(--cui-space-xs);
  }
  .label {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .path-input {
    min-width: 0;
    font-family: var(--cui-font-mono);
  }
  .file-input-row {
    display: flex;
    gap: var(--cui-space-xs);
  }
  .file-input-row .path-input {
    flex: 1;
  }
  .file-list {
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 180px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .file-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding-block: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
  }
  .file-path {
    min-width: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .scan-stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 110px), 1fr));
    gap: var(--cui-space-md);
    margin: 0;
    padding-block: var(--cui-space-md);
    border-block: 1px solid var(--cui-line);
  }
  .scan-stats dt {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .scan-stats dd {
    margin: var(--cui-space-xxs) 0 0;
    font-size: var(--cui-text-lg);
    font-variant-numeric: tabular-nums;
  }
  .missing-callout {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
  }
  .missing-callout :global(svg) {
    color: var(--cui-primary);
    flex: none;
  }
  .missing-copy h3 {
    margin: 0 0 var(--cui-space-xs);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 700;
  }
  .missing-copy p {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }
  .hint {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
  }
  .hint.error {
    color: var(--cui-danger);
  }
  .hint.is-ok {
    color: var(--cui-success);
  }
</style>
