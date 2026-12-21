import { render } from 'svelte/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { findInvalidVarHexAlpha, findLightThemeRules } from '$lib/__tests__/cssTokens.test';
import { post } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { ArrMigrateExecuteResponse } from '$lib/api/generated/ArrMigrateExecuteResponse';
import type { ArrMigratePreviewResponse } from '$lib/api/generated/ArrMigratePreviewResponse';
import type { LibraryDiskScanResponse } from '$lib/api/generated/LibraryDiskScanResponse';

import MigrationTab, {
  buildArrExecutePayload,
  buildArrPreviewPayload,
  buildDiskScanPayload,
  executeArrMigration,
  formatMigrationApiError,
  previewArrMigration,
  runLibraryDiskScan,
  serializePathMappings,
} from '../tabs/MigrationTab.svelte';
import migrationTabRaw from '../tabs/MigrationTab.svelte?raw';

vi.mock('$lib/api/client', () => ({
  get: vi.fn(),
  post: vi.fn(),
  put: vi.fn(),
  patch: vi.fn(),
  del: vi.fn(),
  delWithBody: vi.fn(),
  api: {
    get: vi.fn(),
    post: vi.fn(),
    put: vi.fn(),
    patch: vi.fn(),
    del: vi.fn(),
    delWithBody: vi.fn(),
  },
}));

describe('MigrationTab (KR5.1 — 1-Click Sonarr/Radarr Importer & Disk Adoption)', () => {
  beforeEach(() => {
    vi.resetAllMocks();
  });

  describe('zero-required-props component SSR & Cyber-Dark Elite hygiene', () => {
    it('requires connection preview before showing import options', () => {
      const { body } = render(MigrationTab);
      const normalizedBody = body.replace(/\s+/g, ' ');

      // Card 1: 1-Click Import from Legacy Sonarr / Radarr
      expect(normalizedBody).toContain('1 of 3: Connect to Arr Suite');
      expect(normalizedBody).toContain('Radarr (Movies)');
      expect(normalizedBody).toContain('Sonarr (TV Series)');
      expect(normalizedBody).toContain('arr-migrate-url');
      expect(normalizedBody).toContain('arr-migrate-apikey');
      expect(normalizedBody).toContain('Test connection and preview');
      expect(normalizedBody).not.toContain('Import into Flasharr');
      expect(normalizedBody).toContain('Scan existing folders');
    });

    it('normalizes LAN sources without accepting embedded keys', () => {
      const build = (url: string) => buildArrPreviewPayload({ kind: 'sonarr', url, apiKey: 'key' });
      expect(build('192.168.1.20')).toMatchObject({ payload: { url: 'http://192.168.1.20:8989' } });
      expect(build('arr.lan:9999/tv')).toMatchObject({
        payload: { url: 'http://arr.lan:9999/tv' },
      });
      for (const url of [
        'http://user:pass@arr.lan',
        'arr.lan?key=secret',
        'arr.lan:99999',
        '//arr.lan',
      ])
        expect(build(url).ok).toBe(false);
    });

    it('complies with Cyber-Dark Elite CSS token rules and zero-polling contract', () => {
      expect(findInvalidVarHexAlpha(migrationTabRaw)).toEqual([]);
      expect(findLightThemeRules(migrationTabRaw)).toEqual([]);
      expect(migrationTabRaw).not.toContain('setInterval');
    });
  });

  describe('Step 1 — Preview Migration payload & API invocation', () => {
    it('normalizes URL trailing slashes, trims credentials, and posts to /api/library/migrate/arr/preview', async () => {
      const mockPreview: ArrMigratePreviewResponse = {
        app_name: 'Radarr',
        version: '5.14.0.9383',
        root_folders: ['/movies', '/uhd-movies'],
        quality_profiles: 4,
        tags: 7,
        titles_count: 312,
        monitored_count: 289,
        episodes_count: 0,
        files_count: 274,
      };
      vi.mocked(post).mockResolvedValueOnce(mockPreview);

      const built = buildArrPreviewPayload({
        kind: 'radarr',
        url: '  http://192.168.1.10:7878///  ',
        apiKey: '  radarr-secret-api-key-32chars  ',
      });

      expect(built).toEqual({
        ok: true,
        payload: {
          kind: 'radarr',
          url: 'http://192.168.1.10:7878',
          api_key: 'radarr-secret-api-key-32chars',
        },
      });

      if (!built.ok) throw new Error('Expected valid preview payload');
      const response = await previewArrMigration(built.payload);

      expect(vi.mocked(post)).toHaveBeenCalledTimes(1);
      expect(vi.mocked(post)).toHaveBeenCalledWith('/api/library/migrate/arr/preview', {
        kind: 'radarr',
        url: 'http://192.168.1.10:7878',
        api_key: 'radarr-secret-api-key-32chars',
      });
      expect(response).toEqual(mockPreview);
    });

    it('rejects missing or non-HTTP URLs and blank API keys before invoking the client', () => {
      expect(
        buildArrPreviewPayload({ kind: 'sonarr', url: '   ', apiKey: 'sonarr-key' }),
      ).toMatchObject({
        ok: false,
        error: expect.stringContaining('Sonarr base URL'),
      });

      expect(
        buildArrPreviewPayload({
          kind: 'sonarr',
          url: 'ftp://192.168.1.20:8989',
          apiKey: 'sonarr-key',
        }),
      ).toMatchObject({
        ok: false,
        error: expect.stringContaining('http:// or https://'),
      });

      expect(
        buildArrPreviewPayload({
          kind: 'radarr',
          url: 'http://192.168.1.10:7878',
          apiKey: '   ',
        }),
      ).toMatchObject({
        ok: false,
        error: expect.stringContaining('API key'),
      });

      expect(vi.mocked(post)).not.toHaveBeenCalled();
    });
  });

  describe('Step 2 — Execute Migration & Container Path Mappings serialization', () => {
    it('omits blank mapping rows, trims valid prefixes, and posts to /api/library/migrate/arr', async () => {
      const mockExecute: ArrMigrateExecuteResponse = {
        root_folders_imported: 2,
        profiles_imported: 3,
        movies_imported: 0,
        series_imported: 48,
        episodes_imported: 1420,
        files_linked: 1185,
        wanted_queued: 235,
      };
      vi.mocked(post).mockResolvedValueOnce(mockExecute);

      const built = buildArrExecutePayload({
        kind: 'sonarr',
        url: 'https://sonarr.lan.local:8989/sonarr/',
        apiKey: 'sonarr-v4-token',
        monitoredOnly: true,
        pathMappings: [
          { from: '  /tv  ', to: '  /data/media/tv  ' },
          { from: '   ', to: '   ' },
          { from: '/anime', to: '/data/media/anime' },
        ],
      });

      expect(built).toEqual({
        ok: true,
        payload: {
          kind: 'sonarr',
          url: 'https://sonarr.lan.local:8989/sonarr',
          api_key: 'sonarr-v4-token',
          path_mappings: [
            { from: '/tv', to: '/data/media/tv' },
            { from: '/anime', to: '/data/media/anime' },
          ],
          monitored_only: true,
        },
      });

      if (!built.ok) throw new Error('Expected valid execute payload');
      const response = await executeArrMigration(built.payload);

      expect(vi.mocked(post)).toHaveBeenCalledTimes(1);
      expect(vi.mocked(post)).toHaveBeenCalledWith('/api/library/migrate/arr', {
        kind: 'sonarr',
        url: 'https://sonarr.lan.local:8989/sonarr',
        api_key: 'sonarr-v4-token',
        path_mappings: [
          { from: '/tv', to: '/data/media/tv' },
          { from: '/anime', to: '/data/media/anime' },
        ],
        monitored_only: true,
      });
      expect(response).toEqual(mockExecute);
    });

    it('rejects half-filled, relative, or parent-traversal container path mappings', () => {
      expect(serializePathMappings([{ from: '/movies', to: '' }])).toEqual({
        ok: false,
        error: 'Path mapping row 1 requires both remote container path and local Flasharr path.',
      });

      expect(serializePathMappings([{ from: 'movies', to: '/data/movies' }])).toEqual({
        ok: false,
        error: 'Path mapping row 1 must use absolute paths starting with "/".',
      });

      expect(serializePathMappings([{ from: '/movies', to: '/data/../etc' }])).toEqual({
        ok: false,
        error: 'Path mapping row 1 must not contain ".." traversal segments.',
      });
    });

    it('formats auth, field-validation, and network ApiErrors into actionable messages', () => {
      const authErr = new ApiError('auth_failed', 'Remote Radarr returned HTTP 401.', 401);
      expect(formatMigrationApiError(authErr, 'Radarr (Movies) preview')).toBe(
        'Authentication rejected during Radarr (Movies) preview: Remote Radarr returned HTTP 401.',
      );

      const netErr = new ApiError('network_error', 'The server could not be reached.', 0);
      expect(formatMigrationApiError(netErr, 'Sonarr (TV Series) import')).toContain(
        'Network error during Sonarr (TV Series) import',
      );

      const validationErr = new ApiError('invalid', 'Invalid migration request.', 422, {
        fields: [{ field: 'url', message: 'loopback blocked by policy' }],
      });
      expect(formatMigrationApiError(validationErr, 'Radarr preview')).toBe(
        'Invalid migration request. (url: loopback blocked by policy)',
      );
    });
  });

  describe('Card 2 — Existing-Disk Media Folder Adoption payload & API invocation', () => {
    it('omits empty path override for root-folder scans and posts to /api/library/scan', async () => {
      const mockScan: LibraryDiskScanResponse = {
        movies_adopted: 19,
        series_adopted: 6,
        episodes_linked: 84,
        files_adopted: 103,
        subtitles_linked: 67,
        skipped_existing: 12,
        unmatched_files: [
          {
            path: '/data/media/movies/sample_clip_1080p.mkv',
            kind: 'movie',
            parsed_title: 'sample clip',
            reason: 'Sample or trailer clip skipped by media scanner.',
          },
        ],
      };
      vi.mocked(post).mockResolvedValueOnce(mockScan);

      const built = buildDiskScanPayload({
        scope: 'all',
        pathOverride: '   ',
      });

      expect(built).toEqual({
        ok: true,
        payload: {
          kind: 'all',
        },
      });

      if (!built.ok) throw new Error('Expected valid disk scan payload');
      const result = await runLibraryDiskScan(built.payload);

      expect(vi.mocked(post)).toHaveBeenCalledTimes(1);
      expect(vi.mocked(post)).toHaveBeenCalledWith('/api/library/scan', { kind: 'all' });
      expect(result.subtitles_linked).toBe(67);
      expect(result.unmatched_files).toHaveLength(1);
      expect(result.unmatched_files[0].reason).toContain('Sample or trailer');
    });

    it('includes trimmed custom folder path override for scoped movie/series scans', async () => {
      const mockMovieScan: LibraryDiskScanResponse = {
        movies_adopted: 5,
        series_adopted: 0,
        episodes_linked: 0,
        files_adopted: 5,
        subtitles_linked: 9,
        skipped_existing: 1,
        unmatched_files: [],
      };
      vi.mocked(post).mockResolvedValueOnce(mockMovieScan);

      const built = buildDiskScanPayload({
        scope: 'movie',
        pathOverride: '  /mnt/storage/viet-cinema  ',
      });

      expect(built).toEqual({
        ok: true,
        payload: {
          kind: 'movie',
          path: '/mnt/storage/viet-cinema',
        },
      });

      if (!built.ok) throw new Error('Expected valid scoped disk scan payload');
      const result = await runLibraryDiskScan(built.payload);

      expect(vi.mocked(post)).toHaveBeenCalledWith('/api/library/scan', {
        kind: 'movie',
        path: '/mnt/storage/viet-cinema',
      });
      expect(result.movies_adopted).toBe(5);
      expect(result.subtitles_linked).toBe(9);
    });

    it('rejects relative or traversal custom scan paths before calling /api/library/scan', () => {
      expect(buildDiskScanPayload({ scope: 'series', pathOverride: 'media/series' })).toEqual({
        ok: false,
        error: 'Custom scan folder path must be an absolute path starting with "/".',
      });

      expect(
        buildDiskScanPayload({ scope: 'series', pathOverride: '/data/media/../secret' }),
      ).toEqual({
        ok: false,
        error: 'Custom scan folder path must not contain ".." traversal segments.',
      });

      expect(vi.mocked(post)).not.toHaveBeenCalled();
    });
  });
});
