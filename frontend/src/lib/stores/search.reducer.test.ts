import { describe, expect, it } from 'vitest';
import { applyEvents, clearNew, idsOf, initialState, type SearchState } from './search.reducer';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { SearchRowDto } from '$lib/api/generated/SearchRowDto';

function event(kind: string, data: any): EventItem {
  return { seq: 0, event: { kind, ...data } };
}

function row(id: string, sources: string[] = []): SearchRowDto {
  return {
    id,
    name: `Release ${id}`,
    coverage: { kind: 'movie' },
    quality: 1080,
    size_bytes: 1000,
    seeders: 10,
    cache: { kind: 'unknown' },
    candidates: [id],
    sources,
  };
}

describe('search.reducer', () => {
  it('starts empty', () => {
    const state = initialState();
    expect(state.lifecycle).toBe('running');
    expect(state.sources).toEqual([]);
    expect(state.rows).toEqual([]);
  });

  it('adds source on source_started', () => {
    const state = initialState();
    const { state: next } = applyEvents(state, [
      event('search_source_started', { source: 's1', label: 'Fshare' }),
    ]);
    expect(next.sources).toHaveLength(1);
    expect(next.sources[0]).toMatchObject({ source: 's1', label: 'Fshare', state: 'searching' });
  });

  it('inserts candidates at placement indices', () => {
    const state = initialState();
    const { state: next, newIds } = applyEvents(state, [
      event('search_candidates', {
        source: 's1',
        rows: [row('r1'), row('r2')],
        placements: [
          { index: 0, candidate: 'r1' },
          { index: 1, candidate: 'r2' },
        ],
      }),
    ]);
    expect(idsOf(next)).toEqual(['r1', 'r2']);
    expect(newIds).toEqual(['r1', 'r2']);
    expect(next.rows[0].new).toBe(true);
  });

  it('replaces shown rows when they gain offers (stability)', () => {
    let state = initialState();
    const r1 = applyEvents(state, [
      event('search_candidates', {
        rows: [row('r1', ['fshare'])],
        placements: [{ index: 0, candidate: 'r1' }],
      }),
    ]);
    state = r1.state;
    expect(state.rows[0].sources).toEqual(['fshare']);
    const r2 = applyEvents(state, [
      event('search_candidates', {
        rows: [row('r1', ['fshare', 'catalog'])],
        placements: [{ index: 0, candidate: 'r1' }],
      }),
    ]);
    expect(r2.newIds).toEqual([]);
    expect(r2.state.rows).toHaveLength(1);
    expect(r2.state.rows[0].sources).toEqual(['fshare', 'catalog']);
  });

  it('inserts new rows while keeping shown ones stable', () => {
    let state = initialState();
    state = applyEvents(state, [
      event('search_candidates', {
        rows: [row('r1')],
        placements: [{ index: 0, candidate: 'r1' }],
      }),
    ]).state;
    const next = applyEvents(state, [
      event('search_candidates', {
        rows: [row('r0'), row('r2')],
        placements: [
          { index: 0, candidate: 'r0' },
          { index: 2, candidate: 'r2' },
        ],
      }),
    ]);
    expect(idsOf(next.state)).toEqual(['r0', 'r1', 'r2']);
  });

  it('marks source finished', () => {
    let state = initialState();
    state = applyEvents(state, [
      event('search_source_started', { source: 's1', label: 'Fshare' }),
    ]).state;
    const next = applyEvents(state, [
      event('search_source_finished', { source: 's1', count: 3 }),
    ]);
    expect(next.state.sources[0]).toMatchObject({ source: 's1', state: 'done', count: 3 });
  });

  it('marks source failed', () => {
    let state = initialState();
    state = applyEvents(state, [
      event('search_source_started', { source: 's1', label: 'Prowlarr' }),
    ]).state;
    const next = applyEvents(state, [
      event('search_source_failed', { source: 's1', message: 'timeout' }),
    ]);
    expect(next.state.sources[0]).toMatchObject({
      source: 's1',
      state: 'failed',
      message: 'timeout',
    });
  });

  it('updates cache state', () => {
    let state = initialState();
    state = applyEvents(state, [
      event('search_candidates', {
        rows: [row('r1')],
        placements: [{ index: 0, candidate: 'r1' }],
      }),
    ]).state;
    const next = applyEvents(state, [
      event('search_cache_updated', {
        updates: [{ candidate: 'r1', cache: { kind: 'cached', provider: 'torbox' } }],
      }),
    ]);
    expect(next.state.rows[0].cache).toEqual({ kind: 'cached', provider: 'torbox' });
  });

  it('marks session done', () => {
    const state = initialState();
    const next = applyEvents(state, [event('search_done', { total: 5 })]);
    expect(next.state.lifecycle).toBe('finished');
    expect(next.state.total).toBe(5);
  });

  it('clears new flags', () => {
    let state: SearchState = {
      lifecycle: 'running',
      sources: [],
      rows: [
        { ...row('r1'), new: true },
        { ...row('r2'), new: false },
      ],
      total: 0,
    };
    state = clearNew(state, ['r1']);
    expect(state.rows[0].new).toBe(false);
    expect(state.rows[1].new).toBe(false);
  });
});
