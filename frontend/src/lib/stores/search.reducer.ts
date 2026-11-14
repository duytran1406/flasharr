/**
 * Pure reducer for the search session: applies WebSocket events of the
 * `search:<session id>` topic to the results state, with no Svelte and no
 * network (ARCHITECTURE section 8, search-results-screen.md section 7).
 *
 * Rules (search-results-screen.md section 4):
 * - `search_source_started` adds a source row in `searching` state.
 * - `search_candidates` inserts rows at their placement indices; newly inserted
 *   rows are marked `new` for a few seconds (visible as a cyan left edge).
 * - `search_source_finished` marks the source as `done` with its count.
 * - `search_source_failed` marks the source as `failed` with the error message.
 * - `search_cache_updated` repaints cache chips on matching rows.
 * - `search_done` sets the session lifecycle to `finished`.
 * - Rows shown on screen keep their position; new rows insert by rank (the
 *   server's placement index), so order is stable (ACCEPTANCE A-M3-3).
 */

import type { CacheUpdateDto } from '$lib/api/generated/CacheUpdateDto';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { SearchLifecycleDto } from '$lib/api/generated/SearchLifecycleDto';
import type { SearchPlacementDto } from '$lib/api/generated/SearchPlacementDto';
import type { SearchRowDto } from '$lib/api/generated/SearchRowDto';
import type { SearchSourceLifecycleDto } from '$lib/api/generated/SearchSourceLifecycleDto';

export interface SourceRow {
  source: string;
  label: string;
  state: SearchSourceLifecycleDto;
  count?: number;
  message?: string;
  startedAt: number;
}

export interface ResultRow extends SearchRowDto {
  /** True for a few seconds after insertion, shown as a cyan left edge. */
  new?: boolean;
}

export interface SearchState {
  lifecycle: SearchLifecycleDto;
  sources: SourceRow[];
  rows: ResultRow[];
  total: number;
}

export interface ApplyResult {
  state: SearchState;
  /** Candidates whose rows were marked `new`; the store sets timeouts to clear the flag. */
  newIds: string[];
}

const empty: SearchState = { lifecycle: 'running', sources: [], rows: [], total: 0 };

/** Applies one batch of events, oldest first, and returns the next state. */
export function applyEvents(current: SearchState, items: EventItem[]): ApplyResult {
  if (items.length === 0) return { state: current, newIds: [] };
  let state = current;
  const newIds: string[] = [];
  for (const item of items) {
    const event = item.event;
    if (event.kind === 'search_source_started') {
      const source: SourceRow = {
        source: event.source,
        label: event.label,
        state: 'searching',
        startedAt: Date.now(),
      };
      state = { ...state, sources: [...state.sources, source] };
    } else if (event.kind === 'search_candidates') {
      const { rows, additions } = insertCandidates(state.rows, event.rows, event.placements);
      state = { ...state, rows };
      newIds.push(...additions);
    } else if (event.kind === 'search_source_finished') {
      state = { ...state, sources: markSource(state.sources, event.source, 'done', event.count) };
    } else if (event.kind === 'search_source_failed') {
      state = {
        ...state,
        sources: markSource(state.sources, event.source, 'failed', undefined, event.message),
      };
    } else if (event.kind === 'search_cache_updated') {
      state = { ...state, rows: updateCache(state.rows, event.updates) };
    } else if (event.kind === 'search_done') {
      state = { ...state, lifecycle: 'finished', total: event.total };
    }
  }
  return { state, newIds };
}

/**
 * Applies one `search_candidates` event.
 *
 * The backend sends the touched rows (an already-shown group that gained an
 * offer is sent again, with the new source merged in) and a placement for
 * every added candidate. Rows whose id is already shown are replaced in
 * place; only unseen ids are inserted at their placement index, newest
 * arrivals applied in event order so indices stay correct (stability,
 * ARCHITECTURE section 6).
 */
function insertCandidates(
  current: ResultRow[],
  newRows: SearchRowDto[],
  placements: SearchPlacementDto[],
): { rows: ResultRow[]; additions: string[] } {
  const byId = new Map(newRows.map((row) => [row.id, row]));
  let rows = current;
  const additions: string[] = [];
  for (const p of placements) {
    const row = byId.get(p.candidate);
    if (!row) continue;
    const index = rows.findIndex((r) => r.id === row.id);
    if (index !== -1) {
      // A group already shown keeps its position and gains the offer.
      const shown = rows[index];
      rows = [...rows];
      rows[index] = { ...row, new: shown.new };
      continue;
    }
    rows = [...rows];
    rows.splice(p.index, 0, { ...row, new: true });
    additions.push(row.id);
  }
  return { rows, additions };
}

/** Updates one source's state in the sources list. */
function markSource(
  sources: SourceRow[],
  source: string,
  state: SearchSourceLifecycleDto,
  count?: number,
  message?: string,
): SourceRow[] {
  return sources.map((s) =>
    s.source === source ? { ...s, state, count, message } : s,
  );
}

/** Updates cache state of matching rows. */
function updateCache(rows: ResultRow[], updates: CacheUpdateDto[]): ResultRow[] {
  const byId = new Map(updates.map((u) => [u.candidate, u.cache]));
  return rows.map((row) => {
    const cache = byId.get(row.id);
    return cache ? { ...row, cache } : row;
  });
}

/** A state with no rows; the store starts from this. */
export function initialState(): SearchState {
  return { ...empty };
}

/** Clears the `new` flag from matching rows. */
export function clearNew(state: SearchState, ids: string[]): SearchState {
  const idSet = new Set(ids);
  return {
    ...state,
    rows: state.rows.map((row) => (idSet.has(row.id) && row.new ? { ...row, new: false } : row)),
  };
}

/** The row ids, for tests. */
export function idsOf(state: SearchState): string[] {
  return state.rows.map((row) => row.id);
}
