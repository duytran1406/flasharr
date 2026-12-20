<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import { Badge } from '@media-set/core-ui';
  import {
    downloadStore,
    formatBytes,
    formatSpeed,
    formatETA,
    type DownloadTask,
    type StatusCounts,
  } from '$lib/stores/downloads.svelte';
  import type { BatchHierarchyKind, BatchSubItem, SeasonSubGroup } from './batchHierarchy';
  import DownloadsTableLeafRow from './DownloadsTableLeafRow.svelte';
  import {
    buildPaginationItems,
    formatAddedDate,
    formatPaginationRange,
    getBatchStatus,
    normalizeSource,
    PAGE_SIZE_OPTIONS,
    type BatchGroup,
    type DisplayRow,
    type SortColumn,
    type SortDirection,
    type SourceCounts,
    type SourceFilter,
    type StatusFilter,
  } from './downloadsHelpers';

  interface Props {
    displayRows: DisplayRow[];
    visibleColumns: Set<string>;
    expandedBatches: Set<string>;
    selectedRowId: string | null;
    selectedTaskIds?: Set<string>;
    justCompletedIds: Set<string>;
    statusFilter: StatusFilter;
    sourceFilter?: SourceFilter;
    searchQuery: string;
    filterCounts: StatusCounts;
    sourceCounts: SourceCounts;
    isStatusDropdownOpen: boolean;
    isSourceDropdownOpen: boolean;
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
    onSourceDropdownToggle: (open: boolean) => void;
    onStatusFilter: (status: string) => void;
    onStatusDropdownToggle: (open: boolean) => void;
    onRowSelect: (id: string) => void;
    onClearStatus?: () => void;
    onClearSearch?: () => void;
    onPage: (page: number) => void;
    onPageSizeChange?: (size: number) => void;
    onToggleBatch: (batchId: string) => void;
    onToggleTaskSelect?: (taskIds: string[]) => void;
    onShowTaskDetails?: (task: DownloadTask) => void;
    onBatchContextMenu: (e: MouseEvent, group: BatchGroup) => void;
    onDownloadContextMenu: (e: MouseEvent, id: string) => void;
  }

  let {
    displayRows,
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
    isStatusDropdownOpen,
    isSourceDropdownOpen,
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
    onSourceDropdownToggle,
    onStatusFilter,
    onStatusDropdownToggle,
    onRowSelect,
    onClearStatus,
    onClearSearch,
    onPage,
    onPageSizeChange,
    onToggleBatch,
    onToggleTaskSelect,
    onShowTaskDetails,
    onBatchContextMenu,
    onDownloadContextMenu,
  }: Props = $props();

  /**
   * Seasons default to expanded when their parent TV Series batch is expanded;
   * clicking a Season row toggles it in `collapsedSeasons` for independent collapse/expand.
   */
  let collapsedSeasons = new SvelteSet<string>();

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

  function selectionState(ids: string[]): 'all' | 'some' | 'none' {
    if (ids.length === 0) return 'none';
    let count = 0;
    for (const id of ids) {
      if (selectedTaskIds.has(id)) count++;
    }
    if (count === 0) return 'none';
    return count === ids.length ? 'all' : 'some';
  }

  let pageTaskIds = $derived(
    displayRows.flatMap((row) =>
      row.kind === 'batch' ? row.group.downloads.map((t) => t.id) : [row.download.id],
    ),
  );
  let pageCheckState = $derived(selectionState(pageTaskIds));

  function kindBadgeMeta(kind?: BatchHierarchyKind): { icon: string; label: string } {
    if (kind === 'series') return { icon: 'tv', label: 'SERIES' };
    if (kind === 'collection') return { icon: 'collections_bookmark', label: 'COLLECTION' };
    if (kind === 'movie') return { icon: 'movie', label: 'MOVIE' };
    return { icon: 'folder_zip', label: 'BATCH' };
  }

  /** CSS modifier for the source label (`source-label--fshare|torrent|torbox`). */
  function sourceLabelClass(source: string | null | undefined): string {
    const s = normalizeSource(source);
    if (s === 'torrent') return 'torrent';
    if (s === 'debrid') return 'torbox';
    return 'fshare';
  }

  function stateBadgeVariant(state: string) {
    if (state === 'COMPLETED' || state === 'Seeding') return 'success';
    if (state === 'FAILED') return 'danger';
    if (state === 'PAUSED') return 'warning';
    if (state === 'MIXED') return 'info';
    return 'primary';
  }

  /** True while queued/resolving at 0% so Lucian #083 dual-segment sweep animates. */
  function isIndeterminateTrack(state: string, progress: number): boolean {
    const s = state.toUpperCase();
    if (
      s === 'COMPLETED' ||
      s === 'SEEDING' ||
      s === 'FAILED' ||
      s === 'PAUSED' ||
      s === 'CANCELLED'
    ) {
      return false;
    }
    return (
      progress < 0.5 &&
      (s === 'QUEUED' ||
        s === 'WAITING' ||
        s === 'STARTING' ||
        s === 'RESOLVING' ||
        s === 'DOWNLOADING')
    );
  }

  let activeSortBy = $derived(sortBy ?? (downloadStore.pagination.sortBy as SortColumn));
  let activeSortDir = $derived(sortDir ?? downloadStore.pagination.sortDir);
  let effectivePageSize = $derived(pageSize ?? (downloadStore.pagination.limit || 20));
  let effectiveTotalItems = $derived(totalItems ?? displayRows.length);
  let paginationRangeText = $derived(
    formatPaginationRange(currentPage, effectivePageSize, effectiveTotalItems),
  );
  let paginationItems = $derived(buildPaginationItems(currentPage, totalPages));

  function getSortIcon(column: SortColumn): string {
    if (activeSortBy !== column) return 'sort';
    return activeSortDir === 'asc' ? 'expand_less' : 'expand_more';
  }

  function getAriaSort(column: SortColumn): 'ascending' | 'descending' | 'none' {
    if (activeSortBy !== column) return 'none';
    return activeSortDir === 'asc' ? 'ascending' : 'descending';
  }

  function statusBadgeStyle(status: string): string {
    const styles: Record<string, { bg: string; color: string; border: string }> = {
      ALL: {
        bg: 'color-mix(in srgb, var(--cui-text-tertiary) 18%, transparent)',
        color: 'var(--cui-text-secondary)',
        border: 'color-mix(in srgb, var(--cui-text-secondary) 28%, transparent)',
      },
      DOWNLOADING: {
        bg: 'color-mix(in srgb, var(--cui-primary) 16%, transparent)',
        color: 'var(--cui-primary)',
        border: 'color-mix(in srgb, var(--cui-primary) 34%, transparent)',
      },
      QUEUED: {
        bg: 'color-mix(in srgb, var(--cui-gold) 16%, transparent)',
        color: 'var(--cui-gold)',
        border: 'color-mix(in srgb, var(--cui-gold) 34%, transparent)',
      },
      PAUSED: {
        bg: 'color-mix(in srgb, var(--cui-text-tertiary) 18%, transparent)',
        color: 'var(--cui-text-tertiary)',
        border: 'color-mix(in srgb, var(--cui-text-tertiary) 32%, transparent)',
      },
      COMPLETED: {
        bg: 'color-mix(in srgb, var(--cui-secondary) 16%, transparent)',
        color: 'var(--cui-secondary)',
        border: 'color-mix(in srgb, var(--cui-secondary) 34%, transparent)',
      },
      FAILED: {
        bg: 'color-mix(in srgb, var(--cui-danger) 16%, transparent)',
        color: 'var(--cui-danger)',
        border: 'color-mix(in srgb, var(--cui-danger) 34%, transparent)',
      },
    };
    const s = styles[status] || {
      bg: 'color-mix(in srgb, var(--cui-warning) 16%, transparent)',
      color: 'var(--cui-warning)',
      border: 'color-mix(in srgb, var(--cui-warning) 34%, transparent)',
    };
    return `background:${s.bg};color:${s.color};border-color:${s.border};`;
  }

  function statusCount(status: string): number {
    const counts: Record<string, number> = {
      ALL: filterCounts.all,
      DOWNLOADING: filterCounts.downloading,
      QUEUED: filterCounts.queued,
      PAUSED: filterCounts.paused,
      COMPLETED: filterCounts.completed,
      FAILED: filterCounts.failed,
      CANCELLED: filterCounts.cancelled,
    };
    return counts[status] ?? 0;
  }

  const SOURCE_OPTIONS: SourceFilter[] = ['ALL', 'fshare', 'torrent', 'torbox'];

  function sourceCount(source: SourceFilter): number {
    if (source === 'ALL') return sourceCounts.all;
    return sourceCounts[source as keyof SourceCounts] ?? 0;
  }

  function sourceOptionLabel(source: SourceFilter): string {
    if (source === 'ALL') return 'All';
    if (source === 'torbox') return 'Debrid';
    return source[0].toUpperCase() + source.slice(1);
  }
</script>

<div class="table-wrapper">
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
        <th style="width:28.5%;" aria-sort={getAriaSort('filename')}>
          <div class="th-media-wrap">
            {#if onToggleTaskSelect}
              <button
                type="button"
                role="checkbox"
                aria-checked={pageCheckState === 'all'
                  ? true
                  : pageCheckState === 'some'
                    ? 'mixed'
                    : false}
                aria-label="Select all visible downloads on page"
                class="tree-check th-tree-check"
                class:is-checked={pageCheckState !== 'none'}
                disabled={pageTaskIds.length === 0}
                onclick={(e) => {
                  e.stopPropagation();
                  onToggleTaskSelect(pageTaskIds);
                }}
              >
                <span class="material-icons" aria-hidden="true">
                  {pageCheckState === 'all'
                    ? 'check_box'
                    : pageCheckState === 'some'
                      ? 'indeterminate_check_box'
                      : 'check_box_outline_blank'}
                </span>
              </button>
            {/if}
            <button
              type="button"
              class="sort-button th-media-sort"
              onclick={() => onSort('filename')}
              ><span class="th-label">Media / File</span><span
                class="material-icons sort-icon"
                class:active={activeSortBy === 'filename'}
                aria-hidden="true">{getSortIcon('filename')}</span
              ></button
            >
          </div>
        </th>
        <th
          style="width:14.5%;"
          class="status-filter-th"
          aria-label="Source"
          aria-sort={getAriaSort('source')}
        >
          <div class="th-content status-filter-header">
            <div class="status-dropdown-wrapper">
              <button
                type="button"
                class="status-dropdown-trigger source-dropdown-trigger"
                class:open={isSourceDropdownOpen}
                aria-label={`Source ${sourceOptionLabel(sourceFilter)} (${sourceCount(sourceFilter)}) — filter downloads by source`}
                aria-haspopup="menu"
                aria-expanded={isSourceDropdownOpen}
                onclick={(e) => {
                  e.stopPropagation();
                  onSourceDropdownToggle(!isSourceDropdownOpen);
                }}
              >
                <span class="filter-label">Source</span>
                <span class="status-badge-v2">{sourceOptionLabel(sourceFilter)}</span>
                <span class="dropdown-count">({sourceCount(sourceFilter)})</span>
                <span
                  class="material-icons dropdown-arrow"
                  class:open={isSourceDropdownOpen}
                  aria-hidden="true">expand_more</span
                >
              </button>
              {#if isSourceDropdownOpen}
                <button
                  class="dropdown-backdrop"
                  aria-label="Close source filter"
                  onclick={() => onSourceDropdownToggle(false)}
                ></button>
                <div class="status-dropdown-menu" role="menu" aria-label="Source filter">
                  {#each SOURCE_OPTIONS as source (source)}
                    <button
                      role="menuitem"
                      class="status-option"
                      class:selected={sourceFilter === source}
                      onclick={() => {
                        onSourceFilter(source);
                        onSourceDropdownToggle(false);
                      }}
                      ><span class="status-badge-v2">{sourceOptionLabel(source)}</span><span
                        class="count">({sourceCount(source)})</span
                      >{#if sourceFilter === source}<span
                          class="material-icons check-icon"
                          aria-hidden="true">check</span
                        >{/if}</button
                    >
                  {/each}
                </div>
              {/if}
            </div>
            <button
              type="button"
              class="th-sort-btn"
              class:active={activeSortBy === 'source'}
              aria-label="Sort by source"
              title="Sort by source"
              onclick={(e) => {
                e.stopPropagation();
                onSort('source');
              }}
              ><span
                class="material-icons sort-icon"
                class:active={activeSortBy === 'source'}
                aria-hidden="true">{getSortIcon('source')}</span
              ></button
            >
          </div>
        </th>
        <th
          style="width:15%;"
          class="status-filter-th"
          aria-label="Status"
          aria-sort={getAriaSort('status')}
        >
          <div class="th-content status-filter-header">
            <div class="status-dropdown-wrapper">
              <button
                type="button"
                class="status-dropdown-trigger"
                class:open={isStatusDropdownOpen}
                aria-label={`Status ${statusFilter === 'ALL' ? 'All' : statusFilter} (${statusCount(statusFilter)}) — filter downloads by status`}
                aria-haspopup="menu"
                aria-expanded={isStatusDropdownOpen}
                onclick={(e) => {
                  e.stopPropagation();
                  onStatusDropdownToggle(!isStatusDropdownOpen);
                }}
              >
                <span class="filter-label">Status</span>
                <span class="status-badge-v2" style={statusBadgeStyle(statusFilter)}
                  >{statusFilter === 'ALL' ? 'All' : statusFilter}</span
                >
                <span class="dropdown-count">({statusCount(statusFilter)})</span>
                <span
                  class="material-icons dropdown-arrow"
                  class:open={isStatusDropdownOpen}
                  aria-hidden="true">expand_more</span
                >
              </button>
              {#if isStatusDropdownOpen}
                <button
                  class="dropdown-backdrop"
                  aria-label="Close status filter"
                  onclick={() => onStatusDropdownToggle(false)}
                ></button>
                <div class="status-dropdown-menu" role="menu" aria-label="Status filter">
                  {#each ['ALL', 'DOWNLOADING', 'QUEUED', 'PAUSED', 'COMPLETED', 'FAILED', 'CANCELLED'] as status (status)}
                    <button
                      role="menuitemradio"
                      class="status-option"
                      class:selected={statusFilter === status}
                      aria-checked={statusFilter === status}
                      onclick={() => {
                        onStatusFilter(status);
                        onStatusDropdownToggle(false);
                      }}
                    >
                      <span class="status-badge-v2 {status.toLowerCase()}"
                        >{status === 'ALL' ? 'All' : status}</span
                      >
                      <span class="count">({statusCount(status)})</span>
                      {#if statusFilter === status}<span
                          class="material-icons check-icon"
                          aria-hidden="true">check</span
                        >{/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
            <button
              type="button"
              class="th-sort-btn"
              class:active={activeSortBy === 'status'}
              aria-label="Sort by status"
              title="Sort by status"
              onclick={(e) => {
                e.stopPropagation();
                onSort('status');
              }}
              ><span
                class="material-icons sort-icon"
                class:active={activeSortBy === 'status'}
                aria-hidden="true">{getSortIcon('status')}</span
              ></button
            >
          </div>
        </th>
        <th style="width:7.5%;" aria-sort={getAriaSort('size')}
          ><button type="button" class="sort-button" onclick={() => onSort('size')}
            ><span class="th-label">Size</span><span
              class="material-icons sort-icon"
              class:active={activeSortBy === 'size'}
              aria-hidden="true">{getSortIcon('size')}</span
            ></button
          ></th
        >
        <th style="width:9.5%;" aria-sort={getAriaSort('progress')}
          ><button type="button" class="sort-button" onclick={() => onSort('progress')}
            ><span class="th-label">Progress</span><span
              class="material-icons sort-icon"
              class:active={activeSortBy === 'progress'}
              aria-hidden="true">{getSortIcon('progress')}</span
            ></button
          ></th
        >
        <th style="width:7.5%;" aria-sort={getAriaSort('speed')}
          ><button type="button" class="sort-button" onclick={() => onSort('speed')}
            ><span class="th-label">Speed</span><span
              class="material-icons sort-icon"
              class:active={activeSortBy === 'speed'}
              aria-hidden="true">{getSortIcon('speed')}</span
            ></button
          ></th
        >
        <th style="width:5.5%;" aria-sort={getAriaSort('eta')}
          ><button type="button" class="sort-button" onclick={() => onSort('eta')}
            ><span class="th-label">ETA</span><span
              class="material-icons sort-icon"
              class:active={activeSortBy === 'eta'}
              aria-hidden="true">{getSortIcon('eta')}</span
            ></button
          ></th
        >
        <th style="width:12.0%;" aria-sort={getAriaSort('added')}
          ><button type="button" class="sort-button" onclick={() => onSort('added')}
            ><span class="th-label">Added</span><span
              class="material-icons sort-icon"
              class:active={activeSortBy === 'added'}
              aria-hidden="true">{getSortIcon('added')}</span
            ></button
          ></th
        >
      </tr>
    </thead>
    <tbody>
      {#if loading && displayRows.length === 0}
        {#each [1, 2, 3, 4, 5] as idx (idx)}
          <tr class="skeleton-row"
            ><td class="filename-cell"><div class="skeleton-box" style="width:65%;"></div></td><td
              ><div class="skeleton-box" style="width:55px;"></div></td
            ><td><div class="skeleton-box" style="width:70px;"></div></td><td class="size-cell"
              ><div class="skeleton-box" style="width:80px;"></div></td
            ><td><div class="skeleton-box progress-skeleton" style="width:100%;"></div></td><td
              class="speed-cell"><div class="skeleton-box" style="width:70px;"></div></td
            ><td class="eta-cell"><div class="skeleton-box" style="width:60px;"></div></td><td
              class="date-cell"><div class="skeleton-box" style="width:100px;"></div></td
            ></tr
          >
        {/each}
      {:else if error}
        <tr
          ><td colspan="8" class="table-empty-cell"
            ><div class="empty-state-inline" role="alert" aria-live="polite">
              <span class="material-icons" aria-hidden="true">error_outline</span>
              <span>{error}</span>
            </div></td
          ></tr
        >
      {:else if displayRows.length === 0}
        <tr
          ><td colspan="8" class="table-empty-cell"
            ><div class="empty-state-inline" role="status" aria-live="polite">
              <span class="material-icons" aria-hidden="true">inbox</span>
              <span
                >{#if statusFilter !== 'ALL'}
                  No {statusFilter.toLowerCase()} downloads.
                  <button class="inline-link" onclick={onClearStatus}>Show all</button>
                {:else if searchQuery}
                  No results for "{searchQuery}".
                  <button class="inline-link" onclick={onClearSearch}>Clear search</button>
                {:else if sourceFilter === 'torrent'}
                  No torrent-backed queue items. Add torrents from Search or Discover.
                {:else}
                  Queue empty. Add from Search or Discover; torrent-backed tasks appear here too.
                {/if}</span
              >
            </div></td
          ></tr
        >
      {:else}
        {#each displayRows as row (row.id)}
          {#if row.kind === 'batch'}
            {@const group = row.group}
            {@const batchStatus = getBatchStatus(group)}
            {@const expanded = expandedBatches.has(group.batchId)}
            {@const groupTaskIds = group.downloads.map((t) => t.id)}
            {@const groupCheck = selectionState(groupTaskIds)}
            {@const kindMeta = kindBadgeMeta(group.hierarchyKind)}
            <tr
              class="batch-header-row"
              class:batch-expanded={expanded}
              class:selected-row={groupCheck !== 'none'}
              data-batch-id={group.batchId}
              tabindex="0"
              aria-expanded={expanded}
              aria-label={`Toggle batch ${group.batchName}`}
              onclick={(e) => {
                if ((e.target as HTMLElement | null)?.closest('button')) return;
                onToggleBatch(group.batchId);
              }}
              onkeydown={(e) => {
                if ((e.target as HTMLElement | null)?.closest('button')) return;
                if (e.shiftKey && e.key === 'F10') {
                  e.preventDefault();
                  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
                  onBatchContextMenu(
                    new MouseEvent('contextmenu', {
                      clientX: rect.left + 24,
                      clientY: rect.top + 24,
                    }),
                    group,
                  );
                } else if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  onToggleBatch(group.batchId);
                }
              }}
              oncontextmenu={(e) => onBatchContextMenu(e, group)}
              ><td class="filename-cell batch-name-cell" title={group.batchName}>
                <div class="batch-title-cluster">
                  {#if onToggleTaskSelect}
                    <button
                      type="button"
                      role="checkbox"
                      aria-checked={groupCheck === 'all'
                        ? true
                        : groupCheck === 'some'
                          ? 'mixed'
                          : false}
                      aria-label={`Select ${group.batchName}`}
                      class="tree-check"
                      class:is-checked={groupCheck !== 'none'}
                      onclick={(e) => {
                        e.stopPropagation();
                        onToggleTaskSelect(groupTaskIds);
                      }}
                    >
                      <span class="material-icons" aria-hidden="true">
                        {groupCheck === 'all'
                          ? 'check_box'
                          : groupCheck === 'some'
                            ? 'indeterminate_check_box'
                            : 'check_box_outline_blank'}
                      </span>
                    </button>
                  {/if}
                  <span class="expand-icon material-icons" aria-hidden="true"
                    >{expanded ? 'expand_more' : 'chevron_right'}</span
                  >
                  <span class="kind-pill kind-pill--{group.hierarchyKind || 'general'}">
                    <span class="material-icons" aria-hidden="true">{kindMeta.icon}</span>
                    <span>{kindMeta.label}</span>
                  </span>
                  <div class="batch-title-stack">
                    <span class="batch-name">{group.batchName}</span>
                    <span class="batch-count">
                      ({group.itemSummaryLabel ??
                        `${group.totalItems} ${group.totalItems === 1 ? 'item' : 'items'}`})
                    </span>
                  </div>
                </div>
              </td><td class="source-cell"
                ><Badge variant="success" size="sm"
                  ><span class="source-label source-label--{sourceLabelClass(group.source)}"
                    >{normalizeSource(group.source)}</span
                  ></Badge
                ></td
              ><td
                ><Badge
                  variant={stateBadgeVariant(batchStatus.state)}
                  size="sm"
                  text={batchStatus.state === 'MIXED' ? 'Mixed' : batchStatus.state}
                />
                <div class="row-subline">
                  {group.completedCount}/{group.totalItems} complete
                </div></td
              ><td class="size-cell">{formatBytes(group.totalSize)}</td><td
                ><div class="progress-cell-v2">
                  <div
                    class="progress-bar-v2 u083-trk"
                    class:is-det={!isIndeterminateTrack(batchStatus.state, group.progress)}
                    class:is-done={group.completedCount === group.totalItems &&
                      group.totalItems > 0}
                  >
                    <span class="u083-seg a" aria-hidden="true"></span>
                    <span class="u083-seg b" aria-hidden="true"></span>
                    <div
                      class="progress-fill-v2 u083-fill"
                      style="--progress:{group.progress}%;--bar-color:{batchStatus.color};"
                    ></div>
                  </div>
                  <span class="progress-text-v2">{group.progress.toFixed(1)}%</span>
                </div></td
              ><td class="speed-cell">{group.speed > 0 ? formatSpeed(group.speed) : '--'}</td><td
                class="eta-cell"
                >{#if group.speed > 0 && group.totalSize > group.downloaded}{formatETA(
                    Math.round((group.totalSize - group.downloaded) / group.speed),
                  )}{:else}--{/if}</td
              ><td class="date-cell">{formatAddedDate(group.createdAt)}</td></tr
            >
            {#if expanded}
              {#if group.hierarchyKind === 'series' && group.seasons && group.seasons.length > 0}
                {#each group.seasons as season (season.key)}
                  {@const seasonExpanded = isSeasonExpanded(season.key)}
                  {@const seasonStatus = getBatchStatus(season)}
                  {@const seasonGroup = seasonToBatchGroup(group, season)}
                  {@const seasonTaskIds = season.downloads.map((t) => t.id)}
                  {@const seasonCheck = selectionState(seasonTaskIds)}
                  <tr
                    class="season-row"
                    class:season-expanded={seasonExpanded}
                    class:selected-row={seasonCheck !== 'none'}
                    data-season-key={season.key}
                    tabindex="0"
                    aria-expanded={seasonExpanded}
                    aria-label={`Toggle ${group.batchName} ${season.label}`}
                    onclick={(e) => {
                      if ((e.target as HTMLElement | null)?.closest('button')) return;
                      toggleSeason(season.key);
                    }}
                    onkeydown={(e) => {
                      if ((e.target as HTMLElement | null)?.closest('button')) return;
                      if (e.shiftKey && e.key === 'F10') {
                        e.preventDefault();
                        const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
                        onBatchContextMenu(
                          new MouseEvent('contextmenu', {
                            clientX: rect.left + 24,
                            clientY: rect.top + 24,
                          }),
                          seasonGroup,
                        );
                      } else if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        toggleSeason(season.key);
                      }
                    }}
                    oncontextmenu={(e) => onBatchContextMenu(e, seasonGroup)}
                  >
                    <td class="filename-cell season-name-cell">
                      <div class="season-title-cluster">
                        {#if onToggleTaskSelect}
                          <button
                            type="button"
                            role="checkbox"
                            aria-checked={seasonCheck === 'all'
                              ? true
                              : seasonCheck === 'some'
                                ? 'mixed'
                                : false}
                            aria-label={`Select ${group.batchName} ${season.label}`}
                            class="tree-check"
                            class:is-checked={seasonCheck !== 'none'}
                            onclick={(e) => {
                              e.stopPropagation();
                              onToggleTaskSelect(seasonTaskIds);
                            }}
                          >
                            <span class="material-icons" aria-hidden="true">
                              {seasonCheck === 'all'
                                ? 'check_box'
                                : seasonCheck === 'some'
                                  ? 'indeterminate_check_box'
                                  : 'check_box_outline_blank'}
                            </span>
                          </button>
                        {/if}
                        <span class="tree-elbow" aria-hidden="true"></span>
                        <span class="material-icons season-chevron" aria-hidden="true"
                          >{seasonExpanded ? 'expand_more' : 'chevron_right'}</span
                        >
                        <strong class="season-label">{season.label}</strong>
                        <span class="season-ep-count">
                          ({season.episodes.length}
                          {season.episodes.length === 1 ? 'episode' : 'episodes'})
                        </span>
                      </div>
                    </td>
                    <td class="source-cell">
                      <Badge variant="success" size="sm">
                        <span class="source-label source-label--{sourceLabelClass(season.source)}"
                          >{normalizeSource(season.source)}</span
                        >
                      </Badge>
                    </td>
                    <td>
                      <Badge
                        variant={stateBadgeVariant(seasonStatus.state)}
                        size="sm"
                        text={seasonStatus.state === 'MIXED' ? 'Mixed' : seasonStatus.state}
                      />
                      <div class="row-subline">
                        {season.completedCount}/{season.totalItems} complete
                      </div>
                    </td>
                    <td class="size-cell">{formatBytes(season.totalSize)}</td>
                    <td>
                      <div class="progress-cell-v2">
                        <div
                          class="progress-bar-v2 u083-trk"
                          class:is-det={!isIndeterminateTrack(seasonStatus.state, season.progress)}
                          class:is-done={season.completedCount === season.totalItems &&
                            season.totalItems > 0}
                        >
                          <span class="u083-seg a" aria-hidden="true"></span>
                          <span class="u083-seg b" aria-hidden="true"></span>
                          <div
                            class="progress-fill-v2 u083-fill"
                            style="--progress:{season.progress}%;--bar-color:{seasonStatus.color};"
                          ></div>
                        </div>
                        <span class="progress-text-v2">{season.progress.toFixed(1)}%</span>
                      </div>
                    </td>
                    <td class="speed-cell">{season.speed > 0 ? formatSpeed(season.speed) : '--'}</td
                    >
                    <td class="eta-cell"
                      >{#if season.speed > 0 && season.totalSize > season.downloaded}{formatETA(
                          Math.round((season.totalSize - season.downloaded) / season.speed),
                        )}{:else}--{/if}</td
                    >
                    <td class="date-cell">{formatAddedDate(season.createdAt)}</td>
                  </tr>
                  {#if seasonExpanded}
                    {#each season.episodes as ep (ep.key)}
                      <DownloadsTableLeafRow
                        subItem={ep}
                        tier={3}
                        selected={selectedRowId === ep.task.id}
                        checked={selectedTaskIds.has(ep.task.id)}
                        justCompleted={justCompletedIds.has(ep.task.id)}
                        onSelectRow={onRowSelect}
                        onToggleCheck={(id) => onToggleTaskSelect?.([id])}
                        onShowDetails={(t) => onShowTaskDetails?.(t)}
                        onContextMenu={onDownloadContextMenu}
                      />
                    {/each}
                  {/if}
                {/each}
              {:else}
                {#each fallbackSubItems(group) as subItem (subItem.key)}
                  <DownloadsTableLeafRow
                    {subItem}
                    tier={2}
                    selected={selectedRowId === subItem.task.id}
                    checked={selectedTaskIds.has(subItem.task.id)}
                    justCompleted={justCompletedIds.has(subItem.task.id)}
                    onSelectRow={onRowSelect}
                    onToggleCheck={(id) => onToggleTaskSelect?.([id])}
                    onShowDetails={(t) => onShowTaskDetails?.(t)}
                    onContextMenu={onDownloadContextMenu}
                  />
                {/each}
              {/if}
            {/if}
          {:else}
            {@const task = row.download}
            <DownloadsTableLeafRow
              subItem={{
                key: task.id,
                label: task.tmdb_title || task.filename,
                sublabel:
                  task.tmdb_title && task.tmdb_title !== task.filename ? task.filename : null,
                task,
                size: task.size || 0,
              }}
              tier={2}
              selected={selectedRowId === task.id}
              checked={selectedTaskIds.has(task.id)}
              justCompleted={justCompletedIds.has(task.id)}
              onSelectRow={onRowSelect}
              onToggleCheck={(id) => onToggleTaskSelect?.([id])}
              onShowDetails={(t) => onShowTaskDetails?.(t)}
              onContextMenu={onDownloadContextMenu}
            />
          {/if}
        {/each}
      {/if}
    </tbody>
  </table>
</div>

<div class="pagination-footer-v2">
  <div class="paginator-meta">
    <div class="page-range-badge" role="status" aria-live="polite">
      <span class="range-dot" class:empty={effectiveTotalItems === 0} aria-hidden="true"></span>
      <span class="page-info-v2">{paginationRangeText}</span>
    </div>
    {#if onPageSizeChange}
      <div class="page-size-control" role="group" aria-label="Rows per page">
        <span class="page-size-label">Per page</span>
        <div class="page-size-pills">
          {#each PAGE_SIZE_OPTIONS as size (size)}
            <button
              type="button"
              class="page-size-pill"
              class:active={effectivePageSize === size}
              aria-pressed={effectivePageSize === size}
              aria-label={`${size} items per page`}
              onclick={() => {
                if (effectivePageSize !== size) onPageSizeChange(size);
              }}>{size}</button
            >
          {/each}
        </div>
      </div>
    {/if}
  </div>

  <nav class="page-controls" aria-label="Downloads pagination">
    <button
      type="button"
      class="page-btn page-nav-btn"
      aria-label="First page"
      title="First page"
      disabled={currentPage <= 1}
      onclick={() => onPage(1)}
      ><span class="material-icons" aria-hidden="true">first_page</span></button
    >
    <button
      type="button"
      class="page-btn page-nav-btn"
      aria-label="Previous page"
      title="Previous page"
      disabled={currentPage <= 1}
      onclick={() => onPage(currentPage - 1)}
      ><span class="material-icons" aria-hidden="true">chevron_left</span></button
    >
    <div class="page-numbers">
      {#each paginationItems as item, idx (typeof item === 'number' ? `page-${item}` : `ellipsis-${idx}`)}
        {#if item === '...'}
          <span class="page-ellipsis" aria-hidden="true">&hellip;</span>
        {:else}
          <button
            type="button"
            class="page-btn page-num-btn"
            class:active={item === currentPage}
            aria-label={`Page ${item}`}
            aria-current={item === currentPage ? 'page' : undefined}
            onclick={() => {
              if (item !== currentPage) onPage(item);
            }}>{item}</button
          >
        {/if}
      {/each}
    </div>
    <button
      type="button"
      class="page-btn page-nav-btn"
      aria-label="Next page"
      title="Next page"
      disabled={currentPage >= totalPages}
      onclick={() => onPage(currentPage + 1)}
      ><span class="material-icons" aria-hidden="true">chevron_right</span></button
    >
    <button
      type="button"
      class="page-btn page-nav-btn"
      aria-label="Last page"
      title="Last page"
      disabled={currentPage >= totalPages}
      onclick={() => onPage(totalPages)}
      ><span class="material-icons" aria-hidden="true">last_page</span></button
    >
  </nav>
</div>

<style>
  .table-wrapper {
    container-type: inline-size;
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow: auto;
    overscroll-behavior: contain;
    scroll-padding-top: 49px;
    scrollbar-color: color-mix(in srgb, var(--cui-primary) 35%, transparent) transparent;
    scrollbar-width: thin;
  }
  .data-table {
    width: 100%;
    min-width: 1080px;
    border-collapse: collapse;
    table-layout: fixed;
  }
  .data-table.hide-source.hide-status.hide-size.hide-progress.hide-speed.hide-eta.hide-added {
    min-width: 0;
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
    background: var(--cui-glass-heavy);
    z-index: 10;
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
  }
  .data-table th {
    padding: 0.75rem 1rem;
    text-align: left;
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 800;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    border-bottom: 1px solid var(--cui-glass-border);
    -webkit-user-select: none;
    user-select: none;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .data-table th:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }
  .sort-button {
    display: flex;
    width: calc(100% + 2rem);
    min-height: var(--cui-touch-min);
    align-items: center;
    gap: 5px;
    margin: -0.75rem -1rem;
    padding: 0.75rem 1rem;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    text-transform: inherit;
    letter-spacing: inherit;
    white-space: nowrap;
    cursor: pointer;
  }
  .sort-button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .th-content {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .th-label {
    font-weight: 900;
    letter-spacing: 0.1em;
  }
  .sort-icon {
    font-size: 14px !important;
    opacity: 0.4;
    transition:
      opacity var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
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
    padding: 0.45rem 0.45rem;
    gap: 0.25rem;
  }
  .status-dropdown-wrapper {
    position: relative;
    display: block;
    flex: 1 1 auto;
    width: 100%;
    max-width: 180px;
    min-width: 0;
  }
  .th-sort-btn {
    flex-shrink: 0;
    width: 28px;
    height: 28px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid var(--cui-glass-border);
    border-radius: 6px;
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .th-sort-btn:hover {
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }
  .th-sort-btn.active {
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-selected);
    color: var(--cui-primary);
  }
  .th-sort-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }
  .status-dropdown-trigger {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.3rem 0.42rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
    width: 100%;
    min-width: 0;
  }
  .status-dropdown-trigger:hover {
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-2);
  }
  .status-dropdown-trigger.open {
    border-color: var(--cui-glass-border-active);
    border-bottom-color: transparent;
    border-radius: 8px 8px 0 0;
    background: var(--cui-glass-heavy);
  }
  .filter-label {
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }
  .status-badge-v2 {
    display: inline-flex;
    align-items: center;
    padding: 2px 5px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.52rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .status-dropdown-trigger .status-badge-v2 {
    flex-shrink: 0;
    font-size: 0.5rem;
    padding: 2px 5px;
    max-width: 72px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dropdown-count {
    font-size: 0.6rem;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    font-weight: 600;
  }
  .dropdown-arrow {
    font-size: 14px !important;
    color: var(--cui-text-tertiary);
    transition: transform var(--cui-duration-fast) var(--cui-ease-standard);
    margin-left: auto;
    flex-shrink: 0;
  }
  .dropdown-arrow.open {
    transform: rotate(180deg);
  }
  .dropdown-backdrop {
    position: fixed;
    inset: 0;
    background: transparent;
    border: 0;
    z-index: 999;
  }
  .status-dropdown-menu {
    position: absolute;
    top: 100%;
    left: 0;
    background: var(--cui-glass-heavy);
    -webkit-backdrop-filter: blur(16px);
    backdrop-filter: blur(16px);
    border: 1px solid var(--cui-glass-border-active);
    border-top: none;
    border-radius: 0 0 8px 8px;
    padding: 0.4rem;
    min-width: 100%;
    width: max-content;
    box-sizing: border-box;
    box-shadow: var(--cui-shadow-glass);
    z-index: 1000;
  }
  .status-option {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.6rem;
    border: none;
    background: transparent;
    cursor: pointer;
    border-radius: 6px;
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
    text-align: left;
  }
  .status-option:hover {
    background: var(--cui-surface-hover);
  }
  .status-option.selected {
    background: var(--cui-surface-selected);
  }
  .status-option .status-badge-v2 {
    font-size: 0.5rem;
    padding: 2px 5px;
  }
  .status-option .count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.6rem;
    color: var(--cui-text-tertiary);
    font-weight: 500;
  }
  .check-icon {
    font-size: 14px !important;
    color: var(--cui-primary);
    margin-left: auto;
  }
  .data-table td {
    padding: 0.48rem 1rem;
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    border-bottom: 1px solid var(--cui-glass-border);
    vertical-align: middle;
  }
  .data-table tr.selected-row {
    background: var(--cui-surface-selected);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--cui-primary) 34%, transparent);
  }
  .batch-header-row {
    background: color-mix(in srgb, var(--cui-primary) 4%, transparent);
    cursor: pointer;
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .batch-header-row:hover {
    background: color-mix(in srgb, var(--cui-primary) 8%, transparent);
  }
  .batch-header-row.batch-expanded {
    background: color-mix(in srgb, var(--cui-primary) 7%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--cui-primary) 26%, transparent);
  }
  .batch-name-cell {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .expand-icon {
    font-size: 1.2rem;
    color: var(--cui-text-tertiary);
    transition:
      transform var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .batch-expanded .expand-icon {
    color: var(--cui-primary);
  }
  .batch-name {
    font-weight: 600;
    color: var(--cui-text-primary);
  }
  .batch-count {
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    font-weight: 500;
  }
  .row-subline {
    margin-top: 4px;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.62rem;
    color: var(--cui-text-tertiary);
    line-height: 1.35;
  }
  .th-media-wrap {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    margin: -0.75rem -1rem;
    padding: 0 1rem;
  }
  .th-media-sort {
    margin: 0;
    padding: 0.75rem 0.25rem;
    width: auto;
    flex: 1;
  }
  .tree-check {
    flex-shrink: 0;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
  }
  .tree-check:hover:not(:disabled),
  .tree-check.is-checked {
    color: var(--cui-primary);
  }
  .tree-check:disabled {
    opacity: 0.35;
    cursor: not-allowed;
  }
  .tree-check .material-icons {
    font-size: 16px;
  }
  .batch-title-cluster {
    display: flex;
    align-items: center;
    gap: 0.42rem;
    min-width: 0;
    width: 100%;
  }
  .batch-title-stack {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    flex: 1;
  }
  .batch-title-stack .batch-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kind-pill {
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 2px 6px;
    border-radius: 4px;
    font-family: var(--cui-font-mono);
    font-size: 0.52rem;
    font-weight: 800;
    letter-spacing: 0.07em;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
  }
  .kind-pill .material-icons {
    font-size: 11px;
  }
  .kind-pill--series {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
  }
  .kind-pill--collection {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 10%, var(--cui-surface-2));
  }
  .kind-pill--movie {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-2));
  }
  .tree-elbow {
    flex-shrink: 0;
    width: 10px;
    height: 10px;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    box-shadow: -1px 0 0 0 color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    margin-top: -4px;
  }
  .season-row {
    background: color-mix(in srgb, var(--cui-primary) 3%, var(--cui-surface-1));
    cursor: pointer;
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .season-row:hover {
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-1));
  }
  .season-row.selected-row {
    background: var(--cui-surface-selected);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--cui-primary) 30%, transparent);
  }
  .season-name-cell {
    padding-left: 1.9rem !important;
  }
  .season-title-cluster {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
    width: 100%;
  }
  .season-chevron {
    font-size: 16px;
    color: var(--cui-primary);
    flex-shrink: 0;
  }
  .season-label {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }
  .season-ep-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.62rem;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }
  .filename-cell {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cui-text-primary);
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem 0.5rem;
  }
  .filename-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
    max-width: 100%;
  }
  .source-cell {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .source-label--fshare {
    color: var(--cui-danger);
  }
  .source-label--torrent {
    color: var(--cui-warning);
  }
  .source-label--torbox {
    color: var(--cui-secondary);
  }
  .status-badge-v2.all {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border);
  }
  .status-badge-v2.downloading {
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 34%, transparent);
  }
  .status-badge-v2.queued {
    background: color-mix(in srgb, var(--cui-info) 16%, transparent);
    color: var(--cui-info);
    border-color: color-mix(in srgb, var(--cui-info) 34%, transparent);
  }
  .status-badge-v2.paused {
    background: color-mix(in srgb, var(--cui-warning) 16%, transparent);
    color: var(--cui-warning);
    border-color: color-mix(in srgb, var(--cui-warning) 34%, transparent);
  }
  .status-badge-v2.completed {
    background: color-mix(in srgb, var(--cui-secondary) 16%, transparent);
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 34%, transparent);
  }
  .status-badge-v2.failed {
    background: color-mix(in srgb, var(--cui-danger) 16%, transparent);
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 34%, transparent);
  }
  .status-badge-v2.cancelled {
    background: color-mix(in srgb, var(--cui-text-tertiary) 16%, transparent);
    color: var(--cui-text-tertiary);
    border-color: color-mix(in srgb, var(--cui-text-tertiary) 34%, transparent);
  }
  .progress-bar-v2 {
    position: relative;
    height: 4px;
    background: var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    overflow: hidden;
  }
  .u083-seg {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: inherit;
    background: var(--cui-primary);
    transition: opacity 0.4s var(--cui-ease-standard);
  }
  .u083-seg.a {
    animation: u083-a 1.6s cubic-bezier(0.65, 0.05, 0.35, 1) infinite;
  }
  .u083-seg.b {
    animation: u083-b 1.6s cubic-bezier(0.25, 0.6, 0.4, 1) 0.55s infinite;
  }
  @keyframes u083-a {
    0% {
      left: -35%;
      right: 100%;
    }
    60%,
    100% {
      left: 100%;
      right: -90%;
    }
  }
  @keyframes u083-b {
    0% {
      left: -200%;
      right: 100%;
    }
    60%,
    100% {
      left: 107%;
      right: -8%;
    }
  }
  .progress-fill-v2 {
    position: relative;
    height: 100%;
    width: var(--progress, 0%);
    background: var(--bar-color, var(--cui-primary));
    border-radius: var(--cui-radius-md);
    opacity: 0;
    transition:
      width var(--cui-duration-base) var(--cui-ease-standard),
      opacity 0.3s var(--cui-ease-standard),
      background-color 0.4s var(--cui-ease-standard);
  }
  .u083-trk.is-det .u083-seg {
    opacity: 0;
  }
  .u083-trk.is-det .progress-fill-v2 {
    opacity: 1;
  }
  .u083-trk.is-done .progress-fill-v2 {
    background: var(--cui-secondary);
  }
  .progress-cell-v2 {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .progress-text-v2 {
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .error-preview {
    margin-top: 4px;
    font-size: 0.6rem;
    color: var(--cui-danger);
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .size-cell {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    font-size: 0.7rem;
    white-space: nowrap;
  }
  .speed-cell {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--cui-primary);
    white-space: nowrap;
  }
  .eta-cell {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    font-size: 0.7rem;
    white-space: nowrap;
  }
  .date-cell {
    padding-inline: 0.45rem !important;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    font-size: 0.64rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .table-empty-cell {
    text-align: center;
    padding: 0 !important;
    color: var(--cui-text-tertiary);
  }
  .empty-state-inline {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    padding: 3rem 1rem;
    color: var(--cui-text-tertiary);
    font-size: 0.8rem;
    text-wrap: pretty;
  }
  @supports (width: 100cqi) {
    .empty-state-inline {
      position: sticky;
      left: 0;
      width: 100cqi;
      box-sizing: border-box;
    }
  }
  .empty-state-inline .material-icons {
    font-size: 18px;
    color: var(--cui-primary);
    opacity: 0.7;
  }
  .inline-link {
    background: transparent;
    border: none;
    color: var(--cui-primary);
    cursor: pointer;
    font-size: 0.8rem;
    text-decoration: underline;
    padding: 0;
    margin-left: 0.5rem;
  }
  @media (prefers-reduced-motion: reduce) {
    .u083-seg.a,
    .u083-seg.b {
      animation: none !important;
      left: 0;
      right: 60%;
    }
    .progress-fill-v2,
    .sort-icon,
    .expand-icon,
    .th-sort-btn,
    .page-btn,
    .page-size-pill,
    .status-dropdown-trigger,
    .dropdown-arrow {
      transition: none !important;
    }
    .skeleton-box {
      animation: none !important;
    }
  }
  .pagination-footer-v2 {
    flex-shrink: 0;
    position: relative;
    z-index: 12;
    padding: 0.6rem 1.25rem;
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 0.65rem 1.25rem;
    border-top: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--cui-surface-2) 85%, transparent),
      var(--cui-surface-1)
    );
  }
  .paginator-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.65rem 1rem;
    min-width: 0;
  }
  .page-range-badge {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    height: 36px;
    padding: 0 0.75rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }
  .range-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-primary);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 65%, transparent);
    flex-shrink: 0;
  }
  .range-dot.empty {
    background: var(--cui-text-tertiary);
    box-shadow: none;
    opacity: 0.5;
  }
  .page-info-v2 {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.7rem;
    color: var(--cui-text-secondary);
    letter-spacing: 0.04em;
    font-weight: 700;
    white-space: nowrap;
  }
  .page-size-control {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
  }
  .page-size-label {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }
  .page-size-pills {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 3px;
    height: 36px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }
  .page-size-pill {
    min-width: 34px;
    height: 28px;
    padding: 0 0.5rem;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.68rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .page-size-pill:hover:not(.active) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }
  .page-size-pill.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 44%, transparent);
    box-shadow: 0 0 12px color-mix(in srgb, var(--cui-primary) 22%, transparent);
  }
  .page-controls {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 3px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control-lg, 10px);
    margin-left: auto;
  }
  .page-numbers {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .page-btn {
    min-width: 34px;
    height: 34px;
    padding: 0 0.45rem;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 7px;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    font-weight: 700;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .page-btn:hover:not(:disabled):not(.active) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border);
  }
  .page-num-btn.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 48%, transparent);
    box-shadow:
      0 0 14px color-mix(in srgb, var(--cui-primary) 26%, transparent),
      inset 0 0 0 1px color-mix(in srgb, var(--cui-primary) 16%, transparent);
    font-weight: 800;
  }
  .page-btn:disabled {
    opacity: 0.32;
    color: var(--cui-text-disabled);
    cursor: not-allowed;
  }
  .page-nav-btn .material-icons {
    font-size: 16px;
  }
  .page-ellipsis {
    min-width: 26px;
    height: 34px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    color: var(--cui-text-tertiary);
    -webkit-user-select: none;
    user-select: none;
  }
  .skeleton-row {
    opacity: 0.6;
  }
  .skeleton-box {
    height: 16px;
    background: linear-gradient(
      90deg,
      var(--cui-surface-hover) 25%,
      var(--cui-glass-border),
      var(--cui-surface-hover) 75%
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
      box-shadow: 0 0 30px color-mix(in srgb, var(--cui-secondary) 40%, transparent);
    }
    40% {
      background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
    }
    to {
      background: color-mix(in srgb, var(--cui-secondary) 3%, transparent);
    }
  }
  @keyframes shimmer {
    0% {
      background-position: -200% 0;
    }
    to {
      background-position: 200% 0;
    }
  }
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .table-wrapper,
    .pagination-footer-v2 {
      display: none;
    }
  }
</style>
