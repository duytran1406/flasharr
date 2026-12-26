import { SvelteSet } from 'svelte/reactivity';
import { del, get, post } from '$lib/api/client';
import type { GrabResponse } from '$lib/api/generated/GrabResponse';
import type { GrabPath } from './search.paths';
import type { SearchSessionDto } from '$lib/api/generated/SearchSessionDto';
import type { SearchStatusDto } from '$lib/api/generated/SearchStatusDto';
import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
import type { TargetDto } from '$lib/api/generated/TargetDto';
import { realtime, type TopicHandlers } from '$lib/api/socket';
import { applyEvents, clearNew, initialState, type SearchState } from './search.reducer';

export interface Subscriber {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}
type Events = Parameters<TopicHandlers['onEvents']>[0];

/** Client-side warm cache TTL (45 minutes, matching backend retention). */
export const SMART_SEARCH_CACHE_TTL_MS = 45 * 60 * 1000;

export interface BackgroundSearchDoneInfo {
  key: string;
  media: MediaRefDto;
  target: TargetDto;
  label: string;
  rowCount: number;
  candidateCount: number;
  sessionId: string;
}

export interface DetachedSearchInfo {
  key: string;
  label: string;
  wasRunning: boolean;
  rowCount: number;
  sourcesDone: number;
  sourcesTotal: number;
}

export interface OpenSearchOptions {
  forceRefresh?: boolean;
  label?: string;
  socket?: Subscriber;
  onBackgroundComplete?: (info: BackgroundSearchDoneInfo) => void;
}

interface WarmSearchEntry {
  key: string;
  media: MediaRefDto;
  target: TargetDto;
  label: string;
  session: SearchSessionDto | null;
  state: SearchState;
  error: string | null;
  starting: boolean;
  grabbed: Record<string, 'sent' | 'duplicate' | 'error'>;
  finishedAt: number | null;
  stopFeed: (() => void) | null;
  recovery: { events: Events; again: boolean } | null;
  attached: SearchStore | null;
  notified: boolean;
  onBackgroundComplete?: (info: BackgroundSearchDoneInfo) => void;
  requestToken: number;
}

// eslint-disable-next-line svelte/prefer-svelte-reactivity
const warmCache = new Map<string, WarmSearchEntry>();
let nextRequestToken = 1;

/** Canonical cache key matching the backend `SearchCacheKey`. */
export function smartSearchCacheKey(media: MediaRefDto, target: TargetDto): string {
  let idPart: string;
  if (media.tmdb != null && media.tmdb > 0) {
    idPart = `tmdb:${media.tmdb}`;
  } else if (media.tvdb != null && media.tvdb > 0) {
    idPart = `tvdb:${media.tvdb}`;
  } else if (media.imdb?.trim()) {
    idPart = `imdb:${media.imdb.trim().toLowerCase()}`;
  } else {
    const normalizedTitle = media.title.trim().toLowerCase().replace(/\s+/g, ' ');
    idPart = `title:${normalizedTitle}:${media.year ?? ''}`;
  }

  let targetPart: string;
  if (target.kind === 'movie') {
    targetPart = 'movie';
  } else if (target.kind === 'season') {
    targetPart = `season:${target.season}`;
  } else {
    targetPart = `episode:${target.season}:${target.episode}`;
  }

  return `${media.type}:${idPart}:${targetPart}`;
}

/** Stops all background feeds and clears the in-memory warm cache (used by tests). */
export function resetSmartSearchWarmCache(): void {
  for (const entry of warmCache.values()) {
    entry.stopFeed?.();
    entry.stopFeed = null;
    entry.attached = null;
  }
  warmCache.clear();
}

function pruneExpiredCache(now = Date.now()): void {
  for (const [key, entry] of warmCache.entries()) {
    if (entry.finishedAt !== null && now - entry.finishedAt >= SMART_SEARCH_CACHE_TTL_MS) {
      entry.stopFeed?.();
      entry.stopFeed = null;
      warmCache.delete(key);
    }
  }
}

function stripNewFlags(state: SearchState): SearchState {
  if (!state.rows.some((row) => row.new)) return state;
  return {
    ...state,
    rows: state.rows.map((row) => (row.new ? { ...row, new: false } : row)),
  };
}

function statusToState(status: SearchStatusDto, prev: SearchState): SearchState {
  return {
    lifecycle: status.state,
    sources: status.sources.map((s) => {
      const existing = prev.sources.find((old) => old.source === s.source);
      return {
        source: s.source,
        label: existing?.label ?? (s.source === 'fshare-catalog' ? 'Fshare' : s.source),
        state: s.state,
        count: s.count,
        message: s.message,
        startedAt: existing?.startedAt ?? Date.now(),
      };
    }),
    rows: status.rows,
    total: status.rows.reduce((sum, row) => sum + row.candidates.length, 0),
  };
}

async function cancelRemote(id: string): Promise<void> {
  try {
    await del(`/api/searches/${encodeURIComponent(id)}`);
  } catch {
    /* Server grace period reaps abandoned sessions. */
  }
}

export class SearchStore {
  state = $state<SearchState>(initialState());
  session = $state<SearchSessionDto | null>(null);
  error = $state<string | null>(null);
  starting = $state(false);
  fromCache = $state(false);
  cachedAt = $state<number | null>(null);
  resumed = $state(false);
  grabbed = $state<Record<string, 'sent' | 'duplicate' | 'error'>>({});
  busy = $state<Set<string>>(new SvelteSet());
  private generation = 0;
  private stopFeed: (() => void) | null = null;
  private newTimers = new SvelteSet<ReturnType<typeof setTimeout>>();
  private recovery: { events: Events; again: boolean } | null = null;
  private activeEntry: WarmSearchEntry | null = null;

  /**
   * Opens a Smart Search session using the 45-minute warm cache:
   * - If an identical search is already running, re-attaches without a duplicate POST.
   * - If an identical search finished within 45 min, displays cached results immediately.
   * - When `forceRefresh` is true, evicts the cached/running entry and starts fresh.
   */
  async open(
    media: MediaRefDto,
    target: TargetDto,
    options: OpenSearchOptions = {},
  ): Promise<void> {
    const now = Date.now();
    pruneExpiredCache(now);
    this.detach();

    const key = smartSearchCacheKey(media, target);
    const label = options.label ?? media.title;
    const socket = options.socket ?? realtime();

    if (!options.forceRefresh) {
      const existing = warmCache.get(key);
      if (existing) {
        if ((existing.starting || existing.state.lifecycle === 'running') && !existing.error) {
          if (options.onBackgroundComplete) {
            existing.onBackgroundComplete = options.onBackgroundComplete;
          }
          existing.label = label;
          this.attachEntry(existing, false, true);
          return;
        }
        if (
          existing.state.lifecycle === 'finished' &&
          existing.finishedAt !== null &&
          now - existing.finishedAt < SMART_SEARCH_CACHE_TTL_MS
        ) {
          existing.state = stripNewFlags(existing.state);
          this.attachEntry(existing, true, false);
          return;
        }
      }
    } else {
      this.evictEntry(key);
    }

    const entry: WarmSearchEntry = {
      key,
      media,
      target,
      label,
      session: null,
      state: initialState(),
      error: null,
      starting: true,
      grabbed: {},
      finishedAt: null,
      stopFeed: null,
      recovery: null,
      attached: this,
      notified: false,
      onBackgroundComplete: options.onBackgroundComplete,
      requestToken: nextRequestToken++,
    };
    warmCache.set(key, entry);
    this.activeEntry = entry;
    this.session = null;
    this.state = initialState();
    this.error = null;
    this.starting = true;
    this.fromCache = false;
    this.cachedAt = null;
    this.resumed = false;
    this.grabbed = {};
    this.busy = new SvelteSet();

    try {
      const session = await post<SearchSessionDto>('/api/searches', {
        media,
        target,
        ...(options.forceRefresh ? { force_refresh: true } : {}),
      });
      if (warmCache.get(key) !== entry) {
        if (!session.cached && !session.resumed) {
          await cancelRemote(session.id);
        }
        return;
      }

      entry.session = session;
      if (session.cached) {
        const ageMs = (session.cached_age_secs ?? 0) * 1000;
        const status = await get<SearchStatusDto>(
          `/api/searches/${encodeURIComponent(session.id)}`,
        );
        if (warmCache.get(key) !== entry) return;
        entry.state = stripNewFlags(statusToState(status, entry.state));
        entry.state.lifecycle = 'finished';
        entry.finishedAt = Date.now() - ageMs;
        entry.starting = false;
        if (entry.attached === this) {
          this.syncFromEntry(entry, true, false);
        } else {
          this.notifyBackgroundComplete(entry);
        }
        return;
      }

      entry.starting = false;
      this.syncFromEntry(entry, false, Boolean(session.resumed));
      entry.stopFeed = socket.subscribe(session.topic, {
        onEvents: (items) => {
          if (warmCache.get(key) !== entry) return;
          if (entry.recovery) entry.recovery.events.push(...items);
          else this.applyEntryEvents(entry, items);
        },
        onResync: () => {
          if (warmCache.get(key) === entry) void this.reloadEntry(entry);
        },
      });
      if (session.resumed) {
        void this.reloadEntry(entry);
      }
    } catch (err) {
      if (warmCache.get(key) !== entry) return;
      warmCache.delete(key);
      entry.starting = false;
      entry.error = err instanceof Error ? err.message : String(err);
      if (entry.attached === this) {
        this.activeEntry = null;
        this.starting = false;
        this.error = entry.error;
      }
    }
  }

  /** Detaches the modal UI without cancelling or unsubscribing the background search. */
  detach(): DetachedSearchInfo | null {
    this.clearTimers();
    this.recovery = null;
    if (!this.activeEntry) return null;
    const entry = this.activeEntry;
    const sourcesTotal = entry.state.sources.length;
    const sourcesDone = entry.state.sources.filter(
      (s) => s.state === 'done' || s.state === 'failed' || s.state === 'timed_out',
    ).length;
    const info: DetachedSearchInfo = {
      key: entry.key,
      label: entry.label,
      wasRunning: (entry.starting || entry.state.lifecycle === 'running') && !entry.error,
      rowCount: entry.state.rows.length,
      sourcesDone,
      sourcesTotal,
    };
    if (entry.attached === this) {
      entry.attached = null;
    }
    this.activeEntry = null;
    return info;
  }

  /** Explicitly cancels the active search on the server and removes it from warm cache. */
  async cancelCurrent(): Promise<void> {
    if (!this.activeEntry) {
      await this.close();
      return;
    }
    const entry = this.activeEntry;
    const id = entry.session?.id;
    this.activeEntry = null;
    entry.attached = null;
    entry.stopFeed?.();
    entry.stopFeed = null;
    if (warmCache.get(entry.key) === entry) {
      warmCache.delete(entry.key);
    }
    this.clearTimers();
    this.recovery = null;
    this.state = initialState();
    this.session = null;
    this.starting = false;
    this.error = null;
    this.fromCache = false;
    this.cachedAt = null;
    this.resumed = false;
    this.grabbed = {};
    this.busy = new SvelteSet();
    if (id) await cancelRemote(id);
  }

  async start(
    media: MediaRefDto,
    target: TargetDto,
    socket: Subscriber = realtime(),
  ): Promise<void> {
    void this.close();
    const generation = this.generation;
    this.starting = true;
    try {
      const session = await post<SearchSessionDto>('/api/searches', { media, target });
      if (generation !== this.generation) {
        await cancelRemote(session.id);
        return;
      }
      this.session = session;
      this.stopFeed = socket.subscribe(session.topic, {
        onEvents: (items) => {
          if (generation !== this.generation) return;
          if (this.recovery) this.recovery.events.push(...items);
          else this.onEvents(items);
        },
        onResync: () => {
          if (generation === this.generation) void this.reload(generation);
        },
      });
    } catch (err) {
      if (generation === this.generation)
        this.error = err instanceof Error ? err.message : String(err);
    } finally {
      if (generation === this.generation) this.starting = false;
    }
  }

  async close(): Promise<void> {
    this.detach();
    const id = this.session?.id;
    this.generation++;
    this.stopFeed?.();
    this.stopFeed = null;
    this.clearTimers();
    this.recovery = null;
    this.state = initialState();
    this.session = null;
    this.starting = false;
    this.error = null;
    this.fromCache = false;
    this.cachedAt = null;
    this.resumed = false;
    this.grabbed = {};
    this.busy = new SvelteSet();
    if (id) await cancelRemote(id);
  }

  async grab(
    candidate: string,
    pathOrOpts?: GrabPath | { path?: GrabPath; target?: TargetDto; selected_files?: string[] },
  ): Promise<void> {
    if (!this.session) return;
    const opts = typeof pathOrOpts === 'string' ? { path: pathOrOpts } : (pathOrOpts ?? {});
    const busyKey =
      opts.target?.kind === 'episode'
        ? `${candidate}:s${opts.target.season}e${opts.target.episode}`
        : opts.selected_files?.length
          ? `${candidate}:${opts.selected_files.join(',')}`
          : candidate;
    if (this.busy.has(busyKey)) return;
    const generation = this.generation;
    const entry = this.activeEntry;
    const id = this.session.id;
    this.busy = new SvelteSet(this.busy).add(busyKey);
    try {
      const res = await post<GrabResponse>(`/api/searches/${encodeURIComponent(id)}/grab`, {
        candidate,
        ...(opts.path ? { path: opts.path } : {}),
        ...(opts.target ? { target: opts.target } : {}),
        ...(opts.selected_files?.length ? { selected_files: opts.selected_files } : {}),
      });
      const outcome: 'sent' | 'duplicate' = res.duplicate ? 'duplicate' : 'sent';
      if (entry) entry.grabbed = { ...entry.grabbed, [candidate]: outcome };
      if (generation === this.generation && (!entry || this.activeEntry === entry)) {
        this.grabbed = { ...this.grabbed, [candidate]: outcome };
      }
    } catch {
      if (entry) entry.grabbed = { ...entry.grabbed, [candidate]: 'error' };
      if (generation === this.generation && (!entry || this.activeEntry === entry)) {
        this.grabbed = { ...this.grabbed, [candidate]: 'error' };
      }
    } finally {
      if (generation === this.generation) {
        this.busy = new SvelteSet([...this.busy].filter((c) => c !== busyKey));
      }
    }
  }

  private attachEntry(entry: WarmSearchEntry, fromCache: boolean, resumed: boolean): void {
    entry.attached = this;
    this.activeEntry = entry;
    this.syncFromEntry(entry, fromCache, resumed);
  }

  private syncFromEntry(entry: WarmSearchEntry, fromCache: boolean, resumed: boolean): void {
    if (entry.attached !== this) return;
    this.session = entry.session;
    this.state = entry.state;
    this.error = entry.error;
    this.starting = entry.starting;
    this.grabbed = { ...entry.grabbed };
    this.fromCache = fromCache;
    this.cachedAt = fromCache ? entry.finishedAt : null;
    this.resumed = resumed;
  }

  private evictEntry(key: string): void {
    const existing = warmCache.get(key);
    if (!existing) return;
    existing.stopFeed?.();
    existing.stopFeed = null;
    existing.attached = null;
    warmCache.delete(key);
  }

  private notifyBackgroundComplete(entry: WarmSearchEntry): void {
    if (entry.attached !== null || entry.notified || !entry.session) return;
    entry.notified = true;
    entry.onBackgroundComplete?.({
      key: entry.key,
      media: entry.media,
      target: entry.target,
      label: entry.label,
      rowCount: entry.state.rows.length,
      candidateCount: entry.state.total,
      sessionId: entry.session.id,
    });
  }

  private applyEntryEvents(entry: WarmSearchEntry, items: Events): void {
    const { state, newIds } = applyEvents(entry.state, items);
    entry.state = state;

    const finishedNow = entry.state.lifecycle === 'finished' && entry.finishedAt === null;
    if (finishedNow) {
      entry.finishedAt = Date.now();
      entry.stopFeed?.();
      entry.stopFeed = null;
      if (entry.attached === null) {
        entry.state = stripNewFlags(entry.state);
      }
    }

    const attached = entry.attached;
    if (attached) {
      attached.state = entry.state;
      if (finishedNow) {
        attached.resumed = false;
      }
      if (newIds.length) {
        attached.scheduleClearNew(newIds, entry);
      }
    } else if (finishedNow) {
      this.notifyBackgroundComplete(entry);
    }
  }

  private async reloadEntry(entry: WarmSearchEntry): Promise<void> {
    if (!entry.session) return;
    if (entry.recovery) {
      entry.recovery.again = true;
      return;
    }
    const recovery = { events: [] as Events, again: false };
    entry.recovery = recovery;
    try {
      const status = await get<SearchStatusDto>(
        `/api/searches/${encodeURIComponent(entry.session.id)}`,
      );
      if (warmCache.get(entry.key) !== entry) return;
      entry.state = statusToState(status, entry.state);
      entry.error = null;
      if (entry.state.lifecycle === 'finished' && entry.finishedAt === null) {
        entry.finishedAt = Date.now();
        entry.stopFeed?.();
        entry.stopFeed = null;
        if (entry.attached === null) {
          entry.state = stripNewFlags(entry.state);
        }
      }
      if (entry.attached) {
        entry.attached.clearTimers();
        entry.attached.syncFromEntry(
          entry,
          entry.finishedAt !== null && entry.attached.fromCache,
          entry.attached.resumed && entry.state.lifecycle === 'running',
        );
      } else if (entry.state.lifecycle === 'finished') {
        this.notifyBackgroundComplete(entry);
      }
    } catch (err) {
      if (warmCache.get(entry.key) !== entry) return;
      entry.error = err instanceof Error ? err.message : String(err);
      if (entry.attached) {
        entry.attached.error = entry.error;
      }
    } finally {
      if (warmCache.get(entry.key) === entry) {
        entry.recovery = null;
        this.applyEntryEvents(entry, recovery.events);
        if (recovery.again) void this.reloadEntry(entry);
      }
    }
  }

  private scheduleClearNew(newIds: string[], entry?: WarmSearchEntry): void {
    // Expire the batch together; rebuilding the result list once per release stalls large searches.
    const timer = setTimeout(() => {
      this.newTimers.delete(timer);
      if (entry) {
        entry.state = clearNew(entry.state, newIds);
        if (entry.attached === this) this.state = entry.state;
      } else {
        this.state = clearNew(this.state, newIds);
      }
    }, 2500);
    this.newTimers.add(timer);
  }

  private clearTimers(): void {
    for (const timer of this.newTimers) clearTimeout(timer);
    this.newTimers.clear();
  }

  private onEvents(items: Events): void {
    const { state, newIds } = applyEvents(this.state, items);
    this.state = state;
    if (newIds.length) this.scheduleClearNew(newIds);
  }

  private async reload(generation: number): Promise<void> {
    if (!this.session) return;
    if (this.recovery) {
      this.recovery.again = true;
      return;
    }
    const recovery = { events: [] as Events, again: false };
    this.recovery = recovery;
    try {
      const status = await get<SearchStatusDto>(
        `/api/searches/${encodeURIComponent(this.session.id)}`,
      );
      if (generation !== this.generation) return;
      this.clearTimers();
      this.state = statusToState(status, this.state);
      this.error = null;
    } catch (err) {
      if (generation === this.generation)
        this.error = err instanceof Error ? err.message : String(err);
    } finally {
      if (generation === this.generation) {
        this.recovery = null;
        this.onEvents(recovery.events);
        if (recovery.again) void this.reload(generation);
      }
    }
  }
}

export const search = new SearchStore();
