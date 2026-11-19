/**
 * Discover store (task M7-4).
 *
 * One filter-state object that serializes to the URL query, plus a paginated
 * fetch against `GET /api/discovery/discover` (and `/api/discovery/search`
 * when `q` is set). Rating bounds are applied client-side because the backend
 * query does not carry them.
 */

import { SvelteDate, SvelteSet, SvelteURLSearchParams } from 'svelte/reactivity';
import { get } from '$lib/api/client';
import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
import type { MediaCardItem } from '$lib/components/media-card/media-card.types';

export type DiscoverKind = 'movie' | 'series';
export type DiscoverList = 'popular' | 'trending' | 'top_rated' | 'upcoming';

/** Kept as an alias for callers that imported the legacy type. */
export type DiscoverMediaType = 'movie' | 'tv' | 'collections';

export interface UnifiedGenre {
  name: string;
  movieId: number | null;
  tvId: number | null;
}

/**
 * TMDB genre ids shared with the legacy filter bar. Movie and TV genre ids
 * differ for some entries; a genre whose id is `null` for the active kind is
 * hidden from the picker.
 */
export const UNIFIED_GENRES: UnifiedGenre[] = [
  { name: 'Action', movieId: 28, tvId: 10759 },
  { name: 'Adventure', movieId: 12, tvId: 10759 },
  { name: 'Animation', movieId: 16, tvId: 16 },
  { name: 'Comedy', movieId: 35, tvId: 35 },
  { name: 'Crime', movieId: 80, tvId: 80 },
  { name: 'Documentary', movieId: 99, tvId: 99 },
  { name: 'Drama', movieId: 18, tvId: 18 },
  { name: 'Family', movieId: 10751, tvId: 10751 },
  { name: 'Fantasy', movieId: 14, tvId: 10765 },
  { name: 'History', movieId: 36, tvId: null },
  { name: 'Horror', movieId: 27, tvId: null },
  { name: 'Kids', movieId: null, tvId: 10762 },
  { name: 'Music', movieId: 10402, tvId: null },
  { name: 'Mystery', movieId: 9648, tvId: 9648 },
  { name: 'Romance', movieId: 10749, tvId: null },
  { name: 'Sci-Fi', movieId: 878, tvId: 10765 },
  { name: 'Thriller', movieId: 53, tvId: null },
  { name: 'War', movieId: 10752, tvId: 10768 },
  { name: 'Western', movieId: 37, tvId: 37 },
];

export const DISCOVER_LISTS: Array<{ value: DiscoverList; label: string }> = [
  { value: 'popular', label: 'Popular' },
  { value: 'trending', label: 'Trending' },
  { value: 'top_rated', label: 'Top Rated' },
  { value: 'upcoming', label: 'Upcoming' },
];

export interface DiscoverFilters {
  kind: DiscoverKind;
  list: DiscoverList;
  genres: UnifiedGenre[];
  year: number | null;
  minRating: number;
  maxRating: number;
  q: string;
}

export function defaultFilters(): DiscoverFilters {
  return {
    kind: 'movie',
    list: 'popular',
    genres: [],
    year: null,
    minRating: 0,
    maxRating: 10,
    q: '',
  };
}

export function genreIdsForKind(genres: UnifiedGenre[], kind: DiscoverKind): number[] {
  return genres
    .map((g) => (kind === 'movie' ? g.movieId : g.tvId))
    .filter((id): id is number => id !== null);
}

const KIND_VALUES = new Set(['movie', 'series']);
const LIST_VALUES = new Set(['popular', 'trending', 'top_rated', 'upcoming']);

/** Read filters from URL search params; unknown values fall back to defaults. */
export function filtersFromParams(params: URLSearchParams): DiscoverFilters {
  const f = defaultFilters();
  const k = params.get('type');
  if (k && KIND_VALUES.has(k)) f.kind = k as DiscoverKind;
  const l = params.get('list');
  if (l && LIST_VALUES.has(l)) f.list = l as DiscoverList;
  const y = params.get('year');
  if (y) {
    const n = Number(y);
    if (Number.isFinite(n) && n >= 1900 && n <= 2100) f.year = n;
  }
  const g = params.get('genres');
  if (g) {
    const names = new SvelteSet(
      g
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean),
    );
    f.genres = UNIFIED_GENRES.filter((ug) => names.has(ug.name));
  }
  const min = params.get('minRating');
  if (min) {
    const n = Number(min);
    if (Number.isFinite(n)) f.minRating = clamp(n, 0, 10);
  }
  const max = params.get('maxRating');
  if (max) {
    const n = Number(max);
    if (Number.isFinite(n)) f.maxRating = clamp(n, 0, 10);
  }
  const q = params.get('q');
  if (q) f.q = q;
  return f;
}

/** Serialize filters; only non-default values are written so the URL stays short. */
export function filtersToParams(f: DiscoverFilters): SvelteURLSearchParams {
  const p = new SvelteURLSearchParams();
  if (f.kind !== 'movie') p.set('type', f.kind);
  if (f.list !== 'popular') p.set('list', f.list);
  if (f.year != null) p.set('year', String(f.year));
  if (f.genres.length > 0) p.set('genres', f.genres.map((g) => g.name).join(','));
  if (f.minRating > 0) p.set('minRating', String(f.minRating));
  if (f.maxRating < 10) p.set('maxRating', String(f.maxRating));
  if (f.q) p.set('q', f.q);
  return p;
}

function clamp(n: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, n));
}

/** Project a DTO onto the unified MediaCard contract. */
export function fromDiscoveryItem(item: DiscoveryItemDto): MediaCardItem {
  const yearNum = item.release_date ? new SvelteDate(item.release_date).getFullYear() : undefined;
  const year = yearNum != null && Number.isFinite(yearNum) ? yearNum : undefined;
  const posterPath = item.poster_path?.replace(/^\//, '') ?? null;
  const backdropPath = item.backdrop_path?.replace(/^\//, '') ?? null;
  return {
    id: item.tmdb_id ?? item.title,
    title: item.title,
    year,
    posterUrl: posterPath ? `/api/images/w342/${posterPath}` : null,
    backdropUrl: backdropPath ? `/api/images/w780/${backdropPath}` : null,
    overview: item.overview ?? undefined,
    voteAverage: item.vote_average ?? undefined,
    mediaType: item.media_type === 'series' ? 'tv' : 'movie',
    tmdbId: item.tmdb_id ?? undefined,
    monitored: item.library?.monitored,
    hasFile: item.library?.has_file,
  };
}

export class DiscoverStore {
  items = $state<DiscoveryItemDto[]>([]);
  nextPage = $state(1);
  totalPages = $state(1);
  loading = $state(false);
  error = $state<string | null>(null);
  filters = $state<DiscoverFilters>(defaultFilters());

  private controller: AbortController | null = null;
  private requestId = 0;

  get hasMore(): boolean {
    return this.nextPage <= this.totalPages;
  }

  get hasActiveFilters(): boolean {
    const f = this.filters;
    return (
      f.genres.length > 0 || f.year != null || f.minRating > 0 || f.maxRating < 10 || f.q !== ''
    );
  }

  /** Fetch a page. Pass `reset: true` to drop current items (filter change). */
  async search(reset: boolean): Promise<void> {
    const target = reset ? 1 : this.nextPage;
    if (!reset && (this.loading || !this.hasMore)) return;
    this.controller?.abort();
    this.controller = new AbortController();
    const id = ++this.requestId;
    const signal = this.controller.signal;
    const f = this.filters;
    this.loading = true;
    if (reset) this.items = [];

    try {
      let dto: DiscoveryPageDto;
      if (f.q.trim()) {
        dto = await get<DiscoveryPageDto>('/api/discovery/search', {
          query: { kind: f.kind, q: f.q, page: target },
          signal,
        });
      } else {
        const genreIds = genreIdsForKind(f.genres, f.kind);
        dto = await get<DiscoveryPageDto>('/api/discovery/discover', {
          query: {
            kind: f.kind,
            list: f.list,
            genres: genreIds.join(','),
            year: f.year,
            page: target,
          },
          signal,
        });
      }
      if (id !== this.requestId) return;

      let items = dto.items;
      if (f.minRating > 0) items = items.filter((i) => (i.vote_average ?? 0) >= f.minRating);
      if (f.maxRating < 10) items = items.filter((i) => (i.vote_average ?? 0) <= f.maxRating);

      // Drop duplicates across pages so the keyed each never sees the same id twice.
      const seen = new SvelteSet(this.items.map((i) => i.tmdb_id ?? `${i.media_type}:${i.title}`));
      const fresh = items.filter((i) => {
        const key = i.tmdb_id ?? `${i.media_type}:${i.title}`;
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });

      this.items = [...this.items, ...fresh];
      this.nextPage = target + 1;
      this.totalPages = Math.max(1, dto.total_pages);
      this.error = null;
    } catch (err) {
      if (err instanceof DOMException && err.name === 'AbortError') return;
      if (id !== this.requestId) return;
      this.error = err instanceof Error ? err.message : 'Failed to load discovery results';
    } finally {
      if (id === this.requestId) this.loading = false;
    }
  }

  clearFilters(): void {
    const kind = this.filters.kind;
    this.filters = { ...defaultFilters(), kind };
  }

  reset(): void {
    this.controller?.abort();
    this.items = [];
    this.nextPage = 1;
    this.totalPages = 1;
    this.loading = false;
    this.error = null;
    this.filters = defaultFilters();
  }
}
