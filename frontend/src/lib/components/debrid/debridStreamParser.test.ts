import { describe, expect, it } from 'vitest';
import {
  formatDebridBadgeCode,
  isOpaquePluginUuid,
  normalizeDebridProviderName,
  parseDebridStreamMeta,
} from './debridStreamParser';

describe('debridStreamParser (DebridUI-inspired Stremio & Debrid intelligence)', () => {
  it('parses Torrentio instant-cached [RD+] multi-line 4K DV Atmos stream strings cleanly', () => {
    const raw = [
      '[RD+] Torrentio 4K',
      'Dune.Part.Two.2024.2160p.MA.WEB-DL.DDP5.1.Atmos.DV.HDR10.H.265-FLUX.mkv',
      '👤 142 💾 18.4 GB ⚙️ TorrentGalaxy',
      '🇬🇧 / 🇻🇳',
    ].join('\n');

    const meta = parseDebridStreamMeta(raw, 'Torrentio');
    expect(meta.debridProvider).toBe('Real-Debrid');
    expect(meta.debridBadgeCode).toBe('RD+');
    expect(meta.debridCacheState).toBe('instant');
    expect(meta.cleanTitle).toBe(
      'Dune.Part.Two.2024.2160p.MA.WEB-DL.DDP5.1.Atmos.DV.HDR10.H.265-FLUX.mkv',
    );
    expect(meta.extractedSeeders).toBe(142);
    expect(meta.extractedIndexer).toBe('TorrentGalaxy');
    expect(meta.extractedSizeBytes).toBe(Math.round(18.4 * 1024 ** 3));
    expect(meta.qualityTags).toEqual(
      expect.arrayContaining(['4K', 'DV', 'HDR', 'WEB-DL', 'HEVC', 'Atmos', 'DDP', 'VIE']),
    );
  });

  it('parses TorBox [TB+] instant-cached Comet / StremThru multi-line REMUX streams', () => {
    const raw = [
      '[TB+] ⚡ Comet 2160p',
      '📁 Oppenheimer (2023)',
      '📄 Oppenheimer.2023.2160p.UHD.BluRay.REMUX.HDR10+.HEVC.TrueHD.7.1.Atmos-FraMeSToR.mkv',
      '💾 72.5 GiB 👤 64 🔗 1337x',
    ].join('\n');

    const meta = parseDebridStreamMeta(raw, 'Comet');
    expect(meta.debridProvider).toBe('TorBox');
    expect(meta.debridBadgeCode).toBe('TB+');
    expect(meta.debridCacheState).toBe('instant');
    expect(meta.cleanTitle).toBe(
      'Oppenheimer.2023.2160p.UHD.BluRay.REMUX.HDR10+.HEVC.TrueHD.7.1.Atmos-FraMeSToR.mkv',
    );
    expect(meta.extractedSeeders).toBe(64);
    expect(meta.extractedIndexer).toBe('1337x');
    expect(meta.extractedSizeBytes).toBe(Math.round(72.5 * 1024 ** 3));
    expect(meta.qualityTags).toEqual(
      expect.arrayContaining(['4K', 'HDR10+', 'REMUX', 'HEVC', 'Atmos', 'TrueHD']),
    );
  });

  it('distinguishes uncached [RD download], [TB download], bare [AD], and ⏳ download-to-cloud streams', () => {
    const rdDownload = parseDebridStreamMeta(
      '[RD download] Torrentio 1080p\nSeverance.S02E01.1080p.WEB-DL.AV1.DTS-HD.mkv\n👤 19 💾 3.2 GB ⚙️ EZTV',
    );
    expect(rdDownload.debridProvider).toBe('Real-Debrid');
    expect(rdDownload.debridBadgeCode).toBe('RD');
    expect(rdDownload.debridCacheState).toBe('download');
    expect(rdDownload.cleanTitle).toBe('Severance.S02E01.1080p.WEB-DL.AV1.DTS-HD.mkv');
    expect(rdDownload.extractedIndexer).toBe('EZTV');
    expect(rdDownload.extractedSeeders).toBe(19);
    expect(rdDownload.qualityTags).toEqual(
      expect.arrayContaining(['1080p', 'WEB-DL', 'AV1', 'DTS-HD']),
    );

    const tbDownload = parseDebridStreamMeta(
      '[TB download] Shogun.S01E04.2160p.WEB-DL.DV.HEVC.mkv',
    );
    expect(tbDownload.debridProvider).toBe('TorBox');
    expect(tbDownload.debridBadgeCode).toBe('TB');
    expect(tbDownload.debridCacheState).toBe('download');
    expect(tbDownload.cleanTitle).toBe('Shogun.S01E04.2160p.WEB-DL.DV.HEVC.mkv');

    const adBare = parseDebridStreamMeta('[AD] Frieren.S01E12.1080p.BluRay.x265.mkv');
    expect(adBare.debridProvider).toBe('AllDebrid');
    expect(adBare.debridBadgeCode).toBe('AD');
    expect(adBare.debridCacheState).toBe('download');
    expect(adBare.cleanTitle).toBe('Frieren.S01E12.1080p.BluRay.x265.mkv');

    const hourglassMediaFusion = parseDebridStreamMeta(
      '⏳ MediaFusion 1080p\nSolo.Leveling.S02E03.1080p.WEBRip.x265.mkv\n👤 310 💾 1.4 GB 📡 Nyaa',
      'torbox',
    );
    expect(hourglassMediaFusion.debridProvider).toBe('TorBox');
    expect(hourglassMediaFusion.debridCacheState).toBe('download');
    expect(hourglassMediaFusion.extractedIndexer).toBe('Nyaa');
    expect(hourglassMediaFusion.extractedSeeders).toBe(310);
  });

  it('supports AllDebrid [AD+], Premiumize [PM+], Debrid-Link [DL+], EasyDebrid [ED+], Offcloud [OC+], and generic ⚡+ StremThru', () => {
    expect(parseDebridStreamMeta('[AD+] Movie.2024.1080p.WEB-DL.mkv')).toMatchObject({
      debridProvider: 'AllDebrid',
      debridBadgeCode: 'AD+',
      debridCacheState: 'instant',
      cleanTitle: 'Movie.2024.1080p.WEB-DL.mkv',
    });

    expect(parseDebridStreamMeta('[PM+] Movie.2024.1080p.WEB-DL.mkv')).toMatchObject({
      debridProvider: 'Premiumize',
      debridBadgeCode: 'PM+',
      debridCacheState: 'instant',
    });

    // Must detect [DL+] as Debrid-Link while NEVER false-matching WEB-DL on plain torrents!
    expect(parseDebridStreamMeta('[DL+] Movie.2024.1080p.WEB-DL.mkv')).toMatchObject({
      debridProvider: 'Debrid-Link',
      debridBadgeCode: 'DL+',
      debridCacheState: 'instant',
      cleanTitle: 'Movie.2024.1080p.WEB-DL.mkv',
    });

    expect(parseDebridStreamMeta('[ED+] Movie.2024.2160p.REMUX.mkv')).toMatchObject({
      debridProvider: 'EasyDebrid',
      debridBadgeCode: 'ED+',
      debridCacheState: 'instant',
    });

    expect(parseDebridStreamMeta('[OC+] Movie.2024.720p.WEBRip.mkv')).toMatchObject({
      debridProvider: 'Offcloud',
      debridBadgeCode: 'OC+',
      debridCacheState: 'instant',
    });

    expect(
      parseDebridStreamMeta('⚡+ StremThru\nThe.Matrix.1999.2160p.BluRay.REMUX.mkv', 'StremThru'),
    ).toMatchObject({
      debridProvider: 'Debrid',
      debridBadgeCode: 'DEBRID+',
      debridCacheState: 'instant',
      cleanTitle: 'The.Matrix.1999.2160p.BluRay.REMUX.mkv',
    });
  });

  it('keeps plain Fshare VIP and Torznab / anime release titles completely intact without false Debrid flags', () => {
    const fshare = parseDebridStreamMeta(
      'Stand.by.Me.Doraemon.2014.1080p.BluRay.x265.ViE.VietSub.mkv',
      'Fshare',
    );
    expect(fshare.debridProvider).toBeNull();
    expect(fshare.debridBadgeCode).toBeNull();
    expect(fshare.debridCacheState).toBe('unknown');
    expect(fshare.cleanTitle).toBe('Stand.by.Me.Doraemon.2014.1080p.BluRay.x265.ViE.VietSub.mkv');
    expect(fshare.qualityTags).toEqual(
      expect.arrayContaining(['1080p', 'BluRay', 'HEVC', 'VietDub', 'VietSub']),
    );

    const anime = parseDebridStreamMeta(
      '[SubsPlease] Sousou no Frieren - S01E05 (1080p) [A1B2C3D4].mkv',
      'Nyaa',
    );
    expect(anime.debridProvider).toBeNull();
    expect(anime.debridCacheState).toBe('unknown');
    expect(anime.cleanTitle).toBe('[SubsPlease] Sousou no Frieren - S01E05 (1080p) [A1B2C3D4].mkv');
    expect(anime.qualityTags).toContain('1080p');

    const webDlPlain = parseDebridStreamMeta(
      'Andor.S01E01.2160p.DSNP.WEB-DL.DDP5.1.Atmos.DV.MKV-xpost',
      'Prowlarr',
    );
    expect(webDlPlain.debridProvider).toBeNull();
    expect(webDlPlain.debridCacheState).toBe('unknown');
    expect(webDlPlain.qualityTags).toEqual(
      expect.arrayContaining(['4K', 'DV', 'WEB-DL', 'Atmos', 'DDP']),
    );
  });

  it('detects Vietnamese audio/subtitle markers (Thuyết Minh, Lồng Tiếng, TM, LT, VietDub, VietSub)', () => {
    const tmRelease = parseDebridStreamMeta('Mai.2024.2160p.WEB-DL.Thuyết Minh.Phụ Đề.HEVC.mkv');
    expect(tmRelease.qualityTags).toContain('VietDub');
    expect(tmRelease.qualityTags).toContain('VietSub');

    const codeRelease = parseDebridStreamMeta('Conan.Movie.27.2024.1080p.BluRay.LT.VietSub.mkv');
    expect(codeRelease.qualityTags).toContain('VietDub');
    expect(codeRelease.qualityTags).toContain('VietSub');
  });

  it('normalizes provider slugs and identifies opaque 32-char plugin UUIDs', () => {
    expect(normalizeDebridProviderName('torbox')).toBe('TorBox');
    expect(normalizeDebridProviderName('real-debrid')).toBe('Real-Debrid');
    expect(normalizeDebridProviderName('AllDebrid')).toBe('AllDebrid');
    expect(normalizeDebridProviderName('premiumize')).toBe('Premiumize');
    expect(normalizeDebridProviderName('debrid_link')).toBe('Debrid-Link');
    expect(normalizeDebridProviderName('easydebrid')).toBe('EasyDebrid');
    expect(normalizeDebridProviderName('offcloud')).toBe('Offcloud');
    expect(normalizeDebridProviderName('Prowlarr')).toBeNull();

    expect(formatDebridBadgeCode('TorBox', 'instant')).toBe('TB+');
    expect(formatDebridBadgeCode('Real-Debrid', 'download')).toBe('RD');
    expect(formatDebridBadgeCode(null, 'unknown')).toBeNull();

    expect(isOpaquePluginUuid('a1b2c3d4e5f60718293a4b5c6d7e8f90')).toBe(true);
    expect(isOpaquePluginUuid('TorrentGalaxy')).toBe(false);
  });

  it('handles single-line pipe/dot-joined Stremio backend stream titles cleanly', () => {
    const joined =
      '[TB+] Torrentio 4K | Dune.Part.Two.2024.2160p.WEB-DL.DV.Atmos.mkv · 👤 95 · 💾 16.8 GB · ⚙️ RARBG';
    const meta = parseDebridStreamMeta(joined, 'Torrentio');
    expect(meta.debridProvider).toBe('TorBox');
    expect(meta.debridBadgeCode).toBe('TB+');
    expect(meta.debridCacheState).toBe('instant');
    expect(meta.cleanTitle).toBe('Dune.Part.Two.2024.2160p.WEB-DL.DV.Atmos.mkv');
    expect(meta.extractedSeeders).toBe(95);
    expect(meta.extractedIndexer).toBe('RARBG');
    expect(meta.extractedSizeBytes).toBe(Math.round(16.8 * 1024 ** 3));
  });
});

it.each([
  ['Movie.VIE.SUB.1080p', ['VietSub']],
  ['Movie.ViE.DUB.1080p', ['VietDub']],
  ['Movie.VIE.SUB.VIE.DUB', ['VietDub', 'VietSub']],
  ['Movie.TMPH.Sub.Viet', ['VietDub', 'VietSub']],
  ['Movie.TVP.VS', ['VietDub', 'VietSub']],
  ['Movie.TMPD.Phụ.Đề', ['VietDub', 'VietSub']],
  ['Movie.Lồng.Tiếng', ['VietDub']],
  ['Movie.English.SUB-JadViE', []],
  ['Movie.🇻🇳', ['VIE']],
] as const)('classifies Vietnamese markers in %s', (title, expected) => {
  expect(parseDebridStreamMeta(title).structuredTags.filter(({ category }) => category === 'language').map(({ label }) => label)).toEqual(expected);
});
