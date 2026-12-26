import { api } from '$lib/api/client';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
import { getPosterUrl, getTVShowDetails } from '$lib/services/tmdb';
import type { DownloadTask } from '$lib/stores/downloads.svelte';

export interface SeriesSeasonPosterMap {
  seriesPoster: string | null;
  bySeason: Map<number, string>;
}

export interface MediaPosterIndex {
  byMovieTmdbId: Map<number, string>;
  bySeriesTvdbId: Map<number, string>;
  bySeriesTmdbId: Map<number, string>;
  byLibraryMovieId: Map<number, string>;
  byLibrarySeriesId: Map<number, string>;
  seriesTmdbByTvdbId: Map<number, number>;
  seriesTmdbByLibraryId: Map<number, number>;
  seriesTmdbByTitle: Map<string, number>;
  byPathPrefix: Array<{ prefix: string; posterUrl: string }>;
  byNormalizedTitle: Map<string, string>;
}

const CACHE_TTL_MS = 5 * 60 * 1000;
const SEASON_CACHE_TTL_MS = 10 * 60 * 1000;
const SEASON_ERROR_TTL_MS = 15 * 1000;
let cachedIndex: MediaPosterIndex | null = null;
let cachedAt = 0;
let inFlightLoad: Promise<MediaPosterIndex> | null = null;
const seasonPosterCache = new Map<number, { data: SeriesSeasonPosterMap | null; at: number; ttl: number }>();
const inFlightSeasonLoads = new Map<number, Promise<SeriesSeasonPosterMap | null>>();

function toPositiveId(val: unknown): number | null {
  if (val === null || val === undefined || val === '') return null;
  const num = typeof val === 'bigint' ? Number(val) : Number(val);
  if (!Number.isFinite(num) || num <= 0) return null;
  return Math.trunc(num);
}

function normalizePath(raw: string | null | undefined): string {
  if (!raw) return '';
  return raw.trim().replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
}

function extractBasename(rawPath: string | null | undefined): string {
  if (!rawPath) return '';
  const cleaned = rawPath.trim().replace(/\\/g, '/').replace(/\/+$/, '');
  const idx = cleaned.lastIndexOf('/');
  return idx >= 0 ? cleaned.slice(idx + 1) : cleaned;
}

/**
 * Normalizes a media title, batch name, or filename into a stable lookup key.
 */
export function normalizePosterTitleKey(raw: string | null | undefined): string {
  if (!raw) return '';
  let text = raw.trim();
  if (!text) return '';

  // Strip common media extensions.
  text = text.replace(/\.(mkv|mp4|avi|mka|ts|mov|wmv|m4v|webm|srt|ass)$/i, '');
  // Strip bracketed tags such as [1080p] or [WEB-DL].
  text = text.replace(/\[[^\]]*]/g, ' ');
  // Normalize separators to spaces before stripping markers.
  text = text.replace(/[._-]+/g, ' ');
  // Truncate at season/episode marker (e.g. S01E02, S01, Season 1, 1x02).
  text = text.replace(/\b(?:s\d{1,3}(?:e\d{1,3})?|season\s+\d{1,3}|\d{1,2}x\d{1,3})\b.*$/i, '');
  // Strip parenthesized or trailing year.
  text = text.replace(/\(\s*(?:19|20)\d{2}\s*\)/g, ' ');
  text = text.replace(/\b(?:19|20)\d{2}\b.*$/, '');
  // Strip remaining punctuation and collapse spaces.
  text = text.replace(/[^a-zA-Z0-9\s]+/g, ' ').replace(/\s+/g, ' ').trim().toLowerCase();
  return text;
}

export function createEmptyMediaPosterIndex(): MediaPosterIndex {
  return {
    byMovieTmdbId: new Map(),
    bySeriesTvdbId: new Map(),
    bySeriesTmdbId: new Map(),
    byLibraryMovieId: new Map(),
    byLibrarySeriesId: new Map(),
    seriesTmdbByTvdbId: new Map(),
    seriesTmdbByLibraryId: new Map(),
    seriesTmdbByTitle: new Map(),
    byPathPrefix: [],
    byNormalizedTitle: new Map(),
  };
}

/**
 * Builds a fast poster lookup index from `/api/library/movies` and `/api/library/series`.
 */
export function buildMediaPosterIndex(
  movies: readonly LibraryItemDto[],
  series: readonly LibraryItemDto[],
): MediaPosterIndex {
  const index = createEmptyMediaPosterIndex();

  const addItem = (item: LibraryItemDto, isSeries: boolean) => {
    const libId = toPositiveId(item.library_id);
    const tmdbId = toPositiveId(item.tmdb_id);
    const tvdbId = toPositiveId(item.tvdb_id);
    const titleKey = normalizePosterTitleKey(item.title);

    if (isSeries && tmdbId !== null) {
      if (tvdbId !== null) index.seriesTmdbByTvdbId.set(tvdbId, tmdbId);
      if (libId !== null) index.seriesTmdbByLibraryId.set(libId, tmdbId);
      if (titleKey && !index.seriesTmdbByTitle.has(titleKey)) {
        index.seriesTmdbByTitle.set(titleKey, tmdbId);
      }
    }

    const posterUrl = getPosterUrl(item.poster ?? null, 'w185');
    if (!posterUrl) return;

    if (isSeries) {
      if (libId !== null) index.byLibrarySeriesId.set(libId, posterUrl);
      if (tvdbId !== null) index.bySeriesTvdbId.set(tvdbId, posterUrl);
      if (tmdbId !== null) index.bySeriesTmdbId.set(tmdbId, posterUrl);
    } else {
      if (libId !== null) index.byLibraryMovieId.set(libId, posterUrl);
      if (tmdbId !== null) index.byMovieTmdbId.set(tmdbId, posterUrl);
    }

    const prefix = normalizePath(item.path);
    if (prefix) {
      index.byPathPrefix.push({ prefix, posterUrl });
    }

    if (titleKey && !index.byNormalizedTitle.has(titleKey)) {
      index.byNormalizedTitle.set(titleKey, posterUrl);
    }
  };

  for (const movie of movies) addItem(movie, false);
  for (const show of series) addItem(show, true);

  index.byPathPrefix.sort((a, b) => b.prefix.length - a.prefix.length);
  return index;
}

function matchPathPrefix(index: MediaPosterIndex, rawPath: string | null | undefined): string | null {
  const norm = normalizePath(rawPath);
  if (!norm) return null;
  for (const entry of index.byPathPrefix) {
    if (norm === entry.prefix || norm.startsWith(`${entry.prefix}/`)) {
      return entry.posterUrl;
    }
  }
  return null;
}

function matchTitle(index: MediaPosterIndex, rawTitle: string | null | undefined): string | null {
  const key = normalizePosterTitleKey(rawTitle);
  if (!key) return null;
  return index.byNormalizedTitle.get(key) ?? null;
}

/**
 * Resolves a poster URL for a single download task.
 */
export function resolveDownloadPosterUrl(
  index: MediaPosterIndex | null | undefined,
  task: Partial<DownloadTask> | null | undefined,
): string | null {
  if (!index || !task) return null;

  const arrMovieId = toPositiveId(task.arr_movie_id);
  if (arrMovieId !== null) {
    const hit = index.byLibraryMovieId.get(arrMovieId);
    if (hit) return hit;
  }

  const arrSeriesId = toPositiveId(task.arr_series_id);
  if (arrSeriesId !== null) {
    const hit = index.byLibrarySeriesId.get(arrSeriesId);
    if (hit) return hit;
  }

  const tvdbId = toPositiveId(task.tvdb_id);
  if (tvdbId !== null) {
    const hit = index.bySeriesTvdbId.get(tvdbId);
    if (hit) return hit;
  }

  const tmdbId = toPositiveId(task.tmdb_id);
  if (tmdbId !== null) {
    const isTv = task.media_type === 'tv' || task.media_kind === 'series';
    const hit = isTv
      ? (index.bySeriesTmdbId.get(tmdbId) ?? index.byMovieTmdbId.get(tmdbId))
      : (index.byMovieTmdbId.get(tmdbId) ?? index.bySeriesTmdbId.get(tmdbId));
    if (hit) return hit;
  }

  const pathHit = matchPathPrefix(index, task.destination);
  if (pathHit) return pathHit;

  return (
    matchTitle(index, task.tmdb_title) ??
    matchTitle(index, task.batch_name) ??
    matchTitle(index, task.filename)
  );
}

/**
 * Resolves a poster URL for a download batch group.
 */
export function resolveBatchPosterUrl(
  index: MediaPosterIndex | null | undefined,
  group: { batchName?: string | null; downloads?: readonly DownloadTask[] } | null | undefined,
): string | null {
  if (!index || !group) return null;

  if (group.downloads) {
    for (const dl of group.downloads) {
      const hit = resolveDownloadPosterUrl(index, dl);
      if (hit) return hit;
    }
  }

  return matchTitle(index, group.batchName);
}

/**
 * Resolves the canonical TMDB series ID for a series batch group.
 */
export function resolveBatchSeriesTmdbId(
  index: MediaPosterIndex | null | undefined,
  group: { batchName?: string | null; downloads?: readonly DownloadTask[] } | null | undefined,
): number | null {
  if (!group) return null;

  if (group.downloads) {
    for (const dl of group.downloads) {
      const tmdbId = toPositiveId(dl.tmdb_id);
      if (tmdbId !== null) return tmdbId;
    }
    if (index) {
      for (const dl of group.downloads) {
        const tvdbId = toPositiveId(dl.tvdb_id);
        if (tvdbId !== null) {
          const hit = index.seriesTmdbByTvdbId.get(tvdbId);
          if (hit !== undefined) return hit;
        }
        const arrSeriesId = toPositiveId(dl.arr_series_id);
        if (arrSeriesId !== null) {
          const hit = index.seriesTmdbByLibraryId.get(arrSeriesId);
          if (hit !== undefined) return hit;
        }
        const titleKey = normalizePosterTitleKey(dl.tmdb_title);
        if (titleKey) {
          const hit = index.seriesTmdbByTitle.get(titleKey);
          if (hit !== undefined) return hit;
        }
      }
    }
  }

  if (index) {
    const batchKey = normalizePosterTitleKey(group.batchName);
    if (batchKey) {
      const hit = index.seriesTmdbByTitle.get(batchKey);
      if (hit !== undefined) return hit;
    }
  }

  return null;
}

/**
 * Extracts the main TMDB series poster and per-season posters from series details.
 */
export function extractSeriesSeasonPosters(
  details:
    | {
        poster_path?: string | null;
        seasons?: ReadonlyArray<{ season_number: number; poster_path?: string | null }>;
      }
    | null
    | undefined,
): SeriesSeasonPosterMap | null {
  if (!details) return null;
  const seriesPoster = getPosterUrl(details.poster_path ?? null, 'w185');
  const bySeason = new Map<number, string>();
  for (const season of details.seasons ?? []) {
    const url = getPosterUrl(season.poster_path ?? null, 'w185');
    if (url && Number.isFinite(season.season_number)) {
      bySeason.set(season.season_number, url);
    }
  }
  if (!seriesPoster && bySeason.size === 0) return null;
  return { seriesPoster, bySeason };
}

/**
 * Fetches and caches per-season posters for a TV series via `/api/discovery/series/:id`.
 * Never throws: returns `null` when unavailable.
 */
export async function loadSeriesSeasonPosters(
  tmdbId: number,
): Promise<SeriesSeasonPosterMap | null> {
  const cleanId = toPositiveId(tmdbId);
  if (cleanId === null) return null;

  const now = Date.now();
  const cached = seasonPosterCache.get(cleanId);
  if (cached && now - cached.at < cached.ttl) {
    return cached.data;
  }
  const existing = inFlightSeasonLoads.get(cleanId);
  if (existing) return existing;

  const req = (async () => {
    try {
      const details = await getTVShowDetails(cleanId);
      const map = extractSeriesSeasonPosters(details);
      seasonPosterCache.set(cleanId, { data: map, at: Date.now(), ttl: SEASON_CACHE_TTL_MS });
      return map;
    } catch {
      seasonPosterCache.set(cleanId, { data: null, at: Date.now(), ttl: SEASON_ERROR_TTL_MS });
      return null;
    } finally {
      inFlightSeasonLoads.delete(cleanId);
    }
  })();

  inFlightSeasonLoads.set(cleanId, req);
  return req;
}

export interface DubbingPosterTarget {
  scopeRef?: string | null;
  title?: string | null;
  label?: string | null;
  sourcePath?: string | null;
  raw?: Record<string, unknown> | null;
}

/**
 * Resolves a poster URL for a dubbing job or batch row.
 */
export function resolveDubbingPosterUrl(
  index: MediaPosterIndex | null | undefined,
  target: DubbingPosterTarget | null | undefined,
): string | null {
  if (!index || !target) return null;

  const raw = target.raw ?? null;
  if (raw) {
    const libMovieId = toPositiveId(raw.library_movie_id);
    if (libMovieId !== null) {
      const hit = index.byLibraryMovieId.get(libMovieId);
      if (hit) return hit;
    }
    const libSeriesId = toPositiveId(raw.library_series_id);
    if (libSeriesId !== null) {
      const hit = index.byLibrarySeriesId.get(libSeriesId);
      if (hit) return hit;
    }
    const tvdbId = toPositiveId(raw.tvdb_id);
    if (tvdbId !== null) {
      const hit = index.bySeriesTvdbId.get(tvdbId);
      if (hit) return hit;
    }
    const tmdbId = toPositiveId(raw.tmdb_id);
    if (tmdbId !== null) {
      const hit = index.bySeriesTmdbId.get(tmdbId) ?? index.byMovieTmdbId.get(tmdbId);
      if (hit) return hit;
    }
  }

  const scopeRef = target.scopeRef?.trim() ?? '';
  if (scopeRef) {
    const movieMatch = /^movie:(\d+)/i.exec(scopeRef);
    if (movieMatch) {
      const hit = index.byLibraryMovieId.get(Number(movieMatch[1]));
      if (hit) return hit;
    }
    const seriesMatch = /^series:(\d+)/i.exec(scopeRef);
    if (seriesMatch) {
      const hit = index.byLibrarySeriesId.get(Number(seriesMatch[1]));
      if (hit) return hit;
    }
    const tvdbMatch = /^tvdb:(\d+)/i.exec(scopeRef);
    if (tvdbMatch) {
      const hit = index.bySeriesTvdbId.get(Number(tvdbMatch[1]));
      if (hit) return hit;
    }
    const tmdbMatch = /^tmdb:(\d+)/i.exec(scopeRef);
    if (tmdbMatch) {
      const id = Number(tmdbMatch[1]);
      const hit = index.byMovieTmdbId.get(id) ?? index.bySeriesTmdbId.get(id);
      if (hit) return hit;
    }
  }

  const rawCanonical = typeof raw?.canonical_path === 'string' ? raw.canonical_path : null;
  const rawSource = typeof raw?.source_path === 'string' ? raw.source_path : null;
  const pathHit =
    matchPathPrefix(index, target.sourcePath) ??
    matchPathPrefix(index, rawCanonical) ??
    matchPathPrefix(index, rawSource);
  if (pathHit) return pathHit;

  const baseName = extractBasename(target.sourcePath ?? rawCanonical ?? rawSource);
  return (
    matchTitle(index, target.title) ??
    matchTitle(index, target.label) ??
    matchTitle(index, baseName)
  );
}

/**
 * Fetches and caches the library poster index for 5 minutes with in-flight deduplication.
 * Never throws: returns an empty index if the API calls fail.
 */
export async function loadMediaPosterIndex(force = false): Promise<MediaPosterIndex> {
  const now = Date.now();
  if (!force && cachedIndex && now - cachedAt < CACHE_TTL_MS) {
    return cachedIndex;
  }
  if (!force && inFlightLoad) {
    return inFlightLoad;
  }

  inFlightLoad = (async () => {
    try {
      const [moviesRes, seriesRes] = await Promise.allSettled([
        api.get<LibraryListDto>('/api/library/movies'),
        api.get<LibraryListDto>('/api/library/series'),
      ]);
      if (moviesRes.status === 'rejected' && seriesRes.status === 'rejected') {
        return cachedIndex ?? createEmptyMediaPosterIndex();
      }
      const movies = moviesRes.status === 'fulfilled' ? moviesRes.value.items : [];
      const series = seriesRes.status === 'fulfilled' ? seriesRes.value.items : [];
      const built = buildMediaPosterIndex(movies, series);
      cachedIndex = built;
      cachedAt = Date.now();
      return built;
    } catch {
      return cachedIndex ?? createEmptyMediaPosterIndex();
    } finally {
      inFlightLoad = null;
    }
  })();

  return inFlightLoad;
}
