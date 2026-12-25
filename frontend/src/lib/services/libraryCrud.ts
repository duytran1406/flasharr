/**
 * Unified Library CRUD helpers for `/library`, `/discover`, `/movie/[id]`,
 * `/tv/[id]`, and `/library/series/[id]`.
 *
 * Pure request builders, selection maths, metadata formatters and plain-English
 * messages live here so they can be unit tested; `libraryActions` wraps every
 * write route from `library_write.rs` with one toast per outcome. All HTTP goes
 * through `$lib/api/client`.
 */
import { api } from '$lib/api/client';
import { getBackdropUrl, getPosterUrl } from '$lib/services/tmdb';
import { toasts } from '$lib/stores/toasts';
import { fetchCardLibraryItems } from '$lib/stores/arr';
export { mapToSeries as toCardSeries, mapToMovie as toCardMovie } from '$lib/stores/arr';
import type { AddTitleRequest } from '$lib/api/generated/AddTitleRequest';
import type { BulkDeleteRequest } from '$lib/api/generated/BulkDeleteRequest';
import type { BulkEditRequest } from '$lib/api/generated/BulkEditRequest';
import type { BulkResultDto } from '$lib/api/generated/BulkResultDto';
import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';
import type { DeleteResultDto } from '$lib/api/generated/DeleteResultDto';
import type { DiscoveryDetailDto } from '$lib/api/generated/DiscoveryDetailDto';
import type { EditTitleRequest } from '$lib/api/generated/EditTitleRequest';
import type { ImportedFileDto } from '$lib/api/generated/ImportedFileDto';
import type { LibraryDiskScanResponse } from '$lib/api/generated/LibraryDiskScanResponse';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
import type { ManualImportRequest } from '$lib/api/generated/ManualImportRequest';
import type { MonitorRequest } from '$lib/api/generated/MonitorRequest';
import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
import type { SearchRequest } from '$lib/api/generated/SearchRequest';
import type { SyncResultDto } from '$lib/api/generated/SyncResultDto';
import type { TagDto } from '$lib/api/generated/TagDto';
import type { TvResolutionDto } from '$lib/api/generated/TvResolutionDto';

export type LibraryKind = LibraryKindDto;
export type LibraryTitleKind = 'movies' | 'series';
export type ArrName = 'sonarr' | 'radarr';
export type ArrLibraryName = 'radarr' | 'sonarr';
export type MovieMinimumAvailability = 'announced' | 'in_cinemas' | 'released';

export const SYNTHETIC_EXTERNAL_ID_MIN = 1_900_000_000;
export const SYNTHETIC_EXTERNAL_ID_MAX = 2_100_000_000;

// ---------------------------------------------------------------------------
// Naming & external IDs
// ---------------------------------------------------------------------------

/** `movie` / `tv` / `series` / `movies` → the library route segment. */
export function libraryKindFor(type: string): LibraryKind {
  return type === 'movie' || type === 'movies' ? 'movies' : 'series';
}

/** The `library=` query value the config routes expect. */
export function arrNameFor(kind: LibraryKind): ArrName {
  return kind === 'movies' ? 'radarr' : 'sonarr';
}

export function arrLibraryFor(kind: LibraryTitleKind): ArrLibraryName {
  return arrNameFor(kind);
}

/** "movie" / "series" (or "movies" / "series" when plural). */
export function kindNoun(kind: LibraryKind, plural = false): string {
  if (kind === 'movies') return plural ? 'movies' : 'movie';
  return 'series';
}

export function titleNoun(kind: LibraryTitleKind): 'Movie' | 'Series' {
  return kind === 'movies' ? 'Movie' : 'Series';
}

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

export function errorMessage(err: unknown, fallback: string): string {
  if (err instanceof Error && err.message.trim()) return err.message;
  return fallback;
}

function quoted(title: string | null | undefined): string {
  const clean = (title ?? '').trim();
  return clean ? `“${clean}”` : 'This title';
}

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

function positiveInt(value: number | null | undefined): number | null {
  return typeof value === 'number' && Number.isInteger(value) && value > 0 ? value : null;
}

// ---------------------------------------------------------------------------
// Library rows (raw DTO → the card shape MediaCard renders + CRUD metadata)
// ---------------------------------------------------------------------------

/** What every per-item CRUD control needs to know about a title. */
export interface LibraryRow {
  id: number;
  kind: LibraryKind;
  title: string;
  year: number | null;
  monitored: boolean;
  hasFile: boolean;
  qualityProfile: string | null;
  rootFolderPath: string | null;
  path: string | null;
  tags: string[];
  tmdbId: number | null;
  tvdbId: number | null;
  missingEpisodes: number;
}

export function rowFromItem(item: LibraryItemDto, kind: LibraryKind): LibraryRow {
  const total = item.coverage_episode_count ?? item.total_episode_count ?? 0;
  const files = item.coverage_file_count ?? item.episode_file_count ?? 0;
  return {
    id: Number(item.library_id),
    kind,
    title: item.title,
    year: item.year ?? null,
    monitored: item.monitored,
    hasFile: item.has_file,
    qualityProfile: item.quality_profile ?? null,
    rootFolderPath: item.root_folder_path ?? null,
    path: item.path ?? null,
    tags: [...(item.tags ?? [])],
    tmdbId: item.tmdb_id ?? null,
    tvdbId: item.tvdb_id ?? null,
    missingEpisodes: kind === 'series' ? Math.max(0, total - files) : item.has_file ? 0 : 1,
  };
}

/** Shared list request publishes the same truth to every card surface. */
export async function fetchLibraryItems(kind: LibraryKind): Promise<LibraryItemDto[]> {
  return fetchCardLibraryItems(kind);
}

// ---------------------------------------------------------------------------
// Folders, profiles, tags
// ---------------------------------------------------------------------------

export interface LibraryOptions {
  rootFolders: RootFolderDto[];
  profiles: QualityProfileDto[];
  /** Alias of `profiles` for detail-page controller compatibility. */
  qualityProfiles: QualityProfileDto[];
  tags: TagDto[];
  /** Set when none of the three lists could be loaded. */
  error: string | null;
}

const optionsMemo = new Map<ArrName, Promise<LibraryOptions>>();

function fetchLibraryOptionsUncached(kind: LibraryKind): Promise<LibraryOptions> {
  const query = { library: arrNameFor(kind) };
  return Promise.allSettled([
    api.get<RootFolderDto[]>('/api/arr/config/root-folders', { query }),
    api.get<QualityProfileDto[]>('/api/arr/config/quality-profiles', { query }),
    api.get<TagDto[]>('/api/arr/config/tags', { query }),
  ]).then(([roots, profilesRes, tagsRes]) => {
    const list = <T>(r: PromiseSettledResult<T[]>): T[] =>
      r.status === 'fulfilled' && Array.isArray(r.value) ? r.value : [];
    const profiles = list(profilesRes);
    const allFailed = [roots, profilesRes, tagsRes].every((r) => r.status === 'rejected');
    return {
      rootFolders: list(roots),
      profiles,
      qualityProfiles: profiles,
      tags: list(tagsRes),
      error: allFailed
        ? errorMessage(
            (roots as PromiseRejectedResult).reason,
            'Could not load library folders and quality profiles.',
          )
        : null,
    };
  });
}

/**
 * Loads root folders, quality profiles and tags for one library kind.
 * Pass `{ memoize: true }` from detail-page controllers to avoid duplicate
 * requests across panels; call `invalidateLibraryOptions()` after editing
 * profiles elsewhere.
 */
export function loadLibraryOptions(
  kind: LibraryKind,
  options?: { memoize?: boolean },
): Promise<LibraryOptions> {
  if (!options?.memoize) {
    return fetchLibraryOptionsUncached(kind);
  }
  const library = arrNameFor(kind);
  const cached = optionsMemo.get(library);
  if (cached) return cached;
  const request = fetchLibraryOptionsUncached(kind).then((result) => {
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

function trimSlash(path: string): string {
  return path.length > 1 ? path.replace(/[/\\]+$/, '') : path;
}

/** Quality profile id for the profile name a library item reports. */
export function matchProfileId(
  profiles: QualityProfileDto[],
  name: string | null | undefined,
): number | null {
  if (!name) return null;
  const target = name.trim().toLowerCase();
  const hit = profiles.find((p) => p.name.trim().toLowerCase() === target);
  return hit ? Number(hit.id) : null;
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

/**
 * Root folder id for an item: an exact match on its root folder path first,
 * then the longest root folder that contains the item's own folder.
 */
export function matchRootFolderId(
  roots: RootFolderDto[],
  rootFolderPath: string | null | undefined,
  itemPath?: string | null,
): number | null {
  if (rootFolderPath) {
    const target = trimSlash(rootFolderPath);
    const exact = roots.find((r) => trimSlash(r.path) === target);
    if (exact) return Number(exact.id);
  }
  if (itemPath) {
    const target = trimSlash(itemPath);
    let best: RootFolderDto | null = null;
    for (const root of roots) {
      const base = trimSlash(root.path);
      const inside =
        target === base || target.startsWith(`${base}/`) || target.startsWith(`${base}\\`);
      if (inside && (!best || base.length > trimSlash(best.path).length)) best = root;
    }
    if (best) return Number(best.id);
  }
  return null;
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

/** The profile the server picks when none is sent: the first one listed. */
export function defaultProfileId(profiles: QualityProfileDto[]): number | null {
  return profiles.length > 0 ? Number(profiles[0].id) : null;
}

export function defaultRootFolderId(roots: RootFolderDto[]): number | null {
  return roots.length > 0 ? Number(roots[0].id) : null;
}

/** "1.2 TB free" style label for a root folder option, or `null` when unavailable. */
export function formatFreeSpace(bytes: number | null | undefined): string | null {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes < 0) return null;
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

/**
 * Resolves a poster path without double-wrapping local `/images/...` static assets
 * through `/api/images/{size}/...`, and treats placeholder SVGs/PNGs as `null` so
 * callers render their clean icon fallback with zero 404 requests.
 */
export function resolveLibraryPoster(
  rawPath: string | null | undefined,
  size: 'w185' | 'w342' | 'w500' = 'w185',
): string | null {
  if (!rawPath) return null;
  const trimmed = rawPath.trim();
  if (!trimmed) return null;
  if (/^\/?images\/placeholder/i.test(trimmed) || /^\/?mediacover\//i.test(trimmed)) {
    return null;
  }
  if (
    /^https?:\/\//i.test(trimmed) ||
    trimmed.startsWith('/api/images/') ||
    trimmed.startsWith('/images/')
  ) {
    return trimmed;
  }
  return getPosterUrl(trimmed, size);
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

/** True when an episode's air timestamp is strictly in the future. */
export function isFutureEpisode(
  airDateMs: bigint | number | null | undefined,
  nowMs: number = Date.now(),
): boolean {
  if (airDateMs === null || airDateMs === undefined) return false;
  const ts = Number(airDateMs);
  return Number.isFinite(ts) && ts > nowMs;
}

export function episodeKey(season: number, episode: number): string {
  return `S${String(season).padStart(2, '0')}E${String(episode).padStart(2, '0')}`;
}

// ---------------------------------------------------------------------------
// Minimum availability, history & status copy
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Tags
// ---------------------------------------------------------------------------

/** Trims, drops empties and de-duplicates case-insensitively (first spelling wins). */
export function normalizeTags(labels: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of labels) {
    const label = raw.trim();
    const key = label.toLowerCase();
    if (!label || seen.has(key)) continue;
    seen.add(key);
    out.push(label);
  }
  return out;
}

/** "4k, anime  ,kids" → ["4k", "anime", "kids"]. */
export function parseTagInput(text: string): string[] {
  return normalizeTags(text.split(','));
}

export function mergeTags(existing: readonly string[], added: readonly string[]): string[] {
  return normalizeTags([...existing, ...added]);
}

/** Parse comma-separated tag input and merge case-insensitively into `existing`. */
export function mergeTagLabels(existing: readonly string[], rawInput: string): string[] {
  return mergeTags(existing, parseTagInput(rawInput));
}

function sameTags(a: readonly string[], b: readonly string[]): boolean {
  const left = normalizeTags(a).map((t) => t.toLowerCase());
  const right = normalizeTags(b).map((t) => t.toLowerCase());
  if (left.length !== right.length) return false;
  const set = new Set(right);
  return left.every((t) => set.has(t));
}

// ---------------------------------------------------------------------------
// Request builders
// ---------------------------------------------------------------------------

export interface AddDraft {
  kind: LibraryKind;
  tmdbId: number | null;
  tvdbId: number | null;
  rootFolderId: number | null;
  qualityProfileId: number | null;
  monitored: boolean;
  tags: string[];
  seasonFolder: boolean;
  searchOnAdd: boolean;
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

/** `POST /api/library/{kind}` body. Radarr needs a TMDB id; Sonarr needs a TVDB id. */
export function buildAddRequest(draft: AddDraft): AddTitleRequest {
  const positive = (n: number | null) => (n !== null && Number.isFinite(n) && n > 0 ? n : null);
  const tmdb = positive(draft.tmdbId);
  const tvdb = positive(draft.tvdbId);
  if (draft.kind === 'movies' && tmdb === null) {
    throw new Error('This movie has no TMDB id, so it cannot be added.');
  }
  if (draft.kind === 'series' && tvdb === null) {
    throw new Error('This series has no TVDB id yet, so it cannot be added.');
  }
  return {
    tmdb_id: tmdb,
    tvdb_id: draft.kind === 'series' ? tvdb : null,
    root_folder_id: draft.rootFolderId === null ? null : BigInt(draft.rootFolderId),
    quality_profile_id: draft.qualityProfileId === null ? null : BigInt(draft.qualityProfileId),
    monitored: draft.monitored,
    tags: normalizeTags(draft.tags),
    season_folder: draft.kind === 'series' ? draft.seasonFolder : null,
    search_on_add: draft.searchOnAdd,
  };
}

/**
 * Exact `POST /api/library/{movies|series}` body for detail pages. Sonarr needs
 * a TVDB id and Radarr needs a TMDB id (`library_write.rs::media_from_ids`), so
 * the wrong id is dropped and the missing one throws a plain-English error.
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
    tags: normalizeTags(choices.tags ?? []),
    season_folder: kind === 'series' ? (choices.seasonFolder ?? true) : null,
    search_on_add: choices.searchOnAdd,
  };
}

export interface EditDraft {
  monitored: boolean;
  qualityProfileId: number | null;
  rootFolderId: number | null;
  tags: string[];
  moveFiles: boolean;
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

/**
 * `PATCH /api/library/{kind}/:id` body with only the fields that changed
 * (`null` means "leave as is"). Returns `null` when nothing changed.
 */
export function buildEditRequest(initial: EditDraft, draft: EditDraft): EditTitleRequest | null {
  const monitoredChanged = initial.monitored !== draft.monitored;
  const profileChanged =
    draft.qualityProfileId !== null && draft.qualityProfileId !== initial.qualityProfileId;
  const rootChanged = draft.rootFolderId !== null && draft.rootFolderId !== initial.rootFolderId;
  const tagsChanged = !sameTags(initial.tags, draft.tags);
  if (!monitoredChanged && !profileChanged && !rootChanged && !tagsChanged) return null;
  return {
    monitored: monitoredChanged ? draft.monitored : null,
    quality_profile_id: profileChanged ? BigInt(draft.qualityProfileId as number) : null,
    root_folder_id: rootChanged ? BigInt(draft.rootFolderId as number) : null,
    tags: tagsChanged ? normalizeTags(draft.tags) : null,
    move_files: rootChanged ? draft.moveFiles : null,
  };
}

/** Exact `PATCH /api/library/{movies|series}/:id` body; untouched fields stay `null`. */
export function buildEditTitleRequest(choices: EditTitleChoices): EditTitleRequest {
  const qualityProfileId = positiveInt(choices.qualityProfileId);
  const rootFolderId = positiveInt(choices.rootFolderId);
  const req: EditTitleRequest = {
    monitored: typeof choices.monitored === 'boolean' ? choices.monitored : null,
    quality_profile_id: qualityProfileId !== null ? BigInt(qualityProfileId) : null,
    tags: choices.tags ? normalizeTags(choices.tags) : null,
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

export interface BulkPatch {
  monitored: boolean | null;
  qualityProfileId: number | null;
  rootFolderId: number | null;
  /** Replaces every selected title's tags when set. */
  tags: string[] | null;
  moveFiles: boolean;
}

export const EMPTY_BULK_PATCH: BulkPatch = {
  monitored: null,
  qualityProfileId: null,
  rootFolderId: null,
  tags: null,
  moveFiles: false,
};

export function hasBulkChanges(patch: BulkPatch): boolean {
  return (
    patch.monitored !== null ||
    patch.qualityProfileId !== null ||
    patch.rootFolderId !== null ||
    patch.tags !== null
  );
}

export function buildBulkEditRequest(ids: readonly number[], patch: BulkPatch): BulkEditRequest {
  return {
    ids: ids.map((id) => BigInt(id)),
    monitored: patch.monitored,
    quality_profile_id: patch.qualityProfileId === null ? null : BigInt(patch.qualityProfileId),
    root_folder_id: patch.rootFolderId === null ? null : BigInt(patch.rootFolderId),
    tags: patch.tags === null ? null : normalizeTags(patch.tags),
    move_files: patch.rootFolderId === null ? null : patch.moveFiles,
  };
}

export function buildBulkDeleteRequest(
  ids: readonly number[],
  deleteFiles: boolean,
  addExclusion: boolean,
): BulkDeleteRequest {
  return {
    ids: ids.map((id) => BigInt(id)),
    delete_files: deleteFiles,
    add_import_list_exclusion: addExclusion,
  };
}

export function buildImportRequest(
  folder: string,
  files: readonly string[],
  upgrade: boolean,
  libraryId?: number | null,
): ManualImportRequest | null {
  const cleanFolder = folder.trim();
  const cleanFiles = files.map((f) => f.trim()).filter(Boolean);
  if (!cleanFolder && cleanFiles.length === 0) return null;
  const req: ManualImportRequest = { folder: cleanFolder || null, files: cleanFiles, upgrade };
  if (typeof libraryId === 'number' && Number.isInteger(libraryId) && libraryId > 0) {
    req.library_id = libraryId;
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
  return buildImportRequest(folder, files, upgrade, libraryId);
}

// ---------------------------------------------------------------------------
// Selection
// ---------------------------------------------------------------------------

export function toggleId(selected: ReadonlySet<number>, id: number): Set<number> {
  const next = new Set(selected);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}

/**
 * Shift-click: selects every id between the anchor and the target (inclusive)
 * in the current on-screen order. Without a usable anchor it toggles the target.
 */
export function selectRange(
  order: readonly number[],
  anchor: number | null,
  target: number,
  selected: ReadonlySet<number>,
): Set<number> {
  const to = order.indexOf(target);
  const from = anchor === null ? -1 : order.indexOf(anchor);
  if (to < 0) return new Set(selected);
  if (from < 0) return toggleId(selected, target);
  const next = new Set(selected);
  const [lo, hi] = from <= to ? [from, to] : [to, from];
  for (let i = lo; i <= hi; i += 1) next.add(order[i]);
  return next;
}

/** Drops ids that are no longer in the library (after a delete or reload). */
export function pruneSelection(
  selected: ReadonlySet<number>,
  valid: Iterable<number>,
): Set<number> {
  const keep = new Set(valid);
  return new Set([...selected].filter((id) => keep.has(id)));
}

// ---------------------------------------------------------------------------
// TVDB resolution for series added from TMDB data
// ---------------------------------------------------------------------------

/**
 * Sonarr adds by TVDB id, but Discover and search only know the TMDB id.
 * The TMDB detail route is unambiguous, so it goes first; the resolve route
 * is a fallback and is only trusted when it echoes the same TMDB id back.
 */
export async function resolveSeriesTvdbId(tmdbId: number): Promise<number | null> {
  if (!Number.isFinite(tmdbId) || tmdbId <= 0) return null;
  try {
    const detail = await api.get<DiscoveryDetailDto>(`/api/discovery/series/${tmdbId}`);
    if (detail.tvdb_id && detail.tvdb_id > 0) return detail.tvdb_id;
  } catch {
    // fall through to the resolve route
  }
  try {
    const res = await api.get<TvResolutionDto>(`/api/discovery/tv/resolve/${tmdbId}`);
    if (res.canonical_tvdb_id > 0 && res.legacy_tmdb_id === tmdbId) return res.canonical_tvdb_id;
  } catch {
    // unresolved
  }
  return null;
}

// ---------------------------------------------------------------------------
// Plain-English outcome messages
// ---------------------------------------------------------------------------

export function addedMessage(
  title: string,
  kind: LibraryKind,
  monitored: boolean,
  searchOnAdd: boolean,
): string {
  const lead = `Added ${quoted(title)} to your library.`;
  if (searchOnAdd) {
    return `${lead} Searching for ${kind === 'movies' ? 'a release' : 'episodes'} now.`;
  }
  if (monitored) return `${lead} Monitoring is on. Automatic downloads require Auto-Grab.`;
  return `${lead} Monitoring is off. You can still search manually.`;
}

export function removedMessage(title: string, deleteFiles: boolean, filesRemoved: number): string {
  if (!deleteFiles) return `Removed ${quoted(title)} from your library. Files on disk were kept.`;
  return `Removed ${quoted(title)} and deleted ${plural(filesRemoved, 'file')} from disk.`;
}

export function bulkRemovedMessage(
  count: number,
  deleteFiles: boolean,
  filesRemoved: number,
): string {
  const lead = `Removed ${plural(count, 'title')} from your library.`;
  return deleteFiles
    ? `${lead} Deleted ${plural(filesRemoved, 'file')} from disk.`
    : `${lead} Files on disk were kept.`;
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

export function scanSummary(res: LibraryDiskScanResponse): string {
  const adopted = res.movies_adopted + res.series_adopted;
  const parts: string[] = [];
  if (res.movies_adopted > 0) parts.push(plural(res.movies_adopted, 'movie'));
  if (res.series_adopted > 0) parts.push(plural(res.series_adopted, 'series', 'series'));
  if (res.episodes_linked > 0) parts.push(plural(res.episodes_linked, 'episode file'));
  const unmatched = res.unmatched_files?.length ?? 0;
  const lead =
    adopted > 0 || res.episodes_linked > 0
      ? `Disk scan found ${parts.join(', ')}.`
      : 'Disk scan finished. No new media was found.';
  return unmatched > 0
    ? `${lead} ${plural(unmatched, 'file')} could not be matched; use Import Files to add them.`
    : lead;
}

// ---------------------------------------------------------------------------
// Actions (API + one toast per outcome)
// ---------------------------------------------------------------------------

function base(kind: LibraryKind): string {
  return `/api/library/${kind}`;
}

async function attempt<T>(run: () => Promise<T>, fail: string): Promise<T | null> {
  try {
    return await run();
  } catch (err) {
    toasts.error(`${fail} ${errorMessage(err, 'Try again in a moment.')}`.trim());
    return null;
  }
}

export const libraryActions = {
  /** Returns the new library id, or `null` on failure. */
  async add(kind: LibraryKind, body: AddTitleRequest, title: string): Promise<number | null> {
    const ticket = await attempt(
      () => api.post<CommandTicketDto>(base(kind), body),
      `Could not add ${quoted(title)}.`,
    );
    if (!ticket) return null;
    toasts.success(
      addedMessage(title, kind, body.monitored !== false, body.search_on_add === true),
    );
    const id = Number(ticket.id);
    return Number.isFinite(id) ? id : 0;
  },

  async edit(
    kind: LibraryKind,
    id: number,
    body: EditTitleRequest,
    title: string,
  ): Promise<boolean> {
    const ok = await attempt(
      () => api.patch<CommandTicketDto>(`${base(kind)}/${id}`, body),
      `Could not save changes to ${quoted(title)}.`,
    );
    if (ok === null) return false;
    toasts.success(`Saved changes to ${quoted(title)}.`);
    return true;
  },

  async remove(
    kind: LibraryKind,
    id: number,
    title: string,
    deleteFiles: boolean,
    addExclusion: boolean,
  ): Promise<DeleteResultDto | null> {
    const res = await attempt(
      () =>
        api.del<DeleteResultDto>(`${base(kind)}/${id}`, {
          query: { delete_files: deleteFiles, add_import_list_exclusion: addExclusion },
        }),
      `Could not remove ${quoted(title)}.`,
    );
    if (res) toasts.success(removedMessage(title, deleteFiles, res.files_removed ?? 0));
    return res;
  },

  /** Auto-Grab on/off. Movies PATCH `monitored`; series use the monitor route. */
  async setAutoGrab(
    kind: LibraryKind,
    id: number,
    monitored: boolean,
    title: string,
  ): Promise<boolean> {
    const run = (): Promise<unknown> =>
      kind === 'movies'
        ? api.patch<CommandTicketDto>(`${base(kind)}/${id}`, {
            monitored,
            quality_profile_id: null,
            tags: null,
            root_folder_id: null,
            move_files: null,
          } satisfies EditTitleRequest)
        : api.put<BulkResultDto>(`${base(kind)}/${id}/monitor`, {
            scope: 'series',
            season: null,
            episode: null,
            monitored,
          } satisfies MonitorRequest);
    const ok = await attempt(run, `Could not change monitoring for ${quoted(title)}.`);
    if (ok === null) return false;
    toasts.success(
      monitored
        ? `Monitoring is on for ${quoted(title)}. Automatic downloads require Auto-Grab.`
        : `Monitoring is off for ${quoted(title)}. Auto-Grab is paused for this title. Files are kept.`,
    );
    return true;
  },

  /** Season or episode monitoring on a series. */
  async monitor(seriesId: number, body: MonitorRequest, label: string): Promise<boolean> {
    const ok = await attempt(
      () => api.put<BulkResultDto>(`/api/library/series/${seriesId}/monitor`, body),
      `Could not change monitoring for ${label}.`,
    );
    if (ok === null) return false;
    toasts.success(
      body.monitored ? `${label} is monitored now.` : `${label} is no longer monitored.`,
    );
    return true;
  },

  async search(
    kind: LibraryKind,
    id: number,
    body: SearchRequest,
    label: string,
  ): Promise<boolean> {
    const ok = await attempt(
      () => api.post<CommandTicketDto>(`${base(kind)}/${id}/search`, body),
      `Could not start a search for ${label}.`,
    );
    if (ok === null) return false;
    toasts.info(`Searching for ${label}. Downloads appear in the queue when a release is found.`);
    return true;
  },

  async refresh(kind: LibraryKind, id: number, title: string): Promise<boolean> {
    const ok = await attempt(
      () => api.post<CommandTicketDto>(`${base(kind)}/${id}/refresh`),
      `Could not refresh ${quoted(title)}.`,
    );
    if (ok === null) return false;
    toasts.success(`Refreshing details and rescanning files for ${quoted(title)}.`);
    return true;
  },

  async rename(kind: LibraryKind, id: number, title: string): Promise<boolean> {
    const ok = await attempt(
      () => api.post<CommandTicketDto>(`${base(kind)}/${id}/rename`),
      `Could not rename files for ${quoted(title)}.`,
    );
    if (ok === null) return false;
    toasts.success(`Renaming files for ${quoted(title)} to match your naming rules.`);
    return true;
  },

  async bulkEdit(kind: LibraryKind, body: BulkEditRequest): Promise<number | null> {
    const res = await attempt(
      () => api.post<BulkResultDto>(`${base(kind)}/editor`, body),
      `Could not update the selected ${kindNoun(kind, true)}.`,
    );
    if (!res) return null;
    toasts.success(`Updated ${plural(Number(res.changed ?? body.ids.length), 'title')}.`);
    return Number(res.changed ?? body.ids.length);
  },

  async bulkRemove(kind: LibraryKind, body: BulkDeleteRequest): Promise<DeleteResultDto | null> {
    const res = await attempt(
      () => api.delWithBody<DeleteResultDto>(`${base(kind)}/editor`, body),
      `Could not remove the selected ${kindNoun(kind, true)}.`,
    );
    if (res) {
      toasts.success(
        bulkRemovedMessage(body.ids.length, body.delete_files, res.files_removed ?? 0),
      );
    }
    return res;
  },

  /** Starts one search per title; reports one combined toast. */
  async bulkSearch(
    kind: LibraryKind,
    ids: readonly number[],
  ): Promise<{ ok: number; failed: number }> {
    const body: SearchRequest = { target: 'title', season: null, episode: null };
    const results = await Promise.allSettled(
      ids.map((id) => api.post<CommandTicketDto>(`${base(kind)}/${id}/search`, body)),
    );
    const ok = results.filter((r) => r.status === 'fulfilled').length;
    const failed = results.length - ok;
    if (ok > 0)
      toasts.info(`Searching for ${plural(ok, 'title')}. New downloads appear in the queue.`);
    if (failed > 0) toasts.error(`Could not start a search for ${plural(failed, 'title')}.`);
    return { ok, failed };
  },

  async manualImport(
    kind: LibraryKind,
    body: ManualImportRequest,
  ): Promise<ImportedFileDto[] | null> {
    const res = await attempt(
      () => api.post<ImportedFileDto[]>(`${base(kind)}/import`, body),
      'Could not import those files.',
    );
    if (!res) return null;
    if (res.length === 0) {
      toasts.warning(
        'No video files were imported. Check the path, or make sure the title is already in your library.',
      );
    } else {
      toasts.success(`Imported ${plural(res.length, 'file')} into your library.`);
    }
    return res;
  },

  async deleteFile(kind: LibraryKind, fileId: number, name: string): Promise<boolean> {
    const ok = await attempt(
      () => api.del<DeleteResultDto>(`${base(kind)}/files/${fileId}`),
      `Could not delete ${name || 'the file'}.`,
    );
    if (ok === null) return false;
    toasts.success(`Deleted ${name || 'the file'} from disk.`);
    return true;
  },

  /** Scans the library folders for media that is on disk but not in the library yet. */
  async scanDisk(
    kind: 'movie' | 'series' | 'all' = 'all',
  ): Promise<LibraryDiskScanResponse | null> {
    const res = await attempt(
      () => api.post<LibraryDiskScanResponse>('/api/library/scan', { kind }),
      'Disk scan failed.',
    );
    if (res) toasts.success(scanSummary(res));
    return res;
  },

  /** Drops cached library lists so the next read is fresh. Quiet on success. */
  async sync(): Promise<SyncResultDto | null> {
    return attempt(() => api.post<SyncResultDto>('/api/library/sync'), 'Library sync failed.');
  },
};
