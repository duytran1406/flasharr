import { beforeEach, describe, expect, it } from 'vitest';
import {
  clearDiscoverState,
  loadDiscoverState,
  saveDiscoverState,
  type DiscoverSnapshot,
} from '../discoverState';

describe('discoverState persistence', () => {
  beforeEach(() => {
    clearDiscoverState();
  });

  it('saves and restores filters, search, tab, items, pagination, and scroll position', () => {
    const snapshot: DiscoverSnapshot = {
      mediaType: 'tv',
      sortBy: 'vote_average.desc',
      searchQuery: 'severance',
      fromYear: '2022',
      toYear: '2025',
      selectedGenres: [{ name: 'Drama', movieId: 18, tvId: 18 }],
      selectedProviders: [350],
      originCountry: 'US',
      minRating: 7.5,
      maxRating: 9.5,
      items: [
        {
          id: 95396,
          name: 'Severance',
          overview: 'Work-life balance.',
          first_air_date: '2022-02-18',
          vote_average: 8.4,
          genre_ids: [18],
        } as never,
      ],
      currentPage: 3,
      hasMore: true,
      discoveredLibrary: { 'tv:95396': { monitored: true, hasFile: true } },
      scrollTop: 840,
    };

    saveDiscoverState(snapshot);
    const restored = loadDiscoverState();
    expect(restored).toEqual(snapshot);

    // Returned arrays are cloned so external mutation does not corrupt cache
    restored!.selectedProviders.push(8);
    expect(loadDiscoverState()!.selectedProviders).toEqual([350]);
  });

  it('clears saved state cleanly', () => {
    saveDiscoverState({
      mediaType: 'movie',
      sortBy: 'popularity.desc',
      searchQuery: 'dune',
      fromYear: '',
      toYear: '',
      selectedGenres: [],
      selectedProviders: [],
      originCountry: '',
      minRating: 0,
      maxRating: 10,
      items: [],
      currentPage: 1,
      hasMore: true,
      discoveredLibrary: {},
      scrollTop: 120,
    });
    expect(loadDiscoverState()?.searchQuery).toBe('dune');
    clearDiscoverState();
    expect(loadDiscoverState()).toBeNull();
  });
});
