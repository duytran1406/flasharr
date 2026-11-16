/**
 * Library Store (task M5-5, ADR 0010)
 *
 * Movies and series from Sonarr and Radarr, read through the library API.
 * Each row includes which acquisition Flasharr has in flight for that title.
 * The acquisition field is kept up to date via `acquisition` realtime events.
 */

import { get } from '$lib/api/client';
import type { CalendarDto } from '$lib/api/generated/CalendarDto';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
import { realtime, type TopicHandlers } from '$lib/api/socket';

/** The part of the realtime socket the store uses. */
export interface Subscriber {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}

const EVENT_KINDS = new Set(['acquisition_changed', 'acquisition_removed']);

/** Sonarr and Radarr library content. */
export class LibraryStore {
  movies = $state<LibraryItemDto[]>([]);
  series = $state<LibraryItemDto[]>([]);
  calendar = $state<LibraryItemDto[]>([]);
  loaded = $state(false);
  error = $state<string | null>(null);
  private stopFeed: (() => void) | null = null;

  start(socket: Subscriber = realtime()): void {
    if (this.stopFeed) return;
    const handlers: TopicHandlers = {
      onEvents: (items) => this.onEvents(items),
      onResync: () => {
        // A resync means state changed dramatically; reload all open lists.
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
    this.loaded = false;
    this.error = null;
  }

  async loadMovies(): Promise<void> {
    try {
      const page = await get<LibraryListDto>('/api/library/movies');
      this.movies = page.items;
      this.loaded = true;
      this.error = null;
    } catch (error) {
      this.error = error instanceof Error ? error.message : 'Failed to load movies';
    }
  }

  async loadSeries(): Promise<void> {
    try {
      const page = await get<LibraryListDto>('/api/library/series');
      this.series = page.items;
      this.loaded = true;
      this.error = null;
    } catch (error) {
      this.error = error instanceof Error ? error.message : 'Failed to load series';
    }
  }

  async loadCalendar(start?: string, end?: string): Promise<void> {
    try {
      const query: Record<string, string> = {};
      if (start) query.start = start;
      if (end) query.end = end;
      const result = await get<CalendarDto>('/api/library/calendar', { query });
      this.calendar = result.items;
      this.loaded = true;
      this.error = null;
    } catch (error) {
      this.error = error instanceof Error ? error.message : 'Failed to load calendar';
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
