/**
 * Library CRUD helpers for `/library`, `/library/series/[id]` and `/discover`.
 *
 * Pure request builders, selection maths and plain-English messages live here
 * so they can be unit tested; `libraryActions` wraps every write route from
 * `library_write.rs` with one toast per outcome. All HTTP goes through
 * `$lib/api/client`.
 */
import { api } from '$lib/api/client';
import { getPosterUrl } from '$lib/services/tmdb';
import { toasts } from '$lib/stores/toasts';
import type { SonarrSeries, RadarrMovie } from '$lib/stores/arr';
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
import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
import type { ManualImportRequest } from '$lib/api/generated/ManualImportRequest';
import type { MonitorRequest } from '$lib/api/generated/MonitorRequest';
import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
import type { SearchRequest } from '$lib/api/generated/SearchRequest';
import type { SyncResultDto } from '$lib/api/generated/SyncResultDto';
import type { TagDto } from '$lib/api/generated/TagDto';
import type { TvResolutionDto } from '$lib/api/generated/TvResolutionDto';

export type LibraryKind = LibraryKindDto;
export type ArrName = 'sonarr' | 'radarr';

// ---------------------------------------------------------------------------
// Naming
// ---------------------------------------------------------------------------

/** `movie` / `tv` / `series` / `movies` → the library route segment. */
export function libraryKindFor(type: string): LibraryKind {
  return type === 'movie' || type === 'movies' ? 'movies' : 'series';
}

/** The `library=` query value the config routes expect. */
export function arrNameFor(kind: LibraryKind): ArrName {
  return kind === 'movies' ? 'radarr' : 'sonarr';
}

/** "movie" / "series" (or "movies" / "series" when plural). */
export function kindNoun(kind: LibraryKind, plural = false): string {
  if (kind === 'movies') return plural ? 'movies' : 'movie';
  return 'series';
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
  const total = item.total_episode_count ?? 0;
  const files = item.episode_file_count ?? 0;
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

export function toCardSeries(item: LibraryItemDto): SonarrSeries {
  const episodeFileCount = item.episode_file_count ?? undefined;
  const totalEpisodeCount = item.total_episode_count ?? undefined;
  return {
    id: Number(item.library_id),
    title: item.title,
    tvdbId: item.tvdb_id ?? undefined,
    tmdbId: item.tmdb_id ?? undefined,
    path: item.path ?? undefined,
    year: item.year ?? undefined,
    status: item.status ?? undefined,
    monitored: item.monitored,
    genres: item.genres,
    rating: item.rating ?? undefined,
    images: item.poster ? [{ coverType: 'poster', remoteUrl: item.poster }] : [],
    statistics: {
      seasonCount: item.season_count ?? undefined,
      episodeFileCount,
      episodeCount: totalEpisodeCount,
      totalEpisodeCount,
      sizeOnDisk: item.size_on_disk ?? undefined,
      percentOfEpisodes:
        episodeFileCount !== undefined && totalEpisodeCount
          ? (episodeFileCount / totalEpisodeCount) * 100
          : undefined,
    },
  };
}

export function toCardMovie(item: LibraryItemDto): RadarrMovie {
  const movie: RadarrMovie = {
    id: Number(item.library_id),
    title: item.title,
    tmdbId: item.tmdb_id ?? 0,
    path: item.path ?? undefined,
    year: item.year ?? undefined,
    status: item.status ?? undefined,
    monitored: item.monitored,
    hasFile: item.has_file,
    sizeOnDisk: item.size_on_disk ?? undefined,
    genres: item.genres,
    rating: item.rating ?? undefined,
    images: item.poster ? [{ coverType: 'poster', remoteUrl: item.poster }] : [],
    runtime: item.runtime_minutes ?? undefined,
  };
  if (item.collection) {
    movie.collection = { title: item.collection.name, tmdbId: item.collection.tmdb_id };
  }
  return movie;
}

/** `GET /api/library/{kind}` as raw DTOs (cards and CRUD rows are derived from these). */
export async function fetchLibraryItems(kind: LibraryKind): Promise<LibraryItemDto[]> {
  const data = await api.get<LibraryListDto>(`/api/library/${kind}`);
  return Array.isArray(data.items) ? data.items : [];
}

// ---------------------------------------------------------------------------
// Folders, profiles, tags
// ---------------------------------------------------------------------------

export interface LibraryOptions {
  rootFolders: RootFolderDto[];
  profiles: QualityProfileDto[];
  tags: TagDto[];
  /** Set when none of the three lists could be loaded. */
  error: string | null;
}

/** Loads root folders, quality profiles and tags for one library kind. */
export async function loadLibraryOptions(kind: LibraryKind): Promise<LibraryOptions> {
  const query = { library: arrNameFor(kind) };
  const [roots, profiles, tags] = await Promise.allSettled([
    api.get<RootFolderDto[]>('/api/arr/config/root-folders', { query }),
    api.get<QualityProfileDto[]>('/api/arr/config/quality-profiles', { query }),
    api.get<TagDto[]>('/api/arr/config/tags', { query }),
  ]);
  const list = <T>(r: PromiseSettledResult<T[]>): T[] =>
    r.status === 'fulfilled' && Array.isArray(r.value) ? r.value : [];
  const allFailed = [roots, profiles, tags].every((r) => r.status === 'rejected');
  return {
    rootFolders: list(roots),
    profiles: list(profiles),
    tags: list(tags),
    error: allFailed
      ? errorMessage(
          (roots as PromiseRejectedResult).reason,
          'Could not load library folders and quality profiles.',
        )
      : null,
  };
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

/** The profile the server picks when none is sent: the first one listed. */
export function defaultProfileId(profiles: QualityProfileDto[]): number | null {
  return profiles.length > 0 ? Number(profiles[0].id) : null;
}

export function defaultRootFolderId(roots: RootFolderDto[]): number | null {
  return roots.length > 0 ? Number(roots[0].id) : null;
}

export function formatFreeSpace(bytes: number | null | undefined): string | null {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) return null;
  const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 100 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]} free`;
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

/** True when an episode's air timestamp is strictly in the future. */
export function isFutureEpisode(
  airDateMs: bigint | number | null | undefined,
  nowMs: number = Date.now(),
): boolean {
  if (airDateMs === null || airDateMs === undefined) return false;
  const ts = Number(airDateMs);
  return Number.isFinite(ts) && ts > nowMs;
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

export interface EditDraft {
  monitored: boolean;
  qualityProfileId: number | null;
  rootFolderId: number | null;
  tags: string[];
  moveFiles: boolean;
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
