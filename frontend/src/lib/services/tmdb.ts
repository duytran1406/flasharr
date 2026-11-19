/**
 * TMDB-compatible media service. Talks to the v2 discovery and images APIs
 * (`/api/discovery/*`, `/api/images/*`) and projects the DTOs onto the legacy
 * TMDB shapes the rest of the frontend still expects.
 *
 * Fields the v2 DTOs do not yet carry (ADR 0016 / M9-6) are filled with
 * neutral defaults and listed in a TODO comment on each adapter.
 */

import { get } from '$lib/api/client';
import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
import type { DiscoveryDetailDto } from '$lib/api/generated/DiscoveryDetailDto';

// ---------------------------------------------------------------------------
// Exported types (unchanged surface)
// ---------------------------------------------------------------------------

export interface TMDBGenre {
  id: number;
  name: string;
}

export interface TMDBMovie extends TMDBMovieDetails {
  media_type?: 'movie';
}

export interface TMDBTVShow extends TMDBTVShowDetails {
  media_type?: 'tv';
}

export interface TMDBKeyword {
  id: number;
  name: string;
}

export interface TMDBMovieDetails {
  id: number;
  title: string;
  poster_path: string | null;
  backdrop_path: string | null;
  vote_average: number;
  vote_count: number;
  release_date: string;
  overview: string;
  tagline: string | null;
  runtime: number;
  genres: TMDBGenre[];
  status: string;
  revenue: number;
  budget: number;
  original_language: string;
  belongs_to_collection?: {
    id: number;
    name: string;
    poster_path: string | null;
    backdrop_path: string | null;
  } | null;
  keywords?: {
    keywords: TMDBKeyword[];
  };
  release_dates?: {
    results: {
      iso_3166_1: string;
      release_dates: {
        certification: string;
        iso_639_1: string;
        release_date: string;
        type: number;
        note: string;
      }[];
    }[];
  };
  external_ids?: {
    imdb_id: string | null;
    tvdb_id: number | null;
    facebook_id: string | null;
    instagram_id: string | null;
    twitter_id: string | null;
  };
}

export interface TMDBTVShowDetails {
  id: number;
  name: string;
  poster_path: string | null;
  backdrop_path: string | null;
  vote_average: number;
  vote_count: number;
  first_air_date: string;
  overview: string;
  tagline: string | null;
  genres: TMDBGenre[];
  status: string;
  original_language: string;
  number_of_seasons: number;
  number_of_episodes: number;
  episode_run_time: number[];
  seasons: {
    id: number;
    name: string;
    overview: string;
    poster_path: string | null;
    season_number: number;
    episode_count: number;
  }[];
  keywords?: {
    results: TMDBKeyword[];
  };
  content_ratings?: {
    results: {
      iso_3166_1: string;
      rating: string;
    }[];
  };
  external_ids?: {
    imdb_id: string | null;
    tvdb_id: number | null;
    facebook_id: string | null;
    instagram_id: string | null;
    twitter_id: string | null;
  };
}

export interface TMDBEpisode {
  id: number;
  name: string;
  overview: string;
  still_path: string | null;
  air_date: string;
  episode_number: number;
  season_number: number;
  vote_average: number;
}

export interface TMDBSeasonDetails {
  id: number;
  name: string;
  overview: string;
  poster_path: string | null;
  season_number: number;
  episodes: TMDBEpisode[];
}

export interface TMDBCollection {
  id: number;
  name: string;
  overview: string;
  poster_path: string | null;
  backdrop_path: string | null;
  parts: TMDBMovie[];
}

export interface TMDBResponse<T> {
  results: T[];
  page: number;
  total_pages: number;
  total_results: number;
}

/**
 * Result of resolving a /tv/[id] route param to both TVDB-canonical and
 * legacy TMDB identities.
 */
export interface TvRouteResolution {
  canonical_tvdb_id: number;
  legacy_tmdb_id: number;
  /** true when the route id already was the TVDB id */
  is_canonical_tv_route: boolean;
}

// ---------------------------------------------------------------------------
// Image URL helpers — v2 proxy at /api/images/:size/*
// Sizes: w92, w154, w185, w342, w500, w780, original. w1280 → original.
// ---------------------------------------------------------------------------

type PosterSize = 'w185' | 'w342' | 'w500';
type BackdropSize = 'w780' | 'w1280' | 'original';
type ImageSize = 'w92' | 'w154' | 'w185' | 'w342' | 'w500' | 'w780' | 'original';

function normalizeSize(size: string): ImageSize {
  if (size === 'w1280') return 'original';
  return size as ImageSize;
}

function imageUrl(path: string | null, size: string): string | null {
  if (!path) return null;
  const cleanPath = path.startsWith('/') ? path.substring(1) : path;
  return `/api/images/${normalizeSize(size)}/${cleanPath}`;
}

/** Get poster URL from TMDB path. */
export function getPosterUrl(
  path: string | null,
  size: PosterSize = 'w342',
): string | null {
  return imageUrl(path, size);
}

/** Get backdrop URL from TMDB path. w1280 maps to 'original'. */
export function getBackdropUrl(
  path: string | null,
  size: BackdropSize = 'w1280',
): string | null {
  return imageUrl(path, size);
}

/** Get year from date string. */
export function getYear(dateString: string | undefined | null): number | null {
  if (!dateString) return null;
  return new Date(dateString).getFullYear();
}

/** Get placeholder poster image. */
export function getPlaceholderPoster(): string {
  return '/images/placeholder-poster.svg';
}

/** Get placeholder banner/backdrop image. */
export function getPlaceholderBanner(): string {
  return '/images/placeholder-banner.png';
}

/** Get poster URL with fallback to placeholder. */
export function getPosterUrlOrPlaceholder(
  path: string | null,
  size: PosterSize = 'w342',
): string {
  return getPosterUrl(path, size) || getPlaceholderPoster();
}

/** Get backdrop URL with fallback to placeholder. */
export function getBackdropUrlOrPlaceholder(
  path: string | null,
  size: BackdropSize = 'w1280',
): string {
  return getBackdropUrl(path, size) || getPlaceholderBanner();
}

// ---------------------------------------------------------------------------
// DTO → TMDB adapters
// ---------------------------------------------------------------------------

function genresFromIds(ids: number[]): TMDBGenre[] {
  return ids.map((id) => ({ id, name: '' }));
}

function itemToMovie(item: DiscoveryItemDto): TMDBMovie {
  // TODO(M9-6 ADR 0016): rich fields missing from DiscoveryItemDto —
  //   vote_count, tagline, runtime, status, revenue, budget,
  //   original_language, belongs_to_collection, keywords, release_dates,
  //   external_ids, genre names (list items carry ids only).
  return {
    id: item.tmdb_id ?? 0,
    title: item.title,
    poster_path: item.poster_path,
    backdrop_path: item.backdrop_path,
    vote_average: item.vote_average ?? 0,
    vote_count: 0,
    release_date: item.release_date ?? '',
    overview: item.overview ?? '',
    tagline: null,
    runtime: 0,
    genres: genresFromIds(item.genre_ids),
    status: '',
    revenue: 0,
    budget: 0,
    original_language: '',
    media_type: 'movie',
  };
}

function itemToSeries(item: DiscoveryItemDto): TMDBTVShow {
  // TODO(M9-6 ADR 0016): rich fields missing from DiscoveryItemDto —
  //   vote_count, tagline, status, original_language, episode_run_time,
  //   number_of_seasons, number_of_episodes, seasons, keywords,
  //   content_ratings, external_ids, genre names.
  return {
    id: item.tmdb_id ?? 0,
    name: item.title,
    poster_path: item.poster_path,
    backdrop_path: item.backdrop_path,
    vote_average: item.vote_average ?? 0,
    vote_count: 0,
    first_air_date: item.release_date ?? '',
    overview: item.overview ?? '',
    tagline: null,
    genres: genresFromIds(item.genre_ids),
    status: '',
    original_language: '',
    number_of_seasons: 0,
    number_of_episodes: 0,
    episode_run_time: [],
    seasons: [],
    media_type: 'tv',
  };
}

function detailToMovie(dto: DiscoveryDetailDto): TMDBMovieDetails {
  const item = dto.item;
  // TODO(M9-6 ADR 0016): rich detail fields not yet in DiscoveryDetailDto —
  //   vote_count, tagline, runtime, status, revenue, budget,
  //   original_language, belongs_to_collection, keywords, release_dates,
  //   external_ids, genre names.
  return {
    id: item.tmdb_id ?? 0,
    title: item.title,
    poster_path: item.poster_path,
    backdrop_path: item.backdrop_path,
    vote_average: item.vote_average ?? 0,
    vote_count: 0,
    release_date: item.release_date ?? '',
    overview: item.overview ?? '',
    tagline: null,
    runtime: 0,
    genres: genresFromIds(item.genre_ids),
    status: '',
    revenue: 0,
    budget: 0,
    original_language: '',
  };
}

function detailToSeries(dto: DiscoveryDetailDto): TMDBTVShowDetails {
  const item = dto.item;
  const seasons = dto.seasons.map((s) => ({
    id: 0,
    name: `Season ${s.number}`,
    overview: '',
    poster_path: null,
    season_number: s.number,
    episode_count: s.episode_count,
  }));
  const totalEpisodes = dto.seasons.reduce((sum, s) => sum + s.episode_count, 0);
  // TODO(M9-6 ADR 0016): rich detail fields not yet in DiscoveryDetailDto —
  //   vote_count, tagline, status, original_language, episode_run_time,
  //   keywords, content_ratings, external_ids, genre names,
  //   season poster_path, season overview, season id.
  return {
    id: item.tmdb_id ?? 0,
    name: item.title,
    poster_path: item.poster_path,
    backdrop_path: item.backdrop_path,
    vote_average: item.vote_average ?? 0,
    vote_count: 0,
    first_air_date: item.release_date ?? '',
    overview: item.overview ?? '',
    tagline: null,
    genres: genresFromIds(item.genre_ids),
    status: '',
    original_language: '',
    number_of_seasons: dto.seasons.length,
    number_of_episodes: totalEpisodes,
    episode_run_time: [],
    seasons,
  };
}

function pageToCollection(page: DiscoveryPageDto): TMDBCollection {
  const header = page.header;
  return {
    id: 0,
    name: header?.name ?? '',
    overview: header?.overview ?? '',
    poster_path: header?.poster_path ?? null,
    backdrop_path: header?.backdrop_path ?? null,
    parts: page.items.map(itemToMovie),
  };
}

// ---------------------------------------------------------------------------
// API functions
// ---------------------------------------------------------------------------

/** Get trending movies for the week (top 8). */
export async function getTrendingMovies(): Promise<TMDBMovie[]> {
  try {
    const page = await get<DiscoveryPageDto>('/api/discovery/trending', {
      query: { kind: 'movie', page: 1 },
    });
    return page.items.map(itemToMovie).slice(0, 8);
  } catch {
    // TODO(B-RT-07): silent fallback; no console writes in the API layer.
    return [];
  }
}

/** Get trending TV shows for the week (top 6). */
export async function getTrendingTV(): Promise<TMDBTVShow[]> {
  try {
    const page = await get<DiscoveryPageDto>('/api/discovery/trending', {
      query: { kind: 'series', page: 1 },
    });
    return page.items.map(itemToSeries).slice(0, 6);
  } catch {
    return [];
  }
}

/** Alias for getTrendingTV — for semantic clarity. */
export const getPopularTVShows = getTrendingTV;

/** Get movie details by TMDB id. */
export async function getMovieDetails(
  id: string | number,
): Promise<TMDBMovieDetails | null> {
  try {
    const dto = await get<DiscoveryDetailDto>(`/api/discovery/movie/${id}`);
    return detailToMovie(dto);
  } catch {
    return null;
  }
}

/** Get TV show details by TMDB id. */
export async function getTVShowDetails(
  id: string | number,
): Promise<TMDBTVShowDetails | null> {
  try {
    const dto = await get<DiscoveryDetailDto>(`/api/discovery/series/${id}`);
    return detailToSeries(dto);
  } catch {
    return null;
  }
}

/**
 * Get season details. No v2 endpoint yet — recovery TVEpisodeList renders
 * nothing when `seasonDetails` is null, so returning null is safe.
 * TODO(M9-6): wire to a real season endpoint when available.
 */
export async function getSeasonDetails(
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  _tvId: string | number,
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  _seasonNumber: number,
): Promise<TMDBSeasonDetails | null> {
  return null;
}

/** Get collection details by TMDB collection id. */
export async function getCollectionDetails(
  id: string | number,
): Promise<TMDBCollection | null> {
  try {
    const page = await get<DiscoveryPageDto>(`/api/discovery/collection/${id}`);
    return pageToCollection(page);
  } catch {
    return null;
  }
}

/**
 * Search for movies or TV shows. v2 has no multi-kind search, so 'multi'
 * maps to a movie search (typed return stays TMDBMovie[] | TMDBTVShow[]).
 */
export async function searchTMDB(
  query: string,
  type: 'movie' | 'tv' | 'multi' = 'multi',
): Promise<TMDBMovie[] | TMDBTVShow[]> {
  try {
    const kind = type === 'tv' ? 'series' : 'movie';
    const page = await get<DiscoveryPageDto>('/api/discovery/search', {
      query: { kind, q: query, page: 1 },
    });
    if (kind === 'movie') return page.items.map(itemToMovie);
    return page.items.map(itemToSeries);
  } catch {
    return [];
  }
}

/** Get similar titles. */
export async function getSimilar(
  type: 'movie' | 'tv',
  id: string | number,
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
): Promise<any[]> {
  try {
    const kind = type === 'tv' ? 'series' : 'movie';
    const page = await get<DiscoveryPageDto>(`/api/discovery/related/${kind}/${id}`);
    if (kind === 'movie') return page.items.map(itemToMovie);
    return page.items.map(itemToSeries);
  } catch {
    return [];
  }
}

/**
 * Get recommendations. v2 has one /related endpoint; wire a separate
 * recommendations list when the backend supports it.
 * TODO(M9-6): separate from getSimilar once backend distinguishes the two.
 */
export async function getRecommendations(
  type: 'movie' | 'tv',
  id: string | number,
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
): Promise<any[]> {
  return getSimilar(type, id);
}

/**
 * Resolve a TV route id to its TVDB-canonical identity.
 * No v2 endpoint yet; best-effort identity pass-through.
 * TODO(M9-6): wire to the real resolver when available.
 */
export async function resolveTvRoute(
  id: string | number,
): Promise<TvRouteResolution | null> {
  const num = Number(id);
  if (!Number.isFinite(num)) return null;
  return {
    canonical_tvdb_id: num,
    legacy_tmdb_id: num,
    is_canonical_tv_route: true,
  };
}
