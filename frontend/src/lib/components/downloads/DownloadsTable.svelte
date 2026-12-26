<script lang="ts">
  import { Badge, CuiTableCell, downloadStatusBadge, sourceBadge } from '@media-set/core-ui';
  import {
    ArrowUpDown,
    Check,
    ChevronDown,
    ChevronUp,
    Folder,
    Inbox,
    Tv,
  } from 'lucide-svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import {
    downloadStore,
    formatBytes,
    formatSpeed,
    formatETA,
    type DownloadTask,
    type StatusCounts,
  } from '$lib/stores/downloads.svelte';
  import type { BatchSubItem, SeasonSubGroup } from './batchHierarchy';
  import DownloadsTableLeafRow from './DownloadsTableLeafRow.svelte';
  import LucianPagination from '$lib/components/ui/LucianPagination.svelte';
  import {
    DOWNLOAD_PAGE_SIZE_DEFAULT,
    DOWNLOAD_PAGE_SIZE_OPTIONS,
    downloadRowStatusColor,
    formatAddedDate,
    getBatchStatus,
    type BatchGroup,
    type DisplayRow,
    type SortColumn,
    type SortDirection,
    type SourceCounts,
    type SourceFilter,
    type StatusFilter,
  } from './downloadsHelpers';
  import {
    loadSeriesSeasonPosters,
    resolveBatchPosterUrl,
    resolveBatchSeriesTmdbId,
    resolveDownloadPosterUrl,
    type MediaPosterIndex,
    type SeriesSeasonPosterMap,
  } from '$lib/utils/mediaPosterLookup';

  interface Props {
    displayRows: DisplayRow[];
    posterIndex?: MediaPosterIndex | null;
    visibleColumns: Set<string>;
    expandedBatches: Set<string>;
    selectedRowId: string | null;
    selectedTaskIds?: Set<string>;
    justCompletedIds: Set<string>;
    statusFilter: StatusFilter;
    sourceFilter?: SourceFilter;
    searchQuery: string;
    filterCounts?: StatusCounts;
    sourceCounts?: SourceCounts;
    loading: boolean;
    error?: string | null;
    currentPage: number;
    totalPages: number;
    totalItems?: number;
    pageSize?: number;
    sortBy?: SortColumn;
    sortDir?: SortDirection;
    onSort: (column: SortColumn) => void;
    onSourceFilter: (source: SourceFilter) => void;
    onStatusFilter?: (status: string) => void;
    onRowSelect: (id: string) => void;
    onClearStatus?: () => void;
    onClearSearch?: () => void;
    onPage: (page: number) => void;
    onPageSizeChange?: (size: number) => void;
    onToggleBatch: (batchId: string) => void;
    onToggleTaskSelect?: (taskIds: string[]) => void;
    onShowTaskDetails?: (task: DownloadTask) => void;
    onEvaluateTask?: (task: DownloadTask) => void;
    onRetryFileImport?: (taskId: string, name: string) => void;
    onBatchContextMenu: (e: MouseEvent, group: BatchGroup) => void;
    onDownloadContextMenu: (e: MouseEvent, id: string, subItem?: BatchSubItem) => void;
  }

  let {
    displayRows,
    posterIndex = null,
    visibleColumns,
    expandedBatches,
    selectedRowId,
    selectedTaskIds = new Set<string>(),
    justCompletedIds,
    statusFilter,
    sourceFilter = 'ALL',
    searchQuery,
    filterCounts,
    sourceCounts,
    loading,
    error = null,
    currentPage,
    totalPages,
    totalItems,
    pageSize,
    sortBy,
    sortDir,
    onSort,
    onSourceFilter,
    onStatusFilter,
    onRowSelect,
    onClearStatus,
    onClearSearch,
    onPage,
    onPageSizeChange,
    onToggleBatch,
    onToggleTaskSelect,
    onShowTaskDetails,
    onEvaluateTask,
    onRetryFileImport,
    onBatchContextMenu,
    onDownloadContextMenu,
  }: Props = $props();

  let isSourceDropdownOpen = $state(false);
  let isStatusDropdownOpen = $state(false);

  /** Seasons default expanded when their parent series batch is expanded. */
  let collapsedSeasons = new SvelteSet<string>();
  let failedPosters = new SvelteSet<string>();
  let seasonPostersByTmdb = new SvelteMap<number, SeriesSeasonPosterMap>();
  // Intentionally non-reactive so recording in-flight IDs does not re-trigger the effect.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  const requestedSeriesPosters = new Set<number>();

  $effect(() => {
    if (typeof window === 'undefined') return;
    for (const row of displayRows) {
      if (row.kind !== 'batch' || row.group.hierarchyKind !== 'series') continue;
      const tmdbId = resolveBatchSeriesTmdbId(posterIndex, row.group);
      if (tmdbId === null || requestedSeriesPosters.has(tmdbId)) continue;
      requestedSeriesPosters.add(tmdbId);
      void loadSeriesSeasonPosters(tmdbId).then((map) => {
        if (map) seasonPostersByTmdb.set(tmdbId, map);
      });
    }
  });

  function isSeasonExpanded(seasonKey: string): boolean {
    return !collapsedSeasons.has(seasonKey);
  }

  function toggleSeason(seasonKey: string) {
    if (collapsedSeasons.has(seasonKey)) collapsedSeasons.delete(seasonKey);
    else collapsedSeasons.add(seasonKey);
  }

  function seasonToBatchGroup(series: BatchGroup, season: SeasonSubGroup): BatchGroup {
    return {
      batchId: season.key,
      batchName: `${series.batchName} · ${season.label}`,
      hierarchyKind: 'series',
      downloads: season.downloads,
      itemSummaryLabel: `${season.episodes.length} ${season.episodes.length === 1 ? 'episode' : 'episodes'}`,
      totalItems: season.totalItems,
      totalSize: season.totalSize,
      downloaded: season.downloaded,
      progress: season.progress,
      speed: season.speed,
      source: season.source,
      activeCount: season.activeCount,
      completedCount: season.completedCount,
      failedCount: season.failedCount,
      pausedCount: season.pausedCount,
      queuedCount: season.queuedCount,
      createdAt: season.createdAt,
    };
  }

  function fallbackSubItems(group: BatchGroup): BatchSubItem[] {
    if (group.subItems && group.subItems.length > 0) return group.subItems;
    return group.downloads.map((task) => ({
      key: task.id,
      label: task.tmdb_title || task.filename,
      sublabel: task.tmdb_title && task.tmdb_title !== task.filename ? task.filename : null,
      task,
      size: task.size || 0,
    }));
  }

  let activeSortBy = $derived(sortBy ?? (downloadStore.pagination.sortBy as SortColumn));
  let activeSortDir = $derived(sortDir ?? downloadStore.pagination.sortDir);

  function getAriaSort(column: SortColumn): 'ascending' | 'descending' | 'none' {
    if (activeSortBy !== column) return 'none';
    return activeSortDir === 'asc' ? 'ascending' : 'descending';
  }

  let effectiveLimit = $derived(
    pageSize ?? (downloadStore.pagination.limit || DOWNLOAD_PAGE_SIZE_DEFAULT),
  );
  let effectiveTotal = $derived(totalItems ?? displayRows.length);
  let tableSlots = $derived(
    effectiveTotal === 0
      ? 0
      : totalPages > 1
        ? effectiveLimit
        : Math.min(effectiveLimit, effectiveTotal),
  );

  let paginationInfo = $derived.by(() => {
    const total = effectiveTotal;
    if (total === 0) return 'Showing 0 media records';
    const limit = effectiveLimit;
    const start = (currentPage - 1) * limit + 1;
    const end = Math.min(currentPage * limit, total);
    return `Showing ${start}–${end} of ${total} media records`;
  });

  function statusCount(status: string): number {
    const counts = filterCounts ?? downloadStore.statusCounts;
    const map: Record<string, number> = {
      ALL: counts.all,
      DOWNLOADING: counts.downloading,
      QUEUED: counts.queued,
      PAUSED: counts.paused,
      COMPLETED: counts.completed,
      FAILED: counts.failed,
      CANCELLED: counts.cancelled,
    };
    return map[status] ?? 0;
  }

  const SOURCE_OPTIONS: SourceFilter[] = ['ALL', 'fshare', 'torrent', 'torbox'];
  const STATUS_OPTIONS = [
    'ALL',
    'DOWNLOADING',
    'QUEUED',
    'PAUSED',
    'COMPLETED',
    'FAILED',
    'CANCELLED',
  ] as const;

  function sourceCount(source: SourceFilter): number {
    const sc = sourceCounts ?? { all: 0, fshare: 0, torrent: 0, torbox: 0 };
    if (source === 'ALL') return sc.all;
    return sc[source as keyof SourceCounts] ?? 0;
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      isSourceDropdownOpen = false;
      isStatusDropdownOpen = false;
    }
  }}
/>

{#snippet sortIcon(column: SortColumn)}
  <span class="sort-icon" class:active={activeSortBy === column} aria-hidden="true">
    {#if activeSortBy !== column}
      <ArrowUpDown size={14} />
    {:else if activeSortDir === 'asc'}
      <ChevronUp size={14} />
    {:else}
      <ChevronDown size={14} />
    {/if}
  </span>
{/snippet}

<div
  class="table-wrapper"
  style={tableSlots > 0 ? `--cui-table-slots: ${tableSlots};` : undefined}
>
  <table
    class="data-table"
    class:hide-source={!visibleColumns.has('Source')}
    class:hide-status={!visibleColumns.has('Status')}
    class:hide-size={!visibleColumns.has('Size')}
    class:hide-progress={!visibleColumns.has('Progress')}
    class:hide-speed={!visibleColumns.has('Speed')}
    class:hide-eta={!visibleColumns.has('ETA')}
    class:hide-added={!visibleColumns.has('Date added')}
    aria-label="Unified media download queue"
  >
    <thead>
      <tr>
        <th style="width:29%;" aria-sort={getAriaSort('filename')}>
          <button type="button" class="sort-button" onclick={() => onSort('filename')}>
            <span class="th-label">Media / File</span>
            {@render sortIcon('filename')}
          </button>
        </th>
        <th style="width:12%;" class="status-filter-th" aria-label="Source">
          <div class="th-content status-filter-header">
            <div class="status-dropdown-wrapper">
              <button
                type="button"
                class="status-dropdown-trigger source-dropdown-trigger"
                class:open={isSourceDropdownOpen}
                aria-label="Filter downloads by source"
                aria-haspopup="menu"
                aria-expanded={isSourceDropdownOpen}
                onclick={(e) => {
                  e.stopPropagation();
                  isStatusDropdownOpen = false;
                  isSourceDropdownOpen = !isSourceDropdownOpen;
                }}
              >
                <span class="filter-label">Source</span>
                {#if sourceFilter === 'ALL'}
                  <Badge tone="neutral" size="xs" text="All" />
                {:else}
                  {@const sfBadge = sourceBadge(sourceFilter)}
                  <Badge tone={sfBadge.tone} size="xs" text={sfBadge.label} />
                {/if}
                <span class="dropdown-count">({sourceCount(sourceFilter)})</span>
                <span class="dropdown-arrow" class:open={isSourceDropdownOpen}>
                  <ChevronDown size={14} aria-hidden="true" />
                </span>
              </button>
              {#if isSourceDropdownOpen}
                <button
                  type="button"
                  class="dropdown-backdrop"
                  aria-label="Close source filter"
                  onclick={() => (isSourceDropdownOpen = false)}
                ></button>
                <div class="status-dropdown-menu" role="menu" aria-label="Source filter">
                  {#each SOURCE_OPTIONS as source (source)}
                    <button
                      type="button"
                      role="menuitem"
                      class="status-option"
                      class:selected={sourceFilter === source}
                      onclick={() => {
                        onSourceFilter(source);
                        isSourceDropdownOpen = false;
                      }}
                    >
                      {#if source === 'ALL'}
                        <Badge tone="neutral" size="xs" text="All" />
                      {:else}
                        {@const optBadge = sourceBadge(source)}
                        <Badge tone={optBadge.tone} size="xs" text={optBadge.label} />
                      {/if}
                      <span class="count">({sourceCount(source)})</span>
                      {#if sourceFilter === source}
                        <span class="check-icon"><Check size={14} aria-hidden="true" /></span>
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        </th>
        <th style="width:13%;" class="status-filter-th" aria-label="Status">
          <div class="th-content status-filter-header">
            <div class="status-dropdown-wrapper">
              <button
                type="button"
                class="status-dropdown-trigger"
                class:open={isStatusDropdownOpen}
                aria-label="Filter downloads by status"
                aria-haspopup="menu"
                aria-expanded={isStatusDropdownOpen}
                onclick={(e) => {
                  e.stopPropagation();
                  isSourceDropdownOpen = false;
                  isStatusDropdownOpen = !isStatusDropdownOpen;
                }}
              >
                <span class="filter-label">Status</span>
                {#if statusFilter === 'ALL'}
                  <Badge tone="neutral" size="xs" text="All" />
                {:else}
                  {@const stFilterBadge = downloadStatusBadge(statusFilter)}
                  <Badge
                    tone={stFilterBadge.tone}
                    dot={stFilterBadge.dot}
                    size="xs"
                    text={stFilterBadge.label}
                  />
                {/if}
                <span class="dropdown-count">({statusCount(statusFilter)})</span>
                <span class="dropdown-arrow" class:open={isStatusDropdownOpen}>
                  <ChevronDown size={14} aria-hidden="true" />
                </span>
              </button>
              {#if isStatusDropdownOpen}
                <button
                  type="button"
                  class="dropdown-backdrop"
                  aria-label="Close status filter"
                  onclick={() => (isStatusDropdownOpen = false)}
                ></button>
                <div class="status-dropdown-menu" role="menu" aria-label="Status filter">
                  {#each STATUS_OPTIONS as status (status)}
                    <button
                      type="button"
                      role="menuitemradio"
                      class="status-option"
                      class:selected={statusFilter === status}
                      aria-checked={statusFilter === status}
                      onclick={() => {
                        onStatusFilter?.(status);
                        isStatusDropdownOpen = false;
                      }}
                    >
                      {#if status === 'ALL'}
                        <Badge tone="neutral" size="xs" text="All" />
                      {:else}
                        {@const optSt = downloadStatusBadge(status)}
                        <Badge tone={optSt.tone} dot={optSt.dot} size="xs" text={optSt.label} />
                      {/if}
                      <span class="count">({statusCount(status)})</span>
                      {#if statusFilter === status}
                        <span class="check-icon"><Check size={14} aria-hidden="true" /></span>
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        </th>
        <th style="width:8.5%;" class="num-th" aria-sort={getAriaSort('size')}>
          <button type="button" class="sort-button sort-button--num" onclick={() => onSort('size')}>
            <span class="th-label">Size</span>
            {@render sortIcon('size')}
          </button>
        </th>
        <th style="width:13.5%;" aria-sort={getAriaSort('progress')}>
          <button type="button" class="sort-button" onclick={() => onSort('progress')}>
            <span class="th-label">Progress</span>
            {@render sortIcon('progress')}
          </button>
        </th>
        <th style="width:8.5%;" class="num-th">
          <div class="th-content th-content--num"><span class="th-label">Speed</span></div>
        </th>
        <th style="width:6.5%;" class="num-th">
          <div class="th-content th-content--num"><span class="th-label">ETA</span></div>
        </th>
        <th style="width:9%;" aria-sort={getAriaSort('added')}>
          <button type="button" class="sort-button" onclick={() => onSort('added')}>
            <span class="th-label">Added</span>
            {@render sortIcon('added')}
          </button>
        </th>
      </tr>
    </thead>
    <tbody>
      {#if loading && displayRows.length === 0}
        {#each [1, 2, 3, 4, 5] as idx (idx)}
          <tr class="skeleton-row">
            <td class="filename-cell"><div class="skeleton-box" style="width:65%;"></div></td>
            <td><div class="skeleton-box" style="width:55px;"></div></td>
            <td><div class="skeleton-box" style="width:70px;"></div></td>
            <td class="size-cell"><div class="skeleton-box" style="width:80px;"></div></td>
            <td><div class="skeleton-box progress-skeleton" style="width:100%;"></div></td>
            <td class="speed-cell"><div class="skeleton-box" style="width:70px;"></div></td>
            <td class="eta-cell"><div class="skeleton-box" style="width:60px;"></div></td>
            <td class="date-cell"><div class="skeleton-box" style="width:100px;"></div></td>
          </tr>
        {/each}
      {:else if displayRows.length === 0 && !error}
        <tr>
          <td colspan="8" class="table-empty-cell">
            <div class="empty-state-inline" role="status" aria-live="polite">
              <Inbox size={18} aria-hidden="true" />
              <span>
                {#if statusFilter !== 'ALL'}
                  No {statusFilter.toLowerCase()} downloads.
                  <button type="button" class="inline-link" onclick={onClearStatus}>
                    Show all
                  </button>
                {:else if searchQuery}
                  No results for "{searchQuery}".
                  <button type="button" class="inline-link" onclick={onClearSearch}>
                    Clear search
                  </button>
                {:else if sourceFilter !== 'ALL'}
                  No downloads from this source.
                  <button type="button" class="inline-link" onclick={() => onSourceFilter('ALL')}>
                    Show all sources
                  </button>
                {:else}
                  Queue empty. Add from Search or Discover; torrent-backed tasks appear here too.
                {/if}
              </span>
            </div>
          </td>
        </tr>
      {:else}
        {#each displayRows as row (row.id)}
          {#if row.kind === 'batch'}
            {@const group = row.group}
            {@const batchStatus = getBatchStatus(group)}
            {@const expanded = expandedBatches.has(group.batchId)}
            {@const batchPoster = resolveBatchPosterUrl(posterIndex, group)}
            {@const seriesTmdbId =
              group.hierarchyKind === 'series'
                ? resolveBatchSeriesTmdbId(posterIndex, group)
                : null}
            {@const seriesPosterMap =
              seriesTmdbId !== null ? seasonPostersByTmdb.get(seriesTmdbId) : undefined}
            {@const titlePoster = seriesPosterMap?.seriesPoster ?? batchPoster}
            <CuiTableCell
              class={`batch-header-row${expanded ? ' batch-expanded' : ''}`}
              dataBatchId={group.batchId}
              statusColor={downloadRowStatusColor(batchStatus.state)}
              statusLabel={batchStatus.state}
              collapsible={true}
              showExpandButton={false}
              {expanded}
              expandLabel={`Toggle batch ${group.batchName}`}
              ariaLabel={`Toggle batch ${group.batchName}`}
              onToggle={() => onToggleBatch(group.batchId)}
              onclick={() => onToggleBatch(group.batchId)}
              onContextMenu={(e) => onBatchContextMenu(e, group)}
              leadClass="filename-cell batch-name-cell"
            >
              {#snippet banner()}
                {#if titlePoster && !failedPosters.has(titlePoster)}
                  <span class="dl-poster-thumb">
                    <img
                      src={titlePoster}
                      alt=""
                      loading="lazy"
                      onerror={() => failedPosters.add(titlePoster)}
                    />
                  </span>
                {:else}
                  <span class="dl-row-banner is-batch">
                    {#if group.hierarchyKind === 'series'}
                      <Tv size={15} aria-hidden="true" />
                    {:else}
                      <Folder size={15} aria-hidden="true" />
                    {/if}
                  </span>
                {/if}
              {/snippet}

              {#snippet lead()}
                <span class="batch-lead-text">
                  <span class="batch-name">{group.batchName}</span>
                  <span class="batch-count">
                    ({group.itemSummaryLabel ??
                      `${group.totalItems} ${group.totalItems === 1 ? 'item' : 'items'}`})
                  </span>
                </span>
              {/snippet}

              {#snippet cells()}
                {@const grpSrc = sourceBadge(group.source)}
                {@const grpSt = downloadStatusBadge(batchStatus.state)}
                <td class="source-cell">
                  <Badge tone={grpSrc.tone} size="xs" text={grpSrc.label} />
                </td>
                <td>
                  <Badge tone={grpSt.tone} dot={grpSt.dot} size="xs" text={grpSt.label} />
                </td>
                <td class="size-cell">{formatBytes(group.totalSize)}</td>
                <td>
                  <div class="progress-cell-v2">
                    <div class="progress-bar-v2">
                      <div
                        class="progress-fill-v2"
                        style="--progress:{group.progress}%;--bar-color:{batchStatus.color};"
                      ></div>
                    </div>
                    <span class="progress-text-v2">{group.progress.toFixed(1)}%</span>
                  </div>
                </td>
                <td class="speed-cell">{group.speed > 0 ? formatSpeed(group.speed) : '—'}</td>
                <td class="eta-cell">
                  {#if group.speed > 0 && group.totalSize > group.downloaded}{formatETA(
                      Math.round((group.totalSize - group.downloaded) / group.speed),
                    )}{:else}—{/if}
                </td>
                <td class="date-cell">{formatAddedDate(group.createdAt)}</td>
              {/snippet}

              {#snippet expandedContent()}
                {#if group.hierarchyKind === 'series' && group.seasons && group.seasons.length > 0}
                  {#each group.seasons as season (season.key)}
                    {@const seasonExpanded = isSeasonExpanded(season.key)}
                    {@const seasonGroup = seasonToBatchGroup(group, season)}
                    {@const seasonStatus = getBatchStatus(seasonGroup)}
                    {@const seasonPoster =
                      seriesPosterMap?.bySeason.get(season.season) ?? titlePoster}
                    <CuiTableCell
                      class={`season-row${seasonExpanded ? ' season-expanded' : ''}`}
                      tier={2}
                      collapsible={true}
                      showExpandButton={false}
                      expanded={seasonExpanded}
                      id={`desktop-season-${encodeURIComponent(season.key)}`}
                      dataId={season.key}
                      statusColor={downloadRowStatusColor(seasonStatus.state)}
                      statusLabel={seasonStatus.state}
                      expandLabel={`Toggle ${season.label}`}
                      ariaLabel={`Toggle ${season.label}`}
                      leadClass="filename-cell season-name-cell"
                      onToggle={() => toggleSeason(season.key)}
                      onclick={() => toggleSeason(season.key)}
                      onContextMenu={(e) => onBatchContextMenu(e, seasonGroup)}
                    >
                      {#snippet banner()}
                        {#if seasonPoster && !failedPosters.has(seasonPoster)}
                          <span class="dl-poster-thumb is-season">
                            <img
                              src={seasonPoster}
                              alt=""
                              loading="lazy"
                              onerror={() => failedPosters.add(seasonPoster)}
                            />
                          </span>
                        {:else}
                          <span class="dl-row-banner is-season">
                            <Folder size={13} aria-hidden="true" />
                          </span>
                        {/if}
                      {/snippet}

                      {#snippet lead()}
                        <span class="season-name">
                          <strong>{season.label}</strong>
                          <span class="season-ep-count">
                            ({season.episodes.length}
                            {season.episodes.length === 1 ? 'episode' : 'episodes'})
                          </span>
                        </span>
                      {/snippet}

                      {#snippet cells()}
                        {@const ssnSrc = sourceBadge(season.source)}
                        {@const ssnSt = downloadStatusBadge(seasonStatus.state)}
                        <td class="source-cell">
                          <Badge tone={ssnSrc.tone} size="xs" text={ssnSrc.label} />
                        </td>
                        <td>
                          <Badge tone={ssnSt.tone} dot={ssnSt.dot} size="xs" text={ssnSt.label} />
                        </td>
                        <td class="size-cell">{formatBytes(season.totalSize)}</td>
                        <td>
                          <div class="progress-cell-v2">
                            <div class="progress-bar-v2">
                              <div
                                class="progress-fill-v2"
                                style="--progress:{season.progress}%;--bar-color:{seasonStatus.color};"
                              ></div>
                            </div>
                            <span class="progress-text-v2">{season.progress.toFixed(1)}%</span>
                          </div>
                        </td>
                        <td class="speed-cell">{season.speed > 0 ? formatSpeed(season.speed) : '—'}</td>
                        <td class="eta-cell">
                          {#if season.speed > 0 && season.totalSize > season.downloaded}{formatETA(
                              Math.round((season.totalSize - season.downloaded) / season.speed),
                            )}{:else}—{/if}
                        </td>
                        <td class="date-cell">{formatAddedDate(season.createdAt)}</td>
                      {/snippet}

                      {#snippet expandedContent()}
                        {#each season.episodes as ep (ep.key)}
                          <DownloadsTableLeafRow
                            subItem={ep}
                            tier={3}
                            selected={selectedRowId === ep.key}
                            checked={selectedTaskIds.has(ep.task.id)}
                            justCompleted={justCompletedIds.has(ep.task.id)}
                            onSelectRow={onRowSelect}
                            onToggleCheck={(id) => onToggleTaskSelect?.([id])}
                            onShowDetails={(t) => onShowTaskDetails?.(t)}
                            {onEvaluateTask}
                            {onRetryFileImport}
                            onContextMenu={onDownloadContextMenu}
                          />
                        {/each}
                      {/snippet}
                    </CuiTableCell>
                  {/each}
                {:else}
                  {#each fallbackSubItems(group) as subItem (subItem.key)}
                    <DownloadsTableLeafRow
                      {subItem}
                      tier={2}
                      posterUrl={group.hierarchyKind === 'collection' && !subItem.isPackFile
                        ? (resolveDownloadPosterUrl(posterIndex, subItem.task) ?? batchPoster)
                        : null}
                      selected={selectedRowId === subItem.key}
                      checked={selectedTaskIds.has(subItem.task.id)}
                      justCompleted={justCompletedIds.has(subItem.task.id)}
                      onSelectRow={onRowSelect}
                      onToggleCheck={(id) => onToggleTaskSelect?.([id])}
                      onShowDetails={(t) => onShowTaskDetails?.(t)}
                      {onEvaluateTask}
                      {onRetryFileImport}
                      onContextMenu={onDownloadContextMenu}
                    />
                  {/each}
                {/if}
              {/snippet}
            </CuiTableCell>
          {:else}
            {@const task = row.download}
            {@const leafPoster = resolveDownloadPosterUrl(posterIndex, task)}
            <DownloadsTableLeafRow
              subItem={{
                key: task.id,
                label: task.tmdb_title || task.filename,
                sublabel:
                  task.tmdb_title && task.tmdb_title !== task.filename ? task.filename : null,
                task,
                size: task.size || 0,
              }}
              tier={1}
              posterUrl={leafPoster}
              selected={selectedRowId === task.id}
              checked={selectedTaskIds.has(task.id)}
              justCompleted={justCompletedIds.has(task.id)}
              onSelectRow={onRowSelect}
              onToggleCheck={(id) => onToggleTaskSelect?.([id])}
              onShowDetails={(t) => onShowTaskDetails?.(t)}
              {onEvaluateTask}
              onContextMenu={onDownloadContextMenu}
            />
            {#each row.subItems ?? [] as subItem (subItem.key)}
              <DownloadsTableLeafRow
                {subItem}
                tier={2}
                selected={selectedRowId === subItem.key}
                checked={false}
                justCompleted={justCompletedIds.has(subItem.task.id)}
                onSelectRow={onRowSelect}
                onToggleCheck={(id) => onToggleTaskSelect?.([id])}
                onShowDetails={(t) => onShowTaskDetails?.(t)}
                {onEvaluateTask}
                {onRetryFileImport}
                onContextMenu={onDownloadContextMenu}
              />
            {/each}
          {/if}
        {/each}
      {/if}
    </tbody>
  </table>
</div>

<div class="pagination-footer-v2">
  <div class="dl-page-meta">
    <span class="page-info-v2">{paginationInfo}</span>
    {#if onPageSizeChange}
      <label class="dl-page-size">
        <span class="sr-only">Rows per page</span>
        <select
          class="cui-field dl-page-size-select"
          aria-label="Rows per page"
          value={String(pageSize ?? (downloadStore.pagination.limit || DOWNLOAD_PAGE_SIZE_DEFAULT))}
          onchange={(e) => {
            onPageSizeChange(
              Number((e.currentTarget as HTMLSelectElement).value) || DOWNLOAD_PAGE_SIZE_DEFAULT,
            );
          }}
        >
          {#each DOWNLOAD_PAGE_SIZE_OPTIONS as opt (opt)}
            <option value={String(opt)}>{opt} / page</option>
          {/each}
        </select>
      </label>
    {/if}
  </div>
  <LucianPagination {currentPage} {totalPages} {onPage} ariaLabel="Downloads table pagination" />
</div>

<style>
  .table-wrapper {
    --cui-table-thead-h: 44px;
    --cui-table-row-h: 64px;
    --dl-thead-h: var(--cui-table-thead-h);
    --dl-row-h: var(--cui-table-row-h);
    flex: none;
    min-height: calc(var(--cui-table-thead-h) + var(--cui-table-slots, 9) * var(--cui-table-row-h));
    box-sizing: border-box;
    overflow-x: auto;
    overflow-y: visible;
    overscroll-behavior-x: contain;
    scrollbar-gutter: stable;
    border-block: 1px solid var(--cui-line);
    scrollbar-color: color-mix(in srgb, var(--cui-primary) 35%, transparent) transparent;
    scrollbar-width: thin;
  }
  .data-table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }
  .data-table.hide-source :global(:is(th, td):nth-child(2)),
  .data-table.hide-status :global(:is(th, td):nth-child(3)),
  .data-table.hide-size :global(:is(th, td):nth-child(4)),
  .data-table.hide-progress :global(:is(th, td):nth-child(5)),
  .data-table.hide-speed :global(:is(th, td):nth-child(6)),
  .data-table.hide-eta :global(:is(th, td):nth-child(7)),
  .data-table.hide-added :global(:is(th, td):nth-child(8)) {
    display: none;
  }
  .data-table.hide-source.hide-status.hide-size.hide-progress.hide-speed.hide-eta.hide-added
    :global(:is(th, td):first-child) {
    width: 100% !important;
  }
  .data-table thead {
    position: sticky;
    top: 0;
    background: color-mix(in srgb, var(--cui-surface-3) 96%, var(--cui-info) 4%);
    z-index: 10;
    -webkit-backdrop-filter: blur(10px);
    backdrop-filter: blur(10px);
  }
  .data-table th {
    box-sizing: border-box;
    height: var(--dl-thead-h);
    padding: 0 0.875rem;
    text-align: left;
    font-size: 0.7rem;
    font-weight: 800;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line-strong) 85%, var(--cui-primary) 15%);
    -webkit-user-select: none;
    user-select: none;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .data-table th.num-th {
    text-align: right;
  }
  .data-table th:hover {
    color: var(--cui-text-primary);
    background: color-mix(in srgb, var(--cui-text-primary) 4%, transparent);
  }
  .sort-button {
    display: flex;
    width: calc(100% + 1.75rem);
    height: var(--dl-thead-h);
    min-height: var(--dl-thead-h);
    align-items: center;
    gap: 6px;
    margin: 0 -0.875rem;
    padding: 0 0.875rem;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-transform: inherit;
    letter-spacing: inherit;
    cursor: pointer;
  }
  .sort-button--num {
    justify-content: flex-end;
  }
  .sort-button:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }
  .th-content {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .th-content--num {
    justify-content: flex-end;
  }
  .th-label {
    font-weight: 800;
    letter-spacing: 0.08em;
  }
  .sort-icon {
    display: inline-flex;
    opacity: 0.45;
    transition:
      opacity var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .sort-icon.active {
    opacity: 1;
    color: var(--cui-primary);
  }
  .status-filter-th {
    padding: 0 !important;
  }
  .status-filter-header {
    position: relative;
    height: var(--dl-thead-h);
    display: flex;
    align-items: center;
    padding: 0 0.5rem;
    gap: 0.4rem;
  }
  .status-dropdown-wrapper {
    position: relative;
    display: block;
    width: 100%;
    max-width: 156px;
  }
  .status-dropdown-trigger {
    --sdt-edge: color-mix(in srgb, var(--cui-line-strong) 88%, transparent);
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.35rem 0.5rem;
    background:
      linear-gradient(135deg, var(--sdt-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--sdt-edge) 0 4px, transparent 4.3px),
      color-mix(in srgb, var(--cui-surface-2) 92%, var(--cui-text-primary) 4%);
    background-origin: border-box;
    border: 1px solid var(--sdt-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
    width: 100%;
    min-width: 0;
    color: var(--cui-text-primary);
    font: inherit;
  }
  .status-dropdown-trigger:hover {
    --sdt-edge: var(--cui-border-accent-hover);
    border-color: var(--sdt-edge);
    background:
      linear-gradient(135deg, var(--sdt-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--sdt-edge) 0 4px, transparent 4.3px),
      color-mix(in srgb, var(--cui-surface-3) 96%, var(--cui-primary) 4%);
    background-origin: border-box;
  }
  .status-dropdown-trigger:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 1px;
  }
  .status-dropdown-trigger.open {
    --sdt-edge: color-mix(in srgb, var(--cui-primary) 38%, var(--cui-line-strong));
    border-color: var(--sdt-edge);
    border-bottom-color: transparent;
    border-radius: 0;
    clip-path: polygon(4px 0%, 100% 0%, 100% 100%, 0% 100%, 0% 4px);
    background:
      linear-gradient(135deg, var(--sdt-edge) 0 4px, transparent 4.3px),
      color-mix(in srgb, var(--cui-surface-1) 96%, transparent);
    background-origin: border-box;
  }
  .filter-label {
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.05em;
    flex-shrink: 0;
  }
  .dropdown-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.62rem;
    color: var(--cui-text-secondary);
    font-weight: 500;
    flex-shrink: 0;
  }
  .dropdown-arrow {
    display: inline-flex;
    color: var(--cui-text-tertiary);
    transition: transform var(--cui-duration-fast) var(--cui-ease-out);
    margin-left: auto;
    flex-shrink: 0;
  }
  .dropdown-arrow.open {
    transform: rotate(180deg);
  }
  .dropdown-backdrop {
    position: fixed;
    inset: 0;
    z-index: 999;
    background: transparent;
    border: 0;
    cursor: default;
  }
  .status-dropdown-menu {
    position: absolute;
    top: 100%;
    left: 0;
    background: color-mix(in srgb, var(--cui-surface-2) 98%, transparent);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
    border: 1px solid var(--cui-line-strong);
    border-top: none;
    border-radius: 0;
    clip-path: polygon(0 0, 100% 0, 100% calc(100% - 6px), calc(100% - 6px) 100%, 0 100%);
    padding: 0.4rem;
    min-width: 172px;
    width: max-content;
    max-width: 220px;
    box-sizing: border-box;
    box-shadow: 0 12px 36px var(--cui-shadow-color-strong);
    z-index: 1000;
  }
  .status-option {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.45rem 0.6rem;
    border: none;
    background: transparent;
    cursor: pointer;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
    text-align: left;
  }
  .status-option:hover {
    background: color-mix(in srgb, var(--cui-text-primary) 6%, transparent);
  }
  .status-option:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }
  .status-option.selected {
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
  }
  .status-option .count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    font-weight: 500;
  }
  .check-icon {
    display: inline-flex;
    color: var(--cui-primary);
    margin-left: auto;
  }

  .data-table :global(td) {
    box-sizing: border-box;
    height: var(--dl-row-h);
    padding: 6px 0.875rem;
    font-size: var(--cui-text-xs);
    line-height: 1.35;
    color: var(--cui-text-secondary);
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 72%, transparent);
    vertical-align: middle;
  }
  .data-table :global(tr.transfer-row) {
    background: color-mix(in srgb, var(--cui-surface-2) 76%, var(--cui-surface-3) 14%);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
    cursor: pointer;
  }
  .data-table :global(tr.transfer-row:hover) {
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-3) 76%);
  }
  .data-table :global(tr.transfer-row:focus-visible),
  .data-table :global(tr.batch-header-row:focus-visible) {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }
  .data-table :global(tr.error-row) {
    background: color-mix(in srgb, var(--cui-danger) 7%, var(--cui-surface-2) 86%);
  }
  .data-table :global(tr.error-row:hover) {
    background: color-mix(in srgb, var(--cui-danger) 12%, var(--cui-surface-2) 86%);
  }
  .data-table :global(tr.selected-row) {
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2) 84%);
  }
  .data-table :global(tr.just-completed) {
    animation: completion-celebrate 1.5s ease-out;
  }

  .data-table :global(tr.batch-header-row) {
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-3) 84%);
    cursor: pointer;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .data-table :global(tr.batch-header-row:hover) {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-3) 86%);
  }
  .data-table :global(tr.batch-header-row.batch-expanded) {
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-3) 86%);
  }
  .data-table :global(td.batch-name-cell) {
    vertical-align: middle;
  }
  .dl-poster-thumb {
    display: grid;
    place-items: center;
    width: 32px;
    height: 48px;
    overflow: hidden;
    background: var(--cui-surface-3);
    border: 1px solid color-mix(in srgb, var(--cui-line) 75%, transparent);
    clip-path: var(--cui-chamfer-xs);
  }
  .dl-poster-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .dl-row-banner {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-3));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, transparent);
    color: var(--cui-primary);
    clip-path: var(--cui-chamfer-xs);
  }
  .batch-lead-text {
    display: flex;
    align-items: baseline;
    gap: 0.4rem;
    min-width: 0;
  }
  .batch-name {
    font-size: 0.8125rem;
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .batch-count {
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.7rem;
    font-weight: 500;
    flex: none;
  }
  .data-table :global(tr.batch-child-row) {
    background: color-mix(in srgb, var(--cui-surface-2) 90%, var(--cui-surface-3) 10%);
    box-shadow: inset 2px 0 color-mix(in srgb, var(--cui-primary) 30%, transparent);
  }
  .data-table :global(tr.batch-child-row:hover) {
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-3) 82%) !important;
  }
  .data-table :global(.batch-child-filename) {
    padding-inline-start: 2.25rem !important;
  }
  .data-table :global(.batch-child-filename--deep) {
    padding-inline-start: 3.1rem !important;
  }
  .data-table :global(tr.season-row) {
    background: color-mix(in srgb, var(--cui-info) 6%, var(--cui-surface-2) 90%);
    cursor: pointer;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .data-table :global(tr.season-row:hover) {
    background: color-mix(in srgb, var(--cui-info) 11%, var(--cui-surface-3) 86%);
  }
  .data-table :global(td.season-name-cell) {
    vertical-align: middle;
  }
  .dl-poster-thumb.is-season {
    width: 26px;
    height: 38px;
  }
  .dl-row-banner.is-season {
    width: 24px;
    height: 24px;
  }
  .season-name {
    display: flex;
    align-items: baseline;
    gap: 0.45rem;
    min-width: 0;
    color: var(--cui-text-primary);
  }
  .season-name strong {
    font-family: var(--cui-font-mono);
    font-size: 0.74rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    white-space: nowrap;
  }
  .season-ep-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.68rem;
    font-weight: 500;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
  .data-table :global(.episode-title) {
    font-weight: 650;
    color: var(--cui-text-primary);
  }
  .data-table :global(.episode-filename) {
    display: block;
    flex-basis: 100%;
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .data-table :global(.filename-cell) {
    font-size: 0.8125rem;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.3rem 0.5rem;
  }
  .data-table :global(.filename-text) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
    max-width: 100%;
  }
  .data-table :global(.source-cell) {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .data-table :global(.progress-bar-v2) {
    height: 6px;
    background: color-mix(in srgb, var(--cui-text-primary) 12%, var(--cui-surface-0));
    border-radius: var(--cui-radius-full);
    overflow: hidden;
  }
  .data-table :global(.progress-fill-v2) {
    height: 100%;
    width: var(--progress, 0%);
    background: var(--bar-color, var(--cui-primary));
    border-radius: var(--cui-radius-full);
    transition: width 0.3s ease;
  }
  .data-table :global(.progress-cell-v2) {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .data-table :global(.progress-text-v2) {
    font-size: 0.7rem;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .data-table :global(.error-preview) {
    margin-top: 4px;
    font-size: 0.65rem;
    color: var(--cui-danger);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .data-table :global(.size-cell) {
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.74rem;
    text-align: right;
    white-space: nowrap;
  }
  .data-table :global(.speed-cell) {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.74rem;
    font-weight: 700;
    text-align: right;
    white-space: nowrap;
  }
  .data-table :global(.eta-cell) {
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.74rem;
    text-align: right;
    white-space: nowrap;
  }
  .data-table :global(.date-cell) {
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    white-space: nowrap;
  }
  .table-empty-cell {
    text-align: center;
    padding: 3rem 1rem !important;
    color: var(--cui-text-tertiary);
  }
  .empty-state-inline {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }
  .inline-link {
    background: transparent;
    border: none;
    color: var(--cui-primary);
    cursor: pointer;
    font-size: var(--cui-text-sm);
    text-decoration: underline;
    padding: 0;
    margin-left: 0.5rem;
  }
  .pagination-footer-v2 {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm) var(--cui-space-md);
    padding: var(--cui-space-sm) var(--cui-space-lg);
    background: var(--cui-surface-2);
    border-top: 1px solid var(--cui-line);
  }
  .dl-page-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }
  .page-info-v2 {
    font: 600 var(--cui-text-xs)/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .dl-page-size-select {
    width: auto;
    min-width: 108px;
    min-height: 32px;
    height: 32px;
    padding-inline: 10px 28px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }
  .skeleton-row {
    opacity: 0.6;
  }
  .skeleton-box {
    height: 16px;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-text-primary) 3%, transparent) 25%,
      color-mix(in srgb, var(--cui-text-primary) 8%, transparent),
      color-mix(in srgb, var(--cui-text-primary) 3%, transparent) 75%
    );
    background-size: 200% 100%;
    animation: shimmer 1.5s infinite;
    border-radius: 4px;
  }
  .progress-skeleton {
    height: 8px !important;
  }
  @keyframes completion-celebrate {
    0% {
      background: transparent;
    }
    15% {
      background: color-mix(in srgb, var(--cui-secondary) 25%, transparent);
    }
    40% {
      background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
    }
    100% {
      background: transparent;
    }
  }
  @keyframes shimmer {
    0% {
      background-position: -200% 0;
    }
    100% {
      background-position: 200% 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .data-table :global(tr.transfer-row),
    .data-table :global(.progress-fill-v2),
    .batch-header-row,
    .sort-icon,
    .expand-icon,
    .status-dropdown-trigger,
    .status-option,
    .dropdown-arrow {
      transition: none !important;
    }
    .data-table :global(tr.just-completed),
    .skeleton-box {
      animation: none !important;
    }
  }
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .table-wrapper,
    .pagination-footer-v2 {
      display: none;
    }
  }
</style>
