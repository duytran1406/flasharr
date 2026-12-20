<script lang="ts">
  import { tick, untrack } from 'svelte';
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
  import OrbitSearchSpinner from './smart-search/OrbitSearchSpinner.svelte';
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
  const answeredCount = $derived(labeledSources.filter((s) => s.state !== 'searching').length);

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

    await search.start(media, target);
  }

  // Refresh per-row verdicts against the user's SQLite Quality Profile (incl. synced TRaSH Custom
  // Formats) & Blocklist whenever rows arrive or the search session finishes.
  $effect(() => {
    const sessionId = search.session?.id;
    const rowCount = search.state.rows.length;
    const lifecycle = search.state.lifecycle;
    const libKind = ui.smartSearchData?.type === 'tv' ? 'sonarr' : 'radarr';
    if (!sessionId || rowCount === 0) return;
    const key = `${sessionId}:${rowCount}:${lifecycle}:${libKind}`;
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
    results = groupSearchRowsToLegacyResponse(enrichedRows, labels);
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
      targetSeason: ui.smartSearchData?.season,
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
      canSmartGrab={((results?.seasons?.length ?? 0) > 0 || !!results?.seasonPlan) && !isSearching}
      onClose={() => ui.closeSmartSearch()}
      onSmartGrab={openSmartGrab}
    />
  {/snippet}

  {#if error}
    <SmartSearchErrorState {error} onRetry={performSearch} />
  {:else if isSearching && !hasResults}
    <div class="loading-wrap">
      <OrbitSearchSpinner
        sources={labeledSources}
        done={false}
        onCancel={() => ui.closeSmartSearch()}
      />
    </div>
  {:else if results && hasResults}
    {#if isSearching}
      <div class="streaming-banner" role="status" aria-live="polite">
        <span class="mini-orbit" aria-hidden="true"></span>
        <span class="streaming-text">
          Scanning sources ({answeredCount}/{labeledSources.length})…
        </span>
        <div class="streaming-pills">
          {#each labeledSources as src (src.source)}
            <span
              class="stream-pill"
              class:searching={src.state === 'searching'}
              class:done={src.state === 'done'}
              class:failed={src.state === 'failed' || src.state === 'timed_out'}
            >
              {src.label}{src.state === 'done' ? ` · ${src.count ?? 0}` : ''}
            </span>
          {/each}
        </div>
      </div>
    {/if}
    <SmartSearchResults
      {results}
      {existingDownloads}
      {expandedEpisodes}
      {source}
      targetSeason={ui.smartSearchData?.season}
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
  .loading-wrap {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 360px;
    padding: var(--cui-space-md);
  }

  .streaming-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
    margin-bottom: var(--cui-space-md);
    padding: 8px 12px;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    font-variant-numeric: tabular-nums;
  }

  .mini-orbit {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--cui-primary) 25%, transparent);
    border-top-color: var(--cui-primary);
    border-right-color: var(--cui-secondary);
    animation: mini-orbit-spin 0.9s linear infinite;
    flex-shrink: 0;
  }

  .streaming-text {
    font-weight: 700;
    color: var(--cui-primary);
  }

  .streaming-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-left: auto;
  }

  .stream-pill {
    padding: 2px 8px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    font-size: 0.64rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
  }

  .stream-pill.searching {
    border-color: color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    color: var(--cui-primary);
  }

  .stream-pill.done {
    border-color: color-mix(in srgb, var(--cui-secondary) 38%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .stream-pill.failed {
    border-color: color-mix(in srgb, var(--cui-danger) 38%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  @keyframes mini-orbit-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .mini-orbit {
      animation: none;
    }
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
</style>
