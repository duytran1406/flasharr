/**
 * Home page store (task M7-3).
 *
 * Loads each dashboard section from its own API. Components read slices
 * of this store; sections load independently so one slow endpoint does not
 * block the others.
 */

import { get } from '$lib/api/client';
import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
import type { CalendarDto } from '$lib/api/generated/CalendarDto';
import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
import type { AcquisitionPage } from '$lib/api/generated/AcquisitionPage';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';

/** Trending movies for the hero carousel. */
export interface TrendingState {
  items: DiscoveryItemDto[];
  loading: boolean;
  error: string | null;
}

/** Library counts for the summary card. */
export interface LibrarySummary {
  movieCount: number;
  moviesWithFiles: number;
  seriesCount: number;
  episodeCount: number;
  episodesWithFiles: number;
  sonarrConnected: boolean;
  radarrConnected: boolean;
}

export interface LibrarySummaryState {
  data: LibrarySummary | null;
  loading: boolean;
  error: string | null;
}

/** Per-service health from /api/providers/status. */
export interface ServiceHealth {
  plugin: string;
  name: string;
  enabled: boolean;
  healthy: boolean | null;
  message: string;
}

export interface HealthState {
  services: ServiceHealth[];
  loading: boolean;
  error: string | null;
}

/** Calendar items for the mini calendar widget. */
export interface CalendarState {
  items: LibraryItemDto[];
  loading: boolean;
  error: string | null;
}

/** Active acquisitions for the queue widget. */
export interface ActiveQueueState {
  items: AcquisitionDto[];
  loading: boolean;
  error: string | null;
}

/** Recent import events for RecentlyAdded. */
export interface RecentState {
  items: LibraryItemDto[];
  loading: boolean;
  error: string | null;
}

const ACTIVE_STATES = new Set(['downloading', 'queued', 'resolving', 'waiting']);

class HomeStore {
  trending = $state<TrendingState>({ items: [], loading: true, error: null });
  library = $state<LibrarySummaryState>({ data: null, loading: true, error: null });
  health = $state<HealthState>({ services: [], loading: true, error: null });
  calendar = $state<CalendarState>({ items: [], loading: true, error: null });
  queue = $state<ActiveQueueState>({ items: [], loading: true, error: null });
  recent = $state<RecentState>({ items: [], loading: true, error: null });

  private trendingLoaded = false;
  private libraryLoaded = false;
  private healthLoaded = false;
  private calendarLoaded = false;
  private queueLoaded = false;
  private recentLoaded = false;

  /** Load all sections. Idempotent per section. */
  loadAll(): void {
    this.loadTrending();
    this.loadLibrary();
    this.loadHealth();
    this.loadCalendar();
    this.loadQueue();
    this.loadRecent();
  }

  async loadTrending(): Promise<void> {
    if (this.trendingLoaded) return;
    this.trendingLoaded = true;
    try {
      const page = await get<DiscoveryPageDto>('/api/discovery/trending', {
        query: { kind: 'movie', page: 1 },
      });
      this.trending = { items: page.items, loading: false, error: null };
    } catch (e) {
      this.trending = {
        items: [],
        loading: false,
        error: e instanceof Error ? e.message : 'Failed to load trending',
      };
    }
  }

  async loadLibrary(): Promise<void> {
    if (this.libraryLoaded) return;
    this.libraryLoaded = true;
    try {
      const [movies, series] = await Promise.all([
        get<LibraryListDto>('/api/library/movies').catch(() => null),
        get<LibraryListDto>('/api/library/series').catch(() => null),
      ]);

      const movieItems = movies?.items ?? [];
      const seriesItems = series?.items ?? [];

      const movieCount = movies?.total ?? 0;
      const seriesCount = series?.total ?? 0;
      const moviesWithFiles = movieItems.filter((m) => m.has_file).length;
      const episodeCount = seriesItems.reduce((sum, s) => sum + (s.total_episode_count ?? 0), 0);
      const episodesWithFiles = seriesItems.reduce(
        (sum, s) => sum + (s.episode_file_count ?? 0),
        0,
      );

      this.library = {
        data: {
          movieCount,
          moviesWithFiles,
          seriesCount,
          episodeCount,
          episodesWithFiles,
          sonarrConnected: series !== null,
          radarrConnected: movies !== null,
        },
        loading: false,
        error: null,
      };
    } catch (e) {
      this.library = {
        data: null,
        loading: false,
        error: e instanceof Error ? e.message : 'Failed to load library',
      };
    }
  }

  async loadHealth(): Promise<void> {
    if (this.healthLoaded) return;
    this.healthLoaded = true;
    try {
      const statuses = await get<ProviderStatusDto[]>('/api/providers/status');
      const services: ServiceHealth[] = statuses
        .filter((s) => s.plugin === 'sonarr' || s.plugin === 'radarr')
        .map((s) => ({
          plugin: s.plugin,
          name: s.name,
          enabled: s.enabled,
          healthy: s.last_check?.healthy ?? null,
          message: s.last_check?.message ?? '',
        }));
      this.health = { services, loading: false, error: null };
    } catch (e) {
      this.health = {
        services: [],
        loading: false,
        error: e instanceof Error ? e.message : 'Failed to load health',
      };
    }
  }

  async loadCalendar(): Promise<void> {
    if (this.calendarLoaded) return;
    this.calendarLoaded = true;
    try {
      const now = Date.now();
      const end = now + 14 * 24 * 60 * 60 * 1000;
      const result = await get<CalendarDto>('/api/library/calendar', {
        query: { from: String(now), to: String(end) },
      });
      this.calendar = { items: result.items, loading: false, error: null };
    } catch (e) {
      this.calendar = {
        items: [],
        loading: false,
        error: e instanceof Error ? e.message : 'Failed to load calendar',
      };
    }
  }

  async loadQueue(): Promise<void> {
    if (this.queueLoaded) return;
    this.queueLoaded = true;
    try {
      const page = await get<AcquisitionPage>('/api/acquisitions', {
        query: { sort: 'created_desc', limit: '5' },
      });
      const active = page.items.filter((a) => ACTIVE_STATES.has(a.state));
      this.queue = { items: active.slice(0, 5), loading: false, error: null };
    } catch (e) {
      this.queue = {
        items: [],
        loading: false,
        error: e instanceof Error ? e.message : 'Failed to load queue',
      };
    }
  }

  async loadRecent(): Promise<void> {
    if (this.recentLoaded) return;
    this.recentLoaded = true;
    try {
      const [movies, series] = await Promise.all([
        get<LibraryListDto>('/api/library/movies').catch(() => null),
        get<LibraryListDto>('/api/library/series').catch(() => null),
      ]);

      // The library API does not expose an `added` timestamp on LibraryItemDto,
      // so there is no field to sort by. Take the lists in the order the API
      // returns them (most recent first from the manager adapters) and cap at 10.
      // See M7-3 report: `added` is a genuine parity gap.
      const items = [...(movies?.items ?? []), ...(series?.items ?? [])].slice(0, 10);
      this.recent = { items, loading: false, error: null };
    } catch (e) {
      this.recent = {
        items: [],
        loading: false,
        error: e instanceof Error ? e.message : 'Failed to load recent',
      };
    }
  }

  reset(): void {
    this.trendingLoaded = false;
    this.libraryLoaded = false;
    this.healthLoaded = false;
    this.calendarLoaded = false;
    this.queueLoaded = false;
    this.recentLoaded = false;
    this.trending = { items: [], loading: true, error: null };
    this.library = { data: null, loading: true, error: null };
    this.health = { services: [], loading: true, error: null };
    this.calendar = { items: [], loading: true, error: null };
    this.queue = { items: [], loading: true, error: null };
    this.recent = { items: [], loading: true, error: null };
  }
}

export const home = new HomeStore();
