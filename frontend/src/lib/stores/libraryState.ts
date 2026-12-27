import type { UnifiedGenre } from '$lib/components/discover/DiscoverFilterBar.svelte';

export type LibraryTab = 'tv' | 'movies' | 'collections';

const STORAGE_KEY = 'flasharr:library-state:v1';
const DEFAULT_VISIBLE_COUNT = 36;

export interface LibrarySnapshot {
  activeTab: LibraryTab;
  viewMode: 'grid' | 'list';
  searchQuery: string;
  sortBy: string;
  filterStatus: string;
  filterProfile: string;
  selectedGenres: UnifiedGenre[];
  selectedProviders: number[];
  originCountry: string;
  fromYear: string;
  toYear: string;
  minRating: number;
  maxRating: number;
  visibleCount: number;
  scrollTop: number;
}

let memorySnapshot: LibrarySnapshot | null = null;

function isValidTab(value: unknown): value is LibraryTab {
  return value === 'movies' || value === 'tv' || value === 'collections';
}

function sanitizeSnapshot(raw: unknown): LibrarySnapshot | null {
  if (!raw || typeof raw !== 'object') return null;
  const obj = raw as Partial<LibrarySnapshot>;
  if (!isValidTab(obj.activeTab)) return null;
  return {
    activeTab: obj.activeTab,
    viewMode: obj.viewMode === 'list' ? 'list' : 'grid',
    searchQuery: typeof obj.searchQuery === 'string' ? obj.searchQuery : '',
    sortBy: typeof obj.sortBy === 'string' && obj.sortBy ? obj.sortBy : 'title',
    filterStatus: typeof obj.filterStatus === 'string' && obj.filterStatus ? obj.filterStatus : 'all',
    filterProfile:
      typeof obj.filterProfile === 'string' && obj.filterProfile ? obj.filterProfile : 'all',
    selectedGenres: Array.isArray(obj.selectedGenres) ? obj.selectedGenres : [],
    selectedProviders: Array.isArray(obj.selectedProviders)
      ? obj.selectedProviders.filter((id): id is number => typeof id === 'number')
      : [],
    originCountry: typeof obj.originCountry === 'string' ? obj.originCountry : '',
    fromYear: typeof obj.fromYear === 'string' ? obj.fromYear : '',
    toYear: typeof obj.toYear === 'string' ? obj.toYear : '',
    minRating: typeof obj.minRating === 'number' && Number.isFinite(obj.minRating) ? obj.minRating : 0,
    maxRating:
      typeof obj.maxRating === 'number' && Number.isFinite(obj.maxRating) ? obj.maxRating : 10,
    visibleCount:
      typeof obj.visibleCount === 'number' &&
      Number.isFinite(obj.visibleCount) &&
      obj.visibleCount >= DEFAULT_VISIBLE_COUNT
        ? obj.visibleCount
        : DEFAULT_VISIBLE_COUNT,
    scrollTop:
      typeof obj.scrollTop === 'number' && Number.isFinite(obj.scrollTop) && obj.scrollTop >= 0
        ? obj.scrollTop
        : 0,
  };
}

export function saveLibraryState(snapshot: LibrarySnapshot): void {
  const normalized: LibrarySnapshot = {
    ...snapshot,
    selectedGenres: [...snapshot.selectedGenres],
    selectedProviders: [...snapshot.selectedProviders],
  };
  memorySnapshot = normalized;

  if (typeof window === 'undefined' || !window.sessionStorage) return;
  try {
    window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(normalized));
  } catch {
    // Ignore storage quota / privacy-mode errors; in-memory snapshot still works.
  }
}

export function loadLibraryState(): LibrarySnapshot | null {
  if (memorySnapshot) {
    return {
      ...memorySnapshot,
      selectedGenres: [...memorySnapshot.selectedGenres],
      selectedProviders: [...memorySnapshot.selectedProviders],
    };
  }

  if (typeof window === 'undefined' || !window.sessionStorage) return null;
  try {
    const raw = window.sessionStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed = sanitizeSnapshot(JSON.parse(raw));
    if (parsed) memorySnapshot = parsed;
    return parsed;
  } catch {
    return null;
  }
}

export function clearLibraryState(): void {
  memorySnapshot = null;
  if (typeof window === 'undefined' || !window.sessionStorage) return;
  try {
    window.sessionStorage.removeItem(STORAGE_KEY);
  } catch {
    // Ignore storage errors.
  }
}
