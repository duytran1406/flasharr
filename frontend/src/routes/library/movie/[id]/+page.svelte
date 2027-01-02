<script lang="ts">
  import { untrack } from 'svelte';
  import '$lib/components/media/title-stage.css';
  import MonitorRibbon from '$lib/components/media/MonitorStatusRibbon.svelte';
  import { Film, FolderInput, FolderOpen, Info, Languages, Search } from 'lucide-svelte';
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
  import DubbingBibleLinkCard from '$lib/components/dubbing/DubbingBibleLinkCard.svelte';
  import DubbingContextMenu, {
    type ContextMenuItem,
  } from '$lib/components/dubbing/DubbingContextMenu.svelte';
  import { isDubbedStatus } from '$lib/api/dubbing';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import { episodeCardStatus } from '$lib/utils/mediaCardStatus';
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
  import { subtitlesStore, summarizeMediaTracks } from '$lib/stores/subtitles.svelte';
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
      id: 'localization',
      label: 'Localization (Sub & Dub)',
      icon: 'dub',
      separatorBefore: true,
      onSelect: () => openMovieLocalization(targetFile),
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

  $effect(() => {
    const fid = effectiveFileId;
    if (fid != null && fid > 0) {
      untrack(() => {
        void subtitlesStore.loadFileTracks(fid);
      });
    }
  });

  const movieTracks = $derived(subtitlesStore.getFileTracks(effectiveFileId));
  const movieSummary = $derived(summarizeMediaTracks(movieTracks));
  const movieDubInfo = $derived(effectivePath ? dubbingStore.infoForPath(effectivePath) : null);
  const movieTransfer = $derived(downloadStore.transferFor({ kind: 'movie', tmdbId: realTmdbId }));
  const movieFileStatus = $derived(
    episodeCardStatus({
      hasFile,
      monitored: Boolean(movie?.monitored),
      isUpcoming: false,
      transfer: hasFile ? null : movieTransfer,
    }),
  );

  function openMovieLocalization(targetFile?: LibraryFileDto | null) {
    if (!movie) return;
    const file = targetFile ?? primaryFile;
    if (file && capabilities.has('dubbing')) {
      void dubbingStore.openForScope(
        'movie',
        `movie:${movie.library_id}`,
        `${movie.title} · ${basenameOf(file)}`,
        { fileId: file.id },
      );
      return;
    }
    openMovieSubtitles(file);
  }

  function openMovieSubtitles(targetFile?: LibraryFileDto | null) {
    if (!movie) return;
    const file = targetFile ?? primaryFile;
    const path = file?.absolute_path ?? effectivePath;
    const fileId = file?.id ?? effectiveFileId;
    dubbingStore.openSubtitleHub({
      title: file && files.length > 1 ? `${movie.title} · ${basenameOf(file)}` : subtitleModalTitle,
      fileId,
      movieId: Number(movie.library_id),
      tmdbId: realTmdbId,
      hasFile: Boolean(file || hasFile),
      canonicalPath: path,
      mediaType: 'movie',
      dubbingScope:
        file || primaryFile
          ? {
              scope: 'movie',
              scopeRef: `movie:${movie.library_id}`,
              fallbackTitle: `${movie.title} · ${basenameOf((file ?? primaryFile)!)}`,
              fileId: (file ?? primaryFile)!.id,
            }
          : null,
    });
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
        <!-- Watch readiness card (answers: Is this movie ready to watch?) -->
        <section
          class="panel bento-card readiness-card"
          aria-label="Watch readiness"
          oncontextmenu={(e) => openMediaFileContextMenu(e, primaryFile)}
        >
          <div class="panel-head">
            <div class="panel-title-group">
              <h2 class="section-label cui-heading">Watch readiness</h2>
              <Badge tone={movieFileStatus.tone} color={movieFileStatus.color} size="xs" dot>{movieFileStatus.label}</Badge>
            </div>
            {#if hasFile}
              <Button variant="ghost" size="sm" onclick={() => openFiles('files')}>
                <FolderOpen size={15} aria-hidden="true" />
                {files.length > 1 ? `Files (${files.length})` : 'File details'}
              </Button>
            {/if}
          </div>

          <div class="readiness-grid">
            <div class="readiness-tile">
              <span class="readiness-label">Video</span>
              {#if hasFile}
                <strong class="readiness-value is-ok">
                  {primaryFile?.quality_name || 'Complete'}
                </strong>
                <span class="readiness-sub">
                  {formatDiskSize(effectiveSize)} · {cutoffMet ? 'Cutoff Met' : 'Upgrade Wanted'}
                </span>
              {:else}
                <strong class="readiness-value" style="color: {movieFileStatus.color}">{movieFileStatus.label}</strong>
                <span class="readiness-sub">{movieTransfer ? 'Active transfer' : 'No video file on disk'}</span>
              {/if}
            </div>

            <div class="readiness-tile">
              <span class="readiness-label">Vietnamese Sub</span>
              {#if !hasFile}
                <strong class="readiness-value is-muted">Unavailable</strong>
                <span class="readiness-sub">Import video first</span>
              {:else if movieSummary.vi.kind === 'both' || movieSummary.vi.kind === 'sidecar'}
                <strong class="readiness-value is-ok">Ready</strong>
                <span class="readiness-sub">Sidecar .srt</span>
              {:else if movieSummary.vi.kind === 'embedded'}
                <strong class="readiness-value is-ok">Ready</strong>
                <span class="readiness-sub">Embedded track</span>
              {:else}
                <strong class="readiness-value is-warn">Missing</strong>
                <span class="readiness-sub">Search or AI Generate</span>
              {/if}
            </div>

            {#if capabilities.has('dubbing')}
              <div class="readiness-tile">
                <span class="readiness-label">Vietnamese Dub</span>
                {#if !hasFile}
                  <strong class="readiness-value is-muted">Unavailable</strong>
                  <span class="readiness-sub">Import video first</span>
                {:else if movieDubInfo && isDubbedStatus(movieDubInfo.status)}
                  <strong class="readiness-value is-ok">Ready</strong>
                  <span class="readiness-sub">{movieDubInfo.status === 'dubbed_mkv' ? 'VietDub MKV' : 'VietDub .vi.mka'}</span>
                {:else if movieDubInfo?.status === 'processing'}
                  <strong class="readiness-value is-primary">In progress</strong>
                  <span class="readiness-sub">Running on Dubarr</span>
                {:else if movieDubInfo?.status === 'review'}
                  <strong class="readiness-value is-warn">Review ready</strong>
                  <span class="readiness-sub">Open Localization</span>
                {:else}
                  <strong class="readiness-value is-muted">Not dubbed</strong>
                  <span class="readiness-sub">Optional</span>
                {/if}
              </div>
            {/if}
          </div>

          <div class="readiness-actions">
            {#if hasFile}
              <Button variant="primary" size="sm" onclick={() => openMovieLocalization(primaryFile)}>
                <Languages size={15} aria-hidden="true" /> Localization
              </Button>
              <Button variant="secondary" size="sm" onclick={() => openMovieSmartSearch()}>
                <Search size={15} aria-hidden="true" /> Smart Search
              </Button>
              <Button variant="ghost" size="sm" onclick={() => openFiles('files')}>
                <FolderOpen size={15} aria-hidden="true" /> File Details
              </Button>
            {:else}
              <Button variant="primary" size="sm" onclick={() => openMovieSmartSearch()}>
                <Search size={15} aria-hidden="true" /> Smart Search
              </Button>
              <Button variant="secondary" size="sm" onclick={() => openFiles('import')}>
                <FolderInput size={15} aria-hidden="true" /> Manual import
              </Button>
            {/if}
          </div>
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
          onOpenSubtitles={() => openMovieLocalization(primaryFile)}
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
  .readiness-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: var(--cui-space-sm);
  }
  .readiness-tile {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
  }
  .readiness-label {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .readiness-value {
    font-size: var(--cui-text-md, 0.95rem);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .readiness-value.is-ok {
    color: var(--cui-success);
  }
  .readiness-value.is-warn {
    color: var(--cui-warning);
  }
  .readiness-value.is-primary {
    color: var(--cui-primary);
  }
  .readiness-value.is-muted {
    color: var(--cui-text-secondary);
  }
  .readiness-sub {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .readiness-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .saved-files-list {
    display: flex;
    flex-direction: column;
  }
  .saved-file-row {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) 0;
    border-top: 1px solid var(--cui-line);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .saved-file-row:first-child {
    border-top: 0;
    padding-top: 0;
  }
  .saved-file-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs) var(--cui-space-sm);
  }
  .saved-file-main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1 1 280px;
  }
  .saved-file-name {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: min(100%, 42rem);
  }
  .saved-copy-btn {
    padding: 3px;
    color: var(--cui-text-tertiary);
  }
  .saved-file-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .saved-file-streams {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .saved-file-details {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .saved-file-details summary {
    cursor: pointer;
    user-select: none;
    width: fit-content;
    color: var(--cui-text-secondary);
  }
  .saved-file-details summary:hover {
    color: var(--cui-text-primary);
  }
  .saved-details-body {
    margin-top: 6px;
    padding: 8px 10px;
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .saved-detail-line {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .saved-detail-label {
    flex-shrink: 0;
    min-width: 4.5rem;
    color: var(--cui-text-tertiary);
  }
  .saved-detail-val {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }
  .saved-empty {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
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
  @media (max-width: 767px) {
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
    .saved-file-row {
      transition: none;
    }
  }
</style>
