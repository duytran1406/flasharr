/**
 * Smart Search result helpers: source classification, ranking, per-season /
 * per-episode release summaries, normalisation into the UI result model,
 * badges, and the extra download-request fields for torrent/debrid picks.
 *
 * Inputs come straight from /api/search/smart (backend SmartSearchResponse,
 * SeasonGroup, TorrentPackage, SmartSearchResult) and may use snake_case or
 * camelCase keys, so they are typed loosely.
 */

import type { PackFileDto } from '$lib/api/generated/PackFileDto';
import type { ReleaseVerdictDto } from '$lib/api/generated/ReleaseVerdictDto';
import type { SearchRowDto } from '$lib/api/generated/SearchRowDto';
import type { TargetDto } from '$lib/api/generated/TargetDto';
import {
  extractStructuredTags,
  formatDebridBadgeCode,
  isOpaquePluginUuid,
  normalizeDebridProviderName,
  parseDebridStreamMeta,
  type DebridCacheState,
  type DebridProviderName,
} from '$lib/components/debrid/debridStreamParser';
import { humanizeQualityRung, humanizeTraitLabel } from './verdictHelpers';

// ============================================================================
// Types
// ============================================================================

/** One release as returned by the backend (SmartSearchResult + optional extras). */
export interface RawSearchResult {
  coverage?: SearchRowDto['coverage'];
  name?: string;
  raw_title?: string;
  url?: string;
  size?: number;
  score?: number;
  total_score?: number;
  quality?: string;
  quality_name?: string;
  resolution?: string;
  match_type?: string;
  result_source?: string;
  provider?: string;
  provider_id?: string;
  indexer?: string;
  seeders?: number;
  leechers?: number;
  info_hash?: string;
  download_ref?: string;
  origin_provider?: string;
  origin_indexer?: string;
  cached?: boolean;
  availability?: Availability;
  file_idx?: number;
  sources?: unknown;
  behavior_hints?: { filename?: string; [key: string]: unknown };
  inspection_score?: number;
  vietsub?: boolean;
  vietdub?: boolean;
  hdr?: boolean;
  dolby_vision?: boolean;
  /** DebridUI-parsed provider display name (`TorBox`, `Real-Debrid`, `AllDebrid`, etc.). */
  debrid_provider?: DebridProviderName | null;
  /** Compact Debrid badge code (`TB+`, `RD+`, `AD+`, `TB`, `RD`, etc.). */
  debrid_badge?: string | null;
  /** Debrid cache state (`instant` | `download` | `unknown`). */
  debrid_cache_state?: DebridCacheState;
  /** Extracted tracker/indexer from Stremio stream metadata (`1337x`, `TorrentGalaxy`, `Nyaa`). */
  extracted_indexer?: string | null;
  /** Structured quality/HDR/codec/audio/Vietnamese tags. */
  quality_tags?: string[];
  /** Set on synthetic entries built from a multi-episode package. */
  packageSelection?: boolean;
  coveredEpisodes?: number[];
  /** Verified inner media files returned by a Debrid pack manifest. */
  packFiles?: PackFileDto[];
  /** The clicked action, independent of the lead candidate's coverage. */
  _grabTarget?: Exclude<TargetDto, { kind: 'movie' }>;
  resultSource?: string;
  providerId?: string;
  inspectionScore?: number;
  matchType?: string;
  totalScore?: number;
  qualityName?: string;
  downloadRef?: string;
  originProvider?: string;
  originIndexer?: string;
  infoHash?: string;
  fileIdx?: number;
  behaviorHints?: { filename?: string; [key: string]: unknown };
  dolbyVision?: boolean;
  verdict?: ReleaseVerdictDto | null;
  delivery_kind?: 'torrent' | 'debrid_cached' | 'hosted_file' | 'direct_stream' | 'hls_stream';
  [key: string]: unknown;
}

export interface SmartSearchAddonDiagnosticLike {
  id?: string;
  name?: string;
  health?: string;
  resultCount?: number;
  result_count?: number;
  elapsedMs?: number;
  elapsed_ms?: number;
  failureClass?: string;
  failure_class?: string;
}

export interface SmartSearchSourceStatusLike {
  state?: string;
  message?: string;
  telemetry?: {
    byHealth?: Record<string, number>;
    by_health?: Record<string, number>;
    byFailureClass?: Record<string, number>;
    by_failure_class?: Record<string, number>;
    truncated?: boolean;
  };
  addons?: SmartSearchAddonDiagnosticLike[];
}

export interface SmartSearchPackageLike {
  coveredEpisodes?: number[];
  covered_episodes?: number[];
  episodeFiles?: Record<number, RawSearchResult | undefined>;
  episode_files?: Record<number, RawSearchResult | undefined>;
  fileIndices?: Record<number, number | undefined>;
  file_indices?: Record<number, number | undefined>;
  packFiles?: PackFileDto[];
  result?: RawSearchResult;
}

export interface SmartSearchEpisodeGroupLike {
  episode_number?: number | 'PACKS';
  episodeNumber?: number;
  name?: string;
  overview?: string;
  still_path?: string | null;
  air_date?: string | null;
  files?: RawSearchResult[];
}

export interface SmartSearchSeasonLike {
  season: number;
  episode_count?: number;
  episode_numbers?: number[];
  episode_metadata_known?: boolean;
  aired_episode_count?: number;
  packages?: SmartSearchPackageLike[];
  seasonPackages?: SmartSearchPackageLike[];
  episodes_grouped?: SmartSearchEpisodeGroupLike[];
  episodesGrouped?: SmartSearchEpisodeGroupLike[];
}

export interface SmartSearchResponseLike {
  seasons?: SmartSearchSeasonLike[];
  groups?: Array<{ files?: RawSearchResult[] }>;
  total_found?: number;
  totalFound?: number;
  seasonPlan?: unknown;
  season_plan?: unknown;
  sources?: Record<string, number | SmartSearchSourceStatusLike | undefined>;
}

export type Availability = 'cached' | 'partially_cached' | 'unknown' | (string & {});

/** `fshare` | `torrent` | `debrid` | other provider ids. */
export type ResultSource = 'fshare' | 'torrent' | 'debrid' | 'stream' | (string & {});

/** Source tab filter: `all`, `best` or a ResultSource. */
export type SourceFilter = 'all' | 'best' | ResultSource;
export type ReleaseSort = 'recommended' | 'size-asc' | 'size-desc' | 'seeders' | 'profile';

export interface ReleaseSummary {
  /** humanised match type ("Exact", "Alias", ...) or Debrid/indexer provenance */
  fit: string;
  quality: string;
  /** "⚡ TB+ Instant" | "Cached" | "Partial" | "<n> seeders" | "Unknown" */
  health: string;
  size: string;
}

export interface EpisodeReleaseRow extends ReleaseSummary {
  /** `SxxEyy` */
  key: string;
  title: string;
  releaseCount: number;
  downloaded: boolean;
  /** no release and not downloaded */
  missing: boolean;
}

/** UI model of a release (what result cards and download actions consume). */
export interface NormalizedSearchResult {
  providerId: ResultSource;
  source: ResultSource;
  kind: 'movie' | 'episode' | (string & {});
  name: string;
  quality?: string;
  resolution?: string;
  size?: number;
  score?: number;
  downloadRef?: string;
  /** omitted for torrent/debrid results that have a download_ref */
  url?: string;
  provider?: string;
  acquisition?: { method: 'reference' | 'url'; value: string };
  seeders?: number;
  leechers?: number;
  indexer?: string;
  infoHash?: string;
  fileIdx?: number;
  sources?: unknown;
  behaviorHints?: { filename?: string; [key: string]: unknown };
  cached?: boolean;
  availability?: Availability;
  vietsub: boolean;
  vietdub: boolean;
  hdr: boolean;
  dolbyVision: boolean;
  debridProvider?: DebridProviderName | null;
  debridBadge?: string | null;
  debridCacheState?: DebridCacheState;
  qualityTags?: string[];
}

/** Download-request fields for torrent/debrid picks (merged into AddDownloadRequest). */
export interface AcquisitionFields {
  source?: 'debrid' | 'torrent';
  provider?: 'torbox' | 'flasharr';
  seeders?: number;
  leechers?: number;
  info_hash?: string;
  file_idx?: number;
  source_filename?: string;
  download_ref?: string;
  origin_provider?: string;
  origin_indexer?: string;
  /** debrid only */
  strategy?: 'torbox_http' | 'native_bt';
}

export interface ResultBadge {
  text: string;
  variant: 'source' | 'success' | 'warning' | 'default' | 'quality' | 'language' | 'hdr' | 'dv';
  color?: string;
  noDot?: boolean;
}

// ============================================================================
// Source
// ============================================================================

const KNOWN_DEBRID_SLUGS = new Set([
  'real-debrid',
  'real_debrid',
  'realdebrid',
  'alldebrid',
  'all-debrid',
  'all_debrid',
  'premiumize',
  'debrid-link',
  'debrid_link',
  'debridlink',
  'easydebrid',
  'offcloud',
  'stremthru',
]);

/**
 * Source id of a raw result. TorBox / multi-debrid results count as `debrid`
 * when instant-cached, otherwise as `torrent`.
 */
export function resultSource(result: RawSearchResult): ResultSource {
  if (result.delivery_kind === 'hls_stream' || result.delivery_kind === 'direct_stream') {
    return 'stream';
  }
  const source =
    result.result_source ??
    result.resultSource ??
    result.provider_id ??
    result.providerId ??
    result.provider ??
    'unknown';
  const lower = String(source).trim().toLowerCase();
  if (lower === 'debrid' || lower === 'cached_debrid') return 'debrid';
  if (lower === 'torbox') return result.cached === true ? 'debrid' : 'torrent';
  if (KNOWN_DEBRID_SLUGS.has(lower)) {
    return result.cached === false ? 'torrent' : 'debrid';
  }
  if (
    lower === 'fshare' ||
    lower === 'fshare_vip' ||
    lower.startsWith('fshare-') ||
    lower.startsWith('fshare_')
  ) {
    return 'fshare';
  }
  if (result.debrid_cache_state === 'instant') return 'debrid';
  if (typeof result.raw_title === 'string' || typeof result.name === 'string') {
    const parsed = parseDebridStreamMeta(result.raw_title ?? result.name ?? '');
    if (parsed.debridCacheState === 'instant') return 'debrid';
  }
  if (lower === 'stream' || lower === 'hls_stream' || lower === 'direct_stream') return 'stream';
  if (lower === 'torrent' || lower === 'native_torrent' || lower === 'stremio') return 'torrent';
  return source;
}

export function matchesSourceFilter(result: RawSearchResult, filter: SourceFilter): boolean {
  return filter === 'all' || filter === 'best' || resultSource(result) === filter;
}

/** True only when a release is a torrent season pack or debrid torrent pack ID. */
export function isSeasonPackSource(result: RawSearchResult): boolean {
  const src = resultSource(result);
  return src === 'torrent' || src === 'debrid';
}

/** Every release of a response: season packages + episode files, or quality-group files. */
export function collectResultFiles(
  response: SmartSearchResponseLike | null | undefined,
): RawSearchResult[] {
  const files = [
    ...(response?.seasons ?? []).flatMap((season) => [
      ...(season.packages ?? season.seasonPackages ?? []).flatMap((pkg) =>
        pkg.result ? [pkg.result] : [],
      ),
      ...(season.episodes_grouped ?? season.episodesGrouped ?? []).flatMap(
        (group) => group.files ?? [],
      ),
    ]),
    ...(response?.groups ?? []).flatMap((group) => group.files ?? []),
  ];
  const seen = new Set<string>();
  return files.filter((file) => {
    const key =
      file.download_ref ?? file.downloadRef ?? file.info_hash ?? file.infoHash ?? file.url;
    if (!key) return true;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/** True when the response has any result, release or season plan. */
export function hasSmartSearchResults(
  response: SmartSearchResponseLike | null | undefined,
): boolean {
  return (
    Number(response?.total_found ?? response?.totalFound ?? 0) > 0 ||
    collectResultFiles(response).length > 0 ||
    !!(response?.seasonPlan ?? response?.season_plan)
  );
}

// ============================================================================
// Ranking
// ============================================================================

function firstNumber(
  record: Record<string, unknown> | null | undefined,
  ...keys: string[]
): number | null {
  const value = keys
    .map((key) => record?.[key])
    .find((v) => typeof v === 'number' && Number.isFinite(v));
  return typeof value === 'number' ? value : null;
}

/** Descending compare with nulls last. */
function compareNullableDesc(a: number | null, b: number | null): number {
  if (a === null && b === null) return 0;
  if (a === null) return 1;
  if (b === null) return -1;
  return b - a;
}

function matchTypeRank(result: RawSearchResult): number {
  switch (result?.match_type ?? result?.matchType) {
    case 'alias':
      return 0;
    case 'exact':
      return 1;
    case 'fuzzy':
    case 'keyword_overlap':
    case 'tv_match':
      return 2;
    default:
      return 3;
  }
}

/**
 * Stable ranking: inspection score ↓, instant-cached Debrid boost, match type,
 * seeders ↓, total score ↓, score ↓, original order.
 */
export function rankReleases<T extends RawSearchResult>(
  files: T[], sort: ReleaseSort = 'recommended',
): T[] {
  const ranked = files
    .map((file, index) => ({ file, index }))
    .sort((a, b) => {
      const aAccepted = a.file.verdict ? (a.file.verdict.accepted ? 1 : -1) : 0;
      const bAccepted = b.file.verdict ? (b.file.verdict.accepted ? 1 : -1) : 0;
      if (aAccepted !== bAccepted) return bAccepted - aAccepted;
      const inspection =
        (firstNumber(b.file, 'inspection_score', 'inspectionScore') ?? 0) -
        (firstNumber(a.file, 'inspection_score', 'inspectionScore') ?? 0);
      if (inspection) return inspection;
      const aInstant =
        a.file.cached === true ||
        a.file.availability === 'cached' ||
        a.file.debrid_cache_state === 'instant'
          ? 1
          : 0;
      const bInstant =
        b.file.cached === true ||
        b.file.availability === 'cached' ||
        b.file.debrid_cache_state === 'instant'
          ? 1
          : 0;
      if (bInstant !== aInstant) return bInstant - aInstant;
      const match = matchTypeRank(a.file) - matchTypeRank(b.file);
      if (match) return match;
      const seeders = (firstNumber(b.file, 'seeders') ?? 0) - (firstNumber(a.file, 'seeders') ?? 0);
      if (seeders) return seeders;
      const total = compareNullableDesc(
        firstNumber(a.file, 'total_score', 'totalScore'),
        firstNumber(b.file, 'total_score', 'totalScore'),
      );
      return (
        total ||
        compareNullableDesc(firstNumber(a.file, 'score'), firstNumber(b.file, 'score')) ||
        a.index - b.index
      );
    })
    .map(({ file }) => file);

  if (sort === 'recommended') return ranked;
  // Stable ties retain the recommended order. Unknown values always come last.
  return ranked.map((file) => ({
    file, value: sort === 'profile' ? firstNumber(file.verdict, 'total_score')
      : sort === 'seeders' ? firstNumber(file, 'seeders') : releaseSize(file),
  })).sort(({ value: a }, { value: b }) =>
    sort === 'size-asc' && a !== null && b !== null ? a - b : compareNullableDesc(a, b),
  ).map(({ file }) => file);
}

function releaseSize(file: RawSearchResult): number | null {
  return [file.size, file.size_bytes].find(
    (size): size is number => typeof size === 'number' && Number.isFinite(size) && size > 0,
  ) ?? null;
}

export const releaseTagLabels = [
  'VIE.DUB', 'VIE.SUB', 'VIE', 'MULTI', '4K', '1440p', '1080p', '720p', '480p',
  'DV', 'HDR10+', 'HDR', 'IMAX', 'REMUX', 'BluRay', 'WEB-DL', 'WEBRip',
  'HEVC', 'AV1', 'Atmos', 'TrueHD', 'DTS-HD', 'DDP',
] as const;
export type ReleaseTag = typeof releaseTagLabels[number];

export function releaseTags(file: RawSearchResult, titleTags = extractStructuredTags(file.raw_title ?? file.name ?? '').map(({ label }) => label)): Set<ReleaseTag> {
  const manifestFile = file.coverage?.kind === 'season_pack' && file.packageSelection === false;
  const labels = new Set([
    ...titleTags,
    ...(file.quality_tags ?? []).map(humanizeTraitLabel),
    ...(!manifestFile ? (file.verdict?.matched_traits ?? []).map(({ label }) => humanizeTraitLabel(label)) : []),
    ...extractStructuredTags(file.resolution ?? file.quality_name ?? file.quality ?? '').map(({ label }) => label),
  ].map((tag) => tag.toLowerCase()));
  if (file.vietsub || labels.has('vietsub')) labels.add('vie.sub');
  if (file.vietdub || labels.has('vietdub')) labels.add('vie.dub');
  if (file.dolby_vision || labels.has('dolby vision')) labels.add('dv');
  if (file.hdr && !labels.has('hdr10+')) labels.add('hdr');
  return new Set(releaseTagLabels.filter((tag) => labels.has(tag.toLowerCase())));
}

export function matchesReleaseTags(file: RawSearchResult, tags: readonly ReleaseTag[]): boolean {
  if (!tags.length) return true;
  const available = releaseTags(file);
  return tags.every((tag) => available.has(tag));
}

// ============================================================================
// Summaries
// ============================================================================

function humanizeLabel(value: unknown): string {
  if (typeof value !== 'string' || !value.trim()) return 'Unknown';
  const text = value.trim().replaceAll('_', ' ');
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function cleanOriginText(raw?: string | null): string | null {
  if (!raw) return null;
  const parts = raw
    .split(',')
    .map((part) => part.trim())
    .filter((part) => part.length > 0 && !isOpaquePluginUuid(part));
  return parts.length > 0 ? parts.join(', ') : null;
}

/** Fit / quality / health / size of the best release (null → all "Unknown"). */
export function releaseSummary(result: RawSearchResult | null): ReleaseSummary {
  if (!result) {
    return {
      fit: 'Unknown',
      quality: 'Unknown',
      health: 'Unknown',
      size: 'Size unavailable',
    };
  }

  const parsed = parseDebridStreamMeta(
    result.raw_title ?? result.name ?? '',
    String(result.origin_provider ?? result.provider ?? result.origin_indexer ?? ''),
  );

  const isInstant =
    result.availability === 'cached' ||
    result.cached === true ||
    result.debrid_cache_state === 'instant' ||
    parsed.debridCacheState === 'instant';

  const isCloudDownload =
    !isInstant &&
    (result.debrid_cache_state === 'download' || parsed.debridCacheState === 'download');

  const resolvedProvider =
    result.debrid_provider ??
    normalizeDebridProviderName(
      result.origin_provider ?? result.originProvider ?? result.provider,
    ) ??
    parsed.debridProvider ??
    (isInstant ? 'TorBox' : null);

  const badgeCode =
    result.debrid_badge ??
    formatDebridBadgeCode(
      resolvedProvider,
      isInstant ? 'instant' : isCloudDownload ? 'download' : 'unknown',
    );

  const effectiveSeeders =
    typeof result.seeders === 'number' ? result.seeders : parsed.extractedSeeders;

  const isStream = resultSource(result) === 'stream';
  const isFshare = resultSource(result) === 'fshare';
  const health = isStream
    ? result.delivery_kind === 'hls_stream'
      ? 'HLS → MKV'
      : 'Direct HTTP'
    : isInstant
    ? badgeCode
      ? `⚡ ${badgeCode} Instant`
      : '⚡ Instant'
    : isFshare
      ? '⚡ VIP Direct'
      : isCloudDownload
        ? `☁️ ${badgeCode ?? 'Debrid'} Cloud`
        : result.availability === 'partially_cached'
          ? 'Partial'
          : typeof effectiveSeeders === 'number'
            ? `${effectiveSeeders} seeders`
            : 'Unknown';

  const effectiveSize =
    releaseSize(result) ?? parsed.extractedSizeBytes ?? 0;
  const size = effectiveSize > 0 ? formatResultSize(effectiveSize) : 'Size unavailable';

  const rawMatchType = result.match_type ?? result.matchType;
  const indexerLabel =
    result.extracted_indexer ??
    parsed.extractedIndexer ??
    cleanOriginText(result.origin_indexer ?? result.originIndexer ?? result.indexer);

  const fit =
    typeof rawMatchType === 'string' && rawMatchType.trim()
      ? humanizeLabel(rawMatchType)
      : badgeCode && indexerLabel
        ? `${badgeCode} · ${indexerLabel}`
        : badgeCode
          ? badgeCode
          : indexerLabel
            ? indexerLabel
            : 'Direct';

  const baseQuality =
    result.quality_name ??
    result.qualityName ??
    result.quality ??
    result.resolution ??
    parsed.structuredTags.find((tag) => tag.category === 'resolution')?.label;

  const extraTags = [...releaseTags(result, parsed.qualityTags)]
    .filter((tag) => ['DV', 'HDR10+', 'HDR', 'REMUX', 'Atmos', 'VIE.DUB', 'VIE.SUB'].includes(tag))
    .filter(
      (tag) =>
        typeof baseQuality !== 'string' || !baseQuality.toLowerCase().includes(tag.toLowerCase()),
    )
    .slice(0, 2);

  const humanizedBase =
    typeof baseQuality === 'string' && baseQuality.trim() ? humanizeQualityRung(baseQuality) : '';
  const qualityText = humanizedBase ? humanizeLabel(humanizedBase) : 'Unknown';
  const quality =
    extraTags.length > 0 && qualityText !== 'Unknown'
      ? `${qualityText} · ${extraTags.join(' · ')}`
      : extraTags.length > 0
        ? extraTags.join(' · ')
        : qualityText;

  return {
    fit,
    quality,
    health,
    size,
  };
}

/**
 * Releases from a season's torrent packages that pass `filter`.
 * With `episode`: only packages covering it, resolved to the per-episode file
 * (or the package result with that file index). Without: keep the whole
 * package even if only one episode has been identified so far.
 */
export function seasonPackageReleases(
  season: SmartSearchSeasonLike | null | undefined,
  filter: SourceFilter,
  episode?: number,
): RawSearchResult[] {
  if (!season) return [];
  return (season.packages ?? [])
    .map((pkg): RawSearchResult | null => {
      if (!pkg.result) return null;
      if (episode === undefined && !isSeasonPackSource(pkg.result)) return null;
      const covered: number[] = pkg.coveredEpisodes ?? pkg.covered_episodes ?? [];
      const episodeFiles = pkg.episodeFiles ?? pkg.episode_files ?? {};
      const fileIndices = pkg.fileIndices ?? pkg.file_indices ?? {};
      if (episode !== undefined && !covered.includes(episode)) return null;
      if (episode !== undefined && episodeFiles[episode]) return episodeFiles[episode];
      return {
        ...(pkg.result ?? {}),
        packageSelection: episode === undefined,
        _grabTarget: episode === undefined ? { kind: 'season', season: season.season } : undefined,
        coveredEpisodes: covered,
        ...(pkg.packFiles?.length || pkg.result?.packFiles?.length
          ? { packFiles: pkg.packFiles ?? pkg.result?.packFiles }
          : {}),
        ...(episode !== undefined && fileIndices[episode] !== undefined
          ? { file_idx: fileIndices[episode] }
          : {}),
      };
    })
    .filter(
      (release: RawSearchResult | null): release is RawSearchResult =>
        release !== null && matchesSourceFilter(release, filter),
    );
}

/** Display-only projection: keep canonical episode order and full pack manifests. */
export function seasonReleaseView(
  season: SmartSearchSeasonLike,
  source: SourceFilter,
  tags: readonly ReleaseTag[] = [],
  sort: ReleaseSort = 'recommended',
  targetEpisode: number | null = null,
) {
  const matches = (file: RawSearchResult) => matchesReleaseTags(file, tags);
  const packages = targetEpisode === null
    ? rankReleases(seasonPackageReleases(season, source).filter(matches), sort)
    : [];
  const episodes = (season.episodes_grouped ?? []).flatMap((ep) => {
    const number = ep.episode_number ?? ep.episodeNumber;
    if (number === 0 || (targetEpisode !== null && number !== targetEpisode)) return [];
    const files = (ep.files ?? []).filter((file) => matchesSourceFilter(file, source));
    if (targetEpisode === null && typeof number === 'number') {
      files.push(...seasonPackageReleases(season, source, number));
    }
    const releases = rankReleases(files.filter(matches), sort);
    return !tags.length || releases.length ? [{ ep, releases }] : [];
  });
  return { season, packages, episodes };
}

/** False for whole-package selections. */
export function isSingleFileRelease(release: RawSearchResult | null | undefined): boolean {
  return release?.packageSelection !== true;
}

/** Summarize the first visible release without changing the selected order. */
export function episodeReleaseRow(
  seasonNumber: number,
  episodeGroup: SmartSearchEpisodeGroupLike,
  releases: RawSearchResult[],
  isDownloaded: boolean,
): EpisodeReleaseRow {
  const episodeNumber = Number(episodeGroup.episode_number ?? episodeGroup.episodeNumber ?? 0);
  const key = `S${String(seasonNumber).padStart(2, '0')}E${String(episodeNumber).padStart(2, '0')}`;
  const summary = releaseSummary(releases[0] ?? null);
  return {
    key,
    title: episodeGroup.name || `Episode ${episodeNumber}`,
    releaseCount: releases.length,
    ...summary,
    downloaded: isDownloaded,
    missing: !releases.some((file) => file.verdict?.accepted !== false) && !isDownloaded,
  };
}

// ============================================================================
// Normalisation + download fields
// ============================================================================

const HDR_TAG = /\.hdr[. [\-_]/i;
const DV_TAG = /\.dv[. [\-_]/i;

/** Convert a raw release into the UI result model (flags inferred from the name when absent). */
export function normalizeSearchResult(
  raw: RawSearchResult,
  kind: NormalizedSearchResult['kind'] = 'movie',
): NormalizedSearchResult {
  const source = resultSource(raw);
  const rawInputTitle = raw.raw_title ?? raw.name ?? '';
  const parsed = parseDebridStreamMeta(
    rawInputTitle,
    String(raw.origin_provider ?? raw.provider ?? raw.origin_indexer ?? ''),
  );
  const name = parsed.cleanTitle || raw.name || '';
  const lower = rawInputTitle.toLowerCase();
  const downloadRef = raw.download_ref ?? raw.downloadRef;
  const isCached =
    raw.cached === true ||
    raw.availability === 'cached' ||
    raw.debrid_cache_state === 'instant' ||
    parsed.debridCacheState === 'instant';
  const debridProvider =
    raw.debrid_provider ??
    normalizeDebridProviderName(raw.origin_provider ?? raw.originProvider ?? raw.provider) ??
    parsed.debridProvider ??
    (source === 'debrid' ? 'TorBox' : null);
  const debridCacheState: DebridCacheState = isCached
    ? 'instant'
    : (raw.debrid_cache_state ?? parsed.debridCacheState);
  const debridBadge = raw.debrid_badge ?? formatDebridBadgeCode(debridProvider, debridCacheState);

  return {
    providerId: source,
    source,
    kind,
    name,
    quality: raw.quality ?? parsed.structuredTags.find((t) => t.category === 'resolution')?.label,
    resolution: raw.resolution,
    size: raw.size ?? parsed.extractedSizeBytes ?? undefined,
    score: raw.score,
    downloadRef,
    url: (source === 'torrent' || source === 'debrid') && downloadRef ? undefined : raw.url,
    provider:
      source === 'debrid'
        ? (raw.origin_provider ??
          raw.originProvider ??
          raw.provider ??
          (debridProvider ? debridProvider.toLowerCase() : 'torbox'))
        : source === 'torrent'
          ? (raw.provider ?? 'flasharr')
          : raw.provider,
    acquisition: downloadRef
      ? { method: 'reference', value: downloadRef }
      : raw.url
        ? { method: 'url', value: raw.url }
        : undefined,
    seeders: raw.seeders ?? parsed.extractedSeeders ?? undefined,
    leechers: raw.leechers,
    indexer:
      raw.origin_indexer ??
      raw.originIndexer ??
      raw.indexer ??
      parsed.extractedIndexer ??
      undefined,
    infoHash: raw.info_hash ?? raw.infoHash,
    fileIdx: raw.file_idx ?? raw.fileIdx,
    sources: raw.sources,
    behaviorHints: raw.behavior_hints ?? raw.behaviorHints,
    cached: isCached ? true : raw.cached,
    availability: raw.availability ?? (isCached ? 'cached' : undefined),
    vietsub: raw.vietsub ?? parsed.qualityTags.includes('VietSub'),
    vietdub: raw.vietdub ?? parsed.qualityTags.includes('VietDub'),
    hdr:
      raw.hdr ??
      (parsed.qualityTags.includes('HDR') ||
        parsed.qualityTags.includes('HDR10+') ||
        lower.includes('.hdr.') ||
        lower.includes('[hdr]') ||
        HDR_TAG.test(rawInputTitle)),
    dolbyVision:
      raw.dolby_vision ??
      raw.dolbyVision ??
      (parsed.qualityTags.includes('DV') ||
        lower.includes('.dv.') ||
        lower.includes('[dv]') ||
        DV_TAG.test(rawInputTitle)),
    debridProvider,
    debridBadge,
    debridCacheState,
    qualityTags: raw.quality_tags ?? parsed.qualityTags,
  };
}

/** Cached debrid items download over HTTP from TorBox; others go through the native BT engine. */
export function debridStrategy(result: NormalizedSearchResult): 'torbox_http' | 'native_bt' {
  return result.availability === 'cached' ? 'torbox_http' : 'native_bt';
}

/** Extra AddDownloadRequest fields for torrent/debrid results ({} for Fshare). */
export function acquisitionFields(result: NormalizedSearchResult): AcquisitionFields {
  if (result.source === 'debrid') {
    return {
      source: 'debrid',
      provider: 'torbox',
      seeders: result.seeders,
      leechers: result.leechers,
      info_hash: result.infoHash,
      file_idx: result.fileIdx,
      source_filename: result.behaviorHints?.filename ?? result.name,
      download_ref: result.downloadRef,
      origin_provider: result.provider,
      origin_indexer: result.indexer,
      strategy: debridStrategy(result),
    };
  }
  if (result.source === 'torrent') {
    return {
      source: 'torrent',
      provider: 'flasharr',
      seeders: result.seeders,
      leechers: result.leechers,
      info_hash: result.infoHash,
      file_idx: result.fileIdx,
      source_filename: result.behaviorHints?.filename ?? result.name,
      download_ref: result.downloadRef,
    };
  }
  return {};
}

/** URL to send with the download request (none when a download_ref is used). */
export function downloadUrl(result: NormalizedSearchResult): string | undefined {
  return result.downloadRef ? undefined : result.url;
}

function sourceBadge(result: NormalizedSearchResult): ResultBadge {
  if (result.source === 'debrid') {
    const label = result.debridProvider ? result.debridProvider.toUpperCase() : 'TORBOX';
    return { text: label, variant: 'source' };
  }
  if (result.source === 'torrent') return { text: 'TORRENT', variant: 'source' };
  return { text: 'FSHARE', variant: 'source' };
}

/** One-line provenance, e.g. "TB+ · cached · indexer" or "torrent · 12 seed · 3 leech". */
export function resultSourceMeta(result: NormalizedSearchResult): string {
  if (result.source === 'debrid') {
    const providerLabel = (result.debridProvider ?? 'TorBox').toLowerCase();
    const parts = [result.debridBadge ?? providerLabel];
    if (result.cached) parts.push('instant');
    if (result.provider && result.provider.toLowerCase() !== providerLabel) {
      parts.push(result.provider);
    }
    if (result.indexer) parts.push(result.indexer);
    return parts.join(' · ');
  }
  if (result.source === 'torrent') {
    const parts = [result.provider === 'stremio' ? 'Stremio' : 'torrent'];
    if (result.debridBadge) parts.push(`${result.debridBadge} cloud`);
    if (result.seeders != null) parts.push(`${result.seeders} seed`);
    if (result.leechers != null) parts.push(`${result.leechers} leech`);
    if (result.indexer) parts.push(result.indexer);
    return parts.join(' · ');
  }
  const parts = ['fshare'];
  if (result.provider && result.provider !== 'fshare') parts.push(result.provider);
  return parts.join(' · ');
}

/** Badge list for a result card (source, availability, seed/leech, language, HDR/DV, quality). */
export function resultBadges(result: NormalizedSearchResult): ResultBadge[] {
  const badges: ResultBadge[] = [sourceBadge(result)];
  if (result.availability === 'cached' || result.cached) {
    badges.push({
      text: result.debridBadge ? `⚡ ${result.debridBadge}` : 'CACHED',
      variant: 'success',
    });
  } else if (result.debridCacheState === 'download' && result.debridBadge) {
    badges.push({ text: `☁️ ${result.debridBadge}`, variant: 'default' });
  }
  if (result.availability === 'partially_cached')
    badges.push({ text: 'PARTIAL', variant: 'warning' });
  if (result.availability === 'unknown') badges.push({ text: 'UNKNOWN', variant: 'default' });
  if (result.source === 'torrent' || result.source === 'debrid') {
    badges.push({
      text: `Seed ${result.seeders ?? 0}`,
      variant: 'quality',
      color: (result.seeders ?? 0) > 0 ? 'var(--cui-secondary)' : 'var(--cui-danger)',
    });
    badges.push({
      text: `Leech ${result.leechers ?? 0}`,
      variant: 'source',
      color: 'var(--cui-gold)',
    });
  }
  if (result.vietdub) badges.push({ text: 'VIE', variant: 'language' });
  if (result.vietsub) badges.push({ text: 'SUB', variant: 'success' });
  if (result.hdr) badges.push({ text: 'HDR', variant: 'hdr', noDot: true });
  if (result.dolbyVision) badges.push({ text: 'DV', variant: 'dv', noDot: true });
  if (result.quality) badges.push({ text: result.quality, variant: 'quality' });
  return badges;
}

/** 1024-based size with up to 2 decimals, trailing zeros trimmed ("1.5 GB"). */
export function formatResultSize(bytes: number): string {
  if (!bytes) return '0 B';
  const k = 1024;
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + units[i];
}

export const sourceTabs = [
  ['all', 'All'],
  ['torrent', 'Torrent'],
  ['debrid', 'Debrid'],
  ['stream', 'Stream'],
  ['fshare', 'Fshare'],
] as const;

// ============================================================================
// DebridUI Stream Enrichment for SmartSearchResponseLike
// ============================================================================

/**
 * Enrich a RawSearchResult with DebridUI stream parsing (clean single-line filename
 * with compact Debrid badge prefix when present, extracted size/seeders/indexer,
 * and structured quality tags) while preserving `raw_title` for detail modals.
 */
export function enrichRawResultForDisplay(file: RawSearchResult): RawSearchResult {
  const originalTitle = file.raw_title ?? file.name ?? '';
  if (!originalTitle) return file;

  const meta = parseDebridStreamMeta(
    originalTitle,
    String(file.origin_provider ?? file.provider ?? file.origin_indexer ?? ''),
  );

  const isCached =
    file.cached === true ||
    file.availability === 'cached' ||
    file.debrid_cache_state === 'instant' ||
    meta.debridCacheState === 'instant';

  const debridProvider =
    file.debrid_provider ??
    normalizeDebridProviderName(file.origin_provider ?? file.originProvider ?? file.provider) ??
    meta.debridProvider ??
    (isCached && resultSource(file) === 'debrid' ? 'TorBox' : null);

  const cacheState: DebridCacheState = isCached
    ? 'instant'
    : (file.debrid_cache_state ?? meta.debridCacheState);

  const badge = file.debrid_badge ?? formatDebridBadgeCode(debridProvider, cacheState);
  const cleanTitle = meta.cleanTitle || file.name || originalTitle;
  const decoratedName =
    badge && !cleanTitle.startsWith(`[${badge}]`) ? `[${badge}] ${cleanTitle}` : cleanTitle;

  return {
    ...file,
    raw_title: originalTitle,
    name: decoratedName,
    size: releaseSize(file) ?? meta.extractedSizeBytes ?? undefined,
    seeders: file.seeders ?? meta.extractedSeeders ?? undefined,
    cached: isCached ? true : file.cached,
    availability: file.availability ?? (isCached ? 'cached' : undefined),
    debrid_provider: debridProvider,
    debrid_badge: badge,
    debrid_cache_state: cacheState,
    extracted_indexer: file.extracted_indexer ?? meta.extractedIndexer,
    quality_tags: file.quality_tags ?? meta.qualityTags,
  };
}

/** Apply `enrichRawResultForDisplay` across all movie groups and TV season/episode groups. */
export function enrichSmartSearchResponse(
  response: SmartSearchResponseLike,
): SmartSearchResponseLike {
  const groups = response.groups?.map((group) => ({
    ...group,
    files: group.files?.map(enrichRawResultForDisplay),
  }));

  const seasons = response.seasons?.map((season) => ({
    ...season,
    packages: season.packages?.map((pkg) => ({
      ...pkg,
      result: pkg.result ? enrichRawResultForDisplay(pkg.result) : pkg.result,
    })),
    seasonPackages: season.seasonPackages?.map((pkg) => ({
      ...pkg,
      result: pkg.result ? enrichRawResultForDisplay(pkg.result) : pkg.result,
    })),
    episodes_grouped: season.episodes_grouped?.map((ep) => ({
      ...ep,
      files: ep.files?.map(enrichRawResultForDisplay),
    })),
    episodesGrouped: season.episodesGrouped?.map((ep) => ({
      ...ep,
      files: ep.files?.map(enrichRawResultForDisplay),
    })),
  }));

  return {
    ...response,
    ...(groups ? { groups } : {}),
    ...(seasons ? { seasons } : {}),
  };
}

// ============================================================================
// v2 Search API Adapter (M9-10f)
// ============================================================================

export function adaptSearchRowToRaw(
  row: SearchRowDto,
  sourceLabels?: Record<string, string>,
): RawSearchResult {
  const candidateId = row.candidates[0];
  const tier = row.verdict?.source_tier ?? '';
  const hasFshareSource = row.sources.some((s) => {
    const lower = s.trim().toLowerCase();
    return lower === 'fshare' || lower.startsWith('fshare-') || lower.startsWith('fshare_');
  });

  const readableOrigins = row.sources
    .map((s) => {
      if (sourceLabels?.[s]) return sourceLabels[s];
      if (s.toLowerCase().startsWith('fshare')) return 'Fshare';
      return isOpaquePluginUuid(s) ? 'Tracker' : s;
    })
    .filter(Boolean);
  const originLabel = readableOrigins.length > 0 ? readableOrigins.join(', ') : undefined;

  const meta = parseDebridStreamMeta(row.name, originLabel);
  const isStream = row.delivery_kind === 'hls_stream' || row.delivery_kind === 'direct_stream';
  const isCachedDebrid =
    !isStream &&
    (row.cache.kind === 'cached' || tier === 'cached_debrid' || meta.debridCacheState === 'instant');

  const canonicalSource: ResultSource = isStream
    ? 'stream'
    : isCachedDebrid
      ? 'debrid'
      : tier === 'fshare_vip' || hasFshareSource
        ? 'fshare'
        : 'torrent';

  const debridProviderName: DebridProviderName | null =
    row.cache.kind === 'cached'
      ? (normalizeDebridProviderName(row.cache.provider) ?? meta.debridProvider ?? 'TorBox')
      : (meta.debridProvider ?? (canonicalSource === 'debrid' ? 'TorBox' : null));

  const debridCacheState: DebridCacheState = isCachedDebrid
    ? 'instant'
    : meta.debridCacheState === 'download'
      ? 'download'
      : row.cache.kind === 'not_cached' && debridProviderName !== null
        ? 'download'
        : 'unknown';

  const debridBadge = formatDebridBadgeCode(debridProviderName, debridCacheState);

  const providerSlug =
    canonicalSource === 'debrid'
      ? debridProviderName && debridProviderName !== 'TorBox' && debridProviderName !== 'Debrid'
        ? debridProviderName.toLowerCase()
        : 'torbox'
      : canonicalSource === 'fshare'
        ? 'fshare'
        : (originLabel ?? meta.extractedIndexer ?? 'torrent');

  const mergedIndexer =
    canonicalSource === 'fshare'
      ? undefined
      : originLabel &&
          meta.extractedIndexer &&
          !originLabel.toLowerCase().includes(meta.extractedIndexer.toLowerCase())
        ? `${originLabel} · ${meta.extractedIndexer}`
        : (originLabel ?? meta.extractedIndexer ?? undefined);

  const verdictQuality = row.verdict?.quality_rung ?? undefined;
  const metaResolution = meta.structuredTags.find((tag) => tag.category === 'resolution')?.label;
  const fallbackCoverage =
    row.coverage.kind === 'season_pack'
      ? `Season ${row.coverage.season} Pack`
      : row.coverage.kind === 'episodes'
        ? row.coverage.episodes.length === 1
          ? `S${String(row.coverage.season).padStart(2, '0')}E${String(row.coverage.episodes[0]).padStart(2, '0')}`
          : `S${String(row.coverage.season).padStart(2, '0')} (${row.coverage.episodes.length} ep)`
        : row.quality > 0
          ? `${row.quality}p`
          : metaResolution;
  const totalScore = row.verdict?.total_score ?? row.quality ?? 0;

  return {
    coverage: row.coverage,
    name: meta.cleanTitle || row.name,
    raw_title: row.name,
    url: undefined,
    size: row.size_bytes ?? meta.extractedSizeBytes ?? undefined,
    score: totalScore,
    total_score: totalScore,
    quality: verdictQuality ?? fallbackCoverage,
    quality_name: verdictQuality ?? fallbackCoverage,
    resolution: metaResolution,
    match_type: canonicalSource === 'fshare' ? 'exact' : undefined,
    result_source: canonicalSource,
    provider: providerSlug,
    provider_id: canonicalSource,
    indexer: mergedIndexer,
    seeders: isStream ? undefined : (row.seeders ?? meta.extractedSeeders ?? undefined),
    delivery_kind: row.delivery_kind,
    leechers: undefined,
    info_hash: undefined,
    download_ref: candidateId,
    origin_provider: canonicalSource === 'debrid' ? providerSlug : undefined,
    origin_indexer: canonicalSource === 'fshare' ? originLabel : mergedIndexer,
    cached: isCachedDebrid,
    availability: isCachedDebrid ? 'cached' : row.cache.kind,
    file_idx: undefined,
    sources: row.sources,
    behavior_hints: undefined,
    inspection_score: totalScore,
    vietsub: meta.qualityTags.includes('VietSub') ? true : undefined,
    vietdub: meta.qualityTags.includes('VietDub') ? true : undefined,
    hdr: meta.qualityTags.includes('HDR') || meta.qualityTags.includes('HDR10+') ? true : undefined,
    dolby_vision: meta.qualityTags.includes('DV') ? true : undefined,
    debrid_provider: debridProviderName,
    debrid_badge: debridBadge,
    debrid_cache_state: debridCacheState,
    extracted_indexer: meta.extractedIndexer,
    quality_tags: meta.qualityTags,
    packageSelection: undefined,
    packFiles: row.files?.length ? row.files : undefined,
    coveredEpisodes:
      row.coverage.kind === 'episodes'
        ? [...new Set(row.coverage.episodes.filter((n) => Number.isInteger(n) && n > 0))]
        : (row.coverage.kind === 'season_pack' || row.coverage.kind === 'multi_season') &&
            row.files?.length
          ? [
              ...new Set(
                row.files
                  .flatMap((f) => f.episodes ?? [])
                  .filter((n) => Number.isInteger(n) && n > 0),
              ),
            ].sort((a, b) => a - b)
          : undefined,
    verdict: row.verdict,
  };
}

/**
 * Group v2 SearchRowDto[] into the response shape consumed by SmartSearchResults,
 * tallying per-source counts (`fshare`, `torrent`, `debrid`) so source filter tabs
 * and provider modals classify every row accurately.
 */
export function groupSearchRowsToLegacyResponse(
  rows: SearchRowDto[],
  sourceLabels?: Record<string, string>,
  metadata: SmartSearchSeasonLike[] = [],
  mediaType?: 'movie' | 'tv',
  targetEpisode?: { season: number; episode: number } | null,
): {
  seasons: SmartSearchSeasonLike[];
  groups: Array<{ files: RawSearchResult[] }>;
  total_found: number;
  sources: Record<string, number>;
} {
  const files = rows.map((row) => adaptSearchRowToRaw(row, sourceLabels));
  const sources: Record<string, number> = {};
  if (mediaType === 'movie') {
    for (const file of files) {
      const src = resultSource(file);
      sources[src] = (sources[src] ?? 0) + 1;
    }
    return {
      seasons: [],
      groups: files.length ? [{ files }] : [],
      total_found: files.length,
      sources,
    };
  }
  const seasons = new Map<number, SmartSearchSeasonLike>();
  for (const known of metadata) {
    if (targetEpisode && known.season !== targetEpisode.season) continue;
    const filteredKnownEpisodes = (known.episodes_grouped ?? [])
      .filter((ep) => !targetEpisode || Number(ep.episode_number) === targetEpisode.episode)
      .map((ep) => ({ ...ep, files: [] }));
    seasons.set(known.season, {
      ...known,
      ...(targetEpisode
        ? {
            episode_count: undefined,
            episode_numbers: [targetEpisode.episode],
            episode_metadata_known: false,
          }
        : {
            episode_numbers:
              known.episode_numbers ??
              (known.episode_metadata_known
                ? (known.episodes_grouped ?? []).flatMap((ep) =>
                    typeof ep.episode_number === 'number' ? [ep.episode_number] : [],
                  )
                : undefined),
          }),
      packages: [],
      episodes_grouped: filteredKnownEpisodes,
    });
  }
  const ensure = (number: number) => {
    let season = seasons.get(number);
    if (!season) {
      season = { season: number, packages: [], episodes_grouped: [] };
      seasons.set(number, season);
    }
    return season;
  };
  const ungrouped: RawSearchResult[] = [];
  let keptCount = 0;
  files.forEach((file) => {
    const coverage = file.coverage!;
    if (targetEpisode) {
      const matchesTargetEpisode =
        coverage.kind === 'episodes' &&
        coverage.season === targetEpisode.season &&
        (file.coveredEpisodes ?? []).includes(targetEpisode.episode);
      if (!matchesTargetEpisode) return;
      const src = resultSource(file);
      sources[src] = (sources[src] ?? 0) + 1;
      keptCount += 1;
      const season = ensure(targetEpisode.season);
      let group = season.episodes_grouped!.find(
        (ep) => Number(ep.episode_number) === targetEpisode.episode,
      );
      if (!group) {
        group = {
          episode_number: targetEpisode.episode,
          name: `Episode ${targetEpisode.episode}`,
          files: [],
        };
        season.episodes_grouped!.push(group);
      }
      group.files!.push(file);
      return;
    }
    const src = resultSource(file);
    sources[src] = (sources[src] ?? 0) + 1;
    keptCount += 1;
    if (coverage.kind === 'episodes' && coverage.season > 0) {
      const season = ensure(coverage.season);
      for (const number of file.coveredEpisodes ?? []) {
        let group = season.episodes_grouped!.find((ep) => ep.episode_number === number);
        if (!group) {
          group = { episode_number: number, name: `Episode ${number}`, files: [] };
          season.episodes_grouped!.push(group);
        }
        group.files!.push(file);
      }
    } else if (coverage.kind === 'season_pack' || coverage.kind === 'multi_season') {
      const numbers = coverage.kind === 'season_pack' ? [coverage.season] : coverage.seasons;
      for (const number of new Set(numbers.filter((n) => Number.isInteger(n) && n > 0))) {
        const seasonFiles = (file.packFiles ?? [])
          .filter((pf) => pf.season === number || (pf.season == null && numbers.length === 1))
          .map((pf) => (pf.season == null ? { ...pf, season: number } : pf));
        const verifiedEpisodes = [
          ...new Set(
            seasonFiles
              .flatMap((pf) => pf.episodes ?? [])
              .filter((n) => Number.isInteger(n) && n > 0),
          ),
        ].sort((a, b) => a - b);
        const episodeFiles: Record<number, RawSearchResult> = {};
        const fileIndices: Record<number, number | undefined> = {};
        for (const pf of seasonFiles) {
          for (const epNum of pf.episodes ?? []) {
            if (!Number.isInteger(epNum) || epNum <= 0 || episodeFiles[epNum]) continue;
            fileIndices[epNum] = pf.file_id ?? undefined;
            episodeFiles[epNum] = {
              ...file,
              name: pf.name,
              raw_title: pf.name,
              // A manifest file can differ from the rest of the pack. Keep its acquisition and
              // verdict, but do not pass the pack filename's language/video tags down to it.
              quality_tags: undefined,
              vietsub: undefined,
              vietdub: undefined,
              hdr: undefined,
              dolby_vision: undefined,
              resolution: undefined,
              quality: undefined,
              quality_name: undefined,
              size: pf.size_bytes,
              file_idx: pf.file_id ?? undefined,
              packageSelection: false,
              coveredEpisodes: [epNum],
              packFiles: [pf],
            };
          }
        }
        if (isSeasonPackSource(file)) {
          // Only a verified Debrid manifest populates coveredEpisodes; unverified labels stay [].
          ensure(number).packages!.push({
            result: file,
            coveredEpisodes: verifiedEpisodes,
            episodeFiles,
            fileIndices,
            ...(seasonFiles.length ? { packFiles: seasonFiles } : {}),
          });
        } else if (verifiedEpisodes.length > 0) {
          const season = ensure(number);
          for (const epNum of verifiedEpisodes) {
            const epFile = episodeFiles[epNum];
            if (!epFile) continue;
            let group = season.episodes_grouped!.find((ep) => ep.episode_number === epNum);
            if (!group) {
              group = { episode_number: epNum, name: `Episode ${epNum}`, files: [] };
              season.episodes_grouped!.push(group);
            }
            group.files!.push(epFile);
          }
        } else {
          ungrouped.push(file);
        }
      }
    } else ungrouped.push(file);
  });
  for (const season of seasons.values())
    season.episodes_grouped!.sort((a, b) => Number(a.episode_number) - Number(b.episode_number));
  return {
    seasons: [...seasons.values()].sort((a, b) => a.season - b.season),
    groups: ungrouped.length ? [{ files: ungrouped }] : [],
    total_found: keptCount,
    sources,
  };
}

/** Union of explicit, profile-eligible episode coverage, never inferred from a pack label. */
export function seasonCoverage(
  season: SmartSearchSeasonLike,
  source: SourceFilter = 'all',
  downloaded = new Set<string>(),
) {
  const episodeGroups = (season.episodes_grouped ?? []).filter(
    (ep) => typeof ep.episode_number === 'number' && ep.episode_number > 0,
  );
  const expectedNumbers =
    season.episode_numbers ??
    (season.episode_count != null
      ? Array.from({ length: season.episode_count }, (_, i) => i + 1)
      : season.episode_metadata_known
        ? episodeGroups.map((ep) => Number(ep.episode_number))
        : null);
  const expected = expectedNumbers === null ? null : new Set(expectedNumbers);
  const covered = new Set<number>();
  const existing = new Set<number>();
  const providers = new Set<string>();
  for (const ep of episodeGroups) {
    const number = Number(ep.episode_number);
    if (expected && !expected.has(number)) continue;
    const key = `S${String(season.season).padStart(2, '0')}E${String(number).padStart(2, '0')}`;
    if (downloaded.has(key)) existing.add(number);
    for (const file of ep.files ?? [])
      if (file.verdict?.accepted !== false && matchesSourceFilter(file, source)) {
        covered.add(number);
        for (const id of Array.isArray(file.sources)
          ? file.sources
          : [file.provider ?? resultSource(file)])
          if (typeof id === 'string') providers.add(id);
      }
  }
  for (const pkg of season.packages ?? []) {
    if (
      !pkg.result ||
      pkg.result.verdict?.accepted === false ||
      !matchesSourceFilter(pkg.result, source)
    )
      continue;
    for (const number of pkg.coveredEpisodes ?? pkg.covered_episodes ?? [])
      if (Number.isInteger(number) && number > 0 && (!expected || expected.has(number)))
        covered.add(number);
  }
  const ready = new Set([...existing, ...covered]);
  const total = expected?.size ?? null;
  return {
    covered: covered.size,
    existing: existing.size,
    ready: ready.size,
    total,
    percent: total ? Math.min(100, Math.round((100 * ready.size) / total)) : null,
    missing: total === null ? null : Math.max(0, total - ready.size),
    sources: providers.size,
    unverifiedPacks: (season.packages ?? []).filter(
      (pkg) =>
        !(pkg.coveredEpisodes?.length || pkg.covered_episodes?.length) &&
        pkg.result &&
        matchesSourceFilter(pkg.result, source),
    ).length,
  };
}

export {
  classifyDeliveryTier,
  compactRejectionReason,
  humanizeQualityRung,
  humanizeRejectionReason,
  humanizeTraitLabel,
  summarizeVerdict,
  type DeliveryTierInfo,
  type DeliveryTierKind,
  type DeliveryTierTone,
  type ExplainedTrait,
  type VerdictKind,
  type VerdictSummary,
} from './verdictHelpers';
