<script lang="ts">
  import { BadgeCheck, CircleAlert, Radar, X, Zap } from 'lucide-svelte';
  /**
   * Existing-Disk Media Scanner & Naming Summary Card + Modal (`DiskScannerCard.svelte`).
   * Concise storage & naming summary tile on `/arr/settings` that launches the
   * 1-Click Disk Adoption & Media Naming inspector inside `@media-set/core-ui` `<Modal>`.
   */
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { LibraryDiskScanRequest } from '$lib/api/generated/LibraryDiskScanRequest';
  import type { LibraryDiskScanResponse } from '$lib/api/generated/LibraryDiskScanResponse';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import { toasts } from '$lib/stores/toasts';

  type ScanScopeOption = 'all' | 'movie' | 'series';

  interface Props {
    mediaScope: 'movie' | 'series';
    folders: RootFolderDto[];
    onScanComplete?: () => Promise<void> | void;
  }

  let { mediaScope, folders, onScanComplete }: Props = $props();

  let modalOpen = $state(false);
  let scanScope = $state<ScanScopeOption>('all');
  let scanPathOverride = $state('');
  let scanningDisk = $state(false);
  let scanError = $state('');
  let scanResult = $state<LibraryDiskScanResponse | null>(null);
  let showAllUnmatched = $state(false);

  const namingTemplate = $derived(
    mediaScope === 'movie'
      ? '{Movie Title} ({Release Year})/{Movie Title} ({Release Year}) [{Quality}].mkv'
      : '{Series Title} ({Year})/Season {00}/{Series Title} - S{00}E{00} - {Episode Title}.mkv',
  );

  function extractError(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message;
    if (err instanceof Error && err.message.trim()) return err.message;
    return fallback;
  }

  function validateFolderPath(raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed) return '';
    if (!trimmed.startsWith('/')) {
      return 'Custom folder path must be an absolute path starting with "/".';
    }
    if (trimmed.split('/').includes('..')) {
      return 'Custom folder path must not contain ".." parent traversal segments.';
    }
    return '';
  }

  async function runExistingDiskScan(): Promise<void> {
    scanError = '';
    const trimmedPath = scanPathOverride.trim();
    if (trimmedPath) {
      const pathProblem = validateFolderPath(trimmedPath);
      if (pathProblem) {
        scanError = pathProblem;
        return;
      }
    }
    let effectiveKind: ScanScopeOption = scanScope;
    if (trimmedPath && effectiveKind === 'all') {
      const matchesKnownRoot = folders.some(
        (rf) => trimmedPath === rf.path || trimmedPath.startsWith(`${rf.path}/`),
      );
      if (!matchesKnownRoot) effectiveKind = mediaScope;
    }
    const payload: LibraryDiskScanRequest = {
      kind: effectiveKind,
      ...(trimmedPath ? { path: trimmedPath } : {}),
    };
    scanningDisk = true;
    showAllUnmatched = false;
    try {
      const res = await api.post<LibraryDiskScanResponse>('/api/library/scan', payload);
      scanResult = res;
      toasts.success(
        `Disk scan complete: ${res.files_adopted} files, ${res.movies_adopted} movies, ${res.series_adopted} series, ${res.subtitles_linked} subtitles adopted.`,
      );
      await onScanComplete?.();
    } catch (err) {
      scanError = extractError(
        err,
        'Disk folder scan failed. Register at least one library folder or enter a readable container path.',
      );
    } finally {
      scanningDisk = false;
    }
  }
</script>

<article class="summary-tile" aria-labelledby="disk-scanner-heading">
  <div class="tile-halftone" aria-hidden="true"></div>

  <header class="tile-head">
    <div class="tile-title-row">
      <span class="tile-icon"><Radar size={18} aria-hidden="true" /></span>
      <h3 id="disk-scanner-heading">Disk Adoption &amp; Media Naming</h3>
    </div>
    <Badge
      variant={scanResult ? 'success' : 'info'}
      size="xs"
      text={scanResult ? `${scanResult.files_adopted} PROBED` : 'IN-PLACE SCAN'}
    />
  </header>

  <div class="tile-body">
    <p class="tile-desc">
      Adopts pre-existing media in place, probes video/HDR/audio tracks, and links
      <code>.vi.srt</code> / <code>.en.srt</code> sidecars automatically.
    </p>

    <div class="naming-preview-box">
      <span class="naming-caption">CANONICAL PLACEMENT &amp; SIDECAR NAMING</span>
      <code class="naming-code" title={namingTemplate}>{namingTemplate}</code>
    </div>

    {#if scanResult}
      <div class="last-scan-strip">
        <span>Movies: <b>{scanResult.movies_adopted}</b></span>
        <span>Series: <b>{scanResult.series_adopted}</b></span>
        <span>Files: <b>{scanResult.files_adopted}</b></span>
        <span>Subs: <b>{scanResult.subtitles_linked}</b></span>
      </div>
    {/if}
  </div>

  <footer class="tile-footer">
    <Button
      variant="ghost"
      size="sm"
      loading={scanningDisk}
      disabled={scanningDisk || folders.length === 0}
      onclick={() => void runExistingDiskScan()}
      ><Zap size={16} aria-hidden="true" />
      Quick Scan All
    </Button>
    <Button variant="primary" size="sm" onclick={() => (modalOpen = true)}
      ><Radar size={16} aria-hidden="true" />
      Disk Scanner
    </Button>
  </footer>
</article>

<Modal
  open={modalOpen}
  onClose={() => {
    if (!scanningDisk) modalOpen = false;
  }}
  maxWidth="760px"
  accent="var(--cui-primary)"
  ariaLabel="Existing-Disk Media Scanner & Naming Rules"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><Radar size={18} aria-hidden="true" /></span>
          <h3>1-Click Existing-Disk Library Adoption &amp; Naming</h3>
        </div>
        <p class="modal-sub">
          Scan folders to match titles, probe resolution/codec/HDR streams, and link
          <code>.vi.srt</code> / <code>.en.srt</code> subtitles without moving existing files.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close disk scanner dialog"
        disabled={scanningDisk}
        onclick={() => (modalOpen = false)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <div class="modal-stack">
    <div class="naming-rules-panel">
      <span class="field-caption">STANDARDIZED PLACEMENT &amp; SUBTITLE SIDECAR FORMAT</span>
      <div class="naming-grid">
        <div class="naming-item">
          <small>MOVIES</small>
          <code>{'{Movie Title} ({Year})/{Movie Title} ({Year}) [{Quality}].mkv'}</code>
        </div>
        <div class="naming-item">
          <small>TV SERIES</small>
          <code>{'{Series Title} ({Year})/Season {00}/{Series} - S{00}E{00}.mkv'}</code>
        </div>
        <div class="naming-item">
          <small>SUBTITLE SIDECARS</small>
          <code>&lt;video_stem&gt;.vi.srt · &lt;video_stem&gt;.en.srt</code>
        </div>
      </div>
    </div>

    <div class="scan-controls-grid">
      <label class="field-col" for="disk-scan-scope">
        <span class="field-caption">WHAT TO SCAN</span>
        <select id="disk-scan-scope" class="cyber-select" bind:value={scanScope}>
          <option value="all">All Library Folders (Movies &amp; TV Series)</option>
          <option value="movie">Movie Folders Only</option>
          <option value="series">TV Series Folders Only</option>
        </select>
      </label>

      <label class="field-col" for="disk-scan-path">
        <span class="field-caption">OPTIONAL CUSTOM FOLDER PATH</span>
        <input
          id="disk-scan-path"
          class="cyber-input"
          type="text"
          bind:value={scanPathOverride}
          placeholder="Leave blank to scan all registered folders"
          autocomplete="off"
        />
      </label>
    </div>

    <div>
      <Button
        variant="primary"
        size="md"
        width="100%"
        loading={scanningDisk}
        disabled={scanningDisk}
        onclick={() => void runExistingDiskScan()}
        ><Radar size={16} aria-hidden="true" />
        Scan Existing Disk Folders
      </Button>
    </div>

    {#if scanError}
      <div class="inline-alert" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{scanError}</span>
      </div>
    {/if}

    {#if scanResult}
      <div class="scan-report" aria-live="polite" data-testid="disk-scan-report">
        <div class="scan-metrics-grid">
          <div class="scan-stat">
            <span class="stat-val">{scanResult.movies_adopted}</span>
            <span class="stat-lbl">MOVIES ADOPTED</span>
          </div>
          <div class="scan-stat">
            <span class="stat-val">{scanResult.series_adopted}</span>
            <span class="stat-lbl">SERIES ADOPTED</span>
          </div>
          <div class="scan-stat">
            <span class="stat-val">{scanResult.episodes_linked}</span>
            <span class="stat-lbl">EPISODES LINKED</span>
          </div>
          <div class="scan-stat">
            <span class="stat-val">{scanResult.files_adopted}</span>
            <span class="stat-lbl">FILES PROBED</span>
          </div>
          <div class="scan-stat highlight">
            <span class="stat-val">{scanResult.subtitles_linked}</span>
            <span class="stat-lbl">.VI / .EN SUBS LINKED</span>
          </div>
          <div class="scan-stat muted">
            <span class="stat-val">{scanResult.skipped_existing}</span>
            <span class="stat-lbl">ALREADY TRACKED</span>
          </div>
        </div>

        {#if scanResult.unmatched_files.length === 0}
          <div class="unmatched-clear">
            <BadgeCheck size={16} aria-hidden="true" />
            <span>
              Every discovered video file passed stream verification and matched your library
              catalog cleanly.
            </span>
          </div>
        {:else}
          {@const visibleUnmatched = showAllUnmatched
            ? scanResult.unmatched_files
            : scanResult.unmatched_files.slice(0, 12)}
          <div class="unmatched-panel">
            <div class="unmatched-head">
              <strong>Unmatched Disk Files ({scanResult.unmatched_files.length})</strong>
              {#if scanResult.unmatched_files.length > 12}
                <Button
                  variant="ghost"
                  size="sm"
                  onclick={() => (showAllUnmatched = !showAllUnmatched)}
                >
                  {showAllUnmatched
                    ? 'Show First 12'
                    : `Show All ${scanResult.unmatched_files.length}`}
                </Button>
              {/if}
            </div>
            <ul class="unmatched-list">
              {#each visibleUnmatched as item (item.path)}
                <li class="unmatched-row">
                  <div class="unmatched-top">
                    <Badge variant="warning" size="xs" text={item.kind.toUpperCase()} />
                    <code class="unmatched-path">{item.path}</code>
                  </div>
                  <div class="unmatched-meta">
                    {#if item.parsed_title}
                      <span>
                        Parsed:
                        <b>{item.parsed_title}{item.parsed_year ? ` (${item.parsed_year})` : ''}</b>
                      </span>
                      <span>·</span>
                    {/if}
                    <span>{item.reason}</span>
                  </div>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-footer-actions">
      <Button
        variant="primary"
        size="sm"
        disabled={scanningDisk}
        onclick={() => (modalOpen = false)}
      >
        Done
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .summary-tile {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
    background: var(--cui-glass);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .tile-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
  }

  .summary-tile > :not(.tile-halftone) {
    position: relative;
    z-index: var(--cui-z-base);
  }

  .tile-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 75%
    );
  }

  .tile-title-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .tile-icon {
    color: var(--cui-primary);
    font-size: 1.15rem;
    flex-shrink: 0;
  }

  .tile-title-row h3 {
    margin: 0;
    font: 700 0.92rem/1.25 var(--cui-font-heading);
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tile-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: 0.85rem 1rem;
    min-width: 0;
  }

  .tile-desc {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .tile-desc code,
  .modal-sub code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .naming-preview-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0.5rem 0.65rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    min-width: 0;
  }

  .naming-caption,
  .field-caption {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .naming-code {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .last-scan-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 0.4rem 0.6rem;
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
  }

  .last-scan-strip b {
    color: var(--cui-secondary);
    font-variant-numeric: tabular-nums;
  }

  .tile-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: 0.65rem 1rem;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 65%, transparent);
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
    flex-wrap: wrap;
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

  .naming-rules-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-surface, 10px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .naming-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: var(--cui-space-xs);
  }

  .naming-item {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .naming-item small {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
  }

  .naming-item code {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-primary);
    overflow-wrap: anywhere;
  }

  .scan-controls-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 240px), 1fr));
    gap: var(--cui-space-sm);
  }

  .field-col {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .cyber-input,
  .cyber-select {
    min-height: var(--cui-touch-min);
    padding: 0 0.8rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    min-width: 0;
  }

  .cyber-select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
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

  .scan-report {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-surface, 10px);
    background: var(--cui-surface-2);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
  }

  .scan-metrics-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(110px, 1fr));
    gap: var(--cui-space-xs);
  }

  .scan-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0.5rem 0.65rem;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }

  .scan-stat.highlight {
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
  }

  .stat-val {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-lg);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
  }

  .scan-stat.highlight .stat-val {
    color: var(--cui-secondary);
  }

  .scan-stat.muted .stat-val {
    color: var(--cui-text-secondary);
  }

  .stat-lbl {
    font-family: var(--cui-font-mono);
    font-size: 0.6rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--cui-text-tertiary);
  }

  .unmatched-clear {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-size: var(--cui-text-xs);
    color: var(--cui-secondary);
  }

  .unmatched-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .unmatched-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    font-size: var(--cui-text-xs);
  }

  .unmatched-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
    max-height: 220px;
    overflow-y: auto;
  }

  .unmatched-row {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 0.4rem 0.6rem;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }

  .unmatched-top,
  .unmatched-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 0.7rem;
    color: var(--cui-text-secondary);
  }

  .unmatched-path {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .modal-footer-actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
