/**
 * Adapters that project heterogeneous media sources (Sonarr/Radarr library
 * rows, TMDB discover/detail items) onto the unified `MediaCardItem` contract.
 *
 * Input shapes are structural on purpose: TMDB rows arrive from two modules
 * (`$lib/types/tmdb` for lists, `$lib/services/tmdb` for detail pages) whose
 * interfaces differ (`genre_ids` etc.); the card only needs the fields below.
 */

import {
  getSeriesPoster,
  getMoviePoster,
  type SonarrSeries,
  type RadarrMovie,
} from '$lib/stores/arr';
import { getPosterUrl, getYear } from '$lib/services/tmdb';
import type { MediaCardItem } from './media-card.types';

/** Minimal TMDB movie shape (both list and detail variants satisfy this). */
export interface TmdbMovieLike {
  id: number;
  title: string;
  poster_path?: string | null;
  backdrop_path?: string | null;
  release_date?: string;
  overview?: string;
  vote_average?: number;
}

/** Minimal TMDB TV-show shape (both list and detail variants satisfy this). */
export interface TmdbShowLike {
  id: number;
  name: string;
  poster_path?: string | null;
  backdrop_path?: string | null;
  first_air_date?: string;
  overview?: string;
  vote_average?: number;
}

function tmdbBackdropUrl(path: string | null | undefined): string | null {
  if (!path) return null;
  return `/api/tmdb/image/w1280/${path.replace(/^\//, '')}`;
}

/** Project a Sonarr series onto the card contract. */
export function fromSonarrSeries(s: SonarrSeries): MediaCardItem {
  return {
    id: s.id,
    title: s.title,
    year: s.year,
    posterUrl: getSeriesPoster(s),
    overview: s.overview,
    mediaType: 'tv',
    monitored: s.monitored,
    tmdbId: s.tmdbId,
    tvdbId: s.tvdbId,
    seriesStatus: s.status,
    episodeCount: s.statistics?.episodeCount,
    episodeFileCount: s.statistics?.episodeFileCount,
    seasonCount: s.statistics?.seasonCount,
    sizeOnDisk: s.statistics?.sizeOnDisk,
  };
}

/** Project a Radarr movie onto the card contract. */
export function fromRadarrMovie(m: RadarrMovie): MediaCardItem {
  return {
    id: m.id,
    title: m.title,
    year: m.year,
    posterUrl: getMoviePoster(m),
    overview: m.overview,
    mediaType: 'movie',
    runtime: m.runtime,
    monitored: m.monitored,
    hasFile: m.hasFile,
    sizeOnDisk: m.sizeOnDisk,
    tmdbId: m.tmdbId,
  };
}

/** Project either arr row onto the card contract, dispatching on `type`. */
export function fromArrItem(
  item: SonarrSeries | RadarrMovie,
  type: 'series' | 'movie',
): MediaCardItem {
  return type === 'series'
    ? fromSonarrSeries(item as SonarrSeries)
    : fromRadarrMovie(item as RadarrMovie);
}

/** Project a TMDB movie onto the card contract. */
export function fromTmdbMovie(m: TmdbMovieLike): MediaCardItem {
  return {
    id: m.id,
    title: m.title,
    year: getYear(m.release_date) ?? undefined,
    posterUrl: getPosterUrl(m.poster_path ?? null, 'w342'),
    backdropUrl: tmdbBackdropUrl(m.backdrop_path),
    overview: m.overview,
    voteAverage: m.vote_average,
    mediaType: 'movie',
    tmdbId: m.id,
  };
}

/** Project a TMDB TV show onto the card contract. */
export function fromTmdbShow(s: TmdbShowLike): MediaCardItem {
  return {
    id: s.id,
    title: s.name,
    year: getYear(s.first_air_date) ?? undefined,
    posterUrl: getPosterUrl(s.poster_path ?? null, 'w342'),
    backdropUrl: tmdbBackdropUrl(s.backdrop_path),
    overview: s.overview,
    voteAverage: s.vote_average,
    mediaType: 'tv',
    tmdbId: s.id,
  };
}

/** Project either TMDB shape onto the card contract. */
export function fromTmdb(
  item: TmdbMovieLike | TmdbShowLike,
  mediaType: 'movie' | 'tv',
): MediaCardItem {
  return mediaType === 'tv'
    ? fromTmdbShow(item as TmdbShowLike)
    : fromTmdbMovie(item as TmdbMovieLike);
}

/**
 * Looser projection for items whose shape is not fully typed (e.g. the
 * `MediaItem` in RelatedMediaSection, which mixes movie and TV fields).
 */
export function fromLooseTmdb(
  item: {
    id: number;
    title?: string;
    name?: string;
    poster_path?: string | null;
    vote_average?: number;
    release_date?: string;
    first_air_date?: string;
    overview?: string;
  },
  mediaType: 'movie' | 'tv',
): MediaCardItem {
  const dateStr = item.release_date || item.first_air_date;
  return {
    id: item.id,
    title: item.title || item.name || 'Unknown',
    year: getYear(dateStr) ?? undefined,
    posterUrl: getPosterUrl(item.poster_path ?? null, 'w342'),
    overview: item.overview,
    voteAverage: item.vote_average,
    mediaType,
    tmdbId: item.id,
  };
}