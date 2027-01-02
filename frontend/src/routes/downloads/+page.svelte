<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import {
    downloadStore,
    type DownloadState,
    type DownloadTask,
    type PaginationState,
  } from '$lib/stores/downloads.svelte';
  import {
    ensureRealtimeStatusSync,
    isRealtimeConnected,
    realtimeConnectionIndicator,
    reconnectRealtime,
  } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';
  import { appendTvTmdbSource } from '$lib/utils/tvRoute';
  import { loadMediaPosterIndex, type MediaPosterIndex } from '$lib/utils/mediaPosterLookup';
  import {
    buildTitleBatchGroups,
    filterBatchGroups,
    seasonToBatchGroup,
    titleGroupsToDisplayRows,
    type BatchSubItem,
  } from '$lib/components/downloads/batchHierarchy';
  import {
    countSources,
    getDefaultSortDirection,
    isDebridTask,
    isTorrentTask,
    parseSourceFilter,
    resolveBatchMediaInfoPath,
    sortDisplayRows,
    type BatchDeleteTarget,
    type BatchGroup,
    type ContextMenuPosition,
    type DisplayRow,
    type SortColumn,
    type SourceFilter,
    type StatusFilter,
  } from '$lib/components/downloads/downloadsHelpers';
  import DownloadsToolbar from '$lib/components/downloads/DownloadsToolbar.svelte';
  import DownloadsTable from '$lib/components/downloads/DownloadsTable.svelte';
  import DownloadsMobileView from '$lib/components/downloads/DownloadsMobileView.svelte';
  import DownloadsContextMenus from '$lib/components/downloads/DownloadsContextMenus.svelte';
  import DownloadsModals from '$lib/components/downloads/DownloadsModals.svelte';
  import EvaluateDownloadModal from '$lib/components/downloads/EvaluateDownloadModal.svelte';

  type DownloadAction = 'pause' | 'resume' | 'delete' | 'retry' | 'redownload';
  type BatchAction = 'pause' | 'resume' | 'retry' | 'redownload' | 'delete';

  // Filters
  let searchQuery = $state('');
  let statusFilter = $state<StatusFilter>('ALL');
  let sourceFilter = $state<SourceFilter>('ALL');

  // Columns (Filename is always visible)
  let visibleColumns = new SvelteSet([
    'Filename',
    'Source',
    'Status',
    'Size',
    'Progress',
    'Speed',
    'ETA',
    'Date added',
  ]);

  // Row selection, multi-select checkboxes, and completion highlight
  let selectedRowId = $state<string | null>(null);
  let selectedTaskIds = new SvelteSet<string>();
  let justCompletedIds = $state(new Set<string>());
  const previousStates = $state(new Map<string, DownloadState>());

  // Batch expansion (desktop) and mobile cards
  let expandedBatches = $state(new Set<string>());
  let expandedMobileCardId = $state<string | null>(null);
  let expandedMobileBatches = $state(new Set<string>());

  // Modals
  let deleteConfirmTask = $state<DownloadTask | null>(null);
  let deleteConfirmBatch = $state<BatchDeleteTarget | null>(null);
  let detailsTask = $state<DownloadTask | null>(null);
  let detailsBatch = $state<BatchGroup | null>(null);
  let evaluateTask = $state<DownloadTask | null>(null);

  // Context menus
  let contextMenuId = $state<string | null>(null);
  let contextSubItem = $state<BatchSubItem | null>(null);
  let contextMenuPos = $state<ContextMenuPosition>({ x: 0, y: 0 });
  let batchContextMenu = $state<BatchGroup | null>(null);
  let batchContextMenuPos = $state<ContextMenuPosition>({ x: 0, y: 0 });
  let posterIndex = $state<MediaPosterIndex | null>(null);

  // Long press (mobile context menus)
  let longPressTimer: ReturnType<typeof setTimeout> | null = null;
  let longPressPointerId: number | null = null;
  let longPressStart = { x: 0, y: 0 };
  let longPressFired = $state(false);

  let filterCounts = $derived(downloadStore.statusCounts);
  let sourceCounts = $derived(countSources(downloadStore.allTaskList, []));

  let sortBy = $derived(downloadStore.pagination.sortBy as SortColumn);
  let sortDir = $derived(downloadStore.pagination.sortDir);
  let titleBatchGroups = $derived(buildTitleBatchGroups(downloadStore.allTaskList, sourceFilter));
  let filteredBatches = $derived(filterBatchGroups(titleBatchGroups, searchQuery, statusFilter));
  let mediaRecordCount = $derived(filteredBatches.length);
  let allDisplayRows = $derived<DisplayRow[]>(titleGroupsToDisplayRows(filteredBatches, statusFilter));
  let sortedDisplayRows = $derived(sortDisplayRows(allDisplayRows, sortBy, sortDir));
  let pageSize = $derived(downloadStore.pagination.limit || 12);
  let totalFilteredRows = $derived(sortedDisplayRows.length);
  let totalPages = $derived(Math.max(1, Math.ceil(totalFilteredRows / pageSize)));
  let effectivePage = $derived(Math.min(Math.max(1, downloadStore.pagination.page), totalPages));
  let pagedDisplayRows = $derived(
    sortedDisplayRows.slice((effectivePage - 1) * pageSize, effectivePage * pageSize),
  );
  /** All unique tasks across every Title Batch (context menu & live detail lookup). */
  let allDownloads = $derived(downloadStore.allTaskList);
  let liveDetailsTask = $derived(
    detailsTask ? (allDownloads.find((task) => task.id === detailsTask!.id) ?? detailsTask) : null,
  );
  let liveEvaluateTask = $derived(
    evaluateTask
      ? (allDownloads.find((task) => task.id === evaluateTask!.id) ?? evaluateTask)
      : null,
  );
  let liveDetailsBatch = $derived.by(() => {
    if (!detailsBatch) return null;
    const direct = filteredBatches.find((g) => g.batchId === detailsBatch!.batchId);
    if (direct) return direct;
    // Season sub-group lookup (`<seriesBatchId>:s:<season>`)
    for (const g of filteredBatches) {
      const season = g.seasons?.find((s) => s.key === detailsBatch!.batchId);
      if (season) return seasonToBatchGroup(g, season);
    }
    return detailsBatch;
  });

  let lastSearchQuery = '';
  $effect(() => {
    if (searchQuery !== lastSearchQuery) {
      lastSearchQuery = searchQuery;
      if (downloadStore.pagination.page !== 1) {
        void downloadStore.setPage(1);
      }
    }
  });

  // Flash rows that just transitioned to COMPLETED & prune stale selections
  $effect(() => {
    const validIds = new Set(downloadStore.allTaskList.map((t) => t.id));
    for (const selectedId of [...selectedTaskIds]) {
      if (!validIds.has(selectedId)) selectedTaskIds.delete(selectedId);
    }
    for (const task of downloadStore.allTaskList) {
      const previous = previousStates.get(task.id);
      if (previous && previous !== 'COMPLETED' && task.state === 'COMPLETED') {
        justCompletedIds = new Set([...justCompletedIds, task.id]);
        setTimeout(() => {
          justCompletedIds = new Set([...justCompletedIds].filter((id) => id !== task.id));
        }, 1500);
      }
      previousStates.set(task.id, task.state);
    }
  });

  onMount(() => {
    pageHeader.set({ kind: 'title', icon: 'download', title: 'Downloads' });
    ensureRealtimeStatusSync();
    downloadStore.initWebSocket();
    void loadMediaPosterIndex().then((idx) => {
      posterIndex = idx;
    });
    const storedStatus = downloadStore.pagination.statusFilter;
    statusFilter = storedStatus || 'ALL';
    sourceFilter = parseSourceFilter($page.url.searchParams.get('source'));
    downloadStore.pagination = {
      ...downloadStore.pagination,
      sourceFilter: sourceFilter === 'ALL' ? null : sourceFilter,
    };

    // ?task=<id> deep link: expand its Title Batch, switch to its page, select & scroll
    const taskId = $page.url.searchParams.get('task');
    downloadStore
      .fetchBatches()
      .then(() => {
        if (!taskId || !downloadStore.allTaskList.some((task) => task.id === taskId)) return;
        const rowIdx = sortedDisplayRows.findIndex((row) =>
          row.kind === 'batch'
            ? row.group.downloads.some((d) => d.id === taskId)
            : row.download.id === taskId,
        );
        if (rowIdx >= 0) {
          const targetRow = sortedDisplayRows[rowIdx]!;
          if (targetRow.kind === 'batch') {
            expandedBatches = new Set([...expandedBatches, targetRow.group.batchId]);
            expandedMobileBatches = new Set([...expandedMobileBatches, targetRow.group.batchId]);
          }
          const targetPage = Math.floor(rowIdx / pageSize) + 1;
          if (targetPage !== effectivePage) void downloadStore.setPage(targetPage);
        }
        selectedRowId = taskId;
        requestAnimationFrame(() =>
          document
            .querySelector(`[data-download-id="${CSS.escape(taskId)}"]`)
            ?.scrollIntoView({ block: 'center' }),
        );
      })
      .catch((err) => console.error('[Downloads] Failed to refresh on mount:', err));
  });

  function applyStatusFilter(status: string) {
    if (statusFilter !== status) {
      clearSelection();
      hideContextMenu();
      detailsBatch = null;
    }
    statusFilter = status;
    downloadStore.setStatusFilter(status === 'ALL' ? null : (status as DownloadState));
  }

  function applySourceFilter(source: string, updateUrl = true) {
    const next = parseSourceFilter(source);
    sourceFilter = next;
    if (updateUrl) {
      const url = new URL($page.url);
      if (next === 'ALL') url.searchParams.delete('source');
      else url.searchParams.set('source', next);
      // eslint-disable-next-line svelte/no-navigation-without-resolve -- preserving query string on resolved /downloads route
      goto(`${resolve('/downloads')}${url.search}`, {
        replaceState: true,
        noScroll: true,
        keepFocus: true,
      });
    }
    downloadStore.setSourceFilter(next === 'ALL' ? null : next);
  }

  function toggleSort(column: SortColumn) {
    const currentSortBy = downloadStore.pagination.sortBy as SortColumn;
    const currentSortDir = downloadStore.pagination.sortDir;
    const nextDir =
      currentSortBy === column
        ? currentSortDir === 'asc'
          ? 'desc'
          : 'asc'
        : getDefaultSortDirection(column);
    void downloadStore.setSort(column as PaginationState['sortBy'], nextDir);
  }

  function setPage(p: number) {
    const clamped = Math.min(Math.max(1, Math.trunc(p)), totalPages);
    if (clamped !== downloadStore.pagination.page) {
      void downloadStore.setPage(clamped);
    }
  }

  function setPageSize(size: number) {
    void downloadStore.setLimit(size);
  }

  function toggleColumn(column: string) {
    if (visibleColumns.has(column)) visibleColumns.delete(column);
    else visibleColumns.add(column);
  }

  function hideContextMenu() {
    contextMenuId = null;
    contextSubItem = null;
    batchContextMenu = null;
  }

  function showContextMenu(e: MouseEvent, id: string, subItem?: BatchSubItem) {
    e.preventDefault();
    e.stopPropagation();
    batchContextMenu = null;
    contextMenuId = id;
    contextSubItem = subItem ?? null;
    contextMenuPos = { x: e.clientX, y: e.clientY };
  }

  function showBatchContextMenu(e: MouseEvent, group: BatchGroup) {
    e.preventDefault();
    e.stopPropagation();
    contextMenuId = null;
    contextSubItem = null;
    batchContextMenu = group;
    batchContextMenuPos = { x: e.clientX, y: e.clientY };
  }

  async function copyFilePath(filePath: string) {
    const ok = await copyToClipboard(filePath);
    if (ok) toasts.success('File path copied');
    else toasts.error('Failed to copy file path');
  }

  function toggleTaskSelect(ids: string[]) {
    if (ids.length === 0) return;
    const allSelected = ids.every((id) => selectedTaskIds.has(id));
    if (allSelected) {
      for (const id of ids) selectedTaskIds.delete(id);
    } else {
      for (const id of ids) selectedTaskIds.add(id);
    }
  }

  function clearSelection() {
    selectedTaskIds.clear();
  }

  async function runSelectedBulk(action: 'resume' | 'pause' | 'retry' | 'delete') {
    const ids = [...selectedTaskIds];
    if (ids.length === 0) return;
    if (action === 'delete') {
      deleteConfirmBatch = {
        batchId: 'bulk-selection',
        batchName: `${ids.length} selected ${ids.length === 1 ? 'download' : 'downloads'}`,
        itemCount: ids.length,
        taskIds: ids,
      };
      return;
    }
    if (action === 'pause') await downloadStore.pauseBatch('bulk-selection', ids);
    else if (action === 'resume') await downloadStore.resumeBatch('bulk-selection', ids);
    else if (action === 'retry') await downloadStore.retryBatch('bulk-selection', ids);
  }

  async function handleAction(action: DownloadAction, id: string) {
    const actions = {
      pause: () => downloadStore.pauseDownload(id),
      resume: () => downloadStore.resumeDownload(id),
      delete: () => downloadStore.deleteDownload(id),
      retry: () => downloadStore.retryDownload(id),
      redownload: () => downloadStore.redownload(id),
    };
    const run = actions[action];
    if (!run) return;
    await run();
    hideContextMenu();
  }

  async function handleBatchAction(action: BatchAction, group: BatchGroup) {
    const memberIds = group.actionTaskIds ?? group.downloads.map((t) => t.id);
    if (!memberIds.length) return;
    try {
      if (action === 'delete') {
        deleteConfirmBatch = {
          batchId: group.batchId,
          batchName: group.batchName,
          itemCount: memberIds.length,
          taskIds: memberIds,
        };
        hideContextMenu();
        return;
      }
      if (action === 'pause') {
        await downloadStore.pauseBatch(group.batchId, memberIds);
      } else if (action === 'resume') {
        await downloadStore.resumeBatch(group.batchId, memberIds);
      } else if (action === 'retry') {
        await downloadStore.retryBatch(group.batchId, memberIds);
      } else if (action === 'redownload') {
        await downloadStore.redownloadBatch(group.batchId, memberIds);
      }
    } catch (err) {
      toasts.error(`Batch action failed: ${err}`);
    }
    hideContextMenu();
  }

  /** Copy what identifies the source: info hash for torrents/debrid, host link otherwise. */
  async function copySafeSource(task: DownloadTask) {
    const hash = task.info_hash || task.external_id;
    if (isTorrentTask(task) || isDebridTask(task)) {
      if (hash) {
        if (await copyToClipboard(hash)) toasts.success('Info hash copied');
        else toasts.error('Failed to copy info hash');
        return;
      }
      if (isTorrentTask(task)) {
        toasts.error('Info hash is not available yet');
        return;
      }
      const fallback = task.external_provider || task.url || '';
      if (fallback && (await copyToClipboard(fallback))) toasts.success('Debrid source copied');
      else toasts.error('No copyable source identifier');
      return;
    }
    const target = task.original_url || task.url || '';
    if (!target) {
      toasts.error('Source link is redacted on the server');
      return;
    }
    if (await copyToClipboard(target)) toasts.success('Source host copied');
    else toasts.error('Failed to copy source host');
  }

  async function copyError(message: string) {
    if (await copyToClipboard(message)) toasts.success('Error message copied to clipboard');
    else toasts.error('Failed to copy error message');
    hideContextMenu();
  }

  function openMediaInfo(task: DownloadTask) {
    if (!task.info_path) {
      toasts.error('No media info available for this download');
      return;
    }
    window.location.href = task.info_path;
  }

  function openBatchMediaInfo(group: BatchGroup) {
    hideContextMenu();
    const target = resolveBatchMediaInfoPath(group);
    if (!target) {
      toasts.error('No media info available for this batch');
      return;
    }
    if (target.kind === 'collection') {
      void goto(resolve('/collection/[id]', { id: target.id }));
    } else if (target.kind === 'tv') {
      const base = resolve('/tv/[id]', { id: target.id });
      // eslint-disable-next-line svelte/no-navigation-without-resolve -- preserving source=tmdb query on resolved /tv/[id] route
      void goto(target.source === 'tmdb' ? appendTvTmdbSource(base) : base);
    } else {
      void goto(resolve('/movie/[id]', { id: target.id }));
    }
  }

  const pauseAll = () => downloadStore.pauseAll();
  const resumeAll = () => downloadStore.resumeAll();

  async function confirmDelete() {
    if (!deleteConfirmTask) return;
    const id = deleteConfirmTask.id;
    deleteConfirmTask = null;
    await downloadStore.deleteDownload(id);
  }

  async function confirmBatchDelete() {
    if (!deleteConfirmBatch) return;
    const { batchId, taskIds } = deleteConfirmBatch;
    deleteConfirmBatch = null;
    await downloadStore.deleteBatch(batchId, taskIds);
    if (taskIds) {
      for (const id of taskIds) selectedTaskIds.delete(id);
    }
  }

  function toggleBatch(batchId: string) {
    if (expandedBatches.has(batchId)) {
      expandedBatches = new Set([...expandedBatches].filter((id) => id !== batchId));
    } else {
      expandedBatches = new Set([...expandedBatches, batchId]);
    }
  }

  function toggleMobileBatch(batchId: string) {
    if (expandedMobileBatches.has(batchId)) {
      expandedMobileBatches = new Set([...expandedMobileBatches].filter((id) => id !== batchId));
    } else {
      expandedMobileBatches = new Set([...expandedMobileBatches, batchId]);
    }
  }

  function toggleMobileCard(id: string) {
    expandedMobileCardId = expandedMobileCardId === id ? null : id;
  }

  /** Start a 500ms long press that opens a context menu at the press point. */
  function startLongPress(e: PointerEvent, open: (e: MouseEvent) => void) {
    const control = (e.target as Element | null)?.closest('button, a, input, select, textarea');
    if (control && control !== e.currentTarget) return;
    if (longPressPointerId !== null) {
      cancelLongPress();
      return;
    }
    if (!e.isPrimary) return;
    longPressFired = false;
    longPressPointerId = e.pointerId;
    longPressStart = { x: e.clientX, y: e.clientY };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    longPressTimer = setTimeout(() => {
      longPressTimer = null;
      longPressFired = true;
      open({
        clientX: longPressStart.x,
        clientY: longPressStart.y,
        preventDefault: () => {},
        stopPropagation: () => {},
      } as MouseEvent);
    }, 500);
  }

  /** Moving more than 10px cancels the long press. */
  function moveLongPress(e: PointerEvent) {
    if (e.pointerId !== longPressPointerId) return;
    if (Math.hypot(e.clientX - longPressStart.x, e.clientY - longPressStart.y) <= 10) return;
    cancelLongPress();
  }

  function cancelLongPress(e?: PointerEvent) {
    if (e && e.pointerId !== longPressPointerId) return;
    if (longPressTimer) clearTimeout(longPressTimer);
    longPressTimer = null;
    longPressPointerId = null;
  }

  function resetLongPressFired() {
    longPressFired = false;
  }

  onMount(() => {
    const onScroll = () => cancelLongPress();
    window.addEventListener('scroll', onScroll, true);
    return () => window.removeEventListener('scroll', onScroll, true);
  });

  function isEditableTarget(target: EventTarget | null): boolean {
    if (!(target instanceof Element)) return false;
    return !!target.closest('input, textarea, select, button, a, [contenteditable="true"]');
  }

  // Keyboard shortcuts on visible download rows on the current page
  function handleKeyboard(e: KeyboardEvent) {
    // Never intercept browser/system chords (Ctrl+R etc.) or events already handled.
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || e.isComposing) return;
    if (!(e.target instanceof HTMLElement) || !e.target.closest('.data-table')) return;
    if (isEditableTarget(e.target) || document.querySelector('dialog[open], .modal-panel')) return;
    const table = e.target.closest('.data-table')!;
    const list = pagedDisplayRows.flatMap((row) =>
      row.kind === 'download'
        ? row.showJob === false ? [] : [row.download]
        : expandedBatches.has(row.group.batchId)
          ? row.group.downloads.filter(({ id }) => row.group.actionTaskIds?.includes(id) ?? true)
          : [],
    ).filter((task) => table.querySelector(`[data-download-id="${CSS.escape(task.id)}"]`));
    if (!list.length) return;
    const index = selectedRowId ? list.findIndex((task) => task.id === selectedRowId) : -1;

    function selectRow(id: string) {
      selectedRowId = id;
      table.querySelector<HTMLElement>(`[data-download-id="${CSS.escape(id)}"]`)?.focus();
    }
    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        if (index < list.length - 1) selectRow(list[index + 1].id);
        else if (index === -1) selectRow(list[0].id);
        break;
      case 'ArrowUp':
        e.preventDefault();
        if (index > 0) selectRow(list[index - 1].id);
        break;
      case ' ': {
        e.preventDefault();
        if (selectedRowId) {
          const task = list.find((t) => t.id === selectedRowId);
          if (task?.state === 'DOWNLOADING' || task?.state === 'STARTING')
            handleAction('pause', selectedRowId);
          else if (task?.state === 'PAUSED' || task?.state === 'QUEUED')
            handleAction('resume', selectedRowId);
        }
        break;
      }
      case 'Delete':
      case 'Backspace': {
        e.preventDefault();
        if (selectedRowId) {
          const task = list.find((t) => t.id === selectedRowId);
          if (task) deleteConfirmTask = task;
        }
        break;
      }
      case 'e':
      case 'E': {
        // Cycle through failed downloads
        e.preventDefault();
        const failed = list.filter((t) => t.state === 'FAILED');
        if (failed.length) {
          const current = selectedRowId ? failed.findIndex((t) => t.id === selectedRowId) : -1;
          const next = (current + 1) % failed.length;
          selectRow(failed[next].id);
          toasts.info(`Error ${next + 1} of ${failed.length}`);
        }
        break;
      }
      case 'r':
      case 'R':
        e.preventDefault();
        if (selectedRowId && list.find((t) => t.id === selectedRowId)?.state === 'FAILED') {
          handleAction('retry', selectedRowId);
        }
        break;
      case 'b': {
        e.preventDefault();
        if (selectedRowId) {
          const batch = filteredBatches.find((group) =>
            group.downloads.some((d) => d.id === selectedRowId),
          );
          if (batch) {
            toggleBatch(batch.batchId);
            toasts.info(expandedBatches.has(batch.batchId) ? 'Batch expanded' : 'Batch collapsed');
          }
        }
        break;
      }
      case 'B': {
        e.preventDefault();
        if (selectedRowId) {
          const batch = filteredBatches.find((group) =>
            group.downloads.some((d) => d.id === selectedRowId),
          );
          if (batch) {
            const memberIds = batch.actionTaskIds ?? batch.downloads.map((d) => d.id);
            if (!memberIds.length) break;
            if (batch.pausedCount > 0) {
              void downloadStore.resumeBatch(batch.batchId, memberIds);
            } else if (batch.activeCount > 0 || batch.queuedCount > 0) {
              void downloadStore.pauseBatch(batch.batchId, memberIds);
            }
          }
        }
        break;
      }
      case 'Escape':
        selectedRowId = null;
        clearSelection();
        hideContextMenu();
        break;
    }
  }
</script>

<svelte:window
  onclick={hideContextMenu}
  oncontextmenu={(e) => {
    if (!e.defaultPrevented) hideContextMenu();
  }}
  onkeydown={(e) => {
    handleKeyboard(e);
    if (e.key === 'Escape') hideContextMenu();
  }}
/>

<svelte:head>
  <title>Downloads - Flasharr</title>
</svelte:head>

<div class="downloads-container" role="region" aria-label="Downloads queue">
  <span
    class="sr-only"
    role="status"
    aria-live="polite"
    aria-label={`${mediaRecordCount} top-level media records`}>{mediaRecordCount} media</span
  >

  <div class="section-box">
    <DownloadsToolbar
      loading={downloadStore.loading}
      readOnly={authStore.isViewer}
      connectionText={$realtimeConnectionIndicator.text}
      connected={$isRealtimeConnected}
      onReconnect={() => {
        downloadStore.initWebSocket();
        reconnectRealtime();
      }}
      onResumeAll={resumeAll}
      onPauseAll={pauseAll}
      onRefresh={() => downloadStore.fetchAll()}
      onAddDownload={() => ui.openAddDownload()}
      selectedCount={selectedTaskIds.size}
      onBulkResume={() => runSelectedBulk('resume')}
      onBulkPause={() => runSelectedBulk('pause')}
      onBulkRetry={() => runSelectedBulk('retry')}
      onBulkDelete={() => runSelectedBulk('delete')}
      onClearSelection={clearSelection}
      {visibleColumns}
      onToggleColumn={toggleColumn}
      bind:searchQuery
    />

    {#if downloadStore.error}
      <div class="downloads-error" role="alert">
        <span>Couldn’t refresh downloads. {downloadStore.error}</span>
        <button class="cui-button" onclick={() => downloadStore.fetchAll()}>Retry</button>
      </div>
    {/if}
    <DownloadsTable
      displayRows={pagedDisplayRows}
      {posterIndex}
      {visibleColumns}
      {expandedBatches}
      {selectedRowId}
      {selectedTaskIds}
      {justCompletedIds}
      {statusFilter}
      {sourceFilter}
      {searchQuery}
      {filterCounts}
      {sourceCounts}
      loading={downloadStore.loading}
      error={downloadStore.error}
      currentPage={effectivePage}
      {totalPages}
      totalItems={totalFilteredRows}
      {pageSize}
      {sortBy}
      {sortDir}
      onSort={toggleSort}
      onSourceFilter={applySourceFilter}
      onStatusFilter={applyStatusFilter}
      onRowSelect={(id) => (selectedRowId = id)}
      onClearStatus={() => applyStatusFilter('ALL')}
      onClearSearch={() => (searchQuery = '')}
      onPage={setPage}
      onPageSizeChange={setPageSize}
      onToggleBatch={toggleBatch}
      onToggleTaskSelect={toggleTaskSelect}
      onShowTaskDetails={(task) => (detailsTask = task)}
      onEvaluateTask={(task) => {
        evaluateTask = task;
        hideContextMenu();
      }}
      onRetryFileImport={(id, name) => {
        void downloadStore.retryFileImport(id, name);
      }}
      onBatchContextMenu={showBatchContextMenu}
      onDownloadContextMenu={showContextMenu}
    />
    <DownloadsMobileView
      displayRows={pagedDisplayRows}
      {expandedMobileCardId}
      {expandedMobileBatches}
      {statusFilter}
      {searchQuery}
      {filterCounts}
      {longPressFired}
      currentPage={effectivePage}
      {totalPages}
      totalItems={totalFilteredRows}
      {pageSize}
      onStatusFilter={applyStatusFilter}
      onToggleMobileCard={toggleMobileCard}
      onToggleMobileBatch={toggleMobileBatch}
      onStartCardLongPress={(e, id) => startLongPress(e, (me) => showContextMenu(me, id))}
      onBatchContextMenu={showBatchContextMenu}
      onStartBatchLongPress={(e, group) =>
        startLongPress(e, (me) => showBatchContextMenu(me, group))}
      onMoveLongPress={moveLongPress}
      onCancelLongPress={cancelLongPress}
      onAction={handleAction}
      onOpenInfo={openMediaInfo}
      onShowTaskDetails={(task) => (detailsTask = task)}
      onEvaluateTask={(task) => {
        evaluateTask = task;
        hideContextMenu();
      }}
      onRetryFileImport={(id, name) => {
        void downloadStore.retryFileImport(id, name);
      }}
      onShowDeleteConfirm={(task) => (deleteConfirmTask = task)}
      onCopySafeSource={copySafeSource}
      onCopyError={copyError}
      onPage={setPage}
      onPageSizeChange={setPageSize}
      onResumeAll={resumeAll}
      onPauseAll={pauseAll}
      onRefresh={() => downloadStore.fetchAll()}
      onLongPressFiredReset={resetLongPressFired}
    />
  </div>
</div>

<DownloadsContextMenus
  {contextMenuId}
  readOnly={authStore.isViewer}
  {contextSubItem}
  {contextMenuPos}
  {batchContextMenu}
  {batchContextMenuPos}
  {allDownloads}
  onAction={handleAction}
  onOpenInfo={openMediaInfo}
  onShowTaskDetails={(task) => {
    detailsTask = task;
    hideContextMenu();
  }}
  onEvaluateTask={(task) => {
    evaluateTask = task;
    hideContextMenu();
  }}
  onRetryFileImport={(id, name) => {
    void downloadStore.retryFileImport(id, name);
    hideContextMenu();
  }}
  onReannounceTorrent={(id) => {
    void downloadStore.reannounceTorrent(id);
    hideContextMenu();
  }}
  onRecheckTorrent={(id) => {
    void downloadStore.recheckTorrent(id);
    hideContextMenu();
  }}
  onStopSeedingTorrent={(id) => {
    void downloadStore.stopSeedingTorrent(id);
    hideContextMenu();
  }}
  onCopyMagnetLink={(task) => {
    if (!task.info_hash) return;
    const dn = encodeURIComponent(task.filename || task.tmdb_title || task.info_hash);
    const magnet = `magnet:?xt=urn:btih:${task.info_hash}&dn=${dn}`;
    void copyToClipboard(magnet).then((ok) =>
      ok ? toasts.success('Magnet link copied') : toasts.error('Failed to copy magnet link'),
    );
  }}
  onCopyFilePath={(filePath) => {
    void copyFilePath(filePath);
    hideContextMenu();
  }}
  onCopySafeSource={(task) => {
    copySafeSource(task);
  }}
  onCopyError={copyError}
  onShowDeleteConfirm={(task) => {
    deleteConfirmTask = task;
    hideContextMenu();
  }}
  onBatchAction={handleBatchAction}
  onShowBatchDetails={(batch) => {
    detailsBatch = batch;
    hideContextMenu();
  }}
  onOpenBatchInfo={openBatchMediaInfo}
  onHide={hideContextMenu}
/>

<DownloadsModals
  {deleteConfirmTask}
  {deleteConfirmBatch}
  detailsTask={liveDetailsTask}
  detailsBatch={liveDetailsBatch}
  readOnly={authStore.isViewer}
  onHideDeleteConfirm={() => (deleteConfirmTask = null)}
  onHideBatchDeleteConfirm={() => (deleteConfirmBatch = null)}
  onHideTaskDetails={() => (detailsTask = null)}
  onHideBatchDetails={() => (detailsBatch = null)}
  onConfirmDelete={confirmDelete}
  onConfirmBatchDelete={confirmBatchDelete}
  onBatchAction={handleBatchAction}
  onCopySafeSource={copySafeSource}
  onOpenInfo={openMediaInfo}
  onOpenBatchInfo={openBatchMediaInfo}
  onEvaluateTask={(task) => {
    evaluateTask = task;
    hideContextMenu();
  }}
/>

<EvaluateDownloadModal
  task={liveEvaluateTask}
  readOnly={authStore.isViewer}
  onClose={() => (evaluateTask = null)}
  onRequestDelete={(t) => {
    evaluateTask = null;
    deleteConfirmTask = t;
  }}
/>

<style>
  .downloads-container {
    padding: var(--cui-space-md) var(--cui-screen-margin) var(--cui-space-xl);
    min-height: 0;
    height: auto;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    overflow: visible;
  }
  .section-box {
    --section-edge: color-mix(in srgb, var(--cui-line-strong) 78%, var(--cui-primary) 16%);
    flex: none;
    height: auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background:
      linear-gradient(135deg, var(--section-edge) 0 9.8px, transparent 10.1px),
      linear-gradient(315deg, var(--section-edge) 0 9.8px, transparent 10.1px),
      linear-gradient(
          90deg,
          transparent,
          color-mix(in srgb, var(--cui-primary) 42%, transparent) 24% 76%,
          transparent
        )
        top center / 92% 1px no-repeat,
      linear-gradient(
        180deg,
        color-mix(in srgb, var(--cui-surface-3) 82%, var(--cui-info) 4%) 0%,
        color-mix(in srgb, var(--cui-surface-2) 86%, transparent) 100%
      );
    background-origin: border-box;
    backdrop-filter: blur(18px);
    border: 1px solid color-mix(in srgb, var(--cui-line-strong) 78%, var(--cui-primary) 12%);
    border-radius: 0;
    clip-path: var(--cui-chamfer-lg);
    box-shadow:
      0 18px 42px var(--cui-shadow-color-strong),
      inset 0 1px 0 color-mix(in srgb, var(--cui-text-primary) 8%, transparent);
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
  .downloads-error {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    overflow-wrap: anywhere;
    margin: var(--cui-space-sm) var(--cui-space-lg) 0;
    padding: var(--cui-space-sm) var(--cui-space-md);
    border: 1px solid var(--cui-tone-danger-border);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
    font-size: var(--cui-text-sm);
  }
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .downloads-container {
      padding: var(--cui-space-sm);
    }
    .downloads-container,
    .section-box {
      height: auto;
      overflow: visible;
    }
  }
</style>
