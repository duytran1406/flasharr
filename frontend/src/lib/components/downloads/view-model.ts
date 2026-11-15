/**
 * One view-model for the downloads table and the mobile view (task M2-8): the
 * row logic exists once, here, and both renderings read it.
 */

import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { AcquisitionStateDto } from '$lib/api/generated/AcquisitionStateDto';
import type { OriginDto } from '$lib/api/generated/OriginDto';
import type { AcquisitionAction } from '$lib/stores/acquisitions.svelte';

/** What the UI calls a download's status. */
export interface StatusView {
  label: string;
  /** `active`, `done`, `waiting` or `failed` — picks the colour token. */
  tone: 'active' | 'done' | 'waiting' | 'failed';
}

/** One rendered row. */
export interface DownloadRow {
  id: string;
  title: string;
  state: AcquisitionStateDto;
  status: StatusView;
  origin: string;
  source: string;
  progress: number | null;
  progressLabel: string;
  speed: string;
  size: string;
  error: string | null;
  addedAt: string;
  /** Actions the current state allows. */
  actions: AcquisitionAction[];
  /**
   * `Step 2 of 2` while a plan has more than one step; `null` for a
   * single-step plan, where the label would say nothing.
   */
  stepLabel: string | null;
  /**
   * Set when an earlier step was abandoned, so this one is a fallback: the
   * note names the step that failed and why (A-M4-4).
   */
  fallbackNote: string | null;
}

const STATE_LABELS: Record<AcquisitionStateDto, StatusView> = {
  queued: { label: 'Queued', tone: 'waiting' },
  resolving: { label: 'Starting', tone: 'active' },
  downloading: { label: 'Downloading', tone: 'active' },
  placing: { label: 'Placing', tone: 'active' },
  importing: { label: 'Importing', tone: 'active' },
  completed: { label: 'Completed', tone: 'done' },
  paused: { label: 'Paused', tone: 'waiting' },
  waiting: { label: 'Waiting', tone: 'waiting' },
  failed: { label: 'Failed', tone: 'failed' },
  cancelled: { label: 'Cancelled', tone: 'failed' },
};

const ORIGIN_LABELS: Record<OriginDto, string> = {
  ui: 'You',
  sonarr: 'Sonarr',
  radarr: 'Radarr',
};

/** The actions a state allows, in the order the UI shows them. */
function actionsFor(state: AcquisitionStateDto): AcquisitionAction[] {
  switch (state) {
    case 'queued':
    case 'resolving':
    case 'downloading':
    case 'waiting':
      return ['pause', 'cancel', 'remove'];
    case 'paused':
      return ['resume', 'cancel', 'remove'];
    case 'failed':
    case 'cancelled':
      return ['retry', 'remove'];
    case 'placing':
    case 'importing':
      return ['cancel'];
    case 'completed':
      return ['remove'];
  }
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined) return '—';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 100 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

export function formatSpeed(bytesPerSecond: number | null | undefined): string {
  if (bytesPerSecond === null || bytesPerSecond === undefined || bytesPerSecond <= 0) return '—';
  return `${formatBytes(bytesPerSecond)}/s`;
}

/** `mm:ss`, or `h mm` when longer than an hour; `—` while unknown. */
export function formatEta(progress: AcquisitionDto['progress']): string {
  if (!progress?.total_bytes || !progress.bytes_per_sec) return '—';
  const remaining = (progress.total_bytes - progress.done_bytes) / progress.bytes_per_sec;
  if (remaining <= 0) return '—';
  const minutes = Math.floor(remaining / 60);
  const seconds = Math.round(remaining % 60);
  if (minutes >= 60) return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
  return `${minutes}:${String(seconds).padStart(2, '0')}`;
}

/** The row the table and the mobile view render. */
export function rowOf(acquisition: AcquisitionDto): DownloadRow {
  const { progress } = acquisition;
  const error =
    acquisition.error && acquisition.state === 'failed' ? acquisition.error.message : null;
  const stepLabel =
    acquisition.step_total > 1
      ? `Step ${acquisition.step_index + 1} of ${acquisition.step_total}`
      : null;
  const fallbackNote =
    acquisition.fallback_reason !== null
      ? `Fell back to step ${acquisition.step_index + 1}: ${acquisition.fallback_reason}`
      : null;
  return {
    id: acquisition.id,
    title: acquisition.title,
    state: acquisition.state,
    status: STATE_LABELS[acquisition.state],
    origin: ORIGIN_LABELS[acquisition.origin],
    source: acquisition.source.display,
    progress: progress ? progress.percent : null,
    progressLabel: progress ? `${Math.floor(progress.percent ?? 0)}%` : '',
    speed: formatSpeed(progress?.bytes_per_sec),
    size: formatBytes(progress?.total_bytes),
    error,
    addedAt: new Date(acquisition.created_at).toLocaleDateString(),
    actions: actionsFor(acquisition.state),
    stepLabel,
    fallbackNote,
  };
}

/** Every row, in the order the server sent. */
export function rowsOf(items: AcquisitionDto[]): DownloadRow[] {
  return items.map(rowOf);
}
