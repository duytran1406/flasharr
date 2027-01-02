/**
 * Canonical Title-Batch & Multi-Level Sub-Item Hierarchy Engine for `/downloads`.
 *
 * Rule:
 * - TV, confirmed movie collections, and general transfers have batch rows.
 * - Unconfirmed movies project to standalone download rows.
 * - **TV Series (`hierarchyKind: 'series'`)** — 3-level tree:
 *     `Title (Batch) -> Season (SeasonSubGroup) -> Episode (BatchSubItem)`
 * - **Movie Collection / Franchise (`hierarchyKind: 'collection'`)** — 2-level tree:
 *     `Collection Title (Batch) -> Movie Part (BatchSubItem)`
 * - **Standalone Movie (`hierarchyKind: 'movie'`)** — one acquisition per download row.
 * - **General / Unmatched (`hierarchyKind: 'general'`)** — 2-level tree:
 *     `Title / Archive (Batch) -> File (BatchSubItem)`
 *
 * Pure functions only (zero DOM, zero network, zero timers).
 */
import type { DownloadTask, DownloadState } from '$lib/stores/downloads.svelte';
import type { FileDto } from '$lib/api/generated/FileDto';
import {
  matchesSourceFilter,
  matchesStatusFilter,
  taskSource,
  type BatchGroup,
  type DisplayRow,
  type SourceFilter,
  type StatusFilter,
} from './downloadsHelpers';
import { aggregateQueueSource } from './mediaQueue';

export type BatchHierarchyKind = 'series' | 'collection' | 'movie' | 'general';

export interface BatchSubItem {
  /** Stable unique row key (`task.id`, or path-based file key for multi-file pack children). */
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
  /** Relative file path; parent task.id remains the acquisition action target. */
  fileName?: string;
  progressKnown?: boolean;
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
  itemSummaryLabel: string;
  /** Deduplicated underlying DownloadTasks belonging to this season. */
  downloads: DownloadTask[];
  /** Parent acquisition metrics, distinct from verified file telemetry below. */
  jobs: RollupMetrics;
  actionTaskIds?: string[];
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
  cancelledCount: number;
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
  cancelledCount: number;
  pausedCount: number;
  queuedCount: number;
  createdAt: string;
}

/** Project verified file telemetry onto a leaf row, and terminal parent outcomes when tracking is absent. */
export function acquisitionFileToTask(task: DownloadTask, file: FileDto): DownloadTask {
  const tracking = file.tracking;
  const size = file.size_bytes ?? 0;

  let downloaded: number | undefined;
  let state: DownloadState;
  let progress: number;
  let fileProgressKnown: boolean;

  if (tracking != null) {
    downloaded = Math.max(0, tracking.done_bytes);
    state =
      tracking.state === 'imported'
        ? 'COMPLETED'
        : tracking.state === 'failed'
          ? 'FAILED'
          : tracking.state === 'skipped'
            ? 'SKIPPED'
            : tracking.state === 'importing'
              ? 'IMPORTING'
              : tracking.state === 'downloaded'
                ? 'WAITING'
                : tracking.state === 'downloading'
                  ? 'DOWNLOADING'
                  : 'QUEUED';
    progress = size > 0 ? Math.min(100, (downloaded / size) * 100) : 0;
    fileProgressKnown = size > 0;
  } else if (task.state === 'COMPLETED') {
    const hasPlaced = Boolean(file.placed_path && file.placed_path.trim());
    const hasAnyPlacedSibling = Boolean(
      task.files?.some((f) => f.placed_path && f.placed_path.trim()),
    );
    if (hasPlaced || !hasAnyPlacedSibling) {
      state = 'COMPLETED';
      downloaded = size > 0 ? size : undefined;
      progress = 100;
      fileProgressKnown = true;
    } else {
      state = 'SKIPPED';
      downloaded = undefined;
      progress = 0;
      fileProgressKnown = false;
    }
  } else if (task.state === 'FAILED' || task.state === 'CANCELLED') {
    state = task.state;
    downloaded = undefined;
    progress = 0;
    fileProgressKnown = false;
  } else {
    state = 'QUEUED';
    downloaded = undefined;
    progress = 0;
    fileProgressKnown = false;
  }

  return {
    ...task,
    file_key: `${task.id}:file:${encodeURIComponent(file.name)}`,
    file_name: file.name,
    file_progress_known: fileProgressKnown,
    file_size_known: file.size_bytes != null,
    file_state: tracking?.state,
    filename: file.name,
    source_filename: file.name,
    destination: file.placed_path ?? undefined,
    file_idx: tracking?.index,
    state,
    size,
    downloaded,
    progress,
    speed: 0,
    eta: undefined,
    error_message: tracking?.error ?? null,
    completed_at: null,
    task_state: null,
    transfer_state: null,
    transfer_active: false,
    sync_health: null,
    torbox_remote_state: null,
    files: undefined,
  };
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

const PACK_EP_TOKEN_RE =
  /(?:^|[^a-z0-9])(?:ep?\.?|episode|tập|tap)[._\s-]*(\d{1,4})(?:(?:[._ -]?e|-e?|\+e)(\d{1,4}))?(?=$|[^a-z0-9])/i;

const PACK_LEADING_NUM_RE = /^(\d{1,3})(?=$|[\s._-])/i;

const PACK_DASH_NUM_RE = /[\s._-]+-\s*(\d{1,3})(?=$|[\s._[\]()-])/i;

function isYearOrResolution(n: number): boolean {
  return (n >= 1900 && n <= 2099) || n === 480 || n === 576 || n === 720 || n === 1080 || n === 2160;
}

/**
 * Fallback episode parser for files inside a known season pack whose own names
 * omit `S01` (e.g. `E01.mkv`, `EP02.mkv`, `EP.03.mkv`, `Tap 04.mkv`, `Title - 05.mkv`, `06.mkv`).
 */
export function parseEpisodeInSeasonPack(
  rawName: string,
  fallbackSeason: number,
): ParsedTvCoordinates | null {
  if (fallbackSeason < 0) return null;
  const base = baseNameOf(rawName);
  if (!base) return null;
  const noExt = stripLeadingGroupTags(base.replace(GENERIC_EXT_RE, '')).trim();
  if (!noExt) return null;

  const epMatch = PACK_EP_TOKEN_RE.exec(noExt);
  if (epMatch) {
    const episode = Number(epMatch[1]);
    const episodeEnd = epMatch[2] != null ? Number(epMatch[2]) : undefined;
    if (Number.isInteger(episode) && episode > 0 && !isYearOrResolution(episode)) {
      return {
        isTv: true,
        seriesTitle: '',
        season: fallbackSeason,
        episode,
        episodeEnd,
        episodeTitle: null,
      };
    }
  }

  const dashMatch = PACK_DASH_NUM_RE.exec(noExt);
  if (dashMatch) {
    const episode = Number(dashMatch[1]);
    if (Number.isInteger(episode) && episode > 0 && !isYearOrResolution(episode)) {
      return {
        isTv: true,
        seriesTitle: '',
        season: fallbackSeason,
        episode,
        episodeTitle: null,
      };
    }
  }

  const leadingMatch = PACK_LEADING_NUM_RE.exec(noExt);
  if (leadingMatch) {
    const episode = Number(leadingMatch[1]);
    if (Number.isInteger(episode) && episode > 0 && !isYearOrResolution(episode)) {
      return {
        isTv: true,
        seriesTitle: '',
        season: fallbackSeason,
        episode,
        episodeTitle: null,
      };
    }
  }

  return null;
}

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
export function parseTvFromName(rawName: string, fallbackSeason = 1): ParsedTvCoordinates | null {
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
        season: fallbackSeason,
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
        season: fallbackSeason,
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
  const joined = titleTokens
    .join(' ')
    .replace(/^[-–:]+|[-–:]+$/g, '')
    .trim();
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
  const parsedTitle =
    normalizeSpacing(rawTokens.slice(0, titleEnd).join(' ')) || normalizeSpacing(noExt);

  const cleanTitle = explicitTitle?.trim()
    ? stripTrailingYearParen(explicitTitle.trim())
    : parsedTitle || base;
  const year =
    explicitYear != null && explicitYear > 0
      ? explicitYear
      : (extractYearFromExplicitTitle(explicitTitle) ?? detectedYear);

  const isCollectionPack = COLLECTION_WORD_RE.test(cleanTitle) || COLLECTION_WORD_RE.test(noExt);
  const isMovieLike =
    !isPlaceholder &&
    (Boolean(explicitTitle?.trim()) ||
      hasVideoExt ||
      hasQualityToken ||
      year != null ||
      isCollectionPack);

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
    map.set(task.file_key ?? task.id, task);
  }
  return [...map.values()];
}

function rollupTasks(tasks: DownloadTask[]): RollupMetrics {
  const unique = dedupeTasksById(tasks);
  let activeCount = 0;
  let completedCount = 0;
  let failedCount = 0;
  let cancelledCount = 0;
  let pausedCount = 0;
  let queuedCount = 0;
  let totalSize = 0;
  let downloaded = 0;
  let speed = 0;
  let weightedProgressSum = 0;
  let latestCreated = unique[0]?.created_at || new Date(0).toISOString();

  for (const task of unique) {
    const state = leafStatus(task);
    if (state === 'COMPLETED') completedCount++;
    else if (state === 'CANCELLED') cancelledCount++;
    else if (state === 'FAILED' || state === 'SKIPPED') failedCount++;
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

    if (task.created_at && task.created_at > latestCreated) {
      latestCreated = task.created_at;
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
    cancelledCount,
    pausedCount,
    queuedCount,
    createdAt: latestCreated,
  };
}

/** A file may span several episodes, duplicate an episode, or have no episode number. */
function episodeSummary(items: BatchSubItem[]): string {
  const episodes = new Set<string>();
  let other = 0;
  for (const { season, episode, episodeEnd } of items) {
    if (episode == null) {
      other++;
      continue;
    }
    episodes.add(`${season}:${episode}`);
    for (let n = episode + 1; n <= (episodeEnd ?? episode); n++) episodes.add(`${season}:${n}`);
  }
  const count = episodes.size;
  const files = other === 1 ? 'file' : 'files';
  if (!count) return `${other} ${files}`;
  return `${count} ${count === 1 ? 'episode' : 'episodes'}${other ? ` · ${other} other ${files}` : ''}`;
}

function seriesSummary(seasons: SeasonSubGroup[]): string {
  const count = seasons.length;
  return `${count} ${count === 1 ? 'season' : 'seasons'} · ${episodeSummary(seasons.flatMap((s) => s.episodes))}`;
}

function matchingLeaves(
  items: BatchSubItem[], tasks: DownloadTask[], matches: (state: string) => boolean,
): BatchSubItem[] {
  const selected = items.filter(({ task }) => matches(leafStatus(task)));
  const knownIds = new Set(selected.map(({ task }) => task.id));
  for (const task of tasks) {
    if (!matches(task.state) || knownIds.has(task.id)) continue;
    // Only job-level evidence for this state; do not assign it to individual files.
    selected.push({ key: task.id, label: baseNameOf(task.filename), sublabel: null, task, size: task.size });
  }
  return selected;
}

function filteredSummary(items: BatchSubItem[], parents: DownloadTask[]) {
  const tasks = items.map(({ task }) => task);
  const ids = new Set(tasks.map(({ id }) => id));
  const downloads = parents.filter(({ id }) => ids.has(id));
  const actionTaskIds = [...new Set(items.filter((item) => !item.isPackFile).map(({ task }) => task.id))];
  return {
    ...rollupTasks(tasks),
    downloads,
    actionTaskIds,
    failedCount: new Set(tasks.filter((task) => leafStatus(task) === 'FAILED').map(({ id }) => id)).size,
  };
}

function filterBatchGroup(group: BatchGroup, status: StatusFilter): BatchGroup[] {
  const matches = (state: string) => matchesStatusFilter(status, state);
  if (group.hierarchyKind !== 'series') {
    const subItems = matchingLeaves(group.subItems ?? [], group.downloads, matches);
    if (!subItems.length) return [];
    return [{
      ...group,
      ...filteredSummary(subItems, group.downloads),
      subItems,
      totalItems: new Set(subItems.map(({ task }) => task.id)).size,
      itemSummaryLabel: `${subItems.length} ${subItems.length === 1 ? 'item' : 'items'}`,
    }];
  }

  // Attribute a job-only match to its requested season, not every season in its manifest.
  const matchedIds = new Set(group.seasons?.flatMap((season) => season.episodes
    .filter(({ task }) => matches(leafStatus(task)))
    .map(({ task }) => task.id)));
  const fallbackSeason = new Map<string, number>();
  for (const season of group.seasons ?? []) {
    for (const task of season.downloads) {
      if (!matches(task.state) || matchedIds.has(task.id)) continue;
      const targetSeason = task.target?.kind === 'season' || task.target?.kind === 'episode'
        ? task.target.season : null;
      if (!fallbackSeason.has(task.id) || targetSeason === season.season) {
        fallbackSeason.set(task.id, season.season);
      }
    }
  }
  const seasons = (group.seasons ?? []).flatMap((season) => {
    const episodes = matchingLeaves(
      season.episodes, season.downloads.filter(({ id }) => fallbackSeason.get(id) === season.season), matches,
    );
    if (!episodes.length) return [];
    const { downloads, actionTaskIds, ...metrics } = filteredSummary(episodes, season.downloads);
    return [{
      ...season,
      ...metrics,
      jobs: metrics,
      episodes,
      downloads,
      actionTaskIds,
      itemSummaryLabel: episodeSummary(episodes),
      totalItems: episodes.length,
    }];
  });
  if (!seasons.length) return [];
  const summary = filteredSummary(seasons.flatMap(({ episodes }) => episodes), group.downloads);
  return [{ ...group, ...summary, seasons, totalItems: summary.downloads.length, itemSummaryLabel: seriesSummary(seasons) }];
}

export function filterBatchGroups(
  groups: BatchGroup[],
  query: string,
  statusFilter: StatusFilter,
): BatchGroup[] {
  let list = statusFilter === 'ALL' ? groups : groups.flatMap((group) => filterBatchGroup(group, statusFilter));
  const q = query.trim().toLowerCase();
  if (q) {
    list = list.filter(
      (group) =>
        group.batchName.toLowerCase().includes(q) ||
        group.downloads.some(
          (task) =>
            task.filename.toLowerCase().includes(q) ||
            task.id.toLowerCase().includes(q) ||
            (task.tmdb_title?.toLowerCase().includes(q) ?? false),
        ) ||
        (group.subItems?.some(
          (sub) =>
            sub.label.toLowerCase().includes(q) ||
            (sub.sublabel?.toLowerCase().includes(q) ?? false),
        ) ??
          false) ||
        (group.seasons?.some(
          (season) =>
            season.label.toLowerCase().includes(q) ||
            season.episodes.some(
              (ep) =>
                ep.label.toLowerCase().includes(q) ||
                (ep.sublabel?.toLowerCase().includes(q) ?? false),
            ),
        ) ??
          false),
    );
  }
  return list;
}

/** Menus and detail actions operate on acquisitions, never their projected files. */
export function seasonToBatchGroup(series: BatchGroup, season: SeasonSubGroup): BatchGroup {
  return {
    ...season.jobs,
    batchId: season.key,
    batchName: `${series.batchName} · ${season.label}`,
    hierarchyKind: 'series',
    downloads: season.downloads,
    actionTaskIds: season.actionTaskIds,
    itemSummaryLabel: season.itemSummaryLabel,
    totalItems: season.downloads.length,
    totalSize: season.totalSize,
    downloaded: season.downloaded,
    progress: season.progress,
    speed: season.speed,
  };
}

export function failedTaskErrors(tasks: DownloadTask[]): string[] {
  const errors = new Set<string>();
  for (const task of tasks) {
    const message = task.error_message?.trim();
    if (task.state === 'FAILED' && message) errors.add(message);
  }
  return [...errors];
}

export function seasonFailure(season: SeasonSubGroup): string {
  const failed = season.downloads.filter((task) => task.state === 'FAILED');
  if (!failed.length) return '';
  const errors = failedTaskErrors(failed);
  const count = `${failed.length} ${failed.length === 1 ? 'job' : 'jobs'} failed`;
  if (!errors.length) return count;
  return `${count}: ${errors[0]}${errors.length > 1 ? ` (+${errors.length - 1} more)` : ''}`;
}

/** An acquisition state is not an independent file state. */
export function leafStatus(task: DownloadTask): string {
  return task.file_key && !task.file_state && !['COMPLETED', 'SKIPPED'].includes(task.state)
    ? 'UNTRACKED'
    : task.state;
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
        : explicitTarget?.kind === 'season'
          ? undefined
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
          explicitTarget?.kind === 'season' || (parsedTv?.isSeasonPack === true && episode == null),
      },
      movie: null,
    };
  }

  const isExplicitCollection = confirmedCollectionId(task) != null;

  const movie = parseMovieFromName(task.filename, task.tmdb_title, task.tmdb_year);

  const isExplicitMovie =
    task.media_kind === 'movie' ||
    task.media_type === 'movie' ||
    (task.tmdb_id != null && task.tmdb_id > 0) ||
    explicitTarget?.kind === 'movie' ||
    Boolean(task.batch_id?.startsWith('media:movie'));

  if (isExplicitCollection) {
    return { task, kind: 'collection', tv: null, movie };
  }

  if (isExplicitMovie || movie.isMovieLike) {
    return { task, kind: 'movie', tv: null, movie };
  }

  return { task, kind: 'general', tv: null, movie: null };
}

/** Only authoritative positive collection IDs establish collection membership. */
function confirmedCollectionId(task: DownloadTask): number | null {
  if (Number.isSafeInteger(task.collection_id) && task.collection_id! > 0) {
    return task.collection_id!;
  }
  const match = /^media:collection:([1-9]\d*)$/.exec(task.batch_id ?? '');
  const id = match ? Number(match[1]) : NaN;
  return Number.isSafeInteger(id) ? id : null;
}

/** Shared desktop/mobile row projection; unconfirmed movies have no batch wrapper. */
export function titleGroupsToDisplayRows(groups: BatchGroup[], status: StatusFilter = 'ALL'): DisplayRow[] {
  return groups.flatMap((group): DisplayRow[] =>
    group.hierarchyKind === 'movie'
      ? group.downloads.map((download) => ({
          id: download.id,
          kind: 'download',
          download,
          showJob: status === 'ALL' || (group.actionTaskIds?.includes(download.id) ?? true),
          subItems: group.subItems?.filter((item) => item.isPackFile && item.task.id === download.id),
        }))
      : [{ id: group.batchId, kind: 'batch', group }],
  );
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
      const collectionId = confirmedCollectionId(task);
      if (collectionId != null) {
        kind = 'collection';
        batchId = `media:collection:${collectionId}`;
        batchName = task.collection_name?.trim() || task.batch_name?.trim() || 'Movie Collection';
      } else {
        // No confirmed collection: each acquisition is an independent download.
        kind = 'movie';
        batchId = `movie:task:${task.id}`;
        batchName = movie.displayLabel;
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

      groups.push({
        batchId: bucket.batchId,
        batchName: bucket.batchName,
        hierarchyKind: 'series',
        seasons,
        subItems: [],
        downloads: tasks,
        itemSummaryLabel: seriesSummary(seasons),
        totalItems: tasks.length,
        totalSize: batchRollup.totalSize,
        downloaded: batchRollup.downloaded,
        progress: batchRollup.progress,
        speed: batchRollup.speed,
        source: batchRollup.source,
        activeCount: batchRollup.activeCount,
        completedCount: batchRollup.completedCount,
        failedCount: batchRollup.failedCount,
        cancelledCount: batchRollup.cancelledCount,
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
        cancelledCount: batchRollup.cancelledCount,
        pausedCount: batchRollup.pausedCount,
        queuedCount: batchRollup.queuedCount,
        createdAt: batchRollup.createdAt,
      });
    }
  }

  return groups;
}

function parseBatchFile(name: string, season?: number) {
  const folder = name.match(/(?:^|[/\\])(?:season[ ._-]*|s)(\d{1,2})[/\\]/i);
  const fallback = folder ? Number(folder[1]) : season;
  const tv = parseTvFromName(name, fallback);
  if (tv?.episode != null) return tv;
  return parseEpisodeInSeasonPack(name, tv?.season ?? fallback ?? -1) ?? tv;
}

function buildSeriesSeasons(batchId: string, entries: AnalyzedTask[]): SeasonSubGroup[] {
  const bySeason = new Map<number, BatchSubItem[]>();
  const seasonByTask = new Map<string, number | null>();

  const pushToSeason = (seasonNum: number, item: BatchSubItem) => {
    const list = bySeason.get(seasonNum) ?? [];
    list.push(item);
    bySeason.set(seasonNum, list);
    const previous = seasonByTask.get(item.task.id);
    seasonByTask.set(item.task.id, previous === undefined || previous === seasonNum ? seasonNum : null);
  };

  for (const entry of entries) {
    const { task, tv } = entry;
    if (
      task.files?.length &&
      task.files.every(
        (file) => file.tracking?.selected === false || file.tracking?.state === 'skipped',
      )
    )
      continue;
    const videoFiles =
      task.files?.filter(
        (f) =>
          f.tracking?.selected !== false &&
          f.tracking?.state !== 'skipped' &&
          (VIDEO_EXT_RE.test(f.name) || SXXEYY_RE.test(f.name)),
      ) ?? [];

    // Multi-file pack expansion: when a single season/series pack acquisition resolves >= 2
    // episode files, show each episode cleanly inside its season!
    if (
      videoFiles.length > 0 &&
      ((task.files?.length ?? 0) >= 2 || videoFiles.some((file) => file.tracking != null))
    ) {
      let expandedAny = false;
      for (let idx = 0; idx < videoFiles.length; idx++) {
        const file = videoFiles[idx]!;
        const fileTask = acquisitionFileToTask(task, file);
        const fileTv = parseBatchFile(file.name, tv?.season);
        const seasonNum = fileTv?.season ?? tv?.season ?? -1;
        const epNum = fileTv?.episode;
        const label = formatEpisodeLabel(
          epNum != null && seasonNum >= 0 ? seasonNum : undefined,
          epNum,
          fileTv?.episodeEnd,
          fileTv?.episodeTitle,
          file.name,
        );
        const baseFile = baseNameOf(file.name);
        pushToSeason(seasonNum, {
          key: fileTask.file_key!,
          label,
          sublabel: baseFile !== label ? baseFile : null,
          task: fileTask,
          size: fileTask.size,
          fileName: file.name,
          progressKnown: fileTask.file_progress_known,
          season: seasonNum,
          episode: epNum,
          episodeEnd: fileTv?.episodeEnd,
          isPackFile: true,
        });
        expandedAny = true;
      }
      if (expandedAny) continue;
    }

    const singleFile = videoFiles.length === 1 ? videoFiles[0]! : null;
    const fileTv = singleFile ? parseBatchFile(singleFile.name, tv?.season) : null;
    const useFileTv = tv?.episode == null && fileTv?.episode != null;
    const effectiveTv = useFileTv ? fileTv : tv;
    const seasonNum = effectiveTv?.season ?? tv?.season ?? -1;
    const epNum = effectiveTv?.episode;
    const fallbackName = singleFile ? singleFile.name : task.filename;
    const label = formatEpisodeLabel(
      seasonNum >= 0 ? seasonNum : undefined,
      epNum,
      effectiveTv?.episodeEnd,
      effectiveTv?.episodeTitle,
      fallbackName,
    );
    const sublabelSource = useFileTv && singleFile ? baseNameOf(singleFile.name) : task.filename;
    pushToSeason(seasonNum, {
      key: task.id,
      label,
      sublabel: sublabelSource !== label ? sublabelSource : null,
      task,
      size: task.size || 0,
      season: seasonNum,
      episode: epNum,
      episodeEnd: effectiveTv?.episodeEnd,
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
      const leafTasks = sortedEpisodes.map((ep) => ep.task);
      const acquisitionIds = new Set(leafTasks.map((task) => task.id));
      const seasonTasks = dedupeTasksById(
        entries.map((entry) => entry.task).filter((task) => acquisitionIds.has(task.id)),
      );
      const rollup = rollupTasks(leafTasks);
      const jobs = rollupTasks(seasonTasks);
      // A transfer can report aggregate progress even when none of its files do.
      const whollyInSeason = seasonTasks.every(({ id }) => seasonByTask.get(id) === season);
      const transfer =
        whollyInSeason && jobs.totalSize > 0 && sortedEpisodes.every((ep) => ep.progressKnown === false)
          ? jobs
          : rollup;
      return {
        key: `${batchId}:s:${season}`,
        season,
        label: formatSeasonLabel(season),
        episodes: sortedEpisodes,
        itemSummaryLabel: episodeSummary(sortedEpisodes),
        downloads: seasonTasks,
        jobs,
        totalItems: sortedEpisodes.length,
        totalSize: transfer.totalSize,
        downloaded: transfer.downloaded,
        progress: transfer.progress,
        speed: whollyInSeason ? jobs.speed : rollup.speed,
        source: rollup.source,
        activeCount: Math.max(rollup.activeCount, jobs.activeCount),
        completedCount: rollup.completedCount,
        failedCount: jobs.failedCount || rollup.failedCount,
        cancelledCount: jobs.cancelledCount || rollup.cancelledCount,
        pausedCount: Math.max(rollup.pausedCount, jobs.pausedCount),
        queuedCount: Math.max(rollup.queuedCount, jobs.queuedCount),
        createdAt: rollup.createdAt,
      };
    });
}

function buildNonSeriesSubItems(kind: BatchHierarchyKind, entries: AnalyzedTask[]): BatchSubItem[] {
  const subItems: BatchSubItem[] = [];

  for (const entry of entries) {
    const { task, movie } = entry;
    if (
      task.files?.length &&
      task.files.every(
        (file) => file.tracking?.selected === false || file.tracking?.state === 'skipped',
      )
    )
      continue;
    const childFiles =
      kind === 'collection' || kind === 'movie'
        ? (task.files?.filter(
            (f) =>
              f.tracking?.selected !== false &&
              f.tracking?.state !== 'skipped' &&
              VIDEO_EXT_RE.test(f.name),
          ) ?? [])
        : kind === 'general'
          ? (task.files?.filter(
              (f) => f.tracking?.selected !== false && f.tracking?.state !== 'skipped',
            ) ?? [])
          : [];

    // Multi-file collection pack or multi-file general folder expansion
    if (
      childFiles.length > 0 &&
      ((task.files?.length ?? 0) >= 2 || childFiles.some((file) => file.tracking != null))
    ) {
      for (let idx = 0; idx < childFiles.length; idx++) {
        const file = childFiles[idx]!;
        const fileTask = acquisitionFileToTask(task, file);
        const baseFile = baseNameOf(file.name);
        if (kind === 'collection') {
          const parsedPart = parseMovieFromName(baseFile);
          const label = parsedPart.displayLabel || baseFile;
          subItems.push({
            key: fileTask.file_key!,
            label,
            sublabel: baseFile !== label ? baseFile : null,
            task: fileTask,
            size: fileTask.size,
            fileName: file.name,
            progressKnown: fileTask.file_progress_known,
            year: parsedPart.year,
            partNumber: parsedPart.partNumber,
            isPackFile: true,
          });
        } else {
          subItems.push({
            key: fileTask.file_key!,
            label: baseFile,
            sublabel: file.name !== baseFile ? file.name : null,
            task: fileTask,
            size: fileTask.size,
            fileName: file.name,
            progressKnown: fileTask.file_progress_known,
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
