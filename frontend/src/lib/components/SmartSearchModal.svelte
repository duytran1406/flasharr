<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { get } from '$lib/api/client';
  import { getSeasonDetails } from '$lib/services/tmdb';
  import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
  import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
  import { Modal } from '@media-set/core-ui';
  import { ui } from '$lib/stores/ui.svelte';
  import { smartGrabStore } from '$lib/stores/smartGrab';
  import { SearchStore } from '$lib/stores/search.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import { fetchSearchVerdicts } from '$lib/api/p0';
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { ReleaseVerdictDto } from '$lib/api/generated/ReleaseVerdictDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import SmartSearchHeader from './smart-search/SmartSearchHeader.svelte';
  import SmartSearchResults from './smart-search/SmartSearchResults.svelte';
  import SmartSearchEmptyState from './smart-search/SmartSearchEmptyState.svelte';
  import SmartSearchErrorState from './smart-search/SmartSearchErrorState.svelte';
  import SmartSearchProgress from './smart-search/SmartSearchProgress.svelte';
  import FshareDetailModal from './fshare/FshareDetailModal.svelte';
  import FshareAddDownloadModal from './fshare/FshareAddDownloadModal.svelte';
  import TorrentDetailModal from './torrents/TorrentDetailModal.svelte';
  import TorrentAddModal from './torrents/TorrentAddModal.svelte';
  import TorboxDetailModal from './torbox/TorboxDetailModal.svelte';
  import TorboxAddDownloadModal from './torbox/TorboxAddDownloadModal.svelte';
  import { withEpisodeTarget } from './fshare/fsharePayload';
  import {
    groupSearchRowsToLegacyResponse,
    hasSmartSearchResults,
    resultSource,
    type RawSearchResult,
    type SmartSearchResponseLike,
    type SmartSearchSeasonLike,
    type SourceFilter,
  } from './smart-search/resultUtils';

  type ProviderModal = 'fshare' | 'torrent' | 'torbox';

  // One v2 search session per modal instance; the store owns the topic feed.
  const search = new SearchStore();

  let source = $state<SourceFilter>('best');
  /** True from performSearch() invocation until the modal closes or fails. */
  let sessionActive = $state(false);
  /** Legacy-shaped response the recovery markup consumes (v2 rows adapted). */
  let results = $state<SmartSearchResponseLike | null>(null);
  let error = $state<string | null>(null);
  let seasonMetadata = $state<SmartSearchSeasonLike[]>([]);
  let metadataRequest = 0;
  /** Per-row profile & blocklist verdict overrides loaded from SQLite (`/api/searches/:id/verdicts`). */
  let profileVerdicts = $state<Record<string, ReleaseVerdictDto>>({});
  let lastVerdictKey = '';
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
      label:
        sourceLabelMap[s.source] ??
        (s.label.toLowerCase().startsWith('fshare') ? 'Fshare' : s.label),
    })),
  );

  const isSearching = $derived(
    search.starting || (sessionActive && search.state.lifecycle === 'running'),
  );
  const hasResults = $derived(Boolean(results && hasSmartSearchResults(results)));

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

  function openDownload(file: RawSearchResult) {
    manualDownload = false;
    downloadFile = file;
    downloadModal = providerModal(file);
    downloadTmdb = file?._episodeContext
      ? withEpisodeTarget(tmdbMetadata() || {}, file._episodeContext)
      : null;
  }

  function closeDownload() {
    manualDownload = false;
    downloadFile = null;
    downloadModal = null;
    downloadTmdb = null;
  }

  /** v2: grab a search result via the search session. Reports duplicate status. */
  async function grabResult(file: RawSearchResult): Promise<{ duplicate: boolean }> {
    const candidate = file?.download_ref;
    if (!candidate) throw new Error('No candidate reference for this result');
    const tmdbIdNum = Number(ui.smartSearchData?.tmdbId || 0);
    await search.grab(candidate);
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
    const tmdb = tmdbMetadata();
    if (!tmdb?.tmdb_id || !tmdb.title) {
      error = 'This result has no TMDB metadata for a managed download.';
      return;
    }
    const epNum = typeof episode?.episode_number === 'number' ? episode.episode_number : undefined;
    if (tmdb.media_type === 'tv' && (!season || !epNum)) {
      error = 'Select a specific episode before adding a Fshare URL.';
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

  function downloadCategory() {
    return ui.smartSearchData?.type === 'tv' ? 'tv' : 'movies';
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
   * Results arrive via the topic feed; a $effect below converts rows to legacy shape.
   */
  async function performSearch() {
    if (!ui.smartSearchData) return;
    sessionActive = true;
    results = null;
    error = null;
    profileVerdicts = {};
    lastVerdictKey = '';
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
    if (d.type === 'movie') {
      target = { kind: 'movie' };
    } else if (d.season != null && d.episode != null) {
      target = { kind: 'episode', season: d.season, episode: d.episode };
    } else if (d.season != null) {
      target = { kind: 'season', season: d.season };
    } else {
      target = { kind: 'season', season: 1 };
    }

    if (d.type === 'tv') {
      const number = d.season ?? 1;
      void (async () => {
        const [detail, library] = await Promise.all([
          Number.isFinite(tmdb) && tmdb > 0
            ? getSeasonDetails(tmdb, number)
            : Promise.resolve(null),
          get<LibraryListDto>('/api/library/series').catch(() => null),
        ]);
        const item = library?.items.find(
          (item) =>
            (media.tvdb !== null && item.tvdb_id === media.tvdb) ||
            (media.tmdb !== null && item.tmdb_id === media.tmdb),
        );
        const managed = item
          ? await get<SeriesDetailDto>(`/api/library/series/${item.library_id}`).catch(() => null)
          : null;
        if (requestId !== metadataRequest || !ui.smartSearchModalOpen) return;
        const managedEpisodes = managed?.episodes.filter((ep) => ep.season === number);
        // Managed searches use the library's numbering; TVDB and TMDB seasons can differ.
        const episodes = managedEpisodes?.length
          ? managedEpisodes.map((ep) => ({
              episode_number: ep.episode,
              name: ep.title,
              overview: ep.overview,
              still_path: null,
              air_date: null,
            }))
          : detail?.episodes;
        if (episodes?.length)
          seasonMetadata = [
            {
              season: number,
              episode_count: episodes.length,
              episode_metadata_known: true,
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
    }
    await search.start(media, target);
  }

  // Refresh per-row verdicts against the user's SQLite Quality Profile (incl. synced TRaSH Custom
  // Formats) & Blocklist whenever rows arrive, streaming Debrid cache hits update, or the search finishes.
  $effect(() => {
    const sessionId = search.session?.id;
    const rowCount = search.state.rows.length;
    const cachedCount = search.state.rows.filter((r) => r.cache.kind === 'cached').length;
    const lifecycle = search.state.lifecycle;
    const libKind = ui.smartSearchData?.type === 'tv' ? 'sonarr' : 'radarr';
    if (!sessionId || rowCount === 0) return;
    const key = `${sessionId}:${rowCount}:${cachedCount}:${lifecycle}:${libKind}`;
    if (key === lastVerdictKey) return;
    lastVerdictKey = key;
    fetchSearchVerdicts(sessionId, { library: libKind })
      .then((entries) => {
        if (search.session?.id !== sessionId) return;
        const next: Record<string, ReleaseVerdictDto> = {};
        for (const entry of entries) {
          next[entry.row_id] = entry.verdict;
        }
        profileVerdicts = next;
      })
      .catch(() => {});
  });

  // Drive `error` / `results` off the v2 SearchStore state.
  $effect(() => {
    const st = search.state;
    const err = search.error;
    const starting = search.starting;
    const overrides = profileVerdicts;
    const labels = sourceLabelMap;
    if (starting) return;
    if (err) {
      error = err;
      results = null;
      sessionActive = false;
      return;
    }
    error = null;
    if (st.rows.length === 0 && st.lifecycle === 'running') {
      results = null;
      return;
    }
    const enrichedRows = st.rows.map((row) =>
      overrides[row.id] ? { ...row, verdict: overrides[row.id] } : row,
    );
    const activeMediaType = ui.smartSearchData?.type === 'tv' ? 'tv' : 'movie';
    results = groupSearchRowsToLegacyResponse(
      enrichedRows,
      labels,
      activeMediaType === 'tv' ? seasonMetadata : [],
      activeMediaType,
    );
  });

  let expandedEpisodes = $state<Record<string, boolean>>({});
  function toggleEpisode(key: string) {
    expandedEpisodes[key] = !expandedEpisodes[key];
  }

  let handedOffToSmartGrab = false;

  /** Hand the results over to the Smart Grab planner. */
  async function openSmartGrab() {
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
    };
    handedOffToSmartGrab = true;
    ui.closeSmartSearch();
    await tick();
    smartGrabStore.open(data);
  }

  $effect(() => {
    const isOpen = ui.smartSearchModalOpen;
    untrack(() => {
      if (isOpen) {
        handedOffToSmartGrab = false;
        source = 'all';
        void performSearch();
      } else {
        sessionActive = false;
        closeDetails();
        closeDownload();
        if (!handedOffToSmartGrab) {
          void search.close();
        }
      }
    });
  });
</script>

<Modal
  open={ui.smartSearchModalOpen}
  onClose={() => ui.closeSmartSearch()}
  maxWidth="900px"
  accent="var(--cui-primary)"
  ariaLabel="Smart Search"
>
  {#snippet header()}
    <SmartSearchHeader
      loading={isSearching}
      title={ui.smartSearchData?.title || 'Results'}
      year={ui.smartSearchData?.year}
      canSmartGrab={ui.smartSearchData?.type === 'tv' &&
        (results?.seasons?.length ?? 0) > 0 &&
        !isSearching}
      onClose={() => ui.closeSmartSearch()}
      onSmartGrab={openSmartGrab}
    />
  {/snippet}

  {#if error}
    <SmartSearchErrorState {error} onRetry={performSearch} />
  {:else if isSearching && !hasResults}
    <SmartSearchProgress sources={labeledSources} onCancel={() => ui.closeSmartSearch()} />
  {:else if results && (hasResults || (!isSearching && (results.seasons?.length ?? 0) > 0))}
    {#if isSearching}
      <SmartSearchProgress sources={labeledSources} compact />
    {/if}
    <SmartSearchResults
      {results}
      {existingDownloads}
      {expandedEpisodes}
      {source}
      mediaType={ui.smartSearchData?.type === 'tv' ? 'tv' : 'movie'}
      targetSeason={ui.smartSearchData?.type === 'tv' ? (ui.smartSearchData?.season ?? 1) : null}
      onSelectSource={(next) => (source = next)}
      onToggleEpisode={toggleEpisode}
      onDownload={(file) => openDownload(file)}
      onDetails={openDetails}
      onManualAdd={openManualAdd}
    />
  {:else}
    <SmartSearchEmptyState {results} sourceStatuses={labeledSources} />
  {/if}
</Modal>
{#if isSearching}
  <span class="sr-only" aria-live="polite">Searching</span>
{/if}

<FshareDetailModal file={detailFile} open={detailModal === 'fshare'} onClose={closeDetails} />
<TorrentDetailModal file={detailFile} open={detailModal === 'torrent'} onClose={closeDetails} />
<TorboxDetailModal file={detailFile} open={detailModal === 'torbox'} onClose={closeDetails} />

<FshareAddDownloadModal
  file={downloadFile}
  open={downloadModal === 'fshare'}
  onClose={closeDownload}
  tmdb={downloadTmdb || tmdbMetadata()}
  category={downloadCategory()}
  manual={manualDownload}
  ongrab={manualDownload ? undefined : grabResult}
/>
<TorrentAddModal
  file={downloadFile}
  open={downloadModal === 'torrent'}
  onClose={closeDownload}
  tmdb={downloadTmdb || tmdbMetadata()}
  category={downloadCategory()}
  ongrab={manualDownload ? undefined : grabResult}
/>
<TorboxAddDownloadModal
  file={downloadFile}
  open={downloadModal === 'torbox'}
  onClose={closeDownload}
  tmdb={downloadTmdb || tmdbMetadata()}
  category={downloadCategory()}
  ongrab={manualDownload ? undefined : grabResult}
/>

<style>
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
</style>
