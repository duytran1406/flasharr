/**
 * Canonical Title-Batch & Multi-Level Sub-Item Hierarchy Engine for `/downloads`.
 *
 * Rule:
 * - Every Title (Movie, Movie Collection, TV Series, or General/Archive transfer)
 *   is represented as a top-level `BatchGroup` row.
 * - **TV Series (`hierarchyKind: 'series'`)** — 3-level tree:
 *     `Title (Batch) -> Season (SeasonSubGroup) -> Episode (BatchSubItem)`
 * - **Movie Collection / Franchise (`hierarchyKind: 'collection'`)** — 2-level tree:
 *     `Collection Title (Batch) -> Movie Part (BatchSubItem)`
 * - **Standalone Movie (`hierarchyKind: 'movie'`)** — 2-level tree:
 *     `Movie Title (Batch) -> Movie Release / File (BatchSubItem)`
 * - **General / Unmatched (`hierarchyKind: 'general'`)** — 2-level tree:
 *     `Title / Archive (Batch) -> File (BatchSubItem)`
 *
 * Pure functions only (zero DOM, zero network, zero timers).
 */
import type { DownloadTask } from '$lib/stores/downloads.svelte';
import {
  matchesSourceFilter,
  taskSource,
  type BatchGroup,
  type SourceFilter,
} from './downloadsHelpers';
import { aggregateQueueSource } from './mediaQueue';

export type BatchHierarchyKind = 'series' | 'collection' | 'movie' | 'general';

export interface BatchSubItem {
  /** Stable unique row key (`task.id`, or `${task.id}:file:${idx}` for multi-file pack children). */
  key: string;
  /** Primary human-readable label (e.g. `"S01E01 · Good News About Hell"`, `"The Witch (2018)"`). */
  label: string;
  /** Secondary technical filename/release line when distinct from `label`. */
  sublabel: string | null;
  /** Underlying DownloadTask for actions, selection, context menu, and detail modal. */
  task: DownloadTask;
  /** Effective byte size of this sub-item. */
  size: number;
  /** Season number for TV series (`0` = Specials, `>= 1` = Season N, `-1` = Multi-Season / Unassigned). */
  season?: number;
  /** Episode number (or start episode for multi-episode files). */
  episode?: number;
  /** End episode when a single file spans a range (`S01E01-E03`). */
  episodeEnd?: number;
  /** Release year for movie parts (`2018`, `2022`, etc.). */
  year?: number | null;
  /** Franchise part index (`1`, `2`, ...) for chronological ordering. */
  partNumber?: number | null;
  /** True when expanded from `task.files` of a single multi-file pack acquisition. */
  isPackFile?: boolean;
}

export interface SeasonSubGroup {
  /** Unique season row key: `${batchId}:s:${season}` */
  key: string;
  /** Season number (`0` = Specials, `>= 1` = Season N, `-1` = Multi-Season / Unassigned). */
  season: number;
  /** Display label (`"Season 01"`, `"Specials"`, `"Season Packs"`). */
  label: string;
  /** Sorted episode / pack leaf items in this season. */
  episodes: BatchSubItem[];
  /** Deduplicated underlying DownloadTasks belonging to this season. */
  downloads: DownloadTask[];
  /** Number of leaf items in this season. */
  totalItems: number;
  totalSize: number;
  downloaded: number;
  progress: number;
  speed: number;
  source: string;
  activeCount: number;
  completedCount: number;
  failedCount: number;
  pausedCount: number;
  queuedCount: number;
  createdAt: string;
}

interface RollupMetrics {
  totalSize: number;
  downloaded: number;
  progress: number;
  speed: number;
  source: string;
  activeCount: number;
  completedCount: number;
  failedCount: number;
  pausedCount: number;
  queuedCount: number;
  createdAt: string;
}

const VIDEO_EXT_RE = /\.(mkv|mp4|avi|m2ts|ts|mov|wmv|webm|iso|m4v)$/i;
const GENERIC_EXT_RE = /\.(mkv|mp4|avi|m2ts|ts|mov|wmv|webm|iso|m4v|rar|zip|7z|tar|gz|srt|ass)$/i;

const PLACEHOLDER_TITLE_RE =
  /^(?:File from |Folder from |Torrent(?:\s+[0-9a-f]{6,40})?$|Item on )/i;

const QUALITY_CUT_TOKEN_RE =
  /^(?:2160p|1080p|1080i|720p|576p|480p|4k|uhd|remux|bluray|blu-ray|bdrip|brrip|web-dl|webdl|webrip|web|hdrip|hdtv|dvdrip|dvdscr|dv|dovi|hdr|hdr10\+?|hevc|x264|x265|h\.?264|h\.?265|avc|av1|aac|ddp\d?|dd\+?\d?|dts(?:-hd)?|truehd|atmos|proper|repack|internal|vietdub|vietsub|lt|tm|subviet)$/i;

const COLLECTION_WORD_RE =
  /\b(?:collection|trilogy|quadrilogy|tetralogy|pentology|anthology|saga|boxset|box\s*set|complete\s+movies)\b/i;

const SXXEYY_RE =
  /(?:^|[^a-z0-9])s(\d{1,2})[._ -]?e(\d{1,4})(?:(?:[._ -]?e|-e?|\+e)(\d{1,4}))?(?=$|[^a-z0-9])/i;

const NXM_EPISODE_RE = /(?:^|[^a-z0-9])(\d{1,2})x(\d{2,3})(?=$|[^a-z0-9])/i;

const SEASON_EP_WORDS_RE =
  /(?:^|[^a-z0-9])(?:season|mùa|mua)[._\s-]*(\d{1,2})[._ ,-]+(?:episode|ep|tập|tap)[._\s-]*(\d{1,4})(?=$|[^a-z0-9])/i;

const VIET_TAP_RE = /(?:^|[^a-z0-9])(?:tập|tap)[._\s-]*(\d{1,4})(?=$|[^a-z0-9])/i;

const ANIME_SUB_RE = /^\[[^\]]+\]\s*(.+?)\s+-\s+(\d{1,4})(?:v\d)?\s*(?:\(|\[)/i;

const SEASON_PACK_RE =
  /(?:^|[^a-z0-9])(?:s(\d{1,2})(?:\s*-\s*s?(\d{1,2}))?|season[._ -]*(\d{1,2}))(?=[._ )\-[\]]+(?:complete|full|pack|1080p|2160p|720p|480p|4k|uhd|web|bluray|blu-ray|bdrip|hdtv|remux|hevc|x26[45]|h\.?26[45]|dv|hdr|viet)|$)/i;

const PART_MARKER_RE =
  /^(.+?)\s*(?::|-|–|\.)?\s*\b(?:part|chapter|vol\.?|volume|phần|phan|episode)\s*(one|two|three|four|five|six|vii|vi|iv|v|iii|ii|i|\d{1,2})\b(?:.*)$/i;

const TRAILING_SEQUEL_RE = /^(.{3,}?)\s+(ii|iii|iv|v|vi|2|3|4|5|6)$/i;

const WORD_NUMBERS: Record<string, number> = {
  one: 1,
  two: 2,
  three: 3,
  four: 4,
  five: 5,
  six: 6,
  i: 1,
  ii: 2,
  iii: 3,
  iv: 4,
  v: 5,
  vi: 6,
  vii: 7,
};

function parsePartToken(raw: string): number | null {
  const lower = raw.trim().toLowerCase();
  if (WORD_NUMBERS[lower] != null) return WORD_NUMBERS[lower]!;
  const num = Number(lower);
  return Number.isInteger(num) && num > 0 ? num : null;
}

export function slugifyTitle(value: string): string {
  return value
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .replace(/đ/gi, 'd')
    .toLowerCase()
    .replace(/['’`]/g, '')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

function baseNameOf(pathOrName: string): string {
  const trimmed = pathOrName.trim().replace(/\s+\(\+\d+\s+more\)$/i, '');
  const parts = trimmed.split(/[/\\]/).filter(Boolean);
  return parts.at(-1) ?? trimmed;
}

function stripLeadingGroupTags(raw: string): string {
  return raw.replace(/^(?:\[[^\]]+\]\s*)+/, '').trim();
}

function normalizeSpacing(raw: string): string {
  return raw
    .replace(/[._]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/^[-–:]+|[-–:]+$/g, '')
    .trim();
}

function stripTrailingSeasonSuffix(title: string): string {
  const stripped = title
    .replace(/\s*(?:[-–:]|\()?\s*(?:season\s*\d{1,2}|s\d{1,2})\s*\)?$/i, '')
    .trim();
  return stripped || title.trim();
}

export interface ParsedTvCoordinates {
  isTv: boolean;
  seriesTitle: string;
  season?: number;
  seasonEnd?: number;
  episode?: number;
  episodeEnd?: number;
  episodeTitle?: string | null;
  isSeasonPack?: boolean;
}

/**
 * Parse TV series coordinates (`seriesTitle`, `season`, `episode`, `episodeTitle`)
 * from explicit task metadata + release/file naming conventions.
 */
export function parseTvFromName(rawName: string): ParsedTvCoordinates | null {
  const base = baseNameOf(rawName);
  if (!base || PLACEHOLDER_TITLE_RE.test(base)) return null;
  const noExt = base.replace(GENERIC_EXT_RE, '');

  // 1. Anime fansub `[SubsPlease] Title - 05 (1080p)`
  const animeMatch = noExt.match(ANIME_SUB_RE);
  if (animeMatch) {
    const seriesTitle = normalizeSpacing(animeMatch[1]!);
    const episode = Number(animeMatch[2]);
    if (seriesTitle && Number.isFinite(episode)) {
      return {
        isTv: true,
        seriesTitle,
        season: 1,
        episode,
        episodeTitle: null,
      };
    }
  }

  const cleaned = stripLeadingGroupTags(noExt);

  // 2. Standard SxxEyy / SxxEyy-Ezz
  const sxxMatch = SXXEYY_RE.exec(cleaned);
  if (sxxMatch && sxxMatch.index != null) {
    const season = Number(sxxMatch[1]);
    const episode = Number(sxxMatch[2]);
    const episodeEnd = sxxMatch[3] != null ? Number(sxxMatch[3]) : undefined;
    const prefix = normalizeSpacing(cleaned.slice(0, sxxMatch.index));
    const after = cleaned.slice(sxxMatch.index + sxxMatch[0].length);
    const episodeTitle = extractEpisodeTitleFromTail(after);
    return {
      isTv: true,
      seriesTitle: stripTrailingYearIfNeeded(prefix) || normalizeSpacing(cleaned),
      season,
      episode,
      episodeEnd,
      episodeTitle,
    };
  }

  // 3. `Season 1 Episode 2` / `Mùa 1 Tập 2`
  const wordsMatch = SEASON_EP_WORDS_RE.exec(cleaned);
  if (wordsMatch && wordsMatch.index != null) {
    const prefix = normalizeSpacing(cleaned.slice(0, wordsMatch.index));
    return {
      isTv: true,
      seriesTitle: stripTrailingYearIfNeeded(prefix) || normalizeSpacing(cleaned),
      season: Number(wordsMatch[1]),
      episode: Number(wordsMatch[2]),
      episodeTitle: null,
    };
  }

  // 4. `1x02` (excluding resolution tokens like 1920x1080)
  const nxmMatch = NXM_EPISODE_RE.exec(cleaned);
  if (nxmMatch && nxmMatch.index != null) {
    const season = Number(nxmMatch[1]);
    const episode = Number(nxmMatch[2]);
    const isResolution =
      (season === 19 || season === 12 || season === 38 || season === 72) &&
      (episode === 80 || episode === 720 || episode === 160 || episode === 480);
    if (!isResolution && season >= 1 && season <= 40) {
      const prefix = normalizeSpacing(cleaned.slice(0, nxmMatch.index));
      if (prefix.length >= 2) {
        return {
          isTv: true,
          seriesTitle: stripTrailingYearIfNeeded(prefix) || prefix,
          season,
          episode,
          episodeTitle: extractEpisodeTitleFromTail(
            cleaned.slice(nxmMatch.index + nxmMatch[0].length),
          ),
        };
      }
    }
  }

  // 5. Season pack (`Show.S01.1080p...`, `Show Season 1 Complete`)
  const packMatch = SEASON_PACK_RE.exec(cleaned);
  if (packMatch && packMatch.index != null) {
    const season = Number(packMatch[1] ?? packMatch[3]);
    const seasonEnd = packMatch[2] != null ? Number(packMatch[2]) : undefined;
    const prefix = normalizeSpacing(cleaned.slice(0, packMatch.index));
    if (prefix.length >= 2 && Number.isFinite(season)) {
      return {
        isTv: true,
        seriesTitle: stripTrailingYearIfNeeded(prefix) || prefix,
        season,
        seasonEnd,
        isSeasonPack: true,
      };
    }
  }

  // 6. Vietnamese `Tập 01`
  const tapMatch = VIET_TAP_RE.exec(cleaned);
  if (tapMatch && tapMatch.index != null) {
    const prefix = normalizeSpacing(cleaned.slice(0, tapMatch.index));
    if (prefix.length >= 2) {
      return {
        isTv: true,
        seriesTitle: stripTrailingYearIfNeeded(prefix) || prefix,
        season: 1,
        episode: Number(tapMatch[1]),
      };
    }
  }

  return null;
}

function stripTrailingYearIfNeeded(prefix: string): string {
  // Keep titles that ARE a year (e.g. "1923", "1899"), strip trailing release year on multi-word show titles
  const trimmed = prefix.replace(/\s*\((?:19\d{2}|20\d{2})\)\s*$/, '').trim();
  const tokens = trimmed.split(/\s+/);
  if (tokens.length >= 2 && /^(?:19\d{2}|20\d{2})$/.test(tokens.at(-1) ?? '')) {
    return tokens.slice(0, -1).join(' ');
  }
  return trimmed;
}

function extractEpisodeTitleFromTail(tail: string): string | null {
  const normalized = tail.replace(/^[._ -]+/, '');
  if (!normalized) return null;
  const rawTokens = normalized.split(/[._\s]+/).filter(Boolean);
  const titleTokens: string[] = [];
  for (const tok of rawTokens) {
    const cleanTok = tok.replace(/^[([{-]+|[)\]}]+$/g, '');
    if (!cleanTok) continue;
    if (QUALITY_CUT_TOKEN_RE.test(cleanTok)) break;
    if (/^(?:19\d{2}|20\d{2})$/.test(cleanTok) && titleTokens.length === 0) continue;
    if (/^\[.*\]$/.test(tok)) break;
    titleTokens.push(cleanTok);
  }
  if (titleTokens.length === 0) return null;
  const joined = titleTokens.join(' ').replace(/^[-–:]+|[-–:]+$/g, '').trim();
  if (!joined || /^episode\s*\d+$/i.test(joined) || joined.length > 72) return null;
  return joined;
}

export interface ParsedMovieInfo {
  isMovieLike: boolean;
  cleanTitle: string;
  year: number | null;
  displayLabel: string;
  franchiseRoot: string | null;
  hasExplicitPartMarker: boolean;
  partNumber: number | null;
  isCollectionPack: boolean;
}

/**
 * Parse a movie release/file name into clean title, release year, and
 * optional franchise root + part number (`The Witch: Part 2 (2022)` -> root `"The Witch"`, part `2`).
 */
export function parseMovieFromName(
  rawName: string,
  explicitTitle?: string | null,
  explicitYear?: number | null,
): ParsedMovieInfo {
  const base = baseNameOf(rawName);
  const isPlaceholder = PLACEHOLDER_TITLE_RE.test(base);
  const hasVideoExt = VIDEO_EXT_RE.test(base);
  const noExt = stripLeadingGroupTags(base.replace(GENERIC_EXT_RE, ''));
  const rawTokens = noExt.split(/[._\s]+/).filter(Boolean);

  let hasQualityToken = false;
  let cutIndex = rawTokens.length;
  let detectedYear: number | null = null;
  let yearIndex = -1;

  for (let i = 0; i < rawTokens.length; i++) {
    const rawTok = rawTokens[i]!;
    const stripped = rawTok.replace(/^[([{-]+|[)\]}]+$/g, '');
    if (QUALITY_CUT_TOKEN_RE.test(stripped)) {
      hasQualityToken = true;
      if (cutIndex === rawTokens.length) cutIndex = i;
      break;
    }
  }

  // Find the last 4-digit year before `cutIndex` (prefer index > 0 so titles like
  // "2001 A Space Odyssey 1968" or "1917 2019" preserve their leading numeric title).
  for (let i = Math.min(cutIndex, rawTokens.length) - 1; i >= 0; i--) {
    const stripped = rawTokens[i]!.replace(/^[([{-]+|[)\]}]+$/g, '');
    if (/^(?:19\d{2}|20[0-3]\d)$/.test(stripped)) {
      if (i > 0 || cutIndex === 1) {
        detectedYear = Number(stripped);
        yearIndex = i;
        break;
      }
    }
  }

  const titleEnd = yearIndex > 0 ? Math.min(cutIndex, yearIndex) : cutIndex;
  const parsedTitle = normalizeSpacing(rawTokens.slice(0, titleEnd).join(' ')) || normalizeSpacing(noExt);

  const cleanTitle = explicitTitle?.trim()
    ? stripTrailingYearParen(explicitTitle.trim())
    : parsedTitle || base;
  const year =
    explicitYear != null && explicitYear > 0
      ? explicitYear
      : extractYearFromExplicitTitle(explicitTitle) ?? detectedYear;

  const isCollectionPack = COLLECTION_WORD_RE.test(cleanTitle) || COLLECTION_WORD_RE.test(noExt);
  const isMovieLike =
    !isPlaceholder && (Boolean(explicitTitle?.trim()) || hasVideoExt || hasQualityToken || year != null || isCollectionPack);

  const displayLabel =
    year != null && !cleanTitle.includes(`(${year})`) ? `${cleanTitle} (${year})` : cleanTitle;

  const franchise = extractFranchiseRoot(cleanTitle);

  return {
    isMovieLike,
    cleanTitle,
    year,
    displayLabel,
    franchiseRoot: franchise.root,
    hasExplicitPartMarker: franchise.hasExplicitPart,
    partNumber: franchise.partNumber,
    isCollectionPack,
  };
}

function stripTrailingYearParen(title: string): string {
  return title.replace(/\s*\((?:19\d{2}|20[0-3]\d)\)\s*$/, '').trim() || title;
}

function extractYearFromExplicitTitle(title?: string | null): number | null {
  if (!title) return null;
  const m = title.match(/\((19\d{2}|20[0-3]\d)\)\s*$/);
  return m ? Number(m[1]) : null;
}

function extractFranchiseRoot(cleanTitle: string): {
  root: string | null;
  hasExplicitPart: boolean;
  partNumber: number | null;
} {
  if (COLLECTION_WORD_RE.test(cleanTitle)) {
    const stripped = cleanTitle
      .replace(/\s*[-–:]?\s*\b(?:collection|trilogy|quadrilogy|tetralogy|anthology|saga)\b.*$/i, '')
      .trim();
    return {
      root: stripped.length >= 2 ? stripped : cleanTitle,
      hasExplicitPart: true,
      partNumber: null,
    };
  }

  const partMatch = cleanTitle.match(PART_MARKER_RE);
  if (partMatch) {
    const root = partMatch[1]!.replace(/[-–:]+\s*$/, '').trim();
    if (root.length >= 2) {
      return {
        root,
        hasExplicitPart: true,
        partNumber: parsePartToken(partMatch[2]!),
      };
    }
  }

  const sequelMatch = cleanTitle.match(TRAILING_SEQUEL_RE);
  if (sequelMatch) {
    const root = sequelMatch[1]!.replace(/[-–:]+\s*$/, '').trim();
    if (root.length >= 3 && !/^(?:part|vol|season|episode|movie|film)$/i.test(root)) {
      return {
        root,
        hasExplicitPart: true,
        partNumber: parsePartToken(sequelMatch[2]!),
      };
    }
  }

  return { root: null, hasExplicitPart: false, partNumber: null };
}

function dedupeTasksById(tasks: DownloadTask[]): DownloadTask[] {
  const map = new Map<string, DownloadTask>();
  for (const task of tasks) {
    map.set(task.id, task);
  }
  return [...map.values()];
}

function rollupTasks(tasks: DownloadTask[]): RollupMetrics {
  const unique = dedupeTasksById(tasks);
  let activeCount = 0;
  let completedCount = 0;
  let failedCount = 0;
  let pausedCount = 0;
  let queuedCount = 0;
  let totalSize = 0;
  let downloaded = 0;
  let speed = 0;
  let weightedProgressSum = 0;
  let earliestCreated = unique[0]?.created_at || new Date(0).toISOString();

  for (const task of unique) {
    const state = task.state;
    if (state === 'COMPLETED') completedCount++;
    else if (state === 'FAILED' || state === 'CANCELLED' || state === 'SKIPPED') failedCount++;
    else if (
      state === 'DOWNLOADING' ||
      state === 'STARTING' ||
      state === 'EXTRACTING' ||
      state === 'IMPORTING'
    ) {
      activeCount++;
      speed += task.speed ?? 0;
    } else if (state === 'PAUSED') pausedCount++;
    else if (state === 'QUEUED' || state === 'WAITING') queuedCount++;

    const size = task.size || 0;
    totalSize += size;
    if (state === 'COMPLETED' && size > 0) {
      downloaded += size;
    } else if ((task.downloaded ?? 0) > 0) {
      downloaded += size > 0 ? Math.min(size, task.downloaded!) : task.downloaded!;
    } else if (size > 0 && task.progress > 0) {
      downloaded += Math.round((task.progress / 100) * size);
    }
    weightedProgressSum += Math.min(100, Math.max(0, task.progress || 0));

    if (task.created_at && task.created_at < earliestCreated) {
      earliestCreated = task.created_at;
    }
  }

  const progress =
    totalSize > 0
      ? Math.min(100, (downloaded / totalSize) * 100)
      : unique.length > 0
        ? Math.min(100, weightedProgressSum / unique.length)
        : 0;

  return {
    totalSize,
    downloaded,
    progress,
    speed,
    source: aggregateQueueSource(unique, unique[0]?.download_source || 'fshare'),
    activeCount,
    completedCount,
    failedCount,
    pausedCount,
    queuedCount,
    createdAt: earliestCreated,
  };
}

export function formatSeasonLabel(season: number): string {
  if (season === 0) return 'Specials';
  if (season > 0) return `Season ${String(season).padStart(2, '0')}`;
  return 'Season Packs';
}

function formatEpisodeLabel(
  season: number | undefined,
  episode: number | undefined,
  episodeEnd: number | undefined,
  episodeTitle: string | null | undefined,
  fallbackName: string,
): string {
  if (season != null && season >= 0 && episode != null) {
    const sCode = `S${String(season).padStart(2, '0')}`;
    const eCode =
      episodeEnd != null && episodeEnd > episode
        ? `E${String(episode).padStart(2, '0')}-E${String(episodeEnd).padStart(2, '0')}`
        : `E${String(episode).padStart(2, '0')}`;
    if (episodeTitle) return `${sCode}${eCode} · ${episodeTitle}`;
    return `${sCode}${eCode} · Episode ${String(episode).padStart(2, '0')}`;
  }
  if (season != null && season >= 0) {
    return `S${String(season).padStart(2, '0')} · Full Season Pack`;
  }
  return baseNameOf(fallbackName);
}

interface AnalyzedTask {
  task: DownloadTask;
  kind: BatchHierarchyKind;
  tv: ParsedTvCoordinates | null;
  movie: ParsedMovieInfo | null;
}

function analyzeTask(task: DownloadTask): AnalyzedTask {
  const parsedTv = parseTvFromName(task.filename);
  const fileTvMatches =
    task.files
      ?.filter((f) => VIDEO_EXT_RE.test(f.name) || SXXEYY_RE.test(f.name))
      .map((f) => parseTvFromName(f.name))
      .filter((m): m is ParsedTvCoordinates => m !== null) ?? [];

  const explicitTarget = task.target;
  const isExplicitTv =
    task.media_kind === 'series' ||
    task.media_type === 'tv' ||
    (task.tvdb_id != null && task.tvdb_id > 0) ||
    explicitTarget?.kind === 'episode' ||
    explicitTarget?.kind === 'season' ||
    task.tmdb_season != null ||
    task.tmdb_episode != null ||
    Boolean(task.batch_id?.startsWith('media:tv'));

  if (isExplicitTv || parsedTv?.isTv || fileTvMatches.length > 0) {
    const season =
      explicitTarget?.kind === 'episode' || explicitTarget?.kind === 'season'
        ? explicitTarget.season
        : task.tmdb_season != null && (task.tmdb_season > 0 || parsedTv?.season == null)
          ? task.tmdb_season
          : parsedTv?.season;
    const episode =
      explicitTarget?.kind === 'episode'
        ? explicitTarget.episode
        : task.tmdb_episode != null && (task.tmdb_episode > 0 || parsedTv?.episode == null)
          ? task.tmdb_episode
          : parsedTv?.episode;

    const rawSeriesName =
      task.tmdb_title?.trim() ||
      (task.batch_name?.trim() && !/^season\s*\d+$/i.test(task.batch_name.trim())
        ? stripTrailingSeasonSuffix(task.batch_name.trim())
        : '') ||
      parsedTv?.seriesTitle ||
      fileTvMatches[0]?.seriesTitle ||
      task.filename;

    return {
      task,
      kind: 'series',
      tv: {
        isTv: true,
        seriesTitle: stripTrailingSeasonSuffix(rawSeriesName) || rawSeriesName,
        season,
        episode,
        episodeEnd: parsedTv?.episodeEnd,
        episodeTitle: parsedTv?.episodeTitle ?? null,
        isSeasonPack:
          explicitTarget?.kind === 'season' ||
          (parsedTv?.isSeasonPack === true && episode == null),
      },
      movie: null,
    };
  }

  const isExplicitCollection =
    Boolean(task.batch_id?.startsWith('media:collection')) ||
    (task.collection_id != null && task.collection_id > 0) ||
    Boolean(task.collection_name?.trim()) ||
    Boolean(task.batch_name && COLLECTION_WORD_RE.test(task.batch_name));

  const movie = parseMovieFromName(task.filename, task.tmdb_title, task.tmdb_year);

  const isExplicitMovie =
    task.media_kind === 'movie' ||
    task.media_type === 'movie' ||
    (task.tmdb_id != null && task.tmdb_id > 0) ||
    explicitTarget?.kind === 'movie' ||
    Boolean(task.batch_id?.startsWith('media:movie'));

  if (isExplicitCollection || movie.isCollectionPack) {
    return { task, kind: 'collection', tv: null, movie };
  }

  if (isExplicitMovie || movie.isMovieLike) {
    return { task, kind: 'movie', tv: null, movie };
  }

  return { task, kind: 'general', tv: null, movie: null };
}

/**
 * Build top-level hierarchical `BatchGroup` items from a flat list of `DownloadTask`s.
 * Every Title (TV Series, Movie Collection, Standalone Movie, or General transfer)
 * produces one `BatchGroup` with rolled-up metrics and tiered sub-items.
 */
export function buildTitleBatchGroups(
  allTasks: DownloadTask[],
  sourceFilter: SourceFilter = 'ALL',
): BatchGroup[] {
  const uniqueTasks = dedupeTasksById(allTasks).filter(
    (task) => sourceFilter === 'ALL' || matchesSourceFilter(sourceFilter, taskSource(task)),
  );
  if (uniqueTasks.length === 0) return [];

  const analyzed = uniqueTasks.map(analyzeTask);

  // Pass 1A: Map normalized series title slug -> canonical series batch key
  // so unbatched/manual episodes merge cleanly into correlated series batches.
  const seriesSlugToKey = new Map<string, { key: string; title: string }>();
  for (const entry of analyzed) {
    if (entry.kind !== 'series' || !entry.tv) continue;
    const slug = slugifyTitle(entry.tv.seriesTitle);
    const { task } = entry;
    let preferredKey: string | null = null;
    if (task.tvdb_id && task.tvdb_id > 0) preferredKey = `media:tv:${task.tvdb_id}`;
    else if (task.tmdb_id && task.tmdb_id > 0) preferredKey = `media:tv-tmdb:${task.tmdb_id}`;
    else if (task.batch_id) preferredKey = task.batch_id;

    if (slug && preferredKey && !seriesSlugToKey.has(slug)) {
      seriesSlugToKey.set(slug, { key: preferredKey, title: entry.tv.seriesTitle });
    }
  }

  // Pass 1B: Map explicit collections by franchise root slug, and detect multi-part
  // movie franchises across ungrouped movie tasks (e.g. "The Witch 2018" + "The Witch Part 2 2022").
  const collectionRootToBatch = new Map<string, { key: string; name: string }>();
  for (const entry of analyzed) {
    const { task, movie } = entry;
    const cname =
      task.collection_name?.trim() ||
      (task.batch_name && COLLECTION_WORD_RE.test(task.batch_name) ? task.batch_name.trim() : '') ||
      (task.batch_id?.startsWith('media:collection') ? task.batch_name?.trim() || '' : '');
    const cid =
      task.collection_id && task.collection_id > 0
        ? task.collection_id
        : task.batch_id?.startsWith('media:collection:')
          ? Number(task.batch_id.slice('media:collection:'.length)) || null
          : null;
    if (cid || cname) {
      const key = cid
        ? `media:collection:${cid}`
        : task.batch_id || `media:collection-title:${slugifyTitle(cname)}`;
      const displayName = cname || `${movie?.franchiseRoot || movie?.cleanTitle || 'Movie'} Collection`;
      const rootFromCollection = displayName
        .replace(/\s*[-–:]?\s*\b(?:collection|trilogy|quadrilogy|anthology|saga)\b.*$/i, '')
        .trim();
      for (const candidateRoot of [rootFromCollection, movie?.franchiseRoot, movie?.cleanTitle]) {
        const rSlug = candidateRoot ? slugifyTitle(candidateRoot) : '';
        if (rSlug && !collectionRootToBatch.has(rSlug)) {
          collectionRootToBatch.set(rSlug, { key, name: displayName });
        }
      }
    }
  }

  // Detect inferred franchises among movie tasks:
  // Step 1: Collect all candidate roots that have at least one explicit part/sequel marker.
  const explicitFranchiseRoots = new Map<string, string>(); // rootSlug -> display root
  for (const entry of analyzed) {
    if ((entry.kind !== 'movie' && entry.kind !== 'collection') || !entry.movie) continue;
    if (entry.movie.hasExplicitPartMarker && entry.movie.franchiseRoot) {
      const rSlug = slugifyTitle(entry.movie.franchiseRoot);
      if (rSlug && !explicitFranchiseRoots.has(rSlug)) {
        explicitFranchiseRoots.set(rSlug, entry.movie.franchiseRoot);
      }
    }
  }

  // Step 2: Group distinct movie parts matching each explicit franchise root.
  const franchiseBucketParts = new Map<string, Set<string>>();
  for (const entry of analyzed) {
    if ((entry.kind !== 'movie' && entry.kind !== 'collection') || !entry.movie) continue;
    const { task, movie } = entry;
    const cleanSlug = slugifyTitle(movie.cleanTitle);
    const rootSlug = movie.franchiseRoot
      ? slugifyTitle(movie.franchiseRoot)
      : explicitFranchiseRoots.has(cleanSlug)
        ? cleanSlug
        : '';
    if (!rootSlug || !explicitFranchiseRoots.has(rootSlug)) continue;

    const distinctPartIdentity =
      task.tmdb_id && task.tmdb_id > 0
        ? `tmdb:${task.tmdb_id}`
        : `${cleanSlug}:${movie.year ?? ''}:${movie.partNumber ?? ''}`;
    const set = franchiseBucketParts.get(rootSlug) ?? new Set<string>();
    set.add(distinctPartIdentity);
    franchiseBucketParts.set(rootSlug, set);
  }

  for (const [rootSlug, parts] of franchiseBucketParts) {
    if (parts.size >= 2 && !collectionRootToBatch.has(rootSlug)) {
      const rootDisplay = explicitFranchiseRoots.get(rootSlug) || rootSlug;
      collectionRootToBatch.set(rootSlug, {
        key: `media:collection-title:${rootSlug}`,
        name: `${rootDisplay} Collection`,
      });
    }
  }

  // Pass 1C: Also detect explicit shared non-media `batch_id`s containing >= 2 movie tasks
  const explicitBatchTaskCounts = new Map<string, number>();
  for (const entry of analyzed) {
    const bid = entry.task.batch_id;
    if (bid) explicitBatchTaskCounts.set(bid, (explicitBatchTaskCounts.get(bid) ?? 0) + 1);
  }

  // Pass 1D: Map standalone movie title+year slug -> canonical movie batch key
  const movieSlugToKey = new Map<string, { key: string; name: string }>();
  for (const entry of analyzed) {
    if (entry.kind !== 'movie' || !entry.movie) continue;
    const { task, movie } = entry;
    const mSlug = `${slugifyTitle(movie.cleanTitle)}:${movie.year ?? ''}`;
    if (task.tmdb_id && task.tmdb_id > 0 && !movieSlugToKey.has(mSlug)) {
      movieSlugToKey.set(mSlug, {
        key: `media:movie:${task.tmdb_id}`,
        name: movie.displayLabel,
      });
    }
  }

  // Pass 2: Assign every task to its top-level Bucket
  interface Bucket {
    batchId: string;
    batchName: string;
    kind: BatchHierarchyKind;
    entries: AnalyzedTask[];
  }
  const buckets = new Map<string, Bucket>();

  for (const entry of analyzed) {
    const { task, tv, movie } = entry;
    let batchId: string;
    let batchName: string;
    let kind: BatchHierarchyKind = entry.kind;

    if (kind === 'series' && tv) {
      const slug = slugifyTitle(tv.seriesTitle);
      const linked = slug ? seriesSlugToKey.get(slug) : undefined;
      if (task.tvdb_id && task.tvdb_id > 0) {
        batchId = `media:tv:${task.tvdb_id}`;
      } else if (task.tmdb_id && task.tmdb_id > 0) {
        batchId = `media:tv-tmdb:${task.tmdb_id}`;
      } else if (linked) {
        batchId = linked.key;
      } else if (task.batch_id) {
        batchId = task.batch_id;
      } else {
        batchId = `media:tv-title:${slug || task.id}`;
      }
      batchName = linked?.title || tv.seriesTitle;
    } else if ((kind === 'collection' || kind === 'movie') && movie) {
      const cleanSlug = slugifyTitle(movie.cleanTitle);
      const rootSlug = movie.franchiseRoot ? slugifyTitle(movie.franchiseRoot) : cleanSlug;
      const matchedCollection =
        collectionRootToBatch.get(rootSlug) ?? collectionRootToBatch.get(cleanSlug);

      const hasMultiTaskExplicitBatch =
        Boolean(task.batch_id) &&
        !task.batch_id!.startsWith('media:movie:') &&
        (explicitBatchTaskCounts.get(task.batch_id!) ?? 0) >= 2;

      if (matchedCollection) {
        kind = 'collection';
        batchId = matchedCollection.key;
        batchName = matchedCollection.name;
      } else if (kind === 'collection' || hasMultiTaskExplicitBatch) {
        kind = 'collection';
        batchId =
          task.batch_id ||
          `media:collection-title:${slugifyTitle(movie.cleanTitle) || task.id}`;
        batchName =
          task.collection_name?.trim() ||
          task.batch_name?.trim() ||
          (COLLECTION_WORD_RE.test(movie.cleanTitle)
            ? movie.cleanTitle
            : `${movie.cleanTitle} Collection`);
      } else {
        // Standalone Movie Title Batch
        kind = 'movie';
        const mSlug = `${cleanSlug}:${movie.year ?? ''}`;
        const linkedMovie = movieSlugToKey.get(mSlug);
        if (task.tmdb_id && task.tmdb_id > 0) {
          batchId = `media:movie:${task.tmdb_id}`;
        } else if (linkedMovie) {
          batchId = linkedMovie.key;
        } else if (task.batch_id) {
          batchId = task.batch_id;
        } else {
          batchId = `media:movie-title:${cleanSlug || task.id}${movie.year ? `-${movie.year}` : ''}`;
        }
        batchName =
          linkedMovie?.name ||
          (task.batch_name?.trim() && !task.batch_name.includes('.')
            ? task.batch_name.trim()
            : movie.displayLabel);
      }
    } else {
      // General / unmatched direct file or archive
      kind = 'general';
      if (task.batch_id) {
        batchId = task.batch_id;
        batchName = task.batch_name?.trim() || baseNameOf(task.filename);
      } else {
        batchId = `general:task:${task.id}`;
        batchName = task.batch_name?.trim() || baseNameOf(task.filename);
      }
    }

    const existing = buckets.get(batchId);
    if (existing) {
      existing.entries.push(entry);
      if (kind === 'series') existing.kind = 'series';
      else if (kind === 'collection' && existing.kind !== 'series') existing.kind = 'collection';
    } else {
      buckets.set(batchId, { batchId, batchName, kind, entries: [entry] });
    }
  }

  // Pass 3: Build tiered sub-items / seasons and rolled-up metrics for each Bucket
  const groups: BatchGroup[] = [];

  for (const bucket of buckets.values()) {
    const tasks = dedupeTasksById(bucket.entries.map((e) => e.task));
    const batchRollup = rollupTasks(tasks);

    if (bucket.kind === 'series') {
      const seasons = buildSeriesSeasons(bucket.batchId, bucket.entries);
      const totalEpisodes = seasons.reduce((sum, s) => sum + s.episodes.length, 0);
      const seasonCount = seasons.length;
      const itemSummaryLabel = `${seasonCount} ${seasonCount === 1 ? 'season' : 'seasons'} · ${totalEpisodes} ${totalEpisodes === 1 ? 'episode' : 'episodes'}`;

      groups.push({
        batchId: bucket.batchId,
        batchName: bucket.batchName,
        hierarchyKind: 'series',
        seasons,
        subItems: [],
        downloads: tasks,
        itemSummaryLabel,
        totalItems: tasks.length,
        totalSize: batchRollup.totalSize,
        downloaded: batchRollup.downloaded,
        progress: batchRollup.progress,
        speed: batchRollup.speed,
        source: batchRollup.source,
        activeCount: batchRollup.activeCount,
        completedCount: batchRollup.completedCount,
        failedCount: batchRollup.failedCount,
        pausedCount: batchRollup.pausedCount,
        queuedCount: batchRollup.queuedCount,
        createdAt: batchRollup.createdAt,
      });
    } else {
      const subItems = buildNonSeriesSubItems(bucket.kind, bucket.entries);
      const count = subItems.length;
      const itemSummaryLabel =
        bucket.kind === 'collection'
          ? `${count} ${count === 1 ? 'part' : 'parts'}`
          : bucket.kind === 'movie'
            ? count === 1
              ? '1 movie'
              : `${count} releases`
            : `${count} ${count === 1 ? 'file' : 'files'}`;

      groups.push({
        batchId: bucket.batchId,
        batchName: bucket.batchName,
        hierarchyKind: bucket.kind,
        seasons: [],
        subItems,
        downloads: tasks,
        itemSummaryLabel,
        totalItems: tasks.length,
        totalSize: batchRollup.totalSize,
        downloaded: batchRollup.downloaded,
        progress: batchRollup.progress,
        speed: batchRollup.speed,
        source: batchRollup.source,
        activeCount: batchRollup.activeCount,
        completedCount: batchRollup.completedCount,
        failedCount: batchRollup.failedCount,
        pausedCount: batchRollup.pausedCount,
        queuedCount: batchRollup.queuedCount,
        createdAt: batchRollup.createdAt,
      });
    }
  }

  return groups;
}

function buildSeriesSeasons(batchId: string, entries: AnalyzedTask[]): SeasonSubGroup[] {
  const bySeason = new Map<number, BatchSubItem[]>();

  const pushToSeason = (seasonNum: number, item: BatchSubItem) => {
    const list = bySeason.get(seasonNum) ?? [];
    list.push(item);
    bySeason.set(seasonNum, list);
  };

  for (const entry of entries) {
    const { task, tv } = entry;
    const videoFiles =
      task.files?.filter((f) => VIDEO_EXT_RE.test(f.name) || SXXEYY_RE.test(f.name)) ?? [];

    // Multi-file pack expansion: when a single season/series pack acquisition resolves >= 2
    // episode files, show each episode cleanly inside its season!
    if (videoFiles.length >= 2) {
      let expandedAny = false;
      for (let idx = 0; idx < videoFiles.length; idx++) {
        const file = videoFiles[idx]!;
        const fileTv = parseTvFromName(file.name);
        const seasonNum = fileTv?.season ?? tv?.season ?? -1;
        const epNum = fileTv?.episode;
        const label = formatEpisodeLabel(
          seasonNum >= 0 ? seasonNum : undefined,
          epNum,
          fileTv?.episodeEnd,
          fileTv?.episodeTitle,
          file.name,
        );
        const baseFile = baseNameOf(file.name);
        pushToSeason(seasonNum, {
          key: `${task.id}:file:${idx}`,
          label,
          sublabel: baseFile !== label ? baseFile : null,
          task,
          size: file.size_bytes ?? Math.round((task.size || 0) / videoFiles.length),
          season: seasonNum,
          episode: epNum,
          episodeEnd: fileTv?.episodeEnd,
          isPackFile: true,
        });
        expandedAny = true;
      }
      if (expandedAny) continue;
    }

    const seasonNum = tv?.season ?? -1;
    const epNum = tv?.episode;
    const label = formatEpisodeLabel(
      seasonNum >= 0 ? seasonNum : undefined,
      epNum,
      tv?.episodeEnd,
      tv?.episodeTitle,
      task.filename,
    );
    pushToSeason(seasonNum, {
      key: task.id,
      label,
      sublabel: task.filename !== label ? task.filename : null,
      task,
      size: task.size || 0,
      season: seasonNum,
      episode: epNum,
      episodeEnd: tv?.episodeEnd,
    });
  }

  // Sort season numbers: 1, 2, 3... first, then 0 (Specials), then -1 (Packs/Unknown)
  const seasonOrder = (s: number) => (s > 0 ? s : s === 0 ? 10_000 : 10_001);

  return [...bySeason.entries()]
    .sort(([a], [b]) => seasonOrder(a) - seasonOrder(b))
    .map(([season, items]): SeasonSubGroup => {
      const sortedEpisodes = items.toSorted((a, b) => {
        const epA = a.episode ?? 9_999;
        const epB = b.episode ?? 9_999;
        if (epA !== epB) return epA - epB;
        return a.label.localeCompare(b.label, undefined, { numeric: true, sensitivity: 'base' });
      });
      const seasonTasks = dedupeTasksById(sortedEpisodes.map((ep) => ep.task));
      const rollup = rollupTasks(seasonTasks);
      return {
        key: `${batchId}:s:${season}`,
        season,
        label: formatSeasonLabel(season),
        episodes: sortedEpisodes,
        downloads: seasonTasks,
        totalItems: seasonTasks.length,
        totalSize: rollup.totalSize,
        downloaded: rollup.downloaded,
        progress: rollup.progress,
        speed: rollup.speed,
        source: rollup.source,
        activeCount: rollup.activeCount,
        completedCount: rollup.completedCount,
        failedCount: rollup.failedCount,
        pausedCount: rollup.pausedCount,
        queuedCount: rollup.queuedCount,
        createdAt: rollup.createdAt,
      };
    });
}

function buildNonSeriesSubItems(
  kind: BatchHierarchyKind,
  entries: AnalyzedTask[],
): BatchSubItem[] {
  const subItems: BatchSubItem[] = [];

  for (const entry of entries) {
    const { task, movie } = entry;
    const childFiles =
      kind === 'collection'
        ? (task.files?.filter((f) => VIDEO_EXT_RE.test(f.name)) ?? [])
        : kind === 'general'
          ? (task.files ?? [])
          : [];

    // Multi-file collection pack or multi-file general folder expansion
    if (childFiles.length >= 2) {
      for (let idx = 0; idx < childFiles.length; idx++) {
        const file = childFiles[idx]!;
        const baseFile = baseNameOf(file.name);
        if (kind === 'collection') {
          const parsedPart = parseMovieFromName(baseFile);
          const label = parsedPart.displayLabel || baseFile;
          subItems.push({
            key: `${task.id}:file:${idx}`,
            label,
            sublabel: baseFile !== label ? baseFile : null,
            task,
            size: file.size_bytes ?? Math.round((task.size || 0) / childFiles.length),
            year: parsedPart.year,
            partNumber: parsedPart.partNumber,
            isPackFile: true,
          });
        } else {
          subItems.push({
            key: `${task.id}:file:${idx}`,
            label: baseFile,
            sublabel: file.name !== baseFile ? file.name : null,
            task,
            size: file.size_bytes ?? Math.round((task.size || 0) / childFiles.length),
            isPackFile: true,
          });
        }
      }
      continue;
    }

    if (kind === 'collection' || kind === 'movie') {
      const parsed = movie ?? parseMovieFromName(task.filename, task.tmdb_title, task.tmdb_year);
      let label = parsed.displayLabel || baseNameOf(task.filename);
      if (kind === 'movie' && entries.length > 1 && task.quality) {
        label = `${label} · ${task.quality}`;
      }
      subItems.push({
        key: task.id,
        label,
        sublabel: task.filename !== label ? task.filename : null,
        task,
        size: task.size || 0,
        year: parsed.year,
        partNumber: parsed.partNumber,
      });
    } else {
      const base = baseNameOf(task.filename);
      subItems.push({
        key: task.id,
        label: base,
        sublabel: task.filename !== base ? task.filename : null,
        task,
        size: task.size || 0,
      });
    }
  }

  if (kind === 'collection') {
    return subItems.toSorted((a, b) => {
      const yearA = a.year ?? 9_999;
      const yearB = b.year ?? 9_999;
      if (yearA !== yearB) return yearA - yearB;
      const partA = a.partNumber ?? 9_999;
      const partB = b.partNumber ?? 9_999;
      if (partA !== partB) return partA - partB;
      return a.label.localeCompare(b.label, undefined, { numeric: true, sensitivity: 'base' });
    });
  }

  return subItems.toSorted((a, b) =>
    a.label.localeCompare(b.label, undefined, { numeric: true, sensitivity: 'base' }),
  );
}
