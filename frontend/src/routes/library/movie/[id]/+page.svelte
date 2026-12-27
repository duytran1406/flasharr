<script lang="ts">
  import { untrack } from 'svelte';
  import '$lib/components/media/title-stage.css';
  import MonitorRibbon from '$lib/components/media/MonitorStatusRibbon.svelte';
  import { Captions, Film, FolderInput, FolderOpen, Info } from 'lucide-svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { Badge, Button, ErrorState, Tag } from '@media-set/core-ui';
  import { get } from '$lib/api/client';
  import type { LibraryFileDto } from '$lib/api/generated/LibraryFileDto';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import type { MovieDetailDto } from '$lib/api/generated/MovieDetailDto';
  import type { TitleHistoryItemDto } from '$lib/api/generated/TitleHistoryItemDto';
  import type { TitleWantedItemDto } from '$lib/api/generated/TitleWantedItemDto';
  import TitleManagementDeck from '$lib/components/media/TitleManagementDeck.svelte';
  import type { FilesModalMode } from '$lib/components/media/TitleFilesPanel.svelte';
  import { movieArrController } from '$lib/components/media/libraryTitleController.svelte';
  import MediaTracksBadges from '$lib/components/subtitles/MediaTracksBadges.svelte';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import DubbingBibleLinkCard from '$lib/components/dubbing/DubbingBibleLinkCard.svelte';
  import DubbingContextMenu, {
    type ContextMenuItem,
  } from '$lib/components/dubbing/DubbingContextMenu.svelte';
  import DubbingStatusBadge from '$lib/components/dubbing/DubbingStatusBadge.svelte';
  import { isDubbedStatus } from '$lib/api/dubbing';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import {
    formatHistoryEvent,
    formatPlacedKind,
    formatWantedStatus,
    libraryActions,
    MINIMUM_AVAILABILITY_OPTIONS,
    normalizeMinimumAvailability,
    realExternalId,
    resolveLibraryPoster,
  } from '$lib/services/libraryCrud';
  import { formatDiskSize } from '$lib/stores/arr';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';

  const movieId = $derived(Number(page.params.id));

  let movie = $state<LibraryItemDto | null>(null);
  let overview = $state<string | null>(null);
  let imdbId = $state<string | null>(null);
  let cutoffMet = $state(false);
  let minimumAvailability = $state('released');
  let files = $state<LibraryFileDto[]>([]);
  let history = $state<TitleHistoryItemDto[]>([]);
  let wanted = $state<TitleWantedItemDto[]>([]);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let posterFailed = $state(false);
  let actionBusy = $state(false);

  // Modal state
  let renameModalOpen = $state(false);
  let filesModalOpen = $state(false);
  let filesModalMode = $state<FilesModalMode>('files');
  let editModalOpen = $state(false);
  let subtitleModalOpen = $state(false);
  let ctxMenu = $state<{ x: number; y: number; header: string; items: ContextMenuItem[] } | null>(
    null,
  );

  function basenameOf(file: LibraryFileDto): string {
    const raw = file.relative_path || file.absolute_path || '';
    const parts = raw.split(/[/\\]/);
    return parts[parts.length - 1] || `File #${file.id}`;
  }

  function openMediaFileContextMenu(e: MouseEvent, targetFile?: LibraryFileDto | null) {
    if (!movie) return;
    e.preventDefault();
    e.stopPropagation();
    const items: ContextMenuItem[] = [];
    const orderedFiles = targetFile
      ? [targetFile, ...files.filter((f) => f.id !== targetFile.id)]
      : files;

    if (orderedFiles.length === 0) {
      items.push({
        id: 'dub-missing',
        label: 'Vietnamese Dub',
        meta: 'No file on disk',
        icon: 'dub',
        disabled: true,
        accent: true,
        onSelect: () => {},
      });
    } else {
      for (const file of orderedFiles) {
        const name = basenameOf(file);
        const dubInfo = dubbingStore.infoForPath(file.absolute_path);
        const metaParts = [file.quality_name, formatDiskSize(file.size_bytes)].filter(Boolean);
        let label = orderedFiles.length === 1 ? 'Vietnamese Dub' : `Vietnamese Dub · ${name}`;
        if (dubInfo?.status === 'review') {
          label =
            orderedFiles.length === 1 ? 'Review & Start Vietnamese Dub' : `Review Dub · ${name}`;
          metaParts.unshift('Phase A ready');
        } else if (dubInfo?.status === 'processing') {
          label =
            orderedFiles.length === 1 ? 'View Active Dubbing Progress' : `View Dubbing · ${name}`;
          metaParts.unshift('Running');
        } else if (dubInfo && isDubbedStatus(dubInfo.status)) {
          label =
            orderedFiles.length === 1 ? 'Re-Dub Vietnamese (Already Dubbed)' : `Re-Dub · ${name}`;
          metaParts.unshift(dubInfo.status === 'dubbed_mkv' ? 'VietDub MKV' : 'VietDub .vi.mka');
        }
        items.push({
          id: `dub-file-${file.id}`,
          label,
          meta: metaParts.join(' · ') || undefined,
          icon: 'dub',
          accent: true,
          onSelect: () =>
            void dubbingStore.openForScope(
              'movie',
              `movie:${movie!.library_id}`,
              `${movie!.title} · ${name}`,
              { fileId: file.id },
            ),
        });
      }
    }

    items.push({
      id: 'subtitles',
      label: 'Subtitles (VI/EN)',
      icon: 'subtitles',
      separatorBefore: true,
      onSelect: () => (subtitleModalOpen = true),
    });
    items.push({
      id: 'manage-files',
      label: 'Manage Files',
      icon: 'files',
      onSelect: () => openFiles('files'),
    });

    ctxMenu = {
      x: e.clientX,
      y: e.clientY,
      header: targetFile ? basenameOf(targetFile) : movie.title,
      items,
    };
  }

  const realTmdbId = $derived(realExternalId(movie?.tmdb_id));
  const resolvedPoster = $derived(resolveLibraryPoster(movie?.poster, 'w500'));
  const primaryFile = $derived(files[0] ?? null);
  const effectiveFileId = $derived(primaryFile?.id ?? null);
  const effectivePath = $derived(primaryFile?.absolute_path ?? movie?.path ?? null);
  const effectiveSize = $derived(primaryFile?.size_bytes ?? movie?.size_on_disk ?? 0);
  const hasFile = $derived(Boolean(movie?.has_file || primaryFile));

  let lastProbedMovieKey = '';
  $effect(() => {
    const canDub = capabilities.has('dubbing');
    const mId = movie?.library_id ?? 0;
    const filePaths = files.map((f) => f.absolute_path).filter(Boolean);
    if (!canDub || !mId || filePaths.length === 0) return;
    const key = `${mId}:${filePaths.length}:${filePaths[0]}`;
    untrack(() => {
      if (key === lastProbedMovieKey) return;
      lastProbedMovieKey = key;
      dubbingStore.requestProbe(filePaths);
      void dubbingStore.syncActiveBatchPaths();
    });
  });
  const availabilityLabel = $derived(
    MINIMUM_AVAILABILITY_OPTIONS.find(
      (opt) => opt.value === normalizeMinimumAvailability(minimumAvailability),
    )?.label ?? 'Released (Digital / Physical)',
  );
  const recentHistory = $derived(history.slice(0, 5));

  const subtitleModalTitle = $derived.by(() => {
    if (!movie) return 'Movie Subtitles';
    return movie.year ? `${movie.title} (${movie.year})` : movie.title;
  });

  function formatRuntime(minutes: number | null | undefined): string | null {
    if (!minutes || minutes <= 0) return null;
    const h = Math.floor(minutes / 60);
    const m = minutes % 60;
    return h > 0 ? `${h}h ${m}m` : `${m}m`;
  }

  function formatEventDate(ms: number | null | undefined): string {
    if (!ms || !Number.isFinite(ms) || ms <= 0) return '—';
    return new Date(ms).toLocaleDateString(undefined, {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    });
  }

  function mapTone(
    tone: 'success' | 'primary' | 'warning' | 'danger' | 'default',
  ): 'success' | 'primary' | 'warning' | 'danger' | 'neutral' {
    return tone === 'default' ? 'neutral' : tone;
  }

  async function loadMovie(targetId: number, silent = false) {
    if (!Number.isFinite(targetId) || targetId <= 0) {
      movie = null;
      files = [];
      history = [];
      wanted = [];
      loadError = 'Invalid movie identifier.';
      loading = false;
      return;
    }

    if (!silent) loading = true;
    loadError = null;
    try {
      const detail = await get<MovieDetailDto>(`/api/library/movies/${targetId}`);
      movie = detail.movie;
      overview = detail.overview ?? null;
      imdbId = detail.imdb_id ?? null;
      cutoffMet = detail.cutoff_met;
      minimumAvailability = detail.minimum_availability;
      files = detail.files ?? [];
      history = detail.history ?? [];
      wanted = detail.wanted ?? [];

      pageHeader.set({
        kind: 'title',
        icon: 'movie',
        title: detail.movie.title || 'Movie Detail',
        backHref: '/library?tab=movies',
      });
    } catch (err) {
      if (!silent) {
        loadError =
          err instanceof Error ? err.message : 'Could not load movie details from your library.';
      }
    } finally {
      loading = false;
    }
  }

  function reloadMovie() {
    void loadMovie(movieId, true);
    void movieArrController.reload();
  }

  $effect(() => {
    const m = movie;
    if (m && Number(m.library_id) > 0) {
      movieArrController.sync({
        id: Number(m.library_id),
        title: m.title,
        monitored: m.monitored,
        path: m.path ?? undefined,
      });
    }
  });

  $effect(() => {
    const id = movieId;
    posterFailed = false;
    pageHeader.set({
      kind: 'title',
      icon: 'movie',
      title: 'Movie Detail',
      backHref: '/library?tab=movies',
    });
    void loadMovie(id);
  });

  async function handleToggleMonitored() {
    if (!movie || actionBusy) return;
    actionBusy = true;
    const ok = await libraryActions.setAutoGrab(
      'movies',
      Number(movie.library_id),
      !movie.monitored,
      movie.title,
    );
    actionBusy = false;
    if (ok) reloadMovie();
  }

  function openMovieSmartSearch() {
    if (!movie) return;
    ui.openSmartSearch(
      {
        tmdbId: realTmdbId ? String(realTmdbId) : '',
        imdbId: imdbId || undefined,
        type: 'movie',
        title: movie.title,
        year: movie.year ?? undefined,
        collectionId: movie.collection?.tmdb_id ?? undefined,
        collectionName: movie.collection?.name ?? undefined,
      },
      { mode: 'target' },
    );
  }

  function openFiles(mode: FilesModalMode) {
    filesModalMode = mode;
    filesModalOpen = true;
  }
</script>

<svelte:head>
  <title>{movie?.title || 'Movie'} - Library - Flasharr</title>
</svelte:head>

<div class="movie-library-detail title-view">
  {#if loading}
    <div class="skeleton-shell" aria-label="Loading movie details">
      <div class="skeleton-hero">
        <div class="sk-poster"></div>
        <div class="sk-info">
          <div class="sk-line sk-title"></div>
          <div class="sk-line sk-meta"></div>
          <div class="sk-line sk-bar"></div>
        </div>
      </div>
    </div>
  {:else if loadError}
    <div class="error-wrap">
      <ErrorState
        title="Movie unavailable"
        message={loadError}
        showRetry
        onRetry={() => loadMovie(movieId)}
      />
    </div>
  {:else if movie}
    <div
      class="hero title-stage"
      style={resolvedPoster && !posterFailed
        ? `background-image: url('${resolvedPoster}')`
        : undefined}
    >
      <div class="hero-overlay"></div>
      <div class="hero-content">
        <div class="hero-poster bento-card">
          {#if resolvedPoster && !posterFailed}
            <img
              src={resolvedPoster}
              alt={movie.title}
              onerror={() => {
                posterFailed = true;
              }}
            />
          {:else}
            <div class="poster-placeholder">
              <Film size={40} aria-hidden="true" />
            </div>
          {/if}
        </div>

        <div class="hero-info">
          <div class="hero-title-row">
            <MonitorRibbon
              title={movie.title}
              monitored={movie.monitored}
              disabled={actionBusy}
              onclick={handleToggleMonitored}
            />
            <h1>{movie.title}</h1>
            {#if realTmdbId !== null}
              <Button
                href={resolve('/movie/[id]', { id: String(realTmdbId) })}
                variant="ghost"
                size="sm"
              >
                <Info size={16} aria-hidden="true" /> Title Info
              </Button>
            {/if}
          </div>

          <div class="hero-meta">
            <Badge tone={hasFile ? 'success' : 'warning'} size="xs" dot>
              {hasFile ? 'On Disk' : 'Missing'}
            </Badge>
            {#if movie.year}
              <span class="meta-item">{movie.year}</span>
            {/if}
            {#if formatRuntime(movie.runtime_minutes)}
              <span class="meta-item">{formatRuntime(movie.runtime_minutes)}</span>
            {/if}
            {#if movie.quality_profile}
              <Tag variant="format" size="xs" label={movie.quality_profile} />
            {/if}
            {#each movie.tags as tag (tag)}
              <Tag label={tag} variant="user" size="xs" />
            {/each}
          </div>

          <div class="hero-stats">
            <div class="h-stat">
              <span class="hl">File status</span>
              <span class="hv">{hasFile ? 'On Disk' : 'Missing'}</span>
            </div>
            <div class="h-stat">
              <span class="hl">Quality &amp; cutoff</span>
              <span class="hv">
                {#if hasFile}
                  {cutoffMet ? 'Cutoff Met' : 'Upgrade Wanted'}
                {:else}
                  —
                {/if}
              </span>
            </div>
            <div class="h-stat">
              <span class="hl">Size</span>
              <span class="hv">{formatDiskSize(effectiveSize)}</span>
            </div>
            <div class="h-stat">
              <span class="hl">Availability</span>
              <span class="hv">{availabilityLabel}</span>
            </div>
          </div>

          {#if overview}
            <p class="hero-overview">{overview}</p>
          {/if}
        </div>
      </div>
    </div>

    <div class="detail-grid">
      <div class="main-content">
        <!-- Media file & streams panel -->
        <section
          class="panel bento-card"
          aria-label="Movie files and streams"
          oncontextmenu={(e) => openMediaFileContextMenu(e, primaryFile)}
        >
          <div class="panel-head">
            <div class="panel-title-group">
              <h2 class="section-label cui-heading">Media file &amp; streams</h2>
              <Badge tone={hasFile ? 'success' : 'warning'} size="xs" dot>
                {hasFile ? 'On Disk' : 'Missing'}
              </Badge>
              {#if primaryFile?.quality_name}
                <Badge tone="primary" size="xs" mono>{primaryFile.quality_name}</Badge>
              {/if}
              {#if hasFile}
                <Badge tone={cutoffMet ? 'success' : 'primary'} size="xs">
                  {cutoffMet ? 'Cutoff Met' : 'Upgrade Wanted'}
                </Badge>
              {/if}
              {#if primaryFile?.placed_kind}
                <Tag label={formatPlacedKind(primaryFile.placed_kind)} variant="format" size="xs" />
              {/if}
              {#if hasFile && effectivePath}
                <DubbingStatusBadge path={effectivePath} compact={false} showMissing={true} />
              {/if}
            </div>
            <div class="panel-actions">
              {#if hasFile}
                <Button variant="secondary" size="sm" onclick={() => (subtitleModalOpen = true)}>
                  <Captions size={16} aria-hidden="true" /> Subtitles (VI/EN)
                </Button>
              {:else}
                <Button variant="secondary" size="sm" onclick={() => openFiles('import')}>
                  <FolderInput size={16} aria-hidden="true" /> Manual import
                </Button>
              {/if}
              <Button variant="ghost" size="sm" onclick={() => openFiles('files')}>
                <FolderOpen size={16} aria-hidden="true" /> Manage files
              </Button>
            </div>
          </div>

          {#if files.length > 1}
            <div class="copies-list">
              {#each files as file (file.id)}
                <div
                  class="copy-row"
                  role="group"
                  aria-label={basenameOf(file)}
                  oncontextmenu={(e) => openMediaFileContextMenu(e, file)}
                >
                  <div class="copy-head">
                    <span class="file-path" title={file.absolute_path}>{basenameOf(file)}</span>
                    <div class="copy-badges">
                      {#if file.quality_name}
                        <Badge tone="primary" size="xs" mono>{file.quality_name}</Badge>
                      {/if}
                      <span class="meta-muted">{formatDiskSize(file.size_bytes)}</span>
                    </div>
                  </div>
                  <div class="tracks-row">
                    <MediaTracksBadges
                      fileId={file.id}
                      hasFile={true}
                      dubbingPath={file.absolute_path}
                      onOpenModal={() => (subtitleModalOpen = true)}
                    />
                  </div>
                </div>
              {/each}
            </div>
          {:else}
            <div class="file-path" title={effectivePath ?? ''}>
              {#if effectivePath}
                {effectivePath}
              {:else}
                No file on disk yet. Run Smart Search or import an existing local file.
              {/if}
            </div>

            {#if hasFile}
              <div class="tracks-row">
                <MediaTracksBadges
                  fileId={effectiveFileId}
                  {hasFile}
                  dubbingPath={effectivePath}
                  onOpenModal={() => (subtitleModalOpen = true)}
                />
              </div>
            {/if}
          {/if}
        </section>

        <!-- Recent activity & wanted summary -->
        <section class="panel bento-card" aria-label="Recent activity and wanted status">
          <div class="panel-head">
            <h2 class="section-label cui-heading">Activity &amp; wanted</h2>
            <span class="meta-muted">{recentHistory.length} recent</span>
          </div>

          {#if wanted.length > 0}
            <div class="wanted-list">
              {#each wanted as item (item.id)}
                {@const status = formatWantedStatus(item.state, item.reason)}
                <div class="activity-row">
                  <Badge tone={mapTone(status.tone)} size="xs" dot>{status.label}</Badge>
                  <span class="activity-main">
                    {item.last_error || `Target: ${item.target_key}`}
                  </span>
                  <span class="activity-date">{formatEventDate(item.last_searched_at)}</span>
                </div>
              {/each}
            </div>
          {/if}

          {#if recentHistory.length === 0}
            <p class="empty-note">No grab, import, or upgrade events recorded yet.</p>
          {:else}
            <div class="history-list">
              {#each recentHistory as ev (ev.id)}
                {@const badge = formatHistoryEvent(ev.event_type)}
                <div class="activity-row">
                  <Badge tone={mapTone(badge.tone)} size="xs" mono>{badge.label}</Badge>
                  <span class="activity-main" title={ev.release_title}>
                    {ev.release_title || ev.message || badge.label}
                  </span>
                  {#if ev.quality_name}
                    <Tag label={ev.quality_name} variant="format" size="xs" />
                  {/if}
                  <span class="activity-date">{formatEventDate(ev.created_at)}</span>
                </div>
              {/each}
            </div>
          {/if}
        </section>
      </div>

      <aside class="detail-sidebar" aria-label="{movie.title} commands">
        <TitleManagementDeck
          controller={movieArrController}
          inLibrary={true}
          title={movie.title}
          tmdbId={realTmdbId}
          bind:renameModalOpen
          bind:filesModalOpen
          bind:filesModalMode
          bind:editModalOpen
          onChooseRelease={openMovieSmartSearch}
          onOpenSubtitles={() => (subtitleModalOpen = true)}
          onRemoved={() => void goto(resolve('/library'))}
          onFilesChanged={reloadMovie}
        />
        <DubbingBibleLinkCard
          mediaType="movie"
          tmdbId={realTmdbId}
          title={movie.title}
          fromPath={`/library/movie/${movie.library_id}`}
        />
      </aside>
    </div>

    <SubtitleModal
      open={subtitleModalOpen}
      onClose={() => (subtitleModalOpen = false)}
      title={subtitleModalTitle}
      fileId={effectiveFileId}
      movieId={Number(movie.library_id)}
      tmdbId={realTmdbId}
    />

    <DubbingContextMenu
      open={ctxMenu !== null}
      x={ctxMenu?.x ?? 0}
      y={ctxMenu?.y ?? 0}
      header={ctxMenu?.header ?? ''}
      items={ctxMenu?.items ?? []}
      onClose={() => (ctxMenu = null)}
    />
  {/if}
</div>

<style>
  .copies-list {
    display: flex;
    flex-direction: column;
    gap: 0;
  }
  .copy-row {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    border-top: 1px solid var(--cui-line);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .copy-row:hover {
      background: var(--cui-surface-hover);
    }
  }
  .copy-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }
  .copy-badges {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-variant-numeric: tabular-nums;
  }
  .movie-library-detail {
    display: flex;
    flex-direction: column;
  }
  .error-wrap {
    width: min(100%, 720px);
    margin: var(--cui-space-xl) auto;
    padding-inline: var(--cui-screen-margin);
  }
  .skeleton-shell {
    width: min(100%, 1400px);
    margin-inline: auto;
    padding: var(--cui-space-xl) var(--cui-screen-margin);
  }
  .skeleton-hero {
    display: flex;
    gap: var(--cui-space-lg);
    align-items: flex-end;
  }
  .sk-poster {
    width: 200px;
    aspect-ratio: 2/3;
    border-radius: var(--cui-radius-card);
    background: var(--cui-surface-2);
  }
  .sk-info {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  .sk-line {
    height: 1.25rem;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  .sk-title {
    width: min(360px, 80%);
    height: 2.5rem;
  }
  .sk-meta {
    width: min(260px, 60%);
  }
  .sk-bar {
    width: min(440px, 100%);
    height: 0.75rem;
  }
  .hero-title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }
  .poster-placeholder {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--cui-text-tertiary);
  }
  .hero-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
  }
  .meta-item {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .hero-stats {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-md) var(--cui-space-xl);
    margin-top: var(--cui-space-lg);
  }
  .h-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .hl {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    letter-spacing: 0.03em;
  }
  .hv {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
  }
  .hero-overview {
    margin: var(--cui-space-md) 0 0;
    max-width: 72ch;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.6;
    text-wrap: pretty;
  }
  .movie-library-detail .main-content {
    gap: var(--cui-space-lg);
  }
  @media (max-width: 768px) {
    .movie-library-detail .detail-grid {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-lg)
      );
    }
  }
  .panel {
    padding: var(--cui-space-lg);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }
  .panel-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }
  .panel-title-group,
  .panel-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .panel-head .section-label {
    margin: 0;
  }
  .file-path {
    padding: var(--cui-space-sm);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    overflow-wrap: anywhere;
  }
  .tracks-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .meta-muted,
  .empty-note {
    margin: 0;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
  }
  .wanted-list,
  .history-list {
    display: flex;
    flex-direction: column;
  }
  .activity-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding-block: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
    font-size: var(--cui-text-xs);
  }
  .activity-row:last-child {
    border-bottom: 0;
  }
  .activity-main {
    flex: 1 1 16rem;
    min-width: 0;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .activity-date {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }
  @media (prefers-reduced-motion: reduce) {
    .copy-row {
      transition: none;
    }
  }
</style>
