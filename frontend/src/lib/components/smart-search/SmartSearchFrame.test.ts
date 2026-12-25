import { render } from 'svelte/server';
import { expect, test, vi } from 'vitest';
import { applyEvents, initialState } from '$lib/stores/search.reducer';
import { ui } from '$lib/stores/ui.svelte';
import SmartSearchModal from './SmartSearchModal.svelte';
import SmartSearchHeader from './SmartSearchHeader.svelte';
import SmartSearchEmptyState from './SmartSearchEmptyState.svelte';

test('header keeps title and scope; empty search exposes real recovery actions', () => {
  const header = render(SmartSearchHeader, {
    props: { title: 'A long title', year: 2026, context: 'Series · Season 2', onClose() {} },
  }).body;
  expect(header).toContain('A long title');
  expect(header).toContain('Series · Season 2');
  expect(header).toContain('Close Smart Search');
  expect(header).not.toContain('Build season plan');
  const empty = render(SmartSearchEmptyState, { props: { onRetry() {}, onManualAdd() {} } }).body;
  expect(empty).toContain('Retry search');
  expect(empty).toContain('Add Fshare URL');
  expect(empty).not.toContain('switching source tabs');
});

let state = initialState();
vi.mock('$lib/stores/search.svelte', () => ({
  SearchStore: class {
    state = state;
    starting = false;
    error = null;
  },
}));

test('modal keeps the globe until all sources finish, then shows results or empty state', () => {
  ui.openSmartSearch({ type: 'movie', title: 'Example', tmdbId: '1' });
  const modal = () => render(SmartSearchModal).body;
  try {
    expect(modal()).toContain('orbit-canvas');
    expect(modal()).not.toContain('Show results so far');
    const search = 'test';
    state = applyEvents(state, [
      {
        seq: 1,
        event: {
          kind: 'search_candidates',
          search,
          source: 'tracker',
          rows: [
            {
              id: 'r',
              name: 'Example.1080p',
              coverage: { kind: 'movie' },
              quality: 1080,
              size_bytes: null,
              seeders: null,
              cache: { kind: 'unknown' },
              candidates: ['c'],
              sources: ['tracker'],
            },
          ],
          placements: [{ candidate: 'c', index: 0 }],
        },
      },
    ]).state;
    const partial = modal();
    expect(partial).toContain('orbit-canvas');
    expect(partial).not.toContain('Details for Example.1080p');
    expect(partial).toContain('Searching configured sources');
    state = applyEvents(state, [
      { seq: 2, event: { kind: 'search_done', search, total: 1 } },
    ]).state;
    const finished = modal();
    expect(finished).not.toContain('orbit-canvas');
    expect(finished).toContain('Details for Example.1080p');
    expect(finished).not.toContain('Searching configured sources');
    state = { ...initialState(), lifecycle: 'finished' };
    expect(modal()).toContain('No matching releases found.');
    expect(modal()).toContain('Add Fshare URL');
    ui.openSmartSearch({ type: 'tv', title: 'Series', tmdbId: '2' });
    expect(modal()).not.toContain('Add Fshare URL');
  } finally {
    ui.closeSmartSearch();
    state = initialState();
  }
});
