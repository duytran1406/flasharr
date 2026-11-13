/**
 * The downloads list on the acquisitions API (task M2-8).
 *
 * One page of rows loads over HTTP; everything after that arrives as
 * `acquisition` events and is applied through the pure reducer. `resync` reloads
 * the page. Sorting and filtering are server-side: a changed filter triggers one
 * new page request, and no timer, focus or visibility event ever does
 * (ACCEPTANCE B-RT-09, B-RT-11).
 */

import { del, get, post, type Query } from '$lib/api/client';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { AcquisitionPage } from '$lib/api/generated/AcquisitionPage';
import type { BatchResponse } from '$lib/api/generated/BatchResponse';
import { realtime, type TopicHandlers } from '$lib/api/socket';
import { applyEvents } from './acquisitions.reducer';

/** The part of the realtime socket the stores use; tests pass a fake. */
export interface Subscriber {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}

/** Filters the server applies; the store adds `sort=created_desc`. */
export interface AcquisitionFilters {
  state: string;
  origin: string;
  q: string;
}

export const NO_FILTERS: AcquisitionFilters = { state: '', origin: '', q: '' };

/** Actions the batch endpoint takes. */
export type AcquisitionAction = 'pause' | 'resume' | 'cancel' | 'retry' | 'remove';

const LIMIT = 50;
const NO_CONTENT = 204;
const EVENT_KINDS = new Set(['acquisition_changed', 'acquisition_removed']);

export class AcquisitionsStore {
  rows = $state<AcquisitionDto[]>([]);
  loaded = $state(false);
  error = $state<string | null>(null);
  more = $state(false);
  filters = $state<AcquisitionFilters>({ ...NO_FILTERS });
  /** Actions in flight, so buttons can disable while they run. */
  busy = $state(false);
  private stopFeed: (() => void) | null = null;
  private nextCursor: string | null = null;
  private fetching: string | null = null;


  start(socket: Subscriber = realtime()): void {
    if (this.stopFeed) return;
    const handlers: TopicHandlers = {
      onEvents: (items) => this.onEvents(items),
      onResync: () => {
        void this.load();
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
    this.rows = [];
    this.loaded = false;
    this.error = null;
    this.more = false;
    this.nextCursor = null;
    this.filters = { ...NO_FILTERS };
  }

  /** Sets the filters and loads the first page under them. */
  async setFilters(filters: AcquisitionFilters): Promise<void> {
    this.filters = filters;
    await this.load();
  }

  async load(): Promise<void> {
    const query = queryOf(this.filters, null);
    const key = JSON.stringify(query);
    if (this.fetching === key) return;
    this.fetching = key;
    try {
      const page = await get<AcquisitionPage>('/api/acquisitions', { query });
      this.rows = page.items;
      this.nextCursor = page.next_cursor;
      this.more = page.next_cursor !== null;
      this.loaded = true;
      this.error = null;
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    } finally {
      this.fetching = null;
    }
  }

  /** Appends the next page, if any. */
  async loadMore(): Promise<void> {
    if (!this.nextCursor) return;
    const query = queryOf(this.filters, this.nextCursor);
    const key = JSON.stringify(query);
    if (this.fetching === key) return;
    this.fetching = key;
    try {
      const page = await get<AcquisitionPage>('/api/acquisitions', { query });
      this.rows = [...this.rows, ...page.items];
      this.nextCursor = page.next_cursor;
      this.more = page.next_cursor !== null;
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    } finally {
      this.fetching = null;
    }
  }

  private onEvents(items: Parameters<TopicHandlers['onEvents']>[0]): void {
    const relevant = items.filter((item) => EVENT_KINDS.has(item.event.kind));
    if (relevant.length === 0) return;
    const result = applyEvents({ rows: this.rows }, relevant);
    this.rows = result.state.rows;
    for (const id of result.unknownIds) {
      // An event for a row outside the current filter is not an error; only a
      // known-missing row fetches its detail.
      void this.fetchOne(id);
    }
  }

  private async fetchOne(id: string): Promise<void> {
    try {
      const detail = await get<AcquisitionDto>(`/api/acquisitions/${encodeURIComponent(id)}`);
      this.rows = [detail, ...this.rows];
    } catch {
      // Gone or not readable: the next resync reloads the page.
    }
  }

  /** Runs one action on one acquisition and updates its row from the answer. */
  async act(id: string, action: AcquisitionAction): Promise<void> {
    if (action === 'remove') {
      await del(`/api/acquisitions/${encodeURIComponent(id)}`);
      this.rows = this.rows.filter((row) => row.id !== id);
      return;
    }
    const path = action === 'retry' ? 'retry' : action;
    const updated = await post<AcquisitionDto>(
      `/api/acquisitions/${encodeURIComponent(id)}/${path}`,
      {},
    );
    this.replaceRow(updated);
  }

  /** Runs one action on many ids; per-item results update the page. */
  async actMany(ids: string[], action: AcquisitionAction): Promise<void> {
    if (ids.length === 0) return;
    this.busy = true;
    try {
      const response = await post<BatchResponse>('/api/acquisitions/batch', {
        action,
        ids,
      });
      if (action === 'remove') {
        const kept = new Set(response.results.filter((r) => r.ok).map((r) => r.id));
        this.rows = this.rows.filter((row) => !kept.has(row.id));
      } else {
        await this.load();
      }
    } finally {
      this.busy = false;
    }
  }

  /** Creates an acquisition from a pasted link. Returns the new row. */
  async add(url: string): Promise<AcquisitionDto> {
    const created = await post<AcquisitionDto>('/api/acquisitions', { url });
    this.rows = [created, ...this.rows];
    return created;
  }

  private replaceRow(updated: AcquisitionDto): void {
    const index = this.rows.findIndex((row) => row.id === updated.id);
    if (index === -1) {
      this.rows = [updated, ...this.rows];
      return;
    }
    this.rows = [...this.rows];
    this.rows[index] = updated;
  }
}

export const acquisitions = new AcquisitionsStore();

/** The query string of a page under `filters`, newest first. */
function queryOf(filters: AcquisitionFilters, cursor: string | null): Query {
  const query: Query = { sort: 'created_desc', limit: String(LIMIT) };
  if (filters.state) query.state = filters.state;
  if (filters.origin) query.origin = filters.origin;
  if (filters.q) query.q = filters.q;
  if (cursor) query.cursor = cursor;
  return query;
}
