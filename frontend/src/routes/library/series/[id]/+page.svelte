<script lang="ts">
  import {
    ArrowLeft,
    Bookmark,
    ChevronDown,
    ChevronUp,
    CircleAlert,
    Eye,
    Info,
    TextSearch,
    ListX,
    Search,
    Trash2,
    Tv,
    X,
  } from 'lucide-svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { Badge, Button, ErrorState, Modal } from '@media-set/core-ui';
  import { get } from '$lib/api/client';
  import type { EpisodeDto } from '$lib/api/generated/EpisodeDto';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
  import FileDeleteDialog from '$lib/components/library/FileDeleteDialog.svelte';
  import MonitorPanel, {
    type MonitorEpisodeItem,
  } from '$lib/components/library/MonitorPanel.svelte';
  import TitleManagementDeck from '$lib/components/media/TitleManagementDeck.svelte';
  import { realExternalId } from '$lib/components/media/libraryCrud';
  import { tvArrController } from '$lib/components/media/libraryTitleController.svelte';
  import {
    isFutureEpisode,
    libraryActions,
    resolveLibraryPoster,
  } from '$lib/components/library/libraryCrud';
  import MediaTracksBadges from '$lib/components/subtitles/MediaTracksBadges.svelte';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import { formatDiskSize } from '$lib/stores/arr';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';

  const seriesId = $derived(Number(page.params.id));

  let series = $state<LibraryItemDto | null>(null);
  let seriesOverview = $state<string | null>(null);
  let seriesNetwork = $state<string | null>(null);
  let episodes = $state<EpisodeDto[]>([]);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let activeEpisode = $state<EpisodeDto | null>(null);
  let posterFailed = $state(false);
  let expandedSeasons = new SvelteSet<number>();

  // Action & modal state
  let actionBusy = $state(false);
  let showMonitorModal = $state(false);
  let deletingFile = $state<{ id: number; name: string } | null>(null);

  const realSeriesTvdbId = $derived(realExternalId(series?.tvdb_id));
  const realSeriesTmdbId = $derived(realExternalId(series?.tmdb_id));

  const resolvedPoster = $derived(resolveLibraryPoster(series?.poster, 'w500'));
  const monitorEpisodes = $derived<MonitorEpisodeItem[]>(
    episodes.map((ep) => ({
      season: ep.season,
      episode: ep.episode,
      title: ep.title,
      hasFile: ep.has_file,
      airDate: ep.air_date,
      monitored: ep.monitored ?? series?.monitored ?? true,
    })),
  );

  function toPositiveId(val: bigint | number | null | undefined): number | null {
    if (val === null || val === undefined) return null;
    const num = Number(val);
    return Number.isFinite(num) && num > 0 ? num : null;
  }

  async function loadSeries(targetId: number, silent = false) {
    if (!Number.isFinite(targetId) || targetId <= 0) {
      series = null;
      episodes = [];
      loadError = 'Invalid series identifier.';
      loading = false;
      return;
    }

    if (!silent) loading = true;
    loadError = null;
    try {
      const detail = await get<SeriesDetailDto>(`/api/library/series/${targetId}`);
      series = detail.series;
      seriesOverview = detail.overview ?? null;
      seriesNetwork = detail.network ?? null;
      episodes = detail.episodes;

      if (!silent) {
        expandedSeasons.clear();
        const uniqueSeasons = [...new Set(detail.episodes.map((e) => e.season))].sort(
          (a, b) => a - b,
        );
        if (detail.episodes.length <= 30) {
          for (const sn of uniqueSeasons) expandedSeasons.add(sn);
        } else if (uniqueSeasons.length > 0) {
          expandedSeasons.add(uniqueSeasons[uniqueSeasons.length - 1]);
        }
      }

      pageHeader.set({
        kind: 'title',
        icon: 'tv',
        title: detail.series.title || 'Series Detail',
        backHref: '/library',
      });
    } catch (err) {
      if (!silent) {
        loadError =
          err instanceof Error ? err.message : 'Could not load series details from your library.';
      }
    } finally {
      loading = false;
    }
  }

  function reloadSeries() {
    void loadSeries(seriesId, true);
    void tvArrController.reload();
  }

  $effect(() => {
    const s = series;
    if (s && Number(s.library_id) > 0) {
      tvArrController.sync({
        id: Number(s.library_id),
        title: s.title,
        monitored: s.monitored,
        path: s.path ?? undefined,
      });
    }
  });

  $effect(() => {
    const id = seriesId;
    activeEpisode = null;
    posterFailed = false;
    showMonitorModal = false;
    pageHeader.set({
      kind: 'title',
      icon: 'tv',
      title: 'Series Detail',
      backHref: '/library',
    });
    void loadSeries(id);
  });

  const seasons = $derived.by(() => {
    const seen: Record<number, true> = {};
    const list: number[] = [];
    for (const ep of episodes) {
      if (!seen[ep.season]) {
        seen[ep.season] = true;
        list.push(ep.season);
      }
    }
    return list.sort((a, b) => a - b);
  });

  const seasonsAscending = $derived(seasons);

  function episodesForSeason(seasonNum: number): EpisodeDto[] {
    return episodes.filter((ep) => ep.season === seasonNum).sort((a, b) => a.episode - b.episode);
  }

  function toggleAccordion(seasonNum: number) {
    if (expandedSeasons.has(seasonNum)) {
      expandedSeasons.delete(seasonNum);
    } else {
      expandedSeasons.add(seasonNum);
    }
  }

  const totalEpisodesCount = $derived(series?.total_episode_count ?? episodes.length);
  const acquiredEpisodesCount = $derived(
    series?.episode_file_count ?? episodes.filter((ep) => ep.has_file).length,
  );

  const overallProgress = $derived.by(() => {
    if (totalEpisodesCount <= 0) return 0;
    return Math.min(100, Math.round((acquiredEpisodesCount / totalEpisodesCount) * 100));
  });

  const modalTitle = $derived.by(() => {
    const base = series?.title || 'Series';
    if (!activeEpisode) return base;
    const code = episodeCode(activeEpisode);
    return activeEpisode.title ? `${base} - ${code} · ${activeEpisode.title}` : `${base} - ${code}`;
  });

  function episodeCode(ep: Pick<EpisodeDto, 'season' | 'episode'>): string {
    return `S${String(ep.season).padStart(2, '0')}E${String(ep.episode).padStart(2, '0')}`;
  }

  function formatAirDate(ms: bigint | number | null | undefined): string {
    if (ms === null || ms === undefined) return '-';
    const num = Number(ms);
    if (!Number.isFinite(num) || num <= 0) return '-';
    return new Date(num).toLocaleDateString('en-US', {
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    });
  }

  function fileBasename(filePath: string | null | undefined): string | null {
    if (!filePath) return null;
    const parts = filePath.split(/[/\\]/);
    return parts[parts.length - 1] || null;
  }

  function getStatusLabel(status?: string | null): string {
    if (!status) return 'UNKNOWN';
    if (status === 'continuing') return 'CONTINUING';
    if (status === 'ended') return 'ENDED';
    if (status === 'upcoming') return 'UPCOMING';
    return status.toUpperCase();
  }

  function episodeRowKey(ep: EpisodeDto): string {
    return `${ep.season}:${ep.episode}:${ep.file_id ?? 'nofile'}`;
  }

  async function handleToggleSeriesMonitor() {
    if (!series || actionBusy) return;
    actionBusy = true;
    const ok = await libraryActions.setAutoGrab(
      'series',
      Number(series.library_id),
      !series.monitored,
      series.title,
    );
    actionBusy = false;
    if (ok) reloadSeries();
  }

  function openSeriesSmartSearch(seasonNum?: number, episodeNum?: number) {
    if (!series) return;
    ui.openSmartSearch(
      {
        tmdbId: realSeriesTmdbId ? String(realSeriesTmdbId) : '',
        tvdbId: realSeriesTvdbId ? String(realSeriesTvdbId) : undefined,
        type: 'tv',
        title: series.title,
        year: series.year ?? undefined,
        season: seasonNum ?? seasonsAscending[0] ?? 1,
        episode: episodeNum,
      },
      {
        mode: episodeNum !== undefined ? 'target' : 'season',
        context: { source: 'library-series-detail', tmdbId: realSeriesTmdbId ?? undefined },
      },
    );
  }

  async function handleSeasonMonitor(seasonNum: number, monitored: boolean) {
    if (!series || actionBusy) return;
    actionBusy = true;
    const ok = await libraryActions.monitor(
      Number(series.library_id),
      { scope: 'season', season: seasonNum, episode: null, monitored },
      `Season ${seasonNum}`,
    );
    actionBusy = false;
    if (ok) reloadSeries();
  }

  async function handleEpisodeMonitor(ep: EpisodeDto, monitored: boolean) {
    if (!series || actionBusy) return;
    actionBusy = true;
    const ok = await libraryActions.monitor(
      Number(series.library_id),
      { scope: 'episode', season: ep.season, episode: ep.episode, monitored },
      episodeCode(ep),
    );
    actionBusy = false;
    if (ok) reloadSeries();
  }

  async function handleSeasonSearch(seasonNum: number) {
    if (!series || actionBusy) return;
    actionBusy = true;
    await libraryActions.search(
      'series',
      Number(series.library_id),
      { target: 'season', season: seasonNum, episode: null },
      `${series.title} Season ${seasonNum}`,
    );
    actionBusy = false;
  }

  async function handleEpisodeSearch(ep: EpisodeDto) {
    if (!series || actionBusy) return;
    actionBusy = true;
    await libraryActions.search(
      'series',
      Number(series.library_id),
      { target: 'episode', season: ep.season, episode: ep.episode },
      `${series.title} ${episodeCode(ep)}`,
    );
    actionBusy = false;
  }
</script>

<svelte:head>
  <title>{series?.title || 'Series'} - Library - Flasharr</title>
</svelte:head>

<div class="series-detail">
  {#if loading}
    <div class="skeleton-shell" aria-label="Loading series details">
      <div class="skeleton-hero">
        <div class="sk-poster"></div>
        <div class="sk-info">
          <div class="sk-line sk-title"></div>
          <div class="sk-line sk-meta"></div>
          <div class="sk-line sk-bar"></div>
        </div>
      </div>
      <div class="skeleton-rows">
        {#each [1, 2, 3, 4, 5] as row (row)}
          <div class="sk-ep-row"></div>
        {/each}
      </div>
    </div>
  {:else if loadError}
    <ErrorState
      title="Series unavailable"
      message={loadError}
      showRetry
      onRetry={() => loadSeries(seriesId)}
    />
  {:else if series}
    <div
      class="hero"
      style={resolvedPoster && !posterFailed
        ? `background-image: url('${resolvedPoster}')`
        : undefined}
    >
      <div class="hero-overlay"></div>
      <div class="hero-halftone" aria-hidden="true"></div>
      <div class="hero-content">
        <div class="hero-poster glass-panel">
          {#if resolvedPoster && !posterFailed}
            <img
              src={resolvedPoster}
              alt={series.title}
              onerror={() => {
                posterFailed = true;
              }}
            />
          {:else}
            <div class="poster-placeholder">
              <Tv size={40} aria-hidden="true" />
            </div>
          {/if}
        </div>
        <div class="hero-info">
          <div class="hero-title-row">
            <div class="hero-title-lead">
              <button
                type="button"
                class="hero-bookmark-btn"
                class:is-on={series.monitored}
                aria-pressed={series.monitored}
                aria-label={series.monitored
                  ? `Unmonitor ${series.title}`
                  : `Monitor ${series.title}`}
                title={series.monitored ? 'Stop monitoring this title' : 'Monitor this title'}
                disabled={actionBusy}
                onclick={handleToggleSeriesMonitor}
              >
                <Bookmark
                  size={20}
                  fill={series.monitored ? 'currentColor' : 'none'}
                  aria-hidden="true"
                />
              </button>
              <h1>{series.title}</h1>
            </div>

            {#if realSeriesTvdbId}
              <Button
                href={resolve('/tv/[id]', { id: String(realSeriesTvdbId) })}
                variant="ghost"
                size="sm"
              >
                <Info size={16} aria-hidden="true" /> Series Info
              </Button>
            {/if}
          </div>

          <div class="hero-meta">
            <Badge
              variant={series.status === 'continuing'
                ? 'success'
                : series.status === 'upcoming'
                  ? 'warning'
                  : 'default'}
              size="xs"
            >
              {getStatusLabel(series.status)}
            </Badge>
            {#if series.year}
              <span class="meta-item">{series.year}</span>
            {/if}
            {#if seriesNetwork}
              <span class="meta-item">{seriesNetwork}</span>
            {/if}
            {#if (series.season_count ?? seasons.length) > 0}
              <span class="meta-item"
                >{series.season_count ?? seasons.length}
                {(series.season_count ?? seasons.length) === 1 ? 'Season' : 'Seasons'}</span
              >
            {/if}
            {#if series.quality_profile}
              <Badge variant="quality" size="xs">{series.quality_profile}</Badge>
            {/if}
            {#each series.tags as tag (tag)}
              <Badge variant="primary" size="xs">{tag}</Badge>
            {/each}
          </div>

          {#if seriesOverview}
            <p class="series-overview-copy">{seriesOverview}</p>
          {/if}

          <div class="hero-stats">
            <div class="h-stat">
              <span class="hl">EPISODES</span>
              <span class="hv">{acquiredEpisodesCount}/{totalEpisodesCount}</span>
            </div>
            <div class="h-stat">
              <span class="hl">SIZE</span>
              <span class="hv">{formatDiskSize(series.size_on_disk ?? 0)}</span>
            </div>
            <div class="h-stat">
              <span class="hl">PROGRESS</span>
              <span class="hv">{overallProgress}%</span>
            </div>
          </div>

          <div
            class="hero-progress"
            role="progressbar"
            aria-label="Episode acquisition progress"
            aria-valuenow={overallProgress}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            <div class="hero-progress-fill" style="width: {overallProgress}%"></div>
          </div>
        </div>
      </div>
    </div>

    <div class="top-deck-wrap">
      <TitleManagementDeck
        controller={tvArrController}
        inLibrary={true}
        title={series.title}
        tmdbId={realSeriesTmdbId}
        tvdbId={realSeriesTvdbId}
        seasons={seasonsAscending.filter((s) => s > 0)}
        episodeProgress={{ acquired: acquiredEpisodesCount, total: totalEpisodesCount }}
        onChooseRelease={(target) => openSeriesSmartSearch(target?.season, target?.episode)}
        onOpenMonitorSeasons={() => (showMonitorModal = true)}
        onRemoved={() => void goto(resolve('/library'))}
        onFilesChanged={reloadSeries}
      />
    </div>

    <div class="series-workspace-wrap">
      <!-- Sonarr v4 Season Accordions -->
      <div class="seasons-stack">
        {#each seasons as sn (sn)}
          {@const seasonEps = episodesForSeason(sn)}
          {@const withFile = seasonEps.filter((e) => e.has_file).length}
          {@const seasonBytes = seasonEps.reduce((sum, e) => sum + Number(e.size_bytes ?? 0), 0)}
          {@const seasonMonitored = seasonEps.some((e) => e.monitored ?? series?.monitored ?? true)}
          {@const isExpanded = expandedSeasons.has(sn)}
          <section
            class="season-accordion"
            class:is-expanded={isExpanded}
            aria-label={sn === 0 ? 'Specials' : `Season ${sn}`}
          >
            <div class="season-acc-header">
              <button
                type="button"
                class="bookmark-btn"
                class:is-on={seasonMonitored}
                aria-pressed={seasonMonitored}
                aria-label={seasonMonitored ? `Unmonitor Season ${sn}` : `Monitor Season ${sn}`}
                title={seasonMonitored ? 'Season monitored' : 'Season unmonitored'}
                disabled={actionBusy}
                onclick={() => handleSeasonMonitor(sn, !seasonMonitored)}
              >
                <Bookmark
                  size={18}
                  fill={seasonMonitored ? 'currentColor' : 'none'}
                  aria-hidden="true"
                />
              </button>

              <button
                type="button"
                class="season-acc-toggle"
                aria-expanded={isExpanded}
                onclick={() => toggleAccordion(sn)}
              >
                <span class="season-name">
                  {sn === 0 ? 'Specials' : `Season ${sn}`}
                </span>
                <Badge
                  variant={seasonEps.length > 0 && withFile >= seasonEps.length
                    ? 'success'
                    : seasonMonitored
                      ? 'warning'
                      : 'default'}
                  size="xs"
                >
                  {withFile} / {seasonEps.length}
                </Badge>
                {#if seasonBytes > 0}
                  <span class="season-size">{formatDiskSize(seasonBytes)}</span>
                {/if}
                <span class="acc-chevron" aria-hidden="true"
                  >{#if isExpanded}<ChevronUp size={18} />{:else}<ChevronDown
                      size={18}
                    />{/if}</span
                >
              </button>

              <div class="season-acc-actions">
                <button
                  type="button"
                  class="ep-icon-btn"
                  aria-label={`Automatic search Season ${sn}`}
                  title={`Automatic search Season ${sn}`}
                  disabled={actionBusy}
                  onclick={() => handleSeasonSearch(sn)}
                >
                  <Search size={16} aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="ep-icon-btn"
                  aria-label={`Interactive search Season ${sn}`}
                  title={`Interactive search Season ${sn} (Smart Search)`}
                  onclick={() => openSeriesSmartSearch(sn)}
                >
                  <TextSearch size={16} aria-hidden="true" />
                </button>
              </div>
            </div>

            {#if isExpanded}
              <div class="episode-list">
                <div class="ep-table-head" aria-hidden="true">
                  <span>#</span>
                  <span>Title</span>
                  <span>Air Date</span>
                  <span>Streams &amp; Subtitles</span>
                  <span>Status</span>
                  <span class="align-end">Actions</span>
                </div>

                {#each seasonEps as ep (episodeRowKey(ep))}
                  {@const epFileId = toPositiveId(ep.file_id)}
                  {@const fname = fileBasename(ep.file_path)}
                  {@const code = episodeCode(ep)}
                  {@const isUpcoming = !ep.has_file && isFutureEpisode(ep.air_date)}
                  {@const epMon = ep.monitored ?? series.monitored}
                  <div
                    class="episode-row"
                    class:has-file={ep.has_file}
                    class:upcoming={isUpcoming}
                    class:missing={!ep.has_file && !isUpcoming}
                  >
                    <div class="ep-number">
                      <button
                        type="button"
                        class="ep-bookmark-btn"
                        class:is-on={epMon}
                        aria-pressed={epMon}
                        aria-label={epMon ? `Unmonitor ${code}` : `Monitor ${code}`}
                        disabled={actionBusy}
                        onclick={() => handleEpisodeMonitor(ep, !epMon)}
                      >
                        <Bookmark
                          size={18}
                          fill={epMon ? 'currentColor' : 'none'}
                          aria-hidden="true"
                        />
                      </button>
                      <span>{code}</span>
                    </div>

                    <div class="ep-info">
                      <div class="ep-title">{ep.title || 'TBA'}</div>
                      {#if fname || (ep.size_bytes && ep.size_bytes > 0)}
                        <div class="ep-submeta">
                          {#if ep.size_bytes && ep.size_bytes > 0}
                            <span class="ep-date">{formatDiskSize(ep.size_bytes)}</span>
                          {/if}
                          {#if fname}
                            {#if ep.size_bytes && ep.size_bytes > 0}
                              <span class="ep-dot" aria-hidden="true">·</span>
                            {/if}
                            <span class="ep-filename" title={ep.file_path ?? fname}>{fname}</span>
                          {/if}
                        </div>
                      {/if}
                    </div>

                    <div class="ep-air-col">
                      <span class="air-label">Air date: </span><span class="ep-date"
                        >{formatAirDate(ep.air_date)}</span
                      >
                    </div>

                    <div class="ep-tracks">
                      <MediaTracksBadges
                        fileId={epFileId}
                        hasFile={ep.has_file}
                        compact
                        onOpenModal={() => (activeEpisode = ep)}
                      />
                    </div>

                    <div
                      class="ep-status"
                      title={ep.has_file
                        ? 'File acquired on disk'
                        : isUpcoming
                          ? `Upcoming episode · Airs ${formatAirDate(ep.air_date)}`
                          : 'Missing episode file'}
                    >
                      {#if ep.has_file}
                        {#if ep.quality_name}
                          <Badge variant="quality" size="xs">{ep.quality_name}</Badge>
                        {:else}
                          <Badge variant="success" size="xs">On Disk</Badge>
                        {/if}
                      {:else if isUpcoming}
                        <Badge variant="default" size="xs" noDot>Unaired</Badge>
                      {:else}
                        <Badge variant={epMon ? 'warning' : 'default'} size="xs">Missing</Badge>
                      {/if}
                    </div>

                    <div class="ep-actions">
                      <button
                        type="button"
                        class="ep-icon-btn"
                        aria-label="Auto-search {code}"
                        title="Automatic search {code}"
                        disabled={actionBusy}
                        onclick={() => handleEpisodeSearch(ep)}
                      >
                        <Search size={16} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        class="ep-icon-btn"
                        aria-label="Choose release for {code}"
                        title="Interactive search {code} (Smart Search)"
                        onclick={() => openSeriesSmartSearch(ep.season, ep.episode)}
                      >
                        <TextSearch size={16} aria-hidden="true" />
                      </button>
                      {#if ep.has_file && epFileId}
                        <button
                          type="button"
                          class="ep-icon-btn danger"
                          aria-label="Delete file for {code}"
                          title="Delete file from disk"
                          onclick={() =>
                            (deletingFile = { id: epFileId, name: ep.file_path ?? fname ?? code })}
                        >
                          <Trash2 size={16} aria-hidden="true" />
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </section>
        {:else}
          <div class="episode-list">
            <div class="empty-episodes">
              <ListX size={24} aria-hidden="true" />
              <p>No episodes found for this series yet</p>
            </div>
          </div>
        {/each}
      </div>
    </div>
  {:else}
    <div class="not-found-state">
      <CircleAlert size={32} aria-hidden="true" />
      <span class="not-found-label">SERIES NOT FOUND</span>
      <Button href={resolve('/library')} variant="ghost" size="sm">
        <ArrowLeft size={16} aria-hidden="true" /> Back to Library
      </Button>
    </div>
  {/if}
</div>

<SubtitleModal
  open={activeEpisode !== null}
  onClose={() => (activeEpisode = null)}
  title={modalTitle}
  fileId={toPositiveId(activeEpisode?.file_id)}
  seriesId={toPositiveId(series?.library_id) ?? (Number.isFinite(seriesId) ? seriesId : null)}
  season={activeEpisode?.season ?? null}
  episode={activeEpisode?.episode ?? null}
  hasFile={Boolean(activeEpisode?.has_file)}
/>

<FileDeleteDialog
  open={deletingFile !== null}
  kind="series"
  fileId={deletingFile?.id ?? 0}
  fileName={deletingFile?.name ?? ''}
  onClose={() => (deletingFile = null)}
  onDeleted={reloadSeries}
/>

{#if series}
  <Modal
    open={showMonitorModal}
    onClose={() => (showMonitorModal = false)}
    maxWidth="760px"
    ariaLabel={`Season and episode monitoring for ${series.title}`}
  >
    {#snippet header()}
      <div class="modal-head">
        <span class="modal-icon"><Eye size={20} aria-hidden="true" /></span>
        <div class="modal-copy">
          <h2 class="modal-title">Season &amp; Episode Monitoring</h2>
          <p class="modal-subtitle">{series?.title}</p>
        </div>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close season monitoring modal"
        onclick={() => (showMonitorModal = false)}
      >
        <X size={16} aria-hidden="true" />
      </button>
    {/snippet}

    <MonitorPanel
      seriesId={Number(series.library_id)}
      seriesTitle={series.title}
      seriesMonitored={series.monitored}
      seasons={seasonsAscending}
      episodes={monitorEpisodes}
      onRefresh={reloadSeries}
    />

    {#snippet footer()}
      <div class="modal-footer-actions">
        <Button variant="primary" size="sm" onclick={() => (showMonitorModal = false)}>Done</Button>
      </div>
    {/snippet}
  </Modal>
{/if}

<style>
  .series-detail {
    display: flex;
    flex-direction: column;
    min-height: 100%;
    background: var(--cui-surface-0);
    color: var(--cui-text-primary);
  }
  .series-workspace-wrap {
    padding: 1.25rem 2rem 2.5rem;
    max-width: 1400px;
    width: 100%;
    margin: 0 auto;
  }
  .top-deck-wrap {
    padding: 1.5rem 2rem 0;
    max-width: 1400px;
    width: 100%;
    margin: 0 auto;
  }
  .top-deck-wrap :global(.title-deck) {
    margin-bottom: 0;
  }
  .seasons-stack {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .season-accordion {
    container-type: inline-size;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    overflow: hidden;
  }
  .season-accordion.is-expanded {
    border-color: color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
  }
  .season-acc-header {
    flex-wrap: wrap;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.65rem 1rem;
    background: var(--cui-surface-2);
  }
  .season-accordion.is-expanded .season-acc-header {
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .bookmark-btn,
  .ep-bookmark-btn {
    display: inline-grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    padding: 0;
    border: 0;
    border-radius: var(--cui-radius-control, 6px);
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    flex-shrink: 0;
  }

  .bookmark-btn.is-on,
  .ep-bookmark-btn.is-on {
    color: var(--cui-primary);
  }
  @media (hover: hover) and (pointer: fine) {
    .bookmark-btn:hover:not(:disabled),
    .ep-bookmark-btn:hover:not(:disabled) {
      color: var(--cui-primary);
      background: var(--cui-surface-hover);
    }
  }
  .season-acc-toggle {
    flex: 1 1 10rem;
    min-width: 0;
    min-height: var(--cui-touch-min);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.65rem;
    padding: 0 0.25rem;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: left;
  }
  .season-name {
    font-family: var(--cui-font-heading);
    font-size: 0.98rem;
    font-weight: 800;
  }
  .season-size {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }
  .acc-chevron {
    flex-shrink: 0;
    display: inline-flex;
    margin-inline-start: auto;
    font-size: 19px;
    color: var(--cui-text-secondary);
  }
  .season-acc-actions {
    margin-inline-start: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .modal-head {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    min-width: 0;
  }
  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.35rem;
    flex-shrink: 0;
  }
  .modal-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .modal-subtitle {
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .modal-footer-actions {
    display: flex;
    justify-content: flex-end;
    width: 100%;
  }
  .skeleton-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-lg);
    padding: var(--cui-space-xl);
  }
  .skeleton-hero {
    display: flex;
    gap: var(--cui-space-lg);
    align-items: flex-start;
  }
  .sk-poster {
    width: 140px;
    aspect-ratio: 2/3;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
  }
  .sk-info {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding-top: var(--cui-space-xs);
  }
  .sk-line,
  .sk-ep-row {
    background: linear-gradient(
      90deg,
      var(--cui-surface-2) 0%,
      var(--cui-surface-hover) 50%,
      var(--cui-surface-2) 100%
    );
    background-size: 200% 100%;
    animation: series-sk-shimmer 1.5s var(--cui-ease-standard) infinite;
    border: 1px solid var(--cui-glass-border);
  }
  .sk-title {
    width: min(100%, 280px);
    height: 28px;
  }
  .sk-meta {
    width: min(100%, 200px);
    height: 16px;
  }
  .sk-bar {
    width: min(100%, 340px);
    height: 12px;
  }
  .skeleton-rows {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .sk-ep-row {
    height: 54px;
  }
  @keyframes series-sk-shimmer {
    0% {
      background-position: 100% 0;
    }
    100% {
      background-position: -100% 0;
    }
  }
  .not-found-state {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-sm);
    padding: 4rem;
    color: var(--cui-text-secondary);
    flex: 1;
    overflow: hidden;
  }
  .not-found-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.15em;
  }
  .hero {
    position: relative;
    min-height: 210px;
    background-color: var(--cui-surface-2);
    background-size: cover;
    background-position: center;
    border-bottom: 1px solid var(--cui-glass-border);
    flex-shrink: 0;
    overflow: hidden;
  }
  .hero-overlay {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-surface-1) 96%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-1) 88%, transparent) 45%,
      color-mix(in srgb, var(--cui-surface-1) 75%, transparent) 100%
    );
  }
  .hero-halftone {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 65%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 65%);
  }
  .hero-content {
    position: relative;
    z-index: 1;
    display: flex;
    gap: 1.5rem;
    padding: 1.75rem 2rem;
    align-items: flex-start;
    max-width: 1400px;
    margin: 0 auto;
    width: 100%;
  }
  .hero-poster {
    width: 126px;
    aspect-ratio: 2/3;
    flex-shrink: 0;
    overflow: hidden;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-3);
  }
  .hero-poster img {
    width: 100%;
    display: block;
  }
  .poster-placeholder {
    aspect-ratio: 2/3;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
  }
  .hero-info {
    max-width: 100%;
    overflow-wrap: anywhere;
    flex: 1;
    min-width: 0;
  }
  .hero-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem 1rem;
    margin-bottom: 0.5rem;
  }
  .hero-title-lead {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
  }
  .hero-bookmark-btn {
    display: inline-grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    padding: 0;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    cursor: pointer;
    flex-shrink: 0;
  }
  .hero-bookmark-btn.is-on {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
  }
  .hero-info h1 {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-2xl);
    font-weight: 800;
    margin: 0;
    color: var(--cui-text-primary);
  }
  .hero-meta {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    margin-bottom: 0.85rem;
    flex-wrap: wrap;
  }
  .meta-item {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .series-overview-copy {
    margin: 0 0 0.85rem;
    max-width: 68ch;
    font-size: var(--cui-text-sm);
    line-height: 1.55;
    color: var(--cui-text-secondary);
  }
  .hero-stats {
    flex-wrap: wrap;
    display: flex;
    gap: 1.75rem;
    margin-bottom: 0.65rem;
  }
  .h-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .h-stat .hl {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.12em;
    color: var(--cui-text-secondary);
  }
  .h-stat .hv {
    font-family: var(--cui-font-mono);
    font-size: 0.9rem;
    font-weight: 800;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }
  .hero-progress {
    height: 4px;
    background: var(--cui-surface-hover);
    overflow: hidden;
    max-width: 420px;
  }
  .hero-progress-fill {
    height: 100%;
    background: var(--cui-secondary);
  }
  .episode-list {
    display: flex;
    flex-direction: column;
  }
  .ep-table-head {
    display: grid;
    grid-template-columns: 6.75rem minmax(0, 1fr) 6.5rem minmax(11rem, 27%) 6rem 8.75rem;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 40%, var(--cui-surface-1));
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .align-end {
    text-align: end;
  }
  .episode-row {
    display: grid;
    grid-template-columns: 6.75rem minmax(0, 1fr) 6.5rem minmax(11rem, 27%) 6rem 8.75rem;
    align-items: center;
    gap: 0.5rem;
    padding: 0.375rem 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .episode-row:last-child {
    border-bottom: none;
  }
  @media (hover: hover) and (pointer: fine) {
    .episode-row:hover {
      background: var(--cui-surface-hover);
    }
  }

  .ep-number {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    font-family: var(--cui-font-mono);
    font-size: 0.75rem;
    font-weight: 800;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }
  .episode-row.missing .ep-number {
    color: var(--cui-text-secondary);
  }
  .ep-info {
    min-width: 0;
  }
  .ep-title {
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .ep-submeta {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 3px;
    min-width: 0;
  }
  .ep-air-col {
    min-width: 0;
  }
  .ep-date,
  .ep-dot,
  .ep-filename {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .ep-date {
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
  }
  .ep-filename {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ep-tracks {
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-shrink: 0;
  }
  .ep-status {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }
  .ep-actions {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    flex-shrink: 0;
  }
  .ep-icon-btn {
    display: inline-grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    padding: 0;
    border-radius: var(--cui-radius-control, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }
  @media (hover: hover) and (pointer: fine) {
    .ep-icon-btn:hover,
    .ep-icon-btn:focus-visible {
      color: var(--cui-primary);
      border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    }
  }
  @media (hover: hover) and (pointer: fine) {
    .ep-icon-btn.danger:hover,
    .ep-icon-btn.danger:focus-visible {
      color: var(--cui-danger);
      border-color: color-mix(in srgb, var(--cui-danger) 50%, var(--cui-glass-border));
    }
  }
  .empty-episodes {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.75rem;
    padding: 3rem;
    color: var(--cui-text-secondary);
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    overflow: hidden;
  }
  .empty-episodes p {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  @media (pointer: fine) and (min-width: 769px) {
    .ep-bookmark-btn,
    .episode-row .ep-icon-btn {
      width: 32px;
      height: 32px;
    }
  }
  .air-label {
    display: none;
  }
  .ep-status :global(.badge),
  .hero-meta :global(.badge) {
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  @container (max-width: 53rem) {
    .ep-table-head {
      display: none;
    }
    .episode-row {
      grid-template-columns: auto minmax(0, 1fr) auto;
      grid-template-areas: 'code title status' 'air tracks actions';
      gap: 0.25rem 0.5rem;
      padding: 0.5rem;
    }
    .ep-number {
      grid-area: code;
    }
    .ep-info {
      grid-area: title;
    }
    .ep-air-col {
      grid-area: air;
      font-size: var(--cui-text-xs);
    }
    .ep-tracks {
      grid-area: tracks;
    }
    .ep-status {
      grid-area: status;
      justify-content: flex-end;
    }
    .ep-actions {
      grid-area: actions;
    }
    .air-label {
      display: inline;
      color: var(--cui-text-secondary);
      font-size: var(--cui-text-xs);
    }
  }
  @container (max-width: 33rem) {
    .episode-row {
      grid-template-columns: minmax(0, 1fr) minmax(0, 8.75rem);
      grid-template-areas: 'code status' 'title title' 'tracks tracks' 'air actions';
    }
    .ep-tracks :global(.tracks-strip) {
      max-width: 100%;
    }
  }
  @media (max-width: 768px) {
    .top-deck-wrap {
      padding: 1rem 1rem 0;
    }
    .series-workspace-wrap {
      padding: 1rem 1rem
        calc(
          var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
            var(--cui-space-lg)
        );
    }
    .hero-content {
      flex-direction: column;
      align-items: center;
      text-align: center;
      padding: 1.25rem 1rem;
    }
    .hero-poster {
      width: 104px;
    }
    .hero-title-row,
    .hero-title-lead {
      justify-content: center;
    }
    .hero-info h1 {
      font-size: var(--cui-text-xl);
    }
    .hero-meta,
    .hero-stats {
      flex-wrap: wrap;
      justify-content: center;
    }
    .hero-progress {
      max-width: 100%;
    }
  }
  .season-accordion button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .season-accordion button:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .ep-icon-btn.danger {
    color: var(--cui-danger);
  }

  @container (max-width: 22rem) {
    .season-acc-header {
      padding: 0.5rem;
      gap: 0.25rem;
    }
    .season-acc-toggle {
      gap: 0.375rem;
    }
    .season-acc-actions {
      width: 100%;
      justify-content: flex-end;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sk-line,
    .sk-ep-row,
    .hero-progress-fill,
    .episode-row {
      animation: none;
      transition: none;
    }
  }
</style>
