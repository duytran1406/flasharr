<script lang="ts">
  import { tick } from "svelte";
  import { Modal } from "@media-set/core-ui";
  import { ui } from "$lib/stores/ui.svelte";
  import { smartGrabStore } from "$lib/stores/smartGrab";
  import { SearchStore } from "$lib/stores/search.svelte";
  import type { MediaRefDto } from "$lib/api/generated/MediaRefDto";
  import type { TargetDto } from "$lib/api/generated/TargetDto";
  import SmartSearchHeader from "./smart-search/SmartSearchHeader.svelte";
  import SmartSearchResults from "./smart-search/SmartSearchResults.svelte";
  import SmartSearchEmptyState from "./smart-search/SmartSearchEmptyState.svelte";
  import SmartSearchErrorState from "./smart-search/SmartSearchErrorState.svelte";
  import FshareDetailModal from "./fshare/FshareDetailModal.svelte";
  import FshareAddDownloadModal from "./fshare/FshareAddDownloadModal.svelte";
  import TorrentDetailModal from "./torrents/TorrentDetailModal.svelte";
  import TorrentAddModal from "./torrents/TorrentAddModal.svelte";
  import TorboxDetailModal from "./torbox/TorboxDetailModal.svelte";
  import TorboxAddDownloadModal from "./torbox/TorboxAddDownloadModal.svelte";
  import { withEpisodeTarget } from "./fshare/fsharePayload";
  import {
    groupSearchRowsToLegacyResponse,
    hasSmartSearchResults,
    resultSource,
    type RawSearchResult,
    type SourceFilter,
  } from "./smart-search/resultUtils";

  type ProviderModal = "fshare" | "torrent" | "torbox";

  // One v2 search session per modal instance; the store owns the topic feed.
  const search = new SearchStore();

  let source = $state<SourceFilter>("best");
  /** Legacy-shaped response the recovery markup consumes (v2 rows adapted). */
  let results = $state<{
    seasons: unknown[];
    groups: Array<{ files: RawSearchResult[] }>;
    total_found: number;
    seasonPlan?: unknown;
  } | null>(null);
  let error = $state<string | null>(null);
  /** Episode keys ("S01E02") that already have a Flasharr download. */
  let existingDownloads = $state<Set<string>>(new Set());

  // "Details" modal
  let detailFile = $state<RawSearchResult | null>(null);
  let detailModal = $state<ProviderModal | null>(null);
  // "Get" (queue download) modal
  let downloadFile = $state<RawSearchResult | null>(null);
  let downloadModal = $state<ProviderModal | null>(null);
  let downloadTmdb = $state<Record<string, unknown> | null>(null);

  function providerModal(file: RawSearchResult): ProviderModal {
    const kind = resultSource(file);
    return (kind === "debrid" ? "torbox" : kind) as ProviderModal;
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
    downloadFile = file;
    downloadModal = providerModal(file);
    downloadTmdb = file?._episodeContext
      ? withEpisodeTarget(tmdbMetadata() || {}, file._episodeContext)
      : null;
  }

  function closeDownload() {
    downloadFile = null;
    downloadModal = null;
    downloadTmdb = null;
  }

  /** v2: grab a search result via the search session. Reports duplicate status. */
  async function grabResult(file: RawSearchResult): Promise<{ duplicate: boolean }> {
    const candidate = file?.download_ref;
    if (!candidate) throw new Error("No candidate reference for this result");
    await search.grab(candidate);
    const status = search.grabbed[candidate];
    if (status === "error") throw new Error("Failed to grab result");
    return { duplicate: status === "duplicate" };
  }

  /** "Add Fshare URL": queue a pasted Fshare link for this title (TV needs a concrete episode). */
  function openManualAdd(season?: number, episode?: { episode_number?: number; name?: string }) {
    const tmdb = tmdbMetadata();
    if (!tmdb?.tmdb_id || !tmdb.title) {
      error = "This result has no TMDB metadata for a managed download.";
      return;
    }
    if (tmdb.media_type === "tv" && (!season || !episode?.episode_number)) {
      error = "Select a specific episode before adding a Fshare URL.";
      return;
    }
    downloadTmdb = {
      ...tmdb,
      ...(season ? { season } : {}),
      ...(episode ? { episode: episode.episode_number } : {}),
    };
    downloadFile = { name: episode?.name || tmdb.title };
    downloadModal = "fshare";
  }

  function downloadCategory() {
    return ui.smartSearchData?.type === "tv" ? "tv" : "movies";
  }

  function tmdbMetadata() {
    if (!ui.smartSearchData) return;
    return {
      tmdb_id: parseInt(ui.smartSearchData.tmdbId || "") || undefined,
      tvdb_id: parseInt(ui.smartSearchData.tvdbId || "") || undefined,
      media_type: ui.smartSearchData.type,
      title: ui.smartSearchData.title,
      year: ui.smartSearchData.year?.toString(),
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
    results = null;
    error = null;
    source = "all";
    existingDownloads = new Set();
    // v2 existingDownloads: stubbed empty. M9-10c will query
    // GET /api/acquisitions?q=<title> and map to episode keys.

    const d = ui.smartSearchData;
    const tmdb = d.tmdbId ? Number(d.tmdbId) : null;
    const tvdb = d.tvdbId ? Number(d.tvdbId) : null;
    const year = d.year != null ? Number(String(d.year)) : null;
    const media: MediaRefDto = {
      type: d.type === "movie" ? "movie" : "series",
      tmdb: Number.isFinite(tmdb) ? tmdb : null,
      tvdb: Number.isFinite(tvdb) ? tvdb : null,
      imdb: null,
      title: d.title,
      year: Number.isFinite(year) ? year : null,
    };
    let target: TargetDto;
    if (d.type === "movie") {
      target = { kind: "movie" };
    } else if (d.season != null && d.episode != null) {
      target = { kind: "episode", season: d.season, episode: d.episode };
    } else if (d.season != null) {
      target = { kind: "season", season: d.season };
    } else {
      target = { kind: "movie" };
    }

    await search.start(media, target);
  }

  // Drive `error` / `results` off the v2 SearchStore state.
  $effect(() => {
    const st = search.state;
    const err = search.error;
    const starting = search.starting;
    if (starting) return;
    if (err) {
      error = err;
      results = null;
      return;
    }
    error = null;
    // v2 gives flat rows; the adapter returns a movie-shaped response.
    // The recovery TV episode groups will not render (v2 does not expose
    // per-episode grouping yet); Smart Grab still works via the flat list.
    results = groupSearchRowsToLegacyResponse(st.rows);
  });

  let expandedGroups = $state<Record<string, boolean>>({});
  function toggleGroup(key: string) {
    expandedGroups[key] = !expandedGroups[key];
  }

  let expandedEpisodes = $state<Record<string, boolean>>({});
  function toggleEpisode(key: string) {
    expandedEpisodes[key] = !expandedEpisodes[key];
  }

  /** Hand the results over to the Smart Grab planner. */
  async function openSmartGrab() {
    // v2 does not expose season groups; pass empty seasons so the planner
    // shows an empty plan (Smart Grab via recovery path is degraded until
    // M9-10c lands the acquisitions-based grab).
    const data = {
      tmdbId: ui.smartSearchData?.tmdbId || "",
      tvdbId: ui.smartSearchData?.tvdbId ?? null,
      type: "tv" as const,
      title: ui.smartSearchData?.title || "",
      year: ui.smartSearchData?.year,
      seasons: [],
      targetSeason: ui.smartSearchData?.season,
      existingDownloads,
    };
    ui.closeSmartSearch();
    await tick();
    smartGrabStore.open(data);
  }

  $effect(() => {
    if (ui.smartSearchModalOpen) {
      source = "all";
      void performSearch();
    } else {
      closeDetails();
      closeDownload();
      void search.close();
    }
  });
</script>

<Modal
  open={ui.smartSearchModalOpen}
  onClose={() => ui.closeSmartSearch()}
  maxWidth="900px"
  accent="var(--color-primary, #00f3ff)"
  ariaLabel="Smart Search"
>
  {#snippet header()}
    <SmartSearchHeader
      loading={search.starting}
      title={ui.smartSearchData?.title || "Results"}
      year={ui.smartSearchData?.year}
      canSmartGrab={((results?.seasons?.length ?? 0) > 0 || !!results?.seasonPlan) && !search.starting}
      onClose={() => ui.closeSmartSearch()}
      onSmartGrab={openSmartGrab}
    />
  {/snippet}

  {#if search.starting && !results}
    <div class="loading-state" role="status" aria-live="polite">
      <div class="loading-spinner"></div>
      <p>Scanning indexes for high-quality releases...</p>
    </div>
  {:else if error}
    <SmartSearchErrorState {error} onRetry={performSearch} />
  {:else if results && hasSmartSearchResults(results)}
    <SmartSearchResults
      {results}
      {existingDownloads}
      {expandedGroups}
      {expandedEpisodes}
      {source}
      targetSeason={ui.smartSearchData?.season}
      onSelectSource={(next) => (source = next)}
      onToggleGroup={toggleGroup}
      onToggleEpisode={toggleEpisode}
      onDownload={(file) => openDownload(file)}
      onDetails={openDetails}
      onManualAdd={openManualAdd}
    />
  {:else}
    <SmartSearchEmptyState {results} />
  {/if}
</Modal>
{#if search.starting}
  <span class="sr-only" aria-live="polite">Searching</span>
{/if}

<FshareDetailModal file={detailFile} open={detailModal === "fshare"} onClose={closeDetails} />
<TorrentDetailModal file={detailFile} open={detailModal === "torrent"} onClose={closeDetails} />
<TorboxDetailModal file={detailFile} open={detailModal === "torbox"} onClose={closeDetails} />

<FshareAddDownloadModal
  file={downloadFile}
  open={downloadModal === "fshare"}
  onClose={closeDownload}
  tmdb={downloadTmdb || tmdbMetadata()}
  category={downloadCategory()}
  manual={downloadTmdb !== null}
  ongrab={downloadTmdb ? grabResult : undefined}
/>
<TorrentAddModal
  file={downloadFile}
  open={downloadModal === "torrent"}
  onClose={closeDownload}
  tmdb={downloadTmdb || tmdbMetadata()}
  category={downloadCategory()}
  ongrab={downloadTmdb ? grabResult : undefined}
/>
<TorboxAddDownloadModal
  file={downloadFile}
  open={downloadModal === "torbox"}
  onClose={closeDownload}
  tmdb={downloadTmdb || tmdbMetadata()}
  category={downloadCategory()}
  ongrab={downloadTmdb ? grabResult : undefined}
/>

<style>
  .loading-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 300px;
    gap: 1rem;
    color: #ffffff80;
  }

  .loading-spinner {
    width: 32px;
    height: 32px;
    border: 3px solid rgba(0,243,255,.1);
    border-top-color: var(--color-primary);
    border-radius: 50%;
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion:reduce) {
    .loading-spinner {
      animation: none;
      border-top-color: #00f3ff66;
    }
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0,0,0,0);
    white-space: nowrap;
    border: 0;
  }
</style>
