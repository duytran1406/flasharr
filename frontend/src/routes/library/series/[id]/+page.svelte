<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import '$lib/components/media/title-stage.css';
  import MonitorRibbon from '$lib/components/media/MonitorStatusRibbon.svelte';
  import { Disclosure, navigateDisclosure } from '@media-set/core-ui';
  import {
    ArrowLeft,
    Bookmark,
    CircleAlert,
    Eye,
    Info,
    Languages,
    ListX,
    Search,
    Tv,
    X,
  } from 'lucide-svelte';
  import { tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import TabIndicator from '$lib/components/ui/TabIndicator.svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { Badge, Button, ErrorState, Modal, Tag } from '@media-set/core-ui';
  import { get } from '$lib/api/client';
  import type { EpisodeDto } from '$lib/api/generated/EpisodeDto';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
  import FileDeleteDialog from '$lib/components/library/FileDeleteDialog.svelte';
  import EpisodeDetailModal from '$lib/components/media/EpisodeDetailModal.svelte';
  import type { LibraryFileDto } from '$lib/api/generated/LibraryFileDto';
  import MonitorPanel, {
    type MonitorEpisodeItem,
  } from '$lib/components/library/SeriesMonitorPanel.svelte';
  import TitleManagementDeck from '$lib/components/media/TitleManagementDeck.svelte';
  import { realExternalId } from '$lib/services/libraryCrud';
  import { tvArrController } from '$lib/components/media/libraryTitleController.svelte';
  import { isFutureEpisode, libraryActions, resolveLibraryPoster } from '$lib/services/libraryCrud';
  import DubbingBibleLinkCard from '$lib/components/dubbing/DubbingBibleLinkCard.svelte';
  import DubbingContextMenu, {
    type ContextMenuItem,
  } from '$lib/components/dubbing/DubbingContextMenu.svelte';
  import { isDubbedStatus } from '$lib/api/dubbing';
  import { formatDiskSize } from '$lib/stores/arr';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import { episodeCardStatus, indexEpisodeTransfers } from '$lib/utils/mediaCardStatus';
  import { subtitlesStore, summarizeMediaTracks } from '$lib/stores/subtitles.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';

  const seriesId = $derived(Number(page.params.id));

  let series = $state<LibraryItemDto | null>(null);
  let seriesOverview = $state<string | null>(null);
  let seriesNetwork = $state<string | null>(null);
  let episodes = $state<EpisodeDto[]>([]);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let detailEpisode = $state<EpisodeDto | null>(null);
  let posterFailed = $state(false);
  let expandedSeasons = new SvelteSet<number>();
  let seasonBarEl = $state<HTMLDivElement | undefined>();
  let seasonFadeStart = $state(false);
  let seasonFadeEnd = $state(false);

  function updateSeasonFade() {
    if (!seasonBarEl) {
      seasonFadeStart = false;
      seasonFadeEnd = false;
      return;
    }
    const maxScroll = seasonBarEl.scrollWidth - seasonBarEl.clientWidth;
    seasonFadeStart = seasonBarEl.scrollLeft > 4;
    seasonFadeEnd = maxScroll - seasonBarEl.scrollLeft > 4;
  }

  $effect(() => {
    void seasons.length;
    void activeSeasonTab;
    const el = seasonBarEl;
    if (!el) {
      seasonFadeStart = false;
      seasonFadeEnd = false;
      return;
    }
    void tick().then(updateSeasonFade);
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(updateSeasonFade);
    ro.observe(el);
    return () => ro.disconnect();
  });

  // Action & modal state
  let actionBusy = $state(false);
  let showMonitorModal = $state(false);
  let deletingFile = $state<{ id: number; name: string } | null>(null);
  let ctxMenu = $state<{ x: number; y: number; header: string; items: ContextMenuItem[] } | null>(
    null,
  );

  function openEpisodeContextMenu(
    e: MouseEvent,
    ep: EpisodeDto,
    epFileId: number | null,
    code: string,
  ) {
    if (!series) return;
    e.preventDefault();
    e.stopPropagation();
    const items: ContextMenuItem[] = [];
    const dubInfo = ep.file_path ? dubbingStore.infoForPath(ep.file_path) : null;
    if (ep.has_file && epFileId) {
      let dubLabel = 'Vietnamese Dub (This Episode)';
      let dubMeta = `${code} · ep:${epFileId}`;
      if (dubInfo?.status === 'review') {
        dubLabel = 'Review & Start Vietnamese Dub';
        dubMeta = 'Phase A ready · Dubarr';
      } else if (dubInfo?.status === 'processing') {
        dubLabel = 'View Active Dubbing Progress';
        dubMeta = 'Running on Dubarr';
      } else if (dubInfo && isDubbedStatus(dubInfo.status)) {
        dubLabel = 'Re-Dub Vietnamese (Already Dubbed)';
        dubMeta =
          dubInfo.status === 'dubbed_mkv' ? 'VietDub MKV · Dubarr' : 'VietDub .vi.mka · Dubarr';
      }
      items.push({
        id: 'dub-episode',
        label: dubLabel,
        meta: dubMeta,
        icon: 'dub',
        accent: true,
        onSelect: () =>
          void dubbingStore.openForScope('episode', `ep:${epFileId}`, `${series!.title} · ${code}`),
      });
    } else {
      items.push({
        id: 'dub-episode-missing',
        label: 'Vietnamese Dub (This Episode)',
        meta: 'No file on disk',
        icon: 'dub',
        disabled: true,
        accent: true,
        onSelect: () => {},
      });
    }

    const seasonPad = String(ep.season).padStart(2, '0');
    const seasonDub = seasonDubStats(ep.season);
    items.push({
      id: 'dub-season',
      label: `Vietnamese Dub (Season ${ep.season})`,
      meta:
        seasonDub.totalFiles > 0
          ? `Season ${ep.season} · VietDub ${seasonDub.dubbed}/${seasonDub.totalFiles}`
          : `Season ${ep.season}`,
      icon: 'dub',
      onSelect: () =>
        void dubbingStore.openForScope(
          'season',
          `tv:${series!.library_id}:s${seasonPad}`,
          `${series!.title} · Season ${ep.season}`,
        ),
    });

    items.push({
      id: 'localization',
      label: 'Localization (Sub & Dub)',
      icon: 'dub',
      separatorBefore: true,
      onSelect: () => openEpisodeLocalization(ep),
    });
    items.push({
      id: 'details',
      label: 'Episode Details',
      icon: 'files',
      onSelect: () => (detailEpisode = ep),
    });
    items.push({
      id: 'smart-search',
      label: 'Smart Search',
      icon: 'search',
      onSelect: () => openSeriesSmartSearch(ep.season, ep.episode),
    });

    ctxMenu = {
      x: e.clientX,
      y: e.clientY,
      header: `${code} · ${ep.title || 'Episode'}`,
      items,
    };
  }

  const realSeriesTvdbId = $derived(realExternalId(series?.tvdb_id));
  const realSeriesTmdbId = $derived(realExternalId(series?.tmdb_id));
  const episodeTransfers = $derived(
    indexEpisodeTransfers(downloadStore.allTasks.values(), {
      tmdbId: realSeriesTmdbId,
      tvdbId: realSeriesTvdbId,
    }),
  );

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
    posterFailed = false;
    showMonitorModal = false;
    detailEpisode = null;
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
  const activeSeasonTab = $derived(
    seasons.length > 0 && expandedSeasons.size === seasons.length
      ? 'all'
      : expandedSeasons.size === 1
        ? `s-${[...expandedSeasons][0]}`
        : '',
  );

  function episodesForSeason(seasonNum: number): EpisodeDto[] {
    return episodes.filter((ep) => ep.season === seasonNum).sort((a, b) => a.episode - b.episode);
  }

  let lastProbedSeriesKey = '';
  $effect(() => {
    const canDub = capabilities.has('dubbing');
    const sId = series?.library_id ?? 0;
    const epPaths = episodes
      .filter((ep) => ep.has_file && ep.file_path)
      .map((ep) => ep.file_path as string);
    if (!canDub || !sId || epPaths.length === 0) return;
    const key = `${sId}:${epPaths.length}:${epPaths[0]}`;
    untrack(() => {
      if (key === lastProbedSeriesKey) return;
      lastProbedSeriesKey = key;
      dubbingStore.requestProbe(epPaths);
      void dubbingStore.syncActiveBatchPaths();
    });
  });

  function seasonDubStats(seasonNum: number): {
    dubbed: number;
    active: number;
    totalFiles: number;
  } {
    let dubbed = 0;
    let active = 0;
    let totalFiles = 0;
    for (const ep of episodes) {
      if (ep.season !== seasonNum || !ep.has_file || !ep.file_path) continue;
      totalFiles += 1;
      const info = dubbingStore.infoForPath(ep.file_path);
      if (info && isDubbedStatus(info.status)) dubbed += 1;
      else if (info?.status === 'processing' || info?.status === 'review') active += 1;
    }
    return { dubbed, active, totalFiles };
  }

  const expandedEpisodes = $derived(episodes.filter((ep) => expandedSeasons.has(ep.season)));
  const expandedFiles = $derived(expandedEpisodes.filter((ep) => ep.has_file).length);
  const expandedMissing = $derived(
    expandedEpisodes.filter((ep) => !ep.has_file && !isFutureEpisode(ep.air_date)).length,
  );
  const expandedDubbed = $derived.by(() => {
    if (!capabilities.has('dubbing')) return 0;
    return expandedEpisodes.filter((ep) => {
      if (!ep.has_file || !ep.file_path) return false;
      const info = dubbingStore.infoForPath(ep.file_path);
      return info !== null && isDubbedStatus(info.status);
    }).length;
  });

  function selectSeason(season?: number) {
    expandedSeasons.clear();
    for (const sn of season == null ? seasons : [season]) expandedSeasons.add(sn);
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

  function buildSeasonMissingViEpisodes(seasonNum: number) {
    return episodesForSeason(seasonNum)
      .filter((item) => {
        const fid = toPositiveId(item.file_id);
        if (!item.has_file || (!fid && !item.file_path)) return false;
        const tracks = subtitlesStore.getFileTracks(fid);
        if (!tracks) return true;
        return summarizeMediaTracks(tracks).vi.kind === 'missing';
      })
      .map((item) => ({
        fileId: toPositiveId(item.file_id),
        canonicalPath: item.file_path ?? null,
        season: item.season,
        episode: item.episode,
        label: `${episodeCode(item)} · ${item.title || 'Episode'}`,
      }));
  }

  function episodeDubTooltip(ep: EpisodeDto): string {
    const code = episodeCode(ep);
    const info = ep.file_path ? dubbingStore.infoForPath(ep.file_path) : null;
    if (info?.status === 'review') return `Review & Start Vietnamese Dub (${code})`;
    if (info?.status === 'processing') return `Track Active Dubbing (${code})`;
    if (info && isDubbedStatus(info.status)) return `Re-Dub Vietnamese (${code})`;
    return `Vietnamese Dub (${code})`;
  }

  function openEpisodeSubtitles(ep: EpisodeDto) {
    if (!series) return;
    const code = episodeCode(ep);
    const epFileId = toPositiveId(ep.file_id);
    const titleText = ep.title
      ? `${series.title} - ${code} · ${ep.title}`
      : `${series.title} - ${code}`;
    dubbingStore.openSubtitleHub({
      title: titleText,
      fileId: epFileId,
      tmdbId: realSeriesTmdbId,
      seriesId: toPositiveId(series.library_id) ?? (Number.isFinite(seriesId) ? seriesId : null),
      season: ep.season,
      episode: ep.episode,
      hasFile: Boolean(ep.has_file),
      canonicalPath: ep.file_path ?? null,
      mediaType: 'tv',
      seasonMissingEpisodes: buildSeasonMissingViEpisodes(ep.season),
      dubbingScope:
        ep.has_file && epFileId
          ? {
              scope: 'episode',
              scopeRef: `ep:${epFileId}`,
              fallbackTitle: `${series.title} · ${code}`,
            }
          : null,
    });
  }

  $effect(() => {
    const expanded = [...expandedSeasons];
    if (expanded.length === 0 || episodes.length === 0) return;
    const ids = episodes
      .filter((ep) => expanded.includes(ep.season) && ep.has_file)
      .map((ep) => toPositiveId(ep.file_id))
      .filter((id): id is number => id !== null);
    untrack(() => {
      for (const id of ids) {
        void subtitlesStore.loadFileTracks(id);
      }
    });
  });

  function fileForEpisode(ep: EpisodeDto | null): LibraryFileDto | null {
    const fid = toPositiveId(ep?.file_id);
    if (!fid) return null;
    return tvArrController.files.find((f) => f.id === fid) ?? null;
  }

  function openEpisodeLocalization(ep: EpisodeDto) {
    if (!series) return;
    const code = episodeCode(ep);
    const epFileId = toPositiveId(ep.file_id);
    if (ep.has_file && epFileId && capabilities.has('dubbing')) {
      void dubbingStore.openForScope('episode', `ep:${epFileId}`, `${series.title} · ${code}`);
      return;
    }
    openEpisodeSubtitles(ep);
  }

  function openSeasonLocalization(sn: number) {
    if (!series) return;
    void dubbingStore.openForScope(
      'season',
      `tv:${series.library_id}:s${String(sn).padStart(2, '0')}`,
      `${series.title} · Season ${sn}`,
    );
  }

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

  const groupId = $props.id();
</script>

<svelte:head>
  <title>{series?.title || 'Series'} - Library - Flasharr</title>
</svelte:head>

<div class="series-detail title-view">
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
              <MonitorRibbon
                title={series.title}
                monitored={series.monitored}
                disabled={actionBusy}
                onclick={handleToggleSeriesMonitor}
              />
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
              <Tag variant="format" size="xs" label={series.quality_profile} />
            {/if}
            {#each series.tags as tag (tag)}
              <Tag variant="user" size="xs" label={tag} />
            {/each}
          </div>

          <div class="hero-stats">
            <div class="h-stat">
              <span class="hl">Episodes</span>
              <span class="hv">{acquiredEpisodesCount}/{totalEpisodesCount}</span>
            </div>
            <div class="h-stat">
              <span class="hl">Size</span>
              <span class="hv">{formatDiskSize(series.size_on_disk ?? 0)}</span>
            </div>
            <div class="h-stat">
              <span class="hl">Progress</span>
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
          {#if seriesOverview}
            <p class="hero-overview">{seriesOverview}</p>
          {/if}
        </div>
      </div>
    </div>

    <div class="detail-grid">
      <div class="main-content">
        {#if seasons.length}
          <!-- Season Tabs -->
          <div class="season-bar cui-nav-shell">
            <div
              class="season-tabs cui-tabs"
              class:cui-nav-fade-start={seasonFadeStart}
              class:cui-nav-fade-end={seasonFadeEnd}
              role="tablist"
              aria-label="Show seasons"
              bind:this={seasonBarEl}
              onscroll={updateSeasonFade}
            >
              <TabIndicator active={activeSeasonTab} />
              <button
                type="button"
                class="season-tab"
                role="tab"
                aria-selected={activeSeasonTab === 'all'}
                tabindex={activeSeasonTab === 'all' || !activeSeasonTab ? 0 : -1}
                onclick={() => selectSeason()}
              >
                All
              </button>
              {#each seasons as sn (sn)}
                {@const key = `s-${sn}`}
                <button
                  type="button"
                  class="season-tab"
                  role="tab"
                  aria-selected={activeSeasonTab === key}
                  tabindex={activeSeasonTab === key ? 0 : -1}
                  onclick={() => selectSeason(sn)}
                >
                  S{String(sn).padStart(2, '0')}
                </button>
              {/each}
            </div>
            <div class="season-stats">
              <span>{expandedFiles}/{expandedEpisodes.length} episodes</span>
              {#if capabilities.has('dubbing') && expandedFiles > 0}
                <span>· VietDub {expandedDubbed}/{expandedFiles}</span>
              {/if}
              {#if expandedMissing > 0}
                <span class="missing-count">{expandedMissing} missing</span>
              {/if}
            </div>
          </div>
        {/if}

        <!-- Sonarr v4 Season Accordions -->
        <div class="seasons-stack u044-group bento-card">
          {#each seasons as sn (sn)}
            {@const seasonEps = episodesForSeason(sn)}
            {@const withFile = seasonEps.filter((e) => e.has_file).length}
            {@const seasonBytes = seasonEps.reduce((sum, e) => sum + Number(e.size_bytes ?? 0), 0)}
            {@const seasonMonitored = seasonEps.some(
              (e) => e.monitored ?? series?.monitored ?? true,
            )}
            {@const dubStats = seasonDubStats(sn)}
            {@const isExpanded = expandedSeasons.has(sn)}
            <section
              class="season-accordion"
              class:is-expanded={isExpanded}
              aria-label={sn === 0 ? 'Specials' : `Season ${sn}`}
            >
              <div class="season-acc-header">
                <button
                  type="button"
                  class="bookmark-btn cui-icon-button"
                  class:is-on={seasonMonitored}
                  aria-pressed={seasonMonitored}
                  aria-label={seasonMonitored ? `Unmonitor Season ${sn}` : `Monitor Season ${sn}`}
                  title={seasonMonitored ? 'Season monitored' : 'Season unmonitored'}
                  aria-disabled={actionBusy}
                  onclick={() => handleSeasonMonitor(sn, !seasonMonitored)}
                >
                  <Bookmark
                    size={16}
                    fill={seasonMonitored ? 'currentColor' : 'none'}
                    aria-hidden="true"
                  />
                </button>

                <button
                  type="button"
                  class="season-acc-toggle u044-q"
                  id="{groupId}-{sn}-trigger"
                  aria-controls="{groupId}-{sn}"
                  onkeydown={navigateDisclosure}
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
                  {#if capabilities.has('dubbing') && dubStats.dubbed > 0}
                    <Badge variant="success" size="xs">
                      VietDub {dubStats.dubbed}/{dubStats.totalFiles}
                    </Badge>
                  {/if}
                  {#if capabilities.has('dubbing') && dubStats.active > 0}
                    <Badge variant="primary" size="xs">
                      Dubbing {dubStats.active}
                    </Badge>
                  {/if}
                  {#if seasonBytes > 0}
                    <span class="season-size">{formatDiskSize(seasonBytes)}</span>
                  {/if}
                  <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
                </button>

                <div class="season-acc-actions">
                  <button
                    type="button"
                    class="ep-icon-btn cui-icon-button"
                    aria-label={`Smart Search Season ${sn}`}
                    title={`Smart Search Season ${sn}`}
                    onclick={() => openSeriesSmartSearch(sn)}
                  >
                    <Search size={16} aria-hidden="true" />
                  </button>
                  {#if withFile > 0 || capabilities.has('dubbing')}
                    <button
                      type="button"
                      class="ep-icon-btn cui-icon-button"
                      aria-label={`Localization Season ${sn}`}
                      title={`Localization (Sub & Dub) — Season ${sn}`}
                      disabled={withFile === 0}
                      onclick={() => openSeasonLocalization(sn)}
                    >
                      <Languages size={16} aria-hidden="true" />
                    </button>
                  {/if}
                </div>
              </div>

              <Disclosure bodyOnly id="{groupId}-{sn}" open={isExpanded}>
                <div class="episode-list">
                  <div class="episode-table-head" aria-hidden="true">
                    <span>#</span>
                    <span>Title</span>
                    <span class="th-air">Air Date</span>
                    <span class="th-status">Status</span>
                    <span class="th-actions"></span>
                  </div>
                  {#each seasonEps as ep (episodeRowKey(ep))}
                    {@const epFileId = toPositiveId(ep.file_id)}
                    {@const code = episodeCode(ep)}
                    {@const isUpcoming = !ep.has_file && isFutureEpisode(ep.air_date)}
                    {@const epMon = ep.monitored ?? series.monitored}
                    {@const epTracks = subtitlesStore.getFileTracks(epFileId)}
                    {@const epViKind = epTracks ? summarizeMediaTracks(epTracks).vi.kind : null}
                    {@const epDubInfo = ep.file_path ? dubbingStore.infoForPath(ep.file_path) : null}
                    {@const epTransfer = ep.has_file ? null : (episodeTransfers.get(`S${ep.season}E${ep.episode}`) ?? episodeTransfers.get(`S${ep.season}`) ?? null)}
                    {@const epStatus = episodeCardStatus({ hasFile: ep.has_file, monitored: epMon, isUpcoming, transfer: epTransfer })}
                    <div
                      class="episode-row"
                      class:has-file={ep.has_file}
                      class:upcoming={isUpcoming}
                      class:missing={!ep.has_file && !isUpcoming}
                      role="group"
                      aria-label={code}
                      oncontextmenu={(e) => openEpisodeContextMenu(e, ep, epFileId, code)}
                    >
                      <span class="ep-idx">{ep.episode}</span>

                      <div class="ep-title-col">
                        <button
                          type="button"
                          class="ep-title-btn"
                          title={`View details for ${code} · ${ep.title || 'TBA'}`}
                          onclick={() => (detailEpisode = ep)}
                        >
                          {ep.title || 'TBA'}
                        </button>
                        {#if ep.has_file}
                          <div class="ep-tags-row">
                            {#if ep.quality_name}
                              <Tag variant="format" size="xs" label={ep.quality_name} />
                            {/if}
                            {#if epViKind && epViKind !== 'missing'}
                              <Badge tone="success" size="xs">VI</Badge>
                            {:else}
                              <Badge tone="neutral" size="xs">No VI</Badge>
                            {/if}
                            {#if epDubInfo && isDubbedStatus(epDubInfo.status)}
                              <Badge tone="info" size="xs">Dub</Badge>
                            {:else if epDubInfo?.status === 'processing' || epDubInfo?.status === 'review'}
                              <Badge tone="warning" size="xs">Dubbing</Badge>
                            {/if}
                          </div>
                        {/if}
                      </div>

                      <div class="ep-air-col">
                        <span class="ep-date">{formatAirDate(ep.air_date)}</span>
                      </div>

                      <div class="ep-status">
                        <Badge tone={epStatus.tone} color={epStatus.color} size="xs" dot>{epStatus.label}</Badge>
                      </div>

                      <div class="ep-actions">
                        <button
                          type="button"
                          class="ep-icon-btn cui-icon-button"
                          aria-label="Smart Search {code}"
                          title="Smart Search {code}"
                          onclick={() => openSeriesSmartSearch(ep.season, ep.episode)}
                        >
                          <Search size={16} aria-hidden="true" />
                        </button>
                        <button
                          type="button"
                          class="ep-icon-btn cui-icon-button"
                          aria-label="Localization {code}"
                          title="Localization (Sub & Dub) — {code}"
                          onclick={() => openEpisodeLocalization(ep)}
                        >
                          <Languages size={16} aria-hidden="true" />
                        </button>
                      </div>
                    </div>
                  {/each}
                </div>
              </Disclosure>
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

      <aside class="detail-sidebar" aria-label="{series.title} commands">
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
        <DubbingBibleLinkCard
          mediaType="tv"
          tmdbId={realSeriesTmdbId}
          title={series.title}
          fromPath={`/library/series/${series.library_id}`}
        />
      </aside>
    </div>
  {:else}
    <div class="not-found-state">
      <CircleAlert size={32} aria-hidden="true" />
      <span class="not-found-label">Series not found</span>
      <Button href={resolve('/library')} variant="ghost" size="sm">
        <ArrowLeft size={16} aria-hidden="true" /> Back to Library
      </Button>
    </div>
  {/if}
</div>

<EpisodeDetailModal
  open={detailEpisode !== null}
  episode={detailEpisode}
  file={fileForEpisode(detailEpisode)}
  seriesTitle={series?.title ?? 'Series'}
  monitored={detailEpisode ? (detailEpisode.monitored ?? series?.monitored ?? true) : false}
  busy={actionBusy}
  canDub={capabilities.has('dubbing')}
  onClose={() => (detailEpisode = null)}
  onToggleMonitor={() => detailEpisode && void handleEpisodeMonitor(detailEpisode, !(detailEpisode.monitored ?? series?.monitored ?? true))}
  onSmartSearch={() => {
    const ep = detailEpisode;
    detailEpisode = null;
    if (ep) openSeriesSmartSearch(ep.season, ep.episode);
  }}
  onLocalization={() => {
    const ep = detailEpisode;
    detailEpisode = null;
    if (ep) openEpisodeLocalization(ep);
  }}
  onDeleteFile={() => {
    const ep = detailEpisode;
    const fid = toPositiveId(ep?.file_id);
    detailEpisode = null;
    if (ep && fid) {
      deletingFile = { id: fid, name: ep.file_path ?? fileBasename(ep.file_path) ?? episodeCode(ep) };
    }
  }}
/>

<FileDeleteDialog
  open={deletingFile !== null}
  kind="series"
  fileId={deletingFile?.id ?? 0}
  fileName={deletingFile?.name ?? ''}
  onClose={() => (deletingFile = null)}
  onDeleted={reloadSeries}
/>

<DubbingContextMenu
  open={ctxMenu !== null}
  x={ctxMenu?.x ?? 0}
  y={ctxMenu?.y ?? 0}
  header={ctxMenu?.header ?? ''}
  items={ctxMenu?.items ?? []}
  onClose={() => (ctxMenu = null)}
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
  .series-detail .main-content {
    gap: var(--cui-space-md);
  }
  .season-accordion {
    container-type: inline-size;
  }
  .season-accordion + .season-accordion {
    border-top: 1px solid var(--cui-line);
  }
  .season-acc-header {
    flex-wrap: wrap;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-md);
    min-height: var(--cui-row-height, 56px);
  }
  .season-accordion.is-expanded .season-acc-header {
    background: var(--cui-surface-focus);
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .bookmark-btn.is-on {
    color: var(--cui-primary);
  }
  .season-acc-toggle {
    flex: 1 1 10rem;
    min-width: 0;
    min-height: var(--cui-touch-min);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 0 var(--cui-space-xxs);
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: start;
  }
  .season-name {
    font: 700 var(--cui-text-base)/1.3 var(--cui-font-heading);
  }
  .season-size {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }
  .season-acc-toggle .cui-disclosure-trigger-pm {
    margin-inline-start: auto;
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
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .series-detail .hero {
    min-height: clamp(320px, 38dvh, 390px);
    padding-block: var(--cui-space-xl);
    flex-shrink: 0;
  }
  .series-detail .hero-overlay {
    background:
      linear-gradient(90deg, var(--cui-glass-heavy), var(--cui-glass) 70%, transparent),
      linear-gradient(0deg, var(--cui-surface-0), transparent 88%);
  }
  .series-detail .hero-poster {
    width: clamp(160px, 15vw, 200px);
  }
  .series-detail .hero-content {
    align-items: flex-end;
  }
  .series-detail .hero-info {
    padding-bottom: 0;
  }
  .series-detail h1 {
    font-size: clamp(var(--cui-text-3xl), 3.5vw, 3rem);
  }
  .poster-placeholder {
    aspect-ratio: 2/3;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-surface-2);
    color: var(--cui-text-tertiary);
  }

  .hero-meta {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    margin-bottom: var(--cui-space-md);
    flex-wrap: wrap;
  }

  .meta-item {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }

  .hero-stats {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-lg);
    margin-bottom: var(--cui-space-sm);
  }

  .h-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .h-stat .hl {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
  }
  .h-stat .hv {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-primary);
  }

  .hero-progress {
    height: 4px;
    background: var(--cui-surface-3);
    border-radius: 2px;
    overflow: hidden;
    margin-bottom: var(--cui-space-md);
    max-width: 400px;
  }

  .hero-progress-fill {
    height: 100%;
    background: var(--cui-primary);
    border-radius: 2px;
    transition: width var(--cui-duration-base) var(--cui-ease-out);
  }

  .hero-overview {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    line-height: 1.55;
    max-width: 64ch;
    text-wrap: pretty;
    display: -webkit-box;
    line-clamp: 3;
    -webkit-line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  /* Season Bar */
  .season-bar {
    flex-shrink: 0;
  }

  .season-tab {
    font-variant-numeric: tabular-nums;
  }

  .season-stats {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 0 var(--cui-space-md) 0 var(--cui-space-sm);
    border-left: 1px solid var(--cui-line);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .missing-count {
    color: var(--cui-warning);
  }

  /* Episode List */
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
  .season-stats {
    flex-wrap: wrap;
  }
  .episode-list {
    --ep-grid-cols: 3rem minmax(0, 1fr) 7rem 7.75rem 5.5rem;
    display: flex;
    flex-direction: column;
  }
  .episode-table-head {
    display: grid;
    grid-template-columns: var(--ep-grid-cols);
    align-items: center;
    gap: 0.75rem;
    padding: 0.45rem var(--cui-space-md);
    border-bottom: 1px solid var(--cui-line);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .th-air,
  .th-status {
    text-align: end;
  }

  .episode-row {
    display: grid;
    grid-template-columns: var(--ep-grid-cols);
    align-items: center;
    gap: 0.75rem;
    padding: 0.55rem var(--cui-space-md);
    border-bottom: 1px solid var(--cui-glass-border);
    transition: background var(--cui-duration-fast) var(--cui-ease-out);
  }

  .episode-row:last-child {
    border-bottom: none;
  }

  .episode-row:hover,
  .episode-row:focus-within {
    background: var(--cui-surface-hover);
  }

  .ep-idx {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-secondary);
  }

  .episode-row.missing .ep-idx {
    color: var(--cui-text-tertiary);
  }

  .ep-title-col {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    min-width: 0;
  }

  .ep-tags-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }

  .ep-title-col :global(.tag),
  .ep-title-col :global(.badge) {
    flex-shrink: 0;
  }

  .ep-title-btn {
    max-width: 100%;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: start;
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .ep-title-btn:hover,
  .ep-title-btn:focus-visible {
    color: var(--cui-primary);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .episode-row.missing .ep-title-btn {
    color: var(--cui-text-secondary);
  }

  .ep-air-col {
    text-align: end;
    flex-shrink: 0;
  }

  .ep-date {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .ep-status {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    flex-wrap: nowrap;
    white-space: nowrap;
  }

  .ep-actions {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 2px;
    flex-shrink: 0;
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
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    margin: 0;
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
  @container (max-width: 48rem) {
    .episode-table-head {
      display: none;
    }
    .episode-row {
      grid-template-columns: 2.25rem minmax(0, 1fr) auto;
      grid-template-areas:
        "idx title actions"
        ". air status";
      gap: 0.25rem 0.5rem;
      padding: 0.55rem 0.6rem;
    }
    .ep-idx {
      grid-area: idx;
    }
    .ep-title-col {
      grid-area: title;
    }
    .ep-air-col {
      grid-area: air;
      text-align: start;
    }
    .ep-status {
      grid-area: status;
    }
    .ep-actions {
      grid-area: actions;
    }

  }
</style>
