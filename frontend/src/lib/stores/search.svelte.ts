/**
 * The search session store (task M3-9b, search-results-screen.md section 7).
 *
 * Opens a session with `POST /api/searches`, subscribes to `search:<id>`,
 * applies events through the pure reducer, and closes the session with
 * `DELETE /api/searches/{id}` when the dialog closes (A-M3-6). Every state
 * the dialog shows comes from events; nothing polls. A grab sends
 * `POST /api/searches/{id}/grab` with a candidate id and never a download
 * URL (A-M3-5).
 */

import { del, post } from '$lib/api/client';
import type { GrabResponse } from '$lib/api/generated/GrabResponse';
import type { SearchSessionDto } from '$lib/api/generated/SearchSessionDto';
import type { SearchStatusDto } from '$lib/api/generated/SearchStatusDto';
import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
import type { TargetDto } from '$lib/api/generated/TargetDto';
import { get } from '$lib/api/client';
import { realtime, type TopicHandlers } from '$lib/api/socket';
import { applyEvents, clearNew, initialState, type ResultRow, type SearchState } from './search.reducer';

/** The part of the realtime socket the stores use; tests pass a fake. */
export interface Subscriber {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}

/** How long a freshly inserted row shows its "new" cyan edge. */
const NEW_FLAG_MS = 2500;

export class SearchStore {
  state = $state<SearchState>(initialState());
  /** The current session, or null when no search is open. */
  session = $state<SearchSessionDto | null>(null);
  error = $state<string | null>(null);
  /** True while the opening POST is in flight. */
  starting = $state(false);
  /** Per-row grab outcomes: candidate id -> 'sent' | 'duplicate' | 'error'. */
  grabbed = $state<Record<string, 'sent' | 'duplicate' | 'error'>>({});
  busy = $state<Set<string>>(new Set());

  private stopFeed: (() => void) | null = null;
  private newTimers = new Map<string, ReturnType<typeof setTimeout>>();

  /** Starts a search for `media` and `target`. */
  async start(
    media: MediaRefDto,
    target: TargetDto,
    socket: Subscriber = realtime(),
  ): Promise<void> {
    this.reset();
    this.starting = true;
    this.error = null;
    try {
      const session = await post<SearchSessionDto>('/api/searches', { media, target });
      this.session = session;
      const handlers: TopicHandlers = {
        onEvents: (items) => this.onEvents(items),
        onResync: () => {
          void this.reload();
        },
      };
      this.stopFeed = socket.subscribe(session.topic, handlers);
    } catch (err) {
      this.error = err instanceof Error ? err.message : String(err);
    } finally {
      this.starting = false;
    }
  }

  /** Closes the session and stops the search on the server (A-M3-6). */
  async close(): Promise<void> {
    this.stopFeed?.();
    this.stopFeed = null;
    for (const timer of this.newTimers.values()) clearTimeout(timer);
    this.newTimers.clear();
    if (this.session) {
      const id = this.session.id;
      try {
        await del(`/api/searches/${encodeURIComponent(id)}`);
      } catch {
        // Closing is best-effort; the server's grace period reaps abandoned sessions.
      }
    }
    this.reset();
  }

  /** Grabs a candidate; the row shows the outcome inline (A-M3-5). */
  async grab(candidate: string): Promise<void> {
    if (!this.session || this.busy.has(candidate)) return;
    this.busy = new Set(this.busy).add(candidate);
    try {
      const res = await post<GrabResponse>(
        `/api/searches/${encodeURIComponent(this.session.id)}/grab`,
        { candidate },
      );
      this.grabbed = { ...this.grabbed, [candidate]: res.duplicate ? 'duplicate' : 'sent' };
    } catch {
      this.grabbed = { ...this.grabbed, [candidate]: 'error' };
    } finally {
      this.busy = new Set([...this.busy].filter((c) => c !== candidate));
    }
  }

  private reset(): void {
    this.state = initialState();
    this.session = null;
    this.error = null;
    this.grabbed = {};
    this.busy = new Set();
  }

  private onEvents(items: Parameters<TopicHandlers['onEvents']>[0]): void {
    const { state, newIds } = applyEvents(this.state, items);
    this.state = state;
    for (const id of newIds) this.scheduleClearNew(id);
  }

  private scheduleClearNew(id: string): void {
    const existing = this.newTimers.get(id);
    if (existing) clearTimeout(existing);
    const timer = setTimeout(() => {
      this.newTimers.delete(id);
      this.state = clearNew(this.state, [id]);
    }, NEW_FLAG_MS);
    this.newTimers.set(id, timer);
  }

  /** Reloads the session snapshot after a `resync`. */
  private async reload(): Promise<void> {
    if (!this.session) return;
    try {
      const status = await get<SearchStatusDto>(
        `/api/searches/${encodeURIComponent(this.session.id)}`,
      );
      this.state = {
        lifecycle: status.state,
        sources: status.sources.map((s) => ({
          source: s.source,
          label: s.source,
          state: s.state,
          count: s.count,
          message: s.message,
          startedAt: Date.now(),
        })),
        rows: status.rows as ResultRow[],
        total: status.rows.length,
      };
    } catch {
      // The session may have expired; the next event or close resets.
    }
  }
}

export const search = new SearchStore();
