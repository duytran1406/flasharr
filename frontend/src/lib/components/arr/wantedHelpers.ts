import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { WantedItemDto } from '$lib/api/generated/WantedItemDto';
import { getPosterUrl } from '$lib/services/tmdb';
import {
  itemRowKey,
  matchesLibraryScope,
  type LibraryScopeFilter,
} from '$lib/stores/arr-admin.svelte';
import { buildMediaMonogram } from './arrOpsHelpers';

export interface ParsedEpisodeWantedTitle {
  seriesTitle: string;
  season: number | null;
  episode: number | null;
  episodeCode: string | null;
  episodeTitle: string | null;
}

export interface EnrichedWantedItem {
  rowKey: string;
  id: number;
  library: string;
  mediaKind: 'movie' | 'series';
  rawTitle: string;
  displayTitle: string;
  year: number | null;
  monitored: boolean;
  hasFile: boolean;
  season: number | null;
  episode: number | null;
  episodeCode: string | null;
  episodeTitle: string | null;
  tmdbId: number | null;
  tvdbId: number | null;
  seriesLibraryId: number | null;
  detailHref: string | null;
  qualityProfile: string | null;
  inFlightState: string | null;
  posterUrl: string | null;
  monogram: string;
}

export interface WantedSeriesGroupRow {
  kind: 'series-group';
  groupKey: string;
  seriesTitle: string;
  year: number | null;
  tmdbId: number | null;
  tvdbId: number | null;
  seriesLibraryId: number | null;
  detailHref: string | null;
  qualityProfile: string | null;
  inFlightState: string | null;
  posterUrl: string | null;
  monogram: string;
  seasons: number[];
  seasonsSummary: string;
  primarySeason: number;
  hasAnyFile: boolean;
  episodes: EnrichedWantedItem[];
}

export interface WantedSingleRow {
  kind: 'single';
  rowKey: string;
  item: EnrichedWantedItem;
}

export type WantedDisplayRow = WantedSeriesGroupRow | WantedSingleRow;

const SERIES_EPISODE_PATTERN = /^(.*) - S(\d{1,3})E(\d{1,3})(?: - (.*))?$/i;

/**
 * Parses backend series wanted labels (`"{Series Title} - S01E02 - {Episode Title}"`)
 * while preserving hyphenated series titles (e.g. `"Star Wars - Clone Wars"`).
 */
export function parseSeriesWantedTitle(rawTitle: string): ParsedEpisodeWantedTitle {
  const trimmed = rawTitle.trim();
  const match = SERIES_EPISODE_PATTERN.exec(trimmed);
  if (!match) {
    return {
      seriesTitle: trimmed,
      season: null,
      episode: null,
      episodeCode: null,
      episodeTitle: null,
    };
  }

  const seriesTitle = (match[1] ?? '').trim() || trimmed;
  const seasonNum = Number.parseInt(match[2] ?? '', 10);
  const episodeNum = Number.parseInt(match[3] ?? '', 10);
  const season = Number.isFinite(seasonNum) ? seasonNum : null;
  const episode = Number.isFinite(episodeNum) ? episodeNum : null;
  const episodeCode =
    season !== null && episode !== null
      ? `S${String(season).padStart(2, '0')}E${String(episode).padStart(2, '0')}`
      : null;
  const epTitleRaw = (match[4] ?? '').trim();

  return {
    seriesTitle,
    season,
    episode,
    episodeCode,
    episodeTitle: epTitleRaw.length > 0 ? epTitleRaw : null,
  };
}

function normalizeTitleKey(title: string): string {
  return title.trim().toLowerCase();
}

function toPositiveNumber(val: bigint | number | null | undefined): number | null {
  if (val === null || val === undefined) return null;
  const num = Number(val);
  return Number.isFinite(num) && num > 0 ? num : null;
}

/**
 * Joins raw `/api/arr/wanted/*` items with `/api/library/{movies,series}` metadata
 * so movies link to their canonical TMDB route (`/movie/{tmdbId}`), series link to
 * their Embedded Library detail route (`/library/series/{libraryId}`), and rows can
 * display Quality Profile names and launch interactive Smart Search directly.
 */
export function enrichWantedItems(
  items: readonly WantedItemDto[],
  libraryMovies: readonly LibraryItemDto[],
  librarySeries: readonly LibraryItemDto[],
): EnrichedWantedItem[] {
  const movieById = new Map<number, LibraryItemDto>();
  const movieByTitle = new Map<string, LibraryItemDto>();
  for (const movie of libraryMovies) {
    const id = toPositiveNumber(movie.library_id);
    if (id !== null) movieById.set(id, movie);
    const key = `${normalizeTitleKey(movie.title)}|${movie.year ?? ''}`;
    if (!movieByTitle.has(key)) movieByTitle.set(key, movie);
  }

  const seriesByTitleYear = new Map<string, LibraryItemDto>();
  const seriesByTitleOnly = new Map<string, LibraryItemDto>();
  for (const series of librarySeries) {
    const titleKey = normalizeTitleKey(series.title);
    const yearKey = `${titleKey}|${series.year ?? ''}`;
    if (!seriesByTitleYear.has(yearKey)) seriesByTitleYear.set(yearKey, series);
    if (!seriesByTitleOnly.has(titleKey)) seriesByTitleOnly.set(titleKey, series);
  }

  return items.map((item): EnrichedWantedItem => {
    const isMovie = item.library.trim().toLowerCase() === 'radarr';
    if (isMovie) {
      const matchedMovie =
        movieById.get(item.id) ??
        movieByTitle.get(`${normalizeTitleKey(item.title)}|${item.year ?? ''}`) ??
        null;
      const tmdbId = toPositiveNumber(matchedMovie?.tmdb_id);
      return {
        rowKey: itemRowKey(item.library, item.id),
        id: item.id,
        library: item.library,
        mediaKind: 'movie',
        rawTitle: item.title,
        displayTitle: item.title,
        year: item.year ?? matchedMovie?.year ?? null,
        monitored: item.monitored,
        hasFile: item.has_file,
        season: null,
        episode: null,
        episodeCode: null,
        episodeTitle: null,
        tmdbId,
        tvdbId: null,
        seriesLibraryId: null,
        detailHref: tmdbId !== null ? `/movie/${tmdbId}` : null,
        qualityProfile: matchedMovie?.quality_profile ?? null,
        inFlightState: matchedMovie?.acquisition?.state ?? null,
        posterUrl: getPosterUrl(matchedMovie?.poster ?? null, 'w185'),
        monogram: buildMediaMonogram(item.title),
      };
    }

    const parsed = parseSeriesWantedTitle(item.title);
    const titleKey = normalizeTitleKey(parsed.seriesTitle);
    const matchedSeries =
      seriesByTitleYear.get(`${titleKey}|${item.year ?? ''}`) ??
      seriesByTitleOnly.get(titleKey) ??
      null;
    const seriesLibraryId = toPositiveNumber(matchedSeries?.library_id);

    return {
      rowKey: itemRowKey(item.library, item.id),
      id: item.id,
      library: item.library,
      mediaKind: 'series',
      rawTitle: item.title,
      displayTitle: parsed.seriesTitle,
      year: item.year ?? matchedSeries?.year ?? null,
      monitored: item.monitored,
      hasFile: item.has_file,
      season: parsed.season,
      episode: parsed.episode,
      episodeCode: parsed.episodeCode,
      episodeTitle: parsed.episodeTitle,
      tmdbId: toPositiveNumber(matchedSeries?.tmdb_id),
      tvdbId: toPositiveNumber(matchedSeries?.tvdb_id),
      seriesLibraryId,
      detailHref: seriesLibraryId !== null ? `/library/series/${seriesLibraryId}` : null,
      qualityProfile: matchedSeries?.quality_profile ?? null,
      inFlightState: matchedSeries?.acquisition?.state ?? null,
      posterUrl: getPosterUrl(matchedSeries?.poster ?? null, 'w185'),
      monogram: buildMediaMonogram(parsed.seriesTitle),
    };
  });
}

export function filterEnrichedWantedItems(
  items: readonly EnrichedWantedItem[],
  scope: LibraryScopeFilter,
  query: string,
): EnrichedWantedItem[] {
  const needle = query.trim().toLowerCase();
  return items.filter((item) => {
    if (!matchesLibraryScope(item.library, scope)) return false;
    if (!needle) return true;
    return (
      item.rawTitle.toLowerCase().includes(needle) ||
      item.displayTitle.toLowerCase().includes(needle) ||
      (item.episodeCode?.toLowerCase().includes(needle) ?? false) ||
      (item.episodeTitle?.toLowerCase().includes(needle) ?? false) ||
      (item.qualityProfile?.toLowerCase().includes(needle) ?? false) ||
      String(item.year ?? '').includes(needle) ||
      item.mediaKind.includes(needle)
    );
  });
}

export function formatSeasonsSummary(seasons: readonly number[]): string {
  if (seasons.length === 0) return 'Episodes';
  if (seasons.length === 1) return `Season ${seasons[0]}`;
  const sorted = seasons.toSorted((a, b) => a - b);
  const first = sorted[0]!;
  const last = sorted[sorted.length - 1]!;
  const contiguous = sorted.every((val, idx) => idx === 0 || val === sorted[idx - 1]! + 1);
  if (contiguous) return `Seasons ${first}–${last}`;
  return `${sorted.length} seasons`;
}

export function buildWantedDisplayRows(
  items: readonly EnrichedWantedItem[],
  groupSeries: boolean,
): WantedDisplayRow[] {
  if (!groupSeries) {
    return items.map((item): WantedSingleRow => ({ kind: 'single', rowKey: item.rowKey, item }));
  }

  const rows: WantedDisplayRow[] = [];
  const groupsByKey = new Map<string, WantedSeriesGroupRow>();

  for (const item of items) {
    if (item.mediaKind === 'movie') {
      rows.push({ kind: 'single', rowKey: item.rowKey, item });
      continue;
    }

    const groupKey =
      item.seriesLibraryId !== null
        ? `series:${item.seriesLibraryId}`
        : `series:${normalizeTitleKey(item.displayTitle)}:${item.year ?? ''}`;

    let group = groupsByKey.get(groupKey);
    if (!group) {
      group = {
        kind: 'series-group',
        groupKey,
        seriesTitle: item.displayTitle,
        year: item.year,
        tmdbId: item.tmdbId,
        tvdbId: item.tvdbId,
        seriesLibraryId: item.seriesLibraryId,
        detailHref: item.detailHref,
        qualityProfile: item.qualityProfile,
        inFlightState: item.inFlightState,
        posterUrl: item.posterUrl,
        monogram: item.monogram,
        seasons: [],
        seasonsSummary: '',
        primarySeason: item.season ?? 1,
        hasAnyFile: item.hasFile,
        episodes: [],
      };
      groupsByKey.set(groupKey, group);
      rows.push(group);
    }

    group.episodes.push(item);
    group.hasAnyFile = group.hasAnyFile || item.hasFile;
    if (!group.inFlightState && item.inFlightState) {
      group.inFlightState = item.inFlightState;
    }
  }

  for (const group of groupsByKey.values()) {
    group.episodes.sort((a, b) => {
      const sDiff = (a.season ?? 999) - (b.season ?? 999);
      if (sDiff !== 0) return sDiff;
      return (a.episode ?? 999) - (b.episode ?? 999);
    });
    const seasonSet = [
      ...new Set(group.episodes.map((ep) => ep.season).filter((s): s is number => s !== null)),
    ].sort((a, b) => a - b);
    group.seasons = seasonSet;
    group.seasonsSummary = formatSeasonsSummary(seasonSet);
    group.primarySeason = seasonSet[0] ?? 1;
  }

  return rows;
}

export interface PaginatedResult<T> {
  items: T[];
  currentPage: number;
  totalPages: number;
  totalItems: number;
  start: number;
  end: number;
}

export const OPS_PAGE_SIZE_DEFAULT = 8;
export const OPS_PAGE_SIZE_OPTIONS = [8, 16, 25, 50] as const;

/**
 * Computes stable visual row slots so multi-page last pages stay locked without
 * leaving empty gaps on single-page views.
 */
export function computeTableSlots(
  pageSize: number,
  totalItems: number,
  totalPages: number,
): number {
  const safePage = Math.max(1, Math.trunc(pageSize));
  const safeTotal = Math.max(0, Math.trunc(totalItems));
  if (safeTotal === 0) return 0;
  return totalPages > 1 ? safePage : Math.min(safePage, safeTotal);
}

/**
 * Pure pagination helper for `/arr/*` operations tables. Safely clamps `page` to `[1, totalPages]`
 * and returns 1-based inclusive display range bounds (`start`..`end`).
 */
export function paginateWantedRows<T>(
  rows: readonly T[],
  page: number,
  pageSize: number,
): PaginatedResult<T> {
  const totalItems = rows.length;
  const safeSize = Math.max(1, Math.trunc(pageSize || OPS_PAGE_SIZE_DEFAULT));
  const totalPages = Math.max(1, Math.ceil(totalItems / safeSize));
  const currentPage = Math.min(Math.max(1, Math.trunc(page || 1)), totalPages);
  if (totalItems === 0) {
    return { items: [], currentPage: 1, totalPages: 1, totalItems: 0, start: 0, end: 0 };
  }
  const offset = (currentPage - 1) * safeSize;
  const items = rows.slice(offset, offset + safeSize);
  return {
    items,
    currentPage,
    totalPages,
    totalItems,
    start: offset + 1,
    end: offset + items.length,
  };
}
