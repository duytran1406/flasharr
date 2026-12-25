<script lang="ts">
  import { CircleAlert, CloudDownload, Download, Magnet, Upload, X, Zap } from 'lucide-svelte';
  import { Badge, Button, Modal, SegmentedControl, type SegmentedOption } from '@media-set/core-ui';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { toasts } from '$lib/stores/toasts';
  import {
    arrayBufferToBase64,
    classifyIntakeLine,
    createClientBatchId,
    formatTorrentSize,
    parseIntakeLines,
    summarizeIntakeChips,
    validateTorrentFile,
    type IntakeChipTone,
  } from '$lib/components/add-download/addDownloadHelpers';

  type IntakeTab = 'fshare' | 'torrent' | 'torbox';

  interface Props {
    open?: boolean;
    /** Legacy binding alias supported during transition. */
    isOpen?: boolean;
    onClose?: () => void;
  }

  let { open, isOpen = $bindable(false), onClose }: Props = $props();

  const visible = $derived(open ?? isOpen);

  const TABS: readonly SegmentedOption<IntakeTab>[] = [
    { value: 'fshare', label: 'Fshare / Direct' },
    { value: 'torrent', label: 'Torrent' },
    { value: 'torbox', label: 'TorBox' },
  ];

  const SUBTITLES: Record<IntakeTab, string> = {
    fshare: 'Queue Fshare VIP and direct HTTP downloads in Flasharr',
    torrent: 'Queue magnets, info hashes, or .torrent files',
    torbox: 'Queue TorBox cached links or torrent hashes for debrid resolution',
  };

  const FSHARE_PLACEHOLDER =
    'https://www.fshare.vn/file/...\nhttps://www.fshare.vn/folder/...\nhttps://cdn.example.com/file.mkv';
  const TORRENT_PLACEHOLDER = 'magnet:?xt=urn:btih:…\n40-char info hash\nhttps://…/release.torrent';

  let activeTab = $state<IntakeTab>('fshare');
  let fshareLinks = $state('');
  let torrentLinks = $state('');
  let torboxUrl = $state('');
  let torboxRef = $state('');
  let batchName = $state('');
  let stagedFiles = $state<File[]>([]);
  let isDragOver = $state(false);
  let submitting = $state(false);
  let error = $state('');

  let fileInput = $state<HTMLInputElement>();

  function badgeToneOf(tone: IntakeChipTone) {
    if (tone === 'danger') return 'danger';
    if (tone === 'fshare') return 'primary';
    if (tone === 'torbox') return 'secondary';
    if (tone === 'torrent') return 'info';
    return 'neutral';
  }

  // Tab 1: Fshare / Direct
  const fshareItems = $derived(parseIntakeLines(fshareLinks));
  const fshareChips = $derived(summarizeIntakeChips(fshareItems));
  const fshareValidItems = $derived(fshareItems.filter((item) => item.kind !== 'invalid'));
  const fshareInvalidItems = $derived(fshareItems.filter((item) => item.kind === 'invalid'));
  const fshareHasTorrentLinks = $derived(
    fshareItems.some(
      (item) => item.kind === 'magnet' || item.kind === 'info_hash' || item.kind === 'torrent_url',
    ),
  );
  const fshareSingleValid = $derived(
    fshareItems.length === 1 && fshareValidItems.length === 1 ? fshareValidItems[0] : null,
  );
  const fshareSingleBadge = $derived.by(() => {
    if (!fshareSingleValid) return null;
    if (fshareSingleValid.kind === 'fshare_file')
      return { text: 'Fshare VIP', tone: 'success' as const };
    if (fshareSingleValid.kind === 'fshare_folder')
      return { text: 'Fshare Folder', tone: 'primary' as const };
    if (fshareSingleValid.kind === 'direct_http')
      return { text: 'Direct URL', tone: 'info' as const };
    if (fshareSingleValid.kind === 'torbox')
      return { text: 'TorBox URL', tone: 'secondary' as const };
    return null;
  });

  // Tab 2: Torrent
  const torrentItems = $derived(parseIntakeLines(torrentLinks));
  const torrentChips = $derived(summarizeIntakeChips(torrentItems));
  const torrentValidItems = $derived(torrentItems.filter((item) => item.kind !== 'invalid'));
  const torrentInvalidItems = $derived(torrentItems.filter((item) => item.kind === 'invalid'));
  const torrentTotalCount = $derived(torrentValidItems.length + stagedFiles.length);

  // Tab 3: TorBox
  const torboxUrlItem = $derived(torboxUrl.trim() ? classifyIntakeLine(torboxUrl) : null);
  const torboxRefItem = $derived(torboxRef.trim() ? classifyIntakeLine(torboxRef) : null);
  const torboxBadge = $derived.by(() => {
    const items = [torboxUrlItem, torboxRefItem].filter((item) => item !== null);
    if (items.length === 0) return null;
    if (items.some((item) => item.kind === 'invalid')) {
      return { text: 'Invalid', tone: 'danger' as const };
    }
    if (items.some((item) => item.kind === 'torbox')) {
      return { text: 'TorBox Cloud', tone: 'secondary' as const };
    }
    if (items.some((item) => item.kind === 'magnet' || item.kind === 'info_hash')) {
      return { text: 'Magnet · BTIH', tone: 'info' as const };
    }
    return { text: 'Direct URL', tone: 'neutral' as const };
  });

  const showBatchName = $derived(
    (activeTab === 'fshare' && fshareValidItems.length > 1) ||
      (activeTab === 'torrent' && torrentTotalCount > 1),
  );

  const canSubmit = $derived.by(() => {
    if (submitting) return false;
    if (activeTab === 'fshare') return fshareLinks.trim().length > 0;
    if (activeTab === 'torrent') return torrentLinks.trim().length > 0 || stagedFiles.length > 0;
    return torboxUrl.trim().length > 0 || torboxRef.trim().length > 0;
  });

  const submitLabel = $derived.by(() => {
    if (submitting) return 'Queueing…';
    if (activeTab === 'fshare') {
      if (
        fshareSingleValid?.kind === 'fshare_file' ||
        fshareSingleValid?.kind === 'fshare_folder'
      ) {
        return 'Queue Fshare';
      }
      if (fshareValidItems.length > 1) return `Queue ${fshareValidItems.length} Downloads`;
      return 'Queue Download';
    }
    if (activeTab === 'torrent') {
      if (torrentTotalCount > 1) return `Queue ${torrentTotalCount} Torrents`;
      return 'Queue Torrent';
    }
    return 'Queue TorBox';
  });

  function reset() {
    fshareLinks = '';
    torrentLinks = '';
    torboxUrl = '';
    torboxRef = '';
    batchName = '';
    stagedFiles = [];
    isDragOver = false;
    error = '';
  }

  function close() {
    if (submitting) return;
    reset();
    isOpen = false;
    onClose?.();
  }

  function moveToTorrentTab() {
    const existing = torrentLinks.trim();
    const moved = fshareLinks.trim();
    torrentLinks = existing ? `${existing}\n${moved}` : moved;
    fshareLinks = '';
    error = '';
    activeTab = 'torrent';
  }

  function stageFiles(fileList: FileList | File[]) {
    error = '';
    const errors: string[] = [];
    const next = [...stagedFiles];
    for (const file of Array.from(fileList)) {
      const msg = validateTorrentFile(file);
      if (msg) {
        errors.push(msg);
        continue;
      }
      if (!next.some((f) => f.name === file.name && f.size === file.size)) {
        next.push(file);
      }
    }
    stagedFiles = next;
    if (errors.length) error = errors.join(' · ');
  }

  function handleTextareaKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
      e.preventDefault();
      void submit();
    }
  }

  async function submitFshare() {
    if (fshareItems.length === 0) {
      error = 'Paste one or more Fshare or direct HTTP URLs.';
      return;
    }
    if (fshareInvalidItems.length > 0) {
      error = fshareInvalidItems[0]!.error || `Invalid link: ${fshareInvalidItems[0]!.raw}`;
      return;
    }

    const trimmedBatch = fshareValidItems.length > 1 ? batchName.trim() : '';
    const batchId = trimmedBatch ? createClientBatchId() : undefined;
    const notifyEach = fshareValidItems.length === 1;
    submitting = true;
    try {
      let succeeded = 0;
      const failed: string[] = [];
      const messages: string[] = [];
      for (const item of fshareValidItems) {
        const res = await downloadStore.addDownload(
          {
            url: item.normalizedUrl,
            batch_id: batchId,
            batch_name: trimmedBatch || undefined,
          },
          { notify: notifyEach },
        );
        if (res.success) succeeded++;
        else {
          failed.push(item.raw);
          if (res.error && !messages.includes(res.error)) messages.push(res.error);
        }
      }
      if (!notifyEach && succeeded > 0) {
        toasts.success(`Queued ${succeeded} download${succeeded === 1 ? '' : 's'}`);
      }
      if (failed.length > 0) {
        fshareLinks = failed.join('\n');
        error = messages.join(' · ') || 'Some links could not be queued.';
        return;
      }
      close();
    } finally {
      submitting = false;
    }
  }

  async function submitTorrent() {
    if (torrentItems.length === 0 && stagedFiles.length === 0) {
      error = 'Paste a magnet link / info hash or drop a .torrent file.';
      return;
    }
    if (torrentInvalidItems.length > 0) {
      error = torrentInvalidItems[0]!.error || `Invalid link: ${torrentInvalidItems[0]!.raw}`;
      return;
    }

    const trimmedBatch = torrentTotalCount > 1 ? batchName.trim() : '';
    const batchId = trimmedBatch ? createClientBatchId() : undefined;
    const notifyEach = torrentTotalCount === 1;
    submitting = true;
    try {
      let succeeded = 0;
      const failedLinks: string[] = [];
      const remainingFiles: File[] = [];
      const messages: string[] = [];

      for (const item of torrentValidItems) {
        const res = await downloadStore.addDownload(
          {
            url: item.normalizedUrl,
            batch_id: batchId,
            batch_name: trimmedBatch || undefined,
          },
          { notify: notifyEach },
        );
        if (res.success) succeeded++;
        else {
          failedLinks.push(item.raw);
          if (res.error && !messages.includes(res.error)) messages.push(res.error);
        }
      }

      for (const file of stagedFiles) {
        let base64: string;
        try {
          base64 = arrayBufferToBase64(await file.arrayBuffer());
        } catch {
          remainingFiles.push(file);
          messages.push(`Could not read "${file.name}"`);
          continue;
        }
        const res = await downloadStore.addDownload(
          {
            url: '',
            torrent_base64: base64,
            torrent_filename: file.name,
            batch_id: batchId,
            batch_name: trimmedBatch || undefined,
          },
          { notify: notifyEach },
        );
        if (res.success) succeeded++;
        else {
          remainingFiles.push(file);
          if (res.error && !messages.includes(res.error)) messages.push(res.error);
        }
      }

      if (!notifyEach && succeeded > 0) {
        toasts.success(`Queued ${succeeded} torrent${succeeded === 1 ? '' : 's'}`);
      }
      if (failedLinks.length > 0 || remainingFiles.length > 0) {
        torrentLinks = failedLinks.join('\n');
        stagedFiles = remainingFiles;
        error = messages.join(' · ') || 'Some torrents could not be queued.';
        return;
      }
      close();
    } finally {
      submitting = false;
    }
  }

  async function submitTorbox() {
    const candidates = [torboxUrl.trim(), torboxRef.trim()].filter((v) => v.length > 0);
    if (candidates.length === 0) {
      error = 'Enter a TorBox URL, magnet link, or info hash.';
      return;
    }

    const seen: string[] = [];
    const parsed = [];
    for (const raw of candidates) {
      const item = classifyIntakeLine(raw);
      if (item.kind === 'invalid') {
        error = item.error || `Invalid TorBox input: ${raw}`;
        return;
      }
      if (seen.includes(item.normalizedUrl)) continue;
      seen.push(item.normalizedUrl);
      parsed.push(item);
    }

    const notifyEach = parsed.length === 1;
    submitting = true;
    try {
      let succeeded = 0;
      const messages: string[] = [];
      for (const item of parsed) {
        const res = await downloadStore.addDownload(
          { url: item.normalizedUrl },
          { notify: notifyEach },
        );
        if (res.success) succeeded++;
        else if (res.error && !messages.includes(res.error)) messages.push(res.error);
      }
      if (!notifyEach && succeeded > 0) {
        toasts.success(`Queued ${succeeded} TorBox download${succeeded === 1 ? '' : 's'}`);
      }
      if (messages.length > 0) {
        error = messages.join(' · ');
        return;
      }
      close();
    } finally {
      submitting = false;
    }
  }

  async function submit() {
    if (submitting) return;
    error = '';
    if (activeTab === 'fshare') {
      await submitFshare();
    } else if (activeTab === 'torrent') {
      await submitTorrent();
    } else {
      await submitTorbox();
    }
  }
</script>

<Modal
  open={visible}
  onClose={close}
  size="md"
  title="Add Download"
  subtitle={SUBTITLES[activeTab]}
  ariaLabel="Add Download"
>
  <form
    id="add-download-form"
    class="intake-form"
    onsubmit={(e) => {
      e.preventDefault();
      void submit();
    }}
  >
    <SegmentedControl
      options={TABS}
      value={activeTab}
      onChange={(next) => {
        activeTab = next;
        error = '';
      }}
      size="sm"
      ariaLabel="Download source"
    />

    <div class="intake-tab-panel">
      {#if activeTab === 'fshare'}
        <div class="source-heading">
          <CloudDownload size={18} aria-hidden="true" />
          <h3>Fshare / Direct URL</h3>
        </div>

        <label class="stack">
          <span class="field-label">URL <span class="required" aria-hidden="true">*</span></span>
          <textarea
            class="cui-field intake-textarea"
            bind:value={fshareLinks}
            rows="3"
            disabled={submitting}
            autocomplete="off"
            placeholder={FSHARE_PLACEHOLDER}
            onkeydown={handleTextareaKeydown}></textarea>
        </label>

        {#if fshareSingleBadge}
          <div class="chip-row" aria-label="Detected link type">
            <Badge tone={fshareSingleBadge.tone} size="xs" mono text={fshareSingleBadge.text} />
          </div>
        {:else if fshareChips.length > 0}
          <div class="chip-row" aria-label="Detected links">
            {#each fshareChips as chip (chip.key)}
              <Badge
                tone={badgeToneOf(chip.tone)}
                size="xs"
                mono
                text={`${chip.label}: ${chip.count}`}
              />
            {/each}
          </div>
        {/if}

        {#if fshareHasTorrentLinks}
          <div class="redirect-row">
            <span>Magnet or .torrent link detected.</span>
            <Button variant="ghost" size="sm" onClick={moveToTorrentTab}>
              Move to Torrent tab
            </Button>
          </div>
        {/if}

        <p class="hint">
          Flasharr queues Fshare &amp; direct HTTP links here. Use Torrent for magnet or .torrent
          intake.
        </p>
      {:else if activeTab === 'torrent'}
        <div class="source-heading">
          <Magnet size={18} aria-hidden="true" />
          <h3>Add Torrent</h3>
        </div>

        <label class="stack">
          <span class="field-label">Magnet / URL</span>
          <textarea
            class="cui-field intake-textarea"
            bind:value={torrentLinks}
            rows="4"
            disabled={submitting}
            autocomplete="off"
            placeholder={TORRENT_PLACEHOLDER}
            onkeydown={handleTextareaKeydown}></textarea>
        </label>

        {#if torrentChips.length > 0}
          <div class="chip-row" aria-label="Detected torrent links">
            {#each torrentChips as chip (chip.key)}
              <Badge
                tone={badgeToneOf(chip.tone)}
                size="xs"
                mono
                text={`${chip.label}: ${chip.count}`}
              />
            {/each}
          </div>
        {/if}

        <div class="stack">
          <span class="field-label">.torrent file</span>
          <button
            type="button"
            class="dropzone"
            class:is-over={isDragOver}
            disabled={submitting}
            aria-label="Drop or select .torrent files"
            onclick={() => fileInput?.click()}
            ondragenter={(e) => {
              e.preventDefault();
              if (!submitting) isDragOver = true;
            }}
            ondragover={(e) => {
              e.preventDefault();
              if (!submitting) isDragOver = true;
            }}
            ondragleave={(e) => {
              e.preventDefault();
              isDragOver = false;
            }}
            ondrop={(e) => {
              e.preventDefault();
              isDragOver = false;
              if (!submitting && e.dataTransfer?.files) stageFiles(e.dataTransfer.files);
            }}
          >
            <Upload size={20} aria-hidden="true" />
            <strong>Drop .torrent here</strong>
            <small>or click to browse · max 4 MiB per file</small>
          </button>
          <input
            bind:this={fileInput}
            type="file"
            accept=".torrent,application/x-bittorrent"
            multiple
            hidden
            onchange={(e) => {
              const input = e.currentTarget as HTMLInputElement;
              if (input.files) stageFiles(input.files);
              input.value = '';
            }}
          />
        </div>

        {#if stagedFiles.length > 0}
          <ul class="staged-list">
            {#each stagedFiles as file, idx (`${file.name}-${file.size}`)}
              <li>
                <span class="staged-name">{file.name}</span>
                <span class="staged-size">{formatTorrentSize(file.size)}</span>
                <button
                  type="button"
                  class="cui-icon-button"
                  aria-label="Remove {file.name}"
                  onclick={() => (stagedFiles = stagedFiles.filter((_, i) => i !== idx))}
                >
                  <X size={16} aria-hidden="true" />
                </button>
              </li>
            {/each}
          </ul>
        {/if}

        <p class="hint">
          Resolves via TorBox debrid when cached, or downloads with Flasharr's built-in BitTorrent
          engine.
        </p>
      {:else}
        <div class="source-heading">
          <Zap size={18} aria-hidden="true" />
          <h3>Add TorBox Download</h3>
        </div>

        <label class="stack">
          <span class="field-label">TorBox URL</span>
          <input
            type="url"
            class="cui-field mono-field"
            bind:value={torboxUrl}
            placeholder="https://dl.torbox.app/..."
            disabled={submitting}
            autocomplete="off"
          />
        </label>

        <label class="stack">
          <span class="field-label">or Magnet / Info Hash</span>
          <input
            type="text"
            class="cui-field mono-field"
            bind:value={torboxRef}
            placeholder="magnet:?xt=urn:btih:... or 40-char hash"
            disabled={submitting}
            autocomplete="off"
          />
        </label>

        {#if torboxBadge}
          <div class="chip-row" aria-label="Detected TorBox input">
            <Badge tone={torboxBadge.tone} size="xs" mono text={torboxBadge.text} />
          </div>
        {/if}

        <p class="hint">
          Use this for TorBox cached links or torrent hashes/magnets. Raw .torrent files belong in
          Torrent.
        </p>
      {/if}
    </div>

    {#if showBatchName}
      <label class="stack">
        <span class="field-label">Batch name (optional)</span>
        <input
          type="text"
          class="cui-field"
          bind:value={batchName}
          placeholder="Group these downloads under one name"
          disabled={submitting}
        />
      </label>
    {/if}

    {#if error}
      <div class="intake-error" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{error}</span>
      </div>
    {/if}
  </form>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" onClick={close} disabled={submitting}>Cancel</Button>
      <Button
        type="submit"
        variant="primary"
        loading={submitting}
        disabled={!canSubmit}
        onClick={() => void submit()}
      >
        <Download size={16} aria-hidden="true" />
        {submitLabel}
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .intake-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .intake-tab-panel {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 224px;
  }

  .source-heading {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    color: var(--cui-primary);
  }

  .source-heading h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-primary);
  }

  .stack {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-text-secondary);
  }

  .required {
    color: var(--cui-danger);
  }

  .mono-field {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }

  .intake-textarea {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    min-height: 104px;
    padding: 10px 12px;
    resize: vertical;
  }

  .hint {
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    letter-spacing: 0.02em;
    color: var(--cui-text-tertiary);
  }

  .chip-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
  }

  .redirect-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xxs) var(--cui-space-sm);
    border: 1px solid var(--cui-border-accent-soft);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-focus);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  .dropzone {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-height: 98px;
    width: 100%;
    padding: var(--cui-space-md) var(--cui-space-lg);
    border: 1px dashed color-mix(in srgb, var(--cui-primary) 36%, transparent);
    border-radius: var(--cui-radius-card);
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-input-bg));
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .dropzone:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 2px;
  }

  .dropzone strong {
    color: var(--cui-text-primary);
    font-weight: 700;
  }

  .dropzone small {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
  }

  .dropzone.is-over,
  .dropzone:hover:not(:disabled) {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-input-bg));
    color: var(--cui-text-primary);
  }

  .dropzone:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .staged-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }

  .staged-list li {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding-block: var(--cui-space-xxs);
    border-bottom: 1px solid var(--cui-line);
    font-size: var(--cui-text-xs);
  }

  .staged-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--cui-font-mono);
  }

  .staged-size {
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .intake-error {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid var(--cui-tone-danger-border);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
    font-size: var(--cui-text-xs);
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 640px) {
    .redirect-row {
      flex-direction: column;
      align-items: flex-start;
    }

    .modal-actions {
      flex-direction: column-reverse;
      width: 100%;
    }

    .modal-actions :global(button) {
      width: 100%;
    }
  }
</style>
