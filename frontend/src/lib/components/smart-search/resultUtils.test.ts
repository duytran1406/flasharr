import { describe, expect, it } from 'vitest';
import type { SearchRowDto } from '$lib/api/generated/SearchRowDto';
import {
  adaptSearchRowToRaw,
  sourceTabs,
  classifyDeliveryTier,
  compactRejectionReason,
  enrichSmartSearchResponse,
  episodeReleaseRow,
  groupSearchRowsToLegacyResponse,
  humanizeQualityRung,
  humanizeRejectionReason,
  matchesSourceFilter,
  matchesReleaseTags,
  normalizeSearchResult,
  rankReleases,
  releaseSummary,
  resultBadges,
  resultSource,
  seasonCoverage,
  seasonPackageReleases,
  seasonReleaseView,
  type RawSearchResult,
  isSeasonPackSource,
  collectResultFiles,
  summarizeVerdict,
} from './resultUtils';

function makeRow(overrides: Partial<SearchRowDto> & { id: string; name: string }): SearchRowDto {
  return {
    coverage: { kind: 'movie' },
    quality: 1080,
    size_bytes: 2_147_483_648,
    seeders: null,
    cache: { kind: 'unknown' },
    candidates: [`cand-${overrides.id}`],
    sources: [],
    ...overrides,
  };
}

describe('smart-search resultUtils v3 adapter & DebridUI stream intelligence', () => {
  it('marks episodes with only rejected releases as missing', () => {
    const rejected = adaptSearchRowToRaw(
      makeRow({
        id: 'blocked',
        name: 'Show.S01E01',
        verdict: {
          accepted: false,
          total_score: 0,
          quality_rung: '1080p',
          source_tier: 'torrent',
          matched_traits: [],
          rejection_reasons: ['blocked'],
        },
      }),
    );
    expect(episodeReleaseRow(1, { episode_number: 1 }, [rejected], false).missing).toBe(true);
  });

  it('never renders TV seasons or unknown fill rate during movie searches', () => {
    const grouped = groupSearchRowsToLegacyResponse(
      [
        makeRow({
          id: 'ep-like',
          name: 'Spider-Man.Brand.New.Day.2026.S01E01.1080p.mkv',
          coverage: { kind: 'episodes', season: 1, episodes: [1] },
        }),
        makeRow({
          id: 'pack-like',
          name: 'Spider-Man.Brand.New.Day.2026.S01.1080p.mkv',
          coverage: { kind: 'season_pack', season: 1 },
        }),
      ],
      {},
      [],
      'movie',
    );
    expect(grouped.seasons).toEqual([]);
    expect(grouped.groups).toHaveLength(1);
    expect(grouped.groups[0].files).toHaveLength(2);
    expect(grouped.total_found).toBe(2);
  });

  it('does not count discovered extras outside canonical episode metadata', () => {
    const grouped = groupSearchRowsToLegacyResponse(
      [
        makeRow({
          id: 'extra',
          name: 'Show.S01E99',
          coverage: { kind: 'episodes', season: 1, episodes: [99] },
        }),
      ],
      {},
      [
        {
          season: 1,
          episode_metadata_known: true,
          episode_count: 2,
          episodes_grouped: [1, 3].map((episode_number) => ({ episode_number })),
        },
      ],
    );
    expect(seasonCoverage(grouped.seasons[0])).toMatchObject({
      total: 2,
      covered: 0,
      percent: 0,
      missing: 2,
    });
    expect(grouped.seasons[0].episode_numbers).toEqual([1, 3]);
  });

  it('groups explicit episodes across sources without counting pack labels as full seasons', () => {
    const rows = [
      makeRow({
        id: 'a',
        name: 'Show.S01E01E02',
        sources: ['fshare-catalog'],
        coverage: { kind: 'episodes', season: 1, episodes: [1, 2, 2] },
      }),
      makeRow({
        id: 'b',
        name: 'Show.S01E03',
        sources: ['tracker'],
        coverage: { kind: 'episodes', season: 1, episodes: [3] },
      }),
      makeRow({
        id: 'pack',
        name: 'Show.S01.Complete',
        coverage: { kind: 'season_pack', season: 1 },
      }),
      makeRow({ id: 'unknown', name: 'Show.Unsorted', coverage: { kind: 'unknown' } }),
    ];
    const metadata = [
      {
        season: 1,
        episode_count: 4,
        episode_metadata_known: true,
        episodes_grouped: [1, 2, 3, 4].map((n) => ({ episode_number: n, name: `Ep ${n}` })),
      },
    ];
    const grouped = groupSearchRowsToLegacyResponse(rows, {}, metadata);
    expect(grouped.seasons).toHaveLength(1);
    const season = grouped.seasons[0];
    expect(season.episodes_grouped?.map((ep) => ep.files?.length)).toEqual([1, 1, 1, 0]);
    expect(season.episodes_grouped?.[1].files?.[0].download_ref).toBe('cand-a');
    expect(grouped.groups[0].files[0].download_ref).toBe('cand-unknown');
    expect(collectResultFiles(grouped)).toHaveLength(4);
    expect(seasonCoverage(season)).toMatchObject({
      percent: 75,
      missing: 1,
      total: 4,
      sources: 2,
      unverifiedPacks: 1,
    });
    expect(seasonCoverage(season, 'fshare')).toMatchObject({ percent: 50, missing: 2 });
    expect(seasonCoverage(season, 'all', new Set(['S01E04']))).toMatchObject({
      percent: 100,
      missing: 0,
      existing: 1,
    });
    expect(seasonCoverage(groupSearchRowsToLegacyResponse(rows).seasons[0]).percent).toBeNull();
  });

  it('keeps rejected episodes out of fill rate and deduplicates multi-season packs', () => {
    const rejected = makeRow({
      id: 'bad',
      name: 'Show.S02E01',
      coverage: { kind: 'episodes', season: 2, episodes: [1] },
      verdict: {
        accepted: false,
        total_score: 0,
        quality_rung: null,
        source_tier: 'torrent',
        matched_traits: [],
        rejection_reasons: ['blocked'],
      },
    });
    const grouped = groupSearchRowsToLegacyResponse([
      rejected,
      makeRow({
        id: 'multi',
        name: 'Show.S01-S02',
        coverage: { kind: 'multi_season', seasons: [1, 2, 2] },
      }),
    ]);
    expect(grouped.seasons.map((s) => s.season)).toEqual([1, 2]);
    expect(collectResultFiles(grouped)).toHaveLength(2);
    expect(seasonCoverage(grouped.seasons[1])).toMatchObject({ covered: 0, unverifiedPacks: 1 });
  });

  it('normalizes fshare, debrid, and torrent identifiers in resultSource', () => {
    expect(resultSource({ result_source: 'fshare-catalog' })).toBe('fshare');
    expect(resultSource({ result_source: 'fshare_vip' })).toBe('fshare');
    expect(resultSource({ result_source: 'cached_debrid' })).toBe('debrid');
    expect(resultSource({ result_source: 'torbox', cached: true })).toBe('debrid');
    expect(resultSource({ result_source: 'torbox', cached: false })).toBe('torrent');
    expect(resultSource({ result_source: 'native_torrent' })).toBe('torrent');
    expect(resultSource({ result_source: 'real-debrid', cached: true })).toBe('debrid');
    expect(
      resultSource({
        result_source: 'stremio',
        name: '[RD+] Torrentio 4K\nDune.Part.Two.2024.2160p.WEB-DL.mkv',
      }),
    ).toBe('debrid');
  });

  it('classifies fshare-catalog, cached debrid, and plugin UUID torrent rows with readable labels', () => {
    const labels = {
      'fshare-catalog': 'Fshare',
      a1b2c3d4e5f60718293a4b5c6d7e8f90: 'Prowlarr',
      '00112233445566778899aabbccddeeff': 'Nyaa',
    };

    const fshareRow = makeRow({
      id: 'r-fshare',
      name: 'Stand.by.Me.Doraemon.2014.1080p.BluRay.ViE.mkv',
      sources: ['fshare-catalog'],
      verdict: {
        accepted: true,
        total_score: 1450,
        quality_rung: 'Bluray-1080p',
        source_tier: 'fshare_vip',
        matched_traits: [],
        rejection_reasons: [],
      },
    });

    const debridRow = makeRow({
      id: 'r-debrid',
      name: 'Stand.by.Me.Doraemon.2014.2160p.WEB-DL.mkv',
      quality: 2160,
      seeders: 42,
      cache: { kind: 'cached', provider: 'torbox' },
      sources: ['a1b2c3d4e5f60718293a4b5c6d7e8f90'],
      verdict: {
        accepted: true,
        total_score: 2100,
        quality_rung: 'WEBDL-2160p',
        source_tier: 'cached_debrid',
        matched_traits: [],
        rejection_reasons: [],
      },
    });

    const torrentRow = makeRow({
      id: 'r-torrent',
      name: '[SubsPlease] Doraemon - S01E05 (1080p).mkv',
      coverage: { kind: 'episodes', season: 1, episodes: [5] },
      seeders: 18,
      cache: { kind: 'not_cached' },
      sources: ['00112233445566778899aabbccddeeff'],
    });

    const rawFshare = adaptSearchRowToRaw(fshareRow, labels);
    expect(resultSource(rawFshare)).toBe('fshare');
    expect(rawFshare.provider).toBe('fshare');
    expect(rawFshare.quality).toBe('Bluray-1080p');
    expect(rawFshare.download_ref).toBe('cand-r-fshare');
    expect(normalizeSearchResult(rawFshare).vietdub).toBe(true);

    const rawDebrid = adaptSearchRowToRaw(debridRow, labels);
    expect(resultSource(rawDebrid)).toBe('debrid');
    expect(rawDebrid.cached).toBe(true);
    expect(rawDebrid.provider).toBe('torbox');
    expect(rawDebrid.debrid_badge).toBe('TB+');
    expect(rawDebrid.origin_indexer).toBe('Prowlarr');

    const rawTorrent = adaptSearchRowToRaw(torrentRow, labels);
    expect(resultSource(rawTorrent)).toBe('torrent');
    expect(rawTorrent.provider).toBe('Nyaa');
    expect(rawTorrent.indexer).toBe('Nyaa');
    expect(rawTorrent.quality).toBe('S01E05');
  });

  it('aggregates per-source counts so Smart Search tabs and filters work end-to-end', () => {
    const labels = {
      'fshare-catalog': 'Fshare',
      'p-prowlarr': 'Prowlarr',
      'p-yts': 'YTS',
    };
    const grouped = groupSearchRowsToLegacyResponse(
      [
        makeRow({ id: '1', name: 'Fshare.2014.1080p.mkv', sources: ['fshare-catalog'] }),
        makeRow({
          id: '2',
          name: 'Cached.2014.1080p.mkv',
          cache: { kind: 'cached', provider: 'torbox' },
          sources: ['p-prowlarr'],
        }),
        makeRow({ id: '3', name: 'TorrentA.2014.1080p.mkv', sources: ['p-prowlarr'] }),
        makeRow({ id: '4', name: 'TorrentB.2014.720p.mkv', sources: ['p-yts'] }),
        makeRow({
          id: '5',
          name: 'Public.Stream.1080p',
          delivery_kind: 'hls_stream',
          sources: ['web-stream'],
        }),
      ],
      labels,
    );

    expect(grouped.total_found).toBe(5);
    expect(grouped.sources).toEqual({
      fshare: 1,
      debrid: 1,
      torrent: 2,
      stream: 1,
    });
    expect(sourceTabs).toEqual([
      ['all', 'All'],
      ['torrent', 'Torrent'],
      ['debrid', 'Debrid'],
      ['stream', 'Stream'],
      ['fshare', 'Fshare'],
    ]);

    const files = grouped.groups[0].files;
    expect(files.filter((f) => matchesSourceFilter(f, 'fshare'))).toHaveLength(1);
    expect(files.filter((f) => matchesSourceFilter(f, 'debrid'))).toHaveLength(1);
    expect(files.filter((f) => matchesSourceFilter(f, 'torrent'))).toHaveLength(2);
    expect(files.filter((f) => matchesSourceFilter(f, 'stream'))).toHaveLength(1);
  });

  it('enriches multi-line Stremio Debrid streams with clean filenames, RD+/TB+ badges, and extracted telemetry', () => {
    const stremioRow = makeRow({
      id: 'r-stremio-rd',
      name: '[RD+] Torrentio 4K\nDune.Part.Two.2024.2160p.WEB-DL.DV.Atmos.H.265-FLUX.mkv\n👤 184 💾 18.5 GB ⚙️ TorrentGalaxy',
      quality: 0,
      size_bytes: null,
      seeders: null,
      cache: { kind: 'unknown' },
      sources: ['stremio-torrentio'],
    });

    const raw = adaptSearchRowToRaw(stremioRow, { 'stremio-torrentio': 'Torrentio' });
    expect(resultSource(raw)).toBe('debrid');
    expect(raw.name).toBe('Dune.Part.Two.2024.2160p.WEB-DL.DV.Atmos.H.265-FLUX.mkv');
    expect(raw.debrid_provider).toBe('Real-Debrid');
    expect(raw.debrid_badge).toBe('RD+');
    expect(raw.debrid_cache_state).toBe('instant');
    expect(raw.seeders).toBe(184);
    expect(raw.size).toBe(Math.round(18.5 * 1024 ** 3));
    expect(raw.origin_indexer).toBe('Torrentio · TorrentGalaxy');

    const summary = releaseSummary(raw);
    expect(summary.fit).toBe('RD+ · TorrentGalaxy');
    expect(summary.health).toBe('⚡ RD+ Instant');
    expect(summary.size).toBe('18.5 GB');
    expect(summary.quality).toContain('4K');
    expect(summary.quality).toContain('DV');

    const normalized = normalizeSearchResult(raw);
    expect(normalized.dolbyVision).toBe(true);
    const badges = resultBadges(normalized);
    expect(badges.some((b) => b.text === '⚡ RD+')).toBe(true);

    const displayResp = enrichSmartSearchResponse({ groups: [{ files: [raw] }] });
    expect(displayResp.groups?.[0]?.files?.[0]?.name).toBe(
      '[RD+] Dune.Part.Two.2024.2160p.WEB-DL.DV.Atmos.H.265-FLUX.mkv',
    );
    expect(displayResp.groups?.[0]?.files?.[0]?.raw_title).toContain('[RD+] Torrentio 4K');
  });

  it('classifies delivery speed tiers for Fshare VIP, Instant Debrid, Direct HTTP, and healthy vs low-seeder torrents', () => {
    const fshareTier = classifyDeliveryTier(
      { name: 'Movie.2025.2160p.WEB-DL.ViE.mkv', result_source: 'fshare' },
      {
        accepted: true,
        total_score: 315,
        quality_rung: 'WEBDL-2160p',
        source_tier: 'fshare_vip',
        matched_traits: [],
        rejection_reasons: [],
      },
    );
    expect(fshareTier.tier).toBe('fshare-vip');
    expect(fshareTier.badge).toBe('⚡ Fshare VIP Direct');
    expect(fshareTier.tone).toBe('gold');
    expect(fshareTier.isInstant).toBe(true);

    const debridTier = classifyDeliveryTier(
      {
        name: 'Movie.2025.2160p.WEB-DL.mkv',
        result_source: 'debrid',
        cached: true,
        debrid_provider: 'Real-Debrid',
        debrid_badge: 'RD+',
      },
      {
        accepted: true,
        total_score: 275,
        quality_rung: 'WEBDL-2160p',
        source_tier: 'cached_debrid',
        matched_traits: [],
        rejection_reasons: [],
      },
    );
    expect(debridTier.tier).toBe('instant-debrid');
    expect(debridTier.badge).toBe('⚡ Instant Debrid Cache');
    expect(debridTier.tone).toBe('mint');
    expect(debridTier.hint).toContain('Real-Debrid');
    expect(debridTier.isInstant).toBe(true);

    const directHttpTier = classifyDeliveryTier(
      { name: 'Movie.2025.1080p.mkv', result_source: 'direct_http' },
      {
        accepted: true,
        total_score: 120,
        quality_rung: 'WEBDL-1080p',
        source_tier: 'direct_http',
        matched_traits: [],
        rejection_reasons: [],
      },
    );
    expect(directHttpTier.tier).toBe('direct-http');
    expect(directHttpTier.badge).toBe('Direct HTTP');
    expect(directHttpTier.tone).toBe('cyan');

    const healthyTorrent = classifyDeliveryTier({
      name: 'Movie.2025.1080p.BluRay.mkv',
      result_source: 'torrent',
      seeders: 42,
    });
    expect(healthyTorrent.tier).toBe('torrent');
    expect(healthyTorrent.badge).toBe('Torrent · 42 seeders');
    expect(healthyTorrent.tone).toBe('purple');
    expect(healthyTorrent.lowSeeders).toBe(false);

    const lowSeederTorrent = classifyDeliveryTier({
      name: 'Movie.2025.1080p.BluRay.mkv',
      result_source: 'torrent',
      seeders: 1,
    });
    expect(lowSeederTorrent.badge).toBe('Torrent · 1 seeder');
    expect(lowSeederTorrent.tone).toBe('warn');
    expect(lowSeederTorrent.lowSeeders).toBe(true);
    expect(lowSeederTorrent.hint).toContain('Low seeders');
  });

  it('builds explainable Recommended, Quality Upgrade, Matches Profile, and Rejected verdict summaries', () => {
    const file = {
      name: 'Dune.Part.Two.2024.2160p.WEB-DL.HDR10Plus.Atmos.mkv',
      result_source: 'debrid',
      cached: true,
    };
    const richVerdict = {
      accepted: true,
      total_score: 275,
      quality_rung: 'WEBDL-2160p',
      source_tier: 'cached_debrid',
      matched_traits: [
        { label: 'WEBDL-2160p', points: 170 },
        { label: 'HDR10+', points: 45 },
        { label: 'Atmos', points: 30 },
        { label: 'Cached Debrid', points: 30 },
      ],
      rejection_reasons: [],
    };

    const rec = summarizeVerdict(file, richVerdict, 1);
    expect(rec?.kind).toBe('recommended');
    expect(rec?.label).toBe('Recommended');
    expect(rec?.pillText).toBe('★ Recommended · 275 pts');
    expect(rec?.primaryReason).toBe('4K WEB-DL · HDR10+ · Atmos · Instant Debrid Cache');
    expect(rec?.positives).toHaveLength(4);

    const upg = summarizeVerdict(file, richVerdict, 2);
    expect(upg?.kind).toBe('upgrade');
    expect(upg?.label).toBe('Quality Upgrade');
    expect(upg?.pillText).toBe('↑ Upgrade · 275 pts');

    const standard = summarizeVerdict(
      { name: 'Movie.2024.1080p.WEBDL.mkv', result_source: 'torrent', seeders: 24 },
      {
        accepted: true,
        total_score: 120,
        quality_rung: 'WEBDL-1080p',
        source_tier: 'native_torrent',
        matched_traits: [{ label: 'WEBDL-1080p', points: 120 }],
        rejection_reasons: [],
      },
      3,
    );
    expect(standard?.kind).toBe('eligible');
    expect(standard?.label).toBe('Matches Profile');
    expect(standard?.pillText).toBe('Matches Profile · 120 pts');

    const rejected = summarizeVerdict(
      { name: 'Movie.2024.CAM.mkv', result_source: 'torrent', seeders: 8 },
      {
        accepted: false,
        total_score: -9990,
        quality_rung: 'CAM',
        source_tier: 'native_torrent',
        matched_traits: [{ label: 'LQ / CAM', points: -10000 }],
        rejection_reasons: [
          'Cutoff already met (Bluray-1080p)',
          'Blocklisted (btih:0123456789abcdef0123456789abcdef01234567)',
          'Custom score -10000 below minimum 0',
        ],
      },
      4,
    );
    expect(rejected?.kind).toBe('rejected');
    expect(rejected?.pillText).toBe('Rejected · Below profile cutoff');
    expect(rejected?.primaryReason).toBe('Below profile cutoff — 1080p Blu-ray is already on disk');
    expect(rejected?.negatives[0]?.formattedPoints).toBe('-10000');
    expect(rejected?.rejections[1]).not.toContain('btih:');
    expect(rejected?.rejections[2]).toContain('Blocked by TRaSH / Custom Format rule');
  });

  it('humanizes backend rejection reasons and ranks accepted verdicts ahead of rejected ones', () => {
    expect(humanizeQualityRung('Remux-2160p')).toBe('4K Blu-ray Remux');
    expect(humanizeRejectionReason('Quality CAM not allowed by profile')).toBe(
      'CAM is turned off in your Quality Profile',
    );
    expect(compactRejectionReason('Blocklisted (btih:deadbeef)')).toBe('Blocklisted release');
    expect(humanizeRejectionReason('Size below bitrate floor (0.8 GiB < 1.5 GiB for 120m)')).toBe(
      'File size is below minimum quality bitrate (0.8 GiB < 1.5 GiB for 120m)',
    );
    expect(humanizeRejectionReason('Would downgrade quality (Bluray-2160p -> WEBDL-1080p)')).toBe(
      'Lower quality than existing file (4K Blu-ray → 1080p WEB-DL)',
    );

    const ranked = rankReleases([
      {
        name: 'Blocklisted.4K.Remux.mkv',
        inspection_score: 500,
        verdict: {
          accepted: false,
          total_score: 500,
          quality_rung: 'Remux-2160p',
          source_tier: 'cached_debrid',
          matched_traits: [],
          rejection_reasons: ['Blocklisted (btih:abc)'],
        },
      },
      {
        name: 'Clean.1080p.WEBDL.mkv',
        inspection_score: 140,
        verdict: {
          accepted: true,
          total_score: 140,
          quality_rung: 'WEBDL-1080p',
          source_tier: 'fshare_vip',
          matched_traits: [],
          rejection_reasons: [],
        },
      },
    ]);

    expect(ranked[0]?.name).toBe('Clean.1080p.WEBDL.mkv');
    expect(ranked[1]?.name).toBe('Blocklisted.4K.Remux.mkv');
  });

  it.each([2, 9])('keeps Grab full pack scoped to season %i with only E01 known', (season) => {
    const name = `Show.S0${season}E01.mkv`;
    const result = makeRow({
      id: 'pack',
      name: 'Show Complete',
      coverage: { kind: 'multi_season', seasons: [2, 9] },
      cache: { kind: 'cached', provider: 'torbox' },
      files: [{ name, path: `Show/${name}`, size_bytes: 100, file_id: 1, season, episodes: [1] }],
    });
    const grouped = groupSearchRowsToLegacyResponse([result], {}, [], 'tv');
    const group = grouped.seasons.find((s) => s.season === season)!;
    const [pack] = seasonPackageReleases(group, 'all');
    expect(pack._grabTarget).toEqual({ kind: 'season', season });
    expect(pack.download_ref).toBe('cand-pack');
    expect(pack.file_idx).toBeUndefined();
    expect(pack.coveredEpisodes).toEqual([1]);
    expect(seasonPackageReleases(group, 'all', 1)[0].file_idx).toBe(1);
  });

  it('retains the exact file and season for a seasonless episode inside an S03 pack', () => {
    const file = { name: '07.mkv', path: 'Summer Vacation/07.mkv', episodes: [7], size_bytes: 100 };
    const pack = makeRow({
      id: 'erai',
      name: 'Chis.Sweet.Adventure.S03.1080p',
      coverage: { kind: 'season_pack', season: 3 },
      files: [file],
      sources: ['torbox-1'],
      cache: { kind: 'cached', provider: 'torbox-1' },
    });
    const { seasons } = groupSearchRowsToLegacyResponse([pack], { 'torbox-1': 'TorBox' }, []);
    expect(seasons[0].packages?.[0].episodeFiles?.[7]?.packFiles).toEqual([{ ...file, season: 3 }]);
  });

  it('counts verified pack manifest episodes in seasonCoverage while exposing gaps', () => {
    const grouped = groupSearchRowsToLegacyResponse(
      [
        makeRow({
          id: 'spidey-s01',
          name: 'Marvels Spidey And His Amazing Friends S01 VIE.DUB 1080p HULU WEBRip DDP5 1 x264-LAZY',
          coverage: { kind: 'season_pack', season: 1 },
          cache: { kind: 'cached', provider: 'torbox-1' },
          sources: ['torbox-1'],
          files: [
            {
              name: 'Marvels.Spidey.S01E01.VIE.SUB.1080p.mkv',
              path: 'Marvels.Spidey.S01.VIE.DUB/Marvels.Spidey.S01E01.VIE.SUB.1080p.mkv',
              size_bytes: 950_000_000,
              file_id: 0,
              season: 1,
              episodes: [1],
            },
            {
              name: 'Marvels.Spidey.S01E02.1080p.mkv',
              path: 'Marvels.Spidey.S01/Marvels.Spidey.S01E02.1080p.mkv',
              size_bytes: 920_000_000,
              file_id: 1,
              season: 1,
              episodes: [2],
            },
          ],
        }),
        makeRow({
          id: 'unverified-s01',
          name: 'Marvels.Spidey.S01.720p.WEBRip',
          coverage: { kind: 'season_pack', season: 1 },
          sources: ['prowlarr'],
        }),
      ],
      { 'torbox-1': 'TorBox', prowlarr: 'Prowlarr' },
      [
        {
          season: 1,
          episode_count: 4,
          episode_metadata_known: true,
          episodes_grouped: [1, 2, 3, 4].map((episode_number) => ({ episode_number })),
        },
      ],
    );

    const season = grouped.seasons[0];
    expect(season.packages).toHaveLength(2);
    expect(season.packages![0].coveredEpisodes).toEqual([1, 2]);
    expect(season.packages![0].packFiles).toHaveLength(2);
    expect(season.packages![0].episodeFiles?.[1]?.file_idx).toBe(0);
    expect(season.packages![1].coveredEpisodes).toEqual([]);
    const dubbed = seasonReleaseView(season, 'debrid', ['VIE.DUB']);
    expect(dubbed.packages[0].packFiles).toHaveLength(2);
    expect(dubbed.episodes).toEqual([]);
    expect(
      seasonReleaseView(season, 'debrid', ['VIE.SUB']).episodes[0]?.releases[0]?.file_idx,
    ).toBe(0);

    const cov = seasonCoverage(season, 'all', new Set(['S01E03']));
    expect(cov.covered).toBe(2);
    expect(cov.existing).toBe(1);
    expect(cov.ready).toBe(3);
    expect(cov.missing).toBe(1);
    expect(cov.unverifiedPacks).toBe(1);
  });

  it('restricts season packages to torrent and debrid sources, excluding fshare', () => {
    expect(isSeasonPackSource({ provider: 'torrent', result_source: 'torrent' })).toBe(true);
    expect(isSeasonPackSource({ provider: 'torbox', result_source: 'debrid', cached: true })).toBe(
      true,
    );
    expect(isSeasonPackSource({ provider: 'fshare', result_source: 'fshare' })).toBe(false);

    const grouped = groupSearchRowsToLegacyResponse(
      [
        makeRow({
          id: 'fs-pack',
          name: 'Show S01 Complete',
          coverage: { kind: 'season_pack', season: 1 },
          sources: ['fshare'],
        }),
        makeRow({
          id: 'tor-pack',
          name: 'Show.S01.1080p.WEB-DL',
          coverage: { kind: 'season_pack', season: 1 },
          sources: ['prowlarr'],
        }),
      ],
      { fshare: 'Fshare', prowlarr: 'Prowlarr' },
      [{ season: 1, episode_count: 4, episode_metadata_known: true, episodes_grouped: [] }],
    );

    expect(grouped.seasons[0].packages).toHaveLength(1);
    expect(grouped.seasons[0].packages![0].result!.download_ref).toBe('cand-tor-pack');
    expect(grouped.groups[0].files.map((f) => f.download_ref)).toEqual(['cand-fs-pack']);
  });

  it('narrows single-episode searches strictly to the target episode and excludes packs and siblings', () => {
    const grouped = groupSearchRowsToLegacyResponse(
      [
        makeRow({
          id: 'ep2',
          name: 'Show.S01E02.1080p.WEB-DL.mkv',
          coverage: { kind: 'episodes', season: 1, episodes: [2] },
          sources: ['fshare'],
        }),
        makeRow({
          id: 'ep3',
          name: 'Show.S01E03.1080p.WEB-DL.mkv',
          coverage: { kind: 'episodes', season: 1, episodes: [3] },
          sources: ['prowlarr'],
        }),
        makeRow({
          id: 'ep1-2',
          name: 'Show.S01E01E02.1080p.WEB-DL.mkv',
          coverage: { kind: 'episodes', season: 1, episodes: [1, 2] },
          sources: ['prowlarr'],
        }),
        makeRow({
          id: 'pack',
          name: 'Show.S01.Complete.1080p.WEB-DL',
          coverage: { kind: 'season_pack', season: 1 },
          sources: ['prowlarr'],
        }),
        makeRow({
          id: 'multi',
          name: 'Show.S01-S02.1080p.WEB-DL',
          coverage: { kind: 'multi_season', seasons: [1, 2] },
          sources: ['prowlarr'],
        }),
        makeRow({
          id: 'unk',
          name: 'Show.Extra.mkv',
          coverage: { kind: 'unknown' },
          sources: ['fshare'],
        }),
      ],
      { fshare: 'Fshare', prowlarr: 'Prowlarr' },
      [
        {
          season: 1,
          episode_count: 10,
          episode_metadata_known: true,
          episodes_grouped: [1, 2, 3].map((n) => ({ episode_number: n, name: `Ep ${n}` })),
        },
        {
          season: 2,
          episode_count: 5,
          episode_metadata_known: true,
          episodes_grouped: [{ episode_number: 1, name: 'S2 Ep 1' }],
        },
      ],
      'tv',
      { season: 1, episode: 2 },
    );

    expect(grouped.seasons).toHaveLength(1);
    expect(grouped.seasons[0].packages).toEqual([]);
    expect(grouped.seasons[0].episodes_grouped?.map((ep) => ep.episode_number)).toEqual([2]);
    expect(grouped.seasons[0].episodes_grouped?.[0].files?.map((f) => f.download_ref)).toEqual([
      'cand-ep2',
      'cand-ep1-2',
    ]);
    expect(grouped.groups).toEqual([]);
    expect(grouped.total_found).toBe(2);
    expect(grouped.sources).toEqual({ fshare: 1, torrent: 1 });
  });
});

it('sorts known sizes and seeders before unknown values without mutating the ranked candidates', () => {
  const rows = [
    { name: 'Unknown', size: 0, inspection_score: 40 },
    { name: 'Large', size_bytes: 200, seeders: 3, inspection_score: 30 },
    { name: 'Small', size: 100, seeders: 0, inspection_score: 20 },
    { name: 'Equal', size: 200, seeders: 9, inspection_score: 10 },
  ];
  const names = (results: RawSearchResult[]) => results.map(({ name }) => name);
  expect(names(rankReleases(rows))).toEqual(['Unknown', 'Large', 'Small', 'Equal']);
  expect(names(rankReleases(rows, 'size-asc'))).toEqual(['Small', 'Large', 'Equal', 'Unknown']);
  expect(names(rankReleases(rows, 'size-desc'))).toEqual(['Large', 'Equal', 'Small', 'Unknown']);
  expect(names(rankReleases(rows, 'seeders'))).toEqual(['Equal', 'Large', 'Small', 'Unknown']);
  expect(names(rows)).toEqual(['Unknown', 'Large', 'Small', 'Equal']);
});

it('filters episode and pack release options by tag and source without narrowing coverage or manifests', () => {
  const dubbed = { name: 'Dubbed', vietdub: true, result_source: 'torrent' };
  const sub = { name: 'Subtitled', quality_tags: ['viet_sub'], result_source: 'torrent' };
  const fshareSub = { name: 'Episode.Phụ đề', result_source: 'fshare' };
  const file = { name: 'Episode 4', path: 'Episode 4', size_bytes: 42, episodes: [4], file_id: 7 };
  const season = {
    season: 1,
    episode_numbers: [1, 2, 3, 4],
    packages: [
      {
        result: { ...dubbed, size: 100 },
        coveredEpisodes: [4],
        episodeFiles: { 4: { ...sub, size: 42, file_idx: 7, download_ref: 'pack' } },
        packFiles: [file],
      },
    ],
    episodes_grouped: [
      { episode_number: 1, files: [fshareSub, dubbed] },
      { episode_number: 2, files: [] },
      { episode_number: 3, files: [sub] },
      { episode_number: 4, files: [] },
    ],
  };
  expect(matchesReleaseTags(fshareSub, ['VIE.SUB'])).toBe(true);
  expect(matchesReleaseTags({ name: 'English.Subtitles' }, ['VIE.SUB'])).toBe(false);
  const subtitleView = seasonReleaseView(season, 'torrent', ['VIE.SUB']);
  expect(subtitleView.packages).toEqual([]);
  expect(subtitleView.episodes.map(({ ep }) => ep.episode_number)).toEqual([3, 4]);
  expect(subtitleView.episodes[1]?.releases).toMatchObject([{ file_idx: 7, download_ref: 'pack' }]);
  expect(
    seasonReleaseView(season, 'fshare', ['VIE.SUB']).episodes.map(({ ep }) => ep.episode_number),
  ).toEqual([1]);
  expect(seasonReleaseView(season, 'all', ['VIE.DUB']).packages[0]).toMatchObject({
    packageSelection: true,
    packFiles: [file],
    coveredEpisodes: [4],
  });
  expect(seasonReleaseView(season, 'all', ['VIE.DUB'], 'recommended', 1).packages).toEqual([]);
  expect(seasonCoverage(subtitleView.season).missing).toBe(1);
  expect(seasonReleaseView(season, 'all').episodes).toHaveLength(4);
});

it('matches every selected tag without treating generic subs or VIE.SUB as a dub', () => {
  const file = { name: 'Movie.VIE.SUB.1080p.WEB-DL', quality_tags: ['AV1'] };
  expect(matchesReleaseTags(file, ['VIE.SUB', '1080p', 'WEB-DL', 'AV1'])).toBe(true);
  expect(matchesReleaseTags(file, ['VIE.DUB'])).toBe(false);
  expect(matchesReleaseTags({ name: 'Movie.SUB.1080p' }, ['VIE.SUB'])).toBe(false);
});

it('sorts by profile verdict score, including zero and rejected scores, not inspection score', () => {
  const verdict = {
    accepted: true,
    total_score: 0,
    quality_rung: null,
    source_tier: 'torrent',
    matched_traits: [],
    rejection_reasons: [],
  };
  const rows: RawSearchResult[] = [
    { name: 'No verdict', inspection_score: 100 },
    { name: 'Zero', verdict },
    { name: 'Rejected', verdict: { ...verdict, accepted: false, total_score: -20 } },
    { name: 'Higher', verdict: { ...verdict, total_score: 40 } },
  ];
  expect(rankReleases(rows, 'profile').map(({ name }) => name)).toEqual([
    'Higher',
    'Zero',
    'Rejected',
    'No verdict',
  ]);
});
