import { describe, expect, it } from 'vitest';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { WantedItemDto } from '$lib/api/generated/WantedItemDto';
import {
  buildMediaMonogram,
  delayMinutesToSeconds,
  delaySecondsToMinutes,
  encodeQualityProfileItems,
  extractReleaseTraits,
  formatArrMediaKind,
  formatDelayHoldSummary,
  formatDelayWindowLabel,
  formatQueueBytes,
  formatQueueEta,
  formatRelativeFuture,
  formatRelativeTime,
  humanizeBlocklistReason,
  humanizeHistoryEvent,
  humanizeQueueStage,
  parseQualityProfileModel,
  STARTER_QUALITY_PRESETS,
  summarizeQualityProfile,
  summarizeTrashPackRules,
} from './arrOpsHelpers';
import {
  buildWantedDisplayRows,
  computeTableSlots,
  enrichWantedItems,
  filterEnrichedWantedItems,
  formatSeasonsSummary,
  paginateWantedRows,
  parseSeriesWantedTitle,
} from './wantedHelpers';

function makeLibraryItem(overrides: Partial<LibraryItemDto>): LibraryItemDto {
  return {
    library_id: 1n,
    library: 'radarr',
    title: 'Sample',
    year: 2024,
    monitored: true,
    has_file: false,
    path: null,
    season_count: null,
    episode_file_count: null,
    total_episode_count: null,
    runtime_minutes: null,
    air_date: null,
    quality_profile: 'HD-1080p',
    delay_profile: null,
    tags: [],
    root_folder_path: '/data/movies',
    size_on_disk: null,
    status: 'released',
    genres: [],
    rating: null,
    poster: null,
    tmdb_id: null,
    tvdb_id: null,
    collection: null,
    acquisition: null,
    ...overrides,
  };
}

describe('wantedHelpers', () => {
  it('parses series episode labels including hyphenated show titles', () => {
    expect(parseSeriesWantedTitle('Star Wars - Clone Wars - S02E09 - Grievous Intrigue')).toEqual({
      seriesTitle: 'Star Wars - Clone Wars',
      season: 2,
      episode: 9,
      episodeCode: 'S02E09',
      episodeTitle: 'Grievous Intrigue',
    });

    expect(parseSeriesWantedTitle('Severance - S01E01')).toEqual({
      seriesTitle: 'Severance',
      season: 1,
      episode: 1,
      episodeCode: 'S01E01',
      episodeTitle: null,
    });
  });

  it('resolves canonical /movie/{tmdbId} and /library/series/{libraryId} links instead of raw SQLite IDs', () => {
    const wanted: WantedItemDto[] = [
      {
        id: 7,
        title: 'Stand by Me Doraemon',
        year: 2014,
        library: 'radarr',
        monitored: true,
        has_file: false,
      },
      {
        id: 8,
        title: 'Local Movie Without TMDB',
        year: 2020,
        library: 'radarr',
        monitored: true,
        has_file: false,
      },
      {
        id: 102,
        title: 'Severance - S01E02 - Half Loop',
        year: 2022,
        library: 'sonarr',
        monitored: true,
        has_file: false,
      },
    ];

    const movies = [
      makeLibraryItem({
        library_id: 7n,
        library: 'radarr',
        title: 'Stand by Me Doraemon',
        year: 2014,
        tmdb_id: 265712,
        quality_profile: 'VietDub 1080p',
      }),
      makeLibraryItem({
        library_id: 8n,
        library: 'radarr',
        title: 'Local Movie Without TMDB',
        year: 2020,
        tmdb_id: null,
      }),
    ];

    const series = [
      makeLibraryItem({
        library_id: 42n,
        library: 'sonarr',
        title: 'Severance',
        year: 2022,
        tmdb_id: 95396,
        tvdb_id: 371980,
        quality_profile: 'WEB-2160p',
        acquisition: { id: 'acq-1', state: 'downloading' },
      }),
    ];

    const enriched = enrichWantedItems(wanted, movies, series);
    expect(enriched[0]?.detailHref).toBe('/movie/265712');
    expect(enriched[0]?.qualityProfile).toBe('VietDub 1080p');
    expect(enriched[0]?.monogram).toBe('SB');
    expect(enriched[1]?.detailHref).toBeNull();
    expect(enriched[2]?.detailHref).toBe('/library/series/42');
    expect(enriched[2]?.tmdbId).toBe(95396);
    expect(enriched[2]?.tvdbId).toBe(371980);
    expect(enriched[2]?.inFlightState).toBe('downloading');
    expect(enriched[2]?.monogram).toBe('SE');
  });

  it('groups series episodes cleanly and sorts episodes by season and number', () => {
    const wanted: WantedItemDto[] = [
      {
        id: 201,
        title: 'Severance - S02E01 - Hello, Ms. Cobel',
        year: 2022,
        library: 'sonarr',
        monitored: true,
        has_file: false,
      },
      {
        id: 101,
        title: 'Severance - S01E02 - Half Loop',
        year: 2022,
        library: 'sonarr',
        monitored: true,
        has_file: false,
      },
      {
        id: 100,
        title: 'Severance - S01E01 - Good News About Hell',
        year: 2022,
        library: 'sonarr',
        monitored: true,
        has_file: false,
      },
    ];
    const series = [
      makeLibraryItem({
        library_id: 42n,
        library: 'sonarr',
        title: 'Severance',
        year: 2022,
        tmdb_id: 95396,
      }),
    ];

    const enriched = enrichWantedItems(wanted, [], series);
    const grouped = buildWantedDisplayRows(enriched, true);
    expect(grouped).toHaveLength(1);
    const group = grouped[0];
    expect(group?.kind).toBe('series-group');
    if (group?.kind === 'series-group') {
      expect(group.episodes.map((e) => e.episodeCode)).toEqual(['S01E01', 'S01E02', 'S02E01']);
      expect(group.seasonsSummary).toBe('Seasons 1–2');
      expect(group.primarySeason).toBe(1);
    }

    const flat = buildWantedDisplayRows(enriched, false);
    expect(flat).toHaveLength(3);
  });

  it('formats season summaries and filters by episode code or quality profile', () => {
    expect(formatSeasonsSummary([1])).toBe('Season 1');
    expect(formatSeasonsSummary([1, 2, 3])).toBe('Seasons 1–3');
    expect(formatSeasonsSummary([1, 3])).toBe('2 seasons');

    const enriched = enrichWantedItems(
      [
        {
          id: 101,
          title: 'Severance - S01E02 - Half Loop',
          year: 2022,
          library: 'sonarr',
          monitored: true,
          has_file: false,
        },
      ],
      [],
      [
        makeLibraryItem({
          library_id: 42n,
          library: 'sonarr',
          title: 'Severance',
          year: 2022,
          quality_profile: 'VietDub 4K',
        }),
      ],
    );

    expect(filterEnrichedWantedItems(enriched, 'all', 's01e02')).toHaveLength(1);
    expect(filterEnrichedWantedItems(enriched, 'all', 'vietdub')).toHaveLength(1);
    expect(filterEnrichedWantedItems(enriched, 'movies', '')).toHaveLength(0);
  });

  it('paginates wanted rows cleanly with safe clamping and accurate range bounds', () => {
    expect(paginateWantedRows([], 1, 20)).toEqual({
      items: [],
      currentPage: 1,
      totalPages: 1,
      totalItems: 0,
      start: 0,
      end: 0,
    });

    const rows = Array.from({ length: 45 }, (_, idx) => idx + 1);
    expect(paginateWantedRows(rows, 1, 20)).toEqual({
      items: rows.slice(0, 20),
      currentPage: 1,
      totalPages: 3,
      totalItems: 45,
      start: 1,
      end: 20,
    });
    expect(paginateWantedRows(rows, 2, 20)).toEqual({
      items: rows.slice(20, 40),
      currentPage: 2,
      totalPages: 3,
      totalItems: 45,
      start: 21,
      end: 40,
    });
    expect(paginateWantedRows(rows, 99, 20)).toEqual({
      items: rows.slice(40, 45),
      currentPage: 3,
      totalPages: 3,
      totalItems: 45,
      start: 41,
      end: 45,
    });
    expect(paginateWantedRows(rows, 0, 50)).toEqual({
      items: rows,
      currentPage: 1,
      totalPages: 1,
      totalItems: 45,
      start: 1,
      end: 45,
    });
  });
});

describe('arrOpsHelpers', () => {
  it('maps wire radarr/sonarr strings to human Movie and TV Series badges', () => {
    expect(formatArrMediaKind('radarr').label).toBe('Movie');
    expect(formatArrMediaKind('movie').pluralLabel).toBe('Movies');
    expect(formatArrMediaKind('sonarr').label).toBe('TV Series');
    expect(formatArrMediaKind('series').icon).toBe('live_tv');
  });

  it('builds media monograms and extracts human-readable release traits', () => {
    expect(buildMediaMonogram('The Matrix')).toBe('MA');
    expect(buildMediaMonogram('Dune Part Two')).toBe('DP');
    expect(
      extractReleaseTraits('Dune.Part.Two.2024.2160p.WEB-DL.DV.Atmos.HEVC.VietDub-FLUX'),
    ).toEqual(['4K 2160p', 'WEB-DL', 'Dolby Vision', 'Atmos', 'HEVC']);
  });

  it('humanizes queue stages, byte sizes, and ETAs without raw seconds dumps', () => {
    const held = humanizeQueueStage('held', 0);
    expect(held.label).toBe('Delay Hold');
    expect(held.isHeld).toBe(true);
    expect(held.variant).toBe('warning');

    const importing = humanizeQueueStage('importing', 98);
    expect(importing.label).toBe('Importing & Probing');
    expect(importing.isTerminal).toBe(false);

    expect(formatQueueBytes(4 * 1024 * 1024 * 1024)).toBe('4.0 GiB');
    expect(formatQueueEta(0, 'held')).toBe('Delay hold');
    expect(formatQueueEta(252, 'downloading')).toBe('4m 12s');
    expect(formatQueueEta(3900, 'downloading')).toBe('1h 05m');
  });

  it('humanizes snake_case history events and blocklist reasons', () => {
    expect(humanizeHistoryEvent('download_folder_imported', false)).toMatchObject({
      bucket: 'imported',
      label: 'Imported to Library',
      variant: 'success',
    });
    expect(humanizeHistoryEvent('episode_file_upgraded', false).label).toBe('Quality Upgraded');
    expect(humanizeHistoryEvent('grabbed', false).label).toBe('Release Grabbed');
    expect(humanizeHistoryEvent('import_failed', true)).toMatchObject({
      bucket: 'failed',
      label: 'Import Failed',
      variant: 'danger',
    });
    expect(humanizeBlocklistReason('WEB-DL-2160p')).toContain('WEB-DL-2160p');
  });

  it('converts delay minutes <-> wire seconds and formats human hold rules', () => {
    expect(delayMinutesToSeconds(30)).toBe(1800);
    expect(delaySecondsToMinutes(1800)).toBe(30);
    expect(formatDelayWindowLabel(0)).toBe('0 min · Grab Immediately');
    expect(formatDelayWindowLabel(1800)).toBe('Wait 30 min');
    expect(formatDelayHoldSummary(1800, 'debrid_direct')).toContain('Waits 30 minutes');
  });

  it('formats relative past and future timestamps deterministically', () => {
    const base = 1_700_000_000_000;
    expect(formatRelativeTime(base - 5_000, base)).toBe('Just now');
    expect(formatRelativeTime(base - 15 * 60_000, base)).toBe('15m ago');
    expect(formatRelativeFuture(base + 11 * 60_000, base)).toBe('in 11m');
    expect(formatRelativeFuture(base - 1_000, base)).toBe('Due on next tick');
  });

  it('round-trips starter quality presets, scoring rules, and TRaSH boost/block summaries', () => {
    const preset = STARTER_QUALITY_PRESETS[1]!;
    const encoded = encodeQualityProfileItems(
      preset.rungs,
      preset.cutoff,
      preset.upgradeAllowed,
      preset.weights,
    );
    const parsed = parseQualityProfileModel({
      id: 9,
      name: preset.name,
      items: encoded,
    });
    expect(parsed.cutoff).toBe('Remux-2160p');
    expect(parsed.weights.dolby_vision).toBe(50);
    expect(parsed.weights.atmos).toBe(25);

    const summary = summarizeQualityProfile({
      rungs: parsed.rungs,
      cutoff: parsed.cutoff,
      upgradeAllowed: parsed.upgradeAllowed,
      weights: parsed.weights,
      customFormatsCount: 6,
    });
    expect(summary).toContain('WEB-DL 1080p up to Remux 2160p');
    expect(summary).toContain('Dolby Vision (+50)');
    expect(summary).toContain('6 TRaSH custom format rules');
    expect(summary).toContain('Remux 2160p');

    const trashSummary = summarizeTrashPackRules({
      rules: [
        {
          id: 'dv',
          name: 'DV w/ HDR10 Fallback',
          pattern: 'dv',
          negate: false,
          required: false,
          score: 60,
        },
        {
          id: 'lq',
          name: 'LQ Release Groups',
          pattern: 'yts',
          negate: false,
          required: false,
          score: -10000,
        },
      ],
    });
    expect(trashSummary.boosts).toHaveLength(1);
    expect(trashSummary.blocks).toHaveLength(1);
    expect(trashSummary.blocks[0]?.score).toBe(-10000);
  });

  it('computes table slots dynamically for single-page and multi-page views', () => {
    expect(computeTableSlots(8, 0, 1)).toBe(0);
    expect(computeTableSlots(8, 5, 1)).toBe(8);
    expect(computeTableSlots(8, 8, 1)).toBe(8);
    expect(computeTableSlots(16, 8, 1)).toBe(16);
    expect(computeTableSlots(8, 10, 2)).toBe(8);
    expect(computeTableSlots(9, 20, 3)).toBe(9);
  });
});
