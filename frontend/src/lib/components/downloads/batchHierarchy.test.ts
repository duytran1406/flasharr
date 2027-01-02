import { describe, expect, it } from 'vitest';
import type { DownloadState, DownloadTask } from '$lib/stores/downloads.svelte';
import {
  acquisitionFileToTask,
  buildTitleBatchGroups,
  filterBatchGroups,
  leafStatus,
  seasonToBatchGroup,
  parseMovieFromName,
  parseTvFromName,
  titleGroupsToDisplayRows,
} from './batchHierarchy';
import { getBatchStatus } from './downloadsHelpers';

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

it('moves the title Added date forward when a newer episode joins, without changing the older season', () => {
  const older = makeTask({
    id: 's1',
    filename: 'Peppa.Pig.S01E01.mkv',
    created_at: '2026-12-27T10:00:00.000Z',
  });
  const newer = makeTask({
    id: 's9',
    filename: 'Peppa.Pig.S09E01.mkv',
    created_at: '2026-12-28T10:00:00.000Z',
  });
  expect(buildTitleBatchGroups([older])[0]?.createdAt).toBe(older.created_at);
  const [group] = buildTitleBatchGroups([older, newer]);
  expect(group?.createdAt).toBe(newer.created_at);
  expect(group?.seasons?.map((season) => season.createdAt)).toEqual([older.created_at, newer.created_at]);
});

it('keeps seasonless Erai files in the grabbed season alongside S01', () => {
  const show = { tvdb_id: 332463, tmdb_title: "Chi's Sweet Adventure" };
  const first = makeTask({ ...show, id: 's1', filename: 'Chis.Sweet.Adventure.S01E01.mkv' });
  const files = Array.from({ length: 12 }, (_, i) => ({
    name: `[Erai-raws] Koneko no Chii - Ponponraa Natsuyasumi - ${String(i + 1).padStart(2, '0')} [1080p][Multiple Subtitle][BFAD7A8F].mkv`,
    size_bytes: 100,
    placed_path: null,
  }));
  for (const target of [
    { kind: 'season', season: 3 },
    { kind: 'episode', season: 3, episode: 1 },
  ] as const) {
    const pack = makeTask({ ...show, id: 's3', filename: files[0].name, target, files });
    const [group] = buildTitleBatchGroups([first, pack]);
    expect(group.seasons?.map((s) => [s.key, s.episodes.length, s.downloads[0].id])).toEqual([
      ['media:tv:332463:s:1', 1, 's1'],
      ['media:tv:332463:s:3', 12, 's3'],
    ]);
    expect(group.seasons?.[1].episodes[11].label).toContain('S03E12');
  }
  const single = makeTask({
    ...show,
    id: 's3',
    filename: 'Show.S03',
    target: { kind: 'season', season: 3 },
    files: [files[6]],
  });
  expect(buildTitleBatchGroups([single])[0].seasons?.[0].episodes[0].label).toContain('S03E07');
  expect(parseTvFromName('Show.S01E07.mkv', 3)?.season).toBe(1);
  const mixed = { ...single, files: [files[6], { ...files[6], name: 'Season 1/07.mkv' }] };
  expect(buildTitleBatchGroups([mixed])[0].seasons?.map((s) => s.season)).toEqual([1, 3]);
});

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

it('shows completion for imported torrent and placed HTTP files, not pending imports', () => {
  const parent = makeTask({ id: 'pack', state: 'COMPLETED' });
  const file = { name: '38.mp4', size_bytes: 100, placed_path: '/tv/38.mp4' };
  const tracking = {
    index: 37, done_bytes: 100, selected: true, ready: true, error: null, ticket: null,
  };
  expect(acquisitionFileToTask(parent, { ...file, tracking: null }).state).toBe('COMPLETED');
  for (const state of ['imported', 'downloaded'] as const) {
    const item = acquisitionFileToTask(parent, { ...file, tracking: { ...tracking, state } });
    expect(item.state).toBe(state === 'imported' ? 'COMPLETED' : 'WAITING');
  }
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
        },
      },
    ],
  });
  const season = buildTitleBatchGroups([pack])[0]!.seasons![0]!;
  expect(season.speed).toBe(12_500_000);
});


it('reports live TorBox S09 job progress and speed without inventing an active episode', () => {
  const tasks = [makeTask({
    id: 'peppa-s09',
    tvdb_id: 79222,
    filename: 'Peppa.Pig.S09.mkv',
    target: { kind: 'season', season: 9 },
    download_source: 'debrid',
    execution_strategy: 'debrid_http',
    state: 'DOWNLOADING',
    size: 200,
    downloaded: 150,
    speed: 50,
    files: ['Peppa.Pig.S09E02.mkv', 'Peppa.Pig.S09E01.mkv'].map((name) => ({
      name, size_bytes: 100, placed_path: null,
    })),
  }), makeTask({ id: 'older', tvdb_id: 79222, filename: 'Peppa.Pig.S01E01.mkv', state: 'COMPLETED' })];
  const season = buildTitleBatchGroups(tasks)[0]!.seasons![1]!;
  expect(getBatchStatus(season).state).toBe('DOWNLOADING');
  expect(season).toMatchObject({ progress: 75, speed: 50, queuedCount: 0 });
  expect(season.episodes.map(({ task }) => [leafStatus(task), task.downloaded, task.speed])).toEqual([
    ['UNTRACKED', undefined, 0], ['UNTRACKED', undefined, 0],
  ]);
});

it('filters Spidey to failed leaves, ancestors, and safe acquisition action targets', () => {
  const spidey = (id: string, season: number, episode: number, state: DownloadState) => makeTask({
    id, tvdb_id: 404491, tmdb_title: 'Spidey and His Amazing Friends', state,
    filename: `Spidey.S0${season}E${String(episode).padStart(2, '0')}.mkv`,
    target: { kind: 'episode', season, episode },
  });
  const jobs = ['pending-pack', 'failed-pack'].map((id) => makeTask({
    id,
    tvdb_id: 404491,
    tmdb_title: 'Spidey and His Amazing Friends',
    filename: 'Spidey.S04.complete.mkv',
    target: { kind: 'season', season: 4 },
    state: id === 'failed-pack' ? 'FAILED' : 'IMPORTING',
    files: ([['Spidey.S04E17.mkv', 'failed'], ['Spidey.S04E18.mkv', 'imported']] as const)
      .map(([name, state], index) => ({ name, size_bytes: 100, placed_path: null, tracking: {
        index, state, done_bytes: 100, selected: true, ready: true, error: null, ticket: null,
      }})),
  }));
  const groups = buildTitleBatchGroups([
    spidey('failed-27', 3, 27, 'FAILED'), spidey('failed-17', 4, 17, 'FAILED'),
    spidey('done-03', 3, 13, 'COMPLETED'), spidey('done-02', 2, 15, 'COMPLETED'),
    spidey('cancelled-04', 4, 22, 'CANCELLED'), ...jobs,
  ]);
  const [title] = filterBatchGroups(groups, '', 'FAILED');
  expect(title?.itemSummaryLabel).toBe('2 seasons · 2 episodes');
  expect(title?.seasons?.map((season) => [season.season, season.episodes.map(({ episode }) => episode)])).toEqual([
    [3, [27]], [4, [17, 17, 17]],
  ]);
  expect(title?.actionTaskIds).toEqual(['failed-27', 'failed-17']);
  expect(title?.downloads.map(({ id }) => id)).toEqual(['failed-27', 'failed-17', 'pending-pack', 'failed-pack']);
  expect(getBatchStatus(title!).state).toBe('FAILED');
  const season = seasonToBatchGroup(title!, title!.seasons![1]!);
  expect(season.actionTaskIds).toEqual(['failed-17']);
  expect(season.activeCount).toBe(0);
  expect(filterBatchGroups(groups, 'S04E18', 'FAILED')).toEqual([]);
  expect(groups[0]?.seasons?.map(({ season }) => season)).toEqual([2, 3, 4]);
});

it('shows a failed untracked pack once, not a failed row for every file', () => {
  const pack = makeTask({
    id: 'pack', filename: 'Show.S01.Complete.mkv', state: 'FAILED',
    target: { kind: 'season', season: 1 },
    files: ['Show.S01E01.mkv', 'Show.S01E02.mkv', 'Show.S02E01.mkv'].map((name) => ({
      name, size_bytes: 100, placed_path: null,
    })),
  });
  const [title] = filterBatchGroups(buildTitleBatchGroups([pack]), '', 'FAILED');
  expect(title?.seasons?.map((season) => [season.season, season.episodes.map(({ key }) => key)])).toEqual([
    [1, ['pack']],
  ]);
  expect(title?.actionTaskIds).toEqual(['pack']);
});

it('prunes nonmatching items and empty seasons for every status', () => {
  const states = ['DOWNLOADING', 'IMPORTING', 'QUEUED', 'WAITING', 'PAUSED', 'COMPLETED', 'FAILED', 'CANCELLED'] as const;
  const groups = buildTitleBatchGroups(states.map((state, i) => makeTask({
    id: state, state, tvdb_id: 79222, filename: `Peppa.Pig.S0${i % 2 + 1}E0${i + 1}.mkv`,
    target: { kind: 'episode', season: i % 2 + 1, episode: i + 1 },
  })));
  for (const filter of ['DOWNLOADING', 'QUEUED', 'PAUSED', 'COMPLETED', 'FAILED', 'CANCELLED'] as const) {
    const expected = filter === 'DOWNLOADING' ? ['DOWNLOADING', 'IMPORTING']
      : filter === 'QUEUED' ? ['QUEUED', 'WAITING'] : [filter];
    const [title] = filterBatchGroups(groups, '', filter);
    expect(title?.seasons?.flatMap(({ episodes }) => episodes.map(({ task }) => task.id))).toEqual(expected);
    expect(title?.actionTaskIds).toEqual(expected);
    expect(getBatchStatus(title!).state).toBe(filter);
  }
  expect(filterBatchGroups(groups, '', 'ALL')).toBe(groups);
});

it('filters tracked pack files across all media, preserving real parent-only progress', () => {
  const ids = { id: 'pack', state: 'DOWNLOADING' as const, speed: 75 };
  const file = (name: string, state: 'downloading' | 'imported', index: number) => ({
    name, size_bytes: 100, placed_path: null,
    tracking: { index, state, done_bytes: state === 'imported' ? 100 : 25,
      selected: true, ready: true, error: null, ticket: null },
  });
  const movie = makeTask({ ...ids, filename: 'Fixture Movie (2020).mkv', tmdb_id: 42, media_type: 'movie',
    files: [file('A.mkv', 'downloading', 0), file('B.mkv', 'imported', 1)] });
  const movies = buildTitleBatchGroups([movie]);
  const active = filterBatchGroups(movies, '', 'DOWNLOADING');
  expect(active[0]?.subItems?.map(({ label }) => label)).toEqual(['A.mkv']);
  expect(active[0]?.actionTaskIds).toEqual([]);
  const completed = titleGroupsToDisplayRows(filterBatchGroups(movies, '', 'COMPLETED'), 'COMPLETED');
  expect(completed).toMatchObject([{ showJob: false, subItems: [{ label: 'B.mkv' }] }]);
  const http = makeTask({ ...ids, id: 'http', tvdb_id: 79222, filename: 'Peppa.S09.Complete.mkv',
    target: { kind: 'season', season: 9 }, size: 200, downloaded: 150,
    files: ['Peppa.S09E01.mkv', 'Peppa.S09E02.mkv'].map((name) => ({ name, size_bytes: 100, placed_path: null })),
  });
  const [title] = filterBatchGroups(buildTitleBatchGroups([http]), '', 'DOWNLOADING');
  expect(title?.seasons?.[0]).toMatchObject({ speed: 75, progress: 75, totalItems: 1 });
  expect(title?.seasons?.[0]?.episodes.map(({ key, task }) => [key, leafStatus(task)])).toEqual([['http', 'DOWNLOADING']]);
});
