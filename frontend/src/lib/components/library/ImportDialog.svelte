<script lang="ts">
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { post } from '$lib/api/client';
  import type { AdminCommandDto } from '$lib/api/generated/AdminCommandDto';
  import type { ImportedFileDto } from '$lib/api/generated/ImportedFileDto';
  import type { LibraryDiskScanResponse } from '$lib/api/generated/LibraryDiskScanResponse';
  import { toasts } from '$lib/stores/toasts';
  import ToggleRow from './ToggleRow.svelte';
  import { buildImportRequest, libraryActions, type LibraryKind } from './libraryCrud';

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
    !busy &&
      (mode === 'scan' || mode === 'missing' ? true : request !== null && !folderInvalid),
  );

  const modalHeading = $derived(
    mode === 'manual'
      ? 'Manual File Import'
      : mode === 'missing'
        ? 'Search Monitored Missing & Upgrades'
        : 'Refresh & Scan Library Folders',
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
</script>

<Modal {open} {onClose} ariaLabel={modalHeading} maxWidth="600px">
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon material-icons" aria-hidden="true">
        {mode === 'manual'
          ? 'drive_folder_upload'
          : mode === 'missing'
            ? 'travel_explore'
            : 'sync'}
      </span>
      <h2 class="modal-title">{modalHeading}</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  <div class="import-body">
    <div class="mode-tabs" role="tablist" aria-label="Library operations">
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
        <span class="material-icons" aria-hidden="true">sync</span>
        <span>Refresh &amp; Scan</span>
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
        <span class="material-icons" aria-hidden="true">drive_folder_upload</span>
        <span>Manual Import</span>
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
          <span class="material-icons" aria-hidden="true">search</span>
          <span>Search Missing</span>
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
        label="Scan Movies and TV Series together"
        description={scanAll
          ? 'Scans every configured movie and TV library root folder.'
          : `Scans only the ${target === 'movies' ? 'Movies' : 'TV Series'} library folders.`}
        disabled={busy}
      />

      {#if !scanAll}
        <div class="kind-row">
          <span class="label" id="{uid}-scan-kind">Target Library</span>
          <div class="kind-toggle" role="radiogroup" aria-labelledby="{uid}-scan-kind">
            <label class:active={target === 'movies'}>
              <input type="radio" name="{uid}-scan-kind" value="movies" bind:group={target} />
              Movies
            </label>
            <label class:active={target === 'series'}>
              <input type="radio" name="{uid}-scan-kind" value="series" bind:group={target} />
              TV Series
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
              : 's'} could not be matched automatically. Add the title first, then use the Manual
            Import tab.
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
          <span class="label" id="{uid}-kind">Target Library</span>
          <div class="kind-toggle" role="radiogroup" aria-labelledby="{uid}-kind">
            <label class:active={target === 'movies'}>
              <input type="radio" name="{uid}-kind" value="movies" bind:group={target} />Movies
            </label>
            <label class:active={target === 'series'}>
              <input type="radio" name="{uid}-kind" value="series" bind:group={target} />TV Series
            </label>
          </div>
        </div>
      {/if}

      <div class="form-section">
        <label class="label" for="{uid}-folder">Source Folder (container path)</label>
        <input
          id="{uid}-folder"
          class="path-input"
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
        <label class="label" for="{uid}-file">Specific Files (optional)</label>
        <div class="file-input-row">
          <input
            id="{uid}-file"
            class="path-input"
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
          <Button
            variant="ghost"
            size="sm"
            icon="add"
            onclick={addFile}
            disabled={!fileInput.trim()}
          >
            Add
          </Button>
        </div>
        {#if files.length > 0}
          <ul class="file-list">
            {#each files as path (path)}
              <li class="file-row">
                <span class="file-path" title={path}>{path}</span>
                <button type="button" onclick={() => removeFile(path)} aria-label="Remove {path}">
                  <span class="material-icons" aria-hidden="true">close</span>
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
        <span class="material-icons" aria-hidden="true">travel_explore</span>
        <div class="missing-copy">
          <h3>Background Wanted Search</h3>
          <p>
            Queues staggered automatic indexer searches across your monitored library so trackers
            are not rate-limited.
            {#if missingCount > 0}
              Currently <strong>{missingCount}</strong> missing
              {kind === 'series' ? 'episodes' : 'movies'} in this view.
            {/if}
          </p>
        </div>
      </div>

      <ToggleRow
        bind:checked={searchCutoffUpgrades}
        label="Search Quality Upgrades (Cutoff Unmet) instead of Missing"
        description={searchCutoffUpgrades
          ? 'Searches for higher-quality editions of titles that already have a file below their profile cutoff.'
          : 'Searches only for monitored movies and aired episodes that have no file on disk yet.'}
        disabled={busy}
      />

      {#if searchQueued}
        <p class="hint is-ok" aria-live="polite">
          Search job queued. Matching releases will appear in Active Queue and Downloads
          automatically.
        </p>
      {/if}
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="sm" onclick={onClose} disabled={busy}>
        {scanResult || imported || searchQueued ? 'Done' : 'Cancel'}
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon={mode === 'scan'
          ? 'sync'
          : mode === 'manual'
            ? 'drive_folder_upload'
            : 'travel_explore'}
        onclick={submit}
        disabled={!canSubmit}
        loading={busy}
      >
        {mode === 'scan'
          ? 'Refresh & Scan Now'
          : mode === 'manual'
            ? 'Import Files'
            : searchCutoffUpgrades
              ? 'Search Cutoff Upgrades'
              : 'Search All Missing'}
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
  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.3rem;
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .import-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }
  .mode-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    padding: 3px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
  }
  .mode-tab {
    flex: 1 1 auto;
    min-height: 36px;
    padding: 0 0.75rem;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.4rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 800;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .mode-tab .material-icons {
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
  .mode-tab:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .lead-desc {
    margin: 0;
    font-size: var(--cui-text-xs);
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
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }
  .kind-toggle input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
    pointer-events: none;
  }
  .kind-toggle label {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    padding: 0 0.8rem;
    border-radius: var(--cui-radius-sm, 6px);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
  }
  .kind-toggle label.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
  }
  .kind-toggle label:focus-within {
    outline: 2px solid var(--cui-primary);
  }
  .form-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }
  .path-input {
    min-height: var(--cui-touch-min);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-primary);
    padding: 0.55rem 0.75rem;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    width: 100%;
    min-width: 0;
  }
  .path-input:focus {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    outline: none;
  }
  .path-input[aria-invalid='true'] {
    border-color: color-mix(in srgb, var(--cui-danger) 60%, var(--cui-glass-border));
  }
  .file-input-row {
    display: flex;
    gap: var(--cui-space-xs);
  }
  .file-input-row .path-input {
    flex: 1;
  }
  .file-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    margin: 0;
    padding: 0;
    list-style: none;
    max-height: 180px;
    overflow-y: auto;
  }
  .file-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    padding: 0.4rem 0.6rem;
  }
  .file-path {
    flex: 1;
    min-width: 0;
    margin-right: var(--cui-space-xs);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .file-row button {
    display: inline-grid;
    place-items: center;
    min-width: 28px;
    min-height: 28px;
    background: none;
    border: 0;
    color: var(--cui-text-tertiary);
    cursor: pointer;
  }
  .file-row button:hover,
  .file-row button:focus-visible {
    color: var(--cui-danger);
  }
  .file-row .material-icons {
    font-size: 16px;
  }
  .scan-stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
    gap: var(--cui-space-xs);
    margin: 0;
  }
  .scan-stats div {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }
  .scan-stats dt {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .scan-stats dd {
    margin: 2px 0 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-lg);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }
  .missing-callout {
    display: flex;
    align-items: flex-start;
    gap: 0.75rem;
    padding: 0.9rem 1rem;
    border-radius: var(--cui-radius-control, 10px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    background: var(--cui-surface-1);
  }
  .missing-callout .material-icons {
    color: var(--cui-primary);
    font-size: 1.4rem;
    flex-shrink: 0;
  }
  .missing-copy h3 {
    margin: 0 0 0.2rem;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .missing-copy p {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }
  .hint {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }
  .hint.error {
    color: var(--cui-danger);
  }
  .hint.is-ok {
    color: var(--cui-secondary);
  }
</style>
