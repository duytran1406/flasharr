<script lang="ts">
  /**
   * Embedded Library Profiles, Root Folders, 1-Click Disk Scanner, Delay Profiles & Tags Hub
   * (`/arr/settings` — Milestone 5 KR5.1 & KR5.3).
   */
  import { onMount } from 'svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import type { BadgeVariant } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { toasts } from '$lib/stores/toasts';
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
  import type { SaveTagRequest } from '$lib/api/generated/SaveTagRequest';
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

  const PROTOCOL_OPTIONS: readonly { value: string; label: string; badge: BadgeVariant }[] = [
    { value: 'debrid_direct', label: 'Fshare VIP & Cached Debrid (Instant HTTP)', badge: 'vip' },
    { value: 'direct_http', label: 'Direct HTTP / DDL Stream', badge: 'primary' },
    { value: 'torrent', label: 'Native BitTorrent (librqbit)', badge: 'purple' },
    { value: 'usenet', label: 'Legacy Usenet Compatibility', badge: 'grey' },
  ];

  let mediaScope = $state<MediaScope>('movie');
  const libraryParam = $derived(mediaScope === 'movie' ? 'radarr' : 'sonarr');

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

  let delayEditorOpen = $state(false);
  let delayDraft = $state<DelayProfileDto>({
    id: 0,
    name: '',
    delay_seconds: 0,
    preferred_protocol: 'debrid_direct',
  });
  let savingDelay = $state(false);
  let deletingDelayId = $state<number | null>(null);
  let delayError = $state('');

  let newTagLabel = $state('');
  let editingTagId = $state<number | null>(null);
  let editingTagLabel = $state('');
  let savingTag = $state(false);
  let deletingTagId = $state<number | null>(null);
  let tagError = $state('');

  let editingCollectionId = $state<number | null>(null);
  let draftCollectionTitle = $state('');
  let draftCollectionTmdb = $state('');
  let draftCollectionMovies = $state('');
  let savingCollection = $state(false);
  let collectionError = $state('');

  function extractError(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message;
    if (err instanceof Error && err.message.trim()) return err.message;
    return fallback;
  }

  function formatBytes(bytes: number | null | undefined): string {
    if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) return '—';
    if (bytes <= 0) return '0 B';
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
    const idx = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
    const val = bytes / Math.pow(1024, idx);
    return `${val >= 100 ? val.toFixed(0) : val.toFixed(1)} ${units[idx]}`;
  }

  function formatDelayWindow(seconds: number): string {
    if (seconds <= 0) return '0s · Instant Grab';
    if (seconds < 60) return `${seconds}s hold`;
    if (seconds < 3600) {
      const mins = Math.floor(seconds / 60);
      const rem = seconds % 60;
      return rem > 0 ? `${mins}m ${rem}s hold` : `${mins}m hold`;
    }
    const hrs = Math.floor(seconds / 3600);
    const mins = Math.floor((seconds % 3600) / 60);
    return mins > 0 ? `${hrs}h ${mins}m hold` : `${hrs}h hold`;
  }

  function protocolMeta(proto: string): { label: string; badge: BadgeVariant } {
    const found = PROTOCOL_OPTIONS.find((p) => p.value.toLowerCase() === proto.toLowerCase());
    return found ? { label: found.label, badge: found.badge } : { label: proto, badge: 'default' };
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
    editingCollectionId = null;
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

  function openNewDelayProfile(): void {
    delayDraft = { id: 0, name: '', delay_seconds: 0, preferred_protocol: 'debrid_direct' };
    delayError = '';
    delayEditorOpen = true;
  }

  function openEditDelayProfile(profile: DelayProfileDto): void {
    delayDraft = { ...profile };
    delayError = '';
    delayEditorOpen = true;
  }

  async function handleSaveDelayProfile(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    delayError = '';
    const cleanName = delayDraft.name.trim();
    if (!cleanName) {
      delayError = 'Delay profile name is required.';
      return;
    }
    const cleanSeconds = Math.max(0, Math.floor(Number(delayDraft.delay_seconds) || 0));
    savingDelay = true;
    try {
      const payload: DelayProfileDto = {
        id: delayDraft.id,
        name: cleanName,
        delay_seconds: cleanSeconds,
        preferred_protocol: delayDraft.preferred_protocol || 'debrid_direct',
      };
      const saved = await api.post<DelayProfileDto>('/api/arr/config/delay-profiles', payload, {
        query: { library: libraryParam },
      });
      const exists = delayProfiles.some((d) => d.id === saved.id);
      delayProfiles = exists
        ? delayProfiles.map((d) => (d.id === saved.id ? saved : d))
        : [...delayProfiles, saved];
      delayEditorOpen = false;
      toasts.success(`Delay profile "${saved.name}" saved.`);
    } catch (err) {
      delayError = extractError(err, 'Could not save delay profile. Check the name and try again.');
    } finally {
      savingDelay = false;
    }
  }

  async function handleDeleteDelayProfile(profile: DelayProfileDto): Promise<void> {
    delayError = '';
    deletingDelayId = profile.id;
    try {
      await api.del(`/api/arr/config/delay-profiles/${profile.id}`, {
        query: { library: libraryParam },
      });
      delayProfiles = delayProfiles.filter((d) => d.id !== profile.id);
      if (delayEditorOpen && delayDraft.id === profile.id) delayEditorOpen = false;
      toasts.success(`Delay profile "${profile.name}" deleted.`);
    } catch (err) {
      delayError = extractError(err, `Could not delete delay profile "${profile.name}".`);
    } finally {
      deletingDelayId = null;
    }
  }

  async function handleAddTag(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    tagError = '';
    const clean = newTagLabel.trim();
    if (!clean) {
      tagError = 'Tag label must not be empty.';
      return;
    }
    savingTag = true;
    try {
      const body: SaveTagRequest = { label: clean };
      const created = await api.post<TagDto>('/api/arr/config/tags', body, {
        query: { library: libraryParam },
      });
      if (!tags.some((t) => t.id === created.id)) tags = [...tags, created];
      newTagLabel = '';
      toasts.success(`Tag "${created.label}" ready.`);
    } catch (err) {
      tagError = extractError(err, 'Could not create tag. Verify the tag label and try again.');
    } finally {
      savingTag = false;
    }
  }

  function startRenameTag(tag: TagDto): void {
    editingTagId = tag.id;
    editingTagLabel = tag.label;
    tagError = '';
  }

  async function handleRenameTag(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (editingTagId === null) return;
    tagError = '';
    const clean = editingTagLabel.trim();
    if (!clean) {
      tagError = 'Tag label must not be empty.';
      return;
    }
    savingTag = true;
    try {
      const body: SaveTagRequest = { label: clean };
      const updated = await api.put<TagDto>(`/api/arr/config/tags/${editingTagId}`, body, {
        query: { library: libraryParam },
      });
      tags = tags.map((t) => (t.id === updated.id ? updated : t));
      editingTagId = null;
      editingTagLabel = '';
      toasts.success(`Tag renamed to "${updated.label}".`);
    } catch (err) {
      tagError = extractError(
        err,
        'Could not rename tag. Ensure no duplicate tag uses that label.',
      );
    } finally {
      savingTag = false;
    }
  }

  async function handleDeleteTag(tag: TagDto): Promise<void> {
    tagError = '';
    deletingTagId = tag.id;
    try {
      await api.del(`/api/arr/config/tags/${tag.id}`, { query: { library: libraryParam } });
      tags = tags.filter((t) => t.id !== tag.id);
      if (editingTagId === tag.id) editingTagId = null;
      toasts.success(`Tag "${tag.label}" deleted.`);
    } catch (err) {
      tagError = extractError(err, `Could not delete tag "${tag.label}".`);
    } finally {
      deletingTagId = null;
    }
  }

  function startEditCollection(col: CollectionDto): void {
    editingCollectionId = col.id;
    draftCollectionTitle = col.title;
    draftCollectionTmdb = col.tmdb_id !== null ? String(col.tmdb_id) : '';
    draftCollectionMovies = col.movie_ids.join(', ');
    collectionError = '';
  }

  async function handleSaveCollection(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (editingCollectionId === null) return;
    const cleanTitle = draftCollectionTitle.trim();
    if (!cleanTitle) {
      collectionError = 'Collection title must not be empty.';
      return;
    }
    const parsedTmdb = draftCollectionTmdb.trim()
      ? Number.parseInt(draftCollectionTmdb.trim(), 10)
      : null;
    const movieIds = draftCollectionMovies
      .split(',')
      .map((part) => Number.parseInt(part.trim(), 10))
      .filter((n) => Number.isFinite(n));
    savingCollection = true;
    collectionError = '';
    try {
      const payload: CollectionDto = {
        id: editingCollectionId,
        title: cleanTitle,
        tmdb_id: parsedTmdb !== null && Number.isFinite(parsedTmdb) ? parsedTmdb : null,
        movie_ids: movieIds,
      };
      const updated = await api.put<CollectionDto>(
        `/api/arr/config/collections/${editingCollectionId}`,
        payload,
        {
          query: { library: 'radarr' },
        },
      );
      collections = collections.map((c) => (c.id === updated.id ? updated : c));
      editingCollectionId = null;
      toasts.success(`Collection "${updated.title}" updated.`);
    } catch (err) {
      collectionError = extractError(err, 'Could not update collection.');
    } finally {
      savingCollection = false;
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

<main class="arr-settings-hub">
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

  {#if loadError}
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
      <span class="priority-policy"
        >Single best edition per title · Safe atomic upgrade replacement · Zero external *arr
        required</span
      >
    </div>

    <ol class="priority-chain" aria-label="Automated engine source priority order">
      {#each ACQUISITION_PRIORITY_CHAIN as stage, idx (stage.rank)}
        <li class="priority-step">
          <div class="step-card">
            <div class="step-top">
              <span class="step-rank">TIER {stage.rank}</span>
              <Badge variant={stage.accent} size="xs" text={stage.bonus} />
            </div>
            <div class="step-main">
              <span class="material-icons step-icon" aria-hidden="true">{stage.icon}</span>
              <strong class="step-title">{stage.title}</strong>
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
          <div class="card-title-group">
            <div class="card-title-row">
              <span class="material-icons card-icon" aria-hidden="true">create_new_folder</span>
              <h2 id="roots-scan-heading">Root Folders &amp; Existing-Disk Library Scanner</h2>
              <Badge
                variant="primary"
                size="xs"
                text={`${rootFolders.length} ${mediaScope === 'movie' ? 'MOVIE' : 'SERIES'} ${rootFolders.length === 1 ? 'ROOT' : 'ROOTS'}`}
              />
            </div>
            <p class="card-desc">
              Register storage roots for {mediaScope === 'movie' ? 'Movies' : 'TV Series'} and adopt pre-existing
              media folders on disk with pure-Rust MKV/MP4 stream probing and `.vi` / `.en` sidecar subtitle
              linking.
            </p>
          </div>
        </header>

        <div class="roots-block">
          <form class="inline-add-form" onsubmit={handleAddRootFolder}>
            <label class="sr-only" for="new-root-folder-input"
              >New {mediaScope} root folder path</label
            >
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
                <strong
                  >No {mediaScope === 'movie' ? 'movie' : 'series'} root folders registered</strong
                >
                <p>
                  Add an absolute folder path above (such as <code
                    >{mediaScope === 'movie' ? '/media/movies' : '/media/tv'}</code
                  >) to store placements and enable 1-click disk scanning.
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
                      <span class="material-icons root-folder-icon" aria-hidden="true">folder</span>
                      <strong class="root-path">{folder.path}</strong>
                    </div>
                    <div class="root-space-line">
                      <span class="space-metric"
                        >FREE: <b>{formatBytes(folder.free_space ?? space?.free_space)}</b></span
                      >
                      {#if space && space.total_space > 0}
                        <span class="space-sep">·</span>
                        <span class="space-metric"
                          >TOTAL: <b>{formatBytes(space.total_space)}</b></span
                        >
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
                    <button
                      type="button"
                      class="mini-action-btn"
                      disabled={scanningDisk}
                      onclick={() => void runExistingDiskScan(mediaScope, folder.path)}
                    >
                      <span class="material-icons" aria-hidden="true">radar</span>Scan Root
                    </button>
                    <button
                      type="button"
                      class="mini-action-btn danger"
                      disabled={removingRootId === folder.id}
                      onclick={() => void handleRemoveRootFolder(folder)}
                    >
                      <span class="material-icons" aria-hidden="true">delete_outline</span
                      >{removingRootId === folder.id ? 'Removing…' : 'Remove'}
                    </button>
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
                  <span class="stat-val">{scanResult.movies_adopted}</span><span class="stat-lbl"
                    >MOVIES ADOPTED</span
                  >
                </div>
                <div class="scan-stat">
                  <span class="stat-val">{scanResult.series_adopted}</span><span class="stat-lbl"
                    >SERIES ADOPTED</span
                  >
                </div>
                <div class="scan-stat">
                  <span class="stat-val">{scanResult.episodes_linked}</span><span class="stat-lbl"
                    >EPISODES LINKED</span
                  >
                </div>
                <div class="scan-stat">
                  <span class="stat-val">{scanResult.files_adopted}</span><span class="stat-lbl"
                    >FILES PROBED</span
                  >
                </div>
                <div class="scan-stat highlight">
                  <span class="stat-val">{scanResult.subtitles_linked}</span><span class="stat-lbl"
                    >.VI / .EN SUBS LINKED</span
                  >
                </div>
                <div class="scan-stat muted">
                  <span class="stat-val">{scanResult.skipped_existing}</span><span class="stat-lbl"
                    >ALREADY TRACKED</span
                  >
                </div>
              </div>

              {#if scanResult.unmatched_files.length === 0}
                <div class="unmatched-clear">
                  <span class="material-icons" aria-hidden="true">verified</span>
                  <span
                    >Zero unmatched files — every discovered video container passed header
                    verification and catalog linking.</span
                  >
                </div>
              {:else}
                {@const visibleUnmatched = showAllUnmatched
                  ? scanResult.unmatched_files
                  : scanResult.unmatched_files.slice(0, 12)}
                <div class="unmatched-panel">
                  <div class="unmatched-head">
                    <div class="unmatched-title">
                      <span class="material-icons" aria-hidden="true">rule_folder</span>
                      <strong
                        >Unmatched / Rejected Disk Files ({scanResult.unmatched_files
                          .length})</strong
                      >
                    </div>
                    {#if scanResult.unmatched_files.length > 12}
                      <button
                        type="button"
                        class="mini-action-btn"
                        onclick={() => (showAllUnmatched = !showAllUnmatched)}
                      >
                        {showAllUnmatched
                          ? 'Show First 12'
                          : `Show All ${scanResult.unmatched_files.length}`}
                      </button>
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
                            <span
                              >Parsed: <b
                                >{item.parsed_title}{item.parsed_year
                                  ? ` (${item.parsed_year})`
                                  : ''}</b
                              ></span
                            >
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
      </section>

      <QualityProfileEditor
        profiles={qualityProfiles}
        {mediaScope}
        {loading}
        onSave={saveQualityProfile}
        onDelete={deleteQualityProfile}
      />
    </div>

    <aside class="secondary-col" aria-label="Delay profiles, tags, and engine diagnostics">
      <section class="hub-card" aria-labelledby="delay-profiles-heading">
        <header class="card-header compact">
          <div class="card-title-group">
            <div class="card-title-row">
              <span class="material-icons card-icon" aria-hidden="true">hourglass_top</span>
              <h2 id="delay-profiles-heading">Delay Profiles</h2>
              <Badge variant="default" size="xs" text={String(delayProfiles.length)} />
            </div>
            <p class="card-desc">
              Hold P2P fallbacks briefly when waiting for Fshare VIP or TorBox cached debrid
              uploads, or grab immediately at 0s.
            </p>
          </div>
          <Button variant="ghost" size="sm" icon="add" onclick={openNewDelayProfile}>ADD</Button>
        </header>

        {#if delayError}
          <div class="inline-alert danger" role="alert">
            <span class="material-icons" aria-hidden="true">warning_amber</span>
            <span class="alert-text">{delayError}</span>
          </div>
        {/if}

        {#if delayEditorOpen}
          <form class="sub-form" onsubmit={handleSaveDelayProfile}>
            <label class="field-col" for="delay-name">
              <span class="field-caption">PROFILE NAME</span>
              <input
                id="delay-name"
                class="cyber-input"
                type="text"
                bind:value={delayDraft.name}
                placeholder="e.g. Fshare VIP 30m Window"
                required
              />
            </label>
            <div class="two-col-fields">
              <label class="field-col" for="delay-proto">
                <span class="field-caption">PREFERRED PROTOCOL</span>
                <select
                  id="delay-proto"
                  class="cyber-select"
                  bind:value={delayDraft.preferred_protocol}
                >
                  {#each PROTOCOL_OPTIONS as opt (opt.value)}
                    <option value={opt.value}>{opt.label}</option>
                  {/each}
                </select>
              </label>
              <label class="field-col" for="delay-seconds">
                <span class="field-caption">HOLD WINDOW (SECONDS)</span>
                <input
                  id="delay-seconds"
                  class="cyber-input"
                  type="number"
                  min="0"
                  step="60"
                  bind:value={delayDraft.delay_seconds}
                />
              </label>
            </div>
            <div class="sub-form-actions">
              <Button
                variant="ghost"
                size="sm"
                disabled={savingDelay}
                onclick={() => (delayEditorOpen = false)}>CANCEL</Button
              >
              <Button
                type="submit"
                variant="primary"
                size="sm"
                icon="save"
                loading={savingDelay}
                disabled={savingDelay}>SAVE DELAY PROFILE</Button
              >
            </div>
          </form>
        {/if}

        {#if delayProfiles.length === 0}
          <p class="empty-line">No delay profiles configured. Instant grab applies by default.</p>
        {:else}
          <ul class="compact-list" aria-label="Configured delay profiles">
            {#each delayProfiles as dp (dp.id)}
              {@const proto = protocolMeta(dp.preferred_protocol)}
              <li class="compact-row">
                <div class="compact-row-main">
                  <strong class="compact-title">{dp.name}</strong>
                  <div class="compact-badges">
                    <Badge variant={proto.badge} size="xs" text={proto.label} />
                    <span class="mono-meta">{formatDelayWindow(dp.delay_seconds)}</span>
                  </div>
                </div>
                <div class="compact-actions">
                  <button
                    type="button"
                    class="mini-action-btn"
                    onclick={() => openEditDelayProfile(dp)}>Edit</button
                  >
                  <button
                    type="button"
                    class="mini-action-btn danger"
                    disabled={deletingDelayId === dp.id}
                    onclick={() => void handleDeleteDelayProfile(dp)}
                  >
                    {deletingDelayId === dp.id ? '…' : 'Delete'}
                  </button>
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <section class="hub-card" aria-labelledby="tags-heading">
        <header class="card-header compact">
          <div class="card-title-group">
            <div class="card-title-row">
              <span class="material-icons card-icon" aria-hidden="true">sell</span>
              <h2 id="tags-heading">Reusable Library Tags</h2>
              <Badge variant="default" size="xs" text={String(tags.length)} />
            </div>
            <p class="card-desc">
              Shared labels across movies, TV series, indexers, and automation rules.
            </p>
          </div>
        </header>

        <form class="inline-add-form" onsubmit={handleAddTag}>
          <label class="sr-only" for="new-tag-input">New tag label</label>
          <input
            id="new-tag-input"
            class="cyber-input"
            type="text"
            bind:value={newTagLabel}
            placeholder="e.g. viet-vip, anime-4k, kids"
            autocomplete="off"
          />
          <Button
            type="submit"
            variant="primary"
            size="sm"
            icon="add"
            loading={savingTag && editingTagId === null}
            disabled={savingTag}>ADD TAG</Button
          >
        </form>

        {#if tagError}
          <div class="inline-alert danger" role="alert">
            <span class="material-icons" aria-hidden="true">warning_amber</span>
            <span class="alert-text">{tagError}</span>
          </div>
        {/if}

        {#if editingTagId !== null}
          <form class="sub-form" onsubmit={handleRenameTag}>
            <label class="field-col" for="rename-tag-input">
              <span class="field-caption">RENAME TAG #{editingTagId}</span>
              <input
                id="rename-tag-input"
                class="cyber-input"
                type="text"
                bind:value={editingTagLabel}
                required
              />
            </label>
            <div class="sub-form-actions">
              <Button
                variant="ghost"
                size="sm"
                disabled={savingTag}
                onclick={() => (editingTagId = null)}>CANCEL</Button
              >
              <Button
                type="submit"
                variant="primary"
                size="sm"
                icon="check"
                loading={savingTag}
                disabled={savingTag}>RENAME</Button
              >
            </div>
          </form>
        {/if}

        {#if tags.length === 0}
          <p class="empty-line">No reusable tags created yet.</p>
        {:else}
          <ul class="tag-matrix" aria-label="Configured tags">
            {#each tags as tag (tag.id)}
              <li class="tag-chip" class:editing={editingTagId === tag.id}>
                <span class="tag-hash">#</span>
                <span class="tag-name">{tag.label}</span>
                <button
                  type="button"
                  class="tag-icon-btn"
                  aria-label={`Rename tag ${tag.label}`}
                  onclick={() => startRenameTag(tag)}
                >
                  <span class="material-icons" aria-hidden="true">edit</span>
                </button>
                <button
                  type="button"
                  class="tag-icon-btn danger"
                  aria-label={`Delete tag ${tag.label}`}
                  disabled={deletingTagId === tag.id}
                  onclick={() => void handleDeleteTag(tag)}
                >
                  <span class="material-icons" aria-hidden="true">close</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      {#if mediaScope === 'movie' && collections.length > 0}
        <section class="hub-card" aria-labelledby="collections-heading">
          <header class="card-header compact">
            <div class="card-title-group">
              <div class="card-title-row">
                <span class="material-icons card-icon" aria-hidden="true">collections_bookmark</span
                >
                <h2 id="collections-heading">TMDB Movie Collections</h2>
                <Badge variant="purple" size="xs" text={String(collections.length)} />
              </div>
            </div>
          </header>

          {#if collectionError}
            <div class="inline-alert danger" role="alert">
              <span class="material-icons" aria-hidden="true">warning_amber</span>
              <span class="alert-text">{collectionError}</span>
            </div>
          {/if}

          {#if editingCollectionId !== null}
            <form class="sub-form" onsubmit={handleSaveCollection}>
              <label class="field-col" for="col-title-input">
                <span class="field-caption">COLLECTION TITLE</span>
                <input
                  id="col-title-input"
                  class="cyber-input"
                  bind:value={draftCollectionTitle}
                  required
                />
              </label>
              <div class="two-col-fields">
                <label class="field-col" for="col-tmdb-input">
                  <span class="field-caption">TMDB ID</span>
                  <input id="col-tmdb-input" class="cyber-input" bind:value={draftCollectionTmdb} />
                </label>
                <label class="field-col" for="col-movies-input">
                  <span class="field-caption">MOVIE IDS</span>
                  <input
                    id="col-movies-input"
                    class="cyber-input"
                    bind:value={draftCollectionMovies}
                  />
                </label>
              </div>
              <div class="sub-form-actions">
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={savingCollection}
                  onclick={() => (editingCollectionId = null)}>CANCEL</Button
                >
                <Button
                  type="submit"
                  variant="primary"
                  size="sm"
                  loading={savingCollection}
                  disabled={savingCollection}>SAVE</Button
                >
              </div>
            </form>
          {/if}

          <ul class="compact-list">
            {#each collections as col (col.id)}
              <li class="compact-row">
                <div class="compact-row-main">
                  <strong class="compact-title">{col.title}</strong>
                  <span class="mono-meta">
                    {col.tmdb_id !== null ? `TMDB ${col.tmdb_id} · ` : ''}{col.movie_ids.length}
                    {col.movie_ids.length === 1 ? 'movie' : 'movies'}
                  </span>
                </div>
                <button
                  type="button"
                  class="mini-action-btn"
                  onclick={() => startEditCollection(col)}>Edit</button
                >
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      <section class="hub-card" aria-labelledby="engine-health-heading">
        <header class="card-header compact">
          <div class="card-title-group">
            <div class="card-title-row">
              <span class="material-icons card-icon" aria-hidden="true">monitor_heart</span>
              <h2 id="engine-health-heading">Engine Health &amp; Diagnostics</h2>
              {#if health.length === 0}
                <Badge variant="success" size="xs" text="HEALTHY" />
              {:else}
                <Badge
                  variant="warning"
                  size="xs"
                  text={`${health.length} NOTICE${health.length === 1 ? '' : 'S'}`}
                />
              {/if}
            </div>
          </div>
        </header>

        {#if health.length === 0}
          <div class="health-ok">
            <span class="material-icons" aria-hidden="true">check_circle</span>
            <span
              >All {mediaScope === 'movie' ? 'Radarr-Lite movie' : 'Sonarr-Lite series'} root folder and
              quality profile checks passed.</span
            >
          </div>
        {:else}
          <ul class="health-list">
            {#each health as issue (issue.source + issue.message)}
              <li
                class="health-item"
                class:is-error={issue.kind === 'error'}
                class:is-warning={issue.kind !== 'error'}
              >
                <div class="health-top">
                  <Badge
                    variant={issue.kind === 'error' ? 'danger' : 'warning'}
                    size="xs"
                    text={issue.kind.toUpperCase()}
                  />
                  <span class="health-source">{issue.source}</span>
                </div>
                <p class="health-msg">{issue.message}</p>
              </li>
            {/each}
          </ul>
        {/if}

        {#if engineStatus.length > 0}
          <div class="runtime-footer">
            {#each engineStatus as st (st.version + (st.branch ?? ''))}
              <span class="mono-meta"
                >FLASHARR CORE v{st.version}{st.branch ? ` · ${st.branch}` : ''}{st.os
                  ? ` · ${st.os}`
                  : ''}</span
              >
            {/each}
          </div>
        {/if}
      </section>
    </aside>
  </div>
</main>

<style>
  .arr-settings-hub,
  .priority-banner,
  .primary-col,
  .secondary-col,
  .hub-card,
  .step-card,
  .card-title-group,
  .field-col,
  .root-info,
  .compact-row-main,
  .scan-console,
  .scan-report,
  .scan-stat,
  .unmatched-panel,
  .unmatched-row,
  .sub-form,
  .health-item {
    display: flex;
    flex-direction: column;
  }
  .arr-settings-hub {
    gap: var(--cui-space-lg);
    max-width: 1480px;
    margin: 0 auto;
    padding: var(--cui-space-lg) var(--cui-screen-margin) var(--cui-space-xxl);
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
    gap: var(--cui-space-md);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
  }
  .scope-left,
  .engine-pills,
  .scope-right,
  .card-title-row,
  .inline-add-form,
  .inline-alert,
  .root-space-line,
  .compact-badges,
  .unmatched-meta,
  .runtime-footer {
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
    max-width: 100%;
    gap: 4px;
    padding: 4px;
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-glass-border);
  }
  .scope-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: 0.45rem 1rem;
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-tertiary);
    font: 700 var(--cui-text-xs) var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .scope-btn .material-icons {
    font-size: 1.05rem;
  }
  .scope-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }
  .scope-btn.active {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-1));
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 45%, transparent);
  }
  .priority-banner {
    position: relative;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg);
    background: linear-gradient(
      125deg,
      color-mix(in srgb, var(--cui-primary) 7%, var(--cui-glass-heavy)) 0%,
      var(--cui-glass-heavy) 55%,
      color-mix(in srgb, var(--cui-accent) 6%, var(--cui-glass-heavy)) 100%
    );
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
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
    mask-image: linear-gradient(to left, black 0%, transparent 68%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 68%);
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
  .health-top,
  .step-main,
  .root-path-line,
  .unmatched-top {
    display: flex;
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
    min-width: 0;
  }
  .priority-step:first-child .step-card {
    border-color: color-mix(in srgb, var(--cui-gold) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 6%, var(--cui-surface-1));
  }
  .step-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xxs);
  }
  .step-rank,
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
    font: 700 var(--cui-text-sm) / 1.25 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .step-engine {
    margin: 0;
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    line-height: 1.35;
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
    gap: var(--cui-space-lg);
    align-items: start;
  }
  .primary-col,
  .secondary-col {
    gap: var(--cui-space-lg);
    min-width: 0;
  }
  .hub-card {
    position: relative;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }
  .card-header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding-bottom: var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .card-header.compact {
    align-items: center;
  }
  .card-title-group,
  .root-info,
  .compact-row-main {
    gap: 4px;
    flex: 1;
    min-width: 0;
  }
  .card-title-row h2 {
    margin: 0;
    font: 700 var(--cui-text-lg) var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .secondary-col .card-title-row h2 {
    font-size: var(--cui-text-base);
  }
  .card-desc {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }
  .inline-add-form .cyber-input {
    flex: 1;
    min-width: 190px;
  }
  .cyber-input,
  .cyber-select {
    width: 100%;
    min-height: var(--cui-touch-min);
    padding: 0.55rem 0.75rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 22%, var(--cui-glass-border));
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font: var(--cui-text-sm) var(--cui-font-mono);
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
  .compact-list,
  .health-list,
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
  .root-row,
  .compact-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }
  .root-path,
  .unmatched-path {
    font: var(--cui-text-sm) var(--cui-font-mono);
    color: var(--cui-text-primary);
    word-break: break-all;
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
  .space-pct,
  .empty-line {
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
  .root-actions,
  .compact-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .scan-console {
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
  }
  .scan-controls-grid {
    display: grid;
    grid-template-columns: minmax(190px, 0.9fr) minmax(210px, 1.1fr) auto;
    gap: var(--cui-space-sm);
    align-items: end;
  }
  .scan-cta-col {
    display: flex;
    align-items: flex-end;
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
  .unmatched-clear,
  .health-ok {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 0.6rem 0.75rem;
    background: color-mix(in srgb, var(--cui-secondary) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    color: var(--cui-secondary);
    font-size: var(--cui-text-xs);
  }
  .unmatched-panel {
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    background: var(--cui-surface-2);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 35%, var(--cui-glass-border));
  }
  .unmatched-title {
    color: var(--cui-gold);
    font-size: var(--cui-text-xs);
  }
  .unmatched-row,
  .health-item {
    gap: 4px;
    padding: 0.5rem 0.7rem;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }
  .unmatched-meta {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }
  .unmatched-reason {
    font-family: var(--cui-font-mono);
    color: var(--cui-gold);
  }
  .sub-form {
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-surface-1);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
  }
  .two-col-fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--cui-space-xs);
  }
  .sub-form-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
  }
  .compact-title {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }
  .mono-meta {
    font: 0.7rem var(--cui-font-mono);
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }
  .mini-action-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: var(--cui-touch-min);
    padding: 0.3rem 0.65rem;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 700 0.7rem var(--cui-font-mono);
    letter-spacing: 0.05em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .mini-action-btn .material-icons,
  .tag-icon-btn .material-icons {
    font-size: 0.92rem;
  }
  .mini-action-btn:hover:not(:disabled) {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: var(--cui-surface-focus);
  }
  .mini-action-btn.danger {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 30%, var(--cui-glass-border));
  }
  .mini-action-btn.danger:hover:not(:disabled) {
    border-color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 12%, var(--cui-surface-2));
    color: var(--cui-text-primary);
  }
  .mini-action-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .tag-matrix {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tag-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 38px;
    padding: 0.2rem 0.4rem 0.2rem 0.65rem;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    font: 0.76rem var(--cui-font-mono);
    color: var(--cui-text-primary);
  }
  .tag-chip.editing {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-1));
  }
  .tag-hash {
    color: var(--cui-primary);
    font-weight: 800;
  }
  .tag-name {
    margin-right: 4px;
  }
  .tag-icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
  }
  .tag-icon-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border);
    background: var(--cui-surface-2);
  }
  .tag-icon-btn.danger:hover:not(:disabled) {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
  }
  .empty-box {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    border: 1px dashed var(--cui-glass-border);
    background: var(--cui-surface-1);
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
  .empty-box p,
  .empty-line,
  .health-msg {
    margin: 0;
    font-size: var(--cui-text-xs);
  }
  .empty-box code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }
  .health-item.is-warning {
    border-color: color-mix(in srgb, var(--cui-gold) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 7%, var(--cui-surface-1));
  }
  .health-item.is-error {
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-1));
  }
  .health-source {
    font: 0.7rem var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }
  .health-msg {
    color: var(--cui-text-primary);
  }
  .runtime-footer {
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-glass-border);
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
    .scan-controls-grid,
    .two-col-fields {
      grid-template-columns: 1fr;
    }
  }
  @media (max-width: 760px) {
    .priority-chain {
      grid-template-columns: 1fr;
    }
  }
</style>
