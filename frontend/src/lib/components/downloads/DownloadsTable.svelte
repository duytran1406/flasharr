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
  import { episodeCoordinates } from './mediaQueue';
  import {
    formatAddedDate,
    getBatchStatus,
    getStateColor,
    isActiveState,
    normalizeSource,
    taskSource,
    type DisplayRow,
    type SortColumn,
    type SourceCounts,
    type SourceFilter,
    type StatusFilter,
  } from './downloadsHelpers';

  interface Props {
    displayRows: DisplayRow[];
    visibleColumns: Set<string>;
    expandedBatches: Set<string>;
    selectedRowId: string | null;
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
    onSort: (column: SortColumn) => void;
    onSourceFilter: (source: SourceFilter) => void;
    onSourceDropdownToggle: (open: boolean) => void;
    onStatusFilter: (status: string) => void;
    onStatusDropdownToggle: (open: boolean) => void;
    onRowSelect: (id: string) => void;
    onClearStatus?: () => void;
    onClearSearch?: () => void;
    onPage: (page: number) => void;
    onToggleBatch: (batchId: string) => void;
    onBatchContextMenu: (e: MouseEvent, batchId: string) => void;
    onDownloadContextMenu: (e: MouseEvent, id: string) => void;
  }

  let {
    displayRows,
    visibleColumns,
    expandedBatches,
    selectedRowId,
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
    onSort,
    onSourceFilter,
    onSourceDropdownToggle,
    onStatusFilter,
    onStatusDropdownToggle,
    onRowSelect,
    onClearStatus,
    onClearSearch,
    onPage,
    onToggleBatch,
    onBatchContextMenu,
    onDownloadContextMenu,
  }: Props = $props();

  /** Expanded season keys: `<batchId>:<season>` */
  let expandedSeasons = new SvelteSet<string>();

  function seasonOf(task: DownloadTask): number {
    return episodeCoordinates(task).season ?? -1;
  }

  function seasonsOf(tasks: DownloadTask[]): number[] {
    return [...new Set(tasks.map(seasonOf))].sort((a, b) => a - b);
  }

  function seasonLabel(season: number): string {
    if (season === 0) return 'Specials';
    if (season > 0) return `Season ${season}`;
    return 'Unknown season';
  }

  function toggleSeason(batchId: string, season: number) {
    const key = `${batchId}:${season}`;
    if (expandedSeasons.has(key)) expandedSeasons.delete(key);
    else expandedSeasons.add(key);
  }

  function episodeLabel(task: DownloadTask): string {
    const { season, episode } = episodeCoordinates(task);
    if (season != null && episode != null) {
      return `S${String(season).padStart(2, '0')}E${String(episode).padStart(2, '0')} · Episode ${episode}`;
    }
    return task.filename;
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

  function getSortIcon(column: SortColumn): string {
    if (downloadStore.pagination.sortBy !== column) return 'sort';
    return downloadStore.pagination.sortDir === 'asc' ? 'expand_less' : 'expand_more';
  }

  function getAriaSort(column: SortColumn): 'ascending' | 'descending' | 'none' {
    if (downloadStore.pagination.sortBy !== column) return 'none';
    return downloadStore.pagination.sortDir === 'asc' ? 'ascending' : 'descending';
  }

  let paginationInfo = $derived(() => {
    const total = downloadStore.pagination.total;
    if (total === 0) return 'Showing 0 media records';
    const limit = downloadStore.pagination.limit;
    const page = downloadStore.pagination.page;
    const start = (page - 1) * limit + 1;
    const end = Math.min(page * limit, total);
    return `Showing ${start}-${end} of ${total} media records`;
  });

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

  /** Shift+F10 opens the context menu at the row's top-left corner. */
  function handleRowKeydown(e: KeyboardEvent, id: string) {
    if (e.shiftKey && e.key === 'F10') {
      e.preventDefault();
      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      onDownloadContextMenu(
        new MouseEvent('contextmenu', { clientX: rect.left + 24, clientY: rect.top + 24 }),
        id,
      );
    }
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
        <th style="width:24%;" aria-sort={getAriaSort('filename')}
          ><button class="sort-button" onclick={() => onSort('filename')}
            ><span class="th-label">Media / File</span><span
              class="material-icons sort-icon"
              class:active={downloadStore.pagination.sortBy === 'filename'}
              aria-hidden="true">{getSortIcon('filename')}</span
            ></button
          ></th
        >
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
                  onSourceDropdownToggle(!isSourceDropdownOpen);
                }}
                ><span class="filter-label">Source</span><span class="status-badge-v2"
                  >{sourceOptionLabel(sourceFilter)}</span
                ><span class="dropdown-count">({sourceCount(sourceFilter)})</span><span
                  class="material-icons dropdown-arrow"
                  class:open={isSourceDropdownOpen}>expand_more</span
                ></button
              >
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
                      >{#if sourceFilter === source}<span class="material-icons check-icon"
                          >check</span
                        >{/if}</button
                    >
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        </th>
        <th style="width:14%;" class="status-filter-th" aria-label="Status">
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
                  onStatusDropdownToggle(!isStatusDropdownOpen);
                }}
              >
                <span class="filter-label">Status</span>
                <span class="status-badge-v2" style={statusBadgeStyle(statusFilter)}
                  >{statusFilter === 'ALL' ? 'All' : statusFilter}</span
                >
                <span class="dropdown-count">({statusCount(statusFilter)})</span>
                <span class="material-icons dropdown-arrow" class:open={isStatusDropdownOpen}
                  >expand_more</span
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
                      {#if statusFilter === status}<span class="material-icons check-icon"
                          >check</span
                        >{/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        </th>
        <th style="width:9.5%;" aria-sort={getAriaSort('size')}
          ><button class="sort-button" onclick={() => onSort('size')}
            ><span class="th-label">Size</span><span
              class="material-icons sort-icon"
              class:active={downloadStore.pagination.sortBy === 'size'}
              aria-hidden="true">{getSortIcon('size')}</span
            ></button
          ></th
        >
        <th style="width:12%;" aria-sort={getAriaSort('progress')}
          ><button class="sort-button" onclick={() => onSort('progress')}
            ><span class="th-label">Progress</span><span
              class="material-icons sort-icon"
              class:active={downloadStore.pagination.sortBy === 'progress'}
              aria-hidden="true">{getSortIcon('progress')}</span
            ></button
          ></th
        >
        <th style="width:7.5%;"><div class="th-content"><span class="th-label">Speed</span></div></th>
        <th style="width:5.5%;"><div class="th-content"><span class="th-label">ETA</span></div></th>
        <th style="width:15.5%;" aria-sort={getAriaSort('added')}
          ><button class="sort-button" onclick={() => onSort('added')}
            ><span class="th-label">Added</span><span
              class="material-icons sort-icon"
              class:active={downloadStore.pagination.sortBy === 'added'}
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
              <span class="material-icons">error_outline</span>
              <span>{error}</span>
            </div></td
          ></tr
        >
      {:else if displayRows.length === 0}
        <tr
          ><td colspan="8" class="table-empty-cell"
            ><div class="empty-state-inline" role="status" aria-live="polite">
              <span class="material-icons">inbox</span>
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
            <tr
              class="batch-header-row"
              class:batch-expanded={expanded}
              tabindex="0"
              role="button"
              aria-expanded={expanded}
              aria-label={`Toggle batch ${group.batchName}`}
              onclick={() => onToggleBatch(group.batchId)}
              onkeydown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  onToggleBatch(group.batchId);
                }
              }}
              oncontextmenu={(e) => onBatchContextMenu(e, group.batchId)}
              ><td class="filename-cell batch-name-cell"
                ><span class="expand-icon material-icons"
                  >{expanded ? 'expand_less' : 'expand_more'}</span
                >
                <span class="batch-name">{group.batchName}</span>
                <span class="batch-count"
                  >({group.totalItems} {group.totalItems === 1 ? 'episode' : 'episodes'})</span
                ></td
              ><td class="source-cell"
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
              {#each seasonsOf(group.downloads) as season (season)}
                {@const seasonKey = `${group.batchId}:${season}`}
                {@const episodes = group.downloads.filter((task) => seasonOf(task) === season)}
                {@const seasonExpanded = expandedSeasons.has(seasonKey)}
                <tr class="season-row"
                  ><td colspan="8"
                    ><button
                      class="filename-cell season-name"
                      aria-expanded={seasonExpanded}
                      onclick={() => toggleSeason(group.batchId, season)}
                      ><span class="material-icons" aria-hidden="true"
                        >{seasonExpanded ? 'expand_more' : 'chevron_right'}</span
                      ><strong>{seasonLabel(season)}</strong><span>{episodes.length} episodes</span
                      ></button
                    ></td
                  ></tr
                >
                {#if seasonExpanded}
                  {#each episodes as task (task.id)}
                    {@const stateColor = getStateColor(task.state)}
                    {@const active = isActiveState(task.state)}
                    {@const selected = selectedRowId === task.id}
                    {@const justCompleted = justCompletedIds.has(task.id)}
                    <tr
                      class="transfer-row batch-child-row"
                      class:error-row={task.state === 'FAILED'}
                      class:selected-row={selected}
                      class:just-completed={justCompleted}
                      data-id={task.id}
                      data-download-id={task.id}
                      tabindex="0"
                      onclick={() => onRowSelect(task.id)}
                      onkeydown={(e) => handleRowKeydown(e, task.id)}
                      oncontextmenu={(e) => onDownloadContextMenu(e, task.id)}
                      ><td class="filename-cell batch-child-filename" title={task.filename}
                        ><span class="filename-text episode-title">{episodeLabel(task)}</span>
                        <span class="episode-filename">{task.filename}</span>
                        {#if task.quality}
                          <Badge variant="purple" size="xs" class="ml-[6px]" title={task.quality}>
                            {task.resolution || task.quality}
                          </Badge>
                        {/if}</td
                      ><td class="source-cell"
                        ><Badge variant="success" size="sm"
                          ><span
                            class="source-label source-label--{sourceLabelClass(taskSource(task))}"
                            >{taskSource(task)}</span
                          ></Badge
                        ></td
                      ><td
                        ><Badge
                          variant={stateBadgeVariant(task.state)}
                          size="sm"
                          text={task.state}
                          title={task.error_message || ''}
                        />
                        {#if task.error_message}
                          <div class="error-preview" title={task.error_message}>
                            {task.error_message}
                          </div>
                        {/if}</td
                      ><td class="size-cell">{formatBytes(task.size)}</td><td
                        ><div class="progress-cell-v2">
                          <div
                            class="progress-bar-v2 u083-trk"
                            class:is-det={!isIndeterminateTrack(task.state, task.progress)}
                            class:is-done={task.state === 'COMPLETED'}
                          >
                            <span class="u083-seg a" aria-hidden="true"></span>
                            <span class="u083-seg b" aria-hidden="true"></span>
                            <div
                              class="progress-fill-v2 u083-fill"
                              style="--progress:{task.progress}%;--bar-color:{stateColor};"
                            ></div>
                          </div>
                          <span class="progress-text-v2">{task.progress.toFixed(1)}%</span>
                        </div></td
                      ><td class="speed-cell"
                        >{active && task.speed ? formatSpeed(task.speed) : '--'}</td
                      ><td class="eta-cell">{active && task.eta ? formatETA(task.eta) : '--'}</td
                      ><td class="date-cell">{formatAddedDate(task.created_at)}</td></tr
                    >
                  {/each}
                {/if}
              {/each}
            {/if}
          {:else}
            {@const task = row.download}
            {@const stateColor = getStateColor(task.state)}
            {@const active = isActiveState(task.state)}
            {@const selected = selectedRowId === task.id}
            {@const justCompleted = justCompletedIds.has(task.id)}
            <tr
              class="transfer-row"
              class:error-row={task.state === 'FAILED'}
              class:selected-row={selected}
              class:just-completed={justCompleted}
              data-id={task.id}
              data-download-id={task.id}
              tabindex="0"
              onclick={() => onRowSelect(task.id)}
              onkeydown={(e) => handleRowKeydown(e, task.id)}
              oncontextmenu={(e) => onDownloadContextMenu(e, task.id)}
              ><td class="filename-cell" title={task.filename}
                ><span class="filename-text">{task.filename}</span>
                {#if task.quality}
                  <Badge variant="purple" size="xs" class="ml-[6px]" title={task.quality}>
                    {task.resolution || task.quality}
                  </Badge>
                {/if}</td
              ><td class="source-cell"
                ><Badge variant="success" size="sm"
                  ><span class="source-label source-label--{sourceLabelClass(taskSource(task))}"
                    >{taskSource(task)}</span
                  ></Badge
                ></td
              ><td
                ><Badge
                  variant={stateBadgeVariant(task.state)}
                  size="sm"
                  text={task.state}
                  title={task.error_message || ''}
                />
                {#if task.error_message}
                  <div class="error-preview" title={task.error_message}>
                    {task.error_message.slice(0, 40)}...
                  </div>
                {/if}</td
              ><td class="size-cell">{formatBytes(task.size)}</td><td
                ><div class="progress-cell-v2">
                  <div
                    class="progress-bar-v2 u083-trk"
                    class:is-det={!isIndeterminateTrack(task.state, task.progress)}
                    class:is-done={task.state === 'COMPLETED'}
                  >
                    <span class="u083-seg a" aria-hidden="true"></span>
                    <span class="u083-seg b" aria-hidden="true"></span>
                    <div
                      class="progress-fill-v2 u083-fill"
                      style="--progress:{task.progress}%;--bar-color:{stateColor};"
                    ></div>
                  </div>
                  <span class="progress-text-v2">{task.progress.toFixed(1)}%</span>
                </div></td
              ><td class="speed-cell">{active && task.speed ? formatSpeed(task.speed) : '--'}</td
              ><td class="eta-cell">{active && task.eta ? formatETA(task.eta) : '--'}</td><td
                class="date-cell">{formatAddedDate(task.created_at)}</td
              ></tr
            >
          {/if}
        {/each}
      {/if}
    </tbody>
  </table>
</div>

<div class="pagination-footer-v2">
  <span class="page-info-v2">{paginationInfo()}</span>
  <div class="page-controls">
    <button
      class="icon-btn-tiny"
      aria-label="Previous page"
      disabled={currentPage === 1}
      onclick={() => onPage(currentPage - 1)}
      ><span class="material-icons" aria-hidden="true">chevron_left</span></button
    >
    <div class="page-indicator">{currentPage} / {totalPages}</div>
    <button
      class="icon-btn-tiny"
      aria-label="Next page"
      disabled={currentPage === totalPages}
      onclick={() => onPage(currentPage + 1)}
      ><span class="material-icons" aria-hidden="true">chevron_right</span></button
    >
  </div>
</div>

<style>
  .table-wrapper {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scroll-padding-top: 49px;
    scrollbar-color: color-mix(in srgb, var(--cui-primary) 35%, transparent) transparent;
    scrollbar-width: thin;
  }
  .data-table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }
  .data-table.hide-source :is(th, td):nth-child(2),
  .data-table.hide-status :is(th, td):nth-child(3),
  .data-table.hide-size :is(th, td):nth-child(4),
  .data-table.hide-progress :is(th, td):nth-child(5),
  .data-table.hide-speed :is(th, td):nth-child(6),
  .data-table.hide-eta :is(th, td):nth-child(7),
  .data-table.hide-added :is(th, td):nth-child(8) {
    display: none;
  }
  .data-table.hide-source.hide-status.hide-size.hide-progress.hide-speed.hide-eta.hide-added
    :is(th, td):first-child {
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
    min-height: var(--cui-touch-min);
    align-items: center;
    gap: 6px;
    margin: -0.75rem -1rem;
    padding: 0.75rem 1rem;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-transform: inherit;
    letter-spacing: inherit;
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
    padding: 0.5rem 0.75rem;
    gap: 0.45rem;
  }
  .status-dropdown-wrapper {
    position: relative;
    display: block;
    width: 100%;
    max-width: 164px;
    min-width: 0;
  }
  .status-dropdown-trigger {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.32rem 0.55rem;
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
    font-size: 0.5rem;
    padding: 2px 5px;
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
  .data-table tr.transfer-row {
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
    cursor: pointer;
  }
  .data-table tr.transfer-row:hover {
    background: var(--cui-surface-hover);
  }
  .data-table tr.error-row {
    background: color-mix(in srgb, var(--cui-danger) 6%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--cui-danger) 24%, transparent);
  }
  .data-table tr.error-row:hover {
    background: color-mix(in srgb, var(--cui-danger) 11%, transparent);
  }
  .data-table tr.selected-row {
    background: var(--cui-surface-selected);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--cui-primary) 34%, transparent);
  }
  .data-table tr.selected-row.error-row {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--cui-danger) 40%, transparent);
  }
  .data-table tr.just-completed {
    animation: completion-celebrate 1.5s ease-out;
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
  .batch-child-row {
    background: var(--cui-surface-1);
  }
  .batch-child-row:hover {
    background: var(--cui-surface-hover) !important;
  }
  .batch-child-filename {
    padding-left: 2.5rem !important;
  }
  .season-row {
    height: 38px;
    background: color-mix(in srgb, var(--cui-primary) 3%, var(--cui-surface-1));
  }
  .season-row:hover {
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-1));
  }
  .season-row td {
    padding: 0 !important;
  }
  .season-name {
    width: 100%;
    height: 38px;
    padding-left: 2rem !important;
    gap: 0.5rem;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }
  .season-name .material-icons {
    font-size: 16px;
    color: var(--cui-primary);
  }
  .season-name strong {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }
  .season-name span:last-child {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.62rem;
    color: var(--cui-text-tertiary);
  }
  .episode-title {
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .episode-filename {
    display: block;
    flex-basis: 100%;
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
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
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    font-size: 0.66rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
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
    color: var(--cui-text-tertiary);
    font-size: 0.8rem;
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
    .data-table tr.transfer-row,
    .progress-fill-v2,
    .sort-icon,
    .expand-icon,
    .icon-btn-tiny,
    .status-dropdown-trigger,
    .dropdown-arrow {
      transition: none !important;
    }
    .data-table tr.just-completed {
      animation: none !important;
    }
  }
  .pagination-footer-v2 {
    flex-shrink: 0;
    position: relative;
    z-index: 12;
    padding: 0.5rem 1.25rem;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 1.5rem;
    border-top: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }
  .page-info-v2 {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.7rem;
    color: var(--cui-text-tertiary);
    letter-spacing: 0.05em;
    font-weight: 700;
  }
  .page-controls {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    background: var(--cui-surface-hover);
    padding: 4px;
    border-radius: 8px;
    border: 1px solid var(--cui-glass-border);
  }
  .page-indicator {
    padding: 0 0.5rem;
    font-weight: 800;
    font-size: 0.7rem;
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .icon-btn-tiny {
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    background: transparent;
    border: none;
    border-radius: 4px;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .icon-btn-tiny:hover:not(:disabled) {
    background: var(--cui-surface-active);
    color: var(--cui-text-primary);
  }
  .icon-btn-tiny:disabled {
    opacity: 0.3;
    cursor: not-allowed;
  }
  .icon-btn-tiny .material-icons {
    font-size: 14px;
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
