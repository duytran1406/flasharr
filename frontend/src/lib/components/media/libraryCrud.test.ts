import { afterEach, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import { configureClient, resetClient } from '$lib/api/client';
import { json, mockServer } from '$lib/testing/mockServer';
import {
  buildAddTitleRequest,
  buildEditTitleRequest,
  buildRemoveQuery,
  buildTitleImportRequest,
  describeAutoGrab,
  describeRemoveOutcome,
  episodeKey,
  formatFreeSpace,
  formatHistoryEvent,
  formatPlacedKind,
  formatWantedStatus,
  invalidateLibraryOptions,
  isSyntheticExternalId,
  matchQualityProfile,
  matchRootFolder,
  mergeTagLabels,
  normalizeMinimumAvailability,
  parseLibraryRouteId,
  realExternalId,
  resolveMediaBackdropSrc,
  resolveMediaPosterSrc,
  rootFolderLabel,
} from '$lib/services/libraryCrud';
import { LibraryTitleController, describeQualityProfile } from './libraryTitleController.svelte';
import TitleManagementDeck from './TitleManagementDeck.svelte';
import titleDeckSrc from './TitleManagementDeck.svelte?raw';
import titleRenameModalSrc from './TitleRenameModal.svelte?raw';
import titleFilesModalSrc from './TitleFilesModal.svelte?raw';
import titleActivityModalSrc from './TitleActivityModal.svelte?raw';
import libraryEditModalSrc from '../library/LibraryEditModal.svelte?raw';
import libraryAddModalSrc from '../library/LibraryAddModal.svelte?raw';
import tvEpisodeListSrc from './TVEpisodeList.svelte?raw';
import tvDetailHeroSrc from './TVDetailHero.svelte?raw';
import tvActionPanelSrc from './TVActionPanel.svelte?raw';
import libraryMoviePageSrc from '../../../routes/library/movie/[id]/+page.svelte?raw';
import moviePageSrc from '../../../routes/movie/[id]/+page.svelte?raw';
import tvPageSrc from '../../../routes/tv/[id]/+page.svelte?raw';
import librarySeriesPageSrc from '../../../routes/library/series/[id]/+page.svelte?raw';

const folders = [
  { id: 1, path: '/media/tv', free_space: 2 * 1024 ** 4 },
  { id: 2, path: '/media/tv-anime/', free_space: 512 * 1024 ** 3 },
  { id: 3, path: '/media', free_space: null },
];

const seriesItem = {
  library_id: 42,
  library: 'sonarr',
  title: 'Severance',
  year: 2022,
  monitored: true,
  has_file: true,
  path: '/media/tv/Severance (2022)',
  season_count: 2,
  episode_file_count: 1,
  total_episode_count: 2,
  runtime_minutes: null,
  air_date: null,
  quality_profile: '4K UHD HDR',
  delay_profile: null,
  tags: ['drama'],
  root_folder_path: '/media/tv',
  size_on_disk: 12_000_000_000,
  status: 'continuing',
  genres: ['Sci-Fi'],
  rating: 8.7,
  poster: null,
  tmdb_id: 95396,
  tvdb_id: 371980,
  collection: null,
  acquisition: null,
};

describe('libraryCrud request builders & plain-English copy', () => {
  it('builds exact Radarr / Sonarr add bodies and rejects a missing canonical id', () => {
    expect(
      buildAddTitleRequest('series', {
        tmdbId: 95396,
        tvdbId: 371980,
        rootFolderId: 1,
        qualityProfileId: 2,
        monitored: true,
        tags: [' drama ', 'Drama', 'kids'],
        searchOnAdd: true,
      }),
    ).toEqual({
      tmdb_id: null,
      tvdb_id: 371980,
      root_folder_id: 1n,
      quality_profile_id: 2n,
      monitored: true,
      tags: ['drama', 'kids'],
      season_folder: true,
      search_on_add: true,
    });

    expect(
      buildAddTitleRequest('movies', {
        tmdbId: 27205,
        tvdbId: 999,
        monitored: false,
        searchOnAdd: false,
      }),
    ).toMatchObject({
      tmdb_id: 27205,
      tvdb_id: null,
      root_folder_id: null,
      quality_profile_id: null,
      season_folder: null,
      search_on_add: false,
    });

    expect(() =>
      buildAddTitleRequest('series', { tmdbId: 1, monitored: true, searchOnAdd: true }),
    ).toThrow(/TheTVDB ID/);
    expect(() => buildAddTitleRequest('movies', { monitored: true, searchOnAdd: true })).toThrow(
      /TMDB ID/,
    );
  });

  it('builds sparse edit bodies, remove queries and folder/profile matches', () => {
    expect(buildEditTitleRequest({ monitored: false })).toEqual({
      monitored: false,
      quality_profile_id: null,
      tags: null,
      root_folder_id: null,
      move_files: null,
    });
    expect(buildEditTitleRequest({ rootFolderId: 2, moveFiles: true, tags: ['a', 'A'] })).toEqual({
      monitored: null,
      quality_profile_id: null,
      tags: ['a'],
      root_folder_id: 2n,
      move_files: true,
    });
    expect(buildRemoveQuery({ deleteFiles: true, addExclusion: false })).toEqual({
      delete_files: true,
      add_import_list_exclusion: false,
    });

    expect(matchRootFolder('/media/tv-anime/Frieren', folders)?.id).toBe(2);
    expect(matchRootFolder('/media/tv/Severance (2022)', folders)?.id).toBe(1);
    expect(matchRootFolder('/media/movies/Inception', folders)?.id).toBe(3);
    expect(matchRootFolder('/srv/other', folders)).toBeNull();
    expect(
      matchQualityProfile(' 4k uhd hdr ', [{ id: 9, name: '4K UHD HDR', items: [] }])?.id,
    ).toBe(9);

    expect(formatFreeSpace(2 * 1024 ** 4)).toBe('2 TB free');
    expect(formatFreeSpace(null)).toBeNull();
    expect(rootFolderLabel(folders[1])).toBe('/media/tv-anime/ · 512 GB free');
    expect(episodeKey(1, 2)).toBe('S01E02');

    expect(resolveMediaPosterSrc('/images/placeholder-poster.svg')).toBeNull();
    expect(resolveMediaPosterSrc('/api/images/w342/solo-poster.jpg', 'w500')).toBe(
      '/api/images/w342/solo-poster.jpg',
    );
    expect(resolveMediaPosterSrc('/solo-poster.jpg', 'w500')).toBe(
      '/api/images/w500/solo-poster.jpg',
    );
    expect(resolveMediaBackdropSrc('/images/placeholder-banner.png')).toBeNull();
    expect(mergeTagLabels(['drama'], ' anime, Drama, 4K ')).toEqual(['drama', 'anime', '4K']);
  });

  it('explains remove, Auto-Grab and Quality Profile consequences in plain English', () => {
    expect(describeRemoveOutcome('movies', { deleteFiles: true, addExclusion: true })).toBe(
      'Flasharr stops tracking this movie and permanently deletes its video files from disk. Watchlist auto-sync will not add it back.',
    );
    expect(describeRemoveOutcome('series', { deleteFiles: false, addExclusion: false })).toContain(
      'Video files stay on disk',
    );
    expect(describeAutoGrab('series', false)).toContain('Paused');
    expect(describeAutoGrab('movies', true)).toContain('upgrades it until the cutoff');
    expect(
      describeQualityProfile({
        id: 1,
        name: 'VIP',
        items: ['WEBDL-2160p', 'Bluray-2160p', 'Bluray-1080p', 'WEBDL-1080p'],
      }),
    ).toBe('Allows 4K WEB-DL, 4K Blu-ray, 1080p Blu-ray (+1 more)');
  });

  it('handles extended title edit options, title-scoped manual imports, and status formatters', () => {
    expect(
      buildEditTitleRequest({
        seasonFolder: false,
        minimumAvailability: 'in_cinemas',
      }),
    ).toEqual({
      monitored: null,
      quality_profile_id: null,
      tags: null,
      root_folder_id: null,
      move_files: null,
      season_folder: false,
      minimum_availability: 'in_cinemas',
    });

    expect(buildTitleImportRequest(42, '   ', ['  '], true)).toBeNull();
    expect(buildTitleImportRequest(42, ' /downloads/pack ', [' /a.mkv ', ''], true)).toEqual({
      folder: '/downloads/pack',
      files: ['/a.mkv'],
      upgrade: true,
      library_id: 42,
    });
    expect(buildTitleImportRequest(-5, '/downloads', [], false)).toEqual({
      folder: '/downloads',
      files: [],
      upgrade: false,
    });

    expect(normalizeMinimumAvailability('announced')).toBe('announced');
    expect(normalizeMinimumAvailability('inCinemas')).toBe('in_cinemas');
    expect(normalizeMinimumAvailability('in_cinemas')).toBe('in_cinemas');
    expect(normalizeMinimumAvailability('unknown-value')).toBe('released');
    expect(normalizeMinimumAvailability(null)).toBe('released');

    expect(formatPlacedKind('hardlink')).toBe('Hardlink');
    expect(formatPlacedKind('copy')).toBe('Copied');
    expect(formatPlacedKind('')).toBe('Tracked');

    expect(formatHistoryEvent('grabbed')).toEqual({ label: 'Grabbed', tone: 'primary' });
    expect(formatHistoryEvent('upgraded')).toEqual({ label: 'Upgraded', tone: 'success' });
    expect(formatHistoryEvent('failed')).toEqual({ label: 'Failed', tone: 'danger' });
    expect(formatHistoryEvent('deleted')).toEqual({ label: 'File Deleted', tone: 'warning' });

    expect(formatWantedStatus('held', 'missing').label).toBe('Held for Better Release');
    expect(formatWantedStatus('wanted', 'cutoff_unmet').label).toBe('Watching for Quality Upgrade');
    expect(formatWantedStatus('waiting_air_date', 'missing').label).toBe(
      'Waiting for Release Date',
    );

    expect(isSyntheticExternalId(1_955_000_111)).toBe(true);
    expect(isSyntheticExternalId(27205)).toBe(false);
    expect(realExternalId(27205)).toBe(27205);
    expect(realExternalId(0)).toBeNull();
    expect(realExternalId(1_955_000_111)).toBeNull();
    expect(realExternalId(null)).toBeNull();
    expect(parseLibraryRouteId('lib-42')).toBe(42);
    expect(parseLibraryRouteId('LIB-7')).toBe(7);
    expect(parseLibraryRouteId('27205')).toBeNull();
    expect(parseLibraryRouteId('lib-0')).toBeNull();
  });
});

describe('LibraryTitleController live Sonarr / Radarr CRUD', () => {
  afterEach(() => {
    invalidateLibraryOptions();
    resetClient();
  });

  function serverFor() {
    return mockServer({
      'GET /api/library/series/42': json(200, {
        series: seriesItem,
        episodes: [
          {
            season: 1,
            episode: 1,
            title: 'Good News About Hell',
            air_date: null,
            has_file: true,
            file_id: 77,
            file_path: '/media/tv/Severance (2022)/Season 01/S01E01.mkv',
          },
          {
            season: 1,
            episode: 2,
            title: 'Half Loop',
            air_date: null,
            has_file: false,
            file_id: null,
            file_path: null,
          },
        ],
      }),
      'GET /api/library/movies': json(200, {
        items: [{ ...seriesItem, library_id: 5, library: 'radarr', title: 'Inception' }],
      }),
      'GET /api/arr/config/root-folders': json(200, folders),
      'GET /api/arr/config/quality-profiles': json(200, [
        { id: 1, name: '1080p High Quality', items: ['Bluray-1080p'] },
        { id: 2, name: '4K UHD HDR', items: ['Remux-2160p'] },
      ]),
      'GET /api/arr/config/tags': json(200, [
        { id: 1, label: 'drama' },
        { id: 2, label: 'kids' },
      ]),
      'PUT /api/library/series/42/monitor': json(200, { changed: 1 }),
      'PATCH /api/library/series/42': json(200, { id: '42' }),
      'PATCH /api/library/movies/5': json(200, { id: '5' }),
      'POST /api/library/series/42/search': json(200, { id: 'cmd-1' }),
      'POST /api/library/series/42/refresh': json(200, { id: 'cmd-2' }),
      'POST /api/library/series/42/rename': json(200, { id: 'cmd-3' }),
      'DELETE /api/library/series/files/77': json(200, { files_removed: 1 }),
      'DELETE /api/library/series/42': json(200, { files_removed: 3 }),
    });
  }

  it('loads detail, options and episode files once across duplicate panel mounts', async () => {
    const server = serverFor();
    configureClient({ fetch: server.fetch });
    const ctl = new LibraryTitleController('series');

    ctl.sync({ id: 42, title: 'Severance', monitored: true });
    ctl.sync({ id: 42, title: 'Severance', monitored: true });
    await new Promise((r) => setTimeout(r, 10));

    expect(server.calls.filter((c) => c.path === '/api/library/series/42')).toHaveLength(1);
    expect(server.calls.filter((c) => c.path === '/api/arr/config/quality-profiles')).toHaveLength(
      1,
    );
    expect(ctl.activeProfileId).toBe(2);
    expect(ctl.activeRootFolder?.id).toBe(1);
    expect(ctl.activeTags).toEqual(['drama']);
    expect(ctl.episodeFiles.S01E01).toEqual({
      hasFile: true,
      fileId: 77,
      path: '/media/tv/Severance (2022)/Season 01/S01E01.mkv',
    });
    expect(ctl.episodeFiles.S01E02.fileId).toBeNull();
  });

  it('runs monitor, season/episode monitoring, profile, folder, tags, search, file delete and remove', async () => {
    const server = serverFor();
    const delegate = server.fetch;
    const urls: string[] = [];
    configureClient({
      fetch: ((input: RequestInfo | URL, init?: RequestInit) => {
        urls.push(String(input));
        return delegate(input, init);
      }) as typeof fetch,
    });
    const ctl = new LibraryTitleController('series');
    ctl.sync({ id: 42, title: 'Severance' });
    await new Promise((r) => setTimeout(r, 10));

    await ctl.toggleMonitored();
    expect(ctl.monitored).toBe(false);

    await ctl.setSeasonMonitored(1, false);
    expect(ctl.knownMonitorState(1)).toBe(false);
    await ctl.setEpisodeMonitored(1, 2, true);
    expect(ctl.knownMonitorState(1, 2)).toBe(true);
    expect(ctl.knownMonitorState(1, 1)).toBe(false);

    await ctl.changeQualityProfile(1);
    expect(ctl.activeProfileName).toBe('1080p High Quality');

    expect(await ctl.changeRootFolder(2, true)).toBe(true);
    const folderPatch = server.calls.find(
      (c) => c.method === 'PATCH' && JSON.stringify(c.body ?? '').includes('root_folder_id'),
    );
    expect(folderPatch).toBeDefined();

    expect(await ctl.saveTags(['drama', 'kids'])).toBe(true);
    expect(ctl.activeTags).toEqual(['drama', 'kids']);

    await ctl.autoSearch();
    await ctl.refresh();
    await ctl.rename();
    expect(await ctl.deleteFile(77, 'S01E01')).toBe(true);

    expect(await ctl.remove({ deleteFiles: true, addExclusion: true })).toBe(true);
    expect(ctl.titleId).toBeNull();
    const removeUrl = urls.find((u) => u.startsWith('/api/library/series/42?')) ?? '';
    expect(removeUrl).toContain('delete_files=true');
    expect(removeUrl).toContain('add_import_list_exclusion=true');
  });

  it('applies the Missing-only preset and toggles movie Auto-Grab through PATCH', async () => {
    const server = serverFor();
    configureClient({ fetch: server.fetch });
    const series = new LibraryTitleController('series');
    series.sync({ id: 42, title: 'Severance' });
    await new Promise((r) => setTimeout(r, 10));

    await series.applyMonitorPreset('missing', [1, 2, 0]);
    const monitorBodies = server.calls
      .filter((c) => c.method === 'PUT' && c.path === '/api/library/series/42/monitor')
      .map(
        (c) =>
          c.body as {
            scope: string;
            season: number | null;
            episode: number | null;
            monitored: boolean;
          },
      );
    expect(monitorBodies.filter((b) => b.scope === 'season')).toHaveLength(2);
    expect(monitorBodies).toContainEqual({
      scope: 'episode',
      season: 1,
      episode: 1,
      monitored: false,
    });
    expect(series.knownMonitorState(1, 1)).toBe(false);
    expect(series.knownMonitorState(2)).toBe(true);

    // Reloading fresh state from the server must clear stale session monitorOverrides
    await series.reload();
    expect(series.monitorOverrides).toEqual({});

    const movie = new LibraryTitleController('movies');
    movie.sync({ id: 5, title: 'Inception', monitored: true });
    await new Promise((r) => setTimeout(r, 10));
    await movie.toggleMonitored();
    expect(movie.monitored).toBe(false);
    expect(
      server.calls.some((c) => c.method === 'PATCH' && c.path === '/api/library/movies/5'),
    ).toBe(true);
  });

  it('loads rich MovieDetailDto & SeriesDetailDto state and drives file/history/blocklist/wanted actions', async () => {
    const richServer = mockServer({
      'GET /api/library/movies/99': json(200, {
        movie: {
          ...seriesItem,
          library_id: 99,
          library: 'radarr',
          title: 'Inception',
          quality_profile: '4K UHD HDR',
        },
        quality_profile_id: 2,
        root_folder_id: 1,
        cutoff_met: false,
        minimum_availability: 'in_cinemas',
        overview: 'Dream heist',
        imdb_id: 'tt1375666',
        files: [
          {
            id: 501,
            relative_path: 'Inception.2010.RAW.mkv',
            absolute_path: '/media/movies/Inception (2010)/Inception.2010.RAW.mkv',
            expected_relative_path: 'Inception (2010).mkv',
            needs_rename: true,
            size_bytes: 18_500_000_000,
            quality_name: 'WEB-DL-2160p',
            quality_score: 170,
            custom_format_score: 80,
            resolution: '2160p',
            source: 'WEB-DL',
            video_codec: 'HEVC',
            audio_codec: 'EAC3',
            hdr_flags: ['DV', 'HDR10'],
            languages: ['vi', 'en'],
            release_group: 'FLUX',
            original_release: 'Inception.2010.2160p.WEB-DL.DV.HEVC-FLUX',
            placed_kind: 'hardlink',
            imported_at: 1_750_000_000_000,
            season: null,
            episodes: [],
          },
        ],
        history: [
          {
            id: 301,
            event_type: 'imported',
            release_title: 'Inception.2010.2160p.WEB-DL.DV.HEVC-FLUX',
            quality_name: 'WEB-DL-2160p',
            score: 250,
            season_number: null,
            episode_number: null,
            file_path: '/media/movies/Inception (2010)/Inception.2010.RAW.mkv',
            message: null,
            failed: false,
            created_at: 1_750_000_000_000,
          },
        ],
        blocklist: [
          {
            id: 401,
            release_title: 'Inception.2010.CAM',
            quality_name: 'CAM',
            reason: 'Blocked CAM',
            created_at: 1_750_000_000_000,
          },
        ],
        wanted: [
          {
            id: 601,
            target_key: 'movie:99',
            season_number: null,
            episode_number: null,
            reason: 'cutoff_unmet',
            state: 'held',
            last_searched_at: 1_750_000_000_000,
            hold_until_ms: 1_750_000_900_000,
            last_error: null,
          },
        ],
      }),
      'GET /api/library/series/88': json(200, {
        series: { ...seriesItem, library_id: 88 },
        quality_profile_id: 2,
        root_folder_id: 1,
        season_folder: true,
        series_type: 'standard',
        network: 'Apple TV+',
        seasons: [
          {
            season_number: 1,
            monitored: true,
            episode_count: 2,
            episode_file_count: 1,
            size_on_disk: 8_000_000_000,
          },
        ],
        episodes: [
          {
            season: 1,
            episode: 1,
            title: 'Ep 1',
            air_date: null,
            has_file: true,
            file_id: 701,
            file_path: '/media/tv/Severance (2022)/Season 1/S01E01.mkv',
            monitored: true,
            cutoff_met: true,
          },
          {
            season: 1,
            episode: 2,
            title: 'Ep 2',
            air_date: null,
            has_file: false,
            file_id: null,
            file_path: null,
            monitored: false,
            cutoff_met: false,
          },
        ],
        files: [
          {
            id: 701,
            relative_path: 'Season 1/S01E01.mkv',
            absolute_path: '/media/tv/Severance (2022)/Season 1/S01E01.mkv',
            expected_relative_path: 'Season 1/Severance (2022) - S01E01.mkv',
            needs_rename: true,
            size_bytes: 8_000_000_000,
            quality_name: 'WEB-DL-2160p',
            quality_score: 170,
            custom_format_score: 50,
            resolution: '2160p',
            source: 'WEB-DL',
            video_codec: 'HEVC',
            audio_codec: 'EAC3',
            hdr_flags: ['DV'],
            languages: ['en'],
            release_group: 'NTb',
            original_release: null,
            placed_kind: 'hardlink',
            imported_at: 1_750_000_000_000,
            season: 1,
            episodes: [1],
          },
        ],
        history: [],
        blocklist: [],
        wanted: [],
      }),
      'GET /api/arr/config/root-folders': json(200, folders),
      'GET /api/arr/config/quality-profiles': json(200, [
        { id: 1, name: '1080p High Quality', items: ['Bluray-1080p'] },
        { id: 2, name: '4K UHD HDR', items: ['Remux-2160p'] },
      ]),
      'GET /api/arr/config/tags': json(200, []),
      'PATCH /api/library/movies/99': json(200, { id: '99' }),
      'PATCH /api/library/series/88': json(200, { id: '88' }),
      'POST /api/library/movies/import': json(200, [
        { path: '/media/movies/Inception (2010)/Inception (2010).mkv', quality: 'Remux-2160p' },
      ]),
      'POST /api/arr/history/301/failed': json(200, { library: 'radarr' }),
      'DELETE /api/arr/blocklist/401': json(200, { library: 'radarr' }),
      'POST /api/arr/queue/grab/601': json(200, { library: 'radarr' }),
    });
    configureClient({ fetch: richServer.fetch });

    const movieCtl = new LibraryTitleController('movies');
    movieCtl.sync({ id: 99, title: 'Inception' });
    await new Promise((r) => setTimeout(r, 15));

    expect(movieCtl.primaryFile?.id).toBe(501);
    expect(movieCtl.filesNeedingRenameCount).toBe(1);
    expect(movieCtl.minimumAvailability).toBe('in_cinemas');
    expect(movieCtl.history).toHaveLength(1);
    expect(movieCtl.blocklist).toHaveLength(1);
    expect(movieCtl.wanted).toHaveLength(1);

    await movieCtl.changeMinimumAvailability('released');
    expect(movieCtl.minimumAvailability).toBe('released');

    expect(await movieCtl.manualImportForTitle('', [], true)).toBeNull();
    const imported = await movieCtl.manualImportForTitle('', ['/staging/new.mkv'], true);
    expect(imported).toHaveLength(1);
    const importCall = richServer.calls.find((c) => c.path === '/api/library/movies/import');
    expect(importCall?.body).toMatchObject({ library_id: 99, files: ['/staging/new.mkv'] });

    expect(await movieCtl.markHistoryFailed(301)).toBe(true);
    expect(await movieCtl.unblockRelease(401)).toBe(true);
    expect(await movieCtl.grabHeldWanted(601)).toBe(true);

    const seriesCtl = new LibraryTitleController('series');
    seriesCtl.sync({ id: 88, title: 'Severance' });
    await new Promise((r) => setTimeout(r, 15));

    expect(seriesCtl.knownMonitorState(1)).toBe(true);
    expect(seriesCtl.knownMonitorState(1, 1)).toBe(true);
    expect(seriesCtl.knownMonitorState(1, 2)).toBe(false);
    expect(seriesCtl.fileForEpisode(1, 1)?.quality_name).toBe('WEB-DL-2160p');
    await seriesCtl.toggleSeasonFolder();
    expect(
      richServer.calls.some(
        (c) =>
          c.method === 'PATCH' &&
          c.path === '/api/library/series/88' &&
          JSON.stringify(c.body ?? '').includes('"season_folder":false'),
      ),
    ).toBe(true);

    // Switching from Movie 99 (on disk, 12 GB, overview/imdb) to Movie 100 (missing) or null
    // must immediately clear sizeOnDisk, hasFile, overview, imdbId, and files with zero stale leak
    expect(movieCtl.hasFile).toBe(true);
    expect(movieCtl.sizeOnDisk).toBe(12_000_000_000);
    expect(movieCtl.overview).toBe('Dream heist');
    expect(movieCtl.imdbId).toBe('tt1375666');

    movieCtl.sync({ id: 100, title: 'Dune' });
    expect(movieCtl.hasFile).toBe(false);
    expect(movieCtl.sizeOnDisk).toBeNull();
    expect(movieCtl.cutoffMet).toBe(false);
    expect(movieCtl.overview).toBeNull();
    expect(movieCtl.imdbId).toBeNull();
    expect(movieCtl.files).toEqual([]);

    movieCtl.sync(null);
    expect(movieCtl.titleId).toBeNull();
    expect(movieCtl.titleName).toBe('');
    expect(movieCtl.hasFile).toBe(false);
    expect(movieCtl.sizeOnDisk).toBeNull();
  });

  it('enforces Sonarr v4 / Radarr v5 clustered toolbar, modal zoning, and Season Accordions across title detail pages', () => {
    // 1. Command sidebar uses 3 collapsible Disclosure clusters and delegates Rename/Files/History/Edit/Add/Delete to Modals
    expect(titleDeckSrc).toContain('Disclosure');
    expect(titleDeckSrc).toContain('data-disclosure-group');
    expect(titleDeckSrc).toContain('aria-label="Refresh and search"');
    expect(titleDeckSrc).toContain('aria-label="Files and rename"');
    expect(titleDeckSrc).toContain('aria-label="History, edit and delete"');
    expect(titleDeckSrc).toContain('TitleRenameModal');
    expect(titleDeckSrc).toContain('TitleFilesModal');
    expect(titleDeckSrc).toContain('TitleActivityModal');
    expect(titleDeckSrc).toContain('LibraryEditModal');
    expect(titleDeckSrc).toContain('LibraryAddModal');
    expect(titleDeckSrc).toContain('RemoveTitleDialog');
    expect(titleDeckSrc).not.toContain('workspace-tabs');

    // Ensure no nested <button> exists inside any Disclosure trigger snippet
    const triggerSnippets = [...titleDeckSrc.matchAll(/\{#snippet trigger\(\)\}([\s\S]*?)\{\/snippet\}/g)];
    expect(triggerSnippets).toHaveLength(3);
    for (const [, snippetBody] of triggerSnippets) {
      expect(snippetBody).not.toContain('<button');
    }

    for (const [modalName, src] of [
      ['TitleRenameModal.svelte', titleRenameModalSrc],
      ['TitleFilesModal.svelte', titleFilesModalSrc],
      ['TitleActivityModal.svelte', titleActivityModalSrc],
      ['LibraryEditModal.svelte', libraryEditModalSrc],
      ['LibraryAddModal.svelte', libraryAddModalSrc],
    ] as const) {
      expect(src, `${modalName} must wrap @media-set/core-ui Modal`).toContain('<Modal');
    }

    // 2. Library Management pages mount TitleManagementDeck inside right-hand .detail-sidebar matching detail pages
    for (const [pageName, src] of [
      ['routes/library/series/[id]/+page.svelte', librarySeriesPageSrc],
      ['routes/library/movie/[id]/+page.svelte', libraryMoviePageSrc],
    ] as const) {
      expect(src, `${pageName} must use .detail-grid layout`).toContain('detail-grid');
      expect(src, `${pageName} must mount .detail-sidebar`).toContain('detail-sidebar');
      expect(src, `${pageName} must not use legacy .top-deck-wrap`).not.toContain('top-deck-wrap');
      expect(src, `${pageName} must mount TitleManagementDeck`).toContain('TitleManagementDeck');
      expect(src, `${pageName} must not inline LibraryManagePanel`).not.toContain(
        'LibraryManagePanel',
      );
      expect(src, `${pageName} must not inline LibraryAddPanel`).not.toContain('LibraryAddPanel');
    }

    // Ensure FileDeleteDialog keeps onDeleted prop cleanly with no stray markup after DubbingContextMenu
    const deleteDialogMatch = librarySeriesPageSrc.match(/<FileDeleteDialog[\s\S]*?\/>/);
    expect(deleteDialogMatch?.[0]).toContain('onDeleted={reloadSeries}');
    expect(librarySeriesPageSrc).not.toMatch(/<DubbingContextMenu[\s\S]*?\/>\s*onDeleted=/);

    // Pure Title Info pages (/movie/[id], /tv/[id]) separate metadata from Library management
    for (const [pageName, src] of [
      ['routes/movie/[id]/+page.svelte', moviePageSrc],
      ['routes/tv/[id]/+page.svelte', tvPageSrc],
    ] as const) {
      expect(src, `${pageName} must not mount TitleManagementDeck`).not.toContain(
        'TitleManagementDeck',
      );
      expect(src, `${pageName} must not duplicate detail-back`).not.toContain('detail-back');
    }
    expect(moviePageSrc).toContain('/library/movie/[id]');
    expect(moviePageSrc).toContain('library-status-pill');
    expect(tvActionPanelSrc).toContain('library-status-pill');

    // Movie route validates invalid IDs cleanly via ErrorState with zero legacy placeholder text
    expect(moviePageSrc).toContain('Invalid movie identifier.');
    expect(moviePageSrc).not.toContain('SECURE_LEVEL');
    expect(moviePageSrc).not.toContain('Unknown Subject');

    // LibraryEditModal notifies parent pages on monitor/profile/tag/preset changes
    expect(libraryEditModalSrc).toContain('handleToggleMonitored');
    expect(libraryEditModalSrc).toContain('handleChangeProfile');
    expect(libraryEditModalSrc).toContain('handleApplyPreset');

    // 3. Season Accordions on /tv/[id] and /library/series/[id] + movie MediaTracksBadges in /library/movie/[id]
    expect(tvEpisodeListSrc).toContain('season-accordion');
    expect(tvEpisodeListSrc).toContain('aria-label="Select season"');
    expect(tvEpisodeListSrc).toContain('episodes-list');
    expect(librarySeriesPageSrc).toContain('season-accordion');
    expect(librarySeriesPageSrc).toContain('episode-list');
    expect(librarySeriesPageSrc).toContain('episode-row');
    expect(libraryMoviePageSrc).toContain('Watch readiness');
    expect(libraryMoviePageSrc).toContain('readiness-grid');
    expect(moviePageSrc).toContain('detail-sidebar');

    // 4. Trailer icon button lives in hero; action panels show Not in Library or Manage
    expect(tvDetailHeroSrc).toContain('hero-trailer-btn');
    expect(moviePageSrc).toContain('hero-trailer-btn');
    expect(tvActionPanelSrc).not.toContain('Watch Trailer');
    expect(tvActionPanelSrc).not.toContain('Add to Library');
    expect(tvActionPanelSrc).toContain('Not in Library');
    expect(tvActionPanelSrc).toContain('/library/series/[id]');
    expect(tvActionPanelSrc).toContain('Manage');
    expect(titleDeckSrc).not.toContain('Watch Trailer');
    expect(titleDeckSrc).not.toContain('Add to Library');
    expect(titleDeckSrc).toContain('Not in Library');
  });

  it('renders TitleManagementDeck with 3 independently collapsible disclosure clusters expanded by default', () => {
    const controller = new LibraryTitleController('series');
    controller.titleId = 42;
    controller.titleName = 'Severance';
    controller.monitored = true;
    controller.titlePath = '/media/tv/Severance (2022)';
    controller.sizeOnDisk = 8_000_000_000;

    const html = render(TitleManagementDeck, {
      props: {
        controller,
        inLibrary: true,
        title: 'Severance',
        episodeProgress: { acquired: 1, total: 2 },
        onChooseRelease: () => {},
        onOpenMonitorSeasons: () => {},
      },
    }).body;

    expect(html).toContain('data-disclosure-group');
    expect(html).toContain('Search and scan');
    expect(html).toContain('Files and storage');
    expect(html).toContain('Library');
    expect(html.match(/data-disclosure-trigger/g)).toHaveLength(3);
    expect(html.match(/aria-expanded="true"/g)).toHaveLength(3);
    expect(html.match(/data-disclosure-body/g)).toHaveLength(3);
    expect(html).toContain('Interactive search');
    expect(html).toContain('aria-pressed="true"');
    expect(html).toContain('Manage files');
    expect(html).toContain('Preview rename');
    expect(html).toContain('Monitor seasons');
    expect(html).toContain('Delete Severance from library');
  });
});
