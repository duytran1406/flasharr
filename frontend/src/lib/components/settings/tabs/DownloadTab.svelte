<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<!-- Lucian UX/UI Prompt #228 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#228 -->
<script lang="ts">
  import {
    ArrowRight,
    Copy,
    CornerUpRight,
    FolderInput,
    FolderOpen,
    Link,
    Network,
    Save,
    X,
    Gauge,
  } from 'lucide-svelte';
  import { onDestroy, onMount, untrack } from 'svelte';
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
    icon: typeof Copy;
    recommended?: boolean;
    summary: string;
  }[] = [
    {
      value: 'hardlink',
      label: 'Hardlink',
      icon: Link,
      recommended: true,
      summary:
        'Shares file data with the seeding torrent. Requires a shared mount, filesystem support and permission to create links.',
    },
    {
      value: 'move',
      label: 'Move',
      icon: FolderInput,
      summary: 'Moves finished HTTP downloads directly; active torrents stay seeding-safe.',
    },
    {
      value: 'copy',
      label: 'Copy',
      icon: Copy,
      summary: 'Full independent file copy across separate disks; uses 2× space while seeding.',
    },
    {
      value: 'symlink',
      label: 'Symlink',
      icon: CornerUpRight,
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

  // ── Lucian #228 cursor-lit border spotlight ──
  let deckEl = $state<HTMLDivElement | null>(null);
  let cardEls: Array<HTMLElement | null> = [];
  let spotPos = { x: -500, y: -500 };
  let spotOpacity = 0;
  let spotTarget = 0;
  let spotRaf = 0;
  let spotLast = 0;

  function applySpotlight() {
    if (!deckEl) return;
    const rb = deckEl.getBoundingClientRect();
    const scaleX = deckEl.offsetWidth / (rb.width || 1);
    for (const el of cardEls) {
      if (!el) continue;
      const r = el.getBoundingClientRect();
      const lx = spotPos.x - (r.left - rb.left) * scaleX;
      const ly = spotPos.y - (r.top - rb.top) * scaleX;
      el.style.setProperty('--cx', `${lx.toFixed(1)}px`);
      el.style.setProperty('--cy', `${ly.toFixed(1)}px`);
      el.style.setProperty('--o', spotOpacity.toFixed(3));
      const inner = el.firstElementChild as HTMLElement | null;
      if (inner) {
        inner.style.setProperty('--cx', `${(lx - 1.5).toFixed(1)}px`);
        inner.style.setProperty('--cy', `${(ly - 1.5).toFixed(1)}px`);
      }
    }
  }

  function stepSpotlight(now: number) {
    spotRaf = 0;
    if (!deckEl) return;
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const dt = Math.min(0.05, Math.max(0, (now - spotLast) / 1000));
    spotLast = now;
    spotOpacity +=
      (spotTarget - spotOpacity) * (reduced ? 1 : Math.min(1, dt * (spotTarget ? 8 : 2.5)));
    applySpotlight();
    if (Math.abs(spotTarget - spotOpacity) > 0.005) {
      spotRaf = requestAnimationFrame(stepSpotlight);
    }
  }

  function kickSpotlight() {
    if (!spotRaf && typeof requestAnimationFrame !== 'undefined') {
      spotLast = typeof performance !== 'undefined' ? performance.now() : Date.now();
      spotRaf = requestAnimationFrame(stepSpotlight);
    }
  }

  function onDeckPointerMove(e: PointerEvent) {
    if (!deckEl) return;
    const b = deckEl.getBoundingClientRect();
    const scaleX = deckEl.offsetWidth / (b.width || 1);
    spotPos = { x: (e.clientX - b.left) * scaleX, y: (e.clientY - b.top) * scaleX };
    spotTarget = 1;
    applySpotlight();
    kickSpotlight();
  }

  function onDeckPointerLeave() {
    spotTarget = 0;
    kickSpotlight();
  }

  onDestroy(() => {
    if (spotRaf && typeof cancelAnimationFrame !== 'undefined') {
      cancelAnimationFrame(spotRaf);
      spotRaf = 0;
    }
  });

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

<div
  bind:this={deckEl}
  class="download-deck u228"
  role="region"
  aria-label="Download engine settings"
  onpointermove={onDeckPointerMove}
  onpointerleave={onDeckPointerLeave}
>
  <div class="engine-grid">
    <!-- Card 1: HTTP & VIP Segmented Engine -->
    <article
      bind:this={cardEls[0]}
      class="u228-c engine-card"
      style="--spot-a: var(--cui-primary); --spot-b: var(--cui-info);"
      aria-labelledby="download-engine-title"
    >
      <div class="u228-in engine-inner">
        <header class="engine-card-head">
          <div class="engine-title-wrap">
            <span class="engine-icon cyan" aria-hidden="true">
              <Gauge size={18} aria-hidden="true" />
            </span>
            <div>
              <h2 id="download-engine-title">HTTP &amp; VIP Segmented Engine</h2>
              <p class="engine-sub">Parallel byte-range workers &amp; dynamic tail splitting</p>
            </div>
          </div>
          <Badge tone={savedAutoSpeedUp ? 'success' : 'neutral'} size="xs" dot={savedAutoSpeedUp}>
            {savedAutoSpeedUp ? 'Auto Speed-Up' : 'Fixed Segments'}
          </Badge>
        </header>

        <div class="kpi-trio">
          <div class="kpi-box">
            <small>Concurrent</small>
            <b class="mono">{savedConcurrency}</b>
            <span class="kpi-hint">Parallel files</span>
          </div>
          <div class="kpi-box">
            <small>Segments / File</small>
            <b class="mono">{savedSegments}</b>
            <span class="kpi-hint">Byte-range workers</span>
          </div>
          <div class="kpi-box">
            <small>Tail Reassign</small>
            <b class="mono">{savedReassign} <span class="kpi-unit">KiB</span></b>
            <span class="kpi-hint">Chunk split floor</span>
          </div>
        </div>

        <div class="engine-card-foot">
          <span class="foot-path mono" title={savedDownloadPath || '/downloads'}>
            {savedDownloadPath || '/downloads'}
          </span>
          <Button
            variant="secondary"
            size="sm"
            aria-label="Configure HTTP & VIP Segmented Engine"
            onclick={openHttpModal}
          >
            Configure HTTP engine
          </Button>
        </div>
      </div>
    </article>

    <!-- Card 2: BitTorrent & Seeding Engine -->
    <article
      bind:this={cardEls[1]}
      class="u228-c engine-card"
      style="--spot-a: var(--cui-secondary); --spot-b: var(--cui-primary);"
      aria-labelledby="torrent-engine-title"
    >
      <div class="u228-in engine-inner">
        <header class="engine-card-head">
          <div class="engine-title-wrap">
            <span class="engine-icon mint" aria-hidden="true">
              <Network size={18} aria-hidden="true" />
            </span>
            <div>
              <h2 id="torrent-engine-title">BitTorrent &amp; Seeding Engine</h2>
              <p class="engine-sub">Instant import with background ratio &amp; time caps</p>
            </div>
          </div>
          <Badge tone="secondary" size="xs">{savedSeedingPresetLabel}</Badge>
        </header>

        <div class="kpi-trio">
          <div class="kpi-box">
            <small>Target Ratio</small>
            <b class="mono">
              {Number(savedSeedRatioLimit) === 0 ? '0×' : `${savedSeedRatioLimit}×`}
            </b>
            <span class="kpi-hint">Upload stop goal</span>
          </div>
          <div class="kpi-box">
            <small>Max Seed Time</small>
            <b class="mono">
              {savedSeedTimeMinutes === 0 ? 'No cap' : `${savedSeedTimeMinutes}m`}
            </b>
            <span class="kpi-hint">Per torrent limit</span>
          </div>
          <div class="kpi-box">
            <small>Staging Copy</small>
            <b class="mono">{savedCleanupStaging ? 'Auto-clean' : 'Keep'}</b>
            <span class="kpi-hint">After seed stops</span>
          </div>
        </div>

        <div class="engine-card-foot">
          <span class="foot-hint">
            {Number(savedSeedRatioLimit) === 0
              ? 'Stops seeding immediately after import'
              : 'Seeds quietly until ratio or time cap finishes'}
          </span>
          <Button
            variant="secondary"
            size="sm"
            aria-label="Configure BitTorrent & Seeding Engine"
            onclick={openTorrentModal}
          >
            Configure BitTorrent
          </Button>
        </div>
      </div>
    </article>
  </div>

  <!-- Card 3: Staging & File Placement Strategy -->
  <section
    bind:this={cardEls[2]}
    class="u228-c placement-deck"
    style="--spot-a: var(--cui-gold); --spot-b: var(--cui-warning);"
    aria-labelledby="dl-cluster-placement"
  >
    <div class="u228-in engine-inner">
      <header class="engine-card-head">
        <div class="engine-title-wrap">
          <span class="engine-icon gold" aria-hidden="true">
            <FolderOpen size={18} aria-hidden="true" />
          </span>
          <div>
            <h2 id="dl-cluster-placement">Staging &amp; File Placement Strategy</h2>
            <p class="engine-sub">
              {PLACEMENT_MODES.find((m) => m.value === savedLinkKind)?.summary ??
                'Controls where active downloads stage and how finished files enter your library.'}
            </p>
          </div>
        </div>
        <div class="placement-head-right">
          <Badge tone="warning" size="xs" text={savedLinkKind.toUpperCase()} />
          <a href={resolve('/arr/settings')} class="cluster-link">
            <span>Multi-Root Library Folders &amp; Disk scanner</span>
            <ArrowRight size={15} aria-hidden="true" />
          </a>
        </div>
      </header>

      <div class="placement-path-grid">
        <div class="path-cell">
          <small>Staging Folder</small>
          <code class="mono">{savedDownloadPath || '/downloads'}</code>
        </div>
        <div class="path-cell">
          <small>Movies Root</small>
          <code class="mono">{savedMoviesRoot || 'Managed via /arr/settings'}</code>
        </div>
        <div class="path-cell">
          <small>Series Root</small>
          <code class="mono">{savedSeriesRoot || 'Managed via /arr/settings'}</code>
        </div>
        <div class="path-cell">
          <small>Auto-Grab Policy</small>
          <div class="path-badge-row">
            <Badge
              tone={savedAutoGrabEnabled ? 'success' : 'neutral'}
              size="xs"
              dot={savedAutoGrabEnabled}
            >
              {savedAutoGrabEnabled ? 'ON' : 'OFF'}
            </Badge>
          </div>
        </div>
      </div>

      <div class="engine-card-foot">
        <span class="foot-hint">
          {loadingLibrary
            ? 'Checking paths…'
            : 'Shared-mount hardlinks recommended for seeding safety'}
        </span>
        <Button
          variant="secondary"
          size="sm"
          aria-label="Configure Download staging & File Placement Strategy"
          onclick={openFoldersModal}
        >
          Configure paths &amp; mode
        </Button>
      </div>
    </div>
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
        <h3>HTTP &amp; VIP segmented engine</h3>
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
        <X size={18} aria-hidden="true" />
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
        <span class="field-label">Concurrent downloads (1–10)</span>
        <input
          id="b-dl-concurrency"
          class="cui-field cyber-input mono"
          type="number"
          min="1"
          max="10"
          bind:value={concurrency}
        />
        <small>Active files transferred simultaneously.</small>
      </label>

      <label class="field-col" for="b-dl-segments">
        <span class="field-label">Segments per file (1–16)</span>
        <input
          id="b-dl-segments"
          class="cui-field cyber-input mono"
          type="number"
          min="1"
          max="16"
          bind:value={segmentsPerFile}
        />
        <small>4–8 saturates most residential gigabit links.</small>
      </label>
    </div>

    <label class="field-col" for="b-dl-reassign">
      <span class="field-label">Tail reassign threshold (KiB)</span>
      <input
        id="b-dl-reassign"
        class="cui-field cyber-input mono"
        type="number"
        min="64"
        max="65536"
        bind:value={maxReassignKib}
      />
      <small>Minimum remaining chunk size eligible for dynamic worker splitting.</small>
    </label>

    <label class="check-card" for="b-dl-autospeed">
      <input
        id="b-dl-autospeed"
        class="cui-switch"
        type="checkbox"
        role="switch"
        bind:checked={autoSpeedUp}
      />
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
      <Button variant="primary" size="sm" loading={savingHttp} onclick={() => void saveHttpConfig()}
        ><Save size={16} aria-hidden="true" />
        Save HTTP engine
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
        <h3>BitTorrent &amp; seeding engine</h3>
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
        <X size={18} aria-hidden="true" />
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
        <span class="field-label">Target seed ratio</span>
        <input
          id="b-dl-seed-ratio"
          class="cui-field cyber-input mono"
          type="number"
          min="0"
          max="50"
          step="0.1"
          bind:value={seedRatioLimit}
        />
        <small>0 = stop on import · 1.0–1.5 = recommended.</small>
      </label>

      <label class="field-col" for="b-dl-seed-time">
        <span class="field-label">Max seed time (minutes)</span>
        <input
          id="b-dl-seed-time"
          class="cui-field cyber-input mono"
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
      <input
        id="b-dl-seed-cleanup"
        class="cui-switch"
        type="checkbox"
        role="switch"
        bind:checked={cleanupStagingOnSeedStop}
      />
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
        loading={savingTorrent}
        onclick={() => void saveTorrentConfig()}
        ><Save size={16} aria-hidden="true" />
        Apply engine
      </Button>
    </div>
  {/snippet}
</Modal>

<!-- MODAL 3: Download staging & File Placement -->
<Modal
  open={activeModal === 'folders'}
  onClose={closeModal}
  maxWidth="700px"
  accent="var(--cui-gold)"
  ariaLabel="Configure Download staging & File Placement"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>Download staging &amp; file placement strategy</h3>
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
        <X size={18} aria-hidden="true" />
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
      <span class="field-label">Download staging folder (container path)</span>
      <input
        id="b-dl-path"
        class="cui-field cyber-input mono"
        bind:value={downloadPath}
        placeholder="/data/downloads"
      />
    </label>

    <div class="two-field-grid">
      <label class="field-col" for="b-dl-movies-root">
        <span class="field-label">Default movies placement root (optional)</span>
        <input
          id="b-dl-movies-root"
          class="cui-field cyber-input mono"
          bind:value={moviesRoot}
          placeholder="/data/media/movies"
        />
      </label>

      <label class="field-col" for="b-dl-series-root">
        <span class="field-label">Default TV series placement root (optional)</span>
        <input
          id="b-dl-series-root"
          class="cui-field cyber-input mono"
          bind:value={seriesRoot}
          placeholder="/data/media/tv"
        />
      </label>
    </div>

    <div class="field-col">
      <span class="field-label">File placement strategy</span>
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
              <mode.icon size={16} aria-hidden="true" />
              <strong>{mode.label}</strong>
              {#if mode.recommended}
                <Badge variant="success" size="xs" text="Recommended" />
              {/if}
            </div>
            <small>{mode.summary}</small>
          </button>
        {/each}
      </div>
    </div>

    <label class="check-card" for="b-dl-auto-grab">
      <input
        id="b-dl-auto-grab"
        class="cui-switch"
        type="checkbox"
        role="switch"
        bind:checked={autoGrabEnabled}
      />
      <span>
        <strong>Background Auto-Grab</strong>
        <small>
          Off by default. Turn on only after reviewing Quality profiles, Root Folders, and Indexers
          to allow automatic Wanted, RSS, and Fshare catalog downloads.
        </small>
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
        loading={savingFolders}
        onclick={() => void saveFoldersConfig()}
        ><Save size={16} aria-hidden="true" />
        Save Placement Settings
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .download-deck {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    width: 100%;
    min-width: 0;
    padding-bottom: var(--cui-space-md);
    --o: 0;
  }

  .engine-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-md);
    align-items: stretch;
  }

  /* Lucian #228 cursor-lit glowing border wrapper (clean monotonic 8px radius) */
  .u228-c {
    position: relative;
    padding: 1px;
    border-radius: var(--cui-radius-card, 8px);
    background: color-mix(in srgb, var(--spot-a, var(--cui-primary)) 18%, var(--cui-line));
    overflow: hidden;
  }

  .u228-c::before {
    content: '';
    position: absolute;
    inset: 0;
    opacity: var(--o, 0);
    background: radial-gradient(
      280px circle at var(--cx, -500px) var(--cy, -500px),
      color-mix(in srgb, var(--spot-a, var(--cui-primary)) 75%, transparent) 0%,
      color-mix(in srgb, var(--spot-b, var(--cui-info)) 34%, transparent) 44%,
      transparent 72%
    );
    pointer-events: none;
  }

  .u228-in {
    position: relative;
    z-index: 1;
    height: 100%;
    border-radius: calc(var(--cui-radius-card, 8px) - 1px);
    background: var(--cui-surface-1);
    overflow: hidden;
  }

  .u228-in::before {
    content: '';
    position: absolute;
    inset: 0;
    opacity: var(--o, 0);
    background: radial-gradient(
      360px circle at var(--cx, -500px) var(--cy, -500px),
      color-mix(in srgb, var(--spot-a, var(--cui-primary)) 7%, transparent),
      transparent 64%
    );
    pointer-events: none;
  }

  .engine-inner {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 22px 24px;
    box-sizing: border-box;
  }

  .engine-inner > * {
    position: relative;
    z-index: 1;
  }

  .engine-card-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    flex-wrap: nowrap;
    gap: var(--cui-space-sm);
  }

  .engine-title-wrap {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    min-width: 0;
  }

  .engine-icon {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    flex: none;
    border-radius: var(--cui-radius-card, 8px);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .engine-icon.cyan {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 32%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
  }

  .engine-icon.mint {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2));
  }

  .engine-icon.gold {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 32%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-gold) 8%, var(--cui-surface-2));
  }

  .engine-title-wrap h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 1rem;
    font-weight: 700;
    letter-spacing: -0.015em;
    color: var(--cui-text-primary);
  }

  .engine-sub {
    margin: 3px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .kpi-trio {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }

  .kpi-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 13px 14px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-card, 8px);
    background: var(--cui-surface-2);
    min-width: 0;
  }

  .kpi-box small {
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
    white-space: nowrap;
  }

  .kpi-box b {
    color: var(--cui-text-primary);
    font-size: 1.1875rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1.25;
    white-space: nowrap;
  }

  .kpi-hint {
    color: var(--cui-text-tertiary);
    font-size: 11px;
    line-height: 1.3;
  }

  .kpi-unit {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }

  .placement-head-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 10px;
    flex: none;
  }

  .placement-path-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;
  }

  .path-cell {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 14px 16px;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-card, 8px);
    background: var(--cui-surface-2);
    min-width: 0;
  }

  .path-cell small {
    color: var(--cui-text-tertiary);
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
  }

  .path-cell code {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    overflow-wrap: anywhere;
  }

  .path-badge-row {
    display: flex;
    align-items: center;
  }

  .engine-card-foot {
    margin-top: auto;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding-top: 12px;
    border-top: 1px solid var(--cui-line);
  }

  .foot-path,
  .foot-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    overflow-wrap: anywhere;
  }

  .cluster-link {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    gap: 4px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
  }

  .cluster-link:hover {
    text-decoration: underline;
  }

  .cluster-link:focus-visible,
  .seed-preset-btn:focus-visible,
  .placement-card:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  @media (max-width: 1024px) {
    .placement-path-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  @media (max-width: 960px) {
    .engine-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 640px) {
    .kpi-trio,
    .placement-path-grid {
      grid-template-columns: 1fr;
    }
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
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .field-col small {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .check-card {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: var(--cui-touch-min);
    padding-block: var(--cui-space-sm);
    border-block-start: 1px solid var(--cui-glass-border);
    cursor: pointer;
  }

  .check-card input {
    order: 1;
    margin-inline-start: auto;
  }
  .check-card strong {
    display: block;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .check-card small {
    display: block;
    margin-top: 2px;
    font-size: var(--cui-text-xs);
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
    border-radius: var(--cui-radius-control);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    text-align: start;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .seed-preset-btn:hover,
  .placement-card:hover {
    border-color: var(--cui-line-strong);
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
    font-size: var(--cui-text-xs);
    color: var(--cui-secondary);
  }

  .placement-top :global(svg) {
    color: var(--cui-gold);
  }

  .seed-preset-btn small,
  .placement-card small {
    font-size: var(--cui-text-xs);
    line-height: 1.35;
    color: var(--cui-text-tertiary);
  }

  .form-error {
    margin: 0;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .modal-footer-end {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 640px) {
    .two-field-grid,
    .placement-grid,
    .preset-group {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .seed-preset-btn,
    .placement-card {
      transition: none;
    }
  }
</style>
