<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { get, post } from '$lib/api/client';
  import { getSeasonDetails } from '$lib/services/tmdb';
  import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
  import { Modal } from '@media-set/core-ui';
  import { ui, type SmartSearchData, type SmartSearchOptions } from '$lib/stores/ui.svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import { smartGrabStore } from '$lib/stores/smartGrab';
  import { SearchStore, type DetachedSearchInfo } from '$lib/stores/search.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { fetchSearchVerdicts } from '$lib/api/p0';
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { ReleaseVerdictDto } from '$lib/api/generated/ReleaseVerdictDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import SmartSearchHeader from './SmartSearchHeader.svelte';
  import SmartSearchResults from './SmartSearchResults.svelte';
  import SmartSearchEmptyState from './SmartSearchEmptyState.svelte';
  import SmartSearchErrorState from './SmartSearchErrorState.svelte';
  import SmartSearchOrbit from './SmartSearchOrbit.svelte';
  import { searchResultsReady } from './searchProgress';
  import ProviderGrabModal from '../downloads/ProviderGrabModal.svelte';
  import ReleaseDetailModal from '../downloads/ReleaseDetailModal.svelte';
  import QualityProfileForceGrabModal from './QualityProfileForceGrabModal.svelte';
  import { withEpisodeTarget } from '../fshare/fsharePayload';
  import {
    addQualityRungToProfileItems,
    extractDisallowedQualityRung,
  } from './qualityProfilePrompt';
  import {
    groupSearchRowsToLegacyResponse,
    hasSmartSearchResults,
    humanizeQualityRung,
    resultSource,
    type RawSearchResult,
    type SmartSearchSeasonLike,
    type SourceFilter,
  } from './resultUtils';

  type ProviderModal = 'fshare' | 'torrent' | 'torbox';

  // One v2 search session per modal instance; the store owns the topic feed.
  const search = new SearchStore();

  interface LaunchSnapshot {
    data: SmartSearchData;
    options: SmartSearchOptions;
    label: string;
  }
  let activeLaunchSnapshot: LaunchSnapshot | null = null;
  let manualCancelled = false;

  function notifyDetachedIfRunning(
    detached: DetachedSearchInfo | null,
    snapshot: LaunchSnapshot | null,
  ) {
    if (!detached?.wasRunning || !snapshot) return;
    const progressLine =
      detached.sourcesTotal > 0
        ? `Sources checked: ${detached.sourcesDone}/${detached.sourcesTotal}`
        : 'Starting source lookups';
    toasts.info(
      `${snapshot.label} is still searching in the background. You can reopen it anytime.`,
      {
        title: 'Smart Search running',
        actionLabel: 'Reopen search',
        duration: 6000,
        details: [
          `Target: ${snapshot.label}`,
          progressLine,
          `Releases found so far: ${detached.rowCount}`,
          'You will be notified when all sources finish.',
        ].join('\n'),
        onClick: () => ui.openSmartSearch(snapshot.data, snapshot.options),
      },
    );
  }

  let source = $state<SourceFilter>('best');
  let manualError = $state<string | null>(null);
  const error = $derived(search.error ?? manualError);
  let seasonMetadata = $state<SmartSearchSeasonLike[]>([]);
  let metadataRequest = 0;
  /** Per-row profile & blocklist verdict overrides loaded from SQLite (`/api/searches/:id/verdicts`). */
  let profileVerdicts = $state<Record<string, ReleaseVerdictDto>>({});
  let lastVerdictKey = '';
  let activeProfileId = $state<number | null>(null);
  let activeProfileName = $state<string | null>(null);
  let verdictProfileId = $state<number | null>(null);
  let verdictProfileName = $state<string | null>(null);
  /** Episode keys ("S01E02") that already have a Flasharr download. */
  let existingDownloads = $state<Set<string>>(new Set());

  // "Details" modal
  let detailFile = $state<RawSearchResult | null>(null);
  let detailModal = $state<ProviderModal | null>(null);
  // "Get" (queue download) modal
  let downloadFile = $state<RawSearchResult | null>(null);
  let downloadModal = $state<ProviderModal | null>(null);
  let downloadTmdb = $state<Record<string, unknown> | null>(null);
  let manualDownload = $state(false);
  // Force grab outside Quality Profile prompt
  let qualityPromptFile = $state<RawSearchResult | null>(null);
  let qualityPromptRung = $state<string | null>(null);
  let qualityPromptProfile = $state<{
    id: number;
    name: string;
    library: 'radarr' | 'sonarr';
  } | null>(null);
  let qualityPromptBusy = $state(false);
  let qualityPromptError = $state<string | null>(null);

  const targetEpisode = $derived(
    ui.smartSearchData?.type === 'tv' &&
      ui.smartSearchData.season != null &&
      ui.smartSearchData.episode != null
      ? ui.smartSearchData.episode
      : null,
  );
  const isSingleEpisodeSearch = $derived(targetEpisode !== null);

  const sourceLabelMap = $derived.by((): Record<string, string> => {
    const map: Record<string, string> = { 'fshare-catalog': 'Fshare' };
    for (const inst of pluginsStore.instances) {
      if (inst.name?.trim()) map[inst.id] = inst.name.trim();
    }
    return map;
  });

  const labeledSources = $derived(
    search.state.sources.map((s) => ({
      ...s,
      group: pluginsStore.instances.find((instance) => instance.id === s.source)?.plugin,
      label:
        sourceLabelMap[s.source] ??
        (s.label.toLowerCase().startsWith('fshare') ? 'Fshare' : s.label),
    })),
  );

  const isSearching = $derived(
    ui.smartSearchModalOpen && !error && (search.starting || search.state.lifecycle === 'running'),
  );
  function formatCacheAge(cachedAt: number | null | undefined): string | null {
    if (!cachedAt) return null;
    const elapsedMs = Math.max(0, Date.now() - cachedAt);
    if (elapsedMs < 60_000) return 'Cached just now';
    return `Cached ${Math.max(1, Math.round(elapsedMs / 60_000))}m ago`;
  }
  const cacheLabel = $derived.by(() => {
    if (search.fromCache && search.cachedAt) return formatCacheAge(search.cachedAt);
    if (search.resumed && isSearching) return 'Resumed background search';
    return null;
  });
  const results = $derived.by(() => {
    const { lifecycle, rows } = search.state;
    if (!ui.smartSearchModalOpen || error || !searchResultsReady(search.starting, lifecycle))
      return null;
    const mediaType = ui.smartSearchData?.type === 'tv' ? 'tv' : 'movie';
    const targetEpisodeObj =
      mediaType === 'tv' &&
      ui.smartSearchData?.season != null &&
      ui.smartSearchData?.episode != null
        ? { season: ui.smartSearchData.season, episode: ui.smartSearchData.episode }
        : null;
    return groupSearchRowsToLegacyResponse(
      rows.map((row) =>
        profileVerdicts[row.id] ? { ...row, verdict: profileVerdicts[row.id] } : row,
      ),
      sourceLabelMap,
      mediaType === 'tv' ? seasonMetadata : [],
      mediaType,
      targetEpisodeObj,
    );
  });
  const showingProgress = $derived(isSearching && !results);
  let contentEl: HTMLDivElement;
  $effect.pre(() => {
    if (
      !showingProgress &&
      ui.smartSearchModalOpen &&
      document.activeElement?.hasAttribute('data-search-cancel')
    ) {
      void tick().then(() => {
        if (ui.smartSearchModalOpen) contentEl?.focus({ preventScroll: true });
      });
    }
  });

  function providerModal(file: RawSearchResult): ProviderModal {
    const kind = resultSource(file);
    if (kind === 'debrid' || kind === 'torbox') return 'torbox';
    if (kind === 'fshare') return 'fshare';
    return 'torrent';
  }

  function openDetails(file: RawSearchResult) {
    detailFile = file;
    detailModal = providerModal(file);
  }

  function closeDetails() {
    detailFile = null;
    detailModal = null;
  }

  function closeQualityPrompt() {
    if (qualityPromptBusy) return;
    qualityPromptFile = null;
    qualityPromptRung = null;
    qualityPromptProfile = null;
    qualityPromptError = null;
  }

  async function resolveQualityProfileForPrompt(
    libKind: 'radarr' | 'sonarr',
  ): Promise<{ id: number; name: string; library: 'radarr' | 'sonarr' } | null> {
    const knownId = verdictProfileId ?? activeProfileId;
    const knownName = verdictProfileName ?? activeProfileName;
    if (knownId && knownName) {
      return { id: knownId, name: knownName, library: libKind };
    }
    try {
      const profiles = await get<QualityProfileDto[]>('/api/arr/config/quality-profiles', {
        query: { library: libKind },
      });
      if (!profiles.length) return null;
      const matched =
        (knownId ? profiles.find((p) => p.id === knownId) : undefined) ??
        (knownName
          ? profiles.find((p) => p.name.toLowerCase() === knownName.toLowerCase())
          : undefined) ??
        profiles[0];
      return { id: matched.id, name: matched.name, library: libKind };
    } catch {
      return null;
    }
  }

  async function openDownload(file: RawSearchResult) {
    if (authStore.isViewer) return;
    const disallowedRung = extractDisallowedQualityRung(file.verdict);
    if (disallowedRung && file.download_ref) {
      const libKind = ui.smartSearchData?.type === 'tv' ? 'sonarr' : 'radarr';
      const profile = await resolveQualityProfileForPrompt(libKind);
      if (profile) {
        qualityPromptFile = file;
        qualityPromptRung = disallowedRung;
        qualityPromptProfile = profile;
        qualityPromptError = null;
        return;
      }
    }
    manualDownload = false;
    downloadFile = file;
    downloadModal = providerModal(file);
    downloadTmdb = file?._episodeContext
      ? withEpisodeTarget(tmdbMetadata() || {}, file._episodeContext)
      : null;
  }

  async function refreshVerdicts(sessionId: string, libKind: 'radarr' | 'sonarr', profileId?: number | null) {
    try {
      const entries = await fetchSearchVerdicts(sessionId, {
        library: libKind,
        profile_id: profileId ?? undefined,
      });
      if (search.session?.id !== sessionId) return;
      const next: Record<string, ReleaseVerdictDto> = {};
      for (const entry of entries) {
        next[entry.row_id] = entry.verdict;
      }
      profileVerdicts = next;
      const firstWithProfile = entries.find((e) => e.profile_id != null || e.profile_name);
      if (firstWithProfile) {
        verdictProfileId = firstWithProfile.profile_id ?? verdictProfileId;
        verdictProfileName = firstWithProfile.profile_name ?? verdictProfileName;
      }
    } catch {
      // Leave existing verdicts visible
    }
  }

  async function handleForceGrabOnly() {
    if (!qualityPromptFile || qualityPromptBusy) return;
    const file = qualityPromptFile;
    const provider = providerModal(file);
    qualityPromptBusy = true;
    qualityPromptError = null;
    try {
      const res = await grabResult(file);
      if (res.duplicate) {
        toasts.info('Already in download queue');
      } else {
        toasts.success(
          provider === 'torbox'
            ? 'Debrid download queued'
            : provider === 'torrent'
              ? 'Torrent queued'
              : 'Download added',
        );
      }
      qualityPromptFile = null;
      qualityPromptRung = null;
      qualityPromptProfile = null;
    } catch (err) {
      qualityPromptError = err instanceof Error ? err.message : 'Failed to queue download';
    } finally {
      qualityPromptBusy = false;
    }
  }

  async function handleForceGrabAddAndGrab() {
    if (!qualityPromptFile || !qualityPromptRung || !qualityPromptProfile || qualityPromptBusy) {
      return;
    }
    const file = qualityPromptFile;
    const rung = qualityPromptRung;
    const targetProfile = qualityPromptProfile;
    const provider = providerModal(file);
    qualityPromptBusy = true;
    qualityPromptError = null;
    try {
      const profiles = await get<QualityProfileDto[]>('/api/arr/config/quality-profiles', {
        query: { library: targetProfile.library },
      });
      const current = profiles.find((p) => p.id === targetProfile.id);
      if (!current) {
        throw new Error(`Quality profile "${targetProfile.name}" no longer exists.`);
      }
      const { items, changed } = addQualityRungToProfileItems(current.items, rung);
      if (changed) {
        await post<QualityProfileDto>(
          '/api/arr/config/quality-profiles',
          { id: current.id, name: current.name, items },
          { query: { library: targetProfile.library } },
        );
      }
      toasts.success(`Added ${humanizeQualityRung(rung) || rung} to "${current.name}"`);
      if (search.session?.id) {
        await refreshVerdicts(search.session.id, targetProfile.library, current.id);
      }
      const res = await grabResult(file);
      if (res.duplicate) {
        toasts.info('Already in download queue');
      } else {
        toasts.success(
          provider === 'torbox'
            ? 'Debrid download queued'
            : provider === 'torrent'
              ? 'Torrent queued'
              : 'Download added',
        );
      }
      qualityPromptFile = null;
      qualityPromptRung = null;
      qualityPromptProfile = null;
    } catch (err) {
      qualityPromptError =
        err instanceof Error ? err.message : 'Failed to update quality profile or queue download';
    } finally {
      qualityPromptBusy = false;
    }
  }

  function closeDownload() {
    manualDownload = false;
    downloadFile = null;
    downloadModal = null;
    downloadTmdb = null;
  }

  /** v2: grab a search result via the search session. Reports duplicate status. */
  async function grabResult(file: RawSearchResult): Promise<{ duplicate: boolean }> {
    if (authStore.isViewer) throw new Error('View-only accounts cannot start downloads.');
    const candidate = file?.download_ref;
    if (!candidate) throw new Error('No candidate reference for this result');
    const tmdbIdNum = Number(ui.smartSearchData?.tmdbId || 0);
    const epCtx = file?._episodeContext as { season: number; episode: number } | undefined;
    const targetOverride: TargetDto | undefined =
      epCtx && epCtx.season > 0 && epCtx.episode > 0
        ? { kind: 'episode', season: epCtx.season, episode: epCtx.episode }
        : undefined;
    let selectedFiles: string[] | undefined;
    if (epCtx && Array.isArray(file?.packFiles) && file.packFiles.length > 0) {
      const matched = file.packFiles.filter(
        (pf) =>
          (pf.season == null || pf.season === epCtx.season) &&
          Array.isArray(pf.episodes) &&
          pf.episodes.includes(epCtx.episode),
      );
      if (matched.length > 0) {
        selectedFiles = matched
          .map((pf) => (pf.path || pf.name || '').trim())
          .filter((p) => p.length > 0);
      }
    }
    await search.grab(candidate, {
      ...(targetOverride ? { target: targetOverride } : {}),
      ...(selectedFiles?.length ? { selected_files: selectedFiles } : {}),
    });
    const status = search.grabbed[candidate];
    if (status === 'error') {
      if (tmdbIdNum > 0) {
        ui.onSmartSearchDownloadResult?.({ tmdbId: tmdbIdNum, success: false });
      }
      throw new Error('Failed to grab result');
    }
    if (tmdbIdNum > 0) {
      ui.onSmartSearchDownloadResult?.({ tmdbId: tmdbIdNum, success: true });
    }
    return { duplicate: status === 'duplicate' };
  }

  /** "Add Fshare URL": queue a pasted Fshare link for this title (TV needs a concrete episode). */
  function openManualAdd(
    season?: number,
    episode?: { episode_number?: number | 'PACKS'; name?: string },
  ) {
    if (authStore.isViewer) return;
    const tmdb = tmdbMetadata();
    if (!tmdb?.tmdb_id || !tmdb.title) {
      manualError = 'This result has no TMDB metadata for a managed download.';
      return;
    }
    const epNum = typeof episode?.episode_number === 'number' ? episode.episode_number : undefined;
    if (tmdb.media_type === 'tv' && (!season || !epNum)) {
      manualError = 'Select a specific episode before adding a Fshare URL.';
      return;
    }
    manualDownload = true;
    downloadTmdb = {
      ...tmdb,
      ...(season ? { season } : {}),
      ...(epNum ? { episode: epNum } : {}),
    };
    downloadFile = { name: episode?.name || tmdb.title };
    downloadModal = 'fshare';
  }

  function tmdbMetadata() {
    if (!ui.smartSearchData) return;
    return {
      tmdb_id: parseInt(ui.smartSearchData.tmdbId || '') || undefined,
      tvdb_id: parseInt(ui.smartSearchData.tvdbId || '') || undefined,
      media_type: ui.smartSearchData.type,
      title: ui.smartSearchData.title,
      year: ui.smartSearchData.year?.toString(),
      collection_id: ui.smartSearchData.collectionId,
      collection_name: ui.smartSearchData.collectionName,
      season: ui.smartSearchData.season,
      episode: ui.smartSearchData.episode,
    };
  }

  /**
   * Build v2 MediaRefDto + TargetDto from ui.smartSearchData and start a session.
   * Results arrive via the topic feed; source labels can load in parallel.
   */
  async function performSearch(forceRefresh = false) {
    if (!ui.smartSearchData) return;
    manualError = null;
    profileVerdicts = {};
    lastVerdictKey = '';
    activeProfileId = null;
    activeProfileName = null;
    verdictProfileId = null;
    verdictProfileName = null;
    source = 'all';
    existingDownloads = new Set();
    seasonMetadata = [];
    const requestId = ++metadataRequest;
    if (!pluginsStore.loaded) void pluginsStore.load().catch(() => {});

    const d = ui.smartSearchData;
    const tmdb = d.tmdbId ? Number(d.tmdbId) : NaN;
    const tvdb = d.tvdbId ? Number(d.tvdbId) : NaN;
    const year = d.year != null ? Number(String(d.year)) : NaN;
    const media: MediaRefDto = {
      type: d.type === 'movie' ? 'movie' : 'series',
      tmdb: Number.isFinite(tmdb) && tmdb > 0 ? tmdb : null,
      tvdb: Number.isFinite(tvdb) && tvdb > 0 ? tvdb : null,
      imdb: d.imdbId?.trim() || null,
      title: d.title,
      year: Number.isFinite(year) && year > 0 ? year : null,
      collection_id: d.collectionId && d.collectionId > 0 ? d.collectionId : null,
      collection_name: d.collectionName?.trim() || null,
    };
    let target: TargetDto;
    let scopeLabel: string;
    if (d.type === 'movie') {
      target = { kind: 'movie' };
      scopeLabel = d.title;
    } else if (d.season != null && d.episode != null) {
      target = { kind: 'episode', season: d.season, episode: d.episode };
      scopeLabel = `${d.title} · S${String(d.season).padStart(2, '0')}E${String(d.episode).padStart(2, '0')}`;
    } else if (d.season != null) {
      target = { kind: 'season', season: d.season };
      scopeLabel = `${d.title} · Season ${d.season}`;
    } else {
      target = { kind: 'season', season: 1 };
      scopeLabel = `${d.title} · Season 1`;
    }

    const launchData: SmartSearchData = { ...d };
    const launchOptions: SmartSearchOptions = {
      mode: ui.smartSearchMode,
      context: ui.smartSearchContext,
      onDownloadResult: ui.onSmartSearchDownloadResult,
    };
    activeLaunchSnapshot = { data: launchData, options: launchOptions, label: scopeLabel };
    const reopenSearch = () => ui.openSmartSearch(launchData, launchOptions);

    if (d.type === 'tv') {
      const number = d.season ?? 1;
      expandedEpisodes = d.episode != null ? { [`ep-${number}-${d.episode}`]: true } : {};
      void (async () => {
        const [detail, library, profiles] = await Promise.all([
          Number.isFinite(tmdb) && tmdb > 0
            ? getSeasonDetails(tmdb, number)
            : Promise.resolve(null),
          get<LibraryListDto>('/api/library/series').catch(() => null),
          get<QualityProfileDto[]>('/api/arr/config/quality-profiles', {
            query: { library: 'sonarr' },
          }).catch(() => []),
        ]);
        const item = library?.items.find(
          (item) =>
            (media.tvdb !== null && item.tvdb_id === media.tvdb) ||
            (media.tmdb !== null && item.tmdb_id === media.tmdb),
        );
        if (requestId !== metadataRequest || !ui.smartSearchModalOpen) return;
        if (item?.quality_profile) {
          activeProfileName = item.quality_profile;
          const matchedProfile = profiles.find(
            (p) => p.name.toLowerCase() === item.quality_profile!.toLowerCase(),
          );
          if (matchedProfile) activeProfileId = matchedProfile.id;
        }
        const managed = item
          ? await get<SeriesDetailDto>(`/api/library/series/${item.library_id}`).catch(() => null)
          : null;
        if (requestId !== metadataRequest || !ui.smartSearchModalOpen) return;
        const managedEpisodes = managed?.episodes.filter((ep) => ep.season === number);
        // Managed searches use the library's numbering; TVDB and TMDB seasons can differ.
        const rawEpisodes = managedEpisodes?.length
          ? managedEpisodes.map((ep) => ({
              episode_number: ep.episode,
              name: ep.title,
              overview: ep.overview,
              still_path: null,
              air_date: null,
            }))
          : detail?.episodes;
        const episodes =
          d.episode != null
            ? rawEpisodes?.filter((ep) => Number(ep.episode_number) === d.episode)
            : rawEpisodes;
        if (episodes?.length)
          seasonMetadata = [
            {
              season: number,
              ...(d.episode != null
                ? {
                    episode_numbers: [d.episode],
                    episode_metadata_known: false,
                  }
                : {
                    episode_count: episodes.length,
                    episode_metadata_known: true,
                  }),
              episodes_grouped: episodes.map((ep) => ({
                ...ep,
                overview: ep.overview ?? '',
                files: [],
              })),
            },
          ];
        existingDownloads = new Set(
          (managed?.episodes ?? [])
            .filter((ep) => ep.has_file)
            .map(
              (ep) =>
                `S${String(ep.season).padStart(2, '0')}E${String(ep.episode).padStart(2, '0')}`,
            ),
        );
      })();
    } else {
      expandedEpisodes = {};
      void (async () => {
        const [library, profiles] = await Promise.all([
          get<LibraryListDto>('/api/library/movies').catch(() => null),
          get<QualityProfileDto[]>('/api/arr/config/quality-profiles', {
            query: { library: 'radarr' },
          }).catch(() => []),
        ]);
        if (requestId !== metadataRequest || !ui.smartSearchModalOpen) return;
        const item = library?.items.find(
          (item) => media.tmdb !== null && item.tmdb_id === media.tmdb,
        );
        if (item?.quality_profile) {
          activeProfileName = item.quality_profile;
          const matchedProfile = profiles.find(
            (p) => p.name.toLowerCase() === item.quality_profile!.toLowerCase(),
          );
          if (matchedProfile) activeProfileId = matchedProfile.id;
        }
      })();
    }
    const onBackgroundComplete = (info: {
      label: string;
      rowCount: number;
      candidateCount: number;
      sessionId: string;
    }) => {
      const details = [
        `Target: ${info.label}`,
        `Releases: ${info.rowCount}`,
        `Candidates: ${info.candidateCount}`,
        `Session: ${info.sessionId}`,
      ].join('\n');
      if (info.rowCount > 0) {
        toasts.success(
          `${info.label} — ${info.rowCount} ${info.rowCount === 1 ? 'release' : 'releases'} ready. Click to view results.`,
          {
            title: 'Smart Search complete',
            actionLabel: 'View results',
            duration: 9000,
            details,
            onClick: reopenSearch,
          },
        );
      } else {
        toasts.info(`${info.label} — no matching releases found.`, {
          title: 'Smart Search complete',
          actionLabel: 'Open Smart Search',
          duration: 7000,
          details,
          onClick: reopenSearch,
        });
      }
    };
    if (typeof search.open === 'function') {
      await search.open(media, target, {
        forceRefresh,
        label: scopeLabel,
        onBackgroundComplete,
      });
    } else {
      await search.start?.(media, target);
    }
  }

  async function cancelAndClose() {
    manualCancelled = true;
    if (typeof search.cancelCurrent === 'function') {
      await search.cancelCurrent();
    } else {
      await search.close?.();
    }
    ui.closeSmartSearch();
  }

  // Refresh per-row verdicts against the user's SQLite Quality Profile (incl. synced TRaSH Custom
  // Formats) & Blocklist whenever rows arrive, streaming Debrid cache hits update, or the search finishes.
  $effect(() => {
    const sessionId = search.session?.id;
    const rowCount = search.state.rows.length;
    const cachedCount = search.state.rows.filter((r) => r.cache.kind === 'cached').length;
    const lifecycle = search.state.lifecycle;
    const libKind = ui.smartSearchData?.type === 'tv' ? 'sonarr' : 'radarr';
    const profileId = activeProfileId;
    if (!sessionId || rowCount === 0) return;
    const key = `${sessionId}:${rowCount}:${cachedCount}:${lifecycle}:${libKind}:${profileId ?? ''}`;
    if (key === lastVerdictKey) return;
    lastVerdictKey = key;
    fetchSearchVerdicts(sessionId, { library: libKind, profile_id: profileId ?? undefined })
      .then((entries) => {
        if (search.session?.id !== sessionId || lastVerdictKey !== key) return;
        const next: Record<string, ReleaseVerdictDto> = {};
        for (const entry of entries) {
          next[entry.row_id] = entry.verdict;
        }
        profileVerdicts = next;
        const firstWithProfile = entries.find((e) => e.profile_id != null || e.profile_name);
        if (firstWithProfile) {
          verdictProfileId = firstWithProfile.profile_id ?? verdictProfileId;
          verdictProfileName = firstWithProfile.profile_name ?? verdictProfileName;
        }
      })
      .catch(() => {});
  });

  let expandedEpisodes = $state<Record<string, boolean>>({});
  function toggleEpisode(key: string) {
    expandedEpisodes[key] = !expandedEpisodes[key];
  }

  let handedOffToSmartGrab = false;

  /** Hand the results over to the Smart Grab planner. */
  async function openSmartGrab() {
    if (authStore.isViewer) return;
    const returnSnapshot = activeLaunchSnapshot;
    const data = {
      tmdbId: ui.smartSearchData?.tmdbId || '',
      tvdbId: ui.smartSearchData?.tvdbId ?? null,
      type: 'tv' as const,
      title: ui.smartSearchData?.title || '',
      year: ui.smartSearchData?.year,
      seasons: results?.seasons ?? [],
      targetSeason: ui.smartSearchData?.season ?? 1,
      existingDownloads,
      searchSessionId: search.session?.id ?? null,
      ...(returnSnapshot
        ? {
            onBackToSearch: () => ui.openSmartSearch(returnSnapshot.data, returnSnapshot.options),
          }
        : {}),
    };
    handedOffToSmartGrab = true;
    ui.closeSmartSearch();
    await tick();
    smartGrabStore.open(data);
  }

  $effect(() => {
    const isOpen = ui.smartSearchModalOpen;
    const currentData = ui.smartSearchData;
    untrack(() => {
      if (isOpen && currentData) {
        const previousSnapshot = activeLaunchSnapshot;
        if (previousSnapshot && !handedOffToSmartGrab && !manualCancelled) {
          const detached = typeof search.detach === 'function' ? search.detach() : null;
          notifyDetachedIfRunning(detached, previousSnapshot);
        }
        handedOffToSmartGrab = false;
        manualCancelled = false;
        source = 'all';
        void performSearch();
      } else if (!isOpen) {
        closeDetails();
        closeDownload();
        closeQualityPrompt();
        const previousSnapshot = activeLaunchSnapshot;
        const shouldNotifyDetach = !handedOffToSmartGrab && !manualCancelled;
        if (shouldNotifyDetach) {
          if (typeof search.detach === 'function') {
            const detached = search.detach();
            notifyDetachedIfRunning(detached, previousSnapshot);
          } else {
            void search.close?.();
          }
        }
        activeLaunchSnapshot = null;
        manualCancelled = false;
      }
    });
  });
</script>

<Modal
  open={ui.smartSearchModalOpen}
  onClose={() => ui.closeSmartSearch()}
  size="xl"
  surface="flat"
  maxHeight="88dvh"
  accent="var(--cui-primary)"
  ariaLabel="Smart Search"
>
  {#snippet header()}
    <SmartSearchHeader
      loading={isSearching}
      title={ui.smartSearchData?.title || 'Results'}
      year={ui.smartSearchData?.year}
      context={ui.smartSearchData?.type === 'tv'
        ? `Series${ui.smartSearchData?.season ? ` · Season ${ui.smartSearchData.season}` : ''}${ui.smartSearchData?.episode ? ` · Episode ${ui.smartSearchData.episode}` : ''}`
        : 'Movie'}
      {cacheLabel}
      canClearCache={!showingProgress && !error}
      onClearCache={() => void performSearch(true)}
      onClose={() => ui.closeSmartSearch()}
    />
  {/snippet}

  <div
    class="search-content"
    bind:this={contentEl}
    tabindex="-1"
    role="region"
    aria-label="Search results"
  >
    <span class="sr-only" role="status"
      >{#if results?.total_found}{isSearching
          ? 'Results available. Still searching.'
          : 'Search complete.'}{/if}</span
    >
    {#if error}
      <SmartSearchErrorState {error} onRetry={() => void performSearch(true)} />
    {:else if showingProgress}
      <SmartSearchOrbit
        sources={labeledSources}
        resultCount={search.state.rows.length}
        onCancel={() => void cancelAndClose()}
      />
    {:else if results && (hasSmartSearchResults(results) || results.seasons.length > 0)}
      <SmartSearchResults
        sourceStatuses={labeledSources}
        {results}
        {existingDownloads}
        {expandedEpisodes}
        {source}
        {cacheLabel}
        mediaType={ui.smartSearchData?.type === 'tv' ? 'tv' : 'movie'}
        targetSeason={ui.smartSearchData?.type === 'tv' ? (ui.smartSearchData?.season ?? 1) : null}
        {targetEpisode}
        onSmartGrab={!authStore.isViewer &&
        ui.smartSearchData?.type === 'tv' &&
        !isSingleEpisodeSearch &&
        (results?.seasons?.length ?? 0) > 0
          ? openSmartGrab
          : undefined}
        onSelectSource={(next) => (source = next)}
        onToggleEpisode={toggleEpisode}
        onDownload={authStore.isViewer ? undefined : (file) => openDownload(file)}
        onDetails={openDetails}
        onManualAdd={authStore.isViewer ? undefined : openManualAdd}
      />
    {:else}
      <SmartSearchEmptyState
        {results}
        sourceStatuses={labeledSources}
        fromCache={Boolean(search.fromCache)}
        onClearCache={() => void performSearch(true)}
        onRetry={() => void performSearch(true)}
        onManualAdd={!authStore.isViewer && ui.smartSearchData?.type === 'movie'
          ? () => openManualAdd()
          : undefined}
      />
    {/if}
  </div>
</Modal>

<ReleaseDetailModal
  open={detailModal !== null}
  provider={detailModal ?? 'fshare'}
  file={detailFile}
  onClose={closeDetails}
/>

<ProviderGrabModal
  open={downloadModal !== null}
  provider={downloadModal ?? 'fshare'}
  file={downloadFile}
  manual={manualDownload}
  tmdb={downloadTmdb || tmdbMetadata()}
  onClose={closeDownload}
  onGrab={manualDownload ? undefined : grabResult}
/>

<QualityProfileForceGrabModal
  open={qualityPromptFile !== null && qualityPromptRung !== null && qualityPromptProfile !== null}
  file={qualityPromptFile}
  qualityRung={qualityPromptRung ?? ''}
  profileName={qualityPromptProfile?.name ?? 'Quality Profile'}
  busy={qualityPromptBusy}
  error={qualityPromptError}
  onCancel={closeQualityPrompt}
  onGrabOnly={() => void handleForceGrabOnly()}
  onAddAndGrab={() => void handleForceGrabAddAndGrab()}
/>

<style>
  .search-content {
    min-width: 0;
    outline: none;
  }
  .search-content:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 4px;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }
</style>
