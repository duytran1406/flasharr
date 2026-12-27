import type {
  DiscoverMediaType,
  UnifiedGenre,
} from '$lib/components/discover/DiscoverFilterBar.svelte';
import type { DiscoverItem } from '$lib/components/discover/DiscoverResultsGrid.svelte';
import type { CardLibraryState } from '$lib/utils/mediaCardStatus';

const STORAGE_KEY = 'flasharr:discover-state:v1';
const MAX_SESSION_ITEMS = 200;

export interface DiscoverSnapshot {
  mediaType: DiscoverMediaType;
  sortBy: string;
  searchQuery: string;
  fromYear: string;
  toYear: string;
  selectedGenres: UnifiedGenre[];
  selectedProviders: number[];
  originCountry: string;
  minRating: number;
  maxRating: number;
  items: DiscoverItem[];
  currentPage: number;
  hasMore: boolean;
  discoveredLibrary: Record<string, CardLibraryState>;
  scrollTop: number;
}

let memorySnapshot: DiscoverSnapshot | null = null;

function isValidMediaType(value: unknown): value is DiscoverMediaType {
  return value === 'movie' || value === 'tv';
}

function sanitizeSnapshot(raw: unknown): DiscoverSnapshot | null {
  if (!raw || typeof raw !== 'object') return null;
  const obj = raw as Partial<DiscoverSnapshot>;
  if (!isValidMediaType(obj.mediaType)) return null;
  return {
    mediaType: obj.mediaType,
    sortBy: typeof obj.sortBy === 'string' && obj.sortBy ? obj.sortBy : 'popularity.desc',
    searchQuery: typeof obj.searchQuery === 'string' ? obj.searchQuery : '',
    fromYear: typeof obj.fromYear === 'string' ? obj.fromYear : '',
    toYear: typeof obj.toYear === 'string' ? obj.toYear : '',
    selectedGenres: Array.isArray(obj.selectedGenres) ? obj.selectedGenres : [],
    selectedProviders: Array.isArray(obj.selectedProviders)
      ? obj.selectedProviders.filter((id): id is number => typeof id === 'number')
      : [],
    originCountry: typeof obj.originCountry === 'string' ? obj.originCountry : '',
    minRating: typeof obj.minRating === 'number' && Number.isFinite(obj.minRating) ? obj.minRating : 0,
    maxRating: typeof obj.maxRating === 'number' && Number.isFinite(obj.maxRating) ? obj.maxRating : 10,
    items: Array.isArray(obj.items) ? obj.items : [],
    currentPage:
      typeof obj.currentPage === 'number' && Number.isFinite(obj.currentPage) && obj.currentPage >= 1
        ? obj.currentPage
        : 1,
    hasMore: typeof obj.hasMore === 'boolean' ? obj.hasMore : true,
    discoveredLibrary:
      obj.discoveredLibrary && typeof obj.discoveredLibrary === 'object'
        ? obj.discoveredLibrary
        : {},
    scrollTop:
      typeof obj.scrollTop === 'number' && Number.isFinite(obj.scrollTop) && obj.scrollTop >= 0
        ? obj.scrollTop
        : 0,
  };
}

export function saveDiscoverState(snapshot: DiscoverSnapshot): void {
  const normalized: DiscoverSnapshot = {
    ...snapshot,
    selectedGenres: [...snapshot.selectedGenres],
    selectedProviders: [...snapshot.selectedProviders],
    items: [...snapshot.items],
    discoveredLibrary: { ...snapshot.discoveredLibrary },
  };
  memorySnapshot = normalized;

  if (typeof window === 'undefined' || !window.sessionStorage) return;
  try {
    const compact: DiscoverSnapshot = {
      ...normalized,
      items: normalized.items.slice(0, MAX_SESSION_ITEMS),
    };
    window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(compact));
  } catch {
    // Ignore storage quota / privacy-mode errors; in-memory snapshot still works.
  }
}

export function loadDiscoverState(): DiscoverSnapshot | null {
  if (memorySnapshot) {
    return {
      ...memorySnapshot,
      selectedGenres: [...memorySnapshot.selectedGenres],
      selectedProviders: [...memorySnapshot.selectedProviders],
      items: [...memorySnapshot.items],
      discoveredLibrary: { ...memorySnapshot.discoveredLibrary },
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

export function clearDiscoverState(): void {
  memorySnapshot = null;
  if (typeof window === 'undefined' || !window.sessionStorage) return;
  try {
    window.sessionStorage.removeItem(STORAGE_KEY);
  } catch {
    // Ignore storage errors.
  }
}
