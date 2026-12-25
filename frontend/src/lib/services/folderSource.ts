/**
 * Folder cache / folder-source adapter for the v2 catalog API.
 *
 * v2 endpoints:
 *   GET  /api/catalog/sync-status  → SyncStatusDto
 *   GET  /api/catalog/sources      → FolderSourceListDto
 *   POST /api/catalog/sync         → 202 | ApiError
 *
 * The legacy `FolderCacheStatus` shape the modal and the settings UI expect is
 * wider than what v2 provides (diff counts, progress phases, file count). Until
 * the backend gains a richer sync report, the missing fields are filled with
 * zeroes / null — the modal's diff/progress rows render as empty.
 */

import { get, post } from '$lib/api/client';
import type { ApiError } from '$lib/api/errors';
import type { FolderSourceListDto } from '$lib/api/generated/FolderSourceListDto';
import type { SyncStatusDto } from '$lib/api/generated/SyncStatusDto';

export interface FolderCacheSyncProgress {
  phase: string;
  total_sources: number;
  completed_sources: number;
  folders_scanned: number;
  items_found: number;
  current_source: string | null;
  current_folder: string | null;
  started_at: string | null;
  completed_at: string | null;
  outcome: string | null;
  errors: string[];
}

export interface FolderCacheStatus {
  last_sync: string | null;
  total_items: number;
  folder_count: number;
  file_count: number;
  is_syncing: boolean;
  last_diff_added: number;
  last_diff_removed: number;
  last_diff_changed: number;
  last_sync_report: string | null;
  last_error: string | null;
  progress: FolderCacheSyncProgress;
}

export async function getFolderCacheStatus(): Promise<FolderCacheStatus | null> {
  try {
    const [syncStatus, sources] = await Promise.all([
      get<SyncStatusDto>('/api/catalog/sync-status'),
      get<FolderSourceListDto>('/api/catalog/sources'),
    ]);
    // v2 last_sync is epoch seconds (Rust `as_secs()`). The legacy UI reads it as
    // a numeric string and compares with `Date.now() / 1000`, so pass raw seconds.
    const lastSyncMs = syncStatus.last_sync != null ? String(syncStatus.last_sync) : null;
    const failed = syncStatus.status === 'failed';
    const idle: FolderCacheStatus['progress'] = {
      phase: failed ? 'failed' : 'idle',
      total_sources: 0,
      completed_sources: 0,
      folders_scanned: 0,
      items_found: 0,
      current_source: null,
      current_folder: null,
      started_at: null,
      completed_at: null,
      outcome: failed ? 'failed' : 'idle',
      errors: [],
    };
    return {
      last_sync: lastSyncMs,
      total_items: Number(syncStatus.total_items),
      folder_count: sources.sources.length,
      file_count: 0, // v2 has no file count; catalog stores only total items.
      is_syncing: syncStatus.status === 'syncing',
      last_diff_added: 0,
      last_diff_removed: 0,
      last_diff_changed: 0,
      last_sync_report: null, // v2 sync service does not emit a diff report yet.
      last_error: syncStatus.last_error,
      progress: idle,
    };
  } catch {
    return null;
  }
}

export interface StartSyncResult {
  ok: boolean;
  alreadyRunning: boolean;
  message: string;
}

export async function startFolderCacheSync(): Promise<StartSyncResult> {
  try {
    await post<void>('/api/catalog/sync');
    return { ok: true, alreadyRunning: false, message: 'Folder cache sync started' };
  } catch (err) {
    const apiErr = err as ApiError;
    const msg = apiErr?.message ?? '';
    const alreadyRunning = msg.toLowerCase().includes('already running');
    return {
      ok: false,
      alreadyRunning,
      message: alreadyRunning ? 'Folder cache sync already running' : msg || 'Failed to trigger folder cache sync',
    };
  }
}
