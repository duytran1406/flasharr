/**
 * Library Store (task M5-5, extended M7-6)
 *
 * Movies and series from Sonarr and Radarr, read through the library API.
 * Each row includes which acquisition Flasharr has in flight for that title.
 * The acquisition field is kept up to date via `acquisition` realtime events.
 *
 * M7-6: server-side sort and filter via ListQuery params.
 */

import { get } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { CalendarDto } from '$lib/api/generated/CalendarDto';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
import type { MediaCardItem } from '$lib/components/media-card/media-card.types';
import { realtime, type TopicHandlers } from '$lib/api/socket';

/** The part of the realtime socket the store uses. */
export interface Subscriber {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}

/** Filter and sort parameters for the library list API (M7-6). */
export interface LibraryQuery {
  text?: string;
  status?: string;
  year_from?: number;
  year_to?: number;
  rating_min?: number;
  rating_max?: number;
  genres?: string[];
  sort?: string;
  dir?: 'asc' | 'desc';
}

const EVENT_KINDS = new Set(['acquisition_changed', 'acquisition_removed']);

/** URL-encode a single key=value pair. */
function enc(k: string, v: string | number): string {
  return `${encodeURIComponent(k)}=${encodeURIComponent(String(v))}`;
}

/** Build a query string for the library list API (plain, non-reactive). */
function buildQs(query: LibraryQuery): string {
  const parts: string[] = [];
  if (query.text) parts.push(enc('text', query.text));
  if (query.status && query.status !== 'all') parts.push(enc('status', query.status));
  if (query.year_from != null) parts.push(enc('year_from', query.year_from));
  if (query.year_to != null) parts.push(enc('year_to', query.year_to));
  if (query.rating_min != null && query.rating_min > 0)
    parts.push(enc('rating_min', query.rating_min));
  if (query.rating_max != null && query.rating_max < 10)
    parts.push(enc('rating_max', query.rating_max));
  for (const genre of query.genres ?? []) parts.push(enc('genres', genre));
  if (query.sort && query.sort !== 'title') parts.push(enc('sort', query.sort));
  if (query.dir && query.dir !== 'asc') parts.push(enc('dir', query.dir));
  return parts.join('&');
}

/**
 * Tell whether an error is the server's "manager unavailable" 503.
 * The backend returns `unavailable` when no Sonarr/Radarr instance is wired.
 */
function isUnavailable(error: unknown): boolean {
  return (
    error instanceof ApiError &&
    error.status === 503 &&
    (error.code === 'unavailable' || error.code === 'temporarily_unavailable')
  );
}

/** Sonarr and Radarr library content. */
export class LibraryStore {
  movies = $state<LibraryItemDto[]>([]);
  series = $state<LibraryItemDto[]>([]);
  calendar = $state<LibraryItemDto[]>([]);
  moviesTotal = $state(0);
  seriesTotal = $state(0);
  loaded = $state(false);
  loading = $state(false);
  error = $state<string | null>(null);
  /** True when the calendar call got a 503 — no manager configured. */
  disconnected = $state(false);
  /** True when the movies call got a 503 — Radarr not configured. */
  moviesDisconnected = $state(false);
  /** True when the series call got a 503 — Sonarr not configured. */
  seriesDisconnected = $state(false);
  private stopFeed: (() => void) | null = null;

  start(socket: Subscriber = realtime()): void {
    if (this.stopFeed) return;
    const handlers: TopicHandlers = {
      onEvents: (items) => this.onEvents(items),
      onResync: () => {
        if (this.movies.length > 0) void this.loadMovies();
        if (this.series.length > 0) void this.loadSeries();
        if (this.calendar.length > 0) void this.loadCalendar();
      },
    };
    this.stopFeed = socket.subscribe('acquisition', handlers);
  }

  stop(): void {
    this.stopFeed?.();
    this.stopFeed = null;
    this.reset();
  }

  reset(): void {
    this.movies = [];
    this.series = [];
    this.calendar = [];
    this.moviesTotal = 0;
    this.seriesTotal = 0;
    this.loaded = false;
    this.loading = false;
    this.error = null;
    this.disconnected = false;
    this.moviesDisconnected = false;
    this.seriesDisconnected = false;
  }

  async loadMovies(query?: LibraryQuery): Promise<void> {
    this.loading = true;
    try {
      const qs = query ? buildQs(query) : '';
      const path = qs ? `/api/library/movies?${qs}` : '/api/library/movies';
      const page = await get<LibraryListDto>(path);
      this.movies = page.items;
      this.moviesTotal = page.total;
      this.loaded = true;
      this.error = null;
      this.moviesDisconnected = false;
    } catch (error) {
      this.moviesDisconnected = isUnavailable(error);
      this.error = error instanceof Error ? error.message : 'Failed to load movies';
    } finally {
      this.loading = false;
    }
  }

  async loadSeries(query?: LibraryQuery): Promise<void> {
    this.loading = true;
    try {
      const qs = query ? buildQs(query) : '';
      const path = qs ? `/api/library/series?${qs}` : '/api/library/series';
      const page = await get<LibraryListDto>(path);
      this.series = page.items;
      this.seriesTotal = page.total;
      this.loaded = true;
      this.error = null;
      this.seriesDisconnected = false;
    } catch (error) {
      this.seriesDisconnected = isUnavailable(error);
      this.error = error instanceof Error ? error.message : 'Failed to load series';
    } finally {
      this.loading = false;
    }
  }

  async loadCalendar(start?: string, end?: string): Promise<void> {
    this.loading = true;
    try {
      const query: Record<string, string> = {};
      if (start) query.start = start;
      if (end) query.end = end;
      const result = await get<CalendarDto>('/api/library/calendar', { query });
      this.calendar = result.items;
      this.loaded = true;
      this.error = null;
      this.disconnected = false;
    } catch (error) {
      this.disconnected = isUnavailable(error);
      this.error = error instanceof Error ? error.message : 'Failed to load calendar';
    } finally {
      this.loading = false;
    }
  }

  async loadSeriesDetail(id: string): Promise<SeriesDetailDto | null> {
    try {
      return await get<SeriesDetailDto>(`/api/library/series/${id}`);
    } catch (error) {
      this.error = error instanceof Error ? error.message : 'Failed to load series';
      return null;
    }
  }

  private onEvents(items: EventItem[]): void {
    for (const { event } of items) {
      if (!EVENT_KINDS.has(event.kind)) continue;
      const id = 'id' in event ? event.id : null;
      if (!id) continue;
      const state = event.kind === 'acquisition_changed' ? event.state : null;
      this.updateAcquisition(id, state);
    }
  }

  /** Updates the acquisition field on any library item that matches. */
  private updateAcquisition(acquisitionId: string, state: string | null): void {
    for (const list of [this.movies, this.series, this.calendar]) {
      for (const item of list) {
        if (item.acquisition?.id !== acquisitionId) continue;
        if (state) {
          item.acquisition.state = state;
        } else {
          item.acquisition = null;
        }
      }
    }
  }
}

/** The singleton library store. */
export const library = new LibraryStore();

/** Resolve a poster path to a proxied image URL. */
function posterUrl(poster: string | null | undefined): string | null {
  if (!poster) return null;
  if (poster.startsWith('http') || poster.startsWith('/api/')) return poster;
  const clean = poster.replace(/^\//, '');
  return `/api/images/w342/${clean}`;
}

/** Project a LibraryItemDto onto the unified MediaCard contract (M7-6). */
export function fromLibraryItem(item: LibraryItemDto): MediaCardItem {
  return {
    id: String(item.library_id),
    title: item.title,
    year: item.year ?? undefined,
    posterUrl: posterUrl(item.poster),
    mediaType: item.library === 'sonarr' ? 'tv' : 'movie',
    monitored: item.monitored,
    hasFile: item.has_file,
    sizeOnDisk: item.size_on_disk ?? undefined,
    tmdbId: item.tmdb_id ?? undefined,
    tvdbId: item.tvdb_id ?? undefined,
    episodeCount: item.total_episode_count ?? undefined,
    episodeFileCount: item.episode_file_count ?? undefined,
    seasonCount: item.season_count ?? undefined,
    seriesStatus: item.status ?? undefined,
    runtime: item.runtime_minutes ?? undefined,
    voteAverage: item.rating ?? undefined,
  };
}
