import { describe, expect, it } from 'vitest';
import type { DownloadState, DownloadTask } from '$lib/stores/downloads.svelte';
import {
  buildTitleBatchGroups,
  parseMovieFromName,
  parseTvFromName,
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

    expect(
      parseMovieFromName('2001.A.Space.Odyssey.1968.2160p.UHD.BluRay.x265.mkv'),
    ).toMatchObject({
      cleanTitle: '2001 A Space Odyssey',
      year: 1968,
      displayLabel: '2001 A Space Odyssey (1968)',
    });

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
        { name: 'Shogun.S01E02.Servants.of.Two.Masters.2160p.mkv', size_bytes: 6_000, placed_path: null },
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

  it('groups Movie Collections via TMDB belongs_to_collection metadata AND raw franchise part parsing (The Witch Collection -> 2018, 2022)', () => {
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
    expect(rawGroups).toHaveLength(1);
    expect(rawGroups[0]!.batchName).toBe('The Witch Collection');
    expect(rawGroups[0]!.hierarchyKind).toBe('collection');
    expect(rawGroups[0]!.subItems!.map((s) => s.label)).toEqual([
      'The Witch (2018)',
      'The Witch Part 2 The Other One (2022)',
    ]);
  });

  it('represents Standalone Movies as Title Batches without falsely merging unrelated movies, and keeps unresolved placeholders distinct', () => {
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
    expect(groups).toHaveLength(4);

    const opp = groups.find((g) => g.batchName === 'Oppenheimer (2023)')!;
    expect(opp.hierarchyKind).toBe('movie');
    expect(opp.itemSummaryLabel).toBe('2 releases');
    expect(opp.subItems).toHaveLength(2);

    const inter = groups.find((g) => g.batchName === 'Interstellar (2014)')!;
    expect(inter.hierarchyKind).toBe('movie');
    expect(inter.itemSummaryLabel).toBe('1 movie');
    expect(inter.subItems).toHaveLength(1);

    const rawGeneral = groups.filter((g) => g.hierarchyKind === 'general');
    expect(rawGeneral).toHaveLength(2);
  });
});
