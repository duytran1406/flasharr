/**
 * Library CRUD helpers for Movie & TV detail pages (standalone Radarr / Sonarr).
 *
 * Pure request builders + plain-English copy helpers are unit-tested in
 * `libraryCrud.test.ts`. Option loading is memoised per library kind so the
 * several action panels mounted on one detail page never fire duplicate
 * requests (and nothing here polls).
 */

import { api } from '$lib/api/client';
import type { AddTitleRequest } from '$lib/api/generated/AddTitleRequest';
import type { EditTitleRequest } from '$lib/api/generated/EditTitleRequest';
import type { ManualImportRequest } from '$lib/api/generated/ManualImportRequest';
import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
import type { TagDto } from '$lib/api/generated/TagDto';
import { getBackdropUrl, getPosterUrl } from '$lib/services/tmdb';

export type LibraryTitleKind = 'movies' | 'series';
export type ArrLibraryName = 'radarr' | 'sonarr';
export type MovieMinimumAvailability = 'announced' | 'in_cinemas' | 'released';

export const SYNTHETIC_EXTERNAL_ID_MIN = 1_900_000_000;
export const SYNTHETIC_EXTERNAL_ID_MAX = 2_100_000_000;

/** True when `id` is a synthetic FNV hash assigned during offline disk folder scanning. */
export function isSyntheticExternalId(id: number | null | undefined): boolean {
  return (
    typeof id === 'number' &&
    Number.isFinite(id) &&
    id >= SYNTHETIC_EXTERNAL_ID_MIN &&
    id < SYNTHETIC_EXTERNAL_ID_MAX
  );
}

/** Returns `id` only when it is a genuine positive TMDB/TVDB identifier (not `0` or synthetic). */
export function realExternalId(id: number | null | undefined): number | null {
  return typeof id === 'number' && Number.isInteger(id) && id > 0 && !isSyntheticExternalId(id)
    ? id
    : null;
}

/** Extracts `library_id` from `/movie/lib-42` fallback routes (`null` for TMDB-keyed routes). */
export function parseLibraryRouteId(param: string | null | undefined): number | null {
  if (!param) return null;
  const match = /^lib-(\d+)$/i.exec(param.trim());
  if (!match) return null;
  const parsed = Number(match[1]);
  return Number.isInteger(parsed) && parsed > 0 ? parsed : null;
}

export interface LibraryOptions {
  rootFolders: RootFolderDto[];
  qualityProfiles: QualityProfileDto[];
  tags: TagDto[];
}

export interface AddTitleChoices {
  tmdbId?: number | null;
  tvdbId?: number | null;
  rootFolderId?: number | null;
  qualityProfileId?: number | null;
  monitored: boolean;
  tags?: string[];
  seasonFolder?: boolean;
  searchOnAdd: boolean;
}

export interface EditTitleChoices {
  monitored?: boolean;
  qualityProfileId?: number;
  rootFolderId?: number;
  moveFiles?: boolean;
  tags?: string[];
  seasonFolder?: boolean;
  minimumAvailability?: MovieMinimumAvailability;
}

export function arrLibraryFor(kind: LibraryTitleKind): ArrLibraryName {
  return kind === 'movies' ? 'radarr' : 'sonarr';
}

export function titleNoun(kind: LibraryTitleKind): 'Movie' | 'Series' {
  return kind === 'movies' ? 'Movie' : 'Series';
}

function positiveInt(value: number | null | undefined): number | null {
  return typeof value === 'number' && Number.isInteger(value) && value > 0 ? value : null;
}

function cleanTags(tags: readonly string[] | undefined): string[] {
  const seen: string[] = [];
  for (const raw of tags ?? []) {
    const label = raw.trim();
    if (label && !seen.some((s) => s.toLowerCase() === label.toLowerCase())) seen.push(label);
  }
  return seen;
}

/**
 * Exact `POST /api/library/{movies|series}` body. Sonarr needs a TVDB id and
 * Radarr needs a TMDB id (`library_write.rs::media_from_ids`), so the wrong
 * id is dropped and the missing one throws a plain-English error.
 */
export function buildAddTitleRequest(
  kind: LibraryTitleKind,
  choices: AddTitleChoices,
): AddTitleRequest {
  const tmdb = positiveInt(choices.tmdbId);
  const tvdb = positiveInt(choices.tvdbId);
  if (kind === 'series' && tvdb === null) {
    throw new Error(
      'This series has no TheTVDB ID yet, so it cannot be tracked. Try again after metadata refreshes.',
    );
  }
  if (kind === 'movies' && tmdb === null) {
    throw new Error('This movie has no TMDB ID, so it cannot be tracked.');
  }
  const rootFolderId = positiveInt(choices.rootFolderId);
  const qualityProfileId = positiveInt(choices.qualityProfileId);
  return {
    tmdb_id: kind === 'movies' ? tmdb : null,
    tvdb_id: kind === 'series' ? tvdb : null,
    root_folder_id: rootFolderId !== null ? BigInt(rootFolderId) : null,
    quality_profile_id: qualityProfileId !== null ? BigInt(qualityProfileId) : null,
    monitored: choices.monitored,
    tags: cleanTags(choices.tags),
    season_folder: kind === 'series' ? (choices.seasonFolder ?? true) : null,
    search_on_add: choices.searchOnAdd,
  };
}

/** Exact `PATCH /api/library/{movies|series}/:id` body; untouched fields stay `null`. */
export function buildEditTitleRequest(choices: EditTitleChoices): EditTitleRequest {
  const qualityProfileId = positiveInt(choices.qualityProfileId);
  const rootFolderId = positiveInt(choices.rootFolderId);
  const req: EditTitleRequest = {
    monitored: typeof choices.monitored === 'boolean' ? choices.monitored : null,
    quality_profile_id: qualityProfileId !== null ? BigInt(qualityProfileId) : null,
    tags: choices.tags ? cleanTags(choices.tags) : null,
    root_folder_id: rootFolderId !== null ? BigInt(rootFolderId) : null,
    move_files: rootFolderId !== null ? Boolean(choices.moveFiles) : null,
  };
  if (typeof choices.seasonFolder === 'boolean') {
    req.season_folder = choices.seasonFolder;
  }
  if (choices.minimumAvailability) {
    req.minimum_availability = choices.minimumAvailability;
  }
  return req;
}

/** Build a title-scoped `POST /api/library/{movies|series}/import` payload. */
export function buildTitleImportRequest(
  libraryId: number | null | undefined,
  folder: string,
  files: readonly string[],
  upgrade: boolean,
): ManualImportRequest | null {
  const cleanFolder = folder.trim();
  const cleanFiles = files.map((f) => f.trim()).filter((f) => f.length > 0);
  if (!cleanFolder && cleanFiles.length === 0) return null;
  const id = positiveInt(libraryId);
  const req: ManualImportRequest = {
    folder: cleanFolder || null,
    files: cleanFiles,
    upgrade,
  };
  if (id !== null) {
    req.library_id = id;
  }
  return req;
}

export const MINIMUM_AVAILABILITY_OPTIONS: ReadonlyArray<{
  value: MovieMinimumAvailability;
  label: string;
  hint: string;
}> = [
  {
    value: 'announced',
    label: 'Announced',
    hint: 'Allow Auto-Grab as soon as any matching release appears online.',
  },
  {
    value: 'in_cinemas',
    label: 'In Cinemas',
    hint: 'Wait until theatrical release date before grabbing releases.',
  },
  {
    value: 'released',
    label: 'Released (Digital / Physical)',
    hint: 'Recommended — wait for official digital or Blu-ray release window to avoid early CAMs.',
  },
];

export function normalizeMinimumAvailability(
  raw: string | null | undefined,
): MovieMinimumAvailability {
  const clean = (raw ?? '').trim().toLowerCase();
  if (clean === 'announced') return 'announced';
  if (clean === 'in_cinemas' || clean === 'incinemas' || clean === 'in cinemas') {
    return 'in_cinemas';
  }
  return 'released';
}

export function formatPlacedKind(raw: string | null | undefined): string {
  const clean = (raw ?? '').trim().toLowerCase();
  if (clean === 'hardlink') return 'Hardlink';
  if (clean === 'move' || clean === 'moved') return 'Moved';
  if (clean === 'copy' || clean === 'copied') return 'Copied';
  if (clean === 'symlink') return 'Symlink';
  if (clean === 'adopted' || clean === 'existing' || clean === 'scan') return 'Adopted on Disk';
  return clean ? clean.charAt(0).toUpperCase() + clean.slice(1) : 'Tracked';
}

export function formatHistoryEvent(eventType: string | null | undefined): {
  label: string;
  tone: 'success' | 'primary' | 'warning' | 'danger' | 'default';
} {
  const clean = (eventType ?? '').trim().toLowerCase();
  if (clean === 'grabbed') return { label: 'Grabbed', tone: 'primary' };
  if (clean === 'imported' || clean === 'download_folder_imported') {
    return { label: 'Imported', tone: 'success' };
  }
  if (clean === 'upgraded') return { label: 'Upgraded', tone: 'success' };
  if (clean === 'failed' || clean === 'download_failed') {
    return { label: 'Failed', tone: 'danger' };
  }
  if (clean === 'deleted' || clean === 'movie_file_deleted' || clean === 'episode_file_deleted') {
    return { label: 'File Deleted', tone: 'warning' };
  }
  if (clean === 'ignored') return { label: 'Ignored', tone: 'default' };
  return { label: clean || 'Event', tone: 'default' };
}

export function formatWantedStatus(
  state: string | null | undefined,
  reason: string | null | undefined,
): { label: string; tone: 'success' | 'primary' | 'warning' | 'danger' | 'default' } {
  const s = (state ?? '').trim().toLowerCase();
  const r = (reason ?? '').trim().toLowerCase();
  if (s === 'held') return { label: 'Held for Better Release', tone: 'warning' };
  if (s === 'searching') return { label: 'Searching Indexers', tone: 'primary' };
  if (s === 'grabbed') return { label: 'Release Grabbed', tone: 'success' };
  if (s === 'waiting_air_date') return { label: 'Waiting for Release Date', tone: 'default' };
  if (s === 'paused') return { label: 'Search paused', tone: 'default' };
  if (r === 'cutoff_unmet' || r === 'upgrade') {
    return { label: 'Watching for Quality Upgrade', tone: 'primary' };
  }
  if (r === 'retry_after_fail') return { label: 'Retrying After Failure', tone: 'warning' };
  return { label: 'Missing · Wanted', tone: 'warning' };
}

/** `?delete_files=…&add_import_list_exclusion=…` for `DELETE /api/library/{kind}/:id`. */
export function buildRemoveQuery(options: { deleteFiles: boolean; addExclusion: boolean }): {
  delete_files: boolean;
  add_import_list_exclusion: boolean;
} {
  return {
    delete_files: options.deleteFiles,
    add_import_list_exclusion: options.addExclusion,
  };
}

/** The root folder that contains `path` (longest matching prefix), if any. */
export function matchRootFolder(
  path: string | null | undefined,
  folders: readonly RootFolderDto[],
): RootFolderDto | null {
  if (!path) return null;
  const normalize = (p: string) => p.replace(/\/+$/, '').toLowerCase();
  const target = normalize(path);
  let best: RootFolderDto | null = null;
  for (const folder of folders) {
    const root = normalize(folder.path);
    if (!root) continue;
    if (target === root || target.startsWith(`${root}/`)) {
      if (!best || root.length > normalize(best.path).length) best = folder;
    }
  }
  return best;
}

/** A quality profile by case-insensitive name. */
export function matchQualityProfile(
  name: string | null | undefined,
  profiles: readonly QualityProfileDto[],
): QualityProfileDto | null {
  if (!name) return null;
  const wanted = name.trim().toLowerCase();
  return profiles.find((p) => p.name.trim().toLowerCase() === wanted) ?? null;
}

/** "1.2 TB free" style label for a root folder option. */
export function formatFreeSpace(bytes: number | null | undefined): string {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes < 0) return '';
  const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const rounded = value >= 100 || unit === 0 ? Math.round(value) : Math.round(value * 10) / 10;
  return `${rounded} ${units[unit]} free`;
}

export function rootFolderLabel(folder: RootFolderDto): string {
  const free = formatFreeSpace(folder.free_space);
  return free ? `${folder.path} · ${free}` : folder.path;
}

/** Plain-English consequence of a remove, used in the confirm dialog and toast. */
export function describeRemoveOutcome(
  kind: LibraryTitleKind,
  options: { deleteFiles: boolean; addExclusion: boolean },
): string {
  const noun = kind === 'movies' ? 'movie' : 'series';
  const files = options.deleteFiles
    ? `Flasharr stops tracking this ${noun} and permanently deletes its video files from disk.`
    : `Flasharr stops tracking this ${noun}. Video files stay on disk.`;
  const lists = options.addExclusion
    ? ' Watchlist auto-sync will not add it back.'
    : ' Watchlist auto-sync may add it back later.';
  return `${files}${lists}`;
}

/** Plain-English summary of what turning Auto-Grab on/off does. */
export function describeAutoGrab(kind: LibraryTitleKind, monitored: boolean): string {
  if (kind === 'movies') {
    return monitored
      ? 'If Auto-Grab is enabled in settings, Flasharr downloads a matching movie and upgrades it until the cutoff.'
      : 'Paused. Existing files stay on disk. You can still search manually.';
  }
  return monitored
    ? 'If Auto-Grab is enabled in settings, Flasharr can download aired episodes and quality upgrades.'
    : 'Paused. Existing files stay on disk. You can still search manually.';
}

export function episodeKey(season: number, episode: number): string {
  return `S${String(season).padStart(2, '0')}E${String(episode).padStart(2, '0')}`;
}

/**
 * Resolve a poster/still path without double-wrapping `/api/images/...` or
 * local `/images/placeholder*` static paths. Returns `null` when only the
 * container's placeholder artwork should be shown.
 */
export function resolveMediaPosterSrc(
  path: string | null | undefined,
  size: Parameters<typeof getPosterUrl>[1] = 'w500',
): string | null {
  if (!path) return null;
  const trimmed = path.trim();
  if (!trimmed || trimmed.startsWith('/images/placeholder')) return null;
  if (
    trimmed.startsWith('/api/images/') ||
    trimmed.startsWith('/images/') ||
    trimmed.startsWith('http://') ||
    trimmed.startsWith('https://') ||
    trimmed.startsWith('data:')
  ) {
    return trimmed;
  }
  return getPosterUrl(trimmed, size);
}

/**
 * Resolve a backdrop path without double-wrapping local or already-proxied URLs.
 */
export function resolveMediaBackdropSrc(
  path: string | null | undefined,
  size: Parameters<typeof getBackdropUrl>[1] = 'original',
): string | null {
  if (!path) return null;
  const trimmed = path.trim();
  if (!trimmed || trimmed.startsWith('/images/placeholder')) return null;
  if (
    trimmed.startsWith('/api/images/') ||
    trimmed.startsWith('/images/') ||
    trimmed.startsWith('http://') ||
    trimmed.startsWith('https://') ||
    trimmed.startsWith('data:')
  ) {
    return trimmed;
  }
  return getBackdropUrl(trimmed, size);
}

/** Parse comma-separated tag input and merge case-insensitively into `existing`. */
export function mergeTagLabels(existing: readonly string[], rawInput: string): string[] {
  const next = [...existing];
  for (const part of rawInput.split(',')) {
    const label = part.trim();
    if (!label) continue;
    if (!next.some((item) => item.toLowerCase() === label.toLowerCase())) {
      next.push(label);
    }
  }
  return next;
}

// ---------------------------------------------------------------------------
// Memoised option loading
// ---------------------------------------------------------------------------

const optionsMemo = new Map<ArrLibraryName, Promise<LibraryOptions>>();

/**
 * Root folders, quality profiles and tags for one library, loaded once per
 * page session. Failures resolve to empty lists so forms still render; call
 * `invalidateLibraryOptions()` after editing profiles elsewhere.
 */
export function loadLibraryOptions(kind: LibraryTitleKind): Promise<LibraryOptions> {
  const library = arrLibraryFor(kind);
  const cached = optionsMemo.get(library);
  if (cached) return cached;
  const query = { query: { library } };
  const request = Promise.all([
    api.get<RootFolderDto[]>('/api/arr/config/root-folders', query).catch(() => []),
    api.get<QualityProfileDto[]>('/api/arr/config/quality-profiles', query).catch(() => []),
    api.get<TagDto[]>('/api/arr/config/tags', query).catch(() => []),
  ]).then(([rootFolders, qualityProfiles, tags]) => {
    const result = {
      rootFolders: Array.isArray(rootFolders) ? rootFolders : [],
      qualityProfiles: Array.isArray(qualityProfiles) ? qualityProfiles : [],
      tags: Array.isArray(tags) ? tags : [],
    };
    if (
      result.rootFolders.length === 0 &&
      result.qualityProfiles.length === 0 &&
      result.tags.length === 0
    ) {
      // Nothing came back (likely offline); let the next mount retry.
      optionsMemo.delete(library);
    }
    return result;
  });
  optionsMemo.set(library, request);
  return request;
}

export function invalidateLibraryOptions(): void {
  optionsMemo.clear();
}
