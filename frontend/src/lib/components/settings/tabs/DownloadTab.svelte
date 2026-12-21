<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  /**
   * Settings · Download Config Tab (`DownloadTab.svelte`).
   * Authentic Sonarr/Radarr Download Clients & Media Management Tile-Grid + Modal Editors.
   * Replaces 3 sprawling inline forms with 2 clean Functional Clusters of compact
   * Status Tiles (`HTTP & VIP Segmented Engine`, `BitTorrent & Seeding Engine`,
   * and `Download Staging & File Placement Strategy`) that open dedicated `<Modal>` editors.
   */
  import { onMount, untrack } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import {
    SEEDING_PRESETS,
    formatSeedDuration,
    matchingSeedingPresetId,
    type SeedingPreset,
  } from '$lib/components/settings/settingsUxHelpers';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { systemStore } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';

  type LinkKind = 'hardlink' | 'move' | 'copy' | 'symlink';
  type ActiveModal = 'none' | 'http' | 'torrent' | 'folders';

  interface LibrarySettingsPayload {
    movies_root: string;
    series_root: string;
    link_kind: LinkKind;
    symlink_real_base: string | null;
    auto_grab_enabled?: boolean;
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

  const PLACEMENT_MODES: readonly {
    value: LinkKind;
    label: string;
    icon: string;
    recommended?: boolean;
    summary: string;
  }[] = [
    {
      value: 'hardlink',
      label: 'HARDLINK',
      icon: 'link',
      recommended: true,
      summary:
        'Instant 0s import with zero duplicate disk usage while torrents keep seeding (requires shared Docker mount).',
    },
    {
      value: 'move',
      label: 'MOVE',
      icon: 'drive_file_move',
      summary: 'Moves finished HTTP downloads directly; active torrents stay seeding-safe.',
    },
    {
      value: 'copy',
      label: 'COPY',
      icon: 'content_copy',
      summary: 'Full independent file copy across separate disks; uses 2× space while seeding.',
    },
    {
      value: 'symlink',
      label: 'SYMLINK',
      icon: 'shortcut',
      summary: 'Symbolic pointer from library folder back to staging file.',
    },
  ];

  let activeModal = $state<ActiveModal>('none');

  // ── HTTP Segmented Engine state ──
  let concurrency = $state(untrack(() => initialConcurrency));
  let segmentsPerFile = $state(untrack(() => initialSegments));
  let maxReassignKib = $state(untrack(() => initialReassign));
  let autoSpeedUp = $state(untrack(() => initialAutoSpeedUp));

  let savedConcurrency = $state(untrack(() => initialConcurrency));
  let savedSegments = $state(untrack(() => initialSegments));
  let savedReassign = $state(untrack(() => initialReassign));
  let savedAutoSpeedUp = $state(untrack(() => initialAutoSpeedUp));

  let savingHttp = $state(false);
  let httpError = $state('');

  // ── BitTorrent & Seeding Engine state ──
  let seedRatioLimit = $state(1.0);
  let seedTimeMinutes = $state(0);
  let cleanupStagingOnSeedStop = $state(true);

  let savedSeedRatioLimit = $state(1.0);
  let savedSeedTimeMinutes = $state(0);
  let savedCleanupStaging = $state(true);

  let savingTorrent = $state(false);
  let torrentError = $state('');

  // ── Folders & Library Placement state ──
  let downloadPath = $state(untrack(() => initialDirectory));
  let savedDownloadPath = $state(untrack(() => initialDirectory));

  let moviesRoot = $state('');
  let seriesRoot = $state('');
  let linkKind = $state<LinkKind>('move');
  let symlinkRealBase = $state<string | null>(null);
  let autoGrabEnabled = $state(false);
  let savedMoviesRoot = $state('');
  let savedSeriesRoot = $state('');
  let savedLinkKind = $state<LinkKind>('move');
  let savedAutoGrabEnabled = $state(false);

  let loadingLibrary = $state(true);
  let savingFolders = $state(false);
  let foldersError = $state('');

  const activeSeedingPreset = $derived(
    matchingSeedingPresetId(
      Number(seedRatioLimit),
      Number(seedTimeMinutes),
      cleanupStagingOnSeedStop,
    ),
  );

  const savedSeedingPresetLabel = $derived.by(() => {
    const id = matchingSeedingPresetId(
      Number(savedSeedRatioLimit),
      Number(savedSeedTimeMinutes),
      savedCleanupStaging,
    );
    return SEEDING_PRESETS.find((p) => p.id === id)?.label ?? 'Custom Policy';
  });

  const seedDurationSummary = $derived(formatSeedDuration(Number(seedTimeMinutes)));

  function openHttpModal(): void {
    concurrency = savedConcurrency;
    segmentsPerFile = savedSegments;
    maxReassignKib = savedReassign;
    autoSpeedUp = savedAutoSpeedUp;
    httpError = '';
    activeModal = 'http';
  }

  function openTorrentModal(): void {
    seedRatioLimit = savedSeedRatioLimit;
    seedTimeMinutes = savedSeedTimeMinutes;
    cleanupStagingOnSeedStop = savedCleanupStaging;
    torrentError = '';
    activeModal = 'torrent';
  }

  function openFoldersModal(): void {
    downloadPath = savedDownloadPath;
    moviesRoot = savedMoviesRoot;
    seriesRoot = savedSeriesRoot;
    linkKind = savedLinkKind;
    autoGrabEnabled = savedAutoGrabEnabled;
    foldersError = '';
    activeModal = 'folders';
  }

  function closeModal(): void {
    if (savingHttp || savingTorrent || savingFolders) return;
    activeModal = 'none';
  }

  function handlePlacementKeydown(event: KeyboardEvent): void {
    if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)) {
      return;
    }
    event.preventDefault();
    const curIdx = PLACEMENT_MODES.findIndex((m) => m.value === linkKind);
    const safeIdx = curIdx >= 0 ? curIdx : 0;
    const nextIdx =
      event.key === 'Home'
        ? 0
        : event.key === 'End'
          ? PLACEMENT_MODES.length - 1
          : event.key === 'ArrowLeft' || event.key === 'ArrowUp'
            ? (safeIdx - 1 + PLACEMENT_MODES.length) % PLACEMENT_MODES.length
            : (safeIdx + 1) % PLACEMENT_MODES.length;
    const nextMode = PLACEMENT_MODES[nextIdx]!.value;
    linkKind = nextMode;
    queueMicrotask(() => {
      document.getElementById(`dl-placement-radio-${nextMode}`)?.focus();
    });
  }

  function applySeedingPreset(preset: SeedingPreset) {
    seedRatioLimit = preset.ratio;
    seedTimeMinutes = preset.timeMinutes;
    cleanupStagingOnSeedStop = preset.cleanup;
    torrentError = '';
  }

  function effectiveStagingDirectory(): string {
    const saved = savedDownloadPath.trim();
    if (saved.startsWith('/')) return saved;
    const draft = downloadPath.trim();
    if (draft.startsWith('/')) return draft;
    return '/downloads';
  }

  function validateHttpSettings(): string {
    if (!Number.isInteger(Number(concurrency)) || concurrency < 1 || concurrency > 10)
      return 'Choose between 1 and 10 concurrent downloads.';
    if (!Number.isInteger(Number(segmentsPerFile)) || segmentsPerFile < 1 || segmentsPerFile > 16)
      return 'Choose between 1 and 16 parallel segments per file.';
    if (!Number.isInteger(Number(maxReassignKib)) || maxReassignKib < 64 || maxReassignKib > 65536)
      return 'Enter a tail reassign threshold between 64 and 65536 KiB.';
    return '';
  }

  function validateTorrentSettings(): string {
    if (!Number.isFinite(Number(seedRatioLimit)) || Number(seedRatioLimit) < 0)
      return 'Enter a target seed ratio of 0 or greater.';
    if (!Number.isInteger(Number(seedTimeMinutes)) || Number(seedTimeMinutes) < 0)
      return 'Enter 0 or a positive whole number of minutes for maximum seed time.';
    return '';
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

  function validateFoldersSettings(): string {
    if (!downloadPath.trim().startsWith('/')) {
      return 'Download staging folder must be an absolute path starting with "/".';
    }
    if (downloadPath.trim().split('/').includes('..')) {
      return 'Download staging folder must not contain ".." segments.';
    }
    return (
      validateOptionalRoot('Movies library root', moviesRoot) ||
      validateOptionalRoot('TV series library root', seriesRoot)
    );
  }

  async function saveHttpConfig() {
    httpError = validateHttpSettings();
    if (httpError) return;

    savingHttp = true;
    const directory = effectiveStagingDirectory();
    const result = await systemStore.saveDownloadSettings({
      directory,
      max_concurrent: Number(concurrency),
      segments_per_file: Number(segmentsPerFile),
      max_reassign_kib: Number(maxReassignKib),
      auto_speed_up: autoSpeedUp,
      seed_ratio_limit: Number(savedSeedRatioLimit),
      seed_time_minutes: Number(savedSeedTimeMinutes),
      cleanup_staging_on_seed_stop: savedCleanupStaging,
    });
    savingHttp = false;
    if (!result.success) {
      httpError = result.message || 'Unable to save HTTP engine settings. Retry when ready.';
      return;
    }
    savedConcurrency = Number(concurrency);
    savedSegments = Number(segmentsPerFile);
    savedReassign = Number(maxReassignKib);
    savedAutoSpeedUp = autoSpeedUp;
    toasts.success(result.message || 'HTTP segmented engine saved.');
    activeModal = 'none';
  }

  async function saveTorrentConfig() {
    torrentError = validateTorrentSettings();
    if (torrentError) return;

    savingTorrent = true;
    const directory = effectiveStagingDirectory();
    const result = await systemStore.saveDownloadSettings({
      directory,
      max_concurrent: Number(savedConcurrency),
      segments_per_file: Number(savedSegments),
      max_reassign_kib: Number(savedReassign),
      auto_speed_up: savedAutoSpeedUp,
      seed_ratio_limit: Number(seedRatioLimit),
      seed_time_minutes: Number(seedTimeMinutes),
      cleanup_staging_on_seed_stop: cleanupStagingOnSeedStop,
    });
    savingTorrent = false;
    if (!result.success) {
      torrentError = result.message || 'Unable to save BitTorrent seeding rules. Retry when ready.';
      return;
    }
    savedSeedRatioLimit = Number(seedRatioLimit);
    savedSeedTimeMinutes = Number(seedTimeMinutes);
    savedCleanupStaging = cleanupStagingOnSeedStop;
    toasts.success(result.message || 'BitTorrent seeding configuration saved.');
    activeModal = 'none';
  }

  async function loadLibraryConfig(): Promise<void> {
    loadingLibrary = true;
    foldersError = '';
    try {
      const data = await api.get<LibrarySettingsPayload>('/api/settings/library');
      moviesRoot = data.movies_root ?? '';
      seriesRoot = data.series_root ?? '';
      linkKind = data.link_kind ?? 'move';
      symlinkRealBase = data.symlink_real_base ?? null;
      autoGrabEnabled = Boolean(data.auto_grab_enabled);
      savedMoviesRoot = moviesRoot;
      savedSeriesRoot = seriesRoot;
      savedLinkKind = linkKind;
      savedAutoGrabEnabled = autoGrabEnabled;
    } catch (err) {
      foldersError =
        err instanceof ApiError
          ? `Could not load library placement settings: ${err.message}`
          : 'Could not load library placement settings.';
    } finally {
      loadingLibrary = false;
    }
  }

  async function saveFoldersConfig(): Promise<void> {
    foldersError = validateFoldersSettings();
    if (foldersError) return;

    savingFolders = true;
    try {
      if (downloadPath.trim() !== savedDownloadPath) {
        const dlRes = await systemStore.saveDownloadSettings({
          directory: downloadPath.trim(),
          max_concurrent: Number(savedConcurrency),
          segments_per_file: Number(savedSegments),
          max_reassign_kib: Number(savedReassign),
          auto_speed_up: savedAutoSpeedUp,
          seed_ratio_limit: Number(savedSeedRatioLimit),
          seed_time_minutes: Number(savedSeedTimeMinutes),
          cleanup_staging_on_seed_stop: savedCleanupStaging,
        });
        if (!dlRes.success) {
          foldersError = dlRes.message || 'Unable to save download staging folder.';
          return;
        }
        downloadPath = downloadPath.trim();
        savedDownloadPath = downloadPath;
      }

      const payload: LibrarySettingsPayload = {
        movies_root: moviesRoot.trim(),
        series_root: seriesRoot.trim(),
        link_kind: linkKind,
        symlink_real_base: symlinkRealBase,
        auto_grab_enabled: autoGrabEnabled,
      };
      const saved = await api.put<LibrarySettingsPayload>('/api/settings/library', payload);
      moviesRoot = saved.movies_root;
      seriesRoot = saved.series_root;
      linkKind = saved.link_kind;
      symlinkRealBase = saved.symlink_real_base;
      autoGrabEnabled = Boolean(saved.auto_grab_enabled);
      savedMoviesRoot = saved.movies_root;
      savedSeriesRoot = saved.series_root;
      savedLinkKind = saved.link_kind;
      savedAutoGrabEnabled = autoGrabEnabled;

      toasts.success('Download staging and file placement saved.');
      activeModal = 'none';
    } catch (err) {
      foldersError =
        err instanceof ApiError
          ? err.message
          : 'Unable to save library placement folders. Check the folder paths and try again.';
    } finally {
      savingFolders = false;
    }
  }

  onMount(() => {
    void loadLibraryConfig();
    api
      .get<{
        download_root?: string;
        directory?: string;
        seed_ratio_limit?: number;
        seed_time_minutes?: number;
        cleanup_staging_on_seed_stop?: boolean;
      }>('/api/settings/downloads')
      .then((dl) => {
        if (!downloadPath && (dl.download_root || dl.directory)) {
          downloadPath = dl.download_root || dl.directory || '';
          savedDownloadPath = downloadPath;
        }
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

<div class="download-clusters bento-download">
  <!-- CLUSTER 1: Transfer & Seeding Engines -->
  <section class="settings-cluster" aria-labelledby="dl-cluster-engines">
    <header class="cluster-head">
      <h2 id="dl-cluster-engines">Download &amp; Seeding Engines</h2>
      <span class="cluster-sub">
        Built-in multi-segment HTTP VIP accelerator and native BitTorrent post-import seeding
      </span>
    </header>

    <div class="two-col-grid">
      <!-- Tile 1: HTTP & VIP Segmented Engine -->
      <button
        type="button"
        class="engine-tile"
        aria-label="Configure HTTP & VIP Segmented Engine"
        onclick={openHttpModal}
      >
        <div class="tile-top">
          <div class="title-lead">
            <span class="material-icons icon-cyan" aria-hidden="true">bolt</span>
            <strong>HTTP &amp; VIP Segmented Engine</strong>
          </div>
          <Badge
            variant="primary"
            size="xs"
            text={`${savedConcurrency}× FILES · ${savedSegments}× SEG`}
          />
        </div>

        <p class="tile-desc">
          Parallel HTTP Range byte-streaming for Fshare VIP, TorBox Cached Debrid, and direct HTTP
          hosts.
        </p>

        <div class="pill-strip">
          <span class="meta-pill">Concurrent: <b>{savedConcurrency}</b></span>
          <span class="meta-pill">Segments: <b>{savedSegments}/file</b></span>
          <span class="meta-pill">
            Tail Split: <b>{savedAutoSpeedUp ? `Auto (${savedReassign} KiB)` : 'Off'}</b>
          </span>
        </div>

        <div class="tile-foot">
          <span>Active built-in engine</span>
          <span class="cta-text">Configure →</span>
        </div>
      </button>

      <!-- Tile 2: BitTorrent & Seeding Engine -->
      <button
        type="button"
        class="engine-tile emerald"
        aria-label="Configure BitTorrent & Seeding Engine"
        onclick={openTorrentModal}
      >
        <div class="tile-top">
          <div class="title-lead">
            <span class="material-icons icon-emerald" aria-hidden="true">hub</span>
            <strong>BitTorrent &amp; Seeding Engine</strong>
          </div>
          <Badge
            variant="success"
            size="xs"
            text={Number(savedSeedRatioLimit) === 0
              ? 'STOP ON IMPORT'
              : `${savedSeedRatioLimit}× RATIO`}
          />
        </div>

        <p class="tile-desc">
          Imports finished torrents immediately while seeding quietly in the background until ratio
          or time goals finish.
        </p>

        <div class="pill-strip">
          <span class="meta-pill">Preset: <b>{savedSeedingPresetLabel}</b></span>
          <span class="meta-pill">
            Max Time: <b>{savedSeedTimeMinutes === 0 ? 'No cap' : `${savedSeedTimeMinutes}m`}</b>
          </span>
          <span class="meta-pill">
            Staging: <b>{savedCleanupStaging ? 'Auto-Cleanup' : 'Keep Copy'}</b>
          </span>
        </div>

        <div class="tile-foot">
          <span>Native P2P fallback</span>
          <span class="cta-text">Configure →</span>
        </div>
      </button>
    </div>
  </section>

  <!-- CLUSTER 2: Staging & Library Placement -->
  <section class="settings-cluster" aria-labelledby="dl-cluster-placement">
    <header class="cluster-head">
      <div class="head-left">
        <h2 id="dl-cluster-placement">Staging &amp; File Placement Strategy</h2>
      </div>
      <a href={resolve('/arr/settings')} class="cluster-link">
        <span>Multi-Root Library Folders &amp; Disk Scanner</span>
        <span class="material-icons" aria-hidden="true">arrow_forward</span>
      </a>
    </header>

    <button
      type="button"
      class="engine-tile gold"
      aria-label="Configure Download Staging & File Placement Strategy"
      onclick={openFoldersModal}
    >
      <div class="tile-top">
        <div class="title-lead">
          <span class="material-icons icon-gold" aria-hidden="true">folder_open</span>
          <strong>Download Staging &amp; Placement Mode</strong>
        </div>
        <Badge variant="warning" size="xs" text={savedLinkKind.toUpperCase()} />
      </div>

      <p class="tile-desc">
        {PLACEMENT_MODES.find((m) => m.value === savedLinkKind)?.summary ??
          'Controls where active downloads stage and how finished files enter your library.'}
      </p>

      <div class="pill-strip">
        <span class="meta-pill mono">Staging: <b>{savedDownloadPath || '/downloads'}</b></span>
        <span class="meta-pill mono">
          Movies Default: <b>{savedMoviesRoot || 'Managed via /arr/settings'}</b>
        </span>
        <span class="meta-pill mono">
          Series Default: <b>{savedSeriesRoot || 'Managed via /arr/settings'}</b>
        </span>
        <span class="meta-pill mono">
          Auto-Grab: <b>{savedAutoGrabEnabled ? 'ON' : 'OFF'}</b>
        </span>
      </div>

      <div class="tile-foot">
        <span>{loadingLibrary ? 'Checking paths…' : 'Shared-mount hardlinks recommended'}</span>
        <span class="cta-text">Configure Paths &amp; Mode →</span>
      </div>
    </button>
  </section>
</div>

<!-- MODAL 1: HTTP & VIP Segmented Engine -->
<Modal
  open={activeModal === 'http'}
  onClose={closeModal}
  maxWidth="580px"
  accent="var(--cui-primary)"
  ariaLabel="Configure HTTP & VIP Segmented Engine"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>HTTP &amp; VIP Segmented Engine</h3>
        <p class="modal-sub">
          Tune concurrent transfers and parallel byte-range connections per file.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close HTTP engine dialog"
        disabled={savingHttp}
        onclick={closeModal}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  <form
    class="modal-form"
    onsubmit={(e) => {
      e.preventDefault();
      void saveHttpConfig();
    }}
  >
    <div class="two-field-grid">
      <label class="field-col" for="b-dl-concurrency">
        <span class="field-label">CONCURRENT DOWNLOADS (1–10)</span>
        <input
          id="b-dl-concurrency"
          class="cyber-input mono"
          type="number"
          min="1"
          max="10"
          bind:value={concurrency}
        />
        <small>Active files transferred simultaneously.</small>
      </label>

      <label class="field-col" for="b-dl-segments">
        <span class="field-label">SEGMENTS PER FILE (1–16)</span>
        <input
          id="b-dl-segments"
          class="cyber-input mono"
          type="number"
          min="1"
          max="16"
          bind:value={segmentsPerFile}
        />
        <small>4–8 saturates most residential gigabit links.</small>
      </label>
    </div>

    <label class="field-col" for="b-dl-reassign">
      <span class="field-label">TAIL REASSIGN THRESHOLD (KiB)</span>
      <input
        id="b-dl-reassign"
        class="cyber-input mono"
        type="number"
        min="64"
        max="65536"
        bind:value={maxReassignKib}
      />
      <small>Minimum remaining chunk size eligible for dynamic worker splitting.</small>
    </label>

    <label class="check-card" for="b-dl-autospeed">
      <input id="b-dl-autospeed" type="checkbox" bind:checked={autoSpeedUp} />
      <div>
        <strong>Auto Speed-Up Slow Tail Segments</strong>
        <small>
          Reassigns stalled final byte-ranges across idle workers so downloads never hang at 99%.
        </small>
      </div>
    </label>

    {#if httpError}
      <p class="form-error" role="alert">{httpError}</p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="modal-footer-end">
      <Button variant="ghost" size="sm" disabled={savingHttp} onclick={closeModal}>Cancel</Button>
      <Button
        variant="primary"
        size="sm"
        icon="save"
        loading={savingHttp}
        onclick={() => void saveHttpConfig()}
      >
        SAVE HTTP ENGINE
      </Button>
    </div>
  {/snippet}
</Modal>

<!-- MODAL 2: BitTorrent & Seeding Engine -->
<Modal
  open={activeModal === 'torrent'}
  onClose={closeModal}
  maxWidth="620px"
  accent="var(--cui-secondary)"
  ariaLabel="Configure BitTorrent & Seeding Engine"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>BitTorrent &amp; Seeding Engine</h3>
        <p class="modal-sub">
          Post-import background seeding ratio, time cap, and staging cleanup.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close BitTorrent seeding dialog"
        disabled={savingTorrent}
        onclick={closeModal}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  <form
    class="modal-form"
    onsubmit={(e) => {
      e.preventDefault();
      void saveTorrentConfig();
    }}
  >
    <div class="preset-group" role="group" aria-label="Quick seeding presets">
      {#each SEEDING_PRESETS as preset (preset.id)}
        {@const isSelected = activeSeedingPreset === preset.id}
        <button
          type="button"
          class="seed-preset-btn"
          class:selected={isSelected}
          aria-pressed={isSelected}
          onclick={() => applySeedingPreset(preset)}
        >
          <div class="preset-top">
            <strong>{preset.label}</strong>
            <code>{preset.badge}</code>
          </div>
          <small>{preset.summary}</small>
        </button>
      {/each}
    </div>

    <div class="two-field-grid">
      <label class="field-col" for="b-dl-seed-ratio">
        <span class="field-label">TARGET SEED RATIO</span>
        <input
          id="b-dl-seed-ratio"
          class="cyber-input mono"
          type="number"
          min="0"
          max="50"
          step="0.1"
          bind:value={seedRatioLimit}
        />
        <small>0 = stop on import · 1.0–1.5 = recommended.</small>
      </label>

      <label class="field-col" for="b-dl-seed-time">
        <span class="field-label">MAX SEED TIME (MINUTES)</span>
        <input
          id="b-dl-seed-time"
          class="cyber-input mono"
          type="number"
          min="0"
          max="43200"
          step="15"
          bind:value={seedTimeMinutes}
        />
        <small>{seedDurationSummary}</small>
      </label>
    </div>

    <label class="check-card" for="b-dl-seed-cleanup">
      <input id="b-dl-seed-cleanup" type="checkbox" bind:checked={cleanupStagingOnSeedStop} />
      <div>
        <strong>Auto-Cleanup Staging Copy on Seed Completion</strong>
        <small>
          Deletes only the temporary download copy in <code>/downloads</code> after seeding ends. Your
          imported movie or episode in your library stays untouched.
        </small>
      </div>
    </label>

    {#if torrentError}
      <p class="form-error" role="alert">{torrentError}</p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="modal-footer-end">
      <Button variant="ghost" size="sm" disabled={savingTorrent} onclick={closeModal}>
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="save"
        loading={savingTorrent}
        onclick={() => void saveTorrentConfig()}
      >
        APPLY ENGINE
      </Button>
    </div>
  {/snippet}
</Modal>

<!-- MODAL 3: Download Staging & File Placement -->
<Modal
  open={activeModal === 'folders'}
  onClose={closeModal}
  maxWidth="700px"
  accent="var(--cui-gold)"
  ariaLabel="Configure Download Staging & File Placement"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>Download Staging &amp; File Placement Strategy</h3>
        <p class="modal-sub">
          Configure temporary download staging and how finished media lands in your library.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close staging and placement dialog"
        disabled={savingFolders}
        onclick={closeModal}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  <form
    class="modal-form"
    onsubmit={(e) => {
      e.preventDefault();
      void saveFoldersConfig();
    }}
  >
    <label class="field-col" for="b-dl-path">
      <span class="field-label">DOWNLOAD STAGING FOLDER (CONTAINER PATH)</span>
      <input
        id="b-dl-path"
        class="cyber-input mono"
        bind:value={downloadPath}
        placeholder="/data/downloads"
      />
    </label>

    <div class="two-field-grid">
      <label class="field-col" for="b-dl-movies-root">
        <span class="field-label">DEFAULT MOVIES PLACEMENT ROOT (OPTIONAL)</span>
        <input
          id="b-dl-movies-root"
          class="cyber-input mono"
          bind:value={moviesRoot}
          placeholder="/data/media/movies"
        />
      </label>

      <label class="field-col" for="b-dl-series-root">
        <span class="field-label">DEFAULT TV SERIES PLACEMENT ROOT (OPTIONAL)</span>
        <input
          id="b-dl-series-root"
          class="cyber-input mono"
          bind:value={seriesRoot}
          placeholder="/data/media/tv"
        />
      </label>
    </div>

    <div class="field-col">
      <span class="field-label">FILE PLACEMENT STRATEGY</span>
      <div class="placement-grid" role="radiogroup" aria-label="File placement strategy">
        {#each PLACEMENT_MODES as mode (mode.value)}
          <button
            id={`dl-placement-radio-${mode.value}`}
            type="button"
            role="radio"
            aria-checked={linkKind === mode.value}
            tabindex={linkKind === mode.value ? 0 : -1}
            class="placement-card"
            class:selected={linkKind === mode.value}
            onclick={() => (linkKind = mode.value)}
            onkeydown={handlePlacementKeydown}
          >
            <div class="placement-top">
              <span class="material-icons" aria-hidden="true">{mode.icon}</span>
              <strong>{mode.label}</strong>
              {#if mode.recommended}
                <Badge variant="success" size="xs" text="RECOMMENDED" />
              {/if}
            </div>
            <small>{mode.summary}</small>
          </button>
        {/each}
      </div>
    </div>

    <label class="u433-row" for="b-dl-auto-grab">
      <input id="b-dl-auto-grab" class="u433-in" type="checkbox" bind:checked={autoGrabEnabled} />
      <span class="u433-box" aria-hidden="true"></span>
      <span class="u433-copy">
        <span class="u433-title">Background Auto-Grab</span>
        <span class="u433-desc">
          Off by default. Turn on only after reviewing Quality Profiles, Root Folders, and Indexers
          to allow automatic Wanted, RSS, and Fshare catalog downloads.
        </span>
      </span>
    </label>

    {#if foldersError}
      <p class="form-error" role="alert">{foldersError}</p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="modal-footer-end">
      <Button variant="ghost" size="sm" disabled={savingFolders} onclick={closeModal}>
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="save"
        loading={savingFolders}
        onclick={() => void saveFoldersConfig()}
      >
        Save Placement Settings
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .download-clusters {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
    max-width: 1240px;
    width: 100%;
    margin: 0 auto;
    padding-bottom: var(--cui-space-xl);
  }

  .settings-cluster {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .cluster-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs) var(--cui-space-md);
    padding-bottom: 6px;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .cluster-head h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 1.05rem;
    color: var(--cui-text-primary);
  }

  .cluster-sub {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .cluster-link {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    gap: 4px;
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
  }

  .cluster-link:hover {
    text-decoration: underline;
  }

  .cluster-link .material-icons {
    font-size: 0.9rem;
  }

  .two-col-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .engine-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    align-items: stretch;
    gap: 0.65rem;
    padding: 0.95rem 1.1rem;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    background: var(--cui-glass);
    box-shadow: var(--cui-shadow-glass);
    color: inherit;
    text-align: start;
    cursor: pointer;
    min-width: 0;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .engine-tile.emerald {
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
  }

  .engine-tile.gold {
    border-color: color-mix(in srgb, var(--cui-gold) 28%, var(--cui-glass-border));
  }

  .engine-tile:hover {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-glass));
  }

  .tile-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .title-lead {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .title-lead strong {
    font-family: var(--cui-font-heading);
    font-size: 0.98rem;
    color: var(--cui-text-primary);
  }

  .icon-cyan {
    color: var(--cui-primary);
  }

  .icon-emerald {
    color: var(--cui-secondary);
  }

  .icon-gold {
    color: var(--cui-gold);
  }

  .tile-desc {
    margin: 0;
    font-size: 0.76rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .pill-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .meta-pill {
    padding: 3px 8px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.67rem;
    color: var(--cui-text-tertiary);
  }

  .meta-pill b {
    color: var(--cui-text-primary);
  }

  .tile-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding-top: 0.5rem;
    border-top: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.67rem;
    color: var(--cui-text-tertiary);
  }

  .cta-text {
    color: var(--cui-primary);
    font-weight: 700;
  }

  /* ── Modals ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-head-wrap h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .modal-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .two-field-grid,
  .placement-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .field-col {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .field-label {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .field-col small {
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
  }

  .cyber-input {
    min-height: var(--cui-touch-min);
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .check-card {
    display: flex;
    align-items: flex-start;
    gap: 0.6rem;
    padding: 0.7rem 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    cursor: pointer;
  }

  .check-card input {
    width: 18px;
    height: 18px;
    margin-top: 2px;
    accent-color: var(--cui-primary);
    flex-shrink: 0;
  }

  .check-card strong {
    display: block;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .check-card small {
    display: block;
    margin-top: 2px;
    font-size: 0.72rem;
    line-height: 1.4;
    color: var(--cui-text-secondary);
  }

  .check-card code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .preset-group {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .seed-preset-btn,
  .placement-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    text-align: start;
    cursor: pointer;
  }

  .seed-preset-btn.selected {
    border-color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 11%, var(--cui-surface-2));
  }

  .placement-card.selected {
    border-color: var(--cui-gold);
    background: color-mix(in srgb, var(--cui-gold) 11%, var(--cui-surface-2));
  }

  .preset-top,
  .placement-top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    width: 100%;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .preset-top code {
    margin-inline-start: auto;
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    color: var(--cui-secondary);
  }

  .placement-top .material-icons {
    font-size: 1rem;
    color: var(--cui-gold);
  }

  .seed-preset-btn small,
  .placement-card small {
    font-size: 0.7rem;
    line-height: 1.35;
    color: var(--cui-text-tertiary);
  }

  .form-error {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .modal-footer-end {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 900px) {
    .two-col-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 640px) {
    .two-field-grid,
    .placement-grid,
    .preset-group {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .engine-tile {
      transition: none;
    }
  }
</style>
