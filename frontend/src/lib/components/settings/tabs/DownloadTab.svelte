<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<!-- Lucian UX/UI Prompt #250 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#250 -->
<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { Button } from '@media-set/core-ui';
  import UnsavedChangesBar from '$lib/components/settings/UnsavedChangesBar.svelte';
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
  let seedRatioLimit = $state(1.0);
  let seedTimeMinutes = $state(0);
  let cleanupStagingOnSeedStop = $state(true);
  let savedDownloadPath = $state(untrack(() => initialDirectory));
  let savedConcurrency = $state(untrack(() => initialConcurrency));
  let savedSegments = $state(untrack(() => initialSegments));
  let savedReassign = $state(untrack(() => initialReassign));
  let savedAutoSpeedUp = $state(untrack(() => initialAutoSpeedUp));
  let savedSeedRatioLimit = $state(1.0);
  let savedSeedTimeMinutes = $state(0);
  let savedCleanupStaging = $state(true);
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

  const libraryDirtyCount = $derived(
    (moviesRoot !== savedMoviesRoot ? 1 : 0) +
      (seriesRoot !== savedSeriesRoot ? 1 : 0) +
      (linkKind !== savedLinkKind ? 1 : 0),
  );
  const libraryUnchanged = $derived(libraryDirtyCount === 0);

  const downloadDirtyCount = $derived(
    (downloadPath !== savedDownloadPath ? 1 : 0) +
      (concurrency !== savedConcurrency ? 1 : 0) +
      (segmentsPerFile !== savedSegments ? 1 : 0) +
      (maxReassignKib !== savedReassign ? 1 : 0) +
      (autoSpeedUp !== savedAutoSpeedUp ? 1 : 0) +
      (Number(seedRatioLimit) !== Number(savedSeedRatioLimit) ? 1 : 0) +
      (Number(seedTimeMinutes) !== Number(savedSeedTimeMinutes) ? 1 : 0) +
      (cleanupStagingOnSeedStop !== savedCleanupStaging ? 1 : 0),
  );

  let downloadSavedOk = $state(false);
  let downloadFlash = $state(false);
  let librarySavedOk = $state(false);
  let libraryFlash = $state(false);
  let dlOkTimer: ReturnType<typeof setTimeout> | null = null;
  let dlFlashTimer: ReturnType<typeof setTimeout> | null = null;
  let libOkTimer: ReturnType<typeof setTimeout> | null = null;
  let libFlashTimer: ReturnType<typeof setTimeout> | null = null;

  function discardDownloadChanges() {
    downloadPath = savedDownloadPath;
    concurrency = savedConcurrency;
    segmentsPerFile = savedSegments;
    maxReassignKib = savedReassign;
    autoSpeedUp = savedAutoSpeedUp;
    seedRatioLimit = savedSeedRatioLimit;
    seedTimeMinutes = savedSeedTimeMinutes;
    cleanupStagingOnSeedStop = savedCleanupStaging;
    downloadError = '';
    downloadMessage = '';
    if (dlFlashTimer) clearTimeout(dlFlashTimer);
    downloadFlash = false;
    queueMicrotask(() => {
      downloadFlash = true;
      dlFlashTimer = setTimeout(() => {
        downloadFlash = false;
        dlFlashTimer = null;
      }, 800);
    });
  }

  function discardLibraryChanges() {
    moviesRoot = savedMoviesRoot;
    seriesRoot = savedSeriesRoot;
    linkKind = savedLinkKind;
    libraryError = '';
    libraryMessage = '';
    if (libFlashTimer) clearTimeout(libFlashTimer);
    libraryFlash = false;
    queueMicrotask(() => {
      libraryFlash = true;
      libFlashTimer = setTimeout(() => {
        libraryFlash = false;
        libFlashTimer = null;
      }, 800);
    });
  }

  onDestroy(() => {
    if (dlOkTimer) clearTimeout(dlOkTimer);
    if (dlFlashTimer) clearTimeout(dlFlashTimer);
    if (libOkTimer) clearTimeout(libOkTimer);
    if (libFlashTimer) clearTimeout(libFlashTimer);
  });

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
    if (!Number.isFinite(Number(seedRatioLimit)) || Number(seedRatioLimit) < 0)
      return 'Seed ratio limit must be 0 or greater.';
    if (!Number.isInteger(Number(seedTimeMinutes)) || Number(seedTimeMinutes) < 0)
      return 'Seed time limit must be 0 or a positive integer in minutes.';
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
      seed_ratio_limit: Number(seedRatioLimit),
      seed_time_minutes: Number(seedTimeMinutes),
      cleanup_staging_on_seed_stop: cleanupStagingOnSeedStop,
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
    savedSeedRatioLimit = Number(seedRatioLimit);
    savedSeedTimeMinutes = Number(seedTimeMinutes);
    savedCleanupStaging = cleanupStagingOnSeedStop;
    downloadMessage = result.message || 'Download configuration saved.';
    if (dlOkTimer) clearTimeout(dlOkTimer);
    downloadSavedOk = true;
    dlOkTimer = setTimeout(() => {
      downloadSavedOk = false;
      dlOkTimer = null;
    }, 900);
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
      if (libOkTimer) clearTimeout(libOkTimer);
      librarySavedOk = true;
      libOkTimer = setTimeout(() => {
        librarySavedOk = false;
        libOkTimer = null;
      }, 900);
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
    api
      .get<{
        seed_ratio_limit?: number;
        seed_time_minutes?: number;
        cleanup_staging_on_seed_stop?: boolean;
      }>('/api/settings/downloads')
      .then((dl) => {
        seedRatioLimit = dl.seed_ratio_limit ?? 1.0;
        seedTimeMinutes = dl.seed_time_minutes ?? 0;
        cleanupStagingOnSeedStop = dl.cleanup_staging_on_seed_stop ?? true;
        savedSeedRatioLimit = seedRatioLimit;
        savedSeedTimeMinutes = seedTimeMinutes;
        savedCleanupStaging = cleanupStagingOnSeedStop;
      })
      .catch(() => {});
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
  <UnsavedChangesBar
    dirtyCount={downloadDirtyCount}
    saving={savingDownload}
    savedOk={downloadSavedOk}
    warnMessage={downloadError}
    onDiscard={discardDownloadChanges}
    onSave={saveDownloadConfig}
  />
  <div class="bento-body dl-body" class:is-flash={downloadFlash}>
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
      <label class="dl-checkbox-field u433-row" for="b-dl-autospeed">
        <input id="b-dl-autospeed" class="u433-in" type="checkbox" bind:checked={autoSpeedUp} />
        <span class="u433-cb" aria-hidden="true">
          <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
        </span>
        <span class="dl-path-label">AUTO SPEED UP (DEFERRED)</span>
      </label>
    </div>
    <div class="dl-section dl-section--conc dl-section--sep dl-fields-stack">
      <label class="dl-path-field" for="b-dl-seed-ratio"
        ><span class="dl-path-label">BITTORRENT SEED RATIO LIMIT (0 = STOP ON IMPORT)</span><input
          id="b-dl-seed-ratio"
          class="dl-path-input"
          type="number"
          min="0"
          max="50"
          step="0.1"
          bind:value={seedRatioLimit}
          aria-invalid={!!downloadError}
        /></label
      >
      <label class="dl-path-field" for="b-dl-seed-time"
        ><span class="dl-path-label">SEED TIME GOAL (MINUTES, 0 = RATIO ONLY)</span><input
          id="b-dl-seed-time"
          class="dl-path-input"
          type="number"
          min="0"
          max="43200"
          step="15"
          bind:value={seedTimeMinutes}
          aria-invalid={!!downloadError}
        /></label
      >
      <label class="dl-checkbox-field u433-row" for="b-dl-seed-cleanup">
        <input
          id="b-dl-seed-cleanup"
          class="u433-in"
          type="checkbox"
          bind:checked={cleanupStagingOnSeedStop}
        />
        <span class="u433-cb" aria-hidden="true">
          <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
        </span>
        <span class="dl-path-label">CLEAN UP HARDLINKED STAGING COPY AFTER SEED GOAL</span>
      </label>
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
        disabled={savingDownload || downloadDirtyCount === 0}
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

  {#if !loadingLibrary}
    <UnsavedChangesBar
      dirtyCount={libraryDirtyCount}
      saving={savingLibrary}
      savedOk={librarySavedOk}
      warnMessage={libraryError}
      onDiscard={discardLibraryChanges}
      onSave={saveLibraryConfig}
    />
  {/if}

  <div class="bento-body dl-body" class:is-flash={libraryFlash}>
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
    border-color: color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
  }

  .bento-download .bento-head,
  .bento-library .bento-head {
    border-left: none;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 75%
    );
  }

  .bento-download .bento-head h2,
  .bento-library .bento-head h2 {
    flex: 1;
    margin: 0;
    color: var(--cui-text-primary);
    font: 800 0.76rem/1.2 var(--cui-font-heading);
    letter-spacing: 0.1em;
  }

  .card-banner {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 68px;
    flex-shrink: 0;
    overflow: hidden;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .banner-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 70%);
  }

  .banner-logo-ring {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
  }

  .cyan-banner {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-primary) 14%, transparent),
      color-mix(in srgb, var(--cui-primary) 5%, var(--cui-surface-1)) 55%,
      var(--cui-surface-1)
    );
  }

  .download-logo img {
    width: 42px;
    height: 42px;
    object-fit: contain;
    filter: drop-shadow(0 0 10px color-mix(in srgb, var(--cui-primary) 65%, transparent))
      drop-shadow(0 0 20px color-mix(in srgb, var(--cui-primary) 28%, transparent));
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

  .dl-body.is-flash {
    animation: u250-fl 0.8s var(--cui-ease-standard);
  }

  @keyframes u250-fl {
    25% {
      box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--cui-gold) 60%, transparent);
    }
  }

  .dl-checkbox-field {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    cursor: pointer;
    user-select: none;
  }

  .u433-in {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }

  .u433-cb {
    position: relative;
    flex: none;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-control, 6px);
    background: var(--cui-input-bg);
    color: var(--cui-surface-0);
    box-shadow: inset 0 0 0 1.75px
      color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    transition:
      background-color 0.2s var(--cui-ease-standard),
      box-shadow 0.2s var(--cui-ease-standard),
      transform 0.1s var(--cui-ease-standard);
  }

  .u433-row:hover .u433-cb {
    box-shadow: inset 0 0 0 1.75px
      color-mix(in srgb, var(--cui-primary) 70%, var(--cui-glass-border));
  }

  .u433-row:active .u433-cb {
    transform: scale(0.88);
  }

  .u433-cb svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u433-cb path {
    stroke-dasharray: 22;
    stroke-dashoffset: 22;
    transition: stroke-dashoffset 0.12s var(--cui-ease-standard);
  }

  .u433-in:checked + .u433-cb {
    background: var(--cui-primary);
    box-shadow: inset 0 0 0 1.75px var(--cui-primary);
    animation: u433-bounce 0.5s cubic-bezier(0.3, 1.6, 0.5, 1);
  }

  .u433-in:checked + .u433-cb path {
    stroke-dashoffset: 0;
    transition: stroke-dashoffset 0.32s var(--cui-ease-standard) 0.08s;
  }

  .u433-in:focus-visible + .u433-cb {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }

  @keyframes u433-bounce {
    0% {
      transform: scale(0.8);
    }
    45% {
      transform: scale(1.14);
    }
    100% {
      transform: none;
    }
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
    min-height: var(--cui-touch-min);
    padding: 0.6rem 0.7rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font: 0.82rem var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .dl-path-input:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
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
    .placement-option,
    .u433-cb,
    .u433-cb path {
      transition: none;
    }
    .dl-body.is-flash,
    .u433-in:checked + .u433-cb {
      animation: none;
    }
  }
</style>
