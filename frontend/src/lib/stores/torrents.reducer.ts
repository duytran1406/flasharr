/**
 * Pure reducer for the torrents list: applies WebSocket frames to a window of
 * rows, with no Svelte and no network (ARCHITECTURE section 8, spec section 16).
 *
 * Frame shape (spec section 16.1):
 *   { changed, removed, facets, total, reset }
 *
 * - `reset: true` replaces the whole window with `changed`.
 * - Otherwise `changed` rows are upserted by key, `removed` keys are deleted.
 * - `facets` and `total` replace the current values only when non-null.
 * - Selection is a set of keys (`instance_id:hash`) that survives applyFrame:
 *   rows that leave the window stay selected (spec section 20, open question 3).
 */

import type { FacetsDto } from '$lib/api/generated/FacetsDto';
import type { TorrentRowDto } from '$lib/api/generated/TorrentRowDto';

export interface TorrentListState {
	rows: TorrentRowDto[];
	facets: FacetsDto | null;
	total: number | null;
	selected: Set<string>;
	/** When true, bulk actions send `{filter}` instead of `{hashes}`. */
	allMatching: boolean;
}

/** One delta frame from the server (spec section 16.1). */
export interface TorrentFrame {
	changed: TorrentRowDto[];
	removed: string[];
	facets: FacetsDto | null;
	total: number | null;
	reset: boolean;
}

export function rowKey(row: TorrentRowDto): string {
	return `${row.instance_id}:${row.hash}`;
}

export function initialState(): TorrentListState {
	return {
		rows: [],
		facets: null,
		total: null,
		selected: new Set(),
		allMatching: false
	};
}

/** Apply one frame, returning the next state. Never mutates the input. */
export function applyFrame(current: TorrentListState, frame: TorrentFrame): TorrentListState {
	let rows: TorrentRowDto[];
	if (frame.reset) {
		rows = frame.changed.slice();
	} else {
		const byKey = new Map<string, TorrentRowDto>();
		for (const row of current.rows) byKey.set(rowKey(row), row);
		for (const entry of frame.removed) {
			for (const key of byKey.keys()) {
				// Accept bare hashes (spec 16.1) and qualified instance:hash keys.
				if (key === entry || key.endsWith(`:${entry}`)) byKey.delete(key);
			}
		}
		for (const row of frame.changed) byKey.set(rowKey(row), row);
		rows = [];
		const seen = new Set<string>();
		for (const row of current.rows) {
			const key = rowKey(row);
			const next = byKey.get(key);
			if (next) {
				rows.push(next);
				seen.add(key);
			}
		}
		for (const row of frame.changed) {
			const key = rowKey(row);
			if (!seen.has(key)) {
				rows.push(row);
				seen.add(key);
			}
		}
	}
	return {
		rows,
		facets: frame.facets ?? current.facets,
		total: frame.total ?? current.total,
		selected: current.selected,
		allMatching: current.allMatching
	};
}

// ---------------------------------------------------------------------------
// Selection ops — each returns a new state, never mutates the input.
// ---------------------------------------------------------------------------

export function toggleSelect(state: TorrentListState, key: string): TorrentListState {
	const next = new Set(state.selected);
	if (next.has(key)) next.delete(key);
	else next.add(key);
	return { ...state, selected: next, allMatching: false };
}

/**
 * Select every row between `fromKey` and `toKey` inclusive, in the order they
 * appear in `state.rows`. Existing selection outside the range is preserved.
 */
export function rangeSelect(
	state: TorrentListState,
	fromKey: string,
	toKey: string
): TorrentListState {
	const fromIdx = state.rows.findIndex((r) => rowKey(r) === fromKey);
	const toIdx = state.rows.findIndex((r) => rowKey(r) === toKey);
	if (fromIdx === -1 || toIdx === -1) return state;
	const lo = Math.min(fromIdx, toIdx);
	const hi = Math.max(fromIdx, toIdx);
	const next = new Set(state.selected);
	for (let i = lo; i <= hi; i++) next.add(rowKey(state.rows[i]));
	return { ...state, selected: next, allMatching: false };
}

/** Select every row currently visible in `state.rows`. */
export function selectAllVisible(state: TorrentListState): TorrentListState {
	const next = new Set(state.selected);
	for (const row of state.rows) next.add(rowKey(row));
	return { ...state, selected: next, allMatching: false };
}

/** Switch to "all matching the filter" mode; explicit keys are cleared. */
export function selectAllMatching(state: TorrentListState): TorrentListState {
	return { ...state, selected: new Set(), allMatching: true };
}

export function clearSelection(state: TorrentListState): TorrentListState {
	if (state.selected.size === 0 && !state.allMatching) return state;
	return { ...state, selected: new Set(), allMatching: false };
}
