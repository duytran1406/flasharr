import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import mediaTracksBadgesSrc from '$lib/components/subtitles/MediaTracksBadges.svelte?raw';
import subtitleModalSrc from '$lib/components/subtitles/SubtitleModal.svelte?raw';
import subtitlesStoreSrc from '$lib/stores/subtitles.svelte.ts?raw';
import seriesPageSrc from '../../../routes/library/series/[id]/+page.svelte?raw';
import moviePageSrc from '../../../routes/movie/[id]/+page.svelte?raw';

import { configureClient, resetClient } from '$lib/api/client';
import type { FileMediaTracksResponse } from '$lib/api/generated/FileMediaTracksResponse';
import type { SubtitleCandidateDto } from '$lib/api/generated/SubtitleCandidateDto';
import type { SubtitleEnsureOutcomeDto } from '$lib/api/generated/SubtitleEnsureOutcomeDto';
import type { SubtitleRecordDto } from '$lib/api/generated/SubtitleRecordDto';
import {
  formatProviderName,
  normalizeSubtitleLang,
  SubtitlesStore,
  subtitleCandidateKey,
  summarizeMediaTracks,
} from '$lib/stores/subtitles.svelte';
import { apiError, json, mockServer } from '$lib/testing/mockServer';

function makeFileTracks(overrides: Partial<FileMediaTracksResponse> = {}): FileMediaTracksResponse {
  return {
    file_id: 42,
    relative_path: 'Movies/Dune.Part.Two.2024/Dune.Part.Two.2024.2160p.WEB-DL.DV.HEVC.mkv',
    size_bytes: 18_500_000_000,
    quality_name: 'WEBDL-2160p',
    probe: {
      container: 'matroska',
      video_tracks: [
        {
          codec: 'HEVC',
          width: 3840,
          height: 1606,
          hdr_hint: 'DolbyVision',
        },
      ],
      audio_tracks: [
        {
          codec: 'TrueHD',
          channels: 8,
          language: 'eng',
          title: 'Atmos 7.1',
        },
        {
          codec: 'EAC3',
          channels: 6,
          language: 'vie',
          title: 'Vietnamese 5.1',
        },
      ],
      subtitle_tracks: [
        {
          codec: 'SRT',
          language: 'eng',
          title: 'English',
          forced: false,
          hearing_impaired: false,
        },
      ],
    },
    subtitles: [
      {
        id: 1,
        file_id: 42,
        language: 'en',
        format: 'embedded',
        path: null,
        provider: null,
        score: 100,
        hearing_impaired: false,
        forced: false,
        created_at: 1_700_000_000_000,
      },
    ],
    ...overrides,
  };
}

function makeCandidate(overrides: Partial<SubtitleCandidateDto> = {}): SubtitleCandidateDto {
  return {
    provider: 'opensubtitles',
    download_id: 'dl-vi-99',
    language: 'vi',
    release_name: 'Dune.Part.Two.2024.2160p.WEB-DL.DDP5.1.Atmos.DV.MKV-FLUX',
    format: 'srt',
    hearing_impaired: false,
    forced: false,
    download_count: 1480,
    hash_matched: true,
    score: 345,
    breakdown: {
      hash_bonus: 200,
      episode_bonus: 0,
      release_overlap_bonus: 110,
      format_bonus: 20,
      hearing_impaired_adjustment: 0,
      forced_penalty: 0,
      popularity_bonus: 15,
    },
    ...overrides,
  };
}

describe('SubtitlesStore & media probe stream summaries (KR5.2)', () => {
  let store: SubtitlesStore;

  beforeEach(() => {
    resetClient();
    store = new SubtitlesStore();
  });

  afterEach(() => {
    store.reset();
    resetClient();
  });

  describe('loadFileTracks (GET /api/subtitles/file/:file_id)', () => {
    it('fetches and caches probed tracks per file_id and supports force reload', async () => {
      let fetchCount = 0;
      const server = mockServer({
        'GET /api/subtitles/file/42': () => {
          fetchCount += 1;
          return json(
            200,
            makeFileTracks({
              quality_name: fetchCount === 1 ? 'WEBDL-1080p' : 'Remux-2160p',
            }),
          );
        },
      });
      configureClient({ fetch: server.fetch });

      const first = await store.loadFileTracks(42);
      expect(first?.quality_name).toBe('WEBDL-1080p');
      expect(store.getFileTracks(42)?.quality_name).toBe('WEBDL-1080p');
      expect(store.isFileLoading(42)).toBe(false);
      expect(store.getFileError(42)).toBeNull();
      expect(server.calls).toHaveLength(1);

      // Cached hit makes zero network calls
      const cached = await store.loadFileTracks(42);
      expect(cached?.quality_name).toBe('WEBDL-1080p');
      expect(server.calls).toHaveLength(1);

      // Force reload bypasses cache
      const refreshed = await store.loadFileTracks(42, { force: true });
      expect(refreshed?.quality_name).toBe('Remux-2160p');
      expect(store.getFileTracks(42)?.quality_name).toBe('Remux-2160p');
      expect(server.calls).toHaveLength(2);
    });

    it('deduplicates concurrent requests for the same file_id and handles >6 parallel files', async () => {
      const routes: Record<string, ReturnType<typeof json>> = {};
      for (let id = 1; id <= 9; id += 1) {
        routes[`GET /api/subtitles/file/${id}`] = json(200, makeFileTracks({ file_id: id }));
      }
      const server = mockServer(routes);
      configureClient({ fetch: server.fetch });

      const [dupA, dupB] = await Promise.all([store.loadFileTracks(1), store.loadFileTracks(1)]);
      expect(dupA?.file_id).toBe(1);
      expect(dupB?.file_id).toBe(1);
      expect(server.calls).toHaveLength(1);

      const batch = await Promise.all(
        [2, 3, 4, 5, 6, 7, 8, 9].map((fileId) => store.loadFileTracks(fileId)),
      );
      expect(batch.map((b) => b?.file_id)).toEqual([2, 3, 4, 5, 6, 7, 8, 9]);
      expect(server.calls).toHaveLength(9);
    });

    it('records per-file error state on HTTP failure and ignores invalid file_id', async () => {
      const server = mockServer({
        'GET /api/subtitles/file/999': apiError(404, 'not_found', 'Catalog file 999 not found.'),
      });
      configureClient({ fetch: server.fetch });

      expect(await store.loadFileTracks(0)).toBeNull();
      expect(server.calls).toHaveLength(0);

      const missing = await store.loadFileTracks(999);
      expect(missing).toBeNull();
      expect(store.getFileError(999)).toContain('Catalog file 999 not found');
      expect(store.isFileLoading(999)).toBe(false);
    });
  });

  describe('searchSubtitles (POST /api/subtitles/search)', () => {
    it('searches by file_id, movie_id, or series_id and defaults empty languages to vi+en', async () => {
      const candidateVi = makeCandidate({ provider: 'opensubtitles', language: 'vi', score: 345 });
      const candidateEn = makeCandidate({
        provider: 'subdl',
        download_id: 'subdl-en-1',
        language: 'en',
        format: 'ass',
        hearing_impaired: true,
        score: 290,
      });
      const server = mockServer({
        'POST /api/subtitles/search': json(200, [candidateVi, candidateEn]),
      });
      configureClient({ fetch: server.fetch });

      const byFile = await store.searchSubtitles({
        file_id: 42,
        languages: [],
        include_hearing_impaired: true,
      });
      expect(byFile).toHaveLength(2);
      expect(store.candidates).toHaveLength(2);
      expect(store.hasSearched).toBe(true);
      expect(store.searching).toBe(false);
      expect(server.calls[0]).toMatchObject({
        method: 'POST',
        path: '/api/subtitles/search',
        body: {
          file_id: 42,
          languages: ['vi', 'en'],
          include_hearing_impaired: true,
        },
      });

      await store.searchSubtitles({
        movie_id: 77,
        languages: ['vi'],
        include_hearing_impaired: false,
      });
      expect(server.calls[1].body).toMatchObject({
        movie_id: 77,
        languages: ['vi'],
        include_hearing_impaired: false,
      });

      await store.searchSubtitles({
        series_id: 15,
        season: 2,
        episode: 4,
        languages: ['en'],
      });
      expect(server.calls[2].body).toMatchObject({
        series_id: 15,
        season: 2,
        episode: 4,
        languages: ['en'],
      });
    });

    it('captures searchError and resets candidates when search fails', async () => {
      const server = mockServer({
        'POST /api/subtitles/search': apiError(502, 'provider_error', 'OpenSubtitles timed out'),
      });
      configureClient({ fetch: server.fetch });

      const results = await store.searchSubtitles({ file_id: 42, languages: ['vi', 'en'] });
      expect(results).toEqual([]);
      expect(store.candidates).toEqual([]);
      expect(store.hasSearched).toBe(true);
      expect(store.searchError).toContain('OpenSubtitles timed out');
      expect(store.searching).toBe(false);
    });
  });

  describe('downloadSubtitle & downloadCandidate (POST /api/subtitles/download)', () => {
    it('downloads a sidecar and reactively updates cached file subtitles', async () => {
      const downloadedRecord: SubtitleRecordDto = {
        id: 108,
        file_id: 42,
        language: 'vi',
        format: 'srt',
        path: '/media/movies/Dune.Part.Two.2024/Dune.Part.Two.2024.vi.srt',
        provider: 'opensubtitles',
        score: 345,
        hearing_impaired: false,
        forced: false,
        created_at: 1_700_000_005_000,
      };
      const server = mockServer({
        'GET /api/subtitles/file/42': json(200, makeFileTracks()),
        'POST /api/subtitles/download': json(200, downloadedRecord),
      });
      configureClient({ fetch: server.fetch });

      await store.loadFileTracks(42);
      const beforeSummary = summarizeMediaTracks(store.getFileTracks(42));
      expect(beforeSummary.vi.kind).toBe('missing');
      expect(beforeSummary.en.kind).toBe('embedded');

      const candidate = makeCandidate();
      const record = await store.downloadCandidate(42, candidate);
      expect(record).toEqual(downloadedRecord);
      expect(store.downloadingKey).toBeNull();
      expect(store.downloadError).toBeNull();
      expect(store.isCandidateDownloaded(42, candidate)).toBe(true);
      expect(server.calls[1]).toMatchObject({
        method: 'POST',
        path: '/api/subtitles/download',
        body: {
          file_id: 42,
          provider: 'opensubtitles',
          download_id: 'dl-vi-99',
          language: 'vi',
          format: 'srt',
          hash_matched: true,
        },
      });

      const afterSummary = summarizeMediaTracks(store.getFileTracks(42));
      expect(afterSummary.vi.kind).toBe('sidecar');
      expect(afterSummary.vi.badgeText).toBe('VI .srt');
      expect(afterSummary.en.kind).toBe('embedded');
    });

    it('captures downloadError when sidecar download fails', async () => {
      const server = mockServer({
        'POST /api/subtitles/download': apiError(422, 'invalid', 'Malformed SRT payload rejected'),
      });
      configureClient({ fetch: server.fetch });

      const candidate = makeCandidate({ provider: 'podnapisi', download_id: 'bad-1' });
      const record = await store.downloadCandidate(42, candidate);
      expect(record).toBeNull();
      expect(store.downloadError).toContain('Malformed SRT payload rejected');
      expect(store.downloadingKey).toBeNull();
      expect(store.isCandidateDownloaded(42, candidate)).toBe(false);
    });
  });

  describe('autoFetchForFile (POST /api/subtitles/auto/:file_id)', () => {
    it('records per-language outcomes and merges newly downloaded sidecars into cache', async () => {
      const outcomes: SubtitleEnsureOutcomeDto[] = [
        {
          status: 'downloaded',
          language: 'vi',
          path: '/media/movies/Dune.Part.Two.2024/Dune.Part.Two.2024.vi.ass',
          format: 'ass',
          provider: 'subdl',
          score: 310,
          record_id: 501,
        },
        {
          status: 'already_embedded',
          language: 'en',
        },
      ];
      const server = mockServer({
        'GET /api/subtitles/file/42': json(200, makeFileTracks()),
        'POST /api/subtitles/auto/42': json(200, outcomes),
      });
      configureClient({ fetch: server.fetch });

      await store.loadFileTracks(42);
      const result = await store.autoFetchForFile(42, {
        languages: ['vi', 'en'],
        include_hearing_impaired: false,
        force: false,
      });

      expect(result).toEqual(outcomes);
      expect(store.getAutoOutcomes(42)).toEqual(outcomes);
      expect(store.isAutoFetching(42)).toBe(false);
      expect(store.getAutoFetchError(42)).toBeNull();

      const updatedSummary = summarizeMediaTracks(store.getFileTracks(42));
      expect(updatedSummary.vi.kind).toBe('sidecar');
      expect(updatedSummary.vi.badgeText).toBe('VI .ass');
      expect(updatedSummary.en.kind).toBe('embedded');
      expect(updatedSummary.en.badgeText).toBe('EN EMB');
    });

    it('handles already_sidecar, missing outcomes, and HTTP errors cleanly', async () => {
      const outcomes: SubtitleEnsureOutcomeDto[] = [
        {
          status: 'already_sidecar',
          language: 'vi',
          path: '/media/tv/S01E01.vi.srt',
          format: 'srt',
        },
        {
          status: 'missing',
          language: 'en',
        },
      ];
      const server = mockServer({
        'POST /api/subtitles/auto/10': json(200, outcomes),
        'POST /api/subtitles/auto/11': apiError(500, 'internal', 'Disk full while writing sidecar'),
      });
      configureClient({ fetch: server.fetch });

      const ok = await store.autoFetchForFile(10);
      expect(ok).toEqual(outcomes);
      expect(server.calls[0].body).toEqual({
        languages: ['vi', 'en'],
        force: false,
        include_hearing_impaired: false,
      });

      const failed = await store.autoFetchForFile(11);
      expect(failed).toBeNull();
      expect(store.getAutoFetchError(11)).toContain('Disk full while writing sidecar');
      expect(store.isAutoFetching(11)).toBe(false);
    });
  });

  describe('stream & subtitle formatting helpers', () => {
    it('normalizes ISO-639-1, ISO-639-2, and BCP-47 language codes', () => {
      expect(normalizeSubtitleLang('vie')).toBe('vi');
      expect(normalizeSubtitleLang('vi-VN')).toBe('vi');
      expect(normalizeSubtitleLang('Vietnamese')).toBe('vi');
      expect(normalizeSubtitleLang('eng')).toBe('en');
      expect(normalizeSubtitleLang('en_US')).toBe('en');
      expect(normalizeSubtitleLang('und')).toBeNull();
      expect(normalizeSubtitleLang('')).toBeNull();
    });

    it('formats provider names and candidate keys deterministically', () => {
      expect(formatProviderName('opensubtitles')).toBe('OpenSubtitles');
      expect(formatProviderName('subdl')).toBe('Subdl');
      expect(formatProviderName('podnapisi')).toBe('Podnapisi');
      expect(formatProviderName('bazarr')).toBe('Bazarr');
      expect(
        subtitleCandidateKey({
          provider: 'OpenSubtitles',
          download_id: '9981',
          language: 'vie',
        }),
      ).toBe('opensubtitles:9981:vi');
    });

    it('summarizes 2160p/1080p, HEVC/AV1/H.264, DV/HDR10, EAC3/TrueHD, and embedded vs sidecar VI/EN badges', () => {
      const tracks = makeFileTracks({
        probe: {
          container: 'mp4',
          video_tracks: [{ codec: 'av01', width: 1920, height: 1080, hdr_hint: 'HDR10' }],
          audio_tracks: [
            { codec: 'ec-3', channels: 6, language: 'en-US', title: null },
            { codec: 'ec-3', channels: 6, language: 'eng', title: 'Duplicate EN 5.1' },
          ],
          subtitle_tracks: [
            {
              codec: 'tx3g',
              language: 'vie',
              title: 'Vietnamese',
              forced: false,
              hearing_impaired: false,
            },
          ],
        },
        subtitles: [
          {
            id: 10,
            file_id: 42,
            language: 'vi',
            format: 'srt',
            path: '/movies/film.vi.srt',
            provider: 'podnapisi',
            score: 260,
            hearing_impaired: false,
            forced: false,
            created_at: 1_700_000_000_000,
          },
          {
            id: 11,
            file_id: 42,
            language: 'en',
            format: 'ass',
            path: '/movies/film.en.ass',
            provider: 'subdl',
            score: 280,
            hearing_impaired: true,
            forced: false,
            created_at: 1_700_000_000_000,
          },
        ],
      });

      const summary = summarizeMediaTracks(tracks);
      expect(summary.containerLabel).toBe('MP4');
      expect(summary.resolution).toBe('1080p');
      expect(summary.videoCodec).toBe('AV1');
      expect(summary.hdrBadge).toBe('HDR10');
      expect(summary.audioBadges).toEqual([
        {
          label: 'EAC3 5.1 EN',
          codec: 'EAC3',
          channelsLabel: '5.1',
          language: 'EN',
        },
      ]);
      expect(summary.vi.kind).toBe('both');
      expect(summary.vi.badgeText).toBe('VI EMB+.srt');
      expect(summary.en.kind).toBe('sidecar');
      expect(summary.en.badgeText).toBe('EN .ass');
      expect(summary.en.hearingImpaired).toBe(true);
    });
  });

  describe('Cyber-Dark Elite & no-polling architecture contract', () => {
    it('enforces zero raw browser HTTP calls, zero setInterval, zero light-mode rules, and pure --cui-* CSS tokens', () => {
      const rawHttpPattern = new RegExp('\\b' + 'fetch' + '\\(');
      const sources = [
        ['subtitles.svelte.ts', subtitlesStoreSrc],
        ['MediaTracksBadges.svelte', mediaTracksBadgesSrc],
        ['SubtitleModal.svelte', subtitleModalSrc],
        ['movie/[id]/+page.svelte', moviePageSrc],
        ['library/series/[id]/+page.svelte', seriesPageSrc],
      ] as const;

      for (const [name, src] of sources) {
        expect(src, `${name} must use $lib/api/client exclusively`).not.toMatch(rawHttpPattern);
        expect(src, `${name} must not use setInterval`).not.toMatch(/\bsetInterval\(/);
        expect(src, `${name} must not include light-mode rules`).not.toMatch(/data-theme="light"/);
        expect(src, `${name} must not contain broken var(--cui-*) hex-alpha shorthand`).not.toMatch(
          /var\(--cui-[a-z0-9-]+\)[0-9a-fA-F]{2}\b|(?<!in srgb,\s*)var\(--cui-[a-z0-9-]+\)\s+[0-9a-fA-F]{2}(?![0-9a-zA-Z%])/,
        );

        const styleMatch = src.match(/<style>([\s\S]*?)<\/style>/);
        if (styleMatch) {
          expect(styleMatch[1], `${name} <style> must not contain raw hex colors`).not.toMatch(
            /#[0-9a-fA-F]{3,8}\b/,
          );
        }
      }
    });
  });
});
