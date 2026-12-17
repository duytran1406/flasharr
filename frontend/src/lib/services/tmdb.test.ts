import { beforeEach, describe, expect, it } from 'vitest';
import { configureClient, resetClient } from '$lib/api/client';
import { json, mockServer } from '$lib/testing/mockServer';
import {
  getBackdropUrl,
  getMovieDetails,
  getPosterUrl,
  getSeasonDetails,
  getTVShowDetails,
  resolveTvRoute,
} from './tmdb';

describe('tmdb media service (ADR 0016 v3 discovery endpoints)', () => {
  beforeEach(() => {
    resetClient();
  });

  it('resolveTvRoute calls GET /api/discovery/tv/resolve/:id and maps TVDB -> TMDB', async () => {
    const server = mockServer({
      'GET /api/discovery/tv/resolve/305288': json(200, {
        canonical_tvdb_id: 305288,
        legacy_tmdb_id: 66732,
        is_canonical_tv_route: true,
      }),
    });
    configureClient({ fetch: server.fetch });

    const resolved = await resolveTvRoute('305288');
    expect(server.calls).toHaveLength(1);
    expect(server.calls[0].path).toBe('/api/discovery/tv/resolve/305288');
    expect(resolved).toEqual({
      canonical_tvdb_id: 305288,
      legacy_tmdb_id: 66732,
      is_canonical_tv_route: true,
    });
  });

  it('resolveTvRoute returns is_canonical_tv_route=false when given a legacy TMDB id', async () => {
    const server = mockServer({
      'GET /api/discovery/tv/resolve/66732': json(200, {
        canonical_tvdb_id: 305288,
        legacy_tmdb_id: 66732,
        is_canonical_tv_route: false,
      }),
    });
    configureClient({ fetch: server.fetch });

    const resolved = await resolveTvRoute(66732);
    expect(resolved).toEqual({
      canonical_tvdb_id: 305288,
      legacy_tmdb_id: 66732,
      is_canonical_tv_route: false,
    });
  });

  it('resolveTvRoute returns null on 404 or non-positive/non-numeric ids without throwing', async () => {
    const server = mockServer({
      'GET /api/discovery/tv/resolve/393201': {
        status: 404,
        body: {
          error: { code: 'not_found', message: 'no metadata provider maps this TV route id' },
        },
      },
    });
    configureClient({ fetch: server.fetch });

    expect(await resolveTvRoute(0)).toBeNull();
    expect(await resolveTvRoute(-10)).toBeNull();
    expect(await resolveTvRoute('not-a-number')).toBeNull();
    expect(server.calls).toHaveLength(0);

    expect(await resolveTvRoute(393201)).toBeNull();
    expect(server.calls).toHaveLength(1);
  });

  it('getSeasonDetails calls GET /api/discovery/series/:id/season/:season and maps episodes', async () => {
    const server = mockServer({
      'GET /api/discovery/series/66732/season/1': json(200, {
        season_number: 1,
        name: 'Season 1',
        overview: 'The disappearance of Will Byers.',
        poster_path: '/season1.jpg',
        episodes: [
          {
            id: 1180528,
            name: 'Chapter One: The Vanishing of Will Byers',
            overview:
              'On his way home from a friend’s house, young Will sees something terrifying.',
            still_path: '/ep1-still.jpg',
            air_date: '2016-07-15',
            episode_number: 1,
            season_number: 1,
            vote_average: 8.4,
          },
        ],
      }),
    });
    configureClient({ fetch: server.fetch });

    const season = await getSeasonDetails(66732, 1);
    expect(server.calls).toHaveLength(1);
    expect(server.calls[0].path).toBe('/api/discovery/series/66732/season/1');
    expect(season).toEqual({
      id: 1,
      name: 'Season 1',
      overview: 'The disappearance of Will Byers.',
      poster_path: '/season1.jpg',
      season_number: 1,
      episodes: [
        {
          id: 1180528,
          name: 'Chapter One: The Vanishing of Will Byers',
          overview: 'On his way home from a friend’s house, young Will sees something terrifying.',
          still_path: '/ep1-still.jpg',
          air_date: '2016-07-15',
          episode_number: 1,
          season_number: 1,
          vote_average: 8.4,
        },
      ],
    });
  });

  it('getTVShowDetails and getMovieDetails map ADR 0016 rich DiscoveryDetailDto fields', async () => {
    const server = mockServer({
      'GET /api/discovery/series/66732': json(200, {
        item: {
          tmdb_id: 66732,
          title: 'Stranger Things',
          original_title: 'Stranger Things',
          poster_path: '/st-poster.jpg',
          backdrop_path: '/st-backdrop.jpg',
          overview: 'Strange events unfold in Hawkins.',
          release_date: '2016-07-15',
          vote_average: 8.6,
          genre_ids: [18, 10765],
          media_type: 'series',
          library: null,
          acquisition_state: null,
        },
        aliases: [],
        seasons: [
          {
            number: 1,
            episode_count: 8,
            name: 'Season 1',
            overview: 'S1 overview',
            poster_path: '/s1.jpg',
            air_date: '2016-07-15',
          },
        ],
        tagline: 'Every ending has a beginning.',
        runtime: 50,
        status: 'Returning Series',
        revenue: null,
        budget: null,
        original_language: 'en',
        genres: [
          { id: 18, name: 'Drama' },
          { id: 10765, name: 'Sci-Fi & Fantasy' },
        ],
        keywords: [{ id: 100, name: '1980s' }],
        belongs_to_collection: null,
        release_dates: [],
        content_ratings: [{ country: 'US', rating: 'TV-14' }],
        number_of_seasons: 4,
        number_of_episodes: 34,
        episode_run_time: [50],
        imdb_id: 'tt4574334',
        tvdb_id: 305288,
      }),
      'GET /api/discovery/movie/27205': json(200, {
        item: {
          tmdb_id: 27205,
          title: 'Inception',
          original_title: 'Inception',
          poster_path: '/inc.jpg',
          backdrop_path: '/inc-bg.jpg',
          overview: 'Dream heist.',
          release_date: '2010-07-16',
          vote_average: 8.4,
          genre_ids: [28],
          media_type: 'movie',
          library: null,
          acquisition_state: null,
        },
        aliases: [],
        seasons: [],
        tagline: 'Your mind is the scene of the crime.',
        runtime: 148,
        status: 'Released',
        revenue: 825532764,
        budget: 160000000,
        original_language: 'en',
        genres: [{ id: 28, name: 'Action' }],
        keywords: [{ id: 200, name: 'dream' }],
        belongs_to_collection: null,
        release_dates: [{ country: 'US', date: '2010-07-16', kind: 3, certification: 'PG-13' }],
        content_ratings: [],
        number_of_seasons: null,
        number_of_episodes: null,
        episode_run_time: [],
        imdb_id: 'tt1375666',
        tvdb_id: null,
      }),
    });
    configureClient({ fetch: server.fetch });

    const tv = await getTVShowDetails(66732);
    expect(tv?.tagline).toBe('Every ending has a beginning.');
    expect(tv?.status).toBe('Returning Series');
    expect(tv?.original_language).toBe('en');
    expect(tv?.genres).toEqual([
      { id: 18, name: 'Drama' },
      { id: 10765, name: 'Sci-Fi & Fantasy' },
    ]);
    expect(tv?.content_ratings?.results).toEqual([{ iso_3166_1: 'US', rating: 'TV-14' }]);
    expect(tv?.external_ids?.imdb_id).toBe('tt4574334');
    expect(tv?.external_ids?.tvdb_id).toBe(305288);
    expect(tv?.number_of_seasons).toBe(4);
    expect(tv?.number_of_episodes).toBe(34);
    expect(tv?.episode_run_time).toEqual([50]);

    const movie = await getMovieDetails(27205);
    expect(movie?.tagline).toBe('Your mind is the scene of the crime.');
    expect(movie?.runtime).toBe(148);
    expect(movie?.status).toBe('Released');
    expect(movie?.budget).toBe(160000000);
    expect(movie?.revenue).toBe(825532764);
    expect(movie?.external_ids?.imdb_id).toBe('tt1375666');
  });

  it('getPosterUrl and getBackdropUrl preserve absolute http(s) URLs from TVDB/Sonarr while proxying TMDB paths', () => {
    expect(getPosterUrl('/abc123.jpg', 'w500')).toBe('/api/images/w500/abc123.jpg');
    expect(getBackdropUrl('/bg123.jpg', 'w1280')).toBe('/api/images/original/bg123.jpg');
    expect(
      getPosterUrl(
        'https://artworks.thetvdb.com/banners/v4/series/393201/posters/629ced1043180.jpg',
        'w500',
      ),
    ).toBe('https://artworks.thetvdb.com/banners/v4/series/393201/posters/629ced1043180.jpg');
    expect(getPosterUrl('/api/images/w342/existing.jpg', 'w500')).toBe(
      '/api/images/w342/existing.jpg',
    );
  });
});
