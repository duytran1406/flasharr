<script lang="ts">
  import {
    ChevronDown,
    CircleAlert,
    CirclePlus,
    Clapperboard,
    ClipboardPaste,
    Cloud,
    CloudCheck,
    Download,
    FileText,
    FileUp,
    Film,
    Folder,
    FolderOpen,
    Globe,
    Link,
    Network,
    Search,
    Tv,
    X,
    Zap,
  } from 'lucide-svelte';
  import { Button, Modal } from '@media-set/core-ui';
  import FshareManualAddModal from '$lib/components/fshare/FshareManualAddModal.svelte';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { toasts } from '$lib/stores/toasts';
  import AddDownloadSourceChooser, { type DownloadIntake } from './AddDownloadSourceChooser.svelte';
  import TorboxManualAddModal from './TorboxManualAddModal.svelte';
  import {
    arrayBufferToBase64,
    buildLibraryMetadata,
    createClientBatchId,
    formatTorrentSize,
    getSingleFshareFolderUrl,
    parseIntakeLines,
    summarizeIntakeChips,
    validateTorrentFile,
  } from './addDownloadHelpers';

  type IntakeMode = 'links' | 'torrents' | 'cloud';

  interface Props {
    isOpen?: boolean;
    onClose?: () => void;
  }

  let { isOpen = $bindable(false), onClose }: Props = $props();

  const MODES: { id: IntakeMode; label: string; shortLabel: string; icon: typeof Link }[] = [
    { id: 'links', label: 'Links & Magnets', shortLabel: 'Links', icon: Link },
    { id: 'torrents', label: '.torrent Files', shortLabel: '.torrent', icon: FileUp },
    { id: 'cloud', label: 'Fshare Folder / TorBox', shortLabel: 'Cloud', icon: Cloud },
  ];

  const chipIcons: Record<string, typeof Link> = {
    hub: Network,
    description: FileText,
    bolt: Zap,
    folder: Folder,
    cloud_done: CloudCheck,
    language: Globe,
    error_outline: CircleAlert,
  };
  const LINKS_PLACEHOLDER = [
    'magnet:?xt=urn:btih:...',
    'https://www.fshare.vn/file/...',
    'https://tracker.example/release.torrent',
  ].join('\n');

  let activeMode = $state<IntakeMode>('links');
  let linksText = $state('');
  let stagedFiles = $state<File[]>([]);
  let isDragOver = $state(false);
  let batchName = $state('');

  // Optional collapsible Library Metadata state
  let metaExpanded = $state(false);
  let metaMediaType = $state<'movie' | 'tv'>('movie');
  let metaTitle = $state('');
  let metaYear = $state('');
  let metaSeason = $state('');
  let metaEpisode = $state('');

  let error = $state('');
  let submitting = $state(false);

  let fshareOpen = $state(false);
  let torboxOpen = $state(false);
  let returnFocus = $state<HTMLElement | null>(null);
  let wasOpen = $state(false);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let tabRefs: Record<IntakeMode, HTMLButtonElement | null> = {
    links: null,
    torrents: null,
    cloud: null,
  };

  let parsedItems = $derived(parseIntakeLines(linksText));
  let validLinkItems = $derived(parsedItems.filter((item) => item.kind !== 'invalid'));
  let invalidLinkItems = $derived(parsedItems.filter((item) => item.kind === 'invalid'));
  let previewChips = $derived(summarizeIntakeChips(parsedItems));
  let singleFshareFolderUrl = $derived(getSingleFshareFolderUrl(parsedItems));

  let showBatchInput = $derived(
    (activeMode === 'links' && validLinkItems.length > 1) ||
      (activeMode === 'torrents' && stagedFiles.length > 1),
  );

  let canSubmit = $derived(
    !submitting &&
      ((activeMode === 'links' && parsedItems.length > 0) ||
        (activeMode === 'torrents' && stagedFiles.length > 0)),
  );

  let submitButtonLabel = $derived.by(() => {
    if (submitting) return 'Queueing…';
    if (activeMode === 'torrents') {
      const count = stagedFiles.length;
      if (count <= 1) return 'Queue .torrent';
      return `Queue ${count} .torrents`;
    }
    const count = validLinkItems.length;
    if (count <= 1) return 'Queue Download';
    return `Queue ${count} Downloads`;
  });

  // Remember focus trigger when opening so closing restores focus cleanly.
  $effect(() => {
    if (isOpen && !wasOpen) {
      returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    }
    wasOpen = isOpen;
  });

  function restoreFocus() {
    returnFocus?.focus?.();
    returnFocus = null;
  }

  function resetForm() {
    activeMode = 'links';
    linksText = '';
    stagedFiles = [];
    isDragOver = false;
    batchName = '';
    metaExpanded = false;
    metaMediaType = 'movie';
    metaTitle = '';
    metaYear = '';
    metaSeason = '';
    metaEpisode = '';
    error = '';
  }

  function closeAll() {
    if (submitting) return;
    isOpen = false;
    fshareOpen = false;
    torboxOpen = false;
    resetForm();
    restoreFocus();
    onClose?.();
  }

  function selectMode(mode: IntakeMode) {
    if (submitting) return;
    activeMode = mode;
    error = '';
  }

  function handleTabKeydown(event: KeyboardEvent, index: number) {
    let nextIndex = -1;
    if (event.key === 'ArrowRight') nextIndex = (index + 1) % MODES.length;
    else if (event.key === 'ArrowLeft') nextIndex = (index - 1 + MODES.length) % MODES.length;
    else if (event.key === 'Home') nextIndex = 0;
    else if (event.key === 'End') nextIndex = MODES.length - 1;

    if (nextIndex >= 0) {
      event.preventDefault();
      const target = MODES[nextIndex]!;
      selectMode(target.id);
      tabRefs[target.id]?.focus();
    }
  }

  /** Swap unified modal for specialized Fshare folder/direct or TorBox ref modal. */
  function pickLauncher(source: DownloadIntake) {
    if (submitting) return;
    isOpen = false;
    error = '';
    if (source === 'fshare') fshareOpen = true;
    if (source === 'torbox') torboxOpen = true;
  }

  function closeLauncher(source: DownloadIntake) {
    if (source === 'fshare') fshareOpen = false;
    if (source === 'torbox') torboxOpen = false;
    resetForm();
    restoreFocus();
    onClose?.();
  }

  async function pasteFromClipboard() {
    error = '';
    if (!navigator.clipboard?.readText) {
      error = 'Clipboard read is unavailable in this browser context — use Ctrl+V / Cmd+V.';
      return;
    }
    try {
      const clip = (await navigator.clipboard.readText()).trim();
      if (!clip) return;
      linksText = linksText.trim() ? `${linksText.trim()}\n${clip}` : clip;
    } catch {
      error = 'Clipboard permission denied — paste directly into the box with Ctrl+V / Cmd+V.';
    }
  }

  function addTorrentFiles(fileList: FileList | File[]) {
    error = '';
    const incoming = Array.from(fileList);
    if (incoming.length === 0) return;

    const errors: string[] = [];
    const next = [...stagedFiles];

    for (const file of incoming) {
      const validationErr = validateTorrentFile(file);
      if (validationErr) {
        errors.push(validationErr);
        continue;
      }
      const alreadyStaged = next.some(
        (existing) => existing.name === file.name && existing.size === file.size,
      );
      if (!alreadyStaged) {
        next.push(file);
      }
    }

    stagedFiles = next;
    if (errors.length > 0) {
      error = errors.join(' · ');
    }
  }

  function onFileInputChange(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    if (input.files) {
      addTorrentFiles(input.files);
    }
    input.value = '';
  }

  function removeStagedFile(index: number) {
    stagedFiles = stagedFiles.filter((_, idx) => idx !== index);
    error = '';
  }

  function onDropzoneDragOver(event: DragEvent) {
    event.preventDefault();
    if (!submitting) isDragOver = true;
  }

  function onDropzoneDragLeave() {
    isDragOver = false;
  }

  function onDropzoneDrop(event: DragEvent) {
    event.preventDefault();
    isDragOver = false;
    if (submitting) return;
    if (event.dataTransfer?.files) {
      addTorrentFiles(event.dataTransfer.files);
    }
  }

  function onDropzoneKeydown(event: KeyboardEvent) {
    if (submitting) return;
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      fileInputEl?.click();
    }
  }

  function onTextareaKeydown(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key === 'Enter' && canSubmit) {
      event.preventDefault();
      void submit();
    }
  }

  async function submit() {
    error = '';

    const metaResult = buildLibraryMetadata({
      enabled: metaExpanded,
      mediaType: metaMediaType,
      title: metaTitle,
      year: metaYear,
      season: metaSeason,
      episode: metaEpisode,
    });
    if (metaResult.error) {
      error = metaResult.error;
      return;
    }

    if (activeMode === 'links') {
      if (parsedItems.length === 0) {
        error = 'Paste at least one magnet link, info hash, or http(s):// URL.';
        return;
      }
      if (invalidLinkItems.length > 0) {
        const firstInvalid = invalidLinkItems[0]!;
        error = firstInvalid.error || `Invalid link: ${firstInvalid.raw}`;
        return;
      }

      const trimmedBatch = validLinkItems.length > 1 ? batchName.trim() : '';
      const batchId = trimmedBatch ? createClientBatchId() : undefined;
      const notifyEach = validLinkItems.length === 1;

      submitting = true;
      try {
        let succeeded = 0;
        const failedRawLines: string[] = [];
        const failureMessages: string[] = [];

        for (const item of validLinkItems) {
          const res = await downloadStore.addDownload(
            {
              url: item.normalizedUrl,
              batch_id: batchId,
              batch_name: trimmedBatch || undefined,
              tmdb: metaResult.tmdb,
            },
            { notify: notifyEach },
          );
          if (res.success) {
            succeeded++;
          } else {
            failedRawLines.push(item.raw);
            if (res.error && !failureMessages.includes(res.error)) {
              failureMessages.push(res.error);
            }
          }
        }

        if (!notifyEach && succeeded > 0) {
          toasts.success(`Queued ${succeeded} download${succeeded === 1 ? '' : 's'}`);
        }

        if (failedRawLines.length > 0) {
          linksText = failedRawLines.join('\n');
          error = failureMessages.join(' · ') || 'Some links could not be queued.';
          return;
        }

        closeAll();
      } finally {
        submitting = false;
      }
      return;
    }

    if (activeMode === 'torrents') {
      if (stagedFiles.length === 0) {
        error = 'Drop or choose at least one .torrent file.';
        return;
      }

      const trimmedBatch = stagedFiles.length > 1 ? batchName.trim() : '';
      const batchId = trimmedBatch ? createClientBatchId() : undefined;
      const notifyEach = stagedFiles.length === 1;

      submitting = true;
      try {
        let succeeded = 0;
        const remainingFiles: File[] = [];
        const failureMessages: string[] = [];

        for (const file of stagedFiles) {
          let base64: string;
          try {
            const buffer = await file.arrayBuffer();
            base64 = arrayBufferToBase64(buffer);
          } catch {
            remainingFiles.push(file);
            failureMessages.push(`Could not read "${file.name}"`);
            continue;
          }

          const res = await downloadStore.addDownload(
            {
              url: '',
              torrent_base64: base64,
              torrent_filename: file.name,
              batch_id: batchId,
              batch_name: trimmedBatch || undefined,
              tmdb: metaResult.tmdb,
            },
            { notify: notifyEach },
          );
          if (res.success) {
            succeeded++;
          } else {
            remainingFiles.push(file);
            if (res.error && !failureMessages.includes(res.error)) {
              failureMessages.push(res.error);
            }
          }
        }

        if (!notifyEach && succeeded > 0) {
          toasts.success(`Queued ${succeeded} .torrent file${succeeded === 1 ? '' : 's'}`);
        }

        if (remainingFiles.length > 0) {
          stagedFiles = remainingFiles;
          error = failureMessages.join(' · ') || 'Failed to queue .torrent file.';
          return;
        }

        closeAll();
      } finally {
        submitting = false;
      }
    }
  }
</script>

<Modal
  open={isOpen}
  onClose={closeAll}
  maxWidth="640px"
  accent="var(--cui-primary)"
  ariaLabel="Add Download"
>
  {#snippet header()}
    <div class="title-row">
      <span class="title-icon"><CirclePlus size={18} aria-hidden="true" /></span>
      <div>
        <h2>Add Download</h2>
      </div>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close"
      onclick={closeAll}
      disabled={submitting}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="intake-shell">
    <!-- 3-Mode Segmented Bar -->
    <div class="mode-tabs" role="tablist" aria-label="Download intake mode">
      {#each MODES as mode, idx (mode.id)}
        <button
          bind:this={tabRefs[mode.id]}
          type="button"
          role="tab"
          id="intake-tab-{mode.id}"
          aria-selected={activeMode === mode.id}
          aria-controls="intake-panel-{mode.id}"
          tabindex={activeMode === mode.id ? 0 : -1}
          class="mode-tab"
          class:active={activeMode === mode.id}
          onclick={() => selectMode(mode.id)}
          onkeydown={(e) => handleTabKeydown(e, idx)}
          disabled={submitting}
        >
          <mode.icon size={16} aria-hidden="true" />
          <span class="tab-label-full">{mode.label}</span>
          <span class="tab-label-short">{mode.shortLabel}</span>
        </button>
      {/each}
    </div>

    <!-- Mode 1: Smart Auto-Detect Links & Magnets -->
    {#if activeMode === 'links'}
      <div
        id="intake-panel-links"
        role="tabpanel"
        aria-labelledby="intake-tab-links"
        class="panel-stack"
      >
        <div class="field-header">
          <label for="intake-links-textarea" class="field-label">
            <span>Links, Magnets &amp; Info Hashes</span>
            <span class="sub-hint">One per line · auto-detected</span>
          </label>
          <div class="inline-tools">
            {#if linksText.trim()}
              <button
                type="button"
                class="tool-pill ghost"
                onclick={() => {
                  linksText = '';
                  error = '';
                }}
                disabled={submitting}
              >
                <X size={16} aria-hidden="true" />
                <span>Clear</span>
              </button>
            {/if}
            <button
              type="button"
              class="tool-pill"
              onclick={pasteFromClipboard}
              disabled={submitting}
            >
              <ClipboardPaste size={16} aria-hidden="true" />
              <span>Paste</span>
            </button>
          </div>
        </div>

        <textarea
          id="intake-links-textarea"
          class="links-textarea"
          rows="4"
          bind:value={linksText}
          oninput={() => {
            if (error) error = '';
          }}
          onkeydown={onTextareaKeydown}
          disabled={submitting}
          spellcheck="false"
          autocomplete="off"
          placeholder={LINKS_PLACEHOLDER}></textarea>

        {#if previewChips.length > 0}
          <div class="chips-bar" aria-live="polite">
            <span class="detected-prefix">Detected:</span>
            {#each previewChips as chip (chip.key)}
              {@const ChipIcon = chipIcons[chip.icon] ?? Link}
              <span class="intake-chip" data-tone={chip.tone}
                ><ChipIcon size={16} aria-hidden="true" />
                <span>{chip.label}</span>
              </span>
            {/each}
          </div>
        {:else}
          <div class="supported-bar">
            <span class="format-tag">magnet: / BTIH</span>
            <span class="format-tag">.torrent URL</span>
            <span class="format-tag">Fshare VIP</span>
            <span class="format-tag">TorBox / HTTP</span>
          </div>
        {/if}

        {#if singleFshareFolderUrl}
          <div class="folder-callout">
            <div class="folder-callout-text">
              <span class="folder-icon"><FolderOpen size={18} aria-hidden="true" /></span>
              <span>Fshare folder detected — queue directly or open Fshare folder options.</span>
            </div>
            <button
              type="button"
              class="tool-pill accent"
              onclick={() => pickLauncher('fshare')}
              disabled={submitting}
            >
              <Search size={16} aria-hidden="true" />
              <span>Browse Folder Files</span>
            </button>
          </div>
        {/if}
      </div>
    {/if}

    <!-- Mode 2: .torrent File Dropzone -->
    {#if activeMode === 'torrents'}
      <div
        id="intake-panel-torrents"
        role="tabpanel"
        aria-labelledby="intake-tab-torrents"
        class="panel-stack"
      >
        <input
          bind:this={fileInputEl}
          type="file"
          accept=".torrent,application/x-bittorrent"
          multiple
          class="sr-only-input"
          onchange={onFileInputChange}
          disabled={submitting}
          tabindex="-1"
        />

        <div
          class="torrent-dropzone"
          class:drag-over={isDragOver}
          role="button"
          tabindex="0"
          aria-label="Drop .torrent files here or browse from device"
          onclick={() => !submitting && fileInputEl?.click()}
          onkeydown={onDropzoneKeydown}
          ondragover={onDropzoneDragOver}
          ondragleave={onDropzoneDragLeave}
          ondrop={onDropzoneDrop}
        >
          <span class="dropzone-icon-ring">
            <span class="dropzone-icon"><FileUp size={18} aria-hidden="true" /></span>
          </span>
          <span class="dropzone-title">Drop .torrent files here or click to browse</span>
          <span class="dropzone-sub"
            >Public &amp; private tracker .torrent files · Up to 4 MiB each</span
          >
        </div>

        {#if stagedFiles.length > 0}
          <div class="staged-list-wrap">
            <div class="field-header">
              <span class="field-label">
                <span>Staged Torrents ({stagedFiles.length})</span>
              </span>
              {#if stagedFiles.length > 1}
                <button
                  type="button"
                  class="tool-pill ghost"
                  onclick={() => {
                    stagedFiles = [];
                    error = '';
                  }}
                  disabled={submitting}
                >
                  <span>Clear all</span>
                </button>
              {/if}
            </div>
            <ul class="staged-list">
              {#each stagedFiles as file, idx (`${file.name}-${file.size}-${idx}`)}
                <li class="staged-row">
                  <span class="file-icon"><FileText size={18} aria-hidden="true" /></span>
                  <span class="file-name" title={file.name}>{file.name}</span>
                  <span class="file-size">{formatTorrentSize(file.size)}</span>
                  <button
                    type="button"
                    class="remove-file-btn"
                    aria-label="Remove {file.name}"
                    onclick={() => removeStagedFile(idx)}
                    disabled={submitting}
                  >
                    <X size={18} aria-hidden="true" />
                  </button>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>
    {/if}

    <!-- Mode 3: Fshare Folder / TorBox Cloud Quick Launchers -->
    {#if activeMode === 'cloud'}
      <div
        id="intake-panel-cloud"
        role="tabpanel"
        aria-labelledby="intake-tab-cloud"
        class="panel-stack"
      >
        <p class="cloud-intro">
          Launch dedicated intake dialogs for Fshare folder options or TorBox cloud reference IDs.
        </p>
        <AddDownloadSourceChooser onPick={pickLauncher} />
      </div>
    {/if}

    <!-- Batch Grouping Input (shown when > 1 links or > 1 .torrent files) -->
    {#if showBatchInput && activeMode !== 'cloud'}
      <div class="batch-field">
        <label for="intake-batch-name" class="field-label">
          <span>Batch Name</span>
          <span class="sub-hint">Optional · groups items into one row</span>
        </label>
        <input
          id="intake-batch-name"
          type="text"
          class="text-input"
          bind:value={batchName}
          placeholder="e.g. Severance S02 (1080p)"
          maxlength="120"
          disabled={submitting}
          autocomplete="off"
        />
      </div>
    {/if}

    <!-- Collapsible Library Metadata (Optional) -->
    {#if activeMode !== 'cloud'}
      <div class="metadata-accordion" class:expanded={metaExpanded}>
        <button
          type="button"
          class="metadata-toggle"
          aria-expanded={metaExpanded}
          aria-controls="intake-library-metadata"
          onclick={() => (metaExpanded = !metaExpanded)}
          disabled={submitting}
        >
          <span class="metadata-toggle-left">
            <span class="meta-icon"><Clapperboard size={18} aria-hidden="true" /></span>
            <span class="meta-heading">Library Metadata</span>
            <span class="meta-optional-tag">Optional</span>
          </span>
          <span class="chevron" class:open={metaExpanded}
            ><ChevronDown size={16} aria-hidden="true" /></span
          >
        </button>

        {#if metaExpanded}
          <div id="intake-library-metadata" class="metadata-body">
            <div class="media-kind-switch" role="radiogroup" aria-label="Media type">
              <button
                type="button"
                role="radio"
                aria-checked={metaMediaType === 'movie'}
                class="kind-pill"
                class:active={metaMediaType === 'movie'}
                onclick={() => (metaMediaType = 'movie')}
                disabled={submitting}
              >
                <Film size={16} aria-hidden="true" />
                <span>Movie</span>
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={metaMediaType === 'tv'}
                class="kind-pill"
                class:active={metaMediaType === 'tv'}
                onclick={() => (metaMediaType = 'tv')}
                disabled={submitting}
              >
                <Tv size={16} aria-hidden="true" />
                <span>TV Episode / Season</span>
              </button>
            </div>

            <div class="meta-grid">
              <label class="meta-field meta-title-col">
                <span>Title</span>
                <input
                  type="text"
                  class="text-input"
                  bind:value={metaTitle}
                  placeholder={metaMediaType === 'movie' ? 'Dune: Part Two' : 'Severance'}
                  disabled={submitting}
                  autocomplete="off"
                />
              </label>
              <label class="meta-field">
                <span>Year</span>
                <input
                  type="number"
                  class="text-input"
                  bind:value={metaYear}
                  placeholder="2024"
                  min="1888"
                  max="2100"
                  disabled={submitting}
                />
              </label>

              {#if metaMediaType === 'tv'}
                <label class="meta-field">
                  <span>Season</span>
                  <input
                    type="number"
                    class="text-input"
                    bind:value={metaSeason}
                    placeholder="1"
                    min="1"
                    max="999"
                    disabled={submitting}
                  />
                </label>
                <label class="meta-field">
                  <span>Episode (blank = season)</span>
                  <input
                    type="number"
                    class="text-input"
                    bind:value={metaEpisode}
                    placeholder="Optional"
                    min="1"
                    max="9999"
                    disabled={submitting}
                  />
                </label>
              {/if}
            </div>
          </div>
        {/if}
      </div>
    {/if}

    {#if error}
      <div class="error-message" role="alert">
        <span class="error-icon"><CircleAlert size={18} aria-hidden="true" /></span>
        <span>{error}</span>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    {#if activeMode !== 'cloud'}
      <div class="modal-actions">
        <Button variant="ghost" size="md" type="button" onclick={closeAll} disabled={submitting}>
          Cancel
        </Button>
        <Button
          variant="primary"
          size="md"
          type="button"
          loading={submitting}
          disabled={!canSubmit}
          onclick={submit}
          ><Download size={16} aria-hidden="true" />
          {submitButtonLabel}
        </Button>
      </div>
    {/if}
  {/snippet}
</Modal>

<FshareManualAddModal open={fshareOpen} onClose={() => closeLauncher('fshare')} />
<TorboxManualAddModal open={torboxOpen} onClose={() => closeLauncher('torbox')} />

<style>
  .title-row {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .title-icon {
    color: var(--cui-primary);
    font-size: 1.35rem;
  }

  h2 {
    font: 600 var(--cui-text-lg)/1.25 var(--cui-font-heading);
    color: var(--cui-text-primary);
    margin: 0;
  }

  .close-btn {
    min-height: var(--cui-touch-min);
    min-width: var(--cui-touch-min);
    background: transparent;
    border: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 0.45rem;
    border-radius: var(--cui-radius-md);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .close-btn:hover:not(:disabled) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .intake-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  /* Segmented 3-Mode Header Bar */
  .mode-tabs {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.35rem;
    padding: 0.3rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
  }

  .mode-tab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.4rem;
    min-height: var(--cui-touch-min);
    padding: 0.45rem 0.6rem;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-md);
    background: transparent;
    color: var(--cui-text-secondary);
    font-size: 0.78rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
    white-space: nowrap;
  }

  .mode-tab:hover:not(:disabled):not(.active) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .mode-tab.active {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
    color: var(--cui-primary);
  }

  .tab-label-short {
    display: none;
  }

  .panel-stack {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }

  .field-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
  }

  .field-label {
    display: inline-flex;
    align-items: baseline;
    gap: 0.5rem;
    flex-wrap: wrap;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--cui-text-secondary);
  }

  .sub-hint {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-tertiary);
    text-transform: none;
    letter-spacing: 0.02em;
  }

  .inline-tools {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }

  .tool-pill {
    min-height: var(--cui-touch-min);
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.3rem 0.65rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, transparent);
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .tool-pill:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-primary) 18%, transparent);
    border-color: var(--cui-glass-border-active);
  }

  .tool-pill.ghost {
    border-color: var(--cui-glass-border);
    background: var(--cui-surface-hover);
    color: var(--cui-text-secondary);
  }

  .tool-pill.ghost:hover:not(:disabled) {
    color: var(--cui-text-primary);
    border-color: color-mix(in srgb, var(--cui-text-primary) 28%, transparent);
  }

  .tool-pill.accent {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, transparent);
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
    color: var(--cui-secondary);
  }

  .tool-pill.accent:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-secondary) 20%, transparent);
  }

  .links-textarea,
  .text-input {
    width: 100%;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.82rem;
    line-height: 1.5;
    padding: 0.7rem 0.85rem;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .links-textarea {
    resize: vertical;
    min-height: 104px;
  }

  .links-textarea:focus,
  .text-input:focus {
    outline: none;
    border-color: var(--cui-glass-border-active);
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-input-bg));
    box-shadow: 0 0 0 2px var(--cui-input-focus);
  }

  .supported-bar,
  .chips-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .detected-prefix {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-tertiary);
    margin-right: 0.15rem;
  }

  .format-tag {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    padding: 0.18rem 0.5rem;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-tertiary);
  }

  .intake-chip {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.22rem 0.55rem;
    border-radius: var(--cui-radius-full);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, transparent);
    color: var(--cui-primary);
  }

  .intake-chip[data-tone='fshare'] {
    background: color-mix(in srgb, var(--cui-gold) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-gold) 34%, transparent);
    color: var(--cui-gold);
  }

  .intake-chip[data-tone='torbox'] {
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-secondary) 34%, transparent);
    color: var(--cui-secondary);
  }

  .intake-chip[data-tone='http'] {
    background: color-mix(in srgb, var(--cui-info) 14%, transparent);
    border-color: color-mix(in srgb, var(--cui-info) 35%, transparent);
    color: var(--cui-text-primary);
  }

  .intake-chip[data-tone='danger'] {
    background: color-mix(in srgb, var(--cui-danger) 14%, transparent);
    border-color: color-mix(in srgb, var(--cui-danger) 36%, transparent);
    color: var(--cui-danger);
  }

  .folder-callout {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    flex-wrap: wrap;
    padding: 0.6rem 0.8rem;
    border-radius: var(--cui-radius-md);
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 28%, transparent);
  }

  .folder-callout-text {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.78rem;
    color: var(--cui-text-primary);
  }

  .folder-icon {
    font-size: 1.1rem;
    color: var(--cui-secondary);
  }

  /* .torrent Dropzone */
  .sr-only-input {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }

  .torrent-dropzone {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 0.45rem;
    padding: 1.4rem 1rem;
    border-radius: var(--cui-radius-lg);
    border: 1.5px dashed color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-input-bg));
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .torrent-dropzone:hover,
  .torrent-dropzone.drag-over {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-input-bg));
  }

  .dropzone-icon-ring {
    width: 44px;
    height: 44px;
    border-radius: var(--cui-radius-full);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, transparent);
  }

  .dropzone-icon {
    font-size: 1.35rem;
    color: var(--cui-primary);
  }

  .dropzone-title {
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .dropzone-sub {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .staged-list-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .staged-list {
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    max-height: 168px;
    overflow-y: auto;
  }

  .staged-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.45rem 0.65rem;
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
  }

  .file-icon {
    font-size: 1.05rem;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .file-name {
    flex: 1;
    min-width: 0;
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .file-size {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .remove-file-btn {
    background: transparent;
    border: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 0.2rem;
    border-radius: var(--cui-radius-sm);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .remove-file-btn:hover:not(:disabled) {
    color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
  }

  .cloud-intro {
    margin: 0;
    font-size: 0.8rem;
    color: var(--cui-text-secondary);
    line-height: 1.45;
  }

  .batch-field {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  /* Collapsible Library Metadata */
  .metadata-accordion {
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    background: var(--cui-surface-hover);
    overflow: hidden;
  }

  .metadata-accordion.expanded {
    border-color: color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
  }

  .metadata-toggle {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0.65rem 0.85rem;
    background: transparent;
    border: none;
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: left;
  }

  .metadata-toggle:hover:not(:disabled) {
    background: var(--cui-surface-focus);
  }

  .metadata-toggle-left {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    flex-wrap: wrap;
  }

  .meta-icon {
    font-size: 1.05rem;
    color: var(--cui-primary);
  }

  .meta-heading {
    font-size: 0.8rem;
    font-weight: 700;
  }

  .meta-optional-tag {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    padding: 0.12rem 0.42rem;
    border-radius: var(--cui-radius-full);
    color: var(--cui-text-tertiary);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
  }

  .chevron {
    color: var(--cui-text-tertiary);
    transition: transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .chevron.open {
    transform: rotate(180deg);
    color: var(--cui-primary);
  }

  .metadata-body {
    padding: 0.75rem 0.85rem 0.85rem;
    border-top: 1px solid var(--cui-glass-border);
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  .media-kind-switch {
    display: inline-grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.35rem;
    padding: 0.25rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
  }

  .kind-pill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    padding: 0.38rem 0.65rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    font-size: 0.76rem;
    font-weight: 700;
    cursor: pointer;
  }

  .kind-pill.active {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 38%, transparent);
    color: var(--cui-primary);
  }

  .meta-grid {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
    gap: 0.6rem;
  }

  .meta-field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .meta-field span {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-secondary);
  }

  .error-message {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    padding: 0.65rem 0.85rem;
    border-radius: var(--cui-radius-md);
    background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 32%, transparent);
    color: var(--cui-danger);
    font-size: 0.8rem;
    line-height: 1.45;
  }

  .error-icon {
    font-size: 1.1rem;
    flex-shrink: 0;
    margin-top: 0.05rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 0.65rem;
    width: 100%;
  }

  @media (max-width: 628px) {
    .links-textarea,
    .text-input {
      font-size: var(--cui-text-base);
    }
    .mode-tab {
      flex-wrap: wrap;
      white-space: normal;
    }
    .tab-label-full {
      display: none;
    }

    .tab-label-short {
      display: inline;
    }

    .mode-tab {
      padding: 0.45rem 0.35rem;
      font-size: var(--cui-text-xs);
    }

    .meta-grid,
    .media-kind-switch {
      grid-template-columns: 1fr;
    }

    .modal-actions {
      flex-direction: column-reverse;
      align-items: stretch;
    }
  }
</style>
