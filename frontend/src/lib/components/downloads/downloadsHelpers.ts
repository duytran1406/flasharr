/**
 * Pure helpers shared by the /downloads page and its components
 * (DownloadsTable, DownloadsMobileView, DownloadsContextMenus, DownloadsModals).
 *
 * Reconstructed from the 2026-09-02 build, where they are inlined into the
 * downloads page node (nodes/7). The file name is not attested anywhere;
 * it was chosen during the recovery.
 */
import { downloadStatusBadge, sourceBadge, type BadgeTone } from '@media-set/core-ui';
import type {
  BatchSummary,
  DisplayRowRef,
  DownloadState,
  DownloadTask,
} from '$lib/stores/downloads.svelte';
import type { BatchHierarchyKind, BatchSubItem, SeasonSubGroup } from './batchHierarchy';
import { aggregateQueueSource } from './mediaQueue';
import { appendTvTmdbSource, parseTvInfoPath, TV_TMDB_SOURCE } from '$lib/utils/tvRoute';

/** Status priority for urgency-based sorting (lower = more urgent). */
export const STATUS_PRIORITY: Record<string, number> = {
  FAILED: 1,
  CANCELLED: 2,
  DOWNLOADING: 3,
  EXTRACTING: 4,
  IMPORTING: 4.5,
  STARTING: 5,
  WAITING: 6,
  PAUSED: 7,
  QUEUED: 8,
  SKIPPED: 9,
  COMPLETED: 10,
};

/** `ALL` or a lowercase source key (`direct`, `fshare`, `torrent`, `torbox`). */
export type SourceFilter = 'ALL' | 'direct' | 'fshare' | 'torrent' | 'torbox';
/** `ALL` or an upper-case DownloadState. */
export type StatusFilter = 'ALL' | DownloadState | (string & {});
export type SortColumn =
  'added' | 'status' | 'source' | 'filename' | 'size' | 'progress' | 'speed' | 'eta';
export type SortDirection = 'asc' | 'desc';
export type PaginationItem = number | '...';

export const PAGE_SIZE_OPTIONS = [8, 16, 25, 50] as const;
export const DOWNLOAD_PAGE_SIZE_DEFAULT = 9;
export const DOWNLOAD_PAGE_SIZE_OPTIONS = [9, 18, 27, 50] as const;

export interface SourceCounts {
  all: number;
  fshare: number;
  torrent: number;
  torbox: number;
}

/** A batch summary joined with its hierarchical seasons / sub-items and underlying tasks. */
export interface BatchGroup {
  batchId: string;
  batchName: string;
  hierarchyKind?: BatchHierarchyKind;
  seasons?: SeasonSubGroup[];
  subItems?: BatchSubItem[];
  itemSummaryLabel?: string;
  downloads: DownloadTask[];
  /** Total count from the API (or unique member tasks) */
  totalItems: number;
  totalSize: number;
  downloaded: number;
  progress: number;
  speed: number;
  source: string;
  activeCount: number;
  completedCount: number;
  failedCount: number;
  pausedCount: number;
  queuedCount: number;
  createdAt: string;
}

export type DisplayRow =
  | { id: string; kind: 'batch'; group: BatchGroup }
  | { id: string; kind: 'download'; download: DownloadTask; subItems?: BatchSubItem[] };

export interface BatchStatus {
  state: string;
  color: string;
  icon: string;
}

/** Target of the batch / season / bulk delete confirmation. */
export interface BatchDeleteTarget {
  batchId: string;
  batchName: string;
  itemCount: number;
  /** Optional explicit task IDs when deleting a season sub-group or custom multi-selection. */
  taskIds?: string[];
}

export interface ContextMenuPosition {
  x: number;
  y: number;
}

export interface ContextMenuPlacement {
  left: number;
  top: number;
  originX: 'left' | 'right';
  originY: 'top' | 'bottom';
}

/**
 * Anchors a context menu directly at the pointer `(x, y)` in viewport coordinates.
 * Flips horizontally/vertically around the cursor only when the menu would overflow
 * the viewport edge, keeping a menu corner at the pointer whenever space permits.
 */
export function computeContextMenuPlacement(
  pointer: ContextMenuPosition,
  menuSize: { width: number; height: number },
  viewport: { width: number; height: number },
  margin = 10,
): ContextMenuPlacement {
  const maxLeft = Math.max(margin, viewport.width - menuSize.width - margin);
  const maxTop = Math.max(margin, viewport.height - menuSize.height - margin);

  let left = Math.max(margin, pointer.x);
  let originX: 'left' | 'right' = 'left';
  if (pointer.x + menuSize.width > viewport.width - margin) {
    const flippedX = pointer.x - menuSize.width;
    left = flippedX >= margin ? flippedX : maxLeft;
    originX = 'right';
  }

  let top = Math.max(margin, pointer.y);
  let originY: 'top' | 'bottom' = 'top';
  if (pointer.y + menuSize.height > viewport.height - margin) {
    const flippedY = pointer.y - menuSize.height;
    top = flippedY >= margin ? flippedY : maxTop;
    originY = 'bottom';
  }

  return { left, top, originX, originY };
}

export function getStateColor(state: string): string {
  if (state === 'COMPLETED') return 'var(--cui-secondary)';
  if (state === 'FAILED') return 'var(--cui-danger)';
  if (
    state === 'DOWNLOADING' ||
    state === 'EXTRACTING' ||
    state === 'STARTING' ||
    state === 'IMPORTING'
  )
    return 'var(--cui-primary)';
  if (state === 'QUEUED' || state === 'WAITING') return 'var(--cui-gold)';
  return 'var(--cui-text-tertiary)';
}

/** Leading-edge status line color for `CuiTableCell` in the Downloads table. */
export function downloadRowStatusColor(state: string): string {
  const s = state.trim().toUpperCase();
  if (s === 'FAILED') return 'var(--cui-danger)';
  if (s === 'DOWNLOADING') return 'var(--cui-primary)';
  if (
    s === 'STARTING' ||
    s === 'RESOLVING' ||
    s === 'EXTRACTING' ||
    s === 'IMPORTING' ||
    s === 'MIXED'
  ) {
    return 'var(--cui-accent)';
  }
  if (s === 'QUEUED' || s === 'WAITING') return 'var(--cui-info)';
  if (s === 'PAUSED') return 'var(--cui-warning)';
  if (s === 'COMPLETED' || s === 'IMPORTED' || s === 'SEEDING') return 'var(--cui-success)';
  if (s === 'CANCELLED' || s === 'SKIPPED') return 'var(--cui-text-tertiary)';
  return 'var(--cui-primary)';
}

/** Semantic `@media-set/core-ui` Badge tone for a download or batch state. */
export function statusBadgeTone(state: string): BadgeTone {
  const s = state.trim().toUpperCase();
  if (s === 'EXTRACTING' || s === 'IMPORTING') return 'primary';
  if (s === 'IMPORTED' || s === 'SEEDING') return 'success';
  return downloadStatusBadge(state).tone;
}

/** Semantic `@media-set/core-ui` Badge tone for a download source label. */
export function sourceBadgeTone(source: string): BadgeTone {
  return sourceBadge(source).tone;
}

export function getStateIcon(state: string): string {
  if (state === 'COMPLETED') return 'check_circle';
  if (state === 'FAILED') return 'report_problem';
  if (
    state === 'DOWNLOADING' ||
    state === 'EXTRACTING' ||
    state === 'STARTING' ||
    state === 'IMPORTING'
  )
    return 'sync';
  if (state === 'QUEUED' || state === 'WAITING') return 'hourglass_bottom';
  return 'pause_circle';
}

export function formatAddedDate(dateStr: string | null | undefined): string {
  if (!dateStr) return '-';
  const d = new Date(dateStr);
  if (Number.isNaN(d.getTime())) return '-';
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  const hh = String(d.getHours()).padStart(2, '0');
  const min = String(d.getMinutes()).padStart(2, '0');
  return `${yyyy}-${mm}-${dd} ${hh}:${min}`;
}

/** Normalise legacy source names to display labels. */
export function normalizeSource(source: string | null | undefined): string {
  const s = (source || 'unknown').toLowerCase();
  if (s === 'flasharr-http' || s === 'hosted_file' || s === 'hosted_folder') return 'fshare';
  if (
    s === 'torbox' ||
    s === 'debrid' ||
    s === 'debrid_item' ||
    s === 'real-debrid' ||
    s === 'realdebrid' ||
    s === 'alldebrid' ||
    s === 'premiumize'
  )
    return 'debrid';
  return s;
}

export function taskSource(
  task: Pick<DownloadTask, 'download_source' | 'external_provider' | 'host'>,
): string {
  return normalizeSource(task.download_source || task.external_provider || task.host);
}

export function isTorrentTask(task: DownloadTask): boolean {
  return taskSource(task) === 'torrent';
}

export function isDebridTask(task: DownloadTask): boolean {
  return taskSource(task) === 'debrid';
}

export function sourceSubline(source: string | null | undefined): string {
  const s = normalizeSource(source);
  if (s === 'torrent') return 'Torrent-backed queue item';
  if (s === 'debrid') return 'Debrid queue item';
  if (s === 'fshare') return 'Fshare queue item';
  if (s === 'http') return 'Direct HTTP queue item';
  return 'Flasharr queue item';
}

export function copySourceLabel(task: DownloadTask): string {
  const s = taskSource(task);
  const hash = task.info_hash || task.external_id;
  if (s === 'torrent') return 'Copy info hash';
  if (s === 'debrid') return hash ? 'Copy info hash' : 'Copy Debrid source';
  if (s === 'fshare' || s === 'http') return 'Copy source host';
  return 'Copy source';
}

export interface BatchMediaInfoTarget {
  kind: 'tv' | 'collection' | 'movie';
  id: string;
  path: string;
  source?: typeof TV_TMDB_SOURCE;
}

/**
 * Resolve the detail-page route for a batch download row:
 * - Movie Collection → `/collection/<id>`
 * - TV Series (or season sub-group) → `/tv/<id>` (auto-resolves TMDB IDs)
 * - Standalone Movie → `/movie/<id>`
 */
export function resolveBatchMediaInfoPath(group: BatchGroup): BatchMediaInfoTarget | null {
  const collectionMatch = /^media:collection:([1-9]\d*)(?::|$)/.exec(group.batchId);
  const taskCollectionId = group.downloads.find(
    (t) => Number.isSafeInteger(t.collection_id) && (t.collection_id ?? 0) > 0,
  )?.collection_id;
  if (group.hierarchyKind === 'collection' || taskCollectionId != null || collectionMatch) {
    const id = taskCollectionId != null ? String(taskCollectionId) : collectionMatch?.[1];
    if (id) {
      return { kind: 'collection', id, path: `/collection/${id}` };
    }
    return null;
  }

  const tvMatch = /^media:tv:([1-9]\d*)(?::|$)/.exec(group.batchId);
  const tvTmdbMatch = /^media:tv-tmdb:([1-9]\d*)(?::|$)/.exec(group.batchId);
  if (group.hierarchyKind === 'series' || tvMatch || tvTmdbMatch) {
    const tvdbId = group.downloads.find(
      (t) => Number.isSafeInteger(t.tvdb_id) && (t.tvdb_id ?? 0) > 0,
    )?.tvdb_id;
    if (tvdbId != null) {
      return { kind: 'tv', id: String(tvdbId), path: `/tv/${tvdbId}` };
    }
    if (tvMatch?.[1]) {
      return { kind: 'tv', id: tvMatch[1], path: `/tv/${tvMatch[1]}` };
    }
    const tmdbId = group.downloads.find(
      (t) => Number.isSafeInteger(t.tmdb_id) && (t.tmdb_id ?? 0) > 0,
    )?.tmdb_id;
    if (tmdbId != null) {
      return {
        kind: 'tv',
        id: String(tmdbId),
        path: appendTvTmdbSource(`/tv/${tmdbId}`),
        source: TV_TMDB_SOURCE,
      };
    }
    if (tvTmdbMatch?.[1]) {
      return {
        kind: 'tv',
        id: tvTmdbMatch[1],
        path: appendTvTmdbSource(`/tv/${tvTmdbMatch[1]}`),
        source: TV_TMDB_SOURCE,
      };
    }
    for (const t of group.downloads) {
      const parsed = parseTvInfoPath(t.info_path);
      if (parsed) {
        return {
          kind: 'tv',
          id: parsed.id,
          path: parsed.source === TV_TMDB_SOURCE ? appendTvTmdbSource(`/tv/${parsed.id}`) : `/tv/${parsed.id}`,
          ...(parsed.source ? { source: parsed.source } : {}),
        };
      }
    }
    return null;
  }

  if (group.hierarchyKind === 'movie') {
    const tmdbId = group.downloads.find(
      (t) => Number.isSafeInteger(t.tmdb_id) && (t.tmdb_id ?? 0) > 0,
    )?.tmdb_id;
    if (tmdbId != null) {
      return { kind: 'movie', id: String(tmdbId), path: `/movie/${tmdbId}` };
    }
  }

  return null;
}

export function isActiveState(state: string): boolean {
  return (
    state === 'DOWNLOADING' ||
    state === 'EXTRACTING' ||
    state === 'STARTING' ||
    state === 'IMPORTING'
  );
}

export function matchesStatusFilter(statusFilter: StatusFilter, state: string): boolean {
  if (!statusFilter || statusFilter === 'ALL') return true;
  if (statusFilter === 'DOWNLOADING') return isActiveState(state);
  if (statusFilter === 'QUEUED') return state === 'QUEUED' || state === 'WAITING';
  return state === statusFilter;
}

/** Intuitive initial direction when activating a sort column for the first time. */
export function getDefaultSortDirection(column: SortColumn): SortDirection {
  if (column === 'filename' || column === 'source' || column === 'status' || column === 'eta') {
    return 'asc';
  }
  return 'desc';
}

/** `direct` covers the non-torrent Flasharr sources (Fshare and Debrid/TorBox). */
export function matchesSourceFilter(
  filter: SourceFilter,
  source: string | null | undefined,
): boolean {
  if (filter === 'ALL') return true;
  const s = normalizeSource(source);
  if (filter === 'direct') return s === 'fshare' || s === 'debrid' || s === 'http';
  if (filter === 'torbox') return s === 'debrid';
  return s === normalizeSource(filter);
}

/** Parse a `?source=` value into a SourceFilter (unknown → `ALL`). */
export function parseSourceFilter(value: string | null | undefined): SourceFilter {
  const v = (value || 'all').toLowerCase();
  if (v === 'debrid') return 'torbox';
  if (!['all', 'direct', 'fshare', 'torrent', 'torbox'].includes(v)) return 'ALL';
  return v === 'all' ? 'ALL' : (v as SourceFilter);
}

export function countSources(downloads: DownloadTask[], batches: BatchSummary[]): SourceCounts {
  const counts: SourceCounts = { all: 0, fshare: 0, torrent: 0, torbox: 0 };
  for (const task of downloads) {
    const s = taskSource(task);
    counts.all += 1;
    if (s === 'torrent') counts.torrent += 1;
    else if (s === 'debrid') counts.torbox += 1;
    else if (s === 'fshare') counts.fshare += 1;
  }
  for (const batch of batches) {
    const s = normalizeSource(batch.source);
    counts.all += 1;
    if (s === 'torrent') counts.torrent += 1;
    else if (s === 'debrid') counts.torbox += 1;
    else if (s === 'fshare') counts.fshare += 1;
  }
  return counts;
}

function parseTimestamp(value: string | null | undefined): number {
  if (!value) return 0;
  const ts = Date.parse(value);
  return Number.isFinite(ts) ? ts : 0;
}

function getRowProgress(row: DisplayRow): number {
  return (row.kind === 'batch' ? row.group.progress : row.download.progress) || 0;
}

function getRowStatusPriority(row: DisplayRow): number {
  if (row.kind === 'download') {
    return STATUS_PRIORITY[row.download.state] ?? 99;
  }
  const { group } = row;
  if (group.failedCount > 0) return STATUS_PRIORITY.FAILED;
  if (group.activeCount > 0) return STATUS_PRIORITY.DOWNLOADING;
  if (group.pausedCount > 0 && (group.totalItems === 0 || group.completedCount < group.totalItems))
    return STATUS_PRIORITY.PAUSED;
  if (group.queuedCount > 0) return STATUS_PRIORITY.QUEUED;
  const batchState = getBatchStatus(group).state;
  return STATUS_PRIORITY[batchState] ?? STATUS_PRIORITY.COMPLETED;
}

function getRowSpeed(row: DisplayRow): number {
  if (row.kind === 'batch') {
    if (row.group.speed > 0) return row.group.speed;
    return row.group.activeCount > 0 ? 0 : -1;
  }
  return isActiveState(row.download.state) ? (row.download.speed ?? 0) : -1;
}

function getRowEta(row: DisplayRow): number {
  if (row.kind === 'batch') {
    if (row.group.speed > 0 && row.group.totalSize > row.group.downloaded) {
      return Math.max(
        1,
        Math.round((row.group.totalSize - row.group.downloaded) / row.group.speed),
      );
    }
    return Number.POSITIVE_INFINITY;
  }
  return isActiveState(row.download.state) && row.download.eta && row.download.eta > 0
    ? row.download.eta
    : Number.POSITIVE_INFINITY;
}

export function compareDisplayRows(
  a: DisplayRow,
  b: DisplayRow,
  sortBy: SortColumn,
  sortDir: SortDirection,
): number {
  if (sortBy === 'filename') {
    const nameA = a.kind === 'batch' ? a.group.batchName : a.download.filename;
    const nameB = b.kind === 'batch' ? b.group.batchName : b.download.filename;
    const cmp = nameA.localeCompare(nameB, undefined, { numeric: true, sensitivity: 'base' });
    return sortDir === 'asc' ? cmp : -cmp;
  }
  if (sortBy === 'source') {
    const srcA = a.kind === 'batch' ? normalizeSource(a.group.source) : taskSource(a.download);
    const srcB = b.kind === 'batch' ? normalizeSource(b.group.source) : taskSource(b.download);
    const cmp = srcA.localeCompare(srcB, undefined, { numeric: true, sensitivity: 'base' });
    return sortDir === 'asc' ? cmp : -cmp;
  }
  if (sortBy === 'status') {
    const diff = getRowStatusPriority(a) - getRowStatusPriority(b);
    if (diff !== 0) return sortDir === 'asc' ? diff : -diff;
    return getRowProgress(b) - getRowProgress(a);
  }
  if (sortBy === 'size') {
    const sizeA = (a.kind === 'batch' ? a.group.totalSize : a.download.size) || 0;
    const sizeB = (b.kind === 'batch' ? b.group.totalSize : b.download.size) || 0;
    return sortDir === 'asc' ? sizeA - sizeB : sizeB - sizeA;
  }
  if (sortBy === 'progress') {
    const progA = getRowProgress(a);
    const progB = getRowProgress(b);
    return sortDir === 'asc' ? progA - progB : progB - progA;
  }
  if (sortBy === 'speed') {
    const speedA = getRowSpeed(a);
    const speedB = getRowSpeed(b);
    return sortDir === 'asc' ? speedA - speedB : speedB - speedA;
  }
  if (sortBy === 'eta') {
    const etaA = getRowEta(a);
    const etaB = getRowEta(b);
    if (!Number.isFinite(etaA) && !Number.isFinite(etaB)) return 0;
    if (!Number.isFinite(etaA)) return 1;
    if (!Number.isFinite(etaB)) return -1;
    return sortDir === 'asc' ? etaA - etaB : etaB - etaA;
  }
  // 'added'
  const timeA = parseTimestamp(a.kind === 'batch' ? a.group.createdAt : a.download.created_at);
  const timeB = parseTimestamp(b.kind === 'batch' ? b.group.createdAt : b.download.created_at);
  return sortDir === 'asc' ? timeA - timeB : timeB - timeA;
}

/** Pure unified sorter across both batch rows and standalone download rows. */
export function sortDisplayRows(
  rows: DisplayRow[],
  sortBy: SortColumn,
  sortDir: SortDirection,
): DisplayRow[] {
  return rows.toSorted((a, b) => compareDisplayRows(a, b, sortBy, sortDir));
}

/**
 * Build smart ellipsis page items (`1 ... 4 5 6 ... 12`).
 * Uses a stable 7-slot window whenever `totalPages > 7` so controls never shift width.
 */
export function buildPaginationItems(currentPage: number, totalPages: number): PaginationItem[] {
  const total = Math.max(1, Math.trunc(totalPages || 1));
  const current = Math.min(Math.max(1, Math.trunc(currentPage || 1)), total);

  if (total <= 7) {
    return Array.from({ length: total }, (_, idx) => idx + 1);
  }
  if (current <= 4) {
    return [1, 2, 3, 4, 5, '...', total];
  }
  if (current >= total - 3) {
    return [1, '...', total - 4, total - 3, total - 2, total - 1, total];
  }
  return [1, '...', current - 1, current, current + 1, '...', total];
}

export function formatPaginationRange(
  currentPage: number,
  pageSize: number,
  totalItems: number,
): string {
  const total = Math.max(0, Math.trunc(totalItems || 0));
  if (total === 0) return 'Showing 0 items';
  const safeSize = Math.max(1, Math.trunc(pageSize || 8));
  const totalPages = Math.max(1, Math.ceil(total / safeSize));
  const safePage = Math.min(Math.max(1, Math.trunc(currentPage || 1)), totalPages);
  const start = (safePage - 1) * safeSize + 1;
  const end = Math.min(safePage * safeSize, total);
  return `Showing ${start}\u2013${end} of ${total} ${total === 1 ? 'item' : 'items'}`;
}

export function filterStandaloneDownloads(
  downloads: DownloadTask[],
  query: string,
  sourceFilter: SourceFilter,
  sortBy: SortColumn,
  sortDir: SortDirection,
  statusFilter: StatusFilter = 'ALL',
): DownloadTask[] {
  let list = downloads;
  if (sourceFilter !== 'ALL')
    list = list.filter((task) => matchesSourceFilter(sourceFilter, taskSource(task)));
  if (statusFilter !== 'ALL')
    list = list.filter((task) => matchesStatusFilter(statusFilter, task.state));
  if (query.trim()) {
    const q = query.toLowerCase();
    list = list.filter(
      (task) => task.filename.toLowerCase().includes(q) || task.id.toLowerCase().includes(q),
    );
  }

  return list.toSorted((a, b) =>
    compareDisplayRows(
      { id: a.id, kind: 'download', download: a },
      { id: b.id, kind: 'download', download: b },
      sortBy,
      sortDir,
    ),
  );
}

/** Join batch summaries with their cached items (`"<batch_id>|<sourceFilter>"` cache keys). */
export function buildBatchGroups(
  batches: BatchSummary[],
  batchItems: Map<string, DownloadTask[]>,
  sourceFilter: SourceFilter,
): { groups: BatchGroup[] } {
  const groups = batches
    .filter((batch) => sourceFilter === 'ALL' || matchesSourceFilter(sourceFilter, batch.source))
    .map((batch): BatchGroup => {
      const cacheKey = `${batch.batch_id}|${sourceFilter === 'ALL' ? '' : sourceFilter}`;
      const items = (batchItems.get(cacheKey) || []).toSorted((a, b) =>
        a.filename.localeCompare(b.filename, undefined, { numeric: true, sensitivity: 'base' }),
      );
      return {
        batchId: batch.batch_id,
        batchName: batch.batch_name,
        downloads: items,
        totalItems: batch.total_items,
        totalSize: batch.total_size,
        downloaded: batch.downloaded_size,
        progress: batch.progress,
        speed: batch.speed,
        source: aggregateQueueSource(items, batch.source || 'batch'),
        activeCount: batch.downloading_items,
        completedCount: batch.completed_items,
        failedCount: batch.failed_items,
        pausedCount: batch.paused_items,
        queuedCount: batch.queued_items,
        createdAt: batch.created_at,
      };
    });
  return { groups };
}

export function filterBatchGroups(
  groups: BatchGroup[],
  query: string,
  statusFilter: StatusFilter,
): BatchGroup[] {
  let list = groups;
  if (query.trim()) {
    const q = query.toLowerCase();
    list = list.filter(
      (group) =>
        group.batchName.toLowerCase().includes(q) ||
        group.downloads.some(
          (task) =>
            task.filename.toLowerCase().includes(q) ||
            task.id.toLowerCase().includes(q) ||
            (task.tmdb_title?.toLowerCase().includes(q) ?? false),
        ) ||
        (group.subItems?.some(
          (sub) =>
            sub.label.toLowerCase().includes(q) ||
            (sub.sublabel?.toLowerCase().includes(q) ?? false),
        ) ??
          false) ||
        (group.seasons?.some(
          (season) =>
            season.label.toLowerCase().includes(q) ||
            season.episodes.some(
              (ep) =>
                ep.label.toLowerCase().includes(q) ||
                (ep.sublabel?.toLowerCase().includes(q) ?? false),
            ),
        ) ??
          false),
    );
  }
  if (statusFilter === 'ALL') return list;
  return list.filter((group) => {
    if (statusFilter === 'DOWNLOADING') return group.activeCount > 0;
    if (statusFilter === 'PAUSED')
      return group.pausedCount > 0 && group.completedCount < group.totalItems;
    if (statusFilter === 'COMPLETED') return group.completedCount > 0;
    if (statusFilter === 'FAILED') return group.failedCount > 0;
    if (statusFilter === 'QUEUED') return group.queuedCount > 0;
    if (statusFilter === 'CANCELLED')
      return group.downloads.some((task) => task.state === 'CANCELLED');
    return false;
  });
}

/**
 * Resolve the authoritative row order from /api/downloads/batches into renderable rows.
 * Without an order (empty `rowOrder`) batches come first, then standalone downloads.
 */
export function buildDisplayRows(
  rowOrder: DisplayRowRef[],
  groups: BatchGroup[],
  downloads: DownloadTask[],
): DisplayRow[] {
  const groupsById = new Map(groups.map((group) => [group.batchId, group]));
  const standaloneById = new Map(
    downloads.filter((task) => !task.batch_id).map((task) => [task.id, task]),
  );

  const ordered = rowOrder
    .map((ref): DisplayRow | null => {
      if (ref.kind === 'batch') {
        const group = groupsById.get(ref.id);
        return group ? { id: ref.id, kind: 'batch', group } : null;
      }
      const download = standaloneById.get(ref.id);
      return download ? { id: ref.id, kind: 'download', download } : null;
    })
    .filter((row): row is DisplayRow => row !== null);

  if (rowOrder.length > 0) return ordered;
  return [
    ...groups.map((group): DisplayRow => ({ id: group.batchId, kind: 'batch', group })),
    ...downloads
      .filter((task) => !task.batch_id)
      .map((task): DisplayRow => ({ id: task.id, kind: 'download', download: task })),
  ];
}

type BatchCounts = Pick<
  BatchGroup,
  'activeCount' | 'completedCount' | 'failedCount' | 'pausedCount' | 'queuedCount' | 'totalItems'
>;

/** Aggregate state of a batch; more than one non-empty bucket reports `MIXED`. */
export function getBatchStatus(group: BatchCounts): BatchStatus {
  const bucketCount = [
    group.failedCount > 0 ? 1 : 0,
    group.activeCount > 0 ? 1 : 0,
    group.pausedCount > 0 ? 1 : 0,
    group.queuedCount > 0 ? 1 : 0,
    group.completedCount > 0 ? 1 : 0,
  ].reduce((sum, n) => sum + n, 0);

  if (bucketCount > 1) {
    let primary = 'QUEUED';
    if (group.failedCount > 0) primary = 'FAILED';
    else if (group.activeCount > 0) primary = 'DOWNLOADING';
    else if (group.pausedCount > 0) primary = 'PAUSED';
    return { state: 'MIXED', color: getStateColor(primary), icon: getStateIcon(primary) };
  }

  const single = (state: string): BatchStatus => ({
    state,
    color: getStateColor(state),
    icon: getStateIcon(state),
  });
  if (group.failedCount > 0) return single('FAILED');
  if (group.activeCount > 0) return single('DOWNLOADING');
  if (group.pausedCount > 0 && group.completedCount < group.totalItems) return single('PAUSED');
  if (group.queuedCount > 0) return single('QUEUED');
  return single('COMPLETED');
}
