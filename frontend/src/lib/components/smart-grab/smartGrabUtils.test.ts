import { describe, expect, it } from 'vitest';
import type { RawSearchResult } from '../smart-search/resultUtils';
import {
  buildSmartGrabPlan,
  collectSeasonPackCandidates,
  grabSelection,
  uniqueGrabFiles,
  type SmartGrabSeasonInput,
} from './smartGrabUtils';

const file = (id: string, source = 'torrent', episodes?: number[]): RawSearchResult => ({
  name: `${id}.1080p.mkv`,
  download_ref: id,
  result_source: source,
  ...(episodes ? { coverage: { kind: 'episodes', season: 1, episodes } } : {}),
});
const season = (files: RawSearchResult[], count = 4): SmartGrabSeasonInput => ({
  season: 1,
  episode_count: count,
  episodes_grouped: files.map((entry, index) => ({ episode_number: index + 1, files: [entry] })),
});
const balanced = (input: SmartGrabSeasonInput[], options = {}) =>
  buildSmartGrabPlan(input, options).quickGrabScenarios.find(
    (scenario) => scenario.kind === 'balanced',
  )!;

describe('Smart Grab season coverage', () => {
  it('sends one S03 target for merged episode queries, but keeps a single episode narrow', () => {
    const episodes = Array.from({ length: 12 }, (_, i) => i + 1);
    const release: RawSearchResult = {
      ...file('erai'),
      coverage: { kind: 'episodes', season: 3, episodes },
    };
    const entries = balanced([
      {
        ...season(
          episodes.map(() => release),
          12,
        ),
        season: 3,
      },
    ]).files;
    expect(uniqueGrabFiles(entries)).toHaveLength(1);
    expect(grabSelection(entries)).toEqual({ target: { kind: 'season', season: 3 } });
    expect(grabSelection([entries[6]])).toEqual({
      target: { kind: 'episode', season: 3, episode: 7 },
    });
    expect(uniqueGrabFiles([...entries, { ...entries[0], seasonNum: 1 }])).toHaveLength(2);
    release.packFiles = episodes.map((n) => ({
      path: `Show - ${n}.mkv`, name: `Show - ${n}.mkv`, size_bytes: 100, episodes: [],
    }));
    expect(grabSelection(entries)).toEqual({ target: { kind: 'season', season: 3 } });
    release.packFiles = [1, 3].map((season) => ({
      path: `Season ${season}/07.mkv`,
      name: '07.mkv',
      size_bytes: 100,
      season,
      episodes: [7, 8],
    }));
    expect(grabSelection(entries.slice(6, 9))).toBeNull();
    expect(grabSelection(entries.slice(6, 8))).toEqual({
      target: { kind: 'season', season: 3 },
      selected_files: ['Season 3/07.mkv'],
    });
  });

  it('combines independent providers against the full known season, exposing gaps', () => {
    const input = [
      season([file('fshare-1', 'fshare'), file('torrent-2'), file('debrid-3', 'debrid')]),
    ];
    const plan = buildSmartGrabPlan(input, {});
    const selected = balanced(input);
    expect(selected.coverage).toBe(75);
    expect(selected.missingEpisodes).toEqual([4]);
    expect(selected.sourceCount).toBe(3);
    expect(selected.files.map((entry) => entry.file.download_ref)).toEqual([
      'fshare-1',
      'torrent-2',
      'debrid-3',
    ]);
    expect(plan.qualitySets[0].missingEpisodes).toEqual([4]);
    expect(plan.allExpectedEpisodes).toEqual([1, 2, 3, 4]);
  });

  it('uses full season metadata, not aired or found counts', () => {
    const input = [season([file('one')], 6)];
    input[0].aired_episode_count = 2;
    expect(buildSmartGrabPlan(input, {}).totalAvailableEpisodes).toBe(6);
    expect(balanced(input).coverage).toBeCloseTo(100 / 6);
  });

  it('counts downloaded episodes even when absent from search; respects skip toggle', () => {
    const input = [season([file('one'), file('two')], 3)];
    const existingDownloads = new Set(['S01E01', 'S01E03']);
    const skipped = buildSmartGrabPlan(input, { existingDownloads, skipDownloaded: true });
    expect(skipped.ownedCount).toBe(2);
    expect(skipped.downloadedCount).toBe(2);
    expect(skipped.totalAvailableEpisodes).toBe(1);
    expect(skipped.quickGrabScenarios[0].files.map((entry) => entry.epNum)).toEqual([2]);
    const included = buildSmartGrabPlan(input, { existingDownloads, skipDownloaded: false });
    expect(included.ownedCount).toBe(2);
    expect(included.downloadedCount).toBe(0);
    expect(included.quickGrabScenarios[0].files).toHaveLength(2);
  });

  it('does not count season_pack claims without verified episode coverage', () => {
    const input = [season([file('one')])];
    input[0].packages = [
      {
        coveredEpisodes: [],
        result: { ...file('pack'), coverage: { kind: 'season_pack', season: 1 } },
      },
    ];
    expect(balanced(input).coverage).toBe(25);
    expect(balanced(input).missingEpisodes).toEqual([2, 3, 4]);
  });

  it('unions explicit package coverage without requiring file indices; grabs each candidate once', () => {
    const input = [season([file('one', 'fshare')])];
    input[0].packages = [
      { coveredEpisodes: [2, 3], result: file('partial-pack', 'torrent', [2, 3]) },
      { coveredEpisodes: [4], result: file('four', 'debrid', [4]) },
    ];
    const selected = balanced(input);
    expect(selected.coverage).toBe(100);
    expect(selected.acquisitionCount).toBe(3);
    expect(uniqueGrabFiles(selected.files).map((entry) => entry.file.download_ref)).toEqual([
      'one',
      'partial-pack',
      'four',
    ]);
    expect(buildSmartGrabPlan(input, {}).quickGrabInfo.count).toBe(4);
  });

  it('accepts inspected season-pack episode lists without assuming a full season', () => {
    const input = [season([], 4)];
    input[0].packages = [
      {
        coveredEpisodes: [1, 3],
        result: { ...file('inspected-pack'), coverage: { kind: 'season_pack', season: 1 } },
      },
    ];
    expect(balanced(input).coverage).toBe(50);
    expect(balanced(input).missingEpisodes).toEqual([2, 4]);
    expect(balanced(input).acquisitionCount).toBe(1);
  });

  it('preserves candidate identity for same-title releases', () => {
    const input = [season([{ ...file('candidate-one', 'fshare'), name: 'same.1080p' }], 1)];
    input[0].episodes_grouped![0].files!.push({
      ...file('candidate-two', 'torrent'),
      name: 'same.1080p',
    });
    const scenarios = buildSmartGrabPlan(input, {}).quickGrabScenarios;
    expect(scenarios.filter((scenario) => scenario.kind === 'same_source')).toHaveLength(2);
    expect(
      new Set(
        scenarios
          .filter((scenario) => scenario.kind === 'same_source')
          .map((scenario) => scenario.files[0].file.download_ref),
      ).size,
    ).toBe(2);
  });

  it('rejects policy-rejected, mismatched, unverified and identity-less results', () => {
    const rejected: RawSearchResult = {
      ...file('rejected'),
      verdict: {
        accepted: false,
        total_score: 100,
        quality_rung: null,
        source_tier: '',
        matched_traits: [],
        rejection_reasons: ['policy'],
      },
    };
    const input = [
      season([
        rejected,
        file('mismatch', 'torrent', [99]),
        { name: 'no identity' },
        { ...file('unverified'), coverage: { kind: 'season_pack', season: 1 } },
      ]),
    ];
    expect(buildSmartGrabPlan(input, {}).quickGrabScenarios).toEqual([]);
    expect(buildSmartGrabPlan(input, {}).qualitySets).toEqual([]);
  });

  it('marks unknown season totals instead of promising complete coverage', () => {
    const input = [season([file('one')], 0)];
    expect(balanced(input).coverageKnown).toBe(false);
    expect(balanced(input).warnings.join(' ')).toContain('unknown');
    expect(buildSmartGrabPlan(input, {}).qualitySets[0].coverageKnown).toBe(false);
  });

  it('keeps same-numbered episodes from separate seasons distinct', () => {
    const input = [season([file('s1')], 1), { ...season([file('s2')], 1), season: 2 }];
    const plan = buildSmartGrabPlan(input, {});
    expect(plan.totalAvailableEpisodes).toBe(2);
    expect(plan.qualitySets[0].episodeCount).toBe(2);
    expect(plan.qualitySets[0].coverage).toBe(100);
    expect(
      buildSmartGrabPlan(input, { targetSeason: 2 }).quickGrabInfo.files[0].file.download_ref,
    ).toBe('s2');
  });

  it('keeps sparse authoritative metadata rather than inventing episode IDs', () => {
    const input = [
      {
        season: 1,
        episode_count: 2,
        episode_metadata_known: true,
        episodes_grouped: [
          { episode_number: 2, files: [file('two')] },
          { episode_number: 4, files: [] },
        ],
      },
    ];
    expect(buildSmartGrabPlan(input, {}).allExpectedEpisodes).toEqual([2, 4]);
    expect(balanced(input).missingEpisodes).toEqual([4]);
  });

  it('does not inflate canonical episode coverage with search-only numbering', () => {
    const input = [
      {
        season: 1,
        episode_metadata_known: true,
        episode_numbers: [2, 4],
        episodes_grouped: [
          { episode_number: 2, files: [file('two')] },
          { episode_number: 4, files: [] },
          { episode_number: 99, files: [file('search-only')] },
        ],
      },
    ];
    const plan = buildSmartGrabPlan(input, {});
    expect(plan.totalAvailableEpisodes).toBe(2);
    expect(plan.allExpectedEpisodes).toEqual([2, 4]);
    expect(plan.quickGrabInfo.files.map((entry) => entry.epNum)).toEqual([2]);
    expect(balanced(input).missingEpisodes).toEqual([4]);
  });

  it('respects empty canonical seasons instead of trusting search numbering', () => {
    const input = [{ ...season([file('extra')]), episode_numbers: [] }];
    expect(buildSmartGrabPlan(input, {}).totalAvailableEpisodes).toBe(0);
    expect(buildSmartGrabPlan(input, {}).quickGrabScenarios).toEqual([]);
  });

  it('uses external season counts and fallback candidates without hiding missing episodes', () => {
    const input = [season([file('one.1080p'), { ...file('two'), name: 'two.720p' }], 0)];
    const plan = buildSmartGrabPlan(input, { tmdbSeasonEpisodeCounts: { 1: 3 } });
    expect(plan.coverageKnown).toBe(true);
    for (const set of plan.qualitySets) {
      expect(set.episodeCount).toBe(2);
      expect(set.files.some((entry) => entry.isFallback)).toBe(true);
      expect(set.missingEpisodes).toEqual([3]);
    }
  });

  it('exposes unverified season packs for explicit grabbing without inflating episode coverage', () => {
    const input: SmartGrabSeasonInput[] = [
      {
        season: 1,
        episode_count: 8,
        episodes_grouped: [],
        packages: [
          {
            coveredEpisodes: [],
            result: {
              ...file('spidey-pack', 'torrent'),
              name: 'Marvels.Spidey.S01.COMPLETE.720p.WEB-DL',
              seeders: 12,
              size: 4 * 1024 ** 3,
              coverage: { kind: 'season_pack', season: 1 },
            },
          },
          {
            coveredEpisodes: [],
            result: {
              ...file('spidey-pack', 'torrent'),
              name: 'Marvels.Spidey.S01.COMPLETE.720p.WEB-DL',
              coverage: { kind: 'season_pack', season: 1 },
            },
          },
        ],
      },
    ];
    expect(buildSmartGrabPlan(input, {}).quickGrabScenarios).toEqual([]);
    const packs = collectSeasonPackCandidates(input, 1);
    expect(packs).toHaveLength(1);
    expect(packs[0].verifiedEpisodeCount).toBe(0);
    expect(packs[0].quality).toBe('720p');
    expect(packs[0].seeders).toBe(12);
    expect(packs[0].file.packageSelection).toBe(true);
    expect(packs[0].packType).toBe('torrent_pack');
    expect(packs[0].coveragePct).toBeNull();
  });

  it('collectSeasonPackCandidates excludes fshare and computes honest coverage for verified debrid packs', () => {
    const input: SmartGrabSeasonInput[] = [
      {
        season: 1,
        episode_count: 4,
        episode_metadata_known: true,
        episode_numbers: [1, 2, 3, 4],
        episodes_grouped: [],
        packages: [
          {
            coveredEpisodes: [1, 2],
            result: {
              ...file('fs-pack', 'fshare'),
              result_source: 'fshare',
              name: 'Show S01 Complete',
              coverage: { kind: 'season_pack', season: 1 },
            },
          },
          {
            coveredEpisodes: [1, 2, 3],
            result: {
              ...file('tb-pack', 'debrid'),
              result_source: 'debrid',
              cached: true,
              debrid_badge: 'TB INSTANT',
              name: 'Show.S01.1080p.WEB-DL',
              size: 3 * 1024 ** 3,
              coverage: { kind: 'season_pack', season: 1 },
            },
          },
        ],
      },
    ];
    const packs = collectSeasonPackCandidates(input, {
      targetSeason: 1,
      tmdbSeasonEpisodeCounts: { 1: 4 },
    });
    expect(packs).toHaveLength(1);
    expect(packs[0].packType).toBe('debrid_pack');
    expect(packs[0].coveragePct).toBe(75);
    expect(packs[0].missingEpisodes).toEqual([4]);
    expect(packs[0].avgEpisodeSize).toBe(1024 ** 3);
  });
});
