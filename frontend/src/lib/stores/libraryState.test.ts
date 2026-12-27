import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  clearLibraryState,
  loadLibraryState,
  saveLibraryState,
  type LibrarySnapshot,
} from './libraryState';

function createMemoryStorage(): Storage {
  const store = new Map<string, string>();
  return {
    get length() {
      return store.size;
    },
    clear() {
      store.clear();
    },
    getItem(key: string) {
      return store.has(key) ? (store.get(key) ?? null) : null;
    },
    key(index: number) {
      return Array.from(store.keys())[index] ?? null;
    },
    removeItem(key: string) {
      store.delete(key);
    },
    setItem(key: string, value: string) {
      store.set(key, String(value));
    },
  };
}

describe('libraryState persistence', () => {
  beforeEach(() => {
    vi.stubGlobal('window', { sessionStorage: createMemoryStorage() });
    clearLibraryState();
  });

  it('saves and loads tab, viewMode, search, filters, visibleCount, and scrollTop', () => {
    const snapshot: LibrarySnapshot = {
      activeTab: 'tv',
      viewMode: 'list',
      searchQuery: 'jade',
      sortBy: 'year',
      filterStatus: 'missing',
      filterProfile: 'HD-1080p',
      selectedGenres: [{ name: 'Drama', movieId: 18, tvId: 18 }],
      selectedProviders: [8],
      originCountry: 'CN',
      fromYear: '2020',
      toYear: '2026',
      minRating: 7,
      maxRating: 9.5,
      visibleCount: 72,
      scrollTop: 420,
    };

    saveLibraryState(snapshot);
    const loaded = loadLibraryState();
    expect(loaded).toEqual(snapshot);

    // Mutating returned arrays should not corrupt stored snapshot
    loaded?.selectedProviders.push(999);
    expect(loadLibraryState()?.selectedProviders).toEqual([8]);
  });

  it('restores safely from sessionStorage and sanitizes invalid fields', () => {
    window.sessionStorage.setItem(
      'flasharr:library-state:v1',
      JSON.stringify({
        activeTab: 'collections',
        viewMode: 'invalid',
        searchQuery: 123,
        sortBy: '',
        filterStatus: '',
        filterProfile: '',
        selectedProviders: [8, 'bad'],
        visibleCount: 10,
        scrollTop: -50,
      }),
    );

    expect(loadLibraryState()).toEqual({
      activeTab: 'collections',
      viewMode: 'grid',
      searchQuery: '',
      sortBy: 'title',
      filterStatus: 'all',
      filterProfile: 'all',
      selectedGenres: [],
      selectedProviders: [8],
      originCountry: '',
      fromYear: '',
      toYear: '',
      minRating: 0,
      maxRating: 10,
      visibleCount: 36,
      scrollTop: 0,
    });
  });

  it('returns null on corrupted JSON or invalid activeTab', () => {
    window.sessionStorage.setItem('flasharr:library-state:v1', '{broken');
    expect(loadLibraryState()).toBeNull();

    window.sessionStorage.setItem(
      'flasharr:library-state:v1',
      JSON.stringify({ activeTab: 'unknown' }),
    );
    expect(loadLibraryState()).toBeNull();
  });
});
