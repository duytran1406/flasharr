/**
 * Downloads store (task M9-10c): rewired from legacy /api/downloads/* to the v2
 * acquisitions API (ADR 0017 batch grouping).
 *
 * Source of truth: Map<string, AcquisitionDto>. Pure adapter maps to legacy
 * DownloadTask shape; pure grouping function derives BatchSummary from flat list.
 * Pagination/sort/filter run client-side over the grouped list.
 *
 * Ceiling: ~2000 acquisitions loaded via cursor loop. Past that, move to
 * server-side batch pagination (needs dedicated endpoint).
 */

import { del, get, post, type Query } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { AcquisitionPage } from '$lib/api/generated/AcquisitionPage';
import type { BatchResponse } from '$lib/api/generated/BatchResponse';
import type { CreateAcquisitionRequest } from '$lib/api/generated/CreateAcquisitionRequest';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { MediaKindDto } from '$lib/api/generated/MediaKindDto';
import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
import type { TargetDto } from '$lib/api/generated/TargetDto';
import { realtime, type TopicHandlers } from '$lib/api/socket';
import { fetchLibraryOverview } from './arr';
import {
  removeFromBatchItemCache,
  upsertBatchItemCache,
} from '$lib/components/downloads/mediaQueue';
import { toasts } from './toasts';

/**
 * Download State (legacy uppercase, mapped from v2 snake_case).
 */
export type DownloadState =
  | 'QUEUED'
  | 'STARTING'
  | 'DOWNLOADING'
  | 'PAUSED'
  | 'WAITING'
  | 'COMPLETED'
  | 'FAILED'
  | 'CANCELLED'
  | 'EXTRACTING'
  | 'SKIPPED'
  | 'IMPORTING';

/**
 * Status priority for urgency-based sorting (lower = higher priority).
 */
export const STATUS_PRIORITY: Record<DownloadState, number> = {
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

/**
 * Download task as serialized by the legacy backend.
 * Retained for UI compatibility; fields not on AcquisitionDto are null/absent.
 */
export interface DownloadTask {
  id: string;
  url?: string;
  original_url?: string;
  destination?: string;
  filename: string;
  state: DownloadState;
  progress: number;
  size: number;
  downloaded?: number;
  speed?: number;
  eta?: number;
  host: string;
  category: string;
  priority: number;
  segments: number;
  retry_count: number;
  created_at: string;
  started_at: string | null;
  completed_at: string | null;
  wait_until: string | null;
  error_message: string | null;

  // Source / provider
  fshare_code?: string | null;
  provider_id?: string | null;
  provider_item_id?: string | null;
  /** fshare | torrent | debrid | flasharr-http ... */
  download_source?: string | null;
  external_provider?: string | null;
  external_id?: string | null;
  external_instance_id?: string | null;
  info_hash?: string | null;
  file_idx?: number | null;
  source_filename?: string | null;
  selected_episodes?: string | null;
  execution_strategy?: string | null;
  torbox_remote_state?: string | null;
  origin_provider?: string | null;
  origin_indexer?: string | null;
  seeders?: number | null;
  leechers?: number | null;

  // Transfer details from the native BT engine
  task_state?: string | null;
  sync_health?: string | null;
  last_sync_at?: string | null;
  transfer_state?: string | null;
  transfer_active?: boolean;

  /** Batch ID for grouping related downloads (e.g., TV season episodes) */
  batch_id?: string | null;
  /** Batch display name (e.g., "Breaking Bad S01") */
  batch_name?: string | null;

  // Media identity (TV: tvdb_id canonical; movie: tmdb_id)
  tvdb_id?: number | null;
  tmdb_id?: number | null;
  media_kind?: MediaKindDto | null;
  media_type?: string | null;
  media_item_id?: number | null;
  tmdb_title?: string | null;
  tmdb_season?: number | null;
  tmdb_episode?: number | null;
  /** Detail route resolved by the backend (`/tv/:id` or `/movie/:id`) */
  info_path?: string | null;

  /** Quality description (e.g., "WEB-DL-1080p") */
  quality?: string | null;
  /** Resolution shorthand (e.g., "1080p", "2160p") */
  resolution?: string | null;

  arr_series_id?: number | null;
  arr_movie_id?: number | null;
  arr_announced?: boolean;
  arr_announce_error?: string | null;
}

/**
 * Batch summary for batch-first pagination.
 * Represents a batch as a single row in the downloads table.
 */
export interface BatchSummary {
  batch_id: string;
  batch_name: string;
  total_items: number;
  completed_items: number;
  failed_items: number;
  downloading_items: number;
  paused_items: number;
  queued_items: number;
  total_size: number;
  downloaded_size: number;
  progress: number;
  speed: number;
  created_at: string;
  /** Aggregate source of the batch */
  source: string;
  state: DownloadState;
}

/**
 * Authoritative row order.
 * kind `download` → task id, `batch` → batch_id, `torrent` → `instance:hash`.
 */
export interface DisplayRowRef {
  kind: 'download' | 'batch' | 'torrent' | (string & {});
  id: string;
}

/**
 * Database-sourced status counts (for filter dropdown)
 */
export interface DbStatusCounts {
  all: number;
  downloading: number;
  queued: number;
  paused: number;
  completed: number;
  failed: number;
  cancelled: number;
}

/**
 * Engine Statistics
 */
export interface EngineStats {
  active_downloads: number;
  queued: number;
  completed: number;
  failed: number;
  paused: number;
  cancelled: number;
  total_speed: number;
  /** Database-sourced status counts (for filter dropdown) */
  db_counts?: DbStatusCounts;
}

/**
 * TMDB metadata for organized folder structure (legacy, not on v2 DTO).
 */
export interface TmdbMetadata {
  tmdb_id?: number | null;
  tvdb_id?: number | null;
  media_type?: 'movie' | 'tv';
  title?: string | null;
  year?: string | number | null;
  collection_name?: string;
  season?: number | null;
  episode?: number | null;
}

/**
 * Add Download Request (legacy shape; v2 only supports url + batch_id/batch_name).
 * Other fields are dropped with a comment.
 */
export interface AddDownloadRequest {
  url?: string;
  download_ref?: string;
  filename?: string;
  category?: string;
  priority?: string;
  tmdb?: TmdbMetadata;
  batch_id?: string;
  batch_name?: string;
  source?: string;
  provider?: string;
  size?: number;
  seeders?: number;
  leechers?: number;
  info_hash?: string;
  file_idx?: number;
  source_filename?: string;
  external_id?: string;
  origin_provider?: string;
  origin_indexer?: string;
  external_instance_id?: string;
  force_redownload?: boolean;
  strategy?: string;
  selected_episodes?: string;
}

/** Options for downloadStore.addDownload(). */
export interface AddDownloadOptions {
  /** Show success/error toasts (default true). */
  notify?: boolean;
}

/**
 * Result wrapper returned by every store action.
 */
export interface ApiResponse<T> {
  success: boolean;
  data?: T;
  error?: string;
}

export interface AddDownloadResponse {
  success: boolean;
  task_id: string;
  filename: string;
  state: string;
}

export interface AffectedResponse {
  affected: number;
}

/**
 * Pagination state
 */
export interface PaginationState {
  page: number;
  limit: number;
  total: number;
  totalPages: number;
  sortBy: 'added' | 'status' | 'filename' | 'size' | 'progress';
  sortDir: 'asc' | 'desc';
  /** Optional status filter */
  statusFilter?: DownloadState | null;
  /** Source filter (`direct`, `fshare`, `torrent`, `torbox`); null = all. Default `direct`. */
  sourceFilter?: string | null;
}

/**
 * Status counts
 */
export interface StatusCounts {
  downloading: number;
  queued: number;
  paused: number;
  completed: number;
  failed: number;
  cancelled: number;
  all: number;
}

/** Download store events re-broadcast for UI. */
export type DownloadEventType = 'TASK_UPDATED' | 'TASK_STARTED' | 'TASK_COMPLETED';

/**
 * DownloadStoreState — snapshot shape exposed by the Svelte 4 subscribe compat method.
 */
export interface DownloadStoreState {
  downloads: Map<string, DownloadTask>;
  batches: Map<string, BatchSummary>;
  /** Expanded batch items keyed `"<batch_id>|<sourceFilter>"` */
  batchItems: Map<string, DownloadTask[]>;
  displayRows: DisplayRowRef[];
  stats: EngineStats;
  statusCounts: StatusCounts;
  pagination: PaginationState;
  loading: boolean;
  error: string | null;
}

// ============================================================================
// State mapping: v2 snake_case → legacy uppercase
// ============================================================================

const STATE_MAP: Record<string, DownloadState> = {
  queued: 'QUEUED',
  resolving: 'STARTING',
  downloading: 'DOWNLOADING',
  placing: 'EXTRACTING',
  importing: 'IMPORTING',
  completed: 'COMPLETED',
  paused: 'PAUSED',
  waiting: 'WAITING',
  failed: 'FAILED',
  cancelled: 'CANCELLED',
};

function mapState(state: string): DownloadState {
  return STATE_MAP[state] || 'QUEUED';
}

/**
 * ProgressDto from the WebSocket `acquisition_changed` event carries
 * `done_bytes`, `total_bytes`, `bytes_per_sec` only — no `percent`.
 * Derive a 0–100 number when total is known; null otherwise.
 */
function percentOf(
  progress: { done_bytes: number; total_bytes: number | null } | null | undefined,
): number | null {
  if (!progress || progress.total_bytes == null || progress.total_bytes === 0) return null;
  return Math.min(100, Math.round((progress.done_bytes / progress.total_bytes) * 100));
}

function isTerminalOrPausedState(state: DownloadState): boolean {
  return (
    state === 'PAUSED' ||
    state === 'COMPLETED' ||
    state === 'FAILED' ||
    state === 'CANCELLED' ||
    state === 'SKIPPED'
  );
}

/**
 * Derive live ETA in seconds from a WebSocket `ProgressDto` frame while the
 * acquisition is actively transferring; returns `0` when stalled, unknown, or inactive.
 */
function liveEtaSecondsOf(
  state: DownloadState,
  progress:
    { done_bytes: number; total_bytes: number | null; bytes_per_sec: number } | null | undefined,
): number {
  if (isTerminalOrPausedState(state) || !progress) return 0;
  const total = progress.total_bytes;
  if (total == null || total <= progress.done_bytes || progress.bytes_per_sec <= 0) return 0;
  return Math.floor((total - progress.done_bytes) / progress.bytes_per_sec);
}

// ============================================================================
// Adapter: AcquisitionDto → DownloadTask
// ============================================================================

/**
 * Map AcquisitionDto to DownloadTask shape, wiring live `eta_seconds` (from
 * `dto.eta_seconds` or `dto.progress.eta_seconds`) and exact correlated media
 * identifiers (`tmdb_id`, `tvdb_id`, `media_kind`, `media_ref`) so movie,
 * series, and collection cards correlate active downloads by exact ID.
 */
export function acquisitionToTask(dto: AcquisitionDto): DownloadTask {
  const mappedState = mapState(dto.state);
  const progress = dto.progress?.percent ?? 0;
  const size = dto.progress?.total_bytes ?? 0;
  const downloaded = dto.progress?.done_bytes ?? 0;
  const speed = dto.progress?.bytes_per_sec ?? 0;
  const rawEta = dto.eta_seconds ?? dto.progress?.eta_seconds ?? null;
  const eta =
    !isTerminalOrPausedState(mappedState) && rawEta != null && Number.isFinite(rawEta) && rawEta > 0
      ? Math.floor(rawEta)
      : 0;

  // Source kind approximation: torrent→'torrent', debrid_item→'torbox', hosted_*→'fshare'
  // This is an approximation; the v2 source.kind does not map 1:1 to legacy download_source.
  const sourceKind = dto.source.kind;
  let download_source: string | null = null;
  if (sourceKind === 'torrent') download_source = 'torrent';
  else if (sourceKind === 'debrid_item') download_source = 'torbox';
  else if (sourceKind === 'hosted_file' || sourceKind === 'hosted_folder')
    download_source = 'fshare';

  const mediaKind: MediaKindDto | null = dto.media_kind ?? dto.media_ref?.type ?? null;
  const tmdbId =
    dto.tmdb_id != null && dto.tmdb_id > 0
      ? dto.tmdb_id
      : dto.media_ref?.tmdb != null && dto.media_ref.tmdb > 0
        ? dto.media_ref.tmdb
        : null;
  const tvdbId =
    dto.tvdb_id != null && dto.tvdb_id > 0
      ? dto.tvdb_id
      : dto.media_ref?.tvdb != null && dto.media_ref.tvdb > 0
        ? dto.media_ref.tvdb
        : null;
  const mediaType =
    mediaKind === 'series'
      ? 'tv'
      : mediaKind === 'movie'
        ? 'movie'
        : tvdbId != null
          ? 'tv'
          : tmdbId != null
            ? 'movie'
            : null;
  const tmdbTitle = dto.media_ref?.title?.trim() ? dto.media_ref.title.trim() : null;
  const infoPath =
    mediaType === 'tv'
      ? tvdbId != null
        ? `/tv/${tvdbId}`
        : tmdbId != null
          ? `/tv/${tmdbId}`
          : null
      : mediaType === 'movie' && tmdbId != null
        ? `/movie/${tmdbId}`
        : null;

  return {
    id: dto.id,
    filename: dto.title,
    state: mappedState,
    progress,
    size,
    downloaded,
    speed,
    eta,
    host: '',
    category: '',
    priority: 0,
    segments: 0,
    retry_count: 0,
    created_at: new Date(dto.created_at).toISOString(),
    started_at: null,
    completed_at: dto.state === 'completed' ? new Date(dto.updated_at).toISOString() : null,
    wait_until: null,
    error_message: dto.error?.message ?? null,
    download_source,
    batch_id: dto.batch_id,
    batch_name: dto.batch_name,
    tvdb_id: tvdbId,
    tmdb_id: tmdbId,
    media_kind: mediaKind,
    media_type: mediaType,
    tmdb_title: tmdbTitle,
    tmdb_season: null,
    tmdb_episode: null,
    quality: null,
    resolution: null,
    info_path: infoPath,
  };
}

// ============================================================================
// Grouping: flat list → batches + standalone
// ============================================================================

/**
 * Group tasks by batch_id, derive BatchSummary fields (per-state counters,
 * sums, weighted progress, speed sum, state aggregate), leave ungrouped
 * rows standalone.
 */
export function groupRows(tasks: DownloadTask[]): {
  batches: BatchSummary[];
  standalone: DownloadTask[];
  rows: DisplayRowRef[];
} {
  const batchMap = new Map<string, DownloadTask[]>();
  const standalone: DownloadTask[] = [];

  for (const task of tasks) {
    if (task.batch_id) {
      const list = batchMap.get(task.batch_id) || [];
      list.push(task);
      batchMap.set(task.batch_id, list);
    } else {
      standalone.push(task);
    }
  }

  const batches: BatchSummary[] = [];
  for (const [batchId, items] of batchMap) {
    const batchName = items[0]?.batch_name || batchId;
    const totalItems = items.length;
    let completedItems = 0;
    let failedItems = 0;
    let downloadingItems = 0;
    let pausedItems = 0;
    let queuedItems = 0;
    let totalSize = 0;
    let downloadedSize = 0;
    let totalSpeed = 0;
    let earliestCreated = items[0]?.created_at || new Date().toISOString();

    for (const item of items) {
      const state = item.state;
      if (state === 'COMPLETED') completedItems++;
      else if (state === 'FAILED' || state === 'CANCELLED' || state === 'SKIPPED') failedItems++;
      else if (
        state === 'DOWNLOADING' ||
        state === 'STARTING' ||
        state === 'EXTRACTING' ||
        state === 'IMPORTING'
      )
        downloadingItems++;
      else if (state === 'PAUSED') pausedItems++;
      else if (state === 'QUEUED' || state === 'WAITING') queuedItems++;

      totalSize += item.size || 0;
      downloadedSize += item.downloaded ?? 0;
      if (
        state === 'DOWNLOADING' ||
        state === 'STARTING' ||
        state === 'EXTRACTING' ||
        state === 'IMPORTING'
      ) {
        totalSpeed += item.speed ?? 0;
      }
      if (item.created_at < earliestCreated) earliestCreated = item.created_at;
    }

    const progress = totalSize > 0 ? (downloadedSize / totalSize) * 100 : 0;

    // Aggregate source: pick the first known source, or 'fshare' as default
    const sources = items.map((i) => i.download_source).filter(Boolean);
    const source = sources.length > 0 ? sources[0]! : 'fshare';

    // Aggregate state: if more than one bucket is non-empty, use DOWNLOADING as primary
    // (simplified; the UI can refine this)
    let state: DownloadState = 'COMPLETED';
    if (failedItems > 0) state = 'FAILED';
    else if (downloadingItems > 0) state = 'DOWNLOADING';
    else if (pausedItems > 0 && completedItems < totalItems) state = 'PAUSED';
    else if (queuedItems > 0) state = 'QUEUED';

    batches.push({
      batch_id: batchId,
      batch_name: batchName,
      total_items: totalItems,
      completed_items: completedItems,
      failed_items: failedItems,
      downloading_items: downloadingItems,
      paused_items: pausedItems,
      queued_items: queuedItems,
      total_size: totalSize,
      downloaded_size: downloadedSize,
      progress: Math.min(100, progress),
      speed: totalSpeed,
      created_at: earliestCreated,
      source,
      state,
    });
  }

  // Sort batches by created_at desc
  batches.sort((a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime());

  // Build row order: batches first, then standalone
  const rows: DisplayRowRef[] = [
    ...batches.map((b): DisplayRowRef => ({ kind: 'batch', id: b.batch_id })),
    ...standalone.map((t): DisplayRowRef => ({ kind: 'download', id: t.id })),
  ];

  return { batches, standalone, rows };
}

// ============================================================================
// Store
// ============================================================================

const LIMIT = 50;
const CEILING = 2000;
const NO_CONTENT = 204;
const EVENT_KINDS = new Set(['acquisition_changed', 'acquisition_removed']);

class DownloadStore {
  // ---------------------------------------------------------------------------
  // Reactive state
  // ---------------------------------------------------------------------------
  downloads = $state<Map<string, DownloadTask>>(new Map());
  /** Batch summaries derived from grouped acquisitions */
  batches = $state<Map<string, BatchSummary>>(new Map());
  /** Cache of expanded batch items, keyed `"<batch_id>|<sourceFilter>"` */
  batchItems = $state<Map<string, DownloadTask[]>>(new Map());
  /** Row order: batches first, then standalone */
  displayRows = $state<DisplayRowRef[]>([]);
  stats = $state<EngineStats>({
    active_downloads: 0,
    queued: 0,
    completed: 0,
    failed: 0,
    paused: 0,
    cancelled: 0,
    total_speed: 0,
  });
  statusCounts = $state<StatusCounts>({
    downloading: 0,
    queued: 0,
    paused: 0,
    completed: 0,
    failed: 0,
    cancelled: 0,
    all: 0,
  });
  pagination = $state<PaginationState>({
    page: 1,
    limit: 15,
    total: 0,
    totalPages: 0,
    sortBy: 'added',
    sortDir: 'desc',
    statusFilter: null,
    sourceFilter: 'ALL',
  });
  loading = $state<boolean>(false);
  error = $state<string | null>(null);

  // Private notification system for legacy store subscribers
  private _subscribers = new Set<(v: DownloadStoreState) => void>();
  private stopFeed: (() => void) | null = null;

  private snapshot(): DownloadStoreState {
    return {
      downloads: this.downloads,
      batches: this.batches,
      batchItems: this.batchItems,
      displayRows: this.displayRows,
      stats: this.stats,
      statusCounts: this.statusCounts,
      pagination: this.pagination,
      loading: this.loading,
      error: this.error,
    };
  }

  private _notify() {
    if (this._subscribers.size === 0) return;
    const snapshot = this.snapshot();
    this._subscribers.forEach((fn) => fn(snapshot));
  }

  // ---------------------------------------------------------------------------
  // Derived values
  // ---------------------------------------------------------------------------

  /** Downloads as array (sorted by created_at desc) */
  downloadList: DownloadTask[] = $derived.by(() =>
    Array.from(this.downloads.values()).sort(
      (a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime(),
    ),
  );

  /** Batches as array (sorted by created_at desc) */
  batchList: BatchSummary[] = $derived.by(() =>
    Array.from(this.batches.values()).sort(
      (a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime(),
    ),
  );

  /** Active downloads */
  activeDownloadsList: DownloadTask[] = $derived.by(() =>
    this.downloadList.filter(
      (d) => d.state === 'DOWNLOADING' || d.state === 'STARTING' || d.state === 'IMPORTING',
    ),
  );

  /** Queued downloads */
  queuedDownloadsList: DownloadTask[] = $derived.by(() =>
    this.downloadList.filter((d) => d.state === 'QUEUED'),
  );

  /** Completed downloads */
  completedDownloadsList: DownloadTask[] = $derived.by(() =>
    this.downloadList.filter((d) => d.state === 'COMPLETED'),
  );

  /** Failed downloads */
  failedDownloadsList: DownloadTask[] = $derived.by(() =>
    this.downloadList.filter((d) => d.state === 'FAILED'),
  );

  /** Paused downloads */
  pausedDownloadsList: DownloadTask[] = $derived.by(() =>
    this.downloadList.filter((d) => d.state === 'PAUSED'),
  );

  // ---------------------------------------------------------------------------
  // Private helpers
  // ---------------------------------------------------------------------------

  private clearErrorIfActive(task: DownloadTask): DownloadTask {
    const activeStates: DownloadState[] = [
      'QUEUED',
      'STARTING',
      'DOWNLOADING',
      'EXTRACTING',
      'WAITING',
      'IMPORTING',
    ];
    return activeStates.includes(task.state) ? { ...task, error_message: null } : task;
  }

  private dedupeTasks(tasks: DownloadTask[]): DownloadTask[] {
    return Array.from(new Map(tasks.map((t) => [t.id, t])).values());
  }

  private dedupeRows(rows: DisplayRowRef[] = []): DisplayRowRef[] {
    const seen = new Set<string>();
    return rows.filter((row) => (seen.has(row.id) ? false : (seen.add(row.id), true)));
  }

  /**
   * Route an incoming task into the caches: batch members go to batchItems
   * (and are removed from standalone downloads), others are merged into
   * downloads. Returns new Maps.
   */
  private applyTaskToCaches(
    task: DownloadTask,
    downloads: Map<string, DownloadTask>,
    batchItems: Map<string, DownloadTask[]>,
  ): { downloads: Map<string, DownloadTask>; batchItems: Map<string, DownloadTask[]> } {
    const incoming = this.clearErrorIfActive(task);
    const nextDownloads = new Map(downloads);
    const nextBatchItems = new Map(batchItems);
    if (incoming.batch_id) {
      nextDownloads.delete(incoming.id);
      return {
        downloads: nextDownloads,
        batchItems: upsertBatchItemCache(nextBatchItems, incoming),
      };
    }
    const existing = nextDownloads.get(incoming.id);
    nextDownloads.set(incoming.id, existing ? { ...existing, ...incoming } : incoming);
    return { downloads: nextDownloads, batchItems: nextBatchItems };
  }

  private getStateBucket(
    state: DownloadState,
  ):
    | 'downloading_items'
    | 'paused_items'
    | 'queued_items'
    | 'completed_items'
    | 'failed_items'
    | null {
    if (
      state === 'DOWNLOADING' ||
      state === 'STARTING' ||
      state === 'EXTRACTING' ||
      state === 'IMPORTING'
    )
      return 'downloading_items';
    if (state === 'PAUSED') return 'paused_items';
    if (state === 'QUEUED' || state === 'WAITING') return 'queued_items';
    if (state === 'COMPLETED') return 'completed_items';
    if (state === 'FAILED' || state === 'CANCELLED' || state === 'SKIPPED') return 'failed_items';
    return null;
  }

  private patchBatchCounts(
    batches: Map<string, BatchSummary>,
    batchId: string,
    fromState: DownloadState | undefined,
    toState: DownloadState,
  ): Map<string, BatchSummary> {
    const batch = batches.get(batchId);
    if (!batch || fromState === toState) return batches;

    const fromBucket = fromState ? this.getStateBucket(fromState) : null;
    const toBucket = this.getStateBucket(toState);
    if (fromBucket === toBucket) return batches;

    const next = new Map(batches);
    const updated = { ...batch };
    if (fromBucket) updated[fromBucket] = Math.max(0, updated[fromBucket] - 1);
    if (toBucket) updated[toBucket] = updated[toBucket] + 1;
    next.set(batchId, updated);
    return next;
  }

  private patchBatchMetrics(
    batches: Map<string, BatchSummary>,
    batchId: string,
    cachedItems: DownloadTask[],
  ): Map<string, BatchSummary> {
    if (cachedItems.length === 0) return batches;
    const batch = batches.get(batchId);
    if (!batch) return batches;

    let totalDownloaded = 0;
    let totalSize = 0;
    let totalSpeed = 0;
    for (const item of cachedItems) {
      totalSize += item.size || 0;
      totalDownloaded += item.downloaded ?? 0;
      if (
        item.state === 'DOWNLOADING' ||
        item.state === 'STARTING' ||
        item.state === 'EXTRACTING' ||
        item.state === 'IMPORTING'
      ) {
        totalSpeed += item.speed ?? 0;
      }
    }

    const newTotalSize = totalSize > 0 ? totalSize : batch.total_size;
    const newProgress = newTotalSize > 0 ? (totalDownloaded / newTotalSize) * 100 : batch.progress;

    const next = new Map(batches);
    next.set(batchId, {
      ...batch,
      progress: Math.min(100, newProgress),
      speed: totalSpeed,
      downloaded_size: totalDownloaded,
      total_size: newTotalSize,
    });
    return next;
  }

  /** All cached items of one batch across source-filter cache keys. */
  private cachedBatchItems(batchId: string): DownloadTask[] {
    return [...this.batchItems]
      .filter(([key]) => key.split('|', 1)[0] === batchId)
      .flatMap(([, items]) => items);
  }

  /** Recompute stats and statusCounts from the current downloads + batchItems. */
  private recomputeStats(): void {
    const allTasks = [...this.downloads.values(), ...Array.from(this.batchItems.values()).flat()];
    let active_downloads = 0;
    let queued = 0;
    let completed = 0;
    let failed = 0;
    let paused = 0;
    let cancelled = 0;
    let total_speed = 0;

    for (const task of allTasks) {
      const state = task.state;
      if (
        state === 'DOWNLOADING' ||
        state === 'STARTING' ||
        state === 'EXTRACTING' ||
        state === 'IMPORTING'
      ) {
        active_downloads++;
        total_speed += task.speed ?? 0;
      } else if (state === 'QUEUED' || state === 'WAITING') queued++;
      else if (state === 'COMPLETED') completed++;
      else if (state === 'FAILED') failed++;
      else if (state === 'PAUSED') paused++;
      else if (state === 'CANCELLED') cancelled++;
    }

    this.stats = {
      active_downloads,
      queued,
      completed,
      failed,
      paused,
      cancelled,
      total_speed,
    };

    this.statusCounts = {
      downloading: active_downloads,
      queued,
      paused,
      completed,
      failed,
      cancelled,
      all: allTasks.length,
    };
  }

  /** Apply grouping to the current acquisitions and update batches/standalone/displayRows. */
  private applyGrouping(tasks: DownloadTask[]): void {
    const { batches, standalone, rows } = groupRows(tasks);
    const batchesMap = new Map<string, BatchSummary>();
    batches.forEach((b) => batchesMap.set(b.batch_id, b));
    const standaloneMap = new Map<string, DownloadTask>();
    standalone.forEach((t) => standaloneMap.set(t.id, t));

    this.batches = batchesMap;
    this.downloads = standaloneMap;
    this.displayRows = this.dedupeRows(rows);
    this.recomputeStats();
  }

  // ---------------------------------------------------------------------------
  // Data fetching
  // ---------------------------------------------------------------------------

  /**
   * Fetch all acquisitions via cursor loop (ceiling 2000), group them, and
   * update the store. Client-side pagination/sort/filter run over the result.
   */
  async fetchAll(): Promise<void> {
    return this.fetchBatches(1);
  }

  /**
   * Fetch acquisitions (cursor-paged up to CEILING), group by batch_id,
   * derive BatchSummary, and apply client-side pagination.
   */
  async fetchBatches(page?: number): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const allAcquisitions: AcquisitionDto[] = [];
      let cursor: string | null = null;
      let count = 0;

      // Cursor loop with ceiling
      while (count < CEILING) {
        const query: Query = { sort: 'created_desc', limit: String(LIMIT) };
        if (cursor) query.cursor = cursor;

        const pageData = await get<AcquisitionPage>('/api/acquisitions', { query });
        allAcquisitions.push(...pageData.items);
        count += pageData.items.length;

        if (!pageData.next_cursor || pageData.items.length === 0) break;
        cursor = pageData.next_cursor;
      }

      // ponytail: past ~2000 acquisitions, move to server-side batch pagination
      // (needs dedicated /api/acquisitions/batches endpoint).

      const tasks = allAcquisitions.map(acquisitionToTask);
      this.applyGrouping(tasks);

      // Client-side pagination
      const p = page ?? this.pagination.page;
      const { limit } = this.pagination;
      const total = this.batches.size + this.downloads.size;
      const totalPages = Math.max(1, Math.ceil(total / limit));

      this.pagination = { ...this.pagination, page: p, total, totalPages };
      this.loading = false;
      this._notify();
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to fetch acquisitions';
      console.error('[DownloadStore] Fetch error:', errorMsg);
      this.loading = false;
      this.error = errorMsg;
    }
  }

  /**
   * Fetch items of a batch: GET /api/acquisitions?batch=<id>
   */
  async fetchBatchItems(batchId: string): Promise<DownloadTask[]> {
    const { sourceFilter } = this.pagination;
    const cacheKey = `${batchId}|${sourceFilter ?? ''}`;
    const cached = this.batchItems.get(cacheKey);
    if (cached) return cached;

    try {
      const query: Query = { batch: batchId, sort: 'created_desc', limit: '200' };
      const page = await get<AcquisitionPage>('/api/acquisitions', { query });
      const items = this.dedupeTasks(page.items.map(acquisitionToTask));

      const next = new Map(this.batchItems);
      next.set(cacheKey, items);
      this.batchItems = next;
      return items;
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to fetch batch items';
      console.error('[DownloadStore] Fetch batch items error:', errorMsg);
      throw err;
    }
  }

  /** Drop all cached batch items. */
  invalidateBatchItemCache() {
    this.batchItems = new Map();
  }

  // ---------------------------------------------------------------------------
  // Pagination
  // ---------------------------------------------------------------------------

  async setPage(page: number): Promise<void> {
    this.pagination = { ...this.pagination, page };
    // Client-side pagination: no refetch needed, just notify
    this._notify();
  }

  async setSort(
    sortBy: PaginationState['sortBy'],
    sortDir: PaginationState['sortDir'],
  ): Promise<void> {
    this.pagination = { ...this.pagination, sortBy, sortDir, page: 1 };
    this._notify();
  }

  async setLimit(limit: number): Promise<void> {
    this.pagination = { ...this.pagination, limit, page: 1 };
    this._notify();
  }

  /** @param status - Status to filter by, or null for all */
  async setStatusFilter(status: DownloadState | null): Promise<void> {
    this.pagination = { ...this.pagination, statusFilter: status, page: 1 };
    this._notify();
  }

  /** Change the source filter; clears the batch item cache. */
  async setSourceFilter(source: string | null): Promise<void> {
    this.pagination = { ...this.pagination, sourceFilter: source, page: 1 };
    this.invalidateBatchItemCache();
    this._notify();
  }

  // ---------------------------------------------------------------------------
  // Actions
  // ---------------------------------------------------------------------------

  /**
   * Add a new download via `POST /api/acquisitions`, forwarding optional
   * batch grouping (`batch_id`, `batch_name`) and correlated title identity
   * (`media`, `target`) when supplied.
   */
  async addDownload(
    request: AddDownloadRequest,
    options: AddDownloadOptions = {},
  ): Promise<ApiResponse<AddDownloadResponse>> {
    try {
      const body: {
        url: string;
        batch_id?: string;
        batch_name?: string;
        media?: MediaRefDto;
        target?: TargetDto;
      } = {
        url: request.url || '',
      };
      if (request.batch_id) body.batch_id = request.batch_id;
      if (request.batch_name) body.batch_name = request.batch_name;

      const tmdb = request.tmdb;
      const mediaTitle = tmdb?.title?.trim() || '';
      if (tmdb && mediaTitle) {
        const isSeries = tmdb.media_type === 'tv';
        const rawYear =
          tmdb.year != null && String(tmdb.year).trim() !== '' ? Number(tmdb.year) : null;
        body.media = {
          type: isSeries ? 'series' : 'movie',
          tmdb: tmdb.tmdb_id && tmdb.tmdb_id > 0 ? Math.trunc(tmdb.tmdb_id) : null,
          tvdb: tmdb.tvdb_id && tmdb.tvdb_id > 0 ? Math.trunc(tmdb.tvdb_id) : null,
          imdb: null,
          title: mediaTitle,
          year:
            rawYear != null && Number.isFinite(rawYear) && rawYear > 0 ? Math.trunc(rawYear) : null,
        };
        if (!isSeries) {
          body.target = { kind: 'movie' };
        } else if (tmdb.season && tmdb.season >= 1 && tmdb.episode && tmdb.episode >= 1) {
          body.target = {
            kind: 'episode',
            season: Math.trunc(tmdb.season),
            episode: Math.trunc(tmdb.episode),
          };
        } else if (tmdb.season && tmdb.season >= 1) {
          body.target = {
            kind: 'season',
            season: Math.trunc(tmdb.season),
          };
        }
      }

      const payload: Partial<CreateAcquisitionRequest> & { url: string } = body;
      const created = await post<AcquisitionDto>('/api/acquisitions', payload);
      const task = acquisitionToTask(created);

      // Merge into store
      const { downloads, batchItems } = this.applyTaskToCaches(
        task,
        this.downloads,
        this.batchItems,
      );
      this.downloads = downloads;
      this.batchItems = batchItems;
      this.applyGrouping([
        ...this.downloads.values(),
        ...Array.from(this.batchItems.values()).flat(),
      ]);

      if (options.notify !== false) toasts.success(`Download added: ${task.filename}`);
      return {
        success: true,
        data: { success: true, task_id: task.id, filename: task.filename, state: task.state },
      };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to add download';
      if (!(err instanceof ApiError && err.status >= 400 && err.status < 500)) {
        console.error('[DownloadStore] Add error:', errorMsg);
      }
      if (options.notify !== false) toasts.error(`Failed to add download: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async pauseDownload(id: string): Promise<ApiResponse<void>> {
    try {
      await post<AcquisitionDto>(`/api/acquisitions/${encodeURIComponent(id)}/pause`, {});
      toasts.info('Download paused');
      return { success: true };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to pause download';
      console.error('[DownloadStore] Pause error:', errorMsg);
      toasts.error(`Failed to pause: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async resumeDownload(id: string): Promise<ApiResponse<void>> {
    try {
      await post<AcquisitionDto>(`/api/acquisitions/${encodeURIComponent(id)}/resume`, {});
      toasts.success('Download resumed');
      return { success: true };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to resume download';
      console.error('[DownloadStore] Resume error:', errorMsg);
      toasts.error(`Failed to resume: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  /**
   * Delete a download. Removes it from downloads and every batch item cache;
   * batch members trigger a batch refetch. Refreshes the library overview.
   */
  async deleteDownload(id: string): Promise<ApiResponse<void>> {
    try {
      let batchKey: string | undefined;
      const task = this.downloads.get(id);
      if (task?.batch_id) {
        batchKey = task.batch_id;
      } else {
        for (const [key, items] of this.batchItems) {
          if (items.some((item) => item.id === id)) {
            batchKey = key;
            break;
          }
        }
      }

      await del(`/api/acquisitions/${encodeURIComponent(id)}`);

      const next = new Map(this.downloads);
      next.delete(id);
      this.downloads = next;
      if (batchKey) this.batchItems = removeFromBatchItemCache(this.batchItems, id);

      toasts.info('Download deleted');
      if (batchKey) {
        this.fetchBatches().catch((err) =>
          console.error('Failed to refetch batches after delete:', err),
        );
      }
      fetchLibraryOverview().catch(() => {});
      return { success: true };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to delete download';
      console.error('[DownloadStore] Delete error:', errorMsg);
      toasts.error(`Failed to delete: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async retryDownload(id: string): Promise<ApiResponse<void>> {
    try {
      await post<AcquisitionDto>(`/api/acquisitions/${encodeURIComponent(id)}/retry`, {});
      toasts.success('Download retry initiated');
      return { success: true };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to retry download';
      console.error('[DownloadStore] Retry error:', errorMsg);
      toasts.error(`Failed to retry: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  /**
   * Redownload: map to retry. A completed row may answer 409 — surface the message.
   */
  async redownload(id: string): Promise<ApiResponse<void>> {
    try {
      await post<AcquisitionDto>(`/api/acquisitions/${encodeURIComponent(id)}/retry`, {});
      toasts.success('Re-download initiated');
      return { success: true };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to re-download';
      console.error('[DownloadStore] Redownload error:', errorMsg);
      toasts.error(`Failed to re-download: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async redownloadBatch(id: string): Promise<ApiResponse<AffectedResponse>> {
    try {
      // Collect member ids from cached batch items
      const items = this.cachedBatchItems(id);
      if (items.length === 0) throw new Error('No batch items cached');

      const ids = items.map((i) => i.id).slice(0, 200); // cap at 200
      const response = await post<BatchResponse>('/api/acquisitions/batch', {
        action: 'retry',
        ids,
      });
      const affected = response.results.filter((r) => r.ok).length;

      toasts.success(`Re-download initiated for ${affected} task${affected !== 1 ? 's' : ''}`);
      this.fetchBatches().catch(() => {});
      return { success: true, data: { affected } };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to re-download batch';
      console.error('[DownloadStore] Redownload batch error:', errorMsg);
      toasts.error(`Failed to re-download batch: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  /**
   * Pause all: batch action over matching ids, cap 200.
   */
  async pauseAll(): Promise<ApiResponse<AffectedResponse>> {
    try {
      const allTasks = [...this.downloads.values(), ...Array.from(this.batchItems.values()).flat()];
      const ids = allTasks
        .filter((t) => t.state !== 'COMPLETED' && t.state !== 'FAILED' && t.state !== 'CANCELLED')
        .map((t) => t.id)
        .slice(0, 200);

      if (ids.length === 0) return { success: true, data: { affected: 0 } };

      const response = await post<BatchResponse>('/api/acquisitions/batch', {
        action: 'pause',
        ids,
      });
      const affected = response.results.filter((r) => r.ok).length;

      toasts.info(`Paused ${affected} download${affected !== 1 ? 's' : ''}`);
      return { success: true, data: { affected } };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to pause all downloads';
      console.error('[DownloadStore] Pause all error:', errorMsg);
      toasts.error(`Failed to pause all: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async resumeAll(): Promise<ApiResponse<AffectedResponse>> {
    try {
      const allTasks = [...this.downloads.values(), ...Array.from(this.batchItems.values()).flat()];
      const ids = allTasks
        .filter((t) => t.state === 'PAUSED')
        .map((t) => t.id)
        .slice(0, 200);

      if (ids.length === 0) return { success: true, data: { affected: 0 } };

      const response = await post<BatchResponse>('/api/acquisitions/batch', {
        action: 'resume',
        ids,
      });
      const affected = response.results.filter((r) => r.ok).length;

      toasts.success(`Resumed ${affected} download${affected !== 1 ? 's' : ''}`);
      return { success: true, data: { affected } };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to resume all downloads';
      console.error('[DownloadStore] Resume all error:', errorMsg);
      toasts.error(`Failed to resume all: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async pauseBatch(batchId: string): Promise<ApiResponse<AffectedResponse>> {
    try {
      const items = this.cachedBatchItems(batchId);
      if (items.length === 0) throw new Error('No batch items cached');

      const ids = items.map((i) => i.id).slice(0, 200);
      const response = await post<BatchResponse>('/api/acquisitions/batch', {
        action: 'pause',
        ids,
      });
      const affected = response.results.filter((r) => r.ok).length;

      toasts.info(`Paused ${affected} download${affected !== 1 ? 's' : ''} in batch`);
      this.fetchBatches().catch((err) =>
        console.error('Failed to refetch batches after pause:', err),
      );
      return { success: true, data: { affected } };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to pause batch';
      toasts.error(`Failed to pause batch: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async resumeBatch(batchId: string): Promise<ApiResponse<AffectedResponse>> {
    try {
      const items = this.cachedBatchItems(batchId);
      if (items.length === 0) throw new Error('No batch items cached');

      const ids = items.map((i) => i.id).slice(0, 200);
      const response = await post<BatchResponse>('/api/acquisitions/batch', {
        action: 'resume',
        ids,
      });
      const affected = response.results.filter((r) => r.ok).length;

      toasts.success(`Resumed ${affected} download${affected !== 1 ? 's' : ''} in batch`);
      this.fetchBatches().catch((err) =>
        console.error('Failed to refetch batches after resume:', err),
      );
      return { success: true, data: { affected } };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to resume batch';
      toasts.error(`Failed to resume batch: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async deleteBatch(batchId: string): Promise<ApiResponse<AffectedResponse>> {
    try {
      const items = this.cachedBatchItems(batchId);
      if (items.length === 0) throw new Error('No batch items cached');

      const ids = items.map((i) => i.id).slice(0, 200);
      const response = await post<BatchResponse>('/api/acquisitions/batch', {
        action: 'remove',
        ids,
      });
      const affected = response.results.filter((r) => r.ok).length;

      toasts.info(`Deleted ${affected} download${affected !== 1 ? 's' : ''} in batch`);
      await this.fetchBatches();
      fetchLibraryOverview().catch(() => {});
      return { success: true, data: { affected } };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to delete batch';
      toasts.error(`Failed to delete batch: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  // ---------------------------------------------------------------------------
  // WebSocket
  // ---------------------------------------------------------------------------

  /**
   * Register WebSocket handlers via realtime().subscribe('acquisition', ...).
   * Call once.
   */
  initWebSocket(): void {
    if (this.stopFeed) return;

    const handlers: TopicHandlers = {
      onEvents: (items: EventItem[]) => this.onEvents(items),
      onResync: () => {
        void this.fetchBatches();
      },
    };
    this.stopFeed = realtime().subscribe('acquisition', handlers);
  }

  private onEvents(items: EventItem[]): void {
    const relevant = items.filter((item) => EVENT_KINDS.has(item.event.kind));
    if (relevant.length === 0) return;

    for (const item of relevant) {
      const event = item.event;
      if (event.kind === 'acquisition_changed') {
        const id = event.id;
        const existing =
          this.downloads.get(id) ||
          Array.from(this.batchItems.values())
            .flat()
            .find((t) => t.id === id);

        if (existing) {
          // Merge progress/state and live ETA while preserving correlated media IDs
          const nextState = mapState(event.state);
          const updated: DownloadTask = {
            ...existing,
            state: nextState,
            progress: percentOf(event.progress) ?? existing.progress,
            downloaded: event.progress?.done_bytes ?? existing.downloaded,
            speed: event.progress?.bytes_per_sec ?? existing.speed,
            eta: event.progress
              ? liveEtaSecondsOf(nextState, event.progress)
              : isTerminalOrPausedState(nextState)
                ? 0
                : existing.eta,
          };
          const { downloads, batchItems } = this.applyTaskToCaches(
            updated,
            this.downloads,
            this.batchItems,
          );
          this.downloads = downloads;
          this.batchItems = batchItems;

          // Live batch header metrics
          if (updated.batch_id) {
            const cached = this.cachedBatchItems(updated.batch_id);
            this.batches = this.patchBatchMetrics(this.batches, updated.batch_id, cached);
          }

          emitDownloadEvent('TASK_UPDATED', updated);
          if (updated.state === 'COMPLETED') emitDownloadEvent('TASK_COMPLETED', updated);
        } else {
          // Unknown id: fetch it
          void this.fetchOne(id);
        }
      } else if (event.kind === 'acquisition_removed') {
        const id = event.id;
        const next = new Map(this.downloads);
        next.delete(id);
        this.downloads = next;
        this.batchItems = removeFromBatchItemCache(this.batchItems, id);
      }
    }

    this.recomputeStats();
    this._notify();
  }

  private async fetchOne(id: string): Promise<void> {
    try {
      const dto = await get<AcquisitionDto>(`/api/acquisitions/${encodeURIComponent(id)}`);
      const task = acquisitionToTask(dto);
      const { downloads, batchItems } = this.applyTaskToCaches(
        task,
        this.downloads,
        this.batchItems,
      );
      this.downloads = downloads;
      this.batchItems = batchItems;
      this.applyGrouping([
        ...this.downloads.values(),
        ...Array.from(this.batchItems.values()).flat(),
      ]);
      this._notify();
    } catch {
      // Gone or not readable: the next resync reloads the page.
    }
  }

  // ---------------------------------------------------------------------------
  // Svelte 4 store contract (backward compat)
  // ---------------------------------------------------------------------------

  /**
   * Subscribe to state snapshots (called immediately, then after each
   * fetch/websocket update). Returns the unsubscribe function.
   */
  subscribe(fn: (v: DownloadStoreState) => void): () => void {
    this._subscribers.add(fn);
    fn(this.snapshot());
    return () => {
      this._subscribers.delete(fn);
    };
  }
}

// ============================================================================
// Download events (UI side-channel, e.g. completion toasts / sounds)
// ============================================================================

const downloadEvents = typeof window !== 'undefined' ? new EventTarget() : null;

function emitDownloadEvent(type: DownloadEventType, task: DownloadTask) {
  downloadEvents?.dispatchEvent(new CustomEvent(type, { detail: task }));
}

/**
 * Listen for TASK_UPDATED / TASK_STARTED / TASK_COMPLETED re-broadcast by the
 * store (`event.detail` is the DownloadTask). Returns an unsubscribe function
 * (no-op during SSR).
 */
export function onDownloadEvent(
  type: DownloadEventType,
  listener: (event: CustomEvent<DownloadTask>) => void,
): () => void {
  if (!downloadEvents) return () => {};
  const handler = listener as EventListener;
  downloadEvents.addEventListener(type, handler);
  return () => downloadEvents.removeEventListener(type, handler);
}

/**
 * Global store instance
 */
export const downloadStore = new DownloadStore();

// ============================================================================
// Svelte 4 compat readable stores (re-emit on every store notification)
// ============================================================================

function makeReadable<T>(getter: () => T) {
  return {
    subscribe(fn: (value: T) => void): () => void {
      return downloadStore.subscribe(() => {
        fn(getter());
      });
    },
  };
}

/** The only compat readable referenced by the 2026-09-02 build. */
export const engineStats = makeReadable<EngineStats>(() => downloadStore.stats);

// Legacy compat readables
export const downloads = makeReadable<DownloadTask[]>(() => downloadStore.downloadList);
export const batches = makeReadable<BatchSummary[]>(() => downloadStore.batchList);
export const activeDownloads = makeReadable<DownloadTask[]>(
  () => downloadStore.activeDownloadsList,
);
export const queuedDownloads = makeReadable<DownloadTask[]>(
  () => downloadStore.queuedDownloadsList,
);
export const completedDownloads = makeReadable<DownloadTask[]>(
  () => downloadStore.completedDownloadsList,
);
export const failedDownloads = makeReadable<DownloadTask[]>(
  () => downloadStore.failedDownloadsList,
);
export const pausedDownloads = makeReadable<DownloadTask[]>(
  () => downloadStore.pausedDownloadsList,
);
export const statusCounts = makeReadable<StatusCounts>(() => downloadStore.statusCounts);
export const paginationState = makeReadable<PaginationState>(() => downloadStore.pagination);
export const isLoading = makeReadable<boolean>(() => downloadStore.loading);
export const storeError = makeReadable<string | null>(() => downloadStore.error);

// ============================================================================
// Formatting helpers
// ============================================================================

/** 1024-based, 2 decimals. Non-finite/negative/zero → "0 B". */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0 || bytes === 0) return '0 B';
  const k = 1024;
  const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return `${(bytes / Math.pow(k, i)).toFixed(2)} ${sizes[i]}`;
}

export function formatSpeed(bytesPerSec: number | string): string {
  return `${formatBytes(Number(bytesPerSec))}/s`;
}

/** "1h 5m" / "3m 20s" / "45s"; "--" when unknown. */
export function formatETA(seconds: number | undefined | null): string {
  if (!seconds || seconds <= 0) return '--';
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const secs = Math.floor(seconds % 60);
  if (hours > 0) return `${hours}h ${minutes}m`;
  if (minutes > 0) return `${minutes}m ${secs}s`;
  return `${secs}s`;
}

/** Baseline helper; not referenced by the 2026-09-02 build. */
export function getStateColor(state: DownloadState): string {
  switch (state) {
    case 'DOWNLOADING':
    case 'STARTING':
      return 'blue';
    case 'COMPLETED':
      return 'green';
    case 'FAILED':
      return 'red';
    case 'PAUSED':
      return 'orange';
    default:
      return 'gray';
  }
}
