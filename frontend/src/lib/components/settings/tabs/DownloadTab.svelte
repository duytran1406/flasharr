<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { Button } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { systemStore } from '$lib/stores/system';

  type LinkKind = 'hardlink' | 'copy' | 'move' | 'symlink';

  interface LibrarySettingsPayload {
    movies_root: string;
    series_root: string;
    link_kind: LinkKind;
    symlink_real_base: string | null;
  }

  interface Props {
    initialDirectory: string;
    initialConcurrency: number;
    initialSegments: number;
    initialReassign: number;
    initialAutoSpeedUp: boolean;
  }

  let {
    initialDirectory,
    initialConcurrency,
    initialSegments,
    initialReassign,
    initialAutoSpeedUp,
  }: Props = $props();

  const PLACEMENT_MODES: { value: LinkKind; label: string; icon: string; summary: string }[] = [
    {
      value: 'hardlink',
      label: 'HARDLINK',
      icon: 'link',
      summary: 'Zero-copy inode link on same filesystem; keeps torrents seeding.',
    },
    {
      value: 'copy',
      label: 'COPY',
      icon: 'content_copy',
      summary: 'Independent copy across filesystems; keeps torrents seeding.',
    },
    {
      value: 'move',
      label: 'MOVE',
      icon: 'drive_file_move',
      summary: 'Relocates HTTP downloads; active torrents stay seeding-safe.',
    },
    {
      value: 'symlink',
      label: 'SYMLINK',
      icon: 'shortcut',
      summary: 'Symbolic pointer from library folder back to download root.',
    },
  ];

  // ── Download engine state ──
  let downloadPath = $state(untrack(() => initialDirectory));
  let concurrency = $state(untrack(() => initialConcurrency));
  let segmentsPerFile = $state(untrack(() => initialSegments));
  let maxReassignKib = $state(untrack(() => initialReassign));
  let autoSpeedUp = $state(untrack(() => initialAutoSpeedUp));
  let savedDownloadPath = $state(untrack(() => initialDirectory));
  let savedConcurrency = $state(untrack(() => initialConcurrency));
  let savedSegments = $state(untrack(() => initialSegments));
  let savedReassign = $state(untrack(() => initialReassign));
  let savedAutoSpeedUp = $state(untrack(() => initialAutoSpeedUp));
  let downloadMessage = $state('');
  let savingDownload = $state(false);
  let downloadError = $state('');

  // ── Library root folders & placement state ──
  let moviesRoot = $state('');
  let seriesRoot = $state('');
  let linkKind = $state<LinkKind>('move');
  let symlinkRealBase = $state<string | null>(null);
  let savedMoviesRoot = $state('');
  let savedSeriesRoot = $state('');
  let savedLinkKind = $state<LinkKind>('move');
  let loadingLibrary = $state(true);
  let savingLibrary = $state(false);
  let libraryError = $state('');
  let libraryMessage = $state('');

  const libraryUnchanged = $derived(
    moviesRoot === savedMoviesRoot && seriesRoot === savedSeriesRoot && linkKind === savedLinkKind,
  );

  function handleSliderPointerDown(event: PointerEvent) {
    const slider = event.currentTarget as HTMLElement;
    slider.setPointerCapture(event.pointerId);
    setConcurrencyFromPointer(event, slider);
  }
  function handleSliderPointerMove(event: PointerEvent) {
    const slider = event.currentTarget as HTMLElement;
    if (slider.hasPointerCapture(event.pointerId)) setConcurrencyFromPointer(event, slider);
  }
  function handleSliderPointerUp(event: PointerEvent) {
    const slider = event.currentTarget as HTMLElement;
    if (slider.hasPointerCapture(event.pointerId)) slider.releasePointerCapture(event.pointerId);
  }
  function handleSliderKeydown(event: KeyboardEvent) {
    const steps: Record<string, number> = {
      ArrowRight: 1,
      ArrowUp: 1,
      ArrowLeft: -1,
      ArrowDown: -1,
    };
    if (event.key === 'Home') concurrency = 1;
    else if (event.key === 'End') concurrency = 10;
    else if (steps[event.key])
      concurrency = Math.min(10, Math.max(1, concurrency + steps[event.key]));
    else return;
    event.preventDefault();
  }
  function setConcurrencyFromPointer(event: PointerEvent, slider: HTMLElement) {
    const rect = slider.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
    concurrency = Math.round(ratio * 9) + 1;
  }

  function validateDownloadSettings(): string {
    if (!downloadPath.trim().startsWith('/')) return 'Download path must be absolute.';
    if (!Number.isInteger(Number(concurrency)) || concurrency < 1 || concurrency > 10)
      return 'Concurrency must be between 1 and 10.';
    if (!Number.isInteger(Number(segmentsPerFile)) || segmentsPerFile < 1 || segmentsPerFile > 16)
      return 'Connections per file must be between 1 and 16.';
    if (!Number.isInteger(Number(maxReassignKib)) || maxReassignKib < 64 || maxReassignKib > 65536)
      return 'Reassignment floor must be between 64 and 65536 KiB.';
    return '';
  }

  async function saveDownloadConfig() {
    downloadError = validateDownloadSettings();
    if (downloadError) return;
    savingDownload = true;
    downloadMessage = '';
    const result = await systemStore.saveDownloadSettings({
      directory: downloadPath.trim(),
      max_concurrent: Number(concurrency),
      segments_per_file: Number(segmentsPerFile),
      max_reassign_kib: Number(maxReassignKib),
      auto_speed_up: autoSpeedUp,
    });
    savingDownload = false;
    if (!result.success) {
      downloadError = result.message || 'Failed to save download configuration.';
      return;
    }
    downloadPath = downloadPath.trim();
    savedDownloadPath = downloadPath;
    savedConcurrency = concurrency;
    savedSegments = segmentsPerFile;
    savedReassign = maxReassignKib;
    savedAutoSpeedUp = autoSpeedUp;
    downloadMessage = result.message || 'Download configuration saved.';
  }

  function validateOptionalRoot(label: string, raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed) return '';
    if (!trimmed.startsWith('/')) {
      return `${label} must be an absolute folder path starting with "/".`;
    }
    if (trimmed.split('/').includes('..')) {
      return `${label} must not contain ".." segments.`;
    }
    return '';
  }

  function validateLibrarySettings(): string {
    return (
      validateOptionalRoot('Movies root', moviesRoot) ||
      validateOptionalRoot('Series root', seriesRoot)
    );
  }

  async function loadLibraryConfig(): Promise<void> {
    loadingLibrary = true;
    libraryError = '';
    try {
      const data = await api.get<LibrarySettingsPayload>('/api/settings/library');
      moviesRoot = data.movies_root ?? '';
      seriesRoot = data.series_root ?? '';
      linkKind = data.link_kind ?? 'move';
      symlinkRealBase = data.symlink_real_base ?? null;
      savedMoviesRoot = moviesRoot;
      savedSeriesRoot = seriesRoot;
      savedLinkKind = linkKind;
    } catch (err) {
      libraryError =
        err instanceof ApiError
          ? `Could not load library placement settings: ${err.message}`
          : 'Could not load library placement settings. Click Retry.';
    } finally {
      loadingLibrary = false;
    }
  }

  async function saveLibraryConfig(): Promise<void> {
    libraryError = validateLibrarySettings();
    if (libraryError) return;

    savingLibrary = true;
    libraryMessage = '';
    try {
      const payload: LibrarySettingsPayload = {
        movies_root: moviesRoot.trim(),
        series_root: seriesRoot.trim(),
        link_kind: linkKind,
        symlink_real_base: symlinkRealBase,
      };
      const saved = await api.put<LibrarySettingsPayload>('/api/settings/library', payload);
      moviesRoot = saved.movies_root;
      seriesRoot = saved.series_root;
      linkKind = saved.link_kind;
      symlinkRealBase = saved.symlink_real_base;
      savedMoviesRoot = saved.movies_root;
      savedSeriesRoot = saved.series_root;
      savedLinkKind = saved.link_kind;
      libraryMessage = 'Library root folders and placement mode saved.';
    } catch (err) {
      libraryError =
        err instanceof ApiError
          ? err.message
          : 'Failed to save library root folders. Check the folder paths and try again.';
    } finally {
      savingLibrary = false;
    }
  }

  onMount(() => {
    void loadLibraryConfig();
  });
</script>

<article class="bento-card bento-download" aria-labelledby="download-engine-title">
  <div class="bento-head cyan-accent">
    <span class="material-icons" aria-hidden="true">speed</span>
    <h2 id="download-engine-title">DOWNLOAD ENGINE</h2>
  </div>
  <div class="card-banner cyan-banner">
    <div class="banner-dots"></div>
    <div class="banner-logo-ring download-logo">
      <img src="/images/flasharr_logo.png" alt="Flasharr" />
    </div>
  </div>
  <div class="bento-body dl-body">
    <div class="dl-section">
      <label class="dl-path-field" for="b-dl-path"
        ><span class="dl-path-label"
          ><span class="material-icons" aria-hidden="true">folder_open</span>DOWNLOAD ROOT</span
        ><input
          id="b-dl-path"
          class="dl-path-input"
          bind:value={downloadPath}
          placeholder="/appData/downloads"
          aria-invalid={!!downloadError}
        /></label
      >
    </div>
    <div class="dl-section dl-section--conc dl-section--sep">
      <div class="dl-conc-hud">
        <span class="dl-conc-label">CONCURRENCY</span>
        <div
          class="dl-dot-slider"
          role="slider"
          aria-label="Concurrent downloads"
          aria-valuemin="1"
          aria-valuemax="10"
          aria-valuenow={concurrency}
          tabindex="0"
          style={`--pct:${(concurrency - 1) / 9}`}
          onpointerdown={handleSliderPointerDown}
          onpointermove={handleSliderPointerMove}
          onpointerup={handleSliderPointerUp}
          onpointercancel={handleSliderPointerUp}
          onkeydown={handleSliderKeydown}
        >
          <div class="dl-dots" aria-hidden="true">
            {#each Array.from({ length: 10 }, (_, i) => i) as index (index)}<span
                class="dl-dot"
                class:lit={index < concurrency}
                class:hidden={index === concurrency - 1}
                style={`left:calc(${index / 9} * (100% - 40px) + 16px)`}
              ></span>{/each}
          </div>
          <span class="dl-thumb-orb" aria-hidden="true">{concurrency}</span>
        </div>
      </div>
    </div>
    <div class="dl-section dl-section--conc dl-section--sep dl-fields-stack">
      <label class="dl-path-field" for="b-dl-segments"
        ><span class="dl-path-label">CONNECTIONS PER FILE</span><input
          id="b-dl-segments"
          class="dl-path-input"
          type="number"
          min="1"
          max="16"
          bind:value={segmentsPerFile}
          aria-invalid={!!downloadError}
        /></label
      >
      <label class="dl-path-field" for="b-dl-reassign"
        ><span class="dl-path-label">REASSIGN FLOOR (KiB)</span><input
          id="b-dl-reassign"
          class="dl-path-input"
          type="number"
          min="64"
          max="65536"
          bind:value={maxReassignKib}
          aria-invalid={!!downloadError}
        /></label
      >
      <label class="dl-checkbox-field" for="b-dl-autospeed"
        ><input id="b-dl-autospeed" type="checkbox" bind:checked={autoSpeedUp} /><span
          class="dl-path-label">AUTO SPEED UP (DEFERRED)</span
        ></label
      >
    </div>
    {#if downloadError}
      <p class="settings-result error" role="alert">{downloadError}</p>
    {:else if downloadMessage}
      <p class="settings-result success" role="status">{downloadMessage}</p>
    {/if}
    <div class="compact-actions">
      <Button
        accent="var(--cui-primary)"
        icon="save"
        width="100%"
        loading={savingDownload}
        disabled={savingDownload ||
          (downloadPath === savedDownloadPath &&
            concurrency === savedConcurrency &&
            segmentsPerFile === savedSegments &&
            maxReassignKib === savedReassign &&
            autoSpeedUp === savedAutoSpeedUp)}
        onclick={saveDownloadConfig}>APPLY ENGINE</Button
      >
    </div>
  </div>
</article>

<article class="bento-card bento-library" aria-labelledby="library-roots-title">
  <div class="bento-head cyan-accent">
    <span class="material-icons" aria-hidden="true">account_tree</span>
    <h2 id="library-roots-title">LIBRARY ROOT FOLDERS &amp; PLACEMENT</h2>
  </div>

  <div class="bento-body dl-body">
    {#if loadingLibrary}
      <div class="dl-section">
        <p class="library-hint" aria-live="polite">Loading library root folder settings…</p>
      </div>
    {:else}
      <div class="dl-section dl-fields-stack">
        <label class="dl-path-field" for="b-lib-movies-root">
          <span class="dl-path-label">
            <span class="material-icons" aria-hidden="true">movie</span>MOVIES ROOT
          </span>
          <input
            id="b-lib-movies-root"
            class="dl-path-input"
            bind:value={moviesRoot}
            placeholder="/media/movies"
            aria-invalid={!!libraryError}
          />
          <span class="library-hint">
            Absolute folder where finished movies are placed. Leave empty to keep in download root.
          </span>
        </label>

        <label class="dl-path-field" for="b-lib-series-root">
          <span class="dl-path-label">
            <span class="material-icons" aria-hidden="true">live_tv</span>SERIES ROOT
          </span>
          <input
            id="b-lib-series-root"
            class="dl-path-input"
            bind:value={seriesRoot}
            placeholder="/media/tv"
            aria-invalid={!!libraryError}
          />
          <span class="library-hint">
            Absolute folder where finished series episodes are placed. Leave empty to skip
            placement.
          </span>
        </label>
      </div>

      <div class="dl-section dl-section--sep dl-section--conc">
        <span class="dl-path-label" id="placement-mode-label">
          <span class="material-icons" aria-hidden="true">swap_horiz</span>PLACEMENT MODE
        </span>
        <div class="placement-grid" role="radiogroup" aria-labelledby="placement-mode-label">
          {#each PLACEMENT_MODES as mode (mode.value)}
            {@const selected = linkKind === mode.value}
            <button
              type="button"
              class="placement-option"
              class:selected
              role="radio"
              aria-checked={selected}
              onclick={() => {
                linkKind = mode.value;
                libraryMessage = '';
              }}
            >
              <span class="placement-head">
                <span class="material-icons" aria-hidden="true">{mode.icon}</span>
                <b>{mode.label}</b>
              </span>
              <span class="placement-summary">{mode.summary}</span>
            </button>
          {/each}
        </div>
      </div>

      {#if libraryError}
        <div class="library-error-row" role="alert">
          <p class="settings-result error">{libraryError}</p>
          <Button variant="ghost" size="sm" icon="refresh" onclick={() => void loadLibraryConfig()}
            >RETRY</Button
          >
        </div>
      {:else if libraryMessage}
        <p class="settings-result success" role="status">{libraryMessage}</p>
      {/if}

      <div class="compact-actions">
        <Button
          accent="var(--cui-primary)"
          icon="save"
          width="100%"
          loading={savingLibrary}
          disabled={savingLibrary || libraryUnchanged}
          onclick={() => void saveLibraryConfig()}>SAVE LIBRARY ROOTS</Button
        >
      </div>
    {/if}
  </div>
</article>

<style>
  .bento-download,
  .bento-library {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
  }

  .bento-download .bento-head h2,
  .bento-library .bento-head h2 {
    flex: 1;
    margin: 0;
    color: var(--cui-text-primary);
    font-size: 0.75rem;
    font-weight: 800;
    letter-spacing: 0.12em;
  }

  .cyan-banner {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-primary) 15%, transparent),
      color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-1)) 55%,
      var(--cui-surface-1)
    );
  }

  .download-logo img {
    filter: drop-shadow(0 0 10px color-mix(in srgb, var(--cui-primary) 70%, transparent))
      drop-shadow(0 0 20px color-mix(in srgb, var(--cui-primary) 30%, transparent));
  }

  .dl-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0;
    padding: 0;
  }

  .dl-section {
    padding: 0.85rem;
  }

  .dl-section--sep {
    border-top: 1px solid var(--cui-glass-border);
  }

  .dl-section--conc {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .dl-fields-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .dl-path-field,
  .dl-conc-hud {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .dl-checkbox-field {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: 36px;
    cursor: pointer;
  }

  .dl-path-label,
  .dl-conc-label {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    color: var(--cui-text-tertiary);
    font: 700 0.68rem/1 var(--cui-font-mono);
    letter-spacing: 0.12em;
  }

  .dl-path-label .material-icons {
    color: var(--cui-primary);
    font-size: 1rem;
  }

  .dl-path-input {
    width: 100%;
    box-sizing: border-box;
    min-height: 40px;
    padding: 0.6rem 0.65rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 20%, var(--cui-glass-border));
    outline: none;
    background: color-mix(in srgb, var(--cui-primary) 3%, var(--cui-surface-0));
    color: var(--cui-text-primary);
    font: 0.82rem var(--cui-font-mono);
  }

  .dl-path-input:focus-visible {
    border-color: color-mix(in srgb, var(--cui-primary) 60%, transparent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 14%, transparent);
  }

  .library-hint {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: 0.72rem;
    line-height: 1.4;
  }

  .placement-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .placement-option {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-xxs);
    min-height: 44px;
    padding: var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    text-align: left;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast),
      background var(--cui-duration-fast),
      color var(--cui-duration-fast);
  }

  .placement-option:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .placement-option.selected {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 11%, var(--cui-surface-0));
    color: var(--cui-text-primary);
    box-shadow: var(--cui-glow-primary);
  }

  .placement-head {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    font: 800 0.72rem/1 var(--cui-font-mono);
    letter-spacing: 0.08em;
  }

  .placement-head .material-icons {
    color: var(--cui-primary);
    font-size: 0.95rem;
  }

  .placement-summary {
    color: var(--cui-text-tertiary);
    font-size: 0.68rem;
    line-height: 1.35;
  }

  .placement-option.selected .placement-summary {
    color: var(--cui-text-secondary);
  }

  .dl-dot-slider {
    position: relative;
    display: flex;
    align-items: center;
    height: 48px;
    cursor: col-resize;
    touch-action: none;
    outline: none;
    user-select: none;
  }

  .dl-dot-slider:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .dl-dot-slider::before {
    content: '';
    position: absolute;
    right: 22px;
    left: 22px;
    top: 50%;
    height: 2px;
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-primary) 55%, transparent) 0% calc(var(--pct) * 100%),
      var(--cui-glass-border) calc(var(--pct) * 100%)
    );
    transform: translateY(-50%);
  }

  .dl-dots {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .dl-dot {
    position: absolute;
    top: 50%;
    width: 8px;
    height: 8px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-glass-border);
    transform: translateY(-50%);
  }

  .dl-dot.lit {
    background: var(--cui-primary);
    box-shadow: 0 0 9px color-mix(in srgb, var(--cui-primary) 75%, transparent);
  }

  .dl-dot.hidden {
    opacity: 0;
  }

  .dl-thumb-orb {
    position: absolute;
    z-index: 1;
    top: 50%;
    left: calc(var(--pct) * (100% - 40px));
    display: grid;
    width: 40px;
    height: 40px;
    place-items: center;
    border: 2px solid var(--cui-primary);
    border-radius: var(--cui-radius-full);
    background: radial-gradient(
      circle at 38% 32%,
      color-mix(in srgb, var(--cui-primary) 24%, var(--cui-surface-2)),
      var(--cui-surface-1)
    );
    box-shadow: 0 0 16px color-mix(in srgb, var(--cui-primary) 35%, transparent);
    color: var(--cui-primary);
    font: 900 1rem var(--cui-font-mono);
    transform: translateY(-50%);
    pointer-events: none;
  }

  .library-error-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0 0.85rem;
  }

  :global(.settings-panel) .dl-body > .settings-result {
    padding: 0 0.85rem;
  }

  :global(.settings-panel) .dl-body > .compact-actions {
    padding: 0.4rem 0.85rem 0.85rem;
  }

  :global(.settings-panel) .dl-body > .compact-actions :global(.flasharr-btn) {
    min-height: 44px;
  }

  .settings-result {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .settings-result.success {
    color: var(--cui-success);
  }

  .settings-result.error {
    color: var(--cui-danger);
  }

  .compact-actions {
    display: flex;
    gap: 0.4rem;
    margin-top: auto;
    padding-top: 0.6rem;
  }

  .compact-actions :global(.flasharr-btn) {
    height: 44px;
    min-height: 44px;
    box-sizing: border-box;
  }

  @media (max-width: 560px) {
    .placement-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .dl-dot,
    .dl-thumb-orb,
    .placement-option {
      transition: none;
    }
  }
</style>
