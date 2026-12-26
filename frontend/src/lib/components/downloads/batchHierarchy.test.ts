import { describe, expect, it } from 'vitest';
import type { DownloadState, DownloadTask } from '$lib/stores/downloads.svelte';
import {
  buildTitleBatchGroups,
  parseMovieFromName,
  parseTvFromName,
  titleGroupsToDisplayRows,
} from './batchHierarchy';

function makeTask(
  overrides: Partial<DownloadTask> & { id: string; filename?: string; state?: DownloadState },
): DownloadTask {
  return {
    ...overrides,
    id: overrides.id,
    filename: overrides.filename ?? `${overrides.id}.mkv`,
    state: overrides.state ?? 'DOWNLOADING',
    progress: overrides.progress ?? 0,
    size: overrides.size ?? 1_000_000_000,
    downloaded: overrides.downloaded ?? 0,
    speed: overrides.speed ?? 0,
    eta: overrides.eta ?? 0,
    host: overrides.host ?? 'fshare.vn',
    category: overrides.category ?? 'General',
    priority: overrides.priority ?? 0,
    segments: overrides.segments ?? 8,
    retry_count: overrides.retry_count ?? 0,
    created_at: overrides.created_at ?? '2026-09-01T10:00:00.000Z',
    started_at: overrides.started_at ?? null,
    completed_at: overrides.completed_at ?? null,
    wait_until: overrides.wait_until ?? null,
    error_message: overrides.error_message ?? null,
    download_source: overrides.download_source ?? 'fshare',
    external_provider: overrides.external_provider ?? 'Fshare',
    batch_id: overrides.batch_id ?? null,
    batch_name: overrides.batch_name ?? null,
  };
}

describe('parseTvFromName & parseMovieFromName', () => {
  it('parses standard SxxEyy, episode titles, season packs, 1x02, anime, and Vietnamese Tap', () => {
    const ep = parseTvFromName(
      'Severance.S01E01.Good.News.About.Hell.2160p.ATVP.WEB-DL.DDP5.1.DV.x265.mkv',
    );
    expect(ep).toMatchObject({
      isTv: true,
      seriesTitle: 'Severance',
      season: 1,
      episode: 1,
      episodeTitle: 'Good News About Hell',
    });

    const anime = parseTvFromName('[SubsPlease] Sousou no Frieren - 05 (1080p) [F02B964D].mkv');
    expect(anime).toMatchObject({
      isTv: true,
      seriesTitle: 'Sousou no Frieren',
      season: 1,
      episode: 5,
    });

    const pack = parseTvFromName('Severance.S02.COMPLETE.1080p.WEB-DL.x265');
    expect(pack).toMatchObject({
      isTv: true,
      seriesTitle: 'Severance',
      season: 2,
      isSeasonPack: true,
    });

    const viet = parseTvFromName('Gia.Dinh.La.So.1.Tap.12.1080p.VietSub.mkv');
    expect(viet).toMatchObject({
      isTv: true,
      seriesTitle: 'Gia Dinh La So 1',
      season: 1,
      episode: 12,
    });
  });

  it('parses movie titles, numeric movie names (1917, 2001), and franchise part markers', () => {
    expect(parseMovieFromName('1917.2019.2160p.UHD.BluRay.REMUX.HEVC.mkv')).toMatchObject({
      cleanTitle: '1917',
      year: 2019,
      displayLabel: '1917 (2019)',
    });

    expect(parseMovieFromName('2001.A.Space.Odyssey.1968.2160p.UHD.BluRay.x265.mkv')).toMatchObject(
      {
        cleanTitle: '2001 A Space Odyssey',
        year: 1968,
        displayLabel: '2001 A Space Odyssey (1968)',
      },
    );

    expect(
      parseMovieFromName('The.Witch.Part.2.The.Other.One.2022.2160p.WEB-DL.x265.mkv'),
    ).toMatchObject({
      cleanTitle: 'The Witch Part 2 The Other One',
      year: 2022,
      franchiseRoot: 'The Witch',
      hasExplicitPartMarker: true,
      partNumber: 2,
    });
  });
});

describe('buildTitleBatchGroups — 3-level TV Series & 2-level Movie / Collection hierarchy', () => {
  it('builds 3-level TV Series -> Season -> Episode tree and rolls up metrics accurately across seasons', () => {
    const tasks: DownloadTask[] = [
      makeTask({
        id: 'sev-s1e2',
        filename: 'Severance.S01E02.Half.Loop.2160p.WEB-DL.x265.mkv',
        tvdb_id: 371980,
        tmdb_id: 95396,
        media_kind: 'series',
        media_type: 'tv',
        tmdb_title: 'Severance',
        target: { kind: 'episode', season: 1, episode: 2 },
        state: 'DOWNLOADING',
        size: 4_000,
        downloaded: 2_000,
        progress: 50,
        speed: 500,
        download_source: 'torbox',
      }),
      makeTask({
        id: 'sev-s1e1',
        filename: 'Severance.S01E01.Good.News.About.Hell.2160p.WEB-DL.x265.mkv',
        tvdb_id: 371980,
        tmdb_id: 95396,
        media_kind: 'series',
        media_type: 'tv',
        tmdb_title: 'Severance',
        target: { kind: 'episode', season: 1, episode: 1 },
        state: 'COMPLETED',
        size: 4_000,
        downloaded: 4_000,
        progress: 100,
        speed: 0,
        download_source: 'fshare',
      }),
      // Manually pasted S02E01 without batch_id or tvdb_id merges into the same Severance batch!
      makeTask({
        id: 'sev-s2e1-manual',
        filename: 'Severance.S02E01.Hello.Ms.Cobel.1080p.WEB-DL.mkv',
        state: 'QUEUED',
        size: 2_000,
        downloaded: 0,
        progress: 0,
        speed: 0,
        download_source: 'torrent',
      }),
    ];

    const groups = buildTitleBatchGroups(tasks);
    expect(groups).toHaveLength(1);

    const series = groups[0]!;
    expect(series.batchName).toBe('Severance');
    expect(series.hierarchyKind).toBe('series');
    expect(series.itemSummaryLabel).toBe('2 seasons · 3 episodes');
    expect(series.totalItems).toBe(3);
    expect(series.totalSize).toBe(10_000);
    expect(series.downloaded).toBe(6_000);
    expect(series.progress).toBe(60);
    expect(series.speed).toBe(500);
    expect(series.completedCount).toBe(1);
    expect(series.activeCount).toBe(1);
    expect(series.queuedCount).toBe(1);
    expect(series.source).toBe('mixed');

    expect(series.seasons).toHaveLength(2);
    const [s1, s2] = series.seasons!;
    expect(s1!.label).toBe('Season 01');
    expect(s1!.totalSize).toBe(8_000);
    expect(s1!.downloaded).toBe(6_000);
    expect(s1!.progress).toBe(75);
    expect(s1!.speed).toBe(500);
    expect(s1!.completedCount).toBe(1);
    expect(s1!.activeCount).toBe(1);
    expect(s1!.episodes.map((e) => e.label)).toEqual([
      'S01E01 · Good News About Hell',
      'S01E02 · Half Loop',
    ]);

    expect(s2!.label).toBe('Season 02');
    expect(s2!.totalSize).toBe(2_000);
    expect(s2!.queuedCount).toBe(1);
    expect(s2!.episodes.map((e) => e.label)).toEqual(['S02E01 · Hello Ms Cobel']);
  });

  it('expands multi-file TV season pack acquisitions into episode sub-items without inflating totalSize or speed', () => {
    const packTask = makeTask({
      id: 'pack-1',
      filename: 'Shogun.S01.Complete.2160p.DSNP.WEB-DL.x265',
      state: 'DOWNLOADING',
      size: 12_000,
      downloaded: 6_000,
      progress: 50,
      speed: 1_200,
      files: [
        { name: 'Shogun.S01E01.Anjin.2160p.mkv', size_bytes: 6_000, placed_path: null },
        {
          name: 'Shogun.S01E02.Servants.of.Two.Masters.2160p.mkv',
          size_bytes: 6_000,
          placed_path: null,
        },
      ],
    });

    const groups = buildTitleBatchGroups([packTask]);
    expect(groups).toHaveLength(1);
    const series = groups[0]!;
    expect(series.batchName).toBe('Shogun');
    expect(series.totalSize).toBe(12_000);
    expect(series.downloaded).toBe(6_000);
    expect(series.speed).toBe(1_200);
    expect(series.seasons).toHaveLength(1);
    expect(series.seasons![0]!.episodes).toHaveLength(2);
    expect(series.seasons![0]!.episodes.map((e) => e.label)).toEqual([
      'S01E01 · Anjin',
      'S01E02 · Servants of Two Masters',
    ]);
  });

  it('keeps verified file bytes, import state and path identity independent of the transfer', () => {
    const files = [
      {
        name: 'Show/S01E01.mkv',
        size_bytes: 100,
        placed_path: null,
        tracking: {
          index: 3,
          done_bytes: 100,
          selected: true,
          ready: true,
          state: 'imported' as const,
          error: null,
          ticket: null,
        },
      },
      {
        name: 'Show/S01E02.mkv',
        size_bytes: 300,
        placed_path: null,
        tracking: {
          index: 7,
          done_bytes: 60,
          selected: true,
          ready: false,
          state: 'downloading' as const,
          error: null,
          ticket: null,
        },
      },
    ];
    const task = makeTask({
      id: 'pack',
      filename: 'Show.S01.Complete',
      size: 400,
      downloaded: 160,
      progress: 40,
      speed: 80,
      files,
    });
    const group = buildTitleBatchGroups([task])[0]!;
    const season = group.seasons![0]!;
    expect(
      season.episodes.map((leaf) => [leaf.task.state, leaf.task.progress, leaf.task.downloaded]),
    ).toEqual([
      ['COMPLETED', 100, 100],
      ['DOWNLOADING', 20, 60],
    ]);
    expect(season.episodes.map((leaf) => leaf.task.id)).toEqual(['pack', 'pack']);
    expect(season.downloaded).toBe(160);
    expect(season.totalItems).toBe(2);
    expect(season.completedCount).toBe(1);
    expect(season.speed).toBe(80);
    expect(group.speed).toBe(80);
    expect(season.episodes.every((leaf) => leaf.task.speed === 0)).toBe(true);
    expect(group.totalSize).toBe(400);
    const reordered = buildTitleBatchGroups([{ ...task, files: [...files].reverse() }])[0]!;
    expect(reordered.seasons![0]!.episodes.map((leaf) => leaf.key)).toEqual(
      season.episodes.map((leaf) => leaf.key),
    );
  });

  it('never invents file telemetry from parent progress or split sizes; excludes unselected files', () => {
    const task = makeTask({
      id: 'unknown',
      filename: 'Show.S01.Complete',
      progress: 75,
      size: 400,
      downloaded: 300,
      speed: 100,
      files: [
        {
          name: 'Show.S01E01.mkv',
          size_bytes: null,
          placed_path: '/library/file.mkv',
          tracking: null,
        },
        { name: 'Show.S01E02.mkv', size_bytes: 200, placed_path: null, tracking: null },
      ],
    });
    const leaves = buildTitleBatchGroups([task])[0]!.seasons![0]!.episodes;
    expect(leaves[0]).toMatchObject({
      size: 0,
      progressKnown: false,
      task: { progress: 0, state: 'QUEUED', speed: 0 },
    });
    expect(leaves[0]!.task.downloaded).toBeUndefined();
    expect(leaves[1]!.task.progress).toBe(0);
    task.files![1]!.tracking = {
      index: 1,
      done_bytes: 0,
      selected: false,
      ready: false,
      state: 'pending',
      error: null,
      ticket: null,
    };
    expect(buildTitleBatchGroups([task])[0]!.seasons![0]!.episodes).toHaveLength(1);
  });

  it('groups only confirmed movie collections; keeps raw franchise parts standalone', () => {
    // 1) Via TMDB collection metadata
    const tmdbCollectionTasks: DownloadTask[] = [
      makeTask({
        id: 'witch-2',
        filename: 'The.Witch.Part.2.The.Other.One.2022.2160p.WEB-DL.x265.mkv',
        tmdb_id: 615173,
        media_kind: 'movie',
        media_type: 'movie',
        tmdb_title: 'The Witch: Part 2. The Other One',
        tmdb_year: 2022,
        collection_id: 974787,
        collection_name: 'The Witch Collection',
        batch_id: 'media:collection:974787',
        batch_name: 'The Witch Collection',
      }),
      makeTask({
        id: 'witch-1',
        filename: 'The.Witch.Part.1.The.Subversion.2018.1080p.BluRay.x265.mkv',
        tmdb_id: 523849,
        media_kind: 'movie',
        media_type: 'movie',
        tmdb_title: 'The Witch: Part 1 - The Subversion',
        tmdb_year: 2018,
        collection_id: 974787,
        collection_name: 'The Witch Collection',
        batch_id: 'media:collection:974787',
        batch_name: 'The Witch Collection',
      }),
    ];

    const tmdbGroups = buildTitleBatchGroups(tmdbCollectionTasks);
    expect(tmdbGroups).toHaveLength(1);
    expect(tmdbGroups[0]!.batchName).toBe('The Witch Collection');
    expect(tmdbGroups[0]!.hierarchyKind).toBe('collection');
    expect(tmdbGroups[0]!.itemSummaryLabel).toBe('2 parts');
    expect(tmdbGroups[0]!.subItems!.map((s) => s.label)).toEqual([
      'The Witch: Part 1 - The Subversion (2018)',
      'The Witch: Part 2. The Other One (2022)',
    ]);

    // 2) Via raw unbatched filenames without TMDB metadata
    const rawFranchiseTasks: DownloadTask[] = [
      makeTask({
        id: 'raw-witch-2',
        filename: 'The.Witch.Part.2.The.Other.One.2022.2160p.WEB-DL.x265.mkv',
      }),
      makeTask({
        id: 'raw-witch-1',
        filename: 'The.Witch.2018.1080p.BluRay.REMUX.AVC.mkv',
      }),
    ];

    const rawGroups = buildTitleBatchGroups(rawFranchiseTasks);
    expect(rawGroups).toHaveLength(2);
    expect(titleGroupsToDisplayRows(rawGroups).map((row) => row.kind)).toEqual([
      'download',
      'download',
    ]);
  });

  it('keeps each unconfirmed movie acquisition standalone and unresolved placeholders distinct', () => {
    const tasks: DownloadTask[] = [
      makeTask({
        id: 'opp-4k',
        filename: 'Oppenheimer.2023.2160p.UHD.BluRay.x265.mkv',
        quality: '2160p · BluRay · x265',
      }),
      makeTask({
        id: 'opp-1080',
        filename: 'Oppenheimer.2023.1080p.WEB-DL.x264.mkv',
        quality: '1080p · WEB-DL · x264',
      }),
      makeTask({
        id: 'interstellar',
        filename: 'Interstellar.2014.2160p.UHD.BluRay.REMUX.mkv',
      }),
      makeTask({ id: 'raw-1', filename: 'File from www.fshare.vn' }),
      makeTask({ id: 'raw-2', filename: 'File from www.fshare.vn' }),
    ];

    const groups = buildTitleBatchGroups(tasks);
    expect(groups).toHaveLength(5);

    const opp = groups.find((g) => g.batchName === 'Oppenheimer (2023)')!;
    expect(opp.hierarchyKind).toBe('movie');
    expect(opp.itemSummaryLabel).toBe('1 movie');
    expect(opp.subItems).toHaveLength(1);
    expect(titleGroupsToDisplayRows(groups).filter((row) => row.kind === 'download')).toHaveLength(
      3,
    );

    const inter = groups.find((g) => g.batchName === 'Interstellar (2014)')!;
    expect(inter.hierarchyKind).toBe('movie');
    expect(inter.itemSummaryLabel).toBe('1 movie');
    expect(inter.subItems).toHaveLength(1);

    const rawGeneral = groups.filter((g) => g.hierarchyKind === 'general');
    expect(rawGeneral).toHaveLength(2);
  });
});

it('requires authoritative positive collection IDs, never names or opaque bulk batches', () => {
  const tasks = [
    makeTask({
      id: 'a',
      filename: 'Film.Part.1.2020.mkv',
      tmdb_id: 1,
      collection_name: 'Film Collection',
      batch_id: 'bulk-user',
    }),
    makeTask({
      id: 'b',
      filename: 'Film.Part.2.2022.mkv',
      tmdb_id: 2,
      collection_name: 'Film Collection',
      batch_id: 'bulk-user',
    }),
    makeTask({
      id: 'same-title',
      filename: 'Film.Part.1.2020.mkv',
      tmdb_id: 3,
      collection_id: 0,
      batch_id: 'media:collection:0',
    }),
  ];
  expect(titleGroupsToDisplayRows(buildTitleBatchGroups(tasks)).map((row) => row.kind)).toEqual([
    'download',
    'download',
    'download',
  ]);
  tasks[0]!.collection_id = 9;
  tasks[1]!.batch_id = 'media:collection:9';
  tasks[1]!.collection_name = 'Different name';
  const groups = buildTitleBatchGroups(tasks);
  expect(groups).toHaveLength(2);
  expect(
    groups.find((group) => group.hierarchyKind === 'collection')!.downloads.map((task) => task.id),
  ).toEqual(['a', 'b']);
});

it('preserves standalone native torrent file telemetry below the download row', () => {
  const task = makeTask({
    id: 'pack-movie',
    media_kind: 'movie',
    filename: 'Movie.2020.mkv',
    files: [
      { name: 'Movie.2020.mkv', size_bytes: 100, placed_path: null, tracking: null },
      { name: 'Extras.mkv', size_bytes: null, placed_path: null, tracking: null },
    ],
  });
  const row = titleGroupsToDisplayRows(buildTitleBatchGroups([task]))[0]!;
  expect(row.kind).toBe('download');
  if (row.kind !== 'download') throw new Error('Expected standalone movie');
  expect(row.subItems).toHaveLength(2);
  expect(row.subItems!.every((item) => item.progressKnown === false)).toBe(true);
});

it('never merges collections with identical titles but distinct confirmed IDs', () => {
  const groups = buildTitleBatchGroups([
    makeTask({ id: 'a', collection_id: 1, collection_name: 'Same Collection' }),
    makeTask({ id: 'b', collection_id: 2, collection_name: 'Same Collection' }),
  ]);
  expect(groups.map((group) => group.batchId)).toEqual([
    'media:collection:1',
    'media:collection:2',
  ]);
  expect(groups.map((group) => group.totalItems)).toEqual([1, 1]);
});

it('prefers episode coordinates from a single resolved video file when the task title only names the season', () => {
  const task = makeTask({
    id: 'spidey-s02-single',
    media_kind: 'series',
    filename: "Marvel's Spidey and His Amazing Friends 2022 S02 720p DSNP WEB-DL",
    size: 457_087_431,
    files: [
      {
        name: "Marvel's Spidey and His Amazing Friends S02E01E02.mkv",
        size_bytes: 457_087_431,
        placed_path:
          '/data/media/tv/Spidey and His Amazing Friends (2021)/Season 2/Spidey and His Amazing Friends (2021) - S02E01.mkv',
        tracking: null,
      },
    ],
  });
  const groups = buildTitleBatchGroups([task]);
  expect(groups).toHaveLength(1);
  expect(groups[0]!.hierarchyKind).toBe('series');
  expect(groups[0]!.seasons).toHaveLength(1);
  const season = groups[0]!.seasons![0]!;
  expect(season.season).toBe(2);
  expect(season.episodes).toHaveLength(1);
  const ep = season.episodes[0]!;
  expect(ep.label).not.toContain('Full Season Pack');
  expect(ep.label).toContain('S02E01');
  expect(ep.season).toBe(2);
  expect(ep.episode).toBe(1);
  expect(ep.episodeEnd).toBe(2);
  expect(ep.sublabel).toBe("Marvel's Spidey and His Amazing Friends S02E01E02.mkv");
});

it('projects COMPLETED and FAILED pack children without tracking honestly instead of QUEUED', () => {
  const completedPack = makeTask({
    id: 'twd-dc-s03',
    media_kind: 'series',
    tvdb_id: 417549,
    tmdb_title: 'The Walking Dead: Dead City',
    filename: 'The Walking Dead Dead City S03 1080p HEVC x265-MeGusta',
    target: { kind: 'season', season: 3 },
    state: 'COMPLETED',
    progress: 100,
    size: 800,
    downloaded: 800,
    files: Array.from({ length: 8 }, (_, idx) => ({
      name: `The.Walking.Dead.Dead.City.S03E0${idx + 1}.1080p.mkv`,
      size_bytes: 100,
      placed_path: `/data/media/tv/Dead City/Season 3/S03E0${idx + 1}.mkv`,
      tracking: null,
    })),
  });
  const completedSeason = buildTitleBatchGroups([completedPack])[0]!.seasons![0]!;
  expect(completedSeason.completedCount).toBe(8);
  expect(completedSeason.progress).toBe(100);
  expect(completedSeason.episodes.every((ep) => ep.task.state === 'COMPLETED')).toBe(true);
  expect(completedSeason.episodes.every((ep) => ep.task.progress === 100)).toBe(true);
  expect(completedSeason.episodes.every((ep) => ep.progressKnown === true)).toBe(true);

  const partialPlacedPack = makeTask({
    id: 'peppa-s08',
    media_kind: 'series',
    filename: 'Peppa Pig S08 Complete',
    state: 'COMPLETED',
    progress: 100,
    files: [
      {
        name: 'Peppa.Pig.S08E01.mkv',
        size_bytes: 100,
        placed_path: null,
        tracking: null,
      },
      {
        name: 'Peppa.Pig.S08E02.mkv',
        size_bytes: 100,
        placed_path: '/data/media/tv/Peppa Pig/Season 8/S08E02.mkv',
        tracking: null,
      },
    ],
  });
  const partialEps = buildTitleBatchGroups([partialPlacedPack])[0]!.seasons![0]!.episodes;
  expect(partialEps.map((ep) => ep.task.state)).toEqual(['SKIPPED', 'COMPLETED']);

  const failedPack = makeTask({
    id: 'failed-pack',
    media_kind: 'series',
    filename: 'Broken.Show.S01.1080p',
    state: 'FAILED',
    files: [
      { name: 'Broken.Show.S01E01.mkv', size_bytes: 100, placed_path: null, tracking: null },
      { name: 'Broken.Show.S01E02.mkv', size_bytes: 100, placed_path: null, tracking: null },
    ],
  });
  const failedEps = buildTitleBatchGroups([failedPack])[0]!.seasons![0]!.episodes;
  expect(failedEps.map((ep) => ep.task.state)).toEqual(['FAILED', 'FAILED']);
});

it('expands season-pack files lacking Sxx prefixes into Batch -> Season -> Episode rows', () => {
  const pursuit = makeTask({
    id: '515292dfbf242cd376d39bb8e3ee127a',
    media_kind: 'series',
    tmdb_title: 'Pursuit of Jade',
    filename: 'Pursuit of Jade S01 2026 ViE 1080p Motchill WEB-DL HEVC',
    target: { kind: 'season', season: 1 },
    files: [
      { name: 'E01.mkv', size_bytes: 500, placed_path: null, tracking: null },
      { name: 'EP02.mkv', size_bytes: 500, placed_path: null, tracking: null },
      { name: 'Tap 03.mkv', size_bytes: 500, placed_path: null, tracking: null },
      { name: '04.mkv', size_bytes: 500, placed_path: null, tracking: null },
    ],
  });
  const group = buildTitleBatchGroups([pursuit])[0]!;
  expect(group.hierarchyKind).toBe('series');
  const season = group.seasons![0]!;
  expect(season.season).toBe(1);
  expect(season.episodes.map((ep) => ep.label)).toEqual([
    'S01E01 · Episode 01',
    'S01E02 · Episode 02',
    'S01E03 · Episode 03',
    'S01E04 · Episode 04',
  ]);

  const directMagnet = makeTask({
    id: 'dcb7172b3c7ce548147c2d7d34b28ebb',
    filename: 'Show.S01.1080p',
    files: [
      { name: 'Show.S01E01.mkv', size_bytes: 1000, placed_path: null, tracking: null },
      { name: 'Show.S01E02.mkv', size_bytes: 1000, placed_path: null, tracking: null },
    ],
  });
  const magnetSeason = buildTitleBatchGroups([directMagnet])[0]!.seasons![0]!;
  expect(magnetSeason.episodes.map((ep) => ep.label)).toEqual([
    'S01E01 · Episode 01',
    'S01E02 · Episode 02',
  ]);
});

it('preserves live season-pack download speed on the Season header row', () => {
  const pack = makeTask({
    id: 'pursuit-speed',
    media_kind: 'series',
    tmdb_title: 'Pursuit of Jade',
    filename: 'Pursuit of Jade S01 2026 1080p',
    state: 'DOWNLOADING',
    speed: 12_500_000,
    target: { kind: 'season', season: 1 },
    files: [
      {
        name: '01.mp4',
        size_bytes: 500_000_000,
        placed_path: null,
        tracking: {
          index: 0,
          done_bytes: 250_000_000,
          selected: true,
          ready: false,
          state: 'downloading',
          error: null,
          ticket: null,
          import_started_at: null,
        },
      },
      {
        name: '02.mp4',
        size_bytes: 500_000_000,
        placed_path: null,
        tracking: {
          index: 1,
          done_bytes: 0,
          selected: true,
          ready: false,
          state: 'downloading',
          error: null,
          ticket: null,
          import_started_at: null,
        },
      },
    ],
  });
  const season = buildTitleBatchGroups([pack])[0]!.seasons![0]!;
  expect(season.speed).toBe(12_500_000);
});
