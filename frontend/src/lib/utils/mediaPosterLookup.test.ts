import { describe, expect, it } from 'vitest';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import {
  buildMediaPosterIndex,
  extractSeriesSeasonPosters,
  normalizePosterTitleKey,
  resolveBatchPosterUrl,
  resolveBatchSeriesTmdbId,
  resolveDownloadPosterUrl,
  resolveDubbingPosterUrl,
} from './mediaPosterLookup';

function makeItem(overrides: Partial<LibraryItemDto>): LibraryItemDto {
  return {
    library_id: 1n,
    library: 'radarr',
    title: 'Sample',
    year: 2024,
    monitored: true,
    has_file: true,
    path: null,
    season_count: null,
    episode_file_count: null,
    total_episode_count: null,
    runtime_minutes: null,
    air_date: null,
    quality_profile: null,
    delay_profile: null,
    tags: [],
    root_folder_path: null,
    size_on_disk: null,
    status: null,
    genres: [],
    rating: null,
    poster: null,
    tmdb_id: null,
    tvdb_id: null,
    collection: null,
    acquisition: null,
    ...overrides,
  };
}

describe('mediaPosterLookup', () => {
  const movies: LibraryItemDto[] = [
    makeItem({
      library_id: 10n,
      library: 'radarr',
      title: 'Dune: Part Two',
      tmdb_id: 693134,
      path: '/data/media/movies/Dune Part Two (2024)',
      poster: '/dune.jpg',
    }),
  ];

  const series: LibraryItemDto[] = [
    makeItem({
      library_id: 4n,
      library: 'sonarr',
      title: "Chi's Sweet Adventure",
      tmdb_id: 77889,
      tvdb_id: 318020,
      path: "/data/media/tv/Chi's Sweet Adventure",
      poster: '/chi.jpg',
    }),
    makeItem({
      library_id: 9n,
      library: 'sonarr',
      title: 'Bluey',
      tmdb_id: 82728,
      tvdb_id: 353546,
      path: '/data/media/tv/Bluey',
      poster: '/bluey.jpg',
    }),
  ];

  const index = buildMediaPosterIndex(movies, series);

  it('normalizes filenames, years, brackets, and season markers', () => {
    expect(normalizePosterTitleKey('Dune.Part.Two.2024.2160p.WEB-DL.mkv')).toBe('dune part two');
    expect(normalizePosterTitleKey('Bluey - S01E03 - Keepy Uppy [1080p].mkv')).toBe('bluey');
    expect(normalizePosterTitleKey("Chi's Sweet Adventure (2016) Season 1")).toBe(
      'chi s sweet adventure',
    );
  });

  it('resolves download posters by ID, path prefix, and normalized title', () => {
    expect(resolveDownloadPosterUrl(index, { arr_movie_id: 10 })).toContain('dune.jpg');
    expect(resolveDownloadPosterUrl(index, { tvdb_id: 318020 })).toContain('chi.jpg');
    expect(
      resolveDownloadPosterUrl(index, { tmdb_id: 82728, media_type: 'tv' }),
    ).toContain('bluey.jpg');
    expect(
      resolveDownloadPosterUrl(index, {
        destination: '/data/media/movies/Dune Part Two (2024)/dune.mkv',
      }),
    ).toContain('dune.jpg');
    expect(
      resolveDownloadPosterUrl(index, { filename: 'Bluey.S02E01.1080p.mkv' }),
    ).toContain('bluey.jpg');
  });

  it('resolves batch posters from member downloads or batch name', () => {
    expect(resolveBatchPosterUrl(index, { batchName: 'Bluey · Season 1', downloads: [] })).toContain(
      'bluey.jpg',
    );
    expect(resolveBatchPosterUrl(null, { batchName: 'Bluey' })).toBeNull();
  });

  it('resolves dubbing posters via raw IDs, scope_ref patterns, path prefix, and label', () => {
    expect(
      resolveDubbingPosterUrl(index, { raw: { library_movie_id: 10 } }),
    ).toContain('dune.jpg');
    expect(resolveDubbingPosterUrl(index, { scopeRef: 'movie:10' })).toContain('dune.jpg');
    expect(resolveDubbingPosterUrl(index, { scopeRef: 'series:4:s01' })).toContain('chi.jpg');
    expect(resolveDubbingPosterUrl(index, { scopeRef: 'tvdb:353546' })).toContain('bluey.jpg');
    expect(resolveDubbingPosterUrl(index, { scopeRef: 'tmdb:693134' })).toContain('dune.jpg');
    expect(
      resolveDubbingPosterUrl(index, {
        sourcePath: "/data/media/tv/Chi's Sweet Adventure/Season 01/S01E01.mkv",
      }),
    ).toContain('chi.jpg');
    expect(
      resolveDubbingPosterUrl(index, { label: 'Dune.Part.Two.2024.1080p.mkv' }),
    ).toContain('dune.jpg');
    expect(resolveDubbingPosterUrl(index, { label: 'Completely Unknown Show' })).toBeNull();
  });

  it('returns null safely when index or target is missing', () => {
    expect(resolveDownloadPosterUrl(null, { tmdb_id: 693134 })).toBeNull();
    expect(resolveDubbingPosterUrl(index, null)).toBeNull();
    expect(resolveDubbingPosterUrl(null, { scopeRef: 'movie:10' })).toBeNull();
  });

  it('resolves series TMDB ID for batch groups via IDs or normalized title', () => {
    expect(
      resolveBatchSeriesTmdbId(index, {
        batchName: 'Unknown',
        downloads: [{ tmdb_id: 194583 } as never],
      }),
    ).toBe(194583);
    expect(
      resolveBatchSeriesTmdbId(index, {
        batchName: 'Unknown',
        downloads: [{ tvdb_id: 353546 } as never],
      }),
    ).toBe(82728);
    expect(
      resolveBatchSeriesTmdbId(index, {
        batchName: 'Unknown',
        downloads: [{ arr_series_id: 4 } as never],
      }),
    ).toBe(77889);
    expect(resolveBatchSeriesTmdbId(index, { batchName: 'Bluey', downloads: [] })).toBe(82728);
    expect(resolveBatchSeriesTmdbId(index, { batchName: 'No Match', downloads: [] })).toBeNull();
  });

  it('extracts distinct per-season posters and skips seasons without artwork', () => {
    const map = extractSeriesSeasonPosters({
      poster_path: '/series-main.jpg',
      seasons: [
        { season_number: 1, poster_path: '/s1.jpg' },
        { season_number: 2, poster_path: '/s2.jpg' },
        { season_number: 3, poster_path: null },
      ],
    });
    expect(map).not.toBeNull();
    expect(map!.seriesPoster).toContain('series-main.jpg');
    expect(map!.bySeason.get(1)).toContain('s1.jpg');
    expect(map!.bySeason.get(2)).toContain('s2.jpg');
    expect(map!.bySeason.has(3)).toBe(false);
    expect(extractSeriesSeasonPosters(null)).toBeNull();
  });
});
