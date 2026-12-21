<script lang="ts">
  import {
    Activity,
    ArrowRight,
    ChevronRight,
    CircleAlert,
    CircleCheck,
    CloudCheck,
    ExternalLink,
    Film,
    Globe,
    Network,
    RefreshCw,
    Route,
    Settings,
    TriangleAlert,
    Tv,
    X,
    Zap,
  } from 'lucide-svelte';
  /**
   * Library Ops · Media Profiles, Watchlists & Folders (`/arr/settings`).
   * Authentic Sonarr v4 / Radarr v5 / HolyArrs (Profilarr) Tile-Grid + Modal Editor
   * organization across 6 clearly separated Functional Clusters:
   *   1. Quality Profiles (tile grid + `+` Add Quality Profile tile -> Modal)
   *   2. HolyArrs · TRaSH Guides & Custom Format Sync (pack tiles + `+` Custom JSON tile -> Modal)
   *   3. Delay Profiles (default protocol priority + custom delay tiles + `+` Add tile -> Modal)
   *   4. Media Management · Root Folders & Naming (root folder tiles + `+` Add tile + Naming/Disk Scanner tile -> Modal)
   *   5. Import Lists · Watchlist Auto-Sync (TMDB/Trakt/MDBList tiles + `+` Add Import List tile -> Modal)
   *   6. Tags, Franchise Collections & Engine Health (compact tiles -> Modal)
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, ErrorState, Modal } from '@media-set/core-ui';
  import type { BadgeVariant } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import { fetchProfileScoringRules, saveProfileScoringRules } from '$lib/api/p0';
  import type { AddRootFolderRequest } from '$lib/api/generated/AddRootFolderRequest';
  import type { CollectionDto } from '$lib/api/generated/CollectionDto';
  import type { DelayProfileDto } from '$lib/api/generated/DelayProfileDto';
  import type { DiskSpaceDto } from '$lib/api/generated/DiskSpaceDto';
  import type { DiskSpaceListDto } from '$lib/api/generated/DiskSpaceListDto';
  import type { HealthItemDto } from '$lib/api/generated/HealthItemDto';
  import type { HealthListDto } from '$lib/api/generated/HealthListDto';
  import type { InstanceStatusDto } from '$lib/api/generated/InstanceStatusDto';
  import type { InstanceStatusListDto } from '$lib/api/generated/InstanceStatusListDto';
  import type { ProfileScoringRulesDto } from '$lib/api/generated/ProfileScoringRulesDto';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import type { SaveTagRequest } from '$lib/api/generated/SaveTagRequest';
  import type { TagDto } from '$lib/api/generated/TagDto';
  import CollectionEditor from '$lib/components/arr/CollectionEditor.svelte';
  import DelayProfileEditor from '$lib/components/arr/DelayProfileEditor.svelte';
  import DiskScannerCard from '$lib/components/arr/DiskScannerCard.svelte';
  import LibraryOpsNav from '$lib/components/arr/LibraryOpsNav.svelte';
  import OutsideListsPanel from '$lib/components/arr/OutsideListsPanel.svelte';
  import ProfileEditor from '$lib/components/arr/ProfileEditor.svelte';
  import RootFolderEditor from '$lib/components/arr/RootFolderEditor.svelte';
  import TagEditor from '$lib/components/arr/TagEditor.svelte';
  import TrashGuidesSyncPanel from '$lib/components/arr/TrashGuidesSyncPanel.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { toasts } from '$lib/stores/toasts';

  type MediaScope = 'movie' | 'series';

  interface PriorityStage {
    rank: string;
    shortTitle: string;
    title: string;
    engine: string;
    bonus: string;
    accent: BadgeVariant;
    icon: typeof Zap;
  }

  const ACQUISITION_PRIORITY_CHAIN: readonly PriorityStage[] = [
    {
      rank: '01',
      shortTitle: 'Fshare VIP',
      title: '1. Fshare VIP (High-Speed Direct)',
      engine: 'Instant full-speed VIP multi-connection downloads · auto-resume',
      bonus: '+45 PTS',
      accent: 'vip',
      icon: Zap,
    },
    {
      rank: '02',
      shortTitle: 'TorBox Debrid',
      title: '2. TorBox Cached Debrid',
      engine: 'Instant cached downloads over direct HTTP',
      bonus: '+30 PTS',
      accent: 'primary',
      icon: CloudCheck,
    },
    {
      rank: '03',
      shortTitle: 'Direct HTTP',
      title: '3. Direct HTTP',
      engine: 'Direct host & mirror downloads without peer wait',
      bonus: '+15 PTS',
      accent: 'info',
      icon: Globe,
    },
    {
      rank: '04',
      shortTitle: 'Native BitTorrent',
      title: '4. Native BitTorrent',
      engine: 'Built-in BitTorrent fallback · hardlink & seeding safe',
      bonus: 'BASE P2P',
      accent: 'purple',
      icon: Network,
    },
  ];

  let mediaScope = $state<MediaScope>('movie');
  const libraryParam = $derived<'radarr' | 'sonarr'>(mediaScope === 'movie' ? 'radarr' : 'sonarr');

  let rootFolders = $state<RootFolderDto[]>([]);
  let qualityProfiles = $state<QualityProfileDto[]>([]);
  let rulesById = $state<Record<number, ProfileScoringRulesDto | undefined>>({});
  let selectedProfileId = $state<number | null>(null);
  let delayProfiles = $state<DelayProfileDto[]>([]);
  let tags = $state<TagDto[]>([]);
  let collections = $state<CollectionDto[]>([]);
  let diskSpace = $state<DiskSpaceDto[]>([]);
  let health = $state<HealthItemDto[]>([]);
  let engineStatus = $state<InstanceStatusDto[]>([]);

  let loading = $state(true);
  let loadError = $state('');
  let loadSeq = 0;

  let pipelineModalOpen = $state(false);
  let healthModalOpen = $state(false);

  const selectedProfileName = $derived(
    qualityProfiles.find((p) => p.id === selectedProfileId)?.name ?? 'Active Profile',
  );

  function extractError(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message;
    if (err instanceof Error && err.message.trim()) return err.message;
    return fallback;
  }

  async function hydrateScoringRules(profiles: readonly QualityProfileDto[]): Promise<void> {
    if (profiles.length === 0) return;
    const outcomes = await Promise.allSettled(profiles.map((p) => fetchProfileScoringRules(p.id)));
    const nextMap: Record<number, ProfileScoringRulesDto | undefined> = { ...rulesById };
    outcomes.forEach((outcome, idx) => {
      const prof = profiles[idx];
      if (prof && outcome.status === 'fulfilled') {
        nextMap[prof.id] = outcome.value;
      }
    });
    rulesById = nextMap;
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
      if (qProfiles.length > 0 && !qProfiles.some((p) => p.id === selectedProfileId)) {
        selectedProfileId = qProfiles[0]!.id;
      }
      void hydrateScoringRules(qProfiles);
    } catch (err) {
      if (seq !== loadSeq) return;
      loadError = extractError(
        err,
        'Could not load library profiles and folders. Verify server connectivity and click Refresh.',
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
    void loadAllForScope(next);
  }

  function handleScopeKeydown(event: KeyboardEvent): void {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const next: MediaScope =
      event.key === 'Home'
        ? 'movie'
        : event.key === 'End'
          ? 'series'
          : mediaScope === 'movie'
            ? 'series'
            : 'movie';
    switchScope(next);
    queueMicrotask(() => {
      document.getElementById(`arr-scope-tab-${next}`)?.focus();
    });
  }

  async function handleAddRootFolder(path: string): Promise<void> {
    const body: AddRootFolderRequest = { path };
    await api.post<RootFolderDto>('/api/arr/config/root-folders', body, {
      query: { library: libraryParam },
    });
    toasts.success(`Library folder "${path}" registered.`);
    await refreshStorageAndHealth();
  }

  async function handleRemoveRootFolder(folder: RootFolderDto): Promise<void> {
    await api.del(`/api/arr/config/root-folders/${folder.id}`, {
      query: { library: libraryParam },
    });
    rootFolders = rootFolders.filter((r) => r.id !== folder.id);
    toasts.success(`Removed library folder ${folder.path}.`);
    await refreshStorageAndHealth();
  }

  async function handleSaveQualityProfile(
    profile: QualityProfileDto,
    rulesPayload: ProfileScoringRulesDto,
  ): Promise<QualityProfileDto> {
    const saved = await api.post<QualityProfileDto>('/api/arr/config/quality-profiles', profile, {
      query: { library: libraryParam },
    });
    const exists = qualityProfiles.some((p) => p.id === saved.id);
    qualityProfiles = exists
      ? qualityProfiles.map((p) => (p.id === saved.id ? saved : p))
      : [...qualityProfiles, saved];

    try {
      const savedRules = await saveProfileScoringRules(saved.id, {
        ...rulesPayload,
        id: saved.id,
        name: saved.name,
      });
      rulesById = { ...rulesById, [saved.id]: savedRules };
    } catch {
      // Keep base profile saved even if mock environment lacks /rules persistence
    }

    toasts.success(`Quality profile "${saved.name}" saved.`);
    void refreshStorageAndHealth();
    return saved;
  }

  async function handleDeleteQualityProfile(id: number): Promise<void> {
    await api.del(`/api/arr/config/quality-profiles/${id}`, { query: { library: libraryParam } });
    qualityProfiles = qualityProfiles.filter((p) => p.id !== id);
    const nextRules = { ...rulesById };
    delete nextRules[id];
    rulesById = nextRules;
    toasts.success('Quality profile removed.');
    void refreshStorageAndHealth();
  }

  async function handleSaveDelayProfile(profile: DelayProfileDto): Promise<void> {
    const saved = await api.post<DelayProfileDto>('/api/arr/config/delay-profiles', profile, {
      query: { library: libraryParam },
    });
    const exists = delayProfiles.some((d) => d.id === saved.id);
    delayProfiles = exists
      ? delayProfiles.map((d) => (d.id === saved.id ? saved : d))
      : [...delayProfiles, saved];
    toasts.success(`Delay profile "${saved.name}" saved.`);
  }

  async function handleRemoveDelayProfile(id: number): Promise<void> {
    await api.del(`/api/arr/config/delay-profiles/${id}`, { query: { library: libraryParam } });
    delayProfiles = delayProfiles.filter((d) => d.id !== id);
    toasts.success('Delay profile removed.');
  }

  async function handleSaveTag(tag: TagDto): Promise<void> {
    const body: SaveTagRequest = { label: tag.label };
    if (tag.id === 0) {
      const created = await api.post<TagDto>('/api/arr/config/tags', body, {
        query: { library: libraryParam },
      });
      if (!tags.some((t) => t.id === created.id)) tags = [...tags, created];
      toasts.success(`Tag "#${created.label}" created.`);
    } else {
      const updated = await api.put<TagDto>(`/api/arr/config/tags/${tag.id}`, body, {
        query: { library: libraryParam },
      });
      tags = tags.map((t) => (t.id === updated.id ? updated : t));
      toasts.success(`Tag renamed to "#${updated.label}".`);
    }
  }

  async function handleRemoveTag(id: number): Promise<void> {
    await api.del(`/api/arr/config/tags/${id}`, { query: { library: libraryParam } });
    tags = tags.filter((t) => t.id !== id);
    toasts.success('Tag removed.');
  }

  async function handleSaveCollection(collection: CollectionDto): Promise<void> {
    const updated = await api.put<CollectionDto>(
      `/api/arr/config/collections/${collection.id}`,
      collection,
      { query: { library: 'radarr' } },
    );
    collections = collections.map((c) => (c.id === updated.id ? updated : c));
    toasts.success(`Collection "${updated.title}" updated.`);
  }

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'tune',
      title: 'Media Profiles, Watchlists & Folders',
      accent: 'var(--cui-primary)',
    });
    void loadAllForScope(mediaScope);
  });
</script>

<svelte:head>
  <title>Media Profiles, Watchlists &amp; Folders - Flasharr</title>
</svelte:head>

<div class="arr-settings-hub">
  <LibraryOpsNav active="settings" />

  <!-- Sonarr/Radarr Operational Toolbar: Left Scope & Engine Status | Right Pipeline & Actions -->
  <section class="control-strip bento-card" aria-label="Embedded library media scope">
    <div class="scope-left">
      <div class="scope-toggle" role="tablist" aria-label="Library media engine scope">
        <button
          id="arr-scope-tab-movie"
          type="button"
          role="tab"
          aria-selected={mediaScope === 'movie'}
          tabindex={mediaScope === 'movie' ? 0 : -1}
          class="scope-btn"
          class:active={mediaScope === 'movie'}
          onclick={() => switchScope('movie')}
          onkeydown={handleScopeKeydown}
        >
          <Film size={16} aria-hidden="true" />
          <span>Movies · Radarr-Lite</span>
        </button>
        <button
          id="arr-scope-tab-series"
          type="button"
          role="tab"
          aria-selected={mediaScope === 'series'}
          tabindex={mediaScope === 'series' ? 0 : -1}
          class="scope-btn"
          class:active={mediaScope === 'series'}
          onclick={() => switchScope('series')}
          onkeydown={handleScopeKeydown}
        >
          <Tv size={16} aria-hidden="true" />
          <span>TV Series · Sonarr-Lite</span>
        </button>
      </div>

      <button
        type="button"
        class="health-pill-btn"
        class:has-warn={health.length > 0}
        onclick={() => (healthModalOpen = true)}
      >
        {#if health.length === 0}<CircleCheck size={16} aria-hidden="true" />{:else}<TriangleAlert
            size={16}
            aria-hidden="true"
          />{/if}
        <span>
          {health.length === 0
            ? 'Health OK'
            : `${health.length} ${health.length === 1 ? 'Health Notice' : 'Health Notices'}`}
        </span>
      </button>

      {#if engineStatus[0]}
        <Badge
          variant="default"
          size="xs"
          text={`v${engineStatus[0].version}${engineStatus[0].branch ? ` · ${engineStatus[0].branch}` : ''}`}
        />
      {/if}
    </div>

    <div class="scope-right">
      <button
        type="button"
        class="priority-banner"
        aria-label="Inspect 4-stage acquisition priority pipeline"
        onclick={() => (pipelineModalOpen = true)}
      >
        <Route size={16} aria-hidden="true" />
        {#each ACQUISITION_PRIORITY_CHAIN as stage, idx (stage.rank)}
          <span class="priority-step">
            <span class="step-title">{stage.shortTitle}</span>
            {#if idx < ACQUISITION_PRIORITY_CHAIN.length - 1}
              <span class="chain-arrow"><ChevronRight size={14} aria-hidden="true" /></span>
            {/if}
          </span>
        {/each}
      </button>

      <Button href={resolve('/settings')} variant="ghost" size="sm"
        ><Settings size={16} aria-hidden="true" />
        Settings
      </Button>
      <Button
        variant="secondary"
        size="sm"
        {loading}
        onclick={() => void loadAllForScope(mediaScope)}
        ><RefreshCw size={16} aria-hidden="true" />
        Refresh
      </Button>
    </div>
  </section>

  {#if loadError && rootFolders.length === 0 && qualityProfiles.length === 0 && !loading}
    <ErrorState
      title="Library profiles and folders could not be loaded"
      message={loadError}
      onRetry={() => void loadAllForScope(mediaScope)}
    />
  {:else}
    {#if loadError}
      <div class="inline-alert" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{loadError}</span>
        <Button variant="ghost" size="sm" onclick={() => void loadAllForScope(mediaScope)}
          ><RefreshCw size={16} aria-hidden="true" />
          Retry
        </Button>
      </div>
    {/if}

    <!-- 1. Quality Profiles (Sonarr / Radarr Settings -> Profiles) -->
    <section class="arr-section bento-card" aria-labelledby="sec-qp-heading">
      <header class="section-head">
        <div class="section-title-group">
          <h2 id="sec-qp-heading">Quality Profiles</h2>
          <Badge variant="primary" size="xs" text={`${qualityProfiles.length} PROFILES`} />
        </div>
        <span class="section-sub">
          Click any profile tile to edit allowed qualities, cutoff, and VietDub / HDR / Atmos scores
        </span>
      </header>

      <ProfileEditor
        profiles={qualityProfiles}
        {mediaScope}
        bind:selectedProfileId
        {rulesById}
        {loading}
        onSave={handleSaveQualityProfile}
        onRemove={handleDeleteQualityProfile}
      />
    </section>

    <!-- 2. HolyArrs / Profilarr · TRaSH Guides Custom Format Sync -->
    <section class="arr-section bento-card" aria-labelledby="sec-trash-heading">
      <header class="section-head">
        <div class="section-title-group">
          <h2 id="sec-trash-heading">TRaSH Guides &amp; Custom Format Sync</h2>
          <Badge variant="info" size="xs" text={`TARGET: ${selectedProfileName.toUpperCase()}`} />
        </div>
        <span class="section-sub">
          HolyArrs 1-click community format scoring packs — boosts trusted releases, blocks CAMs
          &amp; LQ
        </span>
      </header>

      <TrashGuidesSyncPanel
        profiles={qualityProfiles}
        {mediaScope}
        bind:selectedProfileId
        externalRules={selectedProfileId !== null ? (rulesById[selectedProfileId] ?? null) : null}
        onRulesUpdated={(id, updatedRules) => {
          rulesById = { ...rulesById, [id]: updatedRules };
        }}
      />
    </section>

    <!-- 3. Delay Profiles (Sonarr / Radarr Settings -> Profiles -> Delay Profiles) -->
    <section class="arr-section bento-card" aria-labelledby="sec-delay-heading">
      <header class="section-head">
        <div class="section-title-group">
          <h2 id="sec-delay-heading">Delay Profiles</h2>
          <Badge
            variant={delayProfiles.length > 0 ? 'primary' : 'success'}
            size="xs"
            text={delayProfiles.length > 0 ? `${delayProfiles.length} CUSTOM` : 'INSTANT GRAB'}
          />
        </div>
        <span class="section-sub">
          Protocol preference order and optional torrent hold windows for Fshare VIP &amp; Debrid
        </span>
      </header>

      <DelayProfileEditor
        profiles={delayProfiles}
        onSave={handleSaveDelayProfile}
        onRemove={handleRemoveDelayProfile}
      />
    </section>

    <!-- 4. Media Management · Root Folders & Naming (Sonarr / Radarr Settings -> Media Management) -->
    <section class="arr-section bento-card" aria-labelledby="sec-storage-heading">
      <header class="section-head">
        <div class="section-title-group">
          <h2 id="sec-storage-heading">Root Folders &amp; Media Naming</h2>
          <Badge variant="primary" size="xs" text={`${rootFolders.length} FOLDERS`} />
        </div>
        <a href={resolve('/settings?tab=download' as '/settings')} class="section-link">
          <span>Staging &amp; Hardlink Strategy</span>
          <ExternalLink size={16} aria-hidden="true" />
        </a>
      </header>

      <div class="storage-stack">
        <RootFolderEditor
          {mediaScope}
          folders={rootFolders}
          {diskSpace}
          {health}
          onAdd={handleAddRootFolder}
          onRemove={handleRemoveRootFolder}
          onScanComplete={refreshStorageAndHealth}
        />

        <div class="aux-tiles-grid">
          <DiskScannerCard
            {mediaScope}
            folders={rootFolders}
            onScanComplete={refreshStorageAndHealth}
          />
        </div>
      </div>
    </section>

    <!-- 5. Import Lists · Watchlist Auto-Sync (Sonarr / Radarr Settings -> Import Lists) -->
    <section class="arr-section bento-card" aria-labelledby="sec-lists-heading">
      <header class="section-head">
        <div class="section-title-group">
          <h2 id="sec-lists-heading">Import Lists · Watchlist Auto-Sync</h2>
        </div>
        <span class="section-sub">
          Scheduled auto-add from TMDB, Trakt, and MDBList watchlists
        </span>
      </header>

      <OutsideListsPanel {mediaScope} {rootFolders} profiles={qualityProfiles} />
    </section>

    <!-- 6. Organization · Tags & Franchise Collections -->
    <section class="arr-section bento-card" aria-labelledby="sec-org-heading">
      <header class="section-head">
        <div class="section-title-group">
          <h2 id="sec-org-heading">Tags &amp; Organization</h2>
        </div>
        <span class="section-sub">
          Shared routing labels{mediaScope === 'movie' ? ' and TMDB franchise collections' : ''}
        </span>
      </header>

      <div class="org-grid" class:two-cols={mediaScope === 'movie'}>
        <TagEditor {tags} onSave={handleSaveTag} onRemove={handleRemoveTag} />

        {#if mediaScope === 'movie'}
          <CollectionEditor {collections} onSave={handleSaveCollection} />
        {/if}
      </div>
    </section>
  {/if}
</div>

<!-- 4-Stage Pipeline Detail Modal -->
<Modal
  open={pipelineModalOpen}
  onClose={() => (pipelineModalOpen = false)}
  maxWidth="640px"
  accent="var(--cui-primary)"
  ariaLabel="Automated Acquisition Priority Pipeline"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><Route size={18} aria-hidden="true" /></span>
          <h3>Automated Acquisition Priority Pipeline</h3>
        </div>
        <p class="modal-sub">
          Single best edition per title · Safe atomic upgrade replacement · Zero external Sonarr or
          Radarr containers required.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close pipeline dialog"
        onclick={() => (pipelineModalOpen = false)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <ol class="modal-pipeline-list">
    {#each ACQUISITION_PRIORITY_CHAIN as stage (stage.rank)}
      <li class="modal-pipeline-card">
        <div class="modal-pipeline-top">
          <span class="step-icon"><stage.icon size={18} aria-hidden="true" /></span>
          <strong>{stage.title}</strong>
          <Badge variant={stage.accent} size="xs" text={stage.bonus} />
        </div>
        <p>{stage.engine}</p>
      </li>
    {/each}
  </ol>

  {#snippet footer()}
    <div class="modal-footer-end">
      <Button variant="primary" size="sm" onclick={() => (pipelineModalOpen = false)}>Close</Button>
    </div>
  {/snippet}
</Modal>

<!-- Engine Health Detail Modal -->
<Modal
  open={healthModalOpen}
  onClose={() => (healthModalOpen = false)}
  maxWidth="580px"
  accent={health.some((h) => h.kind === 'error') ? 'var(--cui-danger)' : 'var(--cui-primary)'}
  ariaLabel="Library Engine Health Diagnostics"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><Activity size={18} aria-hidden="true" /></span>
          <h3>Library Engine Health</h3>
          {#if health.length === 0}
            <Badge variant="success" size="xs" text="ALL CHECKS OK" />
          {:else}
            <Badge variant="warning" size="xs" text={`${health.length} NOTICES`} />
          {/if}
        </div>
        <p class="modal-sub">
          Preflight verification for {mediaScope === 'movie' ? 'Movie' : 'TV Series'} root folders and
          quality profiles.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close health diagnostics dialog"
        onclick={() => (healthModalOpen = false)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  <div class="modal-health-body">
    {#if health.length === 0}
      <div class="health-ok-box">
        <CircleCheck size={16} aria-hidden="true" />
        <span>
          All {mediaScope === 'movie' ? 'Movie' : 'TV Series'} Library Folders and Quality Profiles are
          verified and ready for automatic imports.
        </span>
      </div>
    {:else}
      <ul class="health-list">
        {#each health as issue (issue.source + issue.message)}
          <li class="health-item" class:is-error={issue.kind === 'error'}>
            <div class="health-item-top">
              <Badge
                variant={issue.kind === 'error' ? 'danger' : 'warning'}
                size="xs"
                text={issue.kind.toUpperCase()}
              />
              <span class="health-source">
                {issue.source === 'RootFolderCheck'
                  ? 'Library Folder Check'
                  : issue.source === 'QualityProfileCheck'
                    ? 'Quality Profile Check'
                    : issue.source}
              </span>
            </div>
            <p>{issue.message}</p>
          </li>
        {/each}
      </ul>
    {/if}

    <a href={resolve('/settings?tab=general' as '/settings')} class="doctor-bridge">
      <span>Run Full System Doctor &amp; Hardlink Check in Settings</span>
      <ArrowRight size={16} aria-hidden="true" />
    </a>
  </div>

  {#snippet footer()}
    <div class="modal-footer-end">
      <Button variant="primary" size="sm" onclick={() => (healthModalOpen = false)}>Close</Button>
    </div>
  {/snippet}
</Modal>

<style>
  .arr-settings-hub {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
    max-width: 1440px;
    width: 100%;
    margin: 0 auto;
    padding: var(--cui-space-md) clamp(var(--cui-space-sm), 2vw, var(--cui-space-xl))
      var(--cui-space-xxl);
    color: var(--cui-text-primary);
  }

  .control-strip {
    padding: var(--cui-space-sm);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .scope-left,
  .scope-right {
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .scope-toggle {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 3px;
    background: var(--cui-surface-2);
    border-radius: var(--cui-radius-control, 8px);
  }

  .scope-btn {
    flex: auto;
    justify-content: center;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--cui-touch-min);
    padding: 0 0.85rem;
    border-radius: var(--cui-radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-sm)/1.25 var(--cui-font-body);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .scope-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .scope-btn.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    border-color: var(--cui-glass-border-active);
  }

  .health-pill-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: var(--cui-touch-min);
    padding: 0 0.65rem;
    border-radius: var(--cui-radius-control);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-2));
    color: var(--cui-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
  }

  .health-pill-btn.has-warn {
    border-color: color-mix(in srgb, var(--cui-gold) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-2));
    color: var(--cui-gold);
  }

  .priority-banner {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    min-height: var(--cui-touch-min);
    padding: 0 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-2));
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
  }

  .priority-banner:hover {
    border-color: var(--cui-primary);
    color: var(--cui-text-primary);
  }

  .priority-banner :global(svg) {
    font-size: 0.95rem;
    color: var(--cui-primary);
  }

  .priority-step {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .step-title {
    color: var(--cui-text-primary);
  }

  .chain-arrow {
    display: flex;
    color: var(--cui-text-tertiary);
  }

  .inline-alert {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, transparent);
    font-size: var(--cui-text-xs);
  }

  .inline-alert :global(svg) {
    color: var(--cui-danger);
  }

  /* ── Sonarr / Radarr Settings Sections ── */
  .arr-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: 0 var(--cui-space-sm) var(--cui-space-sm);
  }

  .section-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs) var(--cui-space-md);
    margin-inline: calc(-1 * var(--cui-space-sm));
    padding: var(--cui-space-sm);
    border-inline-start: 3px solid var(--cui-primary);
    background: linear-gradient(90deg, var(--cui-surface-selected), transparent 65%);
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .section-title-group {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .section-head h2 {
    margin: 0;
    font: 700 var(--cui-text-sm)/1.35 var(--cui-font-heading);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
  }

  .section-sub {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .section-link {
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

  .section-link:hover {
    text-decoration: underline;
  }

  .storage-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .aux-tiles-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    max-width: 560px;
  }

  .org-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--cui-space-sm);
  }

  .org-grid.two-cols {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  /* ── Modals ── */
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

  .modal-pipeline-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .modal-pipeline-card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-surface, 10px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .modal-pipeline-top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .step-icon {
    font-size: 1.1rem;
    color: var(--cui-primary);
  }

  .modal-pipeline-card p {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .modal-health-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .health-ok-box {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 30%, transparent);
    font-size: var(--cui-text-xs);
    line-height: 1.45;
  }

  .health-ok-box :global(svg) {
    color: var(--cui-secondary);
    font-size: 1.1rem;
    flex-shrink: 0;
  }

  .health-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .health-item {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-gold) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-gold) 32%, transparent);
  }

  .health-item.is-error {
    background: color-mix(in srgb, var(--cui-danger) 9%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-danger) 36%, transparent);
  }

  .health-item-top {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .health-source {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }

  .health-item p {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-primary);
  }

  .doctor-bridge {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 8%, transparent);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
  }

  .doctor-bridge:hover {
    background: color-mix(in srgb, var(--cui-primary) 15%, transparent);
  }

  .modal-footer-end {
    display: flex;
    justify-content: flex-end;
  }

  @media (max-width: 768px) {
    .arr-settings-hub {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-lg)
      );
    }

    .org-grid.two-cols {
      grid-template-columns: 1fr;
    }

    .aux-tiles-grid {
      max-width: 100%;
    }
  }
</style>
