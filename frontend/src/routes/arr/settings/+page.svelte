<script lang="ts">
  /**
   * Embedded Library Profiles, Root Folders, 1-Click Disk Scanner, Delay Profiles & Tags Hub
   * (`/arr/settings` - Milestone 5 KR5.1 & KR5.3).
   */
  import { onMount } from 'svelte';
  import { Badge, Button, ErrorState } from '@media-set/core-ui';
  import type { BadgeVariant } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { toasts } from '$lib/stores/toasts';
  import ArrAuxSettingsPanels from '$lib/components/settings/ArrAuxSettingsPanels.svelte';
  import OutsideListsPanel from '$lib/components/arr/OutsideListsPanel.svelte';
  import TrashGuidesSyncPanel from '$lib/components/arr/TrashGuidesSyncPanel.svelte';
  import QualityProfileEditor, {
    type MediaScope,
  } from '$lib/components/settings/QualityProfileEditor.svelte';
  import type { AddRootFolderRequest } from '$lib/api/generated/AddRootFolderRequest';
  import type { CollectionDto } from '$lib/api/generated/CollectionDto';
  import type { DelayProfileDto } from '$lib/api/generated/DelayProfileDto';
  import type { DiskSpaceDto } from '$lib/api/generated/DiskSpaceDto';
  import type { DiskSpaceListDto } from '$lib/api/generated/DiskSpaceListDto';
  import type { HealthItemDto } from '$lib/api/generated/HealthItemDto';
  import type { HealthListDto } from '$lib/api/generated/HealthListDto';
  import type { InstanceStatusDto } from '$lib/api/generated/InstanceStatusDto';
  import type { InstanceStatusListDto } from '$lib/api/generated/InstanceStatusListDto';
  import type { LibraryDiskScanRequest } from '$lib/api/generated/LibraryDiskScanRequest';
  import type { LibraryDiskScanResponse } from '$lib/api/generated/LibraryDiskScanResponse';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import type { TagDto } from '$lib/api/generated/TagDto';

  type ScanScopeOption = 'all' | 'movie' | 'series';

  interface PriorityStage {
    rank: string;
    title: string;
    engine: string;
    bonus: string;
    accent: BadgeVariant;
    icon: string;
  }

  const ACQUISITION_PRIORITY_CHAIN: readonly PriorityStage[] = [
    {
      rank: '01',
      title: '1. Fshare VIP (16x Segmented HTTP)',
      engine: 'Direct VIP Range workers · FSRG crash-resume',
      bonus: '+45 PTS',
      accent: 'vip',
      icon: 'bolt',
    },
    {
      rank: '02',
      title: '2. TorBox Cached Debrid',
      engine: 'Instant cached swarm bypass over segmented HTTP',
      bonus: '+30 PTS',
      accent: 'primary',
      icon: 'cloud_done',
    },
    {
      rank: '03',
      title: '3. Direct HTTP/DDL',
      engine: 'Resolved direct host & mirror range streams',
      bonus: '+15 PTS',
      accent: 'info',
      icon: 'http',
    },
    {
      rank: '04',
      title: '4. Native BitTorrent (librqbit)',
      engine: 'Embedded pure-Rust P2P fallback · hardlink safe',
      bonus: 'BASE P2P',
      accent: 'purple',
      icon: 'hub',
    },
  ];

  let mediaScope = $state<MediaScope>('movie');
  const libraryParam = $derived<'radarr' | 'sonarr'>(mediaScope === 'movie' ? 'radarr' : 'sonarr');

  let rootFolders = $state<RootFolderDto[]>([]);
  let qualityProfiles = $state<QualityProfileDto[]>([]);
  let delayProfiles = $state<DelayProfileDto[]>([]);
  let tags = $state<TagDto[]>([]);
  let collections = $state<CollectionDto[]>([]);
  let diskSpace = $state<DiskSpaceDto[]>([]);
  let health = $state<HealthItemDto[]>([]);
  let engineStatus = $state<InstanceStatusDto[]>([]);

  let loading = $state(true);
  let loadError = $state('');
  let loadSeq = 0;

  let newRootPath = $state('');
  let addingRoot = $state(false);
  let removingRootId = $state<number | null>(null);
  let rootError = $state('');

  let scanScope = $state<ScanScopeOption>('all');
  let scanPathOverride = $state('');
  let scanningDisk = $state(false);
  let scanError = $state('');
  let scanResult = $state<LibraryDiskScanResponse | null>(null);
  let showAllUnmatched = $state(false);

  function extractError(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message;
    if (err instanceof Error && err.message.trim()) return err.message;
    return fallback;
  }

  function formatBytes(bytes: number | null | undefined): string {
    if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) return 'n/a';
    if (bytes <= 0) return '0 B';
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
    const idx = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
    const val = bytes / Math.pow(1024, idx);
    return `${val >= 100 ? val.toFixed(0) : val.toFixed(1)} ${units[idx]}`;
  }

  function matchingDiskSpace(folderPath: string): DiskSpaceDto | undefined {
    return diskSpace.find((d) => d.path === folderPath);
  }

  function diskUsagePercent(space: DiskSpaceDto | undefined): number | null {
    if (!space || space.total_space <= 0) return null;
    const used = Math.max(0, space.total_space - space.free_space);
    return Math.min(100, Math.max(0, Math.round((used / space.total_space) * 100)));
  }

  async function loadAllForScope(scope: MediaScope): Promise<void> {
    const seq = ++loadSeq;
    const library = scope === 'movie' ? 'radarr' : 'sonarr';
    loading = true;
    loadError = '';
    try {
      const [roots, qProfiles, dProfiles, tagList, disk, healthRes, statusRes, colList] =
        await Promise.all([
          api.get<RootFolderDto[]>('/api/arr/config/root-folders', { query: { library } }),
          api.get<QualityProfileDto[]>('/api/arr/config/quality-profiles', { query: { library } }),
          api.get<DelayProfileDto[]>('/api/arr/config/delay-profiles', { query: { library } }),
          api.get<TagDto[]>('/api/arr/config/tags', { query: { library } }),
          api.get<DiskSpaceListDto>('/api/arr/disk-space', { query: { library } }),
          api.get<HealthListDto>('/api/arr/health', { query: { library } }),
          api.get<InstanceStatusListDto>('/api/arr/status', { query: { library } }),
          scope === 'movie'
            ? api.get<CollectionDto[]>('/api/arr/config/collections', { query: { library } })
            : Promise.resolve<CollectionDto[]>([]),
        ]);
      if (seq !== loadSeq) return;
      rootFolders = roots;
      qualityProfiles = qProfiles;
      delayProfiles = dProfiles;
      tags = tagList;
      diskSpace = disk.items;
      health = healthRes.items;
      engineStatus = statusRes.items;
      collections = colList;
    } catch (err) {
      if (seq !== loadSeq) return;
      loadError = extractError(
        err,
        'Could not load embedded library configuration. Verify server connectivity and click Refresh.',
      );
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  async function refreshStorageAndHealth(): Promise<void> {
    const library = libraryParam;
    const [rootsResult, diskResult, healthResult] = await Promise.allSettled([
      api.get<RootFolderDto[]>('/api/arr/config/root-folders', { query: { library } }),
      api.get<DiskSpaceListDto>('/api/arr/disk-space', { query: { library } }),
      api.get<HealthListDto>('/api/arr/health', { query: { library } }),
    ]);
    if (rootsResult.status === 'fulfilled') rootFolders = rootsResult.value;
    if (diskResult.status === 'fulfilled') diskSpace = diskResult.value.items;
    if (healthResult.status === 'fulfilled') health = healthResult.value.items;
  }

  function switchScope(next: MediaScope): void {
    if (mediaScope === next) return;
    mediaScope = next;
    rootError = '';
    void loadAllForScope(next);
  }

  async function saveQualityProfile(profile: QualityProfileDto): Promise<void> {
    const saved = await api.post<QualityProfileDto>('/api/arr/config/quality-profiles', profile, {
      query: { library: libraryParam },
    });
    const exists = qualityProfiles.some((p) => p.id === saved.id);
    qualityProfiles = exists
      ? qualityProfiles.map((p) => (p.id === saved.id ? saved : p))
      : [...qualityProfiles, saved];
    toasts.success(`Quality profile "${saved.name}" saved.`);
    void refreshStorageAndHealth();
  }

  async function deleteQualityProfile(id: number): Promise<void> {
    await api.del(`/api/arr/config/quality-profiles/${id}`, { query: { library: libraryParam } });
    qualityProfiles = qualityProfiles.filter((p) => p.id !== id);
    toasts.success('Quality profile deleted.');
    void refreshStorageAndHealth();
  }

  function validateFolderPath(raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed)
      return 'Enter an absolute directory path on the server (for example /media/movies).';
    if (!trimmed.startsWith('/'))
      return 'Root folder path must be an absolute path starting with "/".';
    if (trimmed.split('/').includes('..'))
      return 'Root folder path must not contain ".." parent traversal segments.';
    return '';
  }

  async function handleAddRootFolder(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    rootError = validateFolderPath(newRootPath);
    if (rootError) return;
    addingRoot = true;
    try {
      const body: AddRootFolderRequest = { path: newRootPath.trim() };
      await api.post<RootFolderDto>('/api/arr/config/root-folders', body, {
        query: { library: libraryParam },
      });
      newRootPath = '';
      toasts.success('Root folder registered.');
      await refreshStorageAndHealth();
    } catch (err) {
      rootError = extractError(
        err,
        'Could not add root folder. Check folder permissions and ensure the path is not already registered.',
      );
    } finally {
      addingRoot = false;
    }
  }

  async function handleRemoveRootFolder(folder: RootFolderDto): Promise<void> {
    rootError = '';
    removingRootId = folder.id;
    try {
      await api.del(`/api/arr/config/root-folders/${folder.id}`, {
        query: { library: libraryParam },
      });
      rootFolders = rootFolders.filter((r) => r.id !== folder.id);
      toasts.success(`Removed root folder ${folder.path}.`);
      await refreshStorageAndHealth();
    } catch (err) {
      rootError = extractError(
        err,
        `Could not remove root folder "${folder.path}". Reassign titles stored in this root before removing it.`,
      );
    } finally {
      removingRootId = null;
    }
  }

  async function runExistingDiskScan(
    overrideKind?: ScanScopeOption,
    overridePath?: string,
  ): Promise<void> {
    scanError = '';
    const trimmedPath = (overridePath ?? scanPathOverride).trim();
    if (trimmedPath) {
      const pathProblem = validateFolderPath(trimmedPath);
      if (pathProblem) {
        scanError = pathProblem;
        return;
      }
    }
    let effectiveKind: ScanScopeOption = overrideKind ?? scanScope;
    if (trimmedPath && effectiveKind === 'all') {
      const matchesKnownRoot = rootFolders.some(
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
      await refreshStorageAndHealth();
    } catch (err) {
      scanError = extractError(
        err,
        'Disk folder scan failed. Configure at least one root folder or provide a readable directory path.',
      );
    } finally {
      scanningDisk = false;
    }
  }

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'tune',
      title: 'Embedded Library Profiles & Roots',
      accent: 'var(--cui-primary)',
    });
    void loadAllForScope(mediaScope);
  });
</script>

<svelte:head>
  <title>Embedded Library Profiles &amp; Roots - Flasharr</title>
</svelte:head>

<div class="arr-settings-hub">
  <section class="control-strip" aria-label="Embedded library engine scope">
    <div class="scope-left">
      <div class="scope-toggle" role="tablist" aria-label="Library media engine scope">
        <button
          type="button"
          role="tab"
          aria-selected={mediaScope === 'movie'}
          class="scope-btn"
          class:active={mediaScope === 'movie'}
          onclick={() => switchScope('movie')}
        >
          <span class="material-icons" aria-hidden="true">movie</span>
          <span>Movies · Radarr-Lite</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={mediaScope === 'series'}
          class="scope-btn"
          class:active={mediaScope === 'series'}
          onclick={() => switchScope('series')}
        >
          <span class="material-icons" aria-hidden="true">live_tv</span>
          <span>TV Series · Sonarr-Lite</span>
        </button>
      </div>

      <div class="engine-pills">
        <Badge variant="success" size="sm" noDot={false} text="EMBEDDED ENGINE ACTIVE" />
        {#if engineStatus[0]}
          <Badge
            variant="default"
            size="sm"
            text={`v${engineStatus[0].version}${engineStatus[0].branch ? ` · ${engineStatus[0].branch}` : ''}`}
          />
        {/if}
      </div>
    </div>

    <div class="scope-right">
      <Button
        variant="ghost"
        size="sm"
        icon="refresh"
        {loading}
        onclick={() => void loadAllForScope(mediaScope)}
      >
        REFRESH
      </Button>
    </div>
  </section>

  {#if loadError && rootFolders.length === 0 && qualityProfiles.length === 0 && !loading}
    <ErrorState
      title="Embedded library configuration unavailable"
      message={loadError}
      onRetry={() => void loadAllForScope(mediaScope)}
    />
  {:else if loadError}
    <div class="inline-alert danger" role="alert">
      <span class="material-icons" aria-hidden="true">error_outline</span>
      <span class="alert-text">{loadError}</span>
      <Button
        variant="ghost"
        size="sm"
        icon="refresh"
        onclick={() => void loadAllForScope(mediaScope)}>RETRY</Button
      >
    </div>
  {/if}

  <section class="priority-banner" aria-labelledby="priority-banner-title">
    <div class="banner-halftone" aria-hidden="true"></div>
    <div class="priority-head">
      <div class="priority-title-row">
        <span class="material-icons priority-icon" aria-hidden="true">route</span>
        <h2 id="priority-banner-title">Automated Acquisition Priority Pipeline</h2>
      </div>
      <span class="priority-policy">
        Single best edition per title · Safe atomic upgrade replacement · Zero external *arr
        required
      </span>
    </div>

    <ol class="priority-chain" aria-label="Automated engine source priority order">
      {#each ACQUISITION_PRIORITY_CHAIN as stage, idx (stage.rank)}
        <li class="priority-step">
          <div class="step-card">
            <div class="step-main">
              <span class="material-icons step-icon" aria-hidden="true">{stage.icon}</span>
              <strong class="step-title">{stage.title}</strong>
              <Badge variant={stage.accent} size="xs" text={stage.bonus} />
            </div>
            <p class="step-engine">{stage.engine}</p>
          </div>
          {#if idx < ACQUISITION_PRIORITY_CHAIN.length - 1}
            <span class="chain-arrow" aria-hidden="true">→</span>
          {/if}
        </li>
      {/each}
    </ol>
  </section>

  <div class="command-grid">
    <div class="primary-col">
      <section class="hub-card" aria-labelledby="roots-scan-heading">
        <div class="card-halftone" aria-hidden="true"></div>

        <header class="card-header">
          <div class="card-title-row">
            <span class="material-icons card-icon" aria-hidden="true">create_new_folder</span>
            <h2 id="roots-scan-heading">ROOT FOLDERS &amp; EXISTING-DISK LIBRARY SCANNER</h2>
            <Badge
              variant="primary"
              size="xs"
              text={`${rootFolders.length} ${mediaScope === 'movie' ? 'MOVIE' : 'SERIES'} ${rootFolders.length === 1 ? 'ROOT' : 'ROOTS'}`}
            />
          </div>
        </header>

        <div class="card-body">
          <p class="card-desc">
            Register storage roots for {mediaScope === 'movie' ? 'Movies' : 'TV Series'} and adopt pre-existing
            media folders on disk with pure-Rust MKV/MP4 stream probing and <code>.vi</code> /
            <code>.en</code> sidecar subtitle linking.
          </p>

          <div class="roots-block">
            <form class="inline-add-form" onsubmit={handleAddRootFolder}>
              <label class="sr-only" for="new-root-folder-input">
                New {mediaScope} root folder path
              </label>
              <input
                id="new-root-folder-input"
                class="cyber-input"
                type="text"
                bind:value={newRootPath}
                placeholder={mediaScope === 'movie' ? '/media/movies' : '/media/tv'}
                autocomplete="off"
              />
              <Button
                type="submit"
                variant="primary"
                size="sm"
                icon="add"
                loading={addingRoot}
                disabled={addingRoot}
              >
                ADD ROOT FOLDER
              </Button>
            </form>

            {#if rootError}
              <div class="inline-alert danger" role="alert">
                <span class="material-icons" aria-hidden="true">warning_amber</span>
                <span class="alert-text">{rootError}</span>
              </div>
            {/if}

            {#if rootFolders.length === 0}
              <div class="empty-box">
                <span class="material-icons" aria-hidden="true">folder_off</span>
                <div>
                  <strong>
                    No {mediaScope === 'movie' ? 'movie' : 'series'} root folders registered
                  </strong>
                  <p>
                    Add an absolute folder path above (such as
                    <code>{mediaScope === 'movie' ? '/media/movies' : '/media/tv'}</code>) to store
                    placements and enable 1-click disk scanning.
                  </p>
                </div>
              </div>
            {:else}
              <ul class="root-list" aria-label="Configured root folders">
                {#each rootFolders as folder (folder.id)}
                  {@const space = matchingDiskSpace(folder.path)}
                  {@const usedPct = diskUsagePercent(space)}
                  <li class="root-row">
                    <div class="root-info">
                      <div class="root-path-line">
                        <span class="material-icons root-folder-icon" aria-hidden="true">
                          folder
                        </span>
                        <strong class="root-path">{folder.path}</strong>
                      </div>
                      <div class="root-space-line">
                        <span class="space-metric">
                          FREE: <b>{formatBytes(folder.free_space ?? space?.free_space)}</b>
                        </span>
                        {#if space && space.total_space > 0}
                          <span class="space-sep">·</span>
                          <span class="space-metric">
                            TOTAL: <b>{formatBytes(space.total_space)}</b>
                          </span>
                          {#if usedPct !== null}
                            <span class="space-bar" aria-hidden="true">
                              <span
                                class="space-bar-fill"
                                class:high={usedPct >= 90}
                                style:width={`${usedPct}%`}
                              ></span>
                            </span>
                            <span class="space-pct">{usedPct}% USED</span>
                          {/if}
                        {/if}
                      </div>
                    </div>

                    <div class="root-actions">
                      <Button
                        variant="ghost"
                        size="sm"
                        icon="radar"
                        disabled={scanningDisk}
                        onclick={() => void runExistingDiskScan(mediaScope, folder.path)}
                      >
                        Scan Root
                      </Button>
                      <Button
                        variant="danger"
                        size="sm"
                        icon="delete_outline"
                        loading={removingRootId === folder.id}
                        disabled={removingRootId === folder.id}
                        onclick={() => void handleRemoveRootFolder(folder)}
                      >
                        Remove
                      </Button>
                    </div>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>

          <div class="scan-console">
            <div class="scan-console-head">
              <div class="scan-console-title">
                <span class="material-icons" aria-hidden="true">radar</span>
                <h3>1-Click Existing-Disk Library Adoption</h3>
              </div>
              <span class="mono-tag">POST /api/library/scan</span>
            </div>

            <div class="scan-controls-grid">
              <label class="field-col" for="disk-scan-scope">
                <span class="field-caption">SCAN TARGET SCOPE</span>
                <select id="disk-scan-scope" class="cyber-select" bind:value={scanScope}>
                  <option value="all">All Library Roots (Movies &amp; Series)</option>
                  <option value="movie">Movies Roots Only</option>
                  <option value="series">TV Series Roots Only</option>
                </select>
              </label>

              <label class="field-col" for="disk-scan-path">
                <span class="field-caption">OPTIONAL DIRECTORY OVERRIDE</span>
                <input
                  id="disk-scan-path"
                  class="cyber-input"
                  type="text"
                  bind:value={scanPathOverride}
                  placeholder="Leave blank to scan all configured roots"
                  autocomplete="off"
                />
              </label>

              <div class="scan-cta-col">
                <Button
                  variant="primary"
                  size="md"
                  icon="radar"
                  width="100%"
                  loading={scanningDisk}
                  disabled={scanningDisk}
                  onclick={() => void runExistingDiskScan()}
                >
                  Scan Existing Disk Folders
                </Button>
              </div>
            </div>

            {#if scanError}
              <div class="inline-alert danger" role="alert">
                <span class="material-icons" aria-hidden="true">error_outline</span>
                <span class="alert-text">{scanError}</span>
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
                    <span class="material-icons" aria-hidden="true">verified</span>
                    <span>
                      Zero unmatched files. Every discovered video container passed header
                      verification and catalog linking.
                    </span>
                  </div>
                {:else}
                  {@const visibleUnmatched = showAllUnmatched
                    ? scanResult.unmatched_files
                    : scanResult.unmatched_files.slice(0, 12)}
                  <div class="unmatched-panel">
                    <div class="unmatched-head">
                      <div class="unmatched-title">
                        <span class="material-icons" aria-hidden="true">rule_folder</span>
                        <strong>
                          Unmatched / Rejected Disk Files ({scanResult.unmatched_files.length})
                        </strong>
                      </div>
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
                                <b>
                                  {item.parsed_title}{item.parsed_year
                                    ? ` (${item.parsed_year})`
                                    : ''}
                                </b>
                              </span>
                              <span>·</span>
                            {/if}
                            <span class="unmatched-reason">{item.reason}</span>
                          </div>
                        </li>
                      {/each}
                    </ul>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        </div>
      </section>

      <QualityProfileEditor
        profiles={qualityProfiles}
        {mediaScope}
        {loading}
        onSave={saveQualityProfile}
        onDelete={deleteQualityProfile}
      />

      <TrashGuidesSyncPanel profiles={qualityProfiles} {mediaScope} />

      <OutsideListsPanel {mediaScope} {rootFolders} profiles={qualityProfiles} />
    </div>

    <ArrAuxSettingsPanels
      {mediaScope}
      {libraryParam}
      bind:delayProfiles
      bind:tags
      bind:collections
      {health}
      {engineStatus}
    />
  </div>
</div>

<style>
  .arr-settings-hub,
  .priority-banner,
  .primary-col,
  .hub-card,
  .card-body,
  .step-card,
  .field-col,
  .root-info,
  .scan-console,
  .scan-report,
  .scan-stat,
  .unmatched-panel,
  .unmatched-row {
    display: flex;
    flex-direction: column;
  }

  .arr-settings-hub {
    gap: var(--cui-space-md);
    max-width: 1520px;
    width: 100%;
    margin: 0 auto;
    padding: var(--cui-space-md);
    color: var(--cui-text-primary);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .control-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-surface-2) 78%, transparent);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
  }

  .scope-left,
  .engine-pills,
  .scope-right,
  .card-title-row,
  .inline-add-form,
  .inline-alert,
  .root-space-line,
  .unmatched-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .scope-left {
    gap: var(--cui-space-sm);
  }

  .scope-toggle {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    min-height: 38px;
    max-width: 100%;
    gap: 2px;
    padding: 4px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .scope-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    height: 30px;
    min-height: 30px;
    padding: 0 0.78rem;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm, 6px);
    background: transparent;
    color: var(--cui-text-tertiary);
    font: 800 0.72rem var(--cui-font-mono);
    letter-spacing: 0.07em;
    text-transform: uppercase;
    white-space: nowrap;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .scope-btn .material-icons {
    font-size: 0.96rem;
  }

  .scope-btn:hover:not(.active) {
    color: var(--cui-text-secondary);
  }

  .scope-btn.active {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    box-shadow:
      0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 15%, transparent);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .priority-banner {
    position: relative;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
    background: linear-gradient(
      125deg,
      color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-2)) 0%,
      var(--cui-glass-heavy) 60%,
      color-mix(in srgb, var(--cui-accent) 5%, var(--cui-glass-heavy)) 100%
    );
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .banner-halftone,
  .card-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
  }

  .priority-head,
  .priority-chain,
  .hub-card > :not(.card-halftone) {
    position: relative;
    z-index: var(--cui-z-base);
  }

  .priority-head,
  .scan-console-head,
  .unmatched-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .priority-title-row,
  .scan-console-title,
  .unmatched-title,
  .step-main,
  .root-path-line,
  .unmatched-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .priority-icon,
  .card-icon,
  .scan-console-title {
    color: var(--cui-primary);
  }

  .priority-title-row h2,
  .scan-console-title h3 {
    margin: 0;
    font: 700 var(--cui-text-base) var(--cui-font-heading);
    color: var(--cui-text-primary);
  }

  .priority-policy {
    font: 0.72rem var(--cui-font-mono);
    letter-spacing: 0.05em;
    color: var(--cui-secondary);
  }

  .priority-chain {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .priority-step {
    display: flex;
    align-items: stretch;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .step-card {
    flex: 1;
    gap: 6px;
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-surface-1) 90%, transparent);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-surface, 10px);
    min-width: 0;
  }

  .priority-step:first-child .step-card {
    border-color: color-mix(in srgb, var(--cui-gold) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 6%, var(--cui-surface-1));
  }

  .field-caption,
  .mono-tag,
  .stat-lbl {
    font: 700 0.66rem var(--cui-font-mono);
    letter-spacing: 0.1em;
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }

  .step-icon,
  .root-folder-icon {
    font-size: 1rem;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .priority-step:first-child .step-icon {
    color: var(--cui-gold);
  }

  .step-title {
    flex: 1;
    min-width: 0;
    font: 700 var(--cui-text-sm) / 1.25 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }

  .step-engine {
    margin: 0;
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .chain-arrow {
    display: inline-flex;
    align-items: center;
    font: 800 1rem var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .command-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.45fr) minmax(320px, 0.95fr);
    gap: var(--cui-space-md);
    align-items: start;
  }

  .primary-col {
    gap: var(--cui-space-md);
    min-width: 0;
  }

  .hub-card {
    position: relative;
    background: var(--cui-glass);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .card-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.7rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 10%, transparent),
      transparent 75%
    );
  }

  .card-title-row h2 {
    margin: 0;
    font: 800 0.78rem/1.2 var(--cui-font-heading);
    letter-spacing: 0.1em;
    color: var(--cui-text-primary);
  }

  .card-body {
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
  }

  .card-desc {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    max-width: 72ch;
  }

  .card-desc code,
  .empty-box code {
    padding: 0.1rem 0.35rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
  }

  .inline-add-form .cyber-input {
    flex: 1;
    min-width: 190px;
  }

  .cyber-input,
  .cyber-select {
    width: 100%;
    min-height: 40px;
    padding: 0.5rem 0.75rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font: var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .cyber-select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  .cyber-input:focus-visible,
  .cyber-select:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
    border-color: var(--cui-primary);
  }

  .field-col {
    gap: 5px;
    min-width: 0;
  }

  .inline-alert {
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    font-size: var(--cui-text-xs);
  }

  .inline-alert.danger {
    background: color-mix(in srgb, var(--cui-danger) 9%, var(--cui-surface-1));
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .alert-text {
    flex: 1;
    min-width: 180px;
  }

  .roots-block,
  .root-list,
  .unmatched-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .unmatched-list {
    max-height: 240px;
    overflow-y: auto;
  }

  .root-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-surface, 10px);
  }

  .root-info {
    gap: 4px;
    flex: 1 1 260px;
    min-width: 0;
  }

  .root-path,
  .unmatched-path {
    font: var(--cui-text-sm) var(--cui-font-mono);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
    word-break: normal;
  }

  .unmatched-path {
    font-size: 0.72rem;
  }

  .root-space-line {
    font: 0.72rem var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .space-metric b {
    color: var(--cui-text-primary);
  }

  .space-sep,
  .space-pct {
    color: var(--cui-text-tertiary);
  }

  .space-pct {
    font-size: 0.66rem;
  }

  .space-bar {
    width: 72px;
    height: 6px;
    background: var(--cui-surface-3);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    overflow: hidden;
  }

  .space-bar-fill {
    display: block;
    height: 100%;
    background: var(--cui-primary);
  }

  .space-bar-fill.high {
    background: var(--cui-danger);
  }

  .root-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .scan-console {
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    border-radius: var(--cui-radius-surface, 10px);
  }

  .scan-controls-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
    align-items: end;
  }

  .scan-cta-col {
    grid-column: 1 / -1;
    display: flex;
    align-items: flex-end;
    min-width: 0;
  }

  .scan-report {
    gap: var(--cui-space-sm);
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-glass-border);
  }

  .scan-metrics-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(125px, 1fr));
    gap: var(--cui-space-xs);
  }

  .scan-stat {
    gap: 2px;
    padding: 0.55rem 0.7rem;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .scan-stat.highlight {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 7%, var(--cui-surface-2));
  }

  .stat-val {
    font: 800 var(--cui-text-xl) var(--cui-font-mono);
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .scan-stat.highlight .stat-val {
    color: var(--cui-secondary);
  }

  .scan-stat.muted .stat-val {
    color: var(--cui-text-secondary);
  }

  .unmatched-clear {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 0.6rem 0.75rem;
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
  }

  .unmatched-panel {
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    background: var(--cui-surface-2);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 35%, var(--cui-glass-border));
    border-radius: var(--cui-radius-surface, 10px);
  }

  .unmatched-title {
    color: var(--cui-gold);
    font-size: var(--cui-text-xs);
  }

  .unmatched-row {
    gap: 4px;
    padding: 0.5rem 0.7rem;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .unmatched-meta {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .unmatched-reason {
    font-family: var(--cui-font-mono);
    color: var(--cui-gold);
  }

  .empty-box {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-surface, 10px);
    background: color-mix(in srgb, var(--cui-surface-1) 85%, transparent);
    color: var(--cui-text-secondary);
  }

  .empty-box .material-icons {
    color: var(--cui-primary);
    font-size: 1.4rem;
  }

  .empty-box strong {
    display: block;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    margin-bottom: 3px;
  }

  .empty-box p {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }

  @media (max-width: 1180px) {
    .priority-chain {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .chain-arrow {
      display: none;
    }
    .command-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 960px) {
    .scan-controls-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 767px) {
    .arr-settings-hub {
      padding: var(--cui-space-sm);
    }
    .card-body {
      padding: var(--cui-space-md);
    }
    .priority-chain {
      grid-template-columns: 1fr;
    }
  }
</style>
