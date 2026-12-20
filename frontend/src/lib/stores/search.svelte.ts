import { SvelteMap, SvelteSet } from 'svelte/reactivity';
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

export class SearchStore {
  state = $state<SearchState>(initialState());
  session = $state<SearchSessionDto | null>(null);
  error = $state<string | null>(null);
  starting = $state(false);
  grabbed = $state<Record<string, 'sent' | 'duplicate' | 'error'>>({});
  busy = $state<Set<string>>(new SvelteSet());
  private generation = 0;
  private stopFeed: (() => void) | null = null;
  private newTimers = new SvelteMap<string, ReturnType<typeof setTimeout>>();
  private recovery: { events: Events; again: boolean } | null = null;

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
        await this.cancel(session.id);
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
    this.grabbed = {};
    this.busy = new SvelteSet();
    if (id) await this.cancel(id);
  }

  private async cancel(id: string): Promise<void> {
    try {
      await del(`/api/searches/${encodeURIComponent(id)}`);
    } catch {
      /* Server grace period reaps abandoned sessions. */
    }
  }

  async grab(candidate: string, path?: GrabPath): Promise<void> {
    if (!this.session || this.busy.has(candidate)) return;
    const generation = this.generation;
    const id = this.session.id;
    this.busy = new SvelteSet(this.busy).add(candidate);
    try {
      const res = await post<GrabResponse>(`/api/searches/${encodeURIComponent(id)}/grab`, {
        candidate,
        ...(path ? { path } : {}),
      });
      if (generation === this.generation)
        this.grabbed = { ...this.grabbed, [candidate]: res.duplicate ? 'duplicate' : 'sent' };
    } catch {
      if (generation === this.generation) this.grabbed = { ...this.grabbed, [candidate]: 'error' };
    } finally {
      if (generation === this.generation)
        this.busy = new SvelteSet([...this.busy].filter((c) => c !== candidate));
    }
  }

  private clearTimers(): void {
    for (const timer of this.newTimers.values()) clearTimeout(timer);
    this.newTimers.clear();
  }

  private onEvents(items: Events): void {
    const { state, newIds } = applyEvents(this.state, items);
    this.state = state;
    for (const id of newIds) {
      clearTimeout(this.newTimers.get(id));
      this.newTimers.set(
        id,
        setTimeout(() => {
          this.newTimers.delete(id);
          this.state = clearNew(this.state, [id]);
        }, 2500),
      );
    }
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
      this.state = {
        lifecycle: status.state,
        sources: status.sources.map((s) => {
          const prev = this.state.sources.find((old) => old.source === s.source);
          return {
            source: s.source,
            label: prev?.label ?? (s.source === 'fshare-catalog' ? 'Fshare' : s.source),
            state: s.state,
            count: s.count,
            message: s.message,
            startedAt: prev?.startedAt ?? Date.now(),
          };
        }),
        rows: status.rows,
        total: status.rows.reduce((sum, row) => sum + row.candidates.length, 0),
      };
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
