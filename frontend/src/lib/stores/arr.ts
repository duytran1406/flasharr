/**
 * Arr Suite Store
 *
 * Manages library data from Sonarr/Radarr via Flasharr's v2 API endpoints.
 * Powers the "single pane of glass" experience: no need to visit Sonarr/Radarr/Seerr.
 *
 * M9-10b: rewired from the legacy /api/arr/* proxy to v2 endpoints. All server
 * calls go through the shared API client; no raw browser fetch calls remain.
 */

import { writable } from 'svelte/store';
import { realtime } from '$lib/api/socket';
import type { CardLibraryState } from '$lib/utils/mediaCardStatus';
import { get } from '$lib/api/client';
import { getBackdropUrl, getPosterUrl } from '$lib/services/tmdb';
import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { CalendarDto } from '$lib/api/generated/CalendarDto';
import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
import type { EpisodeDto } from '$lib/api/generated/EpisodeDto';
import type { DiskSpaceListDto } from '$lib/api/generated/DiskSpaceListDto';
import type { HealthListDto } from '$lib/api/generated/HealthListDto';
import type { InstanceStatusListDto } from '$lib/api/generated/InstanceStatusListDto';
import type { WantedListDto } from '$lib/api/generated/WantedListDto';
import type { HistoryListDto } from '$lib/api/generated/HistoryListDto';
import { toasts } from './toasts';

// ============================================================================
// Types — exported shapes preserved for recovery consumers.
// The v2 DTOs are snake_case; adapters below convert them to these camelCase shapes.
// ============================================================================

export interface LibraryOverview {
  sonarr_connected: boolean;
  radarr_connected: boolean;
  series_count: number;
  movie_count: number;
  total_episodes: number;
  episodes_with_files: number;
  episodes_missing: number;
  movies_with_files: number;
  movies_missing: number;
  series_size_on_disk: number;
  movies_size_on_disk: number;
  total_size_on_disk: number;
}

export interface SonarrStatistics {
  seasonCount?: number;
  episodeFileCount?: number;
  episodeCount?: number;
  totalEpisodeCount?: number;
  sizeOnDisk?: number;
  percentOfEpisodes?: number;
}

export interface MediaImage {
  coverType: string;
  url?: string;
  remoteUrl?: string;
}

export interface SonarrSeries {
  id: number;
  title: string;
  tvdbId?: number;
  tmdbId?: number;
  path?: string;
  year?: number;
  overview?: string;
  status?: string;
  monitored?: boolean;
  genres?: string[];
  rating?: number;
  images?: MediaImage[];
  qualityProfileId?: number;
  statistics?: SonarrStatistics;
  cardState?: CardLibraryState;
}

export interface RadarrCollection {
  title: string;
  tmdbId: number;
}

export interface RadarrMovie {
  id: number;
  title: string;
  tmdbId: number;
  path?: string;
  year?: number;
  overview?: string;
  status?: string;
  monitored?: boolean;
  hasFile?: boolean;
  cardState?: CardLibraryState;
  sizeOnDisk?: number;
  genres?: string[];
  rating?: number;
  images?: MediaImage[];
  qualityProfileId?: number;
  runtime?: number;
  /** Radarr collection grouping (e.g. Marvel Cinematic Universe). */
  collection?: RadarrCollection;
}

export interface CalendarEntry {
  id: number;
  seriesId: number;
  title?: string;
  seasonNumber: number;
  episodeNumber: number;
  airDateUtc?: string;
  hasFile: boolean;
  mediaKind?: 'movie' | 'series';
  year?: number;
  tmdbId?: number;
  tvdbId?: number;
  episodeResolved?: boolean;
  series?: {
    id: number;
    title: string;
    images?: MediaImage[];
  };
}

export interface DiskSpace {
  path: string;
  label?: string;
  freeSpace: number;
  totalSpace: number;
}

export interface ArrServiceStatus {
  connected: boolean;
  version?: string;
  start_time?: string;
  health_issues: Array<{
    source?: string;
    check_type?: string;
    message?: string;
  }>;
}

export interface SonarrEpisode {
  id: number;
  seasonNumber: number;
  episodeNumber: number;
  title?: string;
  airDateUtc?: string;
  hasFile: boolean;
  overview?: string;
}

// ============================================================================
// Stores
// ============================================================================

export const libraryOverview = writable<LibraryOverview | null>(null);
export const calendarEntries = writable<CalendarEntry[]>([]);
export const diskSpaces = writable<DiskSpace[]>([]);
export const arrStatus = writable<{
  sonarr?: ArrServiceStatus;
  radarr?: ArrServiceStatus;
} | null>(null);
export const arrLoading = writable(false);
export const arrError = writable<string | null>(null);

// ============================================================================
// Adapters and helpers
// ============================================================================

const ARR_TIMEOUT_MS = 5000;

/** Request options with the same 5s abort behavior the legacy wrapper had. */
function withTimeout() {
  return { signal: AbortSignal.timeout(ARR_TIMEOUT_MS) };
}

/** v2 timestamps are milliseconds; the legacy contract uses ISO strings. */
function isoFromMillis(ms: bigint | null | undefined): string | undefined {
  if (ms === null || ms === undefined) return undefined;
  return new Date(Number(ms)).toISOString();
}

/**
 * v2 LibraryItemDto -> legacy SonarrSeries.
 *
 * Approximations: v2 has no `overview`, and exposes the quality profile only as
 * a name string, so `overview` and `qualityProfileId` stay undefined. Statistics
 * come from the v2 season/episode/total counts; `sizeOnDisk` is per series.
 */
export function mapToSeries(item: LibraryItemDto): SonarrSeries {
  const episodeFileCount = item.coverage_file_count ?? item.episode_file_count ?? undefined;
  const totalEpisodeCount = item.coverage_episode_count ?? item.total_episode_count ?? undefined;
  return {
    id: Number(item.library_id),
    title: item.title,
    tvdbId: item.tvdb_id ?? undefined,
    tmdbId: item.tmdb_id ?? undefined,
    path: item.path ?? undefined,
    year: item.year ?? undefined,
    overview: undefined,
    status: item.status ?? undefined,
    monitored: item.monitored,
    cardState: {
      tvdbId: item.tvdb_id,
      monitored: item.monitored,
      hasFile: item.has_file,
      status: item.status,
      episodeCount: item.total_episode_count,
      episodeFileCount: item.episode_file_count,
      coverageEpisodeCount: item.coverage_episode_count,
      coverageFileCount: item.coverage_file_count,
      releaseDate: item.library === 'radarr' ? isoFromMillis(item.air_date) : null,
    },
    genres: item.genres,
    rating: item.rating ?? undefined,
    images: item.poster ? [{ coverType: 'poster', remoteUrl: item.poster }] : [],
    qualityProfileId: undefined,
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

/**
 * v2 LibraryItemDto -> legacy RadarrMovie.
 * Approximations: `overview` and `qualityProfileId` are not exposed by v2.
 */
export function mapToMovie(item: LibraryItemDto): RadarrMovie {
  const movie: RadarrMovie = {
    id: Number(item.library_id),
    title: item.title,
    tmdbId: item.tmdb_id ?? 0,
    path: item.path ?? undefined,
    year: item.year ?? undefined,
    overview: undefined,
    status: item.status ?? undefined,
    monitored: item.monitored,
    cardState: {
      monitored: item.monitored,
      hasFile: item.has_file,
      status: item.status,
      episodeCount: item.total_episode_count,
      episodeFileCount: item.episode_file_count,
      coverageEpisodeCount: item.coverage_episode_count,
      coverageFileCount: item.coverage_file_count,
      releaseDate: item.library === 'radarr' ? isoFromMillis(item.air_date) : null,
    },
    hasFile: item.has_file,
    sizeOnDisk: item.size_on_disk ?? undefined,
    genres: item.genres,
    rating: item.rating ?? undefined,
    images: item.poster ? [{ coverType: 'poster', remoteUrl: item.poster }] : [],
    qualityProfileId: undefined,
    runtime: item.runtime_minutes ?? undefined,
  };
  if (item.collection) {
    movie.collection = { title: item.collection.name, tmdbId: item.collection.tmdb_id };
  }
  return movie;
}

/** Shared read-through snapshot for related cards; null means not loaded. */
export const cardLibrary = writable<{
  movies: RadarrMovie[] | null;
  series: SonarrSeries[] | null;
}>({ movies: null, series: null });

const listRequests = new Map<string, Promise<LibraryItemDto[]>>();
let cardLibraryGeneration = 0;

/** Call at the signed-out boundary; late responses cannot restore the old session's snapshot. */
export function resetCardLibrary(): void {
  cardLibraryGeneration++;
  listRequests.clear();
  cardLibrary.set({ movies: null, series: null });
}

/** Concurrent consumers share the request; no persistent cache hides edits. */
export function fetchCardLibraryItems(kind: 'movies' | 'series'): Promise<LibraryItemDto[]> {
  const existing = listRequests.get(kind);
  if (existing) return existing;
  const generation = cardLibraryGeneration;
  const request = get<LibraryListDto>(`/api/library/${kind}`, withTimeout())
    .then((data) => {
      const items = Array.isArray(data.items) ? data.items : [];
      if (generation !== cardLibraryGeneration) return items;
      cardLibrary.update((current) =>
        kind === 'movies'
          ? { ...current, movies: items.map(mapToMovie) }
          : { ...current, series: items.map(mapToSeries) },
      );
      return items;
    })
    .finally(() => {
      if (listRequests.get(kind) === request) listRequests.delete(kind);
    });
  listRequests.set(kind, request);
  return request;
}

/** Refresh tracking registration and completion, never transfer progress. */
export function onLibraryRefresh(refresh: () => void): () => void {
  const registered = new Set<string>();
  let active = true;
  let pending = false;
  const generation = cardLibraryGeneration;
  async function refreshAfterRequests(): Promise<void> {
    if (pending) return;
    pending = true;
    await Promise.allSettled([...listRequests.values()]);
    pending = false;
    if (active && generation === cardLibraryGeneration) refresh();
  }
  const unsubscribe = realtime().subscribe('acquisition', {
    onEvents: (items) => {
      let changed = false;
      for (const { event } of items) {
        if (event.kind === 'acquisition_removed') {
          registered.delete(event.id);
          continue;
        }
        if (event.kind !== 'acquisition_changed') continue;
        if (
          (event.state === 'queued' || event.state === 'resolving') &&
          event.id &&
          !registered.has(event.id)
        ) {
          registered.add(event.id);
          changed = true;
        }
        if (
          event.state === 'completed' ||
          event.state === 'failed' ||
          event.state === 'cancelled'
        ) {
          registered.delete(event.id);
          if (event.state === 'completed') changed = true;
        }
      }
      if (changed) void refreshAfterRequests();
    },
    onResync: () => void refreshAfterRequests(),
  });
  return () => {
    active = false;
    registered.clear();
    unsubscribe();
  };
}

// ============================================================================
// API functions — all via $lib/api/client
// ============================================================================

/**
 * No v2 aggregate exists, so compose the overview from the two library lists.
 *
 * Approximations: `sonarr_connected` / `radarr_connected` are inferred from
 * whether the corresponding list is non-empty; an empty but configured library
 * reads as disconnected. Episode totals are summed from the v2 per-series
 * counts (missing = total - with files); size totals are summed from per-item
 * `size_on_disk`.
 */
export async function fetchLibraryOverview(): Promise<LibraryOverview | null> {
  try {
    arrLoading.set(true);
    const [seriesList, moviesList] = await Promise.all([
      fetchCardLibraryItems('series').then((items) => ({ items })),
      fetchCardLibraryItems('movies').then((items) => ({ items })),
    ]);

    const series_count = seriesList.items.length;
    const movie_count = moviesList.items.length;
    const total_episodes = seriesList.items.reduce(
      (sum, item) => sum + (item.coverage_episode_count ?? item.total_episode_count ?? 0),
      0,
    );
    const episodes_with_files = seriesList.items.reduce(
      (sum, item) => sum + (item.coverage_file_count ?? item.episode_file_count ?? 0),
      0,
    );
    const movies_with_files = moviesList.items.filter((item) => item.has_file).length;
    const movies_missing = moviesList.items.filter((item) => !item.has_file).length;
    const series_size_on_disk = seriesList.items.reduce(
      (sum, item) => sum + (item.size_on_disk ?? 0),
      0,
    );
    const movies_size_on_disk = moviesList.items.reduce(
      (sum, item) => sum + (item.size_on_disk ?? 0),
      0,
    );

    const data: LibraryOverview = {
      sonarr_connected: series_count > 0,
      radarr_connected: movie_count > 0,
      series_count,
      movie_count,
      total_episodes,
      episodes_with_files,
      episodes_missing: Math.max(0, total_episodes - episodes_with_files),
      movies_with_files,
      movies_missing,
      series_size_on_disk,
      movies_size_on_disk,
      total_size_on_disk: series_size_on_disk + movies_size_on_disk,
    };
    libraryOverview.set(data);
    arrError.set(null);
    return data;
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    arrError.set(message);
    toasts.error(`Library Error: ${message}`);
    return null;
  } finally {
    arrLoading.set(false);
  }
}

/**
 * Fetch the calendar for `days` days starting at `startDate` (default today).
 * The v2 handler parses UTC YYYY-MM-DD in `start` / `end`.
 *
 * v2 returns title-level LibraryItemDto rows (sonarr and radarr), not episodes.
 * Mapped entries therefore approximate `seasonNumber` / `episodeNumber` as 1;
 * the recovery UI renders these rows without needing real episode numbers.
 */
export async function fetchCalendar(
  days: number = 14,
  startDate: Date = new Date(),
): Promise<CalendarEntry[]> {
  try {
    const startDay = new Date(
      startDate.getFullYear(),
      startDate.getMonth(),
      startDate.getDate(),
      0,
      0,
      0,
      0,
    );
    const endDate = new Date(startDay);
    endDate.setDate(endDate.getDate() + days);

    const fmtDay = (d: Date) => {
      const yyyy = d.getFullYear();
      const mm = String(d.getMonth() + 1).padStart(2, '0');
      const dd = String(d.getDate()).padStart(2, '0');
      return `${yyyy}-${mm}-${dd}`;
    };

    const start = fmtDay(startDay);
    const end = fmtDay(endDate);
    const startMs = Date.UTC(startDay.getFullYear(), startDay.getMonth(), startDay.getDate());
    const endMs =
      Date.UTC(endDate.getFullYear(), endDate.getMonth(), endDate.getDate()) + 86_400_000 - 1;

    const data = await get<CalendarDto>('/api/library/calendar', {
      query: { start, end },
      signal: AbortSignal.timeout(ARR_TIMEOUT_MS),
    });

    const movieEntries: CalendarEntry[] = [];
    const seriesItems = data.items.filter((item) => item.library === 'sonarr');

    for (const item of data.items) {
      if (item.library !== 'sonarr') {
        movieEntries.push({
          id: Number(item.library_id),
          seriesId: Number(item.library_id),
          title: item.title,
          seasonNumber: 0,
          episodeNumber: 0,
          airDateUtc: isoFromMillis(item.air_date),
          hasFile: item.has_file,
          mediaKind: 'movie',
          year: item.year ?? undefined,
          tmdbId: item.tmdb_id ?? undefined,
          tvdbId: item.tvdb_id ?? undefined,
          episodeResolved: false,
          series: {
            id: Number(item.library_id),
            title: item.title,
            images: item.poster ? [{ coverType: 'poster', remoteUrl: item.poster }] : [],
          },
        });
      }
    }

    // Expand airing series into real SxxExx episodes inside [startMs, endMs] when available
    const seriesDetails = await Promise.all(
      seriesItems
        .slice(0, 12)
        .map((item) =>
          get<SeriesDetailDto>(`/api/library/series/${item.library_id}`, withTimeout()).catch(
            () => null,
          ),
        ),
    );

    const seriesEntries: CalendarEntry[] = [];
    for (let i = 0; i < seriesItems.length; i += 1) {
      const item = seriesItems[i]!;
      const detail = i < seriesDetails.length ? seriesDetails[i] : null;
      const images = item.poster ? [{ coverType: 'poster', remoteUrl: item.poster }] : [];
      const matchingEpisodes = (detail?.episodes ?? []).filter((ep) => {
        if (ep.air_date === null || ep.air_date === undefined) return false;
        const ms = Number(ep.air_date);
        return ms >= startMs && ms <= endMs;
      });

      if (matchingEpisodes.length > 0) {
        for (const ep of matchingEpisodes) {
          seriesEntries.push({
            id: Number(item.library_id) * 10_000 + ep.season * 100 + ep.episode,
            seriesId: Number(item.library_id),
            title: ep.title || item.title,
            seasonNumber: ep.season,
            episodeNumber: ep.episode,
            airDateUtc: isoFromMillis(ep.air_date),
            hasFile: ep.has_file,
            mediaKind: 'series',
            year: item.year ?? undefined,
            tmdbId: item.tmdb_id ?? undefined,
            tvdbId: item.tvdb_id ?? undefined,
            episodeResolved: true,
            series: {
              id: Number(item.library_id),
              title: item.title,
              images,
            },
          });
        }
      } else {
        seriesEntries.push({
          id: Number(item.library_id),
          seriesId: Number(item.library_id),
          title: item.title,
          seasonNumber: 1,
          episodeNumber: 1,
          airDateUtc: isoFromMillis(item.air_date),
          hasFile: item.has_file,
          mediaKind: 'series',
          year: item.year ?? undefined,
          tmdbId: item.tmdb_id ?? undefined,
          tvdbId: item.tvdb_id ?? undefined,
          episodeResolved: false,
          series: {
            id: Number(item.library_id),
            title: item.title,
            images,
          },
        });
      }
    }

    const entries = [...movieEntries, ...seriesEntries].sort(
      (a, b) => new Date(a.airDateUtc || 0).getTime() - new Date(b.airDateUtc || 0).getTime(),
    );
    calendarEntries.set(entries);
    return entries;
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    toasts.error(`Calendar Error: ${message}`);
    return [];
  }
}

/** Not referenced by the 2026-09-02 build (kept from baseline). */
export async function fetchDiskSpace(): Promise<DiskSpace[]> {
  try {
    const data = await get<DiskSpaceListDto>('/api/arr/disk-space', withTimeout());
    const mapped: DiskSpace[] = data.items.map((item) => ({
      path: item.path,
      label: undefined,
      freeSpace: item.free_space,
      totalSpace: item.total_space,
    }));
    diskSpaces.set(mapped);
    return mapped;
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    toasts.error(`Storage Error: ${message}`);
    return [];
  }
}

/**
 * Combined health + status, projected onto { sonarr, radarr }.
 *
 * Approximations: v2 aggregates every configured instance and its DTOs do not
 * identify the kind, so both sides receive the same merged status; `connected`
 * means the status call succeeded; `start_time` is not exposed; health issues
 * are not split per kind.
 */
export async function fetchArrStatus(): Promise<void> {
  try {
    const [healthData, statusData] = await Promise.all([
      get<HealthListDto>('/api/arr/health', withTimeout()).catch(() => null),
      get<InstanceStatusListDto>('/api/arr/status', withTimeout()).catch(() => null),
    ]);
    const connected = statusData !== null && statusData.items.length > 0;
    const issues = (healthData?.items ?? []).map((h) => ({
      source: h.source,
      check_type: h.kind,
      message: h.message,
    }));
    const status: ArrServiceStatus = {
      connected,
      version: statusData?.items[0]?.version,
      start_time: undefined,
      health_issues: issues,
    };
    arrStatus.set({ sonarr: { ...status }, radarr: { ...status } });
  } catch {
    // silently fail, matching legacy behavior
  }
}

/**
 * Not referenced by the 2026-09-02 build (kept from baseline).
 * v2 has no paging; page/pageSize are accepted for signature compatibility and
 * ignored.
 */
export async function fetchMissing(
  page: number = 1,
  pageSize: number = 10,
): Promise<WantedListDto | null> {
  void page;
  void pageSize;
  try {
    return await get<WantedListDto>('/api/arr/wanted/missing', withTimeout());
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    toasts.error(`Missing Items Error: ${message}`);
    return null;
  }
}

export async function fetchAllSeries(): Promise<SonarrSeries[]> {
  try {
    return (await fetchCardLibraryItems('series')).map(mapToSeries);
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    toasts.error(`Series Fetch Error: ${message}`);
    return [];
  }
}

export async function fetchAllMovies(): Promise<RadarrMovie[]> {
  try {
    return (await fetchCardLibraryItems('movies')).map(mapToMovie);
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    toasts.error(`Movies Fetch Error: ${message}`);
    return [];
  }
}

/** Kept from baseline; v2 history is not paginated, so pageSize is ignored. */
export async function fetchHistory(pageSize: number = 20): Promise<HistoryListDto | null> {
  void pageSize;
  try {
    return await get<HistoryListDto>('/api/arr/history', withTimeout());
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    toasts.error(`History Fetch Error: ${message}`);
    return null;
  }
}

/**
 * Episodes come from the v2 detail route instead of the retired episodes route.
 * Approximation: EpisodeDto has no id, so use a stable composite of
 * seriesId/season/episode. `overview` is not exposed by v2.
 */
export async function fetchEpisodesBySonarrId(seriesId: number): Promise<SonarrEpisode[]> {
  try {
    const data = await get<SeriesDetailDto>(`/api/library/series/${seriesId}`, withTimeout());
    return data.episodes.map((ep: EpisodeDto) => ({
      id: seriesId * 10000 + ep.season * 100 + ep.episode,
      seasonNumber: ep.season,
      episodeNumber: ep.episode,
      title: ep.title,
      airDateUtc: isoFromMillis(ep.air_date),
      hasFile: ep.has_file,
      overview: undefined,
    }));
  } catch {
    return [];
  }
}

// ============================================================================
// Helpers
// ============================================================================

export function formatDiskSize(bytes: number): string {
  if (bytes === 0) return '0 B';
  const k = 1024;
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return (bytes / Math.pow(k, i)).toFixed(1) + ' ' + units[i];
}

export function getSeriesPoster(series: SonarrSeries): string | null {
  const poster = series.images?.find((i) => i.coverType === 'poster');
  return getPosterUrl(poster?.remoteUrl || poster?.url || null, 'w342');
}

export function getSeriesBanner(series: SonarrSeries): string | null {
  const banner = series.images?.find((i) => i.coverType === 'banner' || i.coverType === 'fanart');
  return getBackdropUrl(banner?.remoteUrl || banner?.url || null, 'w780');
}

export function getMoviePoster(movie: RadarrMovie): string | null {
  const poster = movie.images?.find((i) => i.coverType === 'poster');
  return getPosterUrl(poster?.remoteUrl || poster?.url || null, 'w342');
}

// ============================================================================
// Cross-reference helpers — bridge TMDB <-> Sonarr/Radarr
// ============================================================================

const TMDB_IMAGE_BASE = 'https://image.tmdb.org/t/p';

/** Not referenced by the 2026-09-02 build (kept from baseline). */
export function tmdbPosterUrl(
  posterPath: string | null,
  size: 'w185' | 'w342' | 'w500' = 'w342',
): string | null {
  if (!posterPath) return null;
  return `${TMDB_IMAGE_BASE}/${size}${posterPath}`;
}

/** TVDB is canonical; TMDB is only a fallback bridge. */
export function findSeriesInList(
  allSeries: SonarrSeries[],
  tvdbId: number | null | undefined,
  tmdbId?: number | null,
): SonarrSeries | null {
  if (tvdbId) {
    const byTvdb = allSeries.find((s) => s.tvdbId === tvdbId);
    if (byTvdb) return byTvdb;
  }
  return (tmdbId && allSeries.find((s) => s.tmdbId === tmdbId)) || null;
}

/** Find a Radarr movie by TMDB ID from a pre-fetched list. */
export function findMovieInList(allMovies: RadarrMovie[], tmdbId: number): RadarrMovie | null {
  return allMovies.find((m) => m.tmdbId === tmdbId) || null;
}
