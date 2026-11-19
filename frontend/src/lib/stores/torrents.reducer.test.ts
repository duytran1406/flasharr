import { describe, expect, it } from 'vitest';
import type { FacetsDto } from '$lib/api/generated/FacetsDto';
import type { TorrentRowDto } from '$lib/api/generated/TorrentRowDto';
import {
	applyFrame,
	clearSelection,
	initialState,
	rangeSelect,
	rowKey,
	selectAllMatching,
	selectAllVisible,
	toggleSelect,
	type TorrentFrame,
	type TorrentListState
} from './torrents.reducer';

function row(instance: string, hash: string, overrides: Partial<TorrentRowDto> = {}): TorrentRowDto {
	return {
		instance_id: instance,
		hash,
		name: `torrent-${hash}`,
		size: 100n,
		progress: 0.5,
		dlspeed: 0n,
		upspeed: 0n,
		eta: -1n,
		state: 'downloading',
		category: '',
		tags: [],
		tracker_host: null,
		save_path: '',
		content_path: '',
		downloaded: 50n,
		amount_left: 50n,
		num_seeds: 0n,
		num_leechs: 0n,
		added_on: 0,
		completion_on: -1,
		...overrides
	};
}

function frame(overrides: Partial<TorrentFrame> = {}): TorrentFrame {
	return { changed: [], removed: [], facets: null, total: null, reset: false, ...overrides };
}

function facets(total = 1): FacetsDto {
	return { states: [], categories: [], tags: [], trackers: [], instances: [], total };
}

function stateWith(rows: TorrentRowDto[], extra: Partial<TorrentListState> = {}): TorrentListState {
	return { ...initialState(), rows, ...extra };
}

describe('torrents reducer — applyFrame', () => {
	it('reset replaces the window', () => {
		const state = stateWith([row('i1', 'a'), row('i1', 'b')]);
		const next = applyFrame(state, frame({ reset: true, changed: [row('i2', 'c')] }));
		expect(next.rows.map(rowKey)).toEqual(['i2:c']);
	});

	it('upsert changed by key, preserving row order for survivors', () => {
		const state = stateWith([row('i1', 'a'), row('i1', 'b')]);
		const next = applyFrame(state, frame({ changed: [row('i1', 'b', { name: 'renamed' })] }));
		expect(next.rows.map(rowKey)).toEqual(['i1:a', 'i1:b']);
		expect(next.rows[1].name).toBe('renamed');
		expect(state.rows[1].name).toBe('torrent-b');
	});

	it('a changed row for a new key is appended', () => {
		const next = applyFrame(stateWith([row('i1', 'a')]), frame({ changed: [row('i1', 'c')] }));
		expect(next.rows.map(rowKey)).toEqual(['i1:a', 'i1:c']);
	});

	it('removed deletes rows by hash across instances', () => {
		const state = stateWith([row('i1', 'a'), row('i2', 'a'), row('i1', 'b')]);
		const next = applyFrame(state, frame({ removed: ['a'] }));
		expect(next.rows.map(rowKey)).toEqual(['i1:b']);
	});

	it('removed accepts qualified instance:hash keys too', () => {
		const state = stateWith([row('i1', 'a'), row('i2', 'a')]);
		const next = applyFrame(state, frame({ removed: ['i1:a'] }));
		expect(next.rows.map(rowKey)).toEqual(['i2:a']);
	});

	it('facets and total replace only when non-null', () => {
		const base = stateWith([], { facets: facets(5), total: 5 });
		const noReplace = applyFrame(base, frame());
		expect(noReplace.facets).toBe(base.facets);
		expect(noReplace.total).toBe(5);
		const replaced = applyFrame(base, frame({ facets: facets(9), total: 9 }));
		expect(replaced.facets?.total).toBe(9);
		expect(replaced.total).toBe(9);
	});

	it('selection survives applyFrame even when the selected row leaves the window', () => {
		const selected = new Set(['i1:a']);
		const state = stateWith([row('i1', 'a'), row('i1', 'b')], { selected });
		const next = applyFrame(state, frame({ reset: true, changed: [row('i1', 'b')] }));
		expect(next.selected.has('i1:a')).toBe(true);
		expect(next.selected).toBe(selected);
		expect(state.rows.map(rowKey)).toEqual(['i1:a', 'i1:b']);
	});
});

describe('torrents reducer — selection ops', () => {
	const rows = [row('i1', 'a'), row('i1', 'b'), row('i1', 'c'), row('i1', 'd')];

	it('toggle adds and removes a key', () => {
		const state = stateWith(rows);
		const added = toggleSelect(state, 'i1:b');
		expect(added.selected.has('i1:b')).toBe(true);
		expect(toggleSelect(added, 'i1:b').selected.has('i1:b')).toBe(false);
		expect(state.selected.size).toBe(0);
	});

	it('range selects an inclusive window and preserves outside selections', () => {
		const state = stateWith(rows, { selected: new Set(['i1:d']) });
		const ranged = rangeSelect(state, 'i1:b', 'i1:c');
		expect([...ranged.selected].sort()).toEqual(['i1:b', 'i1:c', 'i1:d']);
	});

	it('range works in either direction', () => {
		const ranged = rangeSelect(stateWith(rows), 'i1:c', 'i1:a');
		expect([...ranged.selected].sort()).toEqual(['i1:a', 'i1:b', 'i1:c']);
	});

	it('range with an unknown key is a no-op', () => {
		const state = stateWith(rows);
		expect(rangeSelect(state, 'i1:a', 'nope')).toBe(state);
	});

	it('selectAllVisible selects exactly the current window', () => {
		const next = selectAllVisible(stateWith(rows));
		expect(next.selected.size).toBe(4);
		expect([...next.selected]).toEqual(rows.map(rowKey));
	});

	it('clearSelection resets keys and allMatching', () => {
		const state = stateWith(rows, { selected: new Set(['i1:a']), allMatching: true });
		const cleared = clearSelection(state);
		expect(cleared.selected.size).toBe(0);
		expect(cleared.allMatching).toBe(false);
		expect(clearSelection(cleared)).toBe(cleared);
	});

	it('toggling a key leaves allMatching mode', () => {
		const state = stateWith(rows, { allMatching: true });
		expect(toggleSelect(state, 'i1:a').allMatching).toBe(false);
	});

	it('selectAllMatching clears explicit keys', () => {
		const state = stateWith(rows, { selected: new Set(['i1:a']) });
		const next = selectAllMatching(state);
		expect(next.allMatching).toBe(true);
		expect(next.selected.size).toBe(0);
	});
});
