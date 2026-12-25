import { beforeEach, describe, expect, it } from 'vitest';
import { get as getStore } from 'svelte/store';
import { configureClient, resetClient } from '$lib/api/client';
import { toasts } from '$lib/stores/toasts';
import { apiError, json, mockServer } from '$lib/testing/mockServer';
import {
  addedMessage,
  arrNameFor,
  buildAddRequest,
  buildBulkDeleteRequest,
  buildBulkEditRequest,
  buildEditRequest,
  buildImportRequest,
  bulkRemovedMessage,
  defaultProfileId,
  defaultRootFolderId,
  EMPTY_BULK_PATCH,
  formatFreeSpace,
  hasBulkChanges,
  isFutureEpisode,
  kindNoun,
  libraryActions,
  libraryKindFor,
  loadLibraryOptions,
  matchProfileId,
  matchRootFolderId,
  mergeTags,
  normalizeTags,
  parseTagInput,
  pruneSelection,
  removedMessage,
  resolveLibraryPoster,
  resolveSeriesTvdbId,
  rowFromItem,
  scanSummary,
  selectRange,
  toggleId,
} from '$lib/services/libraryCrud';
import libraryAddModalSrc from './LibraryAddModal.svelte?raw';
import libraryControlShellSrc from './LibraryControlShell.svelte?raw';
import importDialogSrc from './LibraryImportModal.svelte?raw';
import bulkActionBarSrc from './BulkActionBar.svelte?raw';
import libraryItemMenuSrc from './LibraryItemMenu.svelte?raw';
import libraryStatsStripSrc from './LibraryStatsStrip.svelte?raw';
import libraryPageSrc from '../../../routes/library/+page.svelte?raw';

describe('libraryCrud pure helpers', () => {
  it('maps media types to library route segments and config instance names', () => {
    expect(libraryKindFor('movie')).toBe('movies');
    expect(libraryKindFor('movies')).toBe('movies');
    expect(libraryKindFor('tv')).toBe('series');
    expect(libraryKindFor('series')).toBe('series');
    expect(arrNameFor('movies')).toBe('radarr');
    expect(arrNameFor('series')).toBe('sonarr');
    expect(kindNoun('movies')).toBe('movie');
    expect(kindNoun('movies', true)).toBe('movies');
    expect(kindNoun('series', true)).toBe('series');
  });

  it('normalizes, parses and merges tag labels case-insensitively', () => {
    expect(normalizeTags([' 4K ', 'anime', '4k', '', '  '])).toEqual(['4K', 'anime']);
    expect(parseTagInput('VietDub, 4k , , hdr, 4K')).toEqual(['VietDub', '4k', 'hdr']);
    expect(mergeTags(['4K', 'Kids'], ['kids', 'HDR'])).toEqual(['4K', 'Kids', 'HDR']);
  });

  it('matches quality profiles and root folders accurately', () => {
    const profiles = [
      { id: 1, name: 'HD-1080p', items: ['WEBDL-1080p', 'Bluray-1080p'] },
      { id: 2, name: 'Ultra-HD', items: ['WEBDL-2160p'] },
    ];
    const roots = [
      { id: 10, path: '/data/media', free_space: 1024 ** 3 * 50 },
      { id: 11, path: '/data/media/movies/', free_space: 1024 ** 4 * 2 },
    ];

    expect(matchProfileId(profiles, 'ultra-hd')).toBe(2);
    expect(matchProfileId(profiles, 'Unknown')).toBeNull();
    expect(defaultProfileId(profiles)).toBe(1);
    expect(defaultRootFolderId(roots)).toBe(10);

    // Exact rootFolderPath match wins; longest containing root wins for itemPath fallback
    expect(matchRootFolderId(roots, '/data/media/movies', null)).toBe(11);
    expect(matchRootFolderId(roots, null, '/data/media/movies/Inception (2010)')).toBe(11);
    expect(matchRootFolderId(roots, null, '/data/media/other/Show')).toBe(10);
    expect(matchRootFolderId(roots, null, '/mnt/untracked')).toBeNull();
    expect(formatFreeSpace(1024 ** 3 * 25.4)).toBe('25.4 GB free');
    expect(formatFreeSpace(null)).toBeNull();
  });

  it('builds valid AddTitleRequest payloads and rejects missing canonical ids', () => {
    const movieReq = buildAddRequest({
      kind: 'movies',
      tmdbId: 27205,
      tvdbId: 999,
      rootFolderId: 3,
      qualityProfileId: 5,
      monitored: true,
      tags: [' 4k ', 'Sci-Fi', '4K'],
      seasonFolder: true,
      searchOnAdd: true,
    });
    expect(movieReq).toEqual({
      tmdb_id: 27205,
      tvdb_id: null,
      root_folder_id: 3n,
      quality_profile_id: 5n,
      monitored: true,
      tags: ['4k', 'Sci-Fi'],
      season_folder: null,
      search_on_add: true,
    });

    const seriesReq = buildAddRequest({
      kind: 'series',
      tmdbId: 95396,
      tvdbId: 371980,
      rootFolderId: 4,
      qualityProfileId: 6,
      monitored: true,
      tags: ['apple'],
      seasonFolder: true,
      searchOnAdd: false,
    });
    expect(seriesReq.tvdb_id).toBe(371980);
    expect(seriesReq.season_folder).toBe(true);

    expect(() =>
      buildAddRequest({
        kind: 'movies',
        tmdbId: null,
        tvdbId: 100,
        rootFolderId: 1,
        qualityProfileId: 1,
        monitored: true,
        tags: [],
        seasonFolder: false,
        searchOnAdd: false,
      }),
    ).toThrow(/TMDB id/);

    expect(() =>
      buildAddRequest({
        kind: 'series',
        tmdbId: 95396,
        tvdbId: null,
        rootFolderId: 1,
        qualityProfileId: 1,
        monitored: true,
        tags: [],
        seasonFolder: true,
        searchOnAdd: false,
      }),
    ).toThrow(/TVDB id/);
  });

  it('builds minimal EditTitleRequest diffs and returns null when unchanged', () => {
    const base = {
      monitored: true,
      qualityProfileId: 2,
      rootFolderId: 10,
      tags: ['4k', 'hdr'],
      moveFiles: true,
    };

    expect(buildEditRequest(base, { ...base, tags: ['HDR', '4K'] })).toBeNull();

    const profileOnly = buildEditRequest(base, { ...base, qualityProfileId: 5 });
    expect(profileOnly).toEqual({
      monitored: null,
      quality_profile_id: 5n,
      root_folder_id: null,
      tags: null,
      move_files: null,
    });

    const folderMove = buildEditRequest(base, { ...base, rootFolderId: 12, moveFiles: false });
    expect(folderMove).toEqual({
      monitored: null,
      quality_profile_id: null,
      root_folder_id: 12n,
      tags: null,
      move_files: false,
    });
  });

  it('builds bulk edit, bulk delete and manual import payloads', () => {
    expect(hasBulkChanges(EMPTY_BULK_PATCH)).toBe(false);
    expect(hasBulkChanges({ ...EMPTY_BULK_PATCH, monitored: false })).toBe(true);

    const bulkEdit = buildBulkEditRequest([1, 2], {
      monitored: true,
      qualityProfileId: 3,
      rootFolderId: 8,
      tags: ['vip', 'VIP'],
      moveFiles: true,
    });
    expect(bulkEdit).toEqual({
      ids: [1n, 2n],
      monitored: true,
      quality_profile_id: 3n,
      root_folder_id: 8n,
      tags: ['vip'],
      move_files: true,
    });

    expect(buildBulkDeleteRequest([4, 9], true, true)).toEqual({
      ids: [4n, 9n],
      delete_files: true,
      add_import_list_exclusion: true,
    });

    expect(buildImportRequest('  ', ['  '], false)).toBeNull();
    expect(buildImportRequest(' /data/incoming ', [' /data/incoming/a.mkv '], true)).toEqual({
      folder: '/data/incoming',
      files: ['/data/incoming/a.mkv'],
      upgrade: true,
    });
  });

  it('supports toggle, shift-click range selection and pruning', () => {
    const order = [10, 20, 30, 40, 50];
    let sel = toggleId(new Set(), 20);
    expect([...sel]).toEqual([20]);

    // Forward shift-range 20 -> 40
    sel = selectRange(order, 20, 40, sel);
    expect([...sel]).toEqual([20, 30, 40]);

    // Backward shift-range 40 -> 10
    sel = selectRange(order, 40, 10, new Set([40]));
    expect([...sel].sort((a, b) => a - b)).toEqual([10, 20, 30, 40]);

    // Prune after deletion
    expect([...pruneSelection(sel, [10, 30, 99])]).toEqual([10, 30]);
  });

  it('formats plain-English outcome messages and maps LibraryItemDto rows', () => {
    expect(addedMessage('Severance', 'series', true, true)).toContain('Searching for episodes now');
    expect(removedMessage('Inception', false, 0)).toContain('Files on disk were kept');
    expect(removedMessage('Inception', true, 1)).toContain('deleted 1 file');
    expect(bulkRemovedMessage(3, true, 5)).toContain('Removed 3 titles');
    expect(
      scanSummary({
        movies_adopted: 2,
        series_adopted: 1,
        episodes_linked: 8,
        files_adopted: 10,
        subtitles_linked: 4,
        skipped_existing: 0,
        unmatched_files: [{ kind: 'movie', path: '/a.mkv', reason: 'unknown' }],
      }),
    ).toContain('1 file could not be matched');

    const row = rowFromItem(
      {
        library_id: 7n,
        library: 'sonarr',
        title: 'Severance',
        year: 2022,
        monitored: true,
        has_file: true,
        path: '/media/tv/Severance',
        season_count: 2,
        episode_file_count: 15,
        total_episode_count: 19,
        runtime_minutes: null,
        air_date: null,
        quality_profile: 'WEB-1080p',
        delay_profile: null,
        tags: ['apple'],
        root_folder_path: '/media/tv',
        size_on_disk: 12000,
        status: 'continuing',
        genres: ['Drama'],
        rating: 8.7,
        poster: '/sev.jpg',
        tmdb_id: 95396,
        tvdb_id: 371980,
        collection: null,
        acquisition: null,
      },
      'series',
    );
    expect(row.id).toBe(7);
    expect(row.missingEpisodes).toBe(4);
    expect(row.tvdbId).toBe(371980);
  });

  it('resolves poster paths safely without double-wrapping local static assets and detects future episodes', () => {
    expect(resolveLibraryPoster(null)).toBeNull();
    expect(resolveLibraryPoster('/images/placeholder-poster.svg')).toBeNull();
    expect(resolveLibraryPoster('images/placeholder-banner.png')).toBeNull();
    expect(resolveLibraryPoster('/mediacover/12/poster.jpg')).toBeNull();
    expect(resolveLibraryPoster('/images/custom-cover.jpg', 'w185')).toBe(
      '/images/custom-cover.jpg',
    );
    expect(resolveLibraryPoster('/api/images/w342/abc.jpg', 'w185')).toBe(
      '/api/images/w342/abc.jpg',
    );
    expect(resolveLibraryPoster('https://cdn.example.com/p.jpg', 'w500')).toBe(
      'https://cdn.example.com/p.jpg',
    );
    expect(resolveLibraryPoster('/solo-poster.jpg', 'w500')).toBe(
      '/api/images/w500/solo-poster.jpg',
    );

    const now = 1_800_000_000_000;
    expect(isFutureEpisode(null, now)).toBe(false);
    expect(isFutureEpisode(1_700_000_000_000n, now)).toBe(false);
    expect(isFutureEpisode(1_900_000_000_000n, now)).toBe(true);
  });
});

describe('libraryCrud API integrations', () => {
  beforeEach(() => {
    resetClient();
    toasts.clear();
  });

  it('loads root folders, quality profiles and tags scoped by ?library=radarr|sonarr', async () => {
    const urls: string[] = [];
    const server = mockServer({
      'GET /api/arr/config/root-folders': json(200, [
        { id: 1, path: '/media/tv', free_space: 1000 },
      ]),
      'GET /api/arr/config/quality-profiles': json(200, [
        { id: 2, name: 'WEB-1080p', items: ['WEBDL-1080p'] },
      ]),
      'GET /api/arr/config/tags': json(200, [{ id: 3, label: 'anime' }]),
    });
    const handle = server.fetch;
    configureClient({
      fetch: (async (input, init) => {
        urls.push(String(input));
        return handle(input, init);
      }) as typeof globalThis.fetch,
    });

    const opts = await loadLibraryOptions('series');
    expect(opts.error).toBeNull();
    expect(opts.rootFolders[0].path).toBe('/media/tv');
    expect(opts.profiles[0].name).toBe('WEB-1080p');
    expect(opts.tags[0].label).toBe('anime');
    expect(urls.every((u) => u.includes('library=sonarr'))).toBe(true);
  });

  it('resolves TVDB id from discovery series details first, and rejects mismatched tv/resolve collisions', async () => {
    const server1 = mockServer({
      'GET /api/discovery/series/95396': json(200, { tvdb_id: 371980 }),
    });
    configureClient({ fetch: server1.fetch });
    expect(await resolveSeriesTvdbId(95396)).toBe(371980);

    // If /discovery/series fails and /tv/resolve returns a different legacy_tmdb_id (TVDB collision), reject it
    const serverCollision = mockServer({
      'GET /api/discovery/series/12345': apiError(404, 'not_found'),
      'GET /api/discovery/tv/resolve/12345': json(200, {
        canonical_tvdb_id: 12345,
        legacy_tmdb_id: 99999,
        is_canonical_tv_route: true,
      }),
    });
    configureClient({ fetch: serverCollision.fetch });
    expect(await resolveSeriesTvdbId(12345)).toBeNull();

    // If /tv/resolve echoes legacy_tmdb_id === tmdbId, accept canonical_tvdb_id
    const serverFallback = mockServer({
      'GET /api/discovery/series/127532': apiError(503, 'unavailable'),
      'GET /api/discovery/tv/resolve/127532': json(200, {
        canonical_tvdb_id: 389597,
        legacy_tmdb_id: 127532,
        is_canonical_tv_route: false,
      }),
    });
    configureClient({ fetch: serverFallback.fetch });
    expect(await resolveSeriesTvdbId(127532)).toBe(389597);
  });

  it('executes full CRUD actions against library_write endpoints and emits plain-English toasts', async () => {
    const server = mockServer({
      'POST /api/library/movies': json(200, { id: '42' }),
      'PATCH /api/library/movies/42': json(200, { id: '42' }),
      'PUT /api/library/series/9/monitor': json(200, { changed: 1 }),
      'POST /api/library/series/9/search': json(200, { id: 'cmd-s' }),
      'POST /api/library/movies/42/refresh': json(200, { id: 'cmd-r' }),
      'POST /api/library/movies/42/rename': json(200, { id: 'cmd-n' }),
      'POST /api/library/movies/editor': json(200, { changed: 2 }),
      'DELETE /api/library/movies/editor': json(200, { files_removed: 2 }),
      'DELETE /api/library/series/files/77': json(200, { files_removed: 1 }),
      'DELETE /api/library/movies/42': json(200, { files_removed: 1 }),
    });
    configureClient({ fetch: server.fetch });

    const newId = await libraryActions.add(
      'movies',
      buildAddRequest({
        kind: 'movies',
        tmdbId: 27205,
        tvdbId: null,
        rootFolderId: 1,
        qualityProfileId: 1,
        monitored: true,
        tags: [],
        seasonFolder: false,
        searchOnAdd: true,
      }),
      'Inception',
    );
    expect(newId).toBe(42);

    expect(await libraryActions.setAutoGrab('movies', 42, false, 'Inception')).toBe(true);
    expect(await libraryActions.setAutoGrab('series', 9, true, 'Severance')).toBe(true);
    expect(
      await libraryActions.search(
        'series',
        9,
        { target: 'season', season: 1, episode: null },
        'Severance S01',
      ),
    ).toBe(true);
    expect(await libraryActions.refresh('movies', 42, 'Inception')).toBe(true);
    expect(await libraryActions.rename('movies', 42, 'Inception')).toBe(true);
    expect(
      await libraryActions.bulkEdit(
        'movies',
        buildBulkEditRequest([42, 43], { ...EMPTY_BULK_PATCH, monitored: true }),
      ),
    ).toBe(2);
    expect(
      await libraryActions.bulkRemove('movies', buildBulkDeleteRequest([42, 43], true, false)),
    ).toEqual({ files_removed: 2 });
    expect(await libraryActions.deleteFile('series', 77, 'Severance.S01E01.mkv')).toBe(true);
    expect(await libraryActions.remove('movies', 42, 'Inception', true, true)).toEqual({
      files_removed: 1,
    });

    const messages = getStore(toasts).map((t) => t.message);
    expect(messages.some((m) => m.includes('Added “Inception”'))).toBe(true);
    expect(messages.some((m) => m.includes('Auto-Grab is paused'))).toBe(true);
    expect(messages.some((m) => m.includes('Deleted Severance.S01E01.mkv'))).toBe(true);

    expect(buildImportRequest('/downloads', ['/downloads/ep.mkv'], true, 17)).toEqual({
      folder: '/downloads',
      files: ['/downloads/ep.mkv'],
      upgrade: true,
      library_id: 17,
    });
    expect(buildImportRequest('  ', ['  '], false, 17)).toBeNull();
  });

  it('enforces dual-cluster /library toolbar, 3-mode Import/Scan/Missing modal, sticky Mass Edit modal pickers, and compact stats strip', () => {
    expect(libraryControlShellSrc).toContain('aria-label="Library operations"');
    expect(libraryControlShellSrc).toContain('aria-label="Library view and filters"');
    expect(libraryControlShellSrc).toContain('Manual Import');
    expect(libraryControlShellSrc).toContain('Refresh &amp; Scan');
    expect(libraryControlShellSrc).toContain('Search Missing');
    expect(libraryControlShellSrc).toContain('Mass Edit');
    expect(libraryControlShellSrc).toContain('aria-label="Filter library items by status"');
    expect(libraryControlShellSrc).toContain('aria-label="Filter by quality profile"');

    expect(importDialogSrc).toContain('<Modal');
    expect(importDialogSrc).toContain("mode === 'scan'");
    expect(importDialogSrc).toContain("mode === 'manual'");
    expect(importDialogSrc).toContain("mode === 'missing'");

    expect(bulkActionBarSrc).toContain('<Modal');
    expect(bulkActionBarSrc).toContain("openEditModal('monitored')");
    expect(bulkActionBarSrc).toContain("openEditModal('profile')");
    expect(bulkActionBarSrc).toContain("openEditModal('folder')");
    expect(bulkActionBarSrc).toContain("openEditModal('tags')");
    expect(bulkActionBarSrc).toContain('focusTargetedControl');
    expect(bulkActionBarSrc).toContain('openDeleteModal');

    expect(libraryItemMenuSrc).toContain('clampMenuWithinViewport');
    expect(libraryStatsStripSrc).not.toContain('innerHTML');
    expect(libraryPageSrc).toContain('<ImportDialog');
    expect(libraryPageSrc).toContain('<BulkActionBar');
    expect(libraryPageSrc).toContain('<LibraryAddModal');
    expect(libraryPageSrc).toContain('<LibraryEditModal');

    // Auto-grab safety default: LibraryAddModal must default monitored & searchOnAdd to false
    expect(libraryAddModalSrc).toContain('let monitored = $state(false);');
    expect(libraryAddModalSrc).toContain('let searchOnAdd = $state(false);');
    expect(libraryAddModalSrc).toContain('monitored = false;');
    expect(libraryAddModalSrc).toContain('searchOnAdd = false;');
  });
});
