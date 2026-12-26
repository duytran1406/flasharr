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

import { cardTransfer, indexCardTransfers, type CardIdentity } from '$lib/utils/mediaCardStatus';
import { buildTvRoutePath } from '$lib/utils/tvRoute';
import { del, get, post, type Query } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { AcquisitionEvaluationDto } from '$lib/api/generated/AcquisitionEvaluationDto';
import type { AcquisitionPage } from '$lib/api/generated/AcquisitionPage';
import type { BatchResponse } from '$lib/api/generated/BatchResponse';
import type { CreateAcquisitionRequest } from '$lib/api/generated/CreateAcquisitionRequest';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { FileDto } from '$lib/api/generated/FileDto';
import type { FileResolutionDecisionDto } from '$lib/api/generated/FileResolutionDecisionDto';
import type { MediaKindDto } from '$lib/api/generated/MediaKindDto';
import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
import type { TargetDto } from '$lib/api/generated/TargetDto';
import type { TorrentActionResponseDto } from '$lib/api/generated/TorrentActionResponseDto';
import type { TorrentInspectDto } from '$lib/api/generated/TorrentInspectDto';
import { realtime, type TopicHandlers } from '$lib/api/socket';
import {
  buildTitleBatchGroups,
  titleGroupsToDisplayRows,
} from '$lib/components/downloads/batchHierarchy';
import { fetchLibraryOverview } from './arr';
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
  tmdb_year?: number | null;
  collection_id?: number | null;
  collection_name?: string | null;
  tmdb_season?: number | null;
  tmdb_episode?: number | null;
  target?: TargetDto | null;
  files?: FileDto[];
  /** File-row identity only; id remains the acquisition command target. */
  file_key?: string;
  file_name?: string;
  file_progress_known?: boolean;
  file_size_known?: boolean;
  file_state?: NonNullable<FileDto['tracking']>['state'];
  /** Detail route resolved by the backend (`/tv/:id` or `/movie/:id`) */
  info_path?: string | null;

  /** Quality description (e.g., "WEB-DL-1080p") */
  quality?: string | null;
  /** Resolution shorthand (e.g., "1080p", "2160p") */
  resolution?: string | null;

  /** Current zero-based plan step and total plan steps from AcquisitionDto */
  step_index?: number;
  step_total?: number;
  fallback_reason?: string | null;
  /** True when placement failed because a destination file already exists. */
  needs_evaluation?: boolean;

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
  collection_id?: number | null;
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
  torrent_base64?: string;
  torrent_filename?: string;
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
  sortBy: 'added' | 'status' | 'source' | 'filename' | 'size' | 'progress' | 'speed' | 'eta';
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
  return Math.min(100, Math.round((progress.done_bytes / progress.total_bytes) * 1000) / 10);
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

const BTIH_HEX_RE = /^[0-9a-f]{40}$/i;
const BTIH_B32_RE = /^[a-z2-7]{32}$/i;

function extractBtihHash(value: string | null | undefined): string | null {
  const trimmed = value?.trim() ?? '';
  if (!trimmed) return null;
  if (BTIH_HEX_RE.test(trimmed)) return trimmed.toLowerCase();
  if (BTIH_B32_RE.test(trimmed)) return trimmed.toUpperCase();
  return null;
}

function extractHostName(display: string | null | undefined): string {
  const raw = display?.trim() ?? '';
  const withoutScheme = raw.includes('://') ? (raw.split('://', 2)[1] ?? '') : '';
  if (!withoutScheme) return '';
  return withoutScheme.split('/')[0] ?? '';
}

function parseReleaseQualityFromTitle(title: string): {
  resolution: string | null;
  quality: string | null;
} {
  if (!title) return { resolution: null, quality: null };
  const resMatch = title.match(/\b(2160p|4k|1080p|720p|576p|480p)\b/i);
  const rawRes = resMatch ? resMatch[1]!.toUpperCase() : null;
  const resolution = rawRes === '4K' ? '2160p' : rawRes ? rawRes.toLowerCase() : null;

  const srcMatch = title.match(/\b(REMUX|BLURAY|BLU-RAY|BDRIP|WEB-DL|WEBDL|WEBRIP|HDTV|DVDRIP)\b/i);
  let sourceTag: string | null = null;
  if (srcMatch) {
    const up = srcMatch[1]!.toUpperCase();
    if (up === 'WEBDL' || up === 'WEB-DL') sourceTag = 'WEB-DL';
    else if (up === 'WEBRIP') sourceTag = 'WEBRip';
    else if (up === 'BLURAY' || up === 'BLU-RAY') sourceTag = 'BluRay';
    else if (up === 'BDRIP') sourceTag = 'BDRip';
    else if (up === 'DVDRIP') sourceTag = 'DVDRip';
    else sourceTag = up;
  }

  const codecMatch = title.match(/\b(HEVC|H\.?265|X265|AVC|H\.?264|X264|AV1)\b/i);
  let codecTag: string | null = null;
  if (codecMatch) {
    const up = codecMatch[1]!.toUpperCase().replace('.', '');
    if (up === 'H265' || up === 'X265' || up === 'HEVC') codecTag = 'x265';
    else if (up === 'H264' || up === 'X264' || up === 'AVC') codecTag = 'x264';
    else codecTag = up;
  }

  const parts = [resolution, sourceTag, codecTag].filter((v): v is string => Boolean(v));
  return {
    resolution,
    quality: parts.length > 0 ? parts.join(' · ') : null,
  };
}

/**
 * Map AcquisitionDto to DownloadTask shape, wiring live `eta_seconds` (from
 * `dto.eta_seconds` or `dto.progress.eta_seconds`), active step source/provider
 * metadata (`debrid_item`, `torrent`, `hosted_*`, `info_hash`, `provider_label`),
 * and exact correlated media identifiers (`tmdb_id`, `tvdb_id`, `media_kind`).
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

  const sourceKind = dto.source.kind;
  const providerHint = (dto.provider_label ?? '').trim().toLowerCase();
  const displayLower = (dto.source.display ?? '').trim().toLowerCase();
  const isDebridDto =
    sourceKind === 'debrid_item' ||
    dto.transport === 'debrid_http' ||
    /\b(torbox|debrid|real-debrid|alldebrid|premiumize|offcloud)\b/.test(providerHint);
  const isDirectHttpDto =
    !isDebridDto &&
    (sourceKind === 'hosted_file' || sourceKind === 'hosted_folder') &&
    (providerHint === 'direct http' ||
      (displayLower.includes('://') && !displayLower.includes('fshare.')));

  let download_source: string | null = null;
  if (sourceKind === 'torrent') download_source = 'torrent';
  else if (isDebridDto) download_source = 'torbox';
  else if (isDirectHttpDto) download_source = 'http';
  else if (sourceKind === 'hosted_file' || sourceKind === 'hosted_folder')
    download_source = 'fshare';

  const infoHash = extractBtihHash(dto.info_hash) ?? extractBtihHash(dto.source.display);
  const defaultProvider = isDebridDto
    ? 'Debrid'
    : sourceKind === 'torrent'
      ? 'Embedded BitTorrent'
      : isDirectHttpDto
        ? 'Direct HTTP'
        : 'Fshare';
  const providerLabel = dto.provider_label?.trim() || defaultProvider;
  const transport =
    dto.transport?.trim() ||
    (sourceKind === 'debrid_item'
      ? 'debrid_http'
      : sourceKind === 'torrent'
        ? 'bittorrent'
        : 'http');
  const hostName = extractHostName(dto.source.display);
  const sourceDisplay = dto.source.display?.trim() || '';
  const placedDestination = dto.files.find((file) => file.placed_path)?.placed_path ?? undefined;
  const { resolution, quality } = parseReleaseQualityFromTitle(dto.title);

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
  const category =
    mediaType === 'movie'
      ? 'Movies'
      : mediaType === 'tv'
        ? 'TV Series'
        : /\bS\d{1,2}(?:E\d{1,3})?\b/i.test(dto.title)
          ? 'TV Series'
          : 'General';
  const tmdbTitle = dto.media_ref?.title?.trim() ? dto.media_ref.title.trim() : null;
  const tmdbYear =
    dto.media_ref?.year != null && dto.media_ref.year > 0 ? dto.media_ref.year : null;
  const collectionId =
    dto.media_ref?.collection_id != null && dto.media_ref.collection_id > 0
      ? dto.media_ref.collection_id
      : null;
  const collectionName = dto.media_ref?.collection_name?.trim()
    ? dto.media_ref.collection_name.trim()
    : null;
  const target = dto.target ?? null;
  const tmdbSeason = target?.kind === 'episode' || target?.kind === 'season' ? target.season : null;
  const tmdbEpisode = target?.kind === 'episode' ? target.episode : null;
  const infoPath =
    mediaType === 'tv'
      ? buildTvRoutePath({ tvdbId, tmdbId })
      : mediaType === 'movie' && tmdbId != null
        ? `/movie/${tmdbId}`
        : null;

  return {
    id: dto.id,
    url: sourceDisplay || undefined,
    original_url:
      sourceKind === 'hosted_file' || sourceKind === 'hosted_folder'
        ? sourceDisplay || undefined
        : infoHash
          ? `magnet:?xt=urn:btih:${infoHash}`
          : undefined,
    destination: placedDestination,
    filename: dto.title,
    state: mappedState,
    progress,
    size,
    downloaded,
    speed,
    eta,
    host: hostName || providerLabel.toLowerCase(),
    category,
    priority: 0,
    segments: 0,
    retry_count: 0,
    created_at: new Date(dto.created_at).toISOString(),
    started_at: null,
    completed_at: dto.state === 'completed' ? new Date(dto.updated_at).toISOString() : null,
    wait_until: null,
    error_message: dto.error?.message ?? null,
    download_source,
    external_provider: providerLabel,
    external_id: infoHash,
    info_hash: infoHash,
    execution_strategy: transport,
    batch_id: dto.batch_id,
    batch_name: dto.batch_name,
    tvdb_id: tvdbId,
    tmdb_id: tmdbId,
    media_kind: mediaKind,
    media_type: mediaType,
    tmdb_title: tmdbTitle,
    tmdb_year: tmdbYear,
    collection_id: collectionId,
    collection_name: collectionName,
    tmdb_season: tmdbSeason,
    tmdb_episode: tmdbEpisode,
    target,
    files: dto.files,
    quality,
    resolution,
    step_index: dto.step_index,
    step_total: dto.step_total,
    fallback_reason: dto.fallback_reason,
    needs_evaluation:
      Boolean(dto.needs_evaluation) ||
      (mappedState === 'FAILED' &&
        Boolean(dto.error?.message?.toLowerCase().includes('already exists'))),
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
const EVENT_KINDS = new Set(['acquisition_changed', 'acquisition_removed', 'settings_changed']);

class DownloadStore {
  // ---------------------------------------------------------------------------
  // Reactive state
  // ---------------------------------------------------------------------------
  /** Authoritative map of every acquisition mapped to DownloadTask, keyed by task.id. */
  allTasks = $state<Map<string, DownloadTask>>(new Map());
  downloads = $state<Map<string, DownloadTask>>(new Map());
  /** Canonical Title-Batch summaries derived from allTasks */
  batches = $state<Map<string, BatchSummary>>(new Map());
  /** Pre-populated batch items keyed `"<batch_id>|<sourceFilter>"` */
  batchItems = $state<Map<string, DownloadTask[]>>(new Map());
  /** Row order of top-level Title Batches */
  displayRows = $state<DisplayRowRef[]>([]);
  private cardTransfers = $derived(indexCardTransfers(this.allTasks.values()));

  transferFor(identity: CardIdentity): string | null {
    return cardTransfer(this.cardTransfers, identity);
  }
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
    limit: 9,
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

  /** Every task across all Title Batches (sorted by created_at desc) */
  allTaskList: DownloadTask[] = $derived.by(() =>
    Array.from(this.allTasks.values()).sort(
      (a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime(),
    ),
  );

  /** Unbatched standalone downloads (empty under canonical batch-per-title grouping) */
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

  /** Active downloads across all batches */
  activeDownloadsList: DownloadTask[] = $derived.by(() =>
    this.allTaskList.filter(
      (d) =>
        d.state === 'DOWNLOADING' ||
        d.state === 'STARTING' ||
        d.state === 'EXTRACTING' ||
        d.state === 'IMPORTING',
    ),
  );

  /** Queued downloads across all batches */
  queuedDownloadsList: DownloadTask[] = $derived.by(() =>
    this.allTaskList.filter((d) => d.state === 'QUEUED' || d.state === 'WAITING'),
  );

  /** Completed downloads across all batches */
  completedDownloadsList: DownloadTask[] = $derived.by(() =>
    this.allTaskList.filter((d) => d.state === 'COMPLETED'),
  );

  /** Failed downloads across all batches */
  failedDownloadsList: DownloadTask[] = $derived.by(() =>
    this.allTaskList.filter((d) => d.state === 'FAILED'),
  );

  /** Paused downloads across all batches */
  pausedDownloadsList: DownloadTask[] = $derived.by(() =>
    this.allTaskList.filter((d) => d.state === 'PAUSED'),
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

  /** All items belonging to a canonical or server batchId. */
  private resolveBatchTasks(batchId: string): DownloadTask[] {
    const direct = this.batchItems.get(`${batchId}|`);
    if (direct && direct.length > 0) return direct;
    const fromCache = [...this.batchItems]
      .filter(([key]) => key.split('|', 1)[0] === batchId)
      .flatMap(([, items]) => items);
    if (fromCache.length > 0) return this.dedupeTasks(fromCache);
    return Array.from(this.allTasks.values()).filter((t) => t.batch_id === batchId);
  }

  /** Recompute stats and statusCounts from every unique task in `allTasks`. */
  private recomputeStats(): void {
    const tasks = Array.from(this.allTasks.values());
    let active_downloads = 0;
    let queued = 0;
    let completed = 0;
    let failed = 0;
    let paused = 0;
    let cancelled = 0;
    let total_speed = 0;

    for (const task of tasks) {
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
      all: tasks.length,
    };
  }

  /**
   * Synchronize `batches`, `batchItems`, `downloads`, `displayRows`, `stats`,
   * and `statusCounts` from `allTasks` using canonical Title-Batch grouping.
   */
  private syncDerivedFromAllTasks(): void {
    const tasks = Array.from(this.allTasks.values());
    const titleGroups = buildTitleBatchGroups(tasks, 'ALL');
    const batchesMap = new Map<string, BatchSummary>();
    const nextBatchItems = new Map<string, DownloadTask[]>();

    const sortedGroups = titleGroups.toSorted(
      (a, b) => new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime(),
    );

    for (const group of sortedGroups) {
      if (group.hierarchyKind === 'movie') continue;
      let state: DownloadState = 'COMPLETED';
      if (group.failedCount > 0) state = 'FAILED';
      else if (group.activeCount > 0) state = 'DOWNLOADING';
      else if (group.pausedCount > 0 && group.completedCount < group.totalItems) state = 'PAUSED';
      else if (group.queuedCount > 0) state = 'QUEUED';

      batchesMap.set(group.batchId, {
        batch_id: group.batchId,
        batch_name: group.batchName,
        total_items: group.totalItems,
        completed_items: group.completedCount,
        failed_items: group.failedCount,
        downloading_items: group.activeCount,
        paused_items: group.pausedCount,
        queued_items: group.queuedCount,
        total_size: group.totalSize,
        downloaded_size: group.downloaded,
        progress: group.progress,
        speed: group.speed,
        created_at: group.createdAt,
        source: group.source,
        state,
      });
      nextBatchItems.set(`${group.batchId}|`, group.downloads);
    }

    this.batches = batchesMap;
    this.batchItems = nextBatchItems;
    const rows = titleGroupsToDisplayRows(sortedGroups);
    this.downloads = new Map(
      rows.flatMap((row) => (row.kind === 'download' ? [[row.id, row.download] as const] : [])),
    );
    this.displayRows = this.dedupeRows(rows.map(({ kind, id }) => ({ kind, id })));
    this.recomputeStats();
  }

  // ---------------------------------------------------------------------------
  // Data fetching
  // ---------------------------------------------------------------------------

  /**
   * Fetch all acquisitions via cursor loop (ceiling 2000), group them into
   * canonical Title Batches, and update the store.
   */
  async fetchAll(): Promise<void> {
    return this.fetchBatches(1);
  }

  /**
   * Fetch acquisitions (cursor-paged up to CEILING), derive canonical Title
   * Batches, and apply client-side pagination.
   */
  async fetchBatches(page?: number): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const allAcquisitions: AcquisitionDto[] = [];
      let cursor: string | null = null;
      let count = 0;

      while (count < CEILING) {
        const query: Query = { sort: 'created_desc', limit: String(LIMIT) };
        if (cursor) query.cursor = cursor;

        const pageData = await get<AcquisitionPage>('/api/acquisitions', { query });
        allAcquisitions.push(...pageData.items);
        count += pageData.items.length;

        if (!pageData.next_cursor || pageData.items.length === 0) break;
        cursor = pageData.next_cursor;
      }

      const nextAll = new Map<string, DownloadTask>();
      for (const dto of allAcquisitions) {
        const task = this.clearErrorIfActive(acquisitionToTask(dto));
        nextAll.set(task.id, task);
      }
      this.allTasks = nextAll;
      this.syncDerivedFromAllTasks();

      const p = page ?? this.pagination.page;
      const { limit } = this.pagination;
      const total = this.batches.size;
      const totalPages = Math.max(1, Math.ceil(total / limit));

      this.pagination = { ...this.pagination, page: p, total, totalPages };
      this.loading = false;
      this._notify();
    } catch (err) {
      this.loading = false;
      // The API client already routes an expired session to the login gate.
      if (err instanceof ApiError && err.code === 'session_required') return;
      this.error = err instanceof Error ? err.message : 'Failed to fetch acquisitions';
      console.error('[DownloadStore] Fetch error:', this.error);
    }
  }

  /**
   * Return items of a batch from the pre-populated store cache, falling back
   * to `GET /api/acquisitions?batch=<id>` only when absent in memory.
   */
  async fetchBatchItems(batchId: string): Promise<DownloadTask[]> {
    const resolved = this.resolveBatchTasks(batchId);
    if (resolved.length > 0) return resolved;

    try {
      const query: Query = { batch: batchId, sort: 'created_desc', limit: '200' };
      const page = await get<AcquisitionPage>('/api/acquisitions', { query });
      const items = this.dedupeTasks(page.items.map(acquisitionToTask));
      if (items.length > 0) {
        const nextAll = new Map(this.allTasks);
        for (const item of items) nextAll.set(item.id, this.clearErrorIfActive(item));
        this.allTasks = nextAll;
        this.syncDerivedFromAllTasks();
      }
      return items;
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to fetch batch items';
      console.error('[DownloadStore] Fetch batch items error:', errorMsg);
      throw err;
    }
  }

  /** Re-sync batch items from `allTasks`. */
  invalidateBatchItemCache() {
    this.syncDerivedFromAllTasks();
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
        torrent_base64?: string;
        torrent_filename?: string;
        batch_id?: string;
        batch_name?: string;
        media?: MediaRefDto;
        target?: TargetDto;
      } = {
        url: request.url || '',
      };
      if (request.torrent_base64) body.torrent_base64 = request.torrent_base64;
      if (request.torrent_filename) body.torrent_filename = request.torrent_filename;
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
          collection_id:
            tmdb.collection_id && tmdb.collection_id > 0 ? Math.trunc(tmdb.collection_id) : null,
          collection_name: tmdb.collection_name?.trim() || null,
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
      const task = this.clearErrorIfActive(acquisitionToTask(created));

      const nextAll = new Map(this.allTasks);
      nextAll.set(task.id, task);
      this.allTasks = nextAll;
      this.syncDerivedFromAllTasks();
      this._notify();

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
      const updated = await post<AcquisitionDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/pause`,
        {},
      );
      this.upsertFromDto(updated);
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
      const updated = await post<AcquisitionDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/resume`,
        {},
      );
      this.upsertFromDto(updated);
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
   * Delete a single download and refresh derived batches + library overview.
   */
  async deleteDownload(id: string): Promise<ApiResponse<void>> {
    try {
      await del(`/api/acquisitions/${encodeURIComponent(id)}`);
      const nextAll = new Map(this.allTasks);
      nextAll.delete(id);
      this.allTasks = nextAll;
      this.syncDerivedFromAllTasks();
      this._notify();

      toasts.info('Download deleted');
      fetchLibraryOverview().catch(() => {});
      return { success: true };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to delete download';
      console.error('[DownloadStore] Delete error:', errorMsg);
      toasts.error(`Failed to delete: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async retryFileImport(id: string, name: string): Promise<ApiResponse<void>> {
    const file = this.allTasks.get(id)?.files?.find((file) => file.name === name);
    if (file?.tracking?.state !== 'failed') {
      return { success: false, error: 'Only failed file imports can be retried' };
    }
    try {
      const updated = await post<AcquisitionDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/files/retry-import`,
        { name },
      );
      this.upsertFromDto(updated);
      toasts.success('File import retry initiated');
      return { success: true };
    } catch (err) {
      const error = err instanceof Error ? err.message : 'Failed to retry file import';
      toasts.error(error);
      return { success: false, error };
    }
  }

  async evaluateDownload(id: string): Promise<AcquisitionEvaluationDto> {
    return get<AcquisitionEvaluationDto>(
      `/api/acquisitions/${encodeURIComponent(id)}/evaluate`,
    );
  }

  async inspectTorrent(id: string): Promise<TorrentInspectDto> {
    return get<TorrentInspectDto>(
      `/api/acquisitions/${encodeURIComponent(id)}/torrent`,
    );
  }

  async reannounceTorrent(id: string): Promise<ApiResponse<TorrentActionResponseDto>> {
    try {
      const data = await post<TorrentActionResponseDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/torrent/reannounce`,
        {},
      );
      toasts.success(data.message || 'Re-announced to tracker(s)');
      return { success: true, data };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to re-announce torrent';
      toasts.error(errorMsg);
      return { success: false, error: errorMsg };
    }
  }

  async recheckTorrent(id: string): Promise<ApiResponse<TorrentActionResponseDto>> {
    try {
      const data = await post<TorrentActionResponseDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/torrent/recheck`,
        {},
      );
      toasts.success(data.message || 'Queued file integrity recheck');
      return { success: true, data };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to recheck torrent';
      toasts.error(errorMsg);
      return { success: false, error: errorMsg };
    }
  }

  async stopSeedingTorrent(id: string): Promise<ApiResponse<TorrentActionResponseDto>> {
    try {
      const data = await post<TorrentActionResponseDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/torrent/stop-seeding`,
        {},
      );
      if (data.ok) toasts.success(data.message || 'Seeding stopped');
      else toasts.info(data.message || 'Torrent is not currently seeding');
      return { success: true, data };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to stop seeding';
      toasts.error(errorMsg);
      return { success: false, error: errorMsg };
    }
  }

  async resolveDownloadEvaluation(
    id: string,
    decisions: FileResolutionDecisionDto[],
  ): Promise<ApiResponse<DownloadTask>> {
    try {
      const updated = await post<AcquisitionDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/evaluate/resolve`,
        { decisions },
      );
      this.upsertFromDto(updated);
      const task = acquisitionToTask(updated);
      toasts.success(
        decisions.length === 1
          ? `Conflict resolved (${decisions[0]!.action})`
          : `Resolved ${decisions.length} file conflicts`,
      );
      return { success: true, data: task };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to resolve conflict';
      toasts.error(`Failed to resolve conflict: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async retryPlacement(id: string): Promise<ApiResponse<DownloadTask>> {
    try {
      const updated = await post<AcquisitionDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/retry-placement`,
        {},
      );
      this.upsertFromDto(updated);
      toasts.success('Placement retry initiated');
      return { success: true, data: acquisitionToTask(updated) };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to retry placement';
      toasts.error(`Failed to retry placement: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  async retryDownload(id: string): Promise<ApiResponse<void>> {
    try {
      const updated = await post<AcquisitionDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/retry`,
        {},
      );
      this.upsertFromDto(updated);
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
      const updated = await post<AcquisitionDto>(
        `/api/acquisitions/${encodeURIComponent(id)}/retry`,
        {},
      );
      this.upsertFromDto(updated);
      toasts.success('Re-download initiated');
      return { success: true };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : 'Failed to re-download';
      console.error('[DownloadStore] Redownload error:', errorMsg);
      toasts.error(`Failed to re-download: ${errorMsg}`);
      return { success: false, error: errorMsg };
    }
  }

  private upsertFromDto(dto: AcquisitionDto): void {
    const task = this.clearErrorIfActive(acquisitionToTask(dto));
    const nextAll = new Map(this.allTasks);
    nextAll.set(task.id, task);
    this.allTasks = nextAll;
    this.syncDerivedFromAllTasks();
    this._notify();
  }

  /**
   * Execute a chunked bulk action (`pause` | `resume` | `retry` | `remove`) across
   * arbitrary task IDs (used for Title Batches, Season Sub-groups, and Multi-Select).
   */
  async runBulkTaskAction(
    action: 'pause' | 'resume' | 'retry' | 'remove',
    rawIds: string[],
  ): Promise<ApiResponse<AffectedResponse>> {
    try {
      const uniqueIds = [...new Set(rawIds.filter(Boolean))];
      if (uniqueIds.length === 0) return { success: true, data: { affected: 0 } };

      let affected = 0;
      const succeededIds: string[] = [];
      for (let start = 0; start < uniqueIds.length; start += 200) {
        const chunk = uniqueIds.slice(start, start + 200);
        const response = await post<BatchResponse>('/api/acquisitions/batch', {
          action,
          ids: chunk,
        });
        for (const r of response.results) {
          if (r.ok) {
            affected++;
            succeededIds.push(r.id);
          }
        }
      }

      if (action === 'remove') {
        const nextAll = new Map(this.allTasks);
        for (const removedId of succeededIds) nextAll.delete(removedId);
        this.allTasks = nextAll;
        this.syncDerivedFromAllTasks();
        this._notify();
        fetchLibraryOverview().catch(() => {});
      } else {
        this.fetchBatches().catch(() => {});
      }

      return { success: true, data: { affected } };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : `Failed to ${action} tasks`;
      return { success: false, error: errorMsg };
    }
  }

  async redownloadBatch(
    batchId: string,
    explicitIds?: string[],
  ): Promise<ApiResponse<AffectedResponse>> {
    const ids = explicitIds ?? this.resolveBatchTasks(batchId).map((i) => i.id);
    if (ids.length === 0) return { success: false, error: 'No tasks in batch' };
    const res = await this.runBulkTaskAction('retry', ids);
    if (res.success) {
      const affected = res.data?.affected ?? 0;
      toasts.success(`Re-download initiated for ${affected} task${affected !== 1 ? 's' : ''}`);
    } else {
      toasts.error(`Failed to re-download batch: ${res.error}`);
    }
    return res;
  }

  async retryBatch(
    batchId: string,
    explicitIds?: string[],
  ): Promise<ApiResponse<AffectedResponse>> {
    const tasks = explicitIds
      ? explicitIds
          .map((id) => this.allTasks.get(id))
          .filter((t): t is DownloadTask => t !== undefined)
      : this.resolveBatchTasks(batchId);
    const retryableIds = tasks
      .filter((t) => t.state === 'FAILED' || t.state === 'CANCELLED')
      .map((t) => t.id);
    const ids = retryableIds.length > 0 ? retryableIds : tasks.map((t) => t.id);
    if (ids.length === 0) return { success: false, error: 'No retryable tasks in batch' };
    const res = await this.runBulkTaskAction('retry', ids);
    if (res.success) {
      const affected = res.data?.affected ?? 0;
      toasts.success(`Retried ${affected} task${affected !== 1 ? 's' : ''}`);
    } else {
      toasts.error(`Failed to retry batch: ${res.error}`);
    }
    return res;
  }

  async pauseAll(): Promise<ApiResponse<AffectedResponse>> {
    const ids = Array.from(this.allTasks.values())
      .filter(
        (t) =>
          t.state === 'QUEUED' ||
          t.state === 'STARTING' ||
          t.state === 'DOWNLOADING' ||
          t.state === 'WAITING',
      )
      .map((t) => t.id);
    if (ids.length === 0) return { success: true, data: { affected: 0 } };
    const res = await this.runBulkTaskAction('pause', ids);
    if (res.success) {
      const affected = res.data?.affected ?? 0;
      toasts.info(`Paused ${affected} download${affected !== 1 ? 's' : ''}`);
    } else {
      toasts.error(`Failed to pause all: ${res.error}`);
    }
    return res;
  }

  async resumeAll(): Promise<ApiResponse<AffectedResponse>> {
    const ids = Array.from(this.allTasks.values())
      .filter((t) => t.state === 'PAUSED')
      .map((t) => t.id);
    if (ids.length === 0) return { success: true, data: { affected: 0 } };
    const res = await this.runBulkTaskAction('resume', ids);
    if (res.success) {
      const affected = res.data?.affected ?? 0;
      toasts.success(`Resumed ${affected} download${affected !== 1 ? 's' : ''}`);
    } else {
      toasts.error(`Failed to resume all: ${res.error}`);
    }
    return res;
  }

  async pauseBatch(
    batchId: string,
    explicitIds?: string[],
  ): Promise<ApiResponse<AffectedResponse>> {
    const tasks = explicitIds
      ? explicitIds
          .map((id) => this.allTasks.get(id))
          .filter((t): t is DownloadTask => t !== undefined)
      : this.resolveBatchTasks(batchId);
    if (tasks.length === 0 && (!explicitIds || explicitIds.length === 0)) {
      return { success: false, error: 'No tasks in batch' };
    }
    const pauseable = tasks
      .filter(
        (t) =>
          t.state === 'QUEUED' ||
          t.state === 'STARTING' ||
          t.state === 'DOWNLOADING' ||
          t.state === 'WAITING',
      )
      .map((t) => t.id);
    const ids = pauseable.length > 0 ? pauseable : (explicitIds ?? tasks.map((t) => t.id));
    const res = await this.runBulkTaskAction('pause', ids);
    if (res.success) {
      const affected = res.data?.affected ?? 0;
      toasts.info(`Paused ${affected} download${affected !== 1 ? 's' : ''} in batch`);
    } else {
      toasts.error(`Failed to pause batch: ${res.error}`);
    }
    return res;
  }

  async resumeBatch(
    batchId: string,
    explicitIds?: string[],
  ): Promise<ApiResponse<AffectedResponse>> {
    const tasks = explicitIds
      ? explicitIds
          .map((id) => this.allTasks.get(id))
          .filter((t): t is DownloadTask => t !== undefined)
      : this.resolveBatchTasks(batchId);
    if (tasks.length === 0 && (!explicitIds || explicitIds.length === 0)) {
      return { success: false, error: 'No tasks in batch' };
    }
    const pausedIds = tasks.filter((t) => t.state === 'PAUSED').map((t) => t.id);
    const ids = pausedIds.length > 0 ? pausedIds : (explicitIds ?? tasks.map((t) => t.id));
    const res = await this.runBulkTaskAction('resume', ids);
    if (res.success) {
      const affected = res.data?.affected ?? 0;
      toasts.success(`Resumed ${affected} download${affected !== 1 ? 's' : ''} in batch`);
    } else {
      toasts.error(`Failed to resume batch: ${res.error}`);
    }
    return res;
  }

  async deleteBatch(
    batchId: string,
    explicitIds?: string[],
  ): Promise<ApiResponse<AffectedResponse>> {
    const ids = explicitIds ?? this.resolveBatchTasks(batchId).map((i) => i.id);
    if (ids.length === 0) return { success: false, error: 'No tasks in batch' };
    const res = await this.runBulkTaskAction('remove', ids);
    if (res.success) {
      const affected = res.data?.affected ?? 0;
      toasts.info(`Deleted ${affected} download${affected !== 1 ? 's' : ''} in batch`);
    } else {
      toasts.error(`Failed to delete batch: ${res.error}`);
    }
    return res;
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
    // Metadata changes can regroup old acquisitions without changing their transfer state.
    if (
      items.some(
        ({ event }) => event.kind === 'settings_changed' && event.section === 'library_collections',
      )
    ) {
      void this.fetchBatches();
    }
    const relevant = items.filter((item) => EVENT_KINDS.has(item.event.kind));
    if (relevant.length === 0) return;

    const nextAll = new Map(this.allTasks);
    let mutated = false;

    for (const item of relevant) {
      const event = item.event;
      if (event.kind === 'acquisition_changed') {
        const id = event.id;
        const existing = nextAll.get(id);

        if (existing) {
          const filesAppeared =
            (existing.files?.length ?? 0) === 0 && (event.files?.length ?? 0) > 0;
          const isPlaceholderTitle = /^Torrent(?:\s+[0-9a-f]{6,40})?$/i.test(
            existing.filename?.trim() ?? '',
          );
          if (
            (existing.step_index != null && event.step_index !== existing.step_index) ||
            filesAppeared ||
            (isPlaceholderTitle && (event.files?.length ?? 0) > 0)
          ) {
            void this.fetchOne(id);
          }
          const nextState = mapState(event.state);
          const updated = this.clearErrorIfActive({
            ...existing,
            state: nextState,
            files: event.files ?? existing.files,
            progress: percentOf(event.progress) ?? existing.progress,
            size: event.progress?.total_bytes ?? existing.size,
            downloaded: event.progress?.done_bytes ?? existing.downloaded,
            speed: event.progress?.bytes_per_sec ?? existing.speed,
            step_index: event.step_index,
            step_total: event.step_total,
            fallback_reason: event.fallback_reason,
            eta: event.progress
              ? liveEtaSecondsOf(nextState, event.progress)
              : isTerminalOrPausedState(nextState)
                ? 0
                : existing.eta,
          });
          nextAll.set(id, updated);
          mutated = true;

          emitDownloadEvent('TASK_UPDATED', updated);
          if (updated.state === 'COMPLETED') emitDownloadEvent('TASK_COMPLETED', updated);
        } else {
          void this.fetchOne(id);
        }
      } else if (event.kind === 'acquisition_removed') {
        if (nextAll.delete(event.id)) {
          mutated = true;
        }
      }
    }

    if (mutated) {
      this.allTasks = nextAll;
      this.syncDerivedFromAllTasks();
      this._notify();
    }
  }

  private async fetchOne(id: string): Promise<void> {
    try {
      const dto = await get<AcquisitionDto>(`/api/acquisitions/${encodeURIComponent(id)}`);
      this.upsertFromDto(dto);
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
