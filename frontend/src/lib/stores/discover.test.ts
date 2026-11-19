import { describe, expect, it } from 'vitest';
import {
  UNIFIED_GENRES,
  defaultFilters,
  filtersFromParams,
  filtersToParams,
  genreIdsForKind,
  fromDiscoveryItem,
} from './discover.svelte';
import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';

describe('discover filter state', () => {
  it('round-trips non-default values through URL params', () => {
    const f = {
      ...defaultFilters(),
      kind: 'series' as const,
      list: 'trending' as const,
      genres: [UNIFIED_GENRES[0], UNIFIED_GENRES[2]],
      year: 1999,
      minRating: 6.5,
      maxRating: 9,
      q: 'alien',
    };
    const back = filtersFromParams(filtersToParams(f));
    expect(back).toEqual(f);
  });

  it('omits defaults so a plain popular-movie URL is empty', () => {
    expect(filtersToParams(defaultFilters()).toString()).toBe('');
  });

  it('ignores malformed params', () => {
    const params = new URLSearchParams({
      type: 'book',
      year: 'abc',
      minRating: '99',
      genres: 'Nope',
    });
    const f = filtersFromParams(params);
    expect(f.kind).toBe('movie');
    expect(f.year).toBeNull();
    expect(f.minRating).toBe(10); // out-of-range values are clamped, not dropped
    expect(f.genres).toEqual([]);
  });

  it('resolves genre ids for the active kind only', () => {
    const movie = genreIdsForKind([UNIFIED_GENRES[0], UNIFIED_GENRES[11]], 'movie');
    const tv = genreIdsForKind([UNIFIED_GENRES[0], UNIFIED_GENRES[11]], 'series');
    expect(movie).toEqual([28]);
    expect(tv).toEqual([10759, 10762]);
  });
});

describe('discovery item projection', () => {
  const dto: DiscoveryItemDto = {
    tmdb_id: 13,
    title: 'Alien',
    original_title: 'Alien',
    poster_path: '/abc.jpg',
    backdrop_path: '/def.jpg',
    overview: 'In space no one can hear you scream.',
    release_date: '1979-05-25',
    vote_average: 8.5,
    genre_ids: [27],
    media_type: 'movie',
    library: {
      library_id: 7,
      monitored: true,
      has_file: true,
      path: '/media/movies/Alien',
      quality_profile: 'HD',
      delay_profile: null,
      tags: [],
      root_folder_path: '/media/movies',
    },
    acquisition_state: null,
  };

  it('projects TMDB fields onto the card contract', () => {
    const item = fromDiscoveryItem(dto);
    expect(item.id).toBe(13);
    expect(item.title).toBe('Alien');
    expect(item.year).toBe(1979);
    expect(item.posterUrl).toBe('/api/images/w342/abc.jpg');
    expect(item.backdropUrl).toBe('/api/images/w780/def.jpg');
    expect(item.mediaType).toBe('movie');
    expect(item.monitored).toBe(true);
    expect(item.hasFile).toBe(true);
  });

  it('falls back to the title when there is no tmdb id', () => {
    const item = fromDiscoveryItem({ ...dto, tmdb_id: null });
    expect(item.id).toBe('Alien');
    expect(item.tmdbId).toBeUndefined();
  });
});
