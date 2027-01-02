/**
 * Smart Grab planning: turns Smart Search season groups into downloadable
 * episode sets (quick-grab scenarios, quality / release-group / filename
 * pattern sets with coverage + uncut detection).
 */
import type { CreateAcquisitionRequest } from '$lib/api/generated/CreateAcquisitionRequest';
import type { PackFileDto } from '$lib/api/generated/PackFileDto';
import {
  isSeasonPackSource,
  resultSource,
  type RawSearchResult,
  type SmartSearchPackageLike,
} from '$lib/components/smart-search/resultUtils';

// ============================================================================
// Types
// ============================================================================

/** One chosen file for one episode. */
export interface SmartGrabFile {
  seasonNum: number;
  epNum: number;
  file: RawSearchResult;
  /** Filled from the quick-grab pick because the set had no file for this episode. */
  isFallback?: boolean;
}

/** A grouping of episode files (by quality, release group or filename pattern). */
export interface SmartGrabSet {
  id: string;
  name: string;
  /** quality sets only */
  quality?: string;
  episodeCount: number;
  totalEpisodes: number;
  /** 0-100 */
  coverage: number;
  avgSize: number;
  missingEpisodes: number[];
  files: SmartGrabFile[];
  /** False when only discovered episodes are known. */
  coverageKnown?: boolean;
  /** pattern sets only */
  maxEpisodeNumber?: number;
  isUncut?: boolean;
  uncutReason?: string;
}

export type QuickGrabScenarioKind =
  'balanced' | 'same_source' | 'same_group' | 'same_quality' | 'best_quality' | 'highest_coverage';

export interface ScenarioFile extends SmartGrabFile {
  source: string;
  quality: QualityTier;
  group: string;
  /** inspection score / seeders / score */
  health: number;
}

export interface QuickGrabScenario {
  /** `<kind>-<index>` */
  id: string;
  kind: QuickGrabScenarioKind;
  name: string;
  files: ScenarioFile[];
  /** 0-100 against the available episode count */
  coverage: number;
  sourceCount: number;
  acquisitionCount: number;
  warnings: string[];
  missingEpisodes: number[];
  coverageKnown: boolean;
}

export type QualityTier = '4K' | '1080p' | '720p' | 'SD';

export interface SmartGrabOptions {
  /** Only plan this season. */
  targetSeason?: number | null;
  /** `SxxEyy` keys already downloaded. */
  existingDownloads?: Set<string>;
  /** Skip episodes in existingDownloads. */
  skipDownloaded?: boolean;
  tmdbSeasonEpisodeCounts?: Record<number, number>;
}

export interface SmartGrabPlan {
  quickGrabScenarios: QuickGrabScenario[];
  qualitySets: SmartGrabSet[];
  releaseGroupSets: SmartGrabSet[];
  patternSets: SmartGrabSet[];
  /** First file of every available episode. */
  quickGrabInfo: { count: number; avgSize: number; files: SmartGrabFile[] };
  totalAvailableEpisodes: number;
  allExpectedEpisodes: number[];
  /** TMDB episode count of the first regular season (0 = unknown) */
  tmdbEpisodeCount: number;
  airedEpisodes: number;
  /** Owned in scope, even when including them in the plan. */
  ownedCount: number;
  /** Owned episodes excluded from the plan. */
  downloadedCount: number;
  coverageKnown: boolean;
}

/** Media fields of the Smart Grab target used to build download requests. */
export interface SmartGrabTarget {
  tmdbId?: string;
  tvdbId?: string | number | null;
  title: string;
  year?: string | number | null;
}

// ============================================================================
// Filename heuristics
// ============================================================================

/** `S01E02` */
export function episodeKey(season: number, episode: number): string {
  return `S${String(season).padStart(2, '0')}E${String(episode).padStart(2, '0')}`;
}

export function detectQuality(filename: string | undefined | null): QualityTier {
  if (!filename) return 'SD';
  if (/4k|2160p/i.test(filename)) return '4K';
  if (/1080p|fullhd/i.test(filename)) return '1080p';
  if (/720p/i.test(filename)) return '720p';
  return 'SD';
}

/** Release group from `-GROUP.ext`, `[GROUP]` or `.GROUP.`; "Unknown" otherwise. */
export function detectReleaseGroup(filename: string | undefined | null): string {
  if (!filename) return 'Unknown';
  const patterns = [
    /-([A-Za-z0-9]+)(?:\.[a-z]{2,4})?$/,
    /\[([A-Za-z0-9]+)\]/,
    /\.([A-Za-z0-9]{2,10})\./,
  ];
  for (const pattern of patterns) {
    const match = filename.match(pattern);
    if (match && match[1] && match[1].length > 1) return match[1];
  }
  return 'Unknown';
}

/** Filename with episode markers replaced by {EP}/{SE}, used to group a release series. */
export function filenamePattern(filename: string | undefined | null): string {
  if (!filename) return 'unknown';
  return filename
    .replace(/\.(mkv|mp4|avi|mov|webm)$/i, '')
    .replace(/[._-]?[Ee]p?\.?\d{1,4}[._-]?/g, '{EP}')
    .replace(/[._-]?Tap\.?\d{1,4}[._-]?/gi, '{EP}')
    .replace(/S\d{1,2}E\d{1,4}/gi, '{SE}')
    .replace(/\d{1,2}x\d{1,4}/gi, '{SE}')
    .replace(/[._-](\d{1,3})[._-]/g, '.{EP}.')
    .replace(/[._-]+/g, '.')
    .toLowerCase()
    .substring(0, 80);
}

/** Input shape of one season group from Smart Search. */
export interface SmartGrabSeasonInput {
  season: number;
  episode_count?: number;
  aired_episode_count?: number;
  episode_metadata_known?: boolean;
  /** Authoritative IDs, excluding search-only extras and alternate numbering. */
  episode_numbers?: number[];
  episodes_grouped?: Array<{
    episode_number: number;
    files?: RawSearchResult[];
  }>;
  packages?: SmartSearchPackageLike[];
}

/** CSS gradient for a coverage bar. */
export function coverageGradient(coverage: number): string {
  if (coverage >= 100) {
    return 'linear-gradient(90deg, var(--cui-secondary), color-mix(in srgb, var(--cui-secondary) 78%, var(--cui-primary)))';
  }
  if (coverage >= 80) {
    return 'linear-gradient(90deg, var(--cui-primary), var(--cui-secondary))';
  }
  if (coverage >= 50) {
    return 'linear-gradient(90deg, var(--cui-gold), color-mix(in srgb, var(--cui-gold) 75%, var(--cui-surface-0)))';
  }
  return 'linear-gradient(90deg, var(--cui-danger), color-mix(in srgb, var(--cui-danger) 75%, var(--cui-surface-0)))';
}

// ============================================================================
// Quick-grab scenarios
// ============================================================================

const SOURCE_RANK: Record<string, number> = { fshare: 0, debrid: 1, torrent: 2 };
const QUALITY_RANK: Record<string, number> = { '4K': 4, '1080p': 3, '720p': 2, SD: 1 };

const scenarioSource = (file: RawSearchResult): string =>
  file.result_source ??
  file.resultSource ??
  (file.provider === 'torbox' ? 'debrid' : file.provider) ??
  'torrent';

const scenarioQuality = (name: string): QualityTier =>
  /4k|2160p/i.test(name)
    ? '4K'
    : /1080p|fullhd/i.test(name)
      ? '1080p'
      : /720p/i.test(name)
        ? '720p'
        : 'SD';

const scenarioGroup = (name: string): string =>
  name.match(/-([A-Za-z0-9]+)(?:\.[a-z]{2,4})?$/)?.[1] ??
  name.match(/\[([A-Za-z0-9]+)\]/)?.[1] ??
  'Unknown';

const scenarioHealth = (file: RawSearchResult): number =>
  Number(file.inspection_score ?? file.inspectionScore ?? file.seeders ?? file.score ?? 0);

/** Candidate IDs identify whole releases; send any selected paths in one request. */
export function grabIdentity(file: RawSearchResult): string {
  return file.download_ref || file.downloadRef || file.url || '';
}

export function grabKey(entry: SmartGrabFile): string {
  return `${entry.seasonNum}:${grabIdentity(entry.file)}`;
}

export function uniqueGrabFiles(files: SmartGrabFile[]): SmartGrabFile[] {
  return [...new Map(files.map((entry) => [grabKey(entry), entry])).values()];
}

/** One candidate can cover many episode queries even without a season_pack label. */
export function grabSelection(entries: SmartGrabFile[]) {
  const { seasonNum: season, epNum: episode } = entries[0];
  const target = entries.some((e) => e.epNum !== episode)
    ? { kind: 'season' as const, season }
    : { kind: 'episode' as const, season, episode };
  // A torrent can list files without any mapped episodes. Let the backend match those by target.
  const mapped = entries.some(({ file }) => file.packFiles?.some((f) => f.episodes.length));
  const paths = new Set<string>();
  if (mapped) {
    for (const { file, epNum } of entries) {
      const match = file.packFiles?.find(
        (f) => (f.season ?? season) === season && f.episodes.includes(epNum),
      );
      const path = (match?.path || match?.name)?.trim();
      if (!path) return null;
      paths.add(path);
    }
  }
  return { target, ...(paths.size ? { selected_files: [...paths] } : {}) };
}

function eligibleFile(file: RawSearchResult, season: number, episode: number): boolean {
  if (file.verdict?.accepted === false || !grabIdentity(file)) return false;
  const coverage = file.coverage as
    { kind?: string; season?: number; episodes?: number[] } | undefined;
  return (
    !coverage ||
    (coverage.kind === 'episodes' &&
      coverage.season === season &&
      (coverage.episodes ?? []).includes(episode)) ||
    (coverage.kind === 'season_pack' &&
      coverage.season === season &&
      file.coveredEpisodes?.includes(episode) === true)
  );
}

const scenarioSignature = (files: ScenarioFile[]): string =>
  files
    .map((f) => `${f.seasonNum}:${f.epNum}:${grabIdentity(f.file)}`)
    .sort()
    .join('|');

function toScenarioFile(seasonNum: number, epNum: number, file: RawSearchResult): ScenarioFile {
  return {
    seasonNum,
    epNum,
    file,
    source: scenarioSource(file),
    quality: scenarioQuality(file.name ?? ''),
    group: scenarioGroup(file.name ?? ''),
    health: scenarioHealth(file),
  };
}

/**
 * Build distinct one-file-per-episode scenarios: Balanced, Same Source · X,
 * Same Group · X, Same Quality · X, Best Quality, Highest Coverage.
 * Candidates are episode files plus packages with explicit episode coverage.
 * A multi-episode candidate is acquired once, irrespective of file indices. `downloaded` holds `"<season>:<episode>"` keys to skip.
 * Scenarios with identical file sets are emitted once.
 */
export function buildQuickGrabScenarios(
  seasons: SmartGrabSeasonInput[],
  availableEpisodes: number,
  downloaded: Set<string>,
  expectedKeys?: string[],
  coverageKnown = true,
): QuickGrabScenario[] {
  const candidates = new Map<string, ScenarioFile[]>();

  for (const season of seasons) {
    for (const group of season.episodes_grouped ?? []) {
      const key = `${season.season}:${group.episode_number}`;
      if (
        !Number.isInteger(group.episode_number) ||
        group.episode_number <= 0 ||
        downloaded.has(key)
      )
        continue;
      const files = (group.files ?? []).filter((file) =>
        eligibleFile(file, season.season, group.episode_number),
      );
      candidates.set(key, [
        ...(candidates.get(key) ?? []),
        ...files.map((file) => toScenarioFile(season.season, group.episode_number, file)),
      ]);
    }

    for (const pkg of season.packages ?? []) {
      for (const episode of pkg.coveredEpisodes ?? []) {
        const key = `${season.season}:${episode}`;
        if (!Number.isInteger(episode) || episode <= 0 || downloaded.has(key)) continue;
        const file: RawSearchResult = {
          ...pkg.result,
          ...pkg.episodeFiles?.[episode],
          coveredEpisodes: pkg.coveredEpisodes,
          file_idx: pkg.fileIndices?.[episode],
          fileIdx: pkg.fileIndices?.[episode],
          packageSelection: true,
        };
        if (!eligibleFile(file, season.season, episode)) continue;
        candidates.set(key, [
          ...(candidates.get(key) ?? []),
          toScenarioFile(season.season, episode, file),
        ]);
      }
    }
  }

  const episodeKeys = [...candidates.keys()];
  const pickPerEpisode = (
    accept: (f: ScenarioFile) => boolean,
    compare: (a: ScenarioFile, b: ScenarioFile) => number,
  ): ScenarioFile[] =>
    episodeKeys.flatMap((key) => {
      const best = [...(candidates.get(key) ?? [])].filter(accept).sort(compare)[0];
      return best ? [best] : [];
    });

  const balanced = (a: ScenarioFile, b: ScenarioFile) =>
    (SOURCE_RANK[a.source] ?? 9) - (SOURCE_RANK[b.source] ?? 9) ||
    (QUALITY_RANK[b.quality] ?? 0) - (QUALITY_RANK[a.quality] ?? 0) ||
    b.health - a.health ||
    (a.file.name ?? '').localeCompare(b.file.name ?? '');
  const healthiest = (a: ScenarioFile, b: ScenarioFile) => b.health - a.health || balanced(a, b);

  const all = [...candidates.values()].flat();
  const sources = [...new Set(all.map((f) => f.source))];
  const groups = [...new Set(all.map((f) => f.group).filter((g) => g !== 'Unknown'))];
  const qualities = [...new Set(all.map((f) => f.quality))];

  const drafts: Array<[QuickGrabScenarioKind, string, ScenarioFile[]]> = [
    ['balanced', 'Balanced', pickPerEpisode(() => true, balanced)],
    ...sources.map((source): [QuickGrabScenarioKind, string, ScenarioFile[]] => [
      'same_source',
      `Same Source · ${source}`,
      pickPerEpisode((f) => f.source === source, healthiest),
    ]),
    ...groups.map((group): [QuickGrabScenarioKind, string, ScenarioFile[]] => [
      'same_group',
      `Same Group · ${group}`,
      pickPerEpisode((f) => f.group === group, balanced),
    ]),
    ...qualities.map((quality): [QuickGrabScenarioKind, string, ScenarioFile[]] => [
      'same_quality',
      `Same Quality · ${quality}`,
      pickPerEpisode((f) => f.quality === quality, balanced),
    ]),
    [
      'best_quality',
      'Best Quality',
      pickPerEpisode(
        () => true,
        (a, b) => (QUALITY_RANK[b.quality] ?? 0) - (QUALITY_RANK[a.quality] ?? 0) || balanced(a, b),
      ),
    ],
    ['highest_coverage', 'Highest Coverage', pickPerEpisode(() => true, healthiest)],
  ];

  const seen = new Set<string>();
  return drafts.flatMap(([kind, name, files], index) => {
    const signature = `${kind}:${scenarioSignature(files)}`;
    if (!files.length || seen.has(signature)) return [];
    seen.add(signature);
    const coverage = availableEpisodes
      ? Math.min(100, (files.length / availableEpisodes) * 100)
      : 0;
    const selected = new Set(files.map((f) => `${f.seasonNum}:${f.epNum}`));
    const missingEpisodes = (expectedKeys ?? episodeKeys)
      .filter((key) => !selected.has(key))
      .map((key) => Number(key.split(':')[1]));
    return [
      {
        id: `${kind}-${index}`,
        kind,
        name,
        files,
        coverage,
        sourceCount: new Set(files.map((f) => scenarioSource(f.file))).size,
        acquisitionCount: uniqueGrabFiles(files).length,
        coverageKnown,
        missingEpisodes,
        warnings: [
          ...(coverage < 100
            ? [
                `${availableEpisodes - files.length} episode${availableEpisodes - files.length === 1 ? '' : 's'} missing`,
              ]
            : []),
          ...(!coverageKnown
            ? ['Season episode count unknown; coverage is based on discovered episodes']
            : []),
        ],
      },
    ];
  });
}

// ============================================================================
// Plan
// ============================================================================

function addToSet(
  sets: Map<string, SmartGrabSet>,
  episodesBySet: Map<string, Set<string>>,
  setKey: string,
  seasonNum: number,
  epNum: number,
  file: RawSearchResult,
  id: string,
  name: string,
) {
  if (!sets.has(setKey)) {
    sets.set(setKey, {
      id,
      name,
      quality: id.startsWith('quality-') ? name : undefined,
      episodeCount: 0,
      totalEpisodes: 0,
      coverage: 0,
      avgSize: 0,
      missingEpisodes: [],
      files: [],
    });
    episodesBySet.set(setKey, new Set());
  }
  const set = sets.get(setKey)!;
  const episodes = episodesBySet.get(setKey)!;
  const key = `${seasonNum}:${epNum}`;
  if (!episodes.has(key)) {
    episodes.add(key);
    set.files.push({ seasonNum, epNum, file });
  }
}

/**
 * Compute coverage, average size and missing episodes for each set, fill
 * gaps with the quick-grab pick (`isFallback`), flag pattern sets whose max
 * episode exceeds the official count as uncut, then sort: non-uncut first,
 * by coverage desc.
 */
function finalizeSets(
  sets: Map<string, SmartGrabSet>,
  episodesBySet: Map<string, Set<string>>,
  expectedEpisodes: SmartGrabFile[],
  quickGrabFiles: SmartGrabFile[],
  totalEpisodes: number,
  uncut?: { officialEpisodeCount: number; patternMaxEpisode: Map<string, number> },
): SmartGrabSet[] {
  const result: SmartGrabSet[] = [];
  for (const [key, set] of sets) {
    const episodes = episodesBySet.get(key) || new Set<string>();
    set.totalEpisodes = totalEpisodes;

    for (const entry of expectedEpisodes.filter(
      (entry) => !episodes.has(`${entry.seasonNum}:${entry.epNum}`),
    )) {
      const fallback = quickGrabFiles.find(
        (f) => f.seasonNum === entry.seasonNum && f.epNum === entry.epNum,
      );
      if (fallback) set.files.push({ ...fallback, isFallback: true });
    }
    set.files.sort((a, b) => a.seasonNum - b.seasonNum || a.epNum - b.epNum);
    const selected = new Set(set.files.map((entry) => `${entry.seasonNum}:${entry.epNum}`));
    const acquisitions = uniqueGrabFiles(set.files);
    set.avgSize = acquisitions.length
      ? acquisitions.reduce((sum, entry) => sum + (entry.file.size ?? 0), 0) / acquisitions.length
      : 0;
    set.episodeCount = selected.size;
    set.coverage = totalEpisodes > 0 ? (selected.size / totalEpisodes) * 100 : 0;
    set.missingEpisodes = [
      ...new Set(
        expectedEpisodes
          .filter((entry) => !selected.has(`${entry.seasonNum}:${entry.epNum}`))
          .map((entry) => entry.epNum),
      ),
    ];

    if (uncut?.officialEpisodeCount) {
      const maxEpisode = uncut.patternMaxEpisode.get(key) || 0;
      set.maxEpisodeNumber = maxEpisode;
      if (maxEpisode > uncut.officialEpisodeCount) {
        set.isUncut = true;
        set.uncutReason = `${maxEpisode} eps detected (official: ${uncut.officialEpisodeCount})`;
      }
    }
    result.push(set);
  }
  return result.sort((a, b) => {
    if (a.isUncut && !b.isUncut) return 1;
    if (!a.isUncut && b.isUncut) return -1;
    return b.coverage - a.coverage;
  });
}

/**
 * Build the Smart Grab plan from Smart Search `seasons` (SeasonGroup[]).
 * Specials (season 0) and episodes beyond the TMDB episode count are ignored.
 */
export function buildSmartGrabPlan(
  seasons: SmartGrabSeasonInput[],
  options: SmartGrabOptions,
): SmartGrabPlan {
  const existing = options.existingDownloads ?? new Set<string>();
  const expectedEntries: SmartGrabFile[] = [];
  let ownedCount = 0;
  let coverageKnown = true;
  const scoped = seasons.filter(
    (season) =>
      season.season > 0 &&
      (options.targetSeason == null || Number(season.season) === options.targetSeason),
  );
  const normalized = scoped.map((season) => {
    const count = season.episode_count || options.tmdbSeasonEpisodeCounts?.[season.season] || 0;
    const known =
      season.episode_numbers !== undefined || season.episode_metadata_known === true || count > 0;
    coverageKnown &&= known;
    const observed = [
      ...(season.episodes_grouped ?? []).map((group) => group.episode_number),
      ...(season.packages ?? []).flatMap((pkg) => pkg.coveredEpisodes ?? []),
    ];
    const expected = [
      ...new Set(
        season.episode_numbers ??
          (season.episode_metadata_known
            ? (season.episodes_grouped ?? []).map((group) => group.episode_number)
            : count > 0
              ? Array.from({ length: count }, (_, i) => i + 1)
              : observed),
      ),
    ]
      .filter((episode) => Number.isInteger(episode) && episode > 0)
      .sort((a, b) => a - b);
    const groups = expected.flatMap((episode) => {
      if (existing.has(episodeKey(season.season, episode))) {
        ownedCount++;
        if (options.skipDownloaded) return [];
      }
      expectedEntries.push({ seasonNum: season.season, epNum: episode, file: {} });
      const files = (season.episodes_grouped ?? [])
        .filter((group) => group.episode_number === episode)
        .flatMap((group) => group.files ?? []);
      for (const pkg of season.packages ?? []) {
        if (!pkg.coveredEpisodes?.includes(episode)) continue;
        files.push({
          ...pkg.result,
          ...pkg.episodeFiles?.[episode],
          coveredEpisodes: pkg.coveredEpisodes,
          file_idx: pkg.fileIndices?.[episode],
          packageSelection: true,
        });
      }
      return [
        {
          episode_number: episode,
          files: files.filter((file) => eligibleFile(file, season.season, episode)),
        },
      ];
    });
    return { ...season, episodes_grouped: groups, packages: [] };
  });
  const availableEpisodes = expectedEntries.length;
  const expectedEpisodes = [...new Set(expectedEntries.map((entry) => entry.epNum))].sort(
    (a, b) => a - b,
  );
  const tmdbEpisodeCount =
    scoped.find((season) => season.episode_count)?.episode_count ??
    (options.targetSeason != null ? options.tmdbSeasonEpisodeCounts?.[options.targetSeason] : 0) ??
    0;
  const airedEpisodes = scoped.reduce((sum, season) => sum + (season.aired_episode_count ?? 0), 0);
  const quickGrabScenarios = buildQuickGrabScenarios(
    normalized,
    availableEpisodes,
    new Set(),
    expectedEntries.map((entry) => `${entry.seasonNum}:${entry.epNum}`),
    coverageKnown,
  );
  const quickGrabFiles: SmartGrabFile[] =
    quickGrabScenarios.find((scenario) => scenario.kind === 'balanced')?.files ?? [];
  const quickGrabSize = quickGrabFiles.reduce((sum, entry) => sum + (entry.file.size ?? 0), 0);
  const qualitySets = new Map<string, SmartGrabSet>();
  const groupSets = new Map<string, SmartGrabSet>();
  const patternSets = new Map<string, SmartGrabSet>();
  const episodesBySet = {
    quality: new Map<string, Set<string>>(),
    releaseGroup: new Map<string, Set<string>>(),
    pattern: new Map<string, Set<string>>(),
  };
  const patternMaxEpisode = new Map<string, number>();
  for (const season of normalized) {
    for (const group of season.episodes_grouped) {
      const episode = group.episode_number;
      for (const file of group.files as RawSearchResult[]) {
        const quality = detectQuality(file.name);
        const releaseGroup = detectReleaseGroup(file.name);
        const pattern = filenamePattern(file.name);
        const name = file.name ?? '';
        addToSet(
          qualitySets,
          episodesBySet.quality,
          quality,
          season.season,
          episode,
          file,
          `quality-${quality}`,
          quality,
        );
        addToSet(
          groupSets,
          episodesBySet.releaseGroup,
          releaseGroup,
          season.season,
          episode,
          file,
          `rg-${releaseGroup}`,
          releaseGroup,
        );
        addToSet(
          patternSets,
          episodesBySet.pattern,
          pattern,
          season.season,
          episode,
          file,
          `pattern-${pattern}`,
          name.substring(0, 50) + (name.length > 50 ? '...' : ''),
        );
        patternMaxEpisode.set(pattern, Math.max(patternMaxEpisode.get(pattern) || 0, episode));
      }
    }
  }
  const finish = (
    sets: Map<string, SmartGrabSet>,
    episodes: Map<string, Set<string>>,
    uncut?: { officialEpisodeCount: number; patternMaxEpisode: Map<string, number> },
  ) =>
    finalizeSets(sets, episodes, expectedEntries, quickGrabFiles, availableEpisodes, uncut).map(
      (set) => ({ ...set, coverageKnown }),
    );

  return {
    quickGrabScenarios,
    qualitySets: finish(qualitySets, episodesBySet.quality),
    releaseGroupSets: finish(groupSets, episodesBySet.releaseGroup),
    patternSets: finish(patternSets, episodesBySet.pattern, {
      officialEpisodeCount: tmdbEpisodeCount,
      patternMaxEpisode,
    }),
    quickGrabInfo: {
      count: quickGrabFiles.length,
      avgSize: quickGrabFiles.length > 0 ? quickGrabSize / quickGrabFiles.length : 0,
      files: quickGrabFiles,
    },
    totalAvailableEpisodes: availableEpisodes,
    allExpectedEpisodes: expectedEpisodes,
    tmdbEpisodeCount,
    airedEpisodes,
    ownedCount,
    downloadedCount: options.skipDownloaded ? ownedCount : 0,
    coverageKnown,
  };
}

export interface SmartGrabPackCandidate {
  id: string;
  season: number;
  name: string;
  packType: 'debrid_pack' | 'torrent_pack';
  source: string;
  providerLabel: string;
  indexer: string | null;
  quality: QualityTier;
  qualityLabel: string;
  tags: string[];
  size: number;
  avgEpisodeSize: number | null;
  seeders: number | null;
  cached: boolean;
  verifiedEpisodeCount: number;
  coveredEpisodes: number[];
  totalSeasonEpisodes: number | null;
  coveragePct: number | null;
  missingEpisodes: number[];
  packFiles: PackFileDto[];
  file: RawSearchResult;
}

export interface CollectSeasonPackOptions {
  targetSeason?: number;
  tmdbSeasonEpisodeCounts?: Record<number, number>;
}

/**
 * Collects unique torrent/debrid season-pack candidates (including unverified
 * packs excluded from `buildSmartGrabPlan` episode % coverage) so users can
 * inspect full batch metadata and grab a whole season pack explicitly.
 */
export function collectSeasonPackCandidates(
  seasons: SmartGrabSeasonInput[],
  optionsOrSeason?: number | CollectSeasonPackOptions,
): SmartGrabPackCandidate[] {
  const opts: CollectSeasonPackOptions =
    typeof optionsOrSeason === 'number'
      ? { targetSeason: optionsOrSeason }
      : (optionsOrSeason ?? {});
  const byId = new Map<string, SmartGrabPackCandidate>();

  for (const season of seasons) {
    if (season.season === 0) continue;
    if (opts.targetSeason && Number(season.season) !== opts.targetSeason) continue;

    const knownEpNumbers = season.episode_numbers?.length
      ? [...new Set(season.episode_numbers.filter((n) => Number.isInteger(n) && n > 0))].sort(
          (a, b) => a - b,
        )
      : season.episode_metadata_known && season.episodes_grouped?.length
        ? [
            ...new Set(
              season.episodes_grouped
                .map((ep) => Number(ep.episode_number))
                .filter((n) => Number.isInteger(n) && n > 0),
            ),
          ].sort((a, b) => a - b)
        : [];
    const expectedCount =
      opts.tmdbSeasonEpisodeCounts?.[season.season] ??
      (knownEpNumbers.length > 0 ? knownEpNumbers.length : (season.episode_count ?? 0));
    const totalSeasonEpisodes = expectedCount > 0 ? expectedCount : null;
    const expectedEpSet =
      knownEpNumbers.length > 0
        ? knownEpNumbers
        : totalSeasonEpisodes
          ? Array.from({ length: totalSeasonEpisodes }, (_, i) => i + 1)
          : [];

    for (const pkg of season.packages ?? []) {
      const rawFile = pkg.result;
      if (!rawFile || rawFile.verdict?.accepted === false) continue;
      if (!isSeasonPackSource(rawFile)) continue;
      const id = grabIdentity(rawFile);
      if (!id) continue;

      const covered = [
        ...new Set(
          (pkg.coveredEpisodes ?? [])
            .map((n) => Number(n))
            .filter((n) => Number.isInteger(n) && n > 0),
        ),
      ].sort((a, b) => a - b);
      const existing = byId.get(id);
      if (existing && existing.verifiedEpisodeCount >= covered.length) continue;

      const name = String(rawFile.raw_title ?? rawFile.name ?? 'Season Pack');
      const cached =
        rawFile.cached === true ||
        rawFile.availability === 'cached' ||
        rawFile.debrid_cache_state === 'instant';
      const src = resultSource(rawFile);
      const packType: 'debrid_pack' | 'torrent_pack' =
        cached || src === 'debrid' ? 'debrid_pack' : 'torrent_pack';
      const seedersRaw = Number(rawFile.seeders);
      const sizeRaw = Number(rawFile.size ?? rawFile.size_bytes ?? 0);
      const size = Number.isFinite(sizeRaw) && sizeRaw > 0 ? sizeRaw : 0;
      const quality = scenarioQuality(name);
      const qualityLabel = String(rawFile.verdict?.quality_rung ?? quality);
      const indexer =
        rawFile.indexer ?? rawFile.origin_indexer ?? rawFile.extracted_indexer ?? null;
      const providerLabel =
        rawFile.debrid_badge ??
        (cached
          ? `${rawFile.debrid_provider ?? 'TorBox'} · Instant`
          : (indexer ?? 'Torrent'));

      const tagSet = new Set<string>();
      for (const t of rawFile.quality_tags ?? []) {
        if (/^(?:DV|HDR10?\+?|VietSub|VietDub|Remux|WEB-DL|BluRay)$/i.test(t)) tagSet.add(t);
      }
      if (rawFile.dolby_vision) tagSet.add('DV');
      if (rawFile.hdr && !tagSet.has('HDR10+')) tagSet.add('HDR');
      if (rawFile.vietsub) tagSet.add('VietSub');
      if (rawFile.vietdub) tagSet.add('VietDub');

      const verifiedEpisodeCount = covered.length;
      const coveragePct =
        verifiedEpisodeCount > 0 && totalSeasonEpisodes
          ? Math.min(100, Math.round((verifiedEpisodeCount / totalSeasonEpisodes) * 100))
          : null;
      const missingEpisodes =
        verifiedEpisodeCount > 0 && expectedEpSet.length > 0
          ? expectedEpSet.filter((n) => !covered.includes(n))
          : [];
      const avgEpisodeSize =
        size > 0 && verifiedEpisodeCount > 0
          ? size / verifiedEpisodeCount
          : size > 0 && totalSeasonEpisodes
            ? size / totalSeasonEpisodes
            : null;
      const packFiles: PackFileDto[] = pkg.packFiles ?? rawFile.packFiles ?? [];

      byId.set(id, {
        id,
        season: season.season,
        name,
        packType,
        source: src,
        providerLabel,
        indexer,
        quality,
        qualityLabel,
        tags: [...tagSet],
        size,
        avgEpisodeSize,
        seeders: Number.isFinite(seedersRaw) && seedersRaw >= 0 ? seedersRaw : null,
        cached,
        verifiedEpisodeCount,
        coveredEpisodes: covered,
        totalSeasonEpisodes,
        coveragePct,
        missingEpisodes,
        packFiles,
        file: {
          ...rawFile,
          coveredEpisodes: covered,
          packageSelection: true,
          ...(packFiles.length ? { packFiles } : {}),
        },
      });
    }
  }

  return [...byId.values()].sort((a, b) => {
    if (b.verifiedEpisodeCount !== a.verifiedEpisodeCount) {
      return b.verifiedEpisodeCount - a.verifiedEpisodeCount;
    }
    if (a.cached !== b.cached) return a.cached ? -1 : 1;
    const qDiff = (QUALITY_RANK[b.quality] ?? 0) - (QUALITY_RANK[a.quality] ?? 0);
    if (qDiff !== 0) return qDiff;
    return (b.seeders ?? -1) - (a.seeders ?? -1);
  });
}

// ============================================================================
// Download requests
// ============================================================================

/**
 * v2 acquisitions create body for one planned episode.
 *
 * M9-10f: the legacy AddDownloadRequest (POST /api/downloads) is gone. The
 * SmartGrabModal now posts directly via $lib/api/client and does not call
 * this helper; it is kept as a stub so downstream M9-10c work can wire it
 * to downloads.addAcquisition(request) when that lands.
 *
 * ponytail: M9-10c will replace this with a typed NewAcquisition shape
 * carrying tmdb/batch metadata. Until then we return the minimum
 * CreateAcquisitionRequest the v2 endpoint accepts.
 */
export function buildEpisodeDownloadRequest(
  entry: SmartGrabFile,
  target: SmartGrabTarget,
  priority: number,
  batchId: string,
  batchName: string,
): CreateAcquisitionRequest {
  void target;
  void priority;
  void batchId;
  void batchName;
  const url = entry.file.url ?? entry.file.download_ref ?? '';
  return { url, batch_id: batchId || null, batch_name: batchName || null };
}
