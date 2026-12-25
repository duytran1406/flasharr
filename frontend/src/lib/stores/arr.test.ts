import { beforeEach, expect, it, vi } from 'vitest';
import { get as storeValue } from 'svelte/store';
import { cardTransfer, indexCardTransfers, mediaCardStatus } from '$lib/utils/mediaCardStatus';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { TopicHandlers } from '$lib/api/socket';

const mocks = vi.hoisted(() => ({ get: vi.fn(), subscribe: vi.fn() }));
vi.mock('$lib/api/client', () => ({ get: mocks.get }));
vi.mock('$lib/api/socket', () => ({ realtime: () => ({ subscribe: mocks.subscribe }) }));

import {
  cardLibrary,
  fetchCardLibraryItems,
  onLibraryRefresh,
  resetCardLibrary,
  mapToSeries,
} from './arr';

function deferred() {
  let resolve!: (value: { items: [] }) => void;
  let reject!: (reason: Error) => void;
  const promise = new Promise<{ items: [] }>((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  resetCardLibrary();
  vi.clearAllMocks();
  mocks.subscribe.mockReturnValue(vi.fn());
});

it.each(['completed', 'resync', 'failed request'] as const)(
  '%s refresh waits then fetches a fresh list',
  async (cause) => {
    const first = deferred();
    mocks.get.mockReturnValueOnce(first.promise).mockResolvedValue({ items: [] });
    const stale = fetchCardLibraryItems('movies');
    const staleSettled = stale.catch(() => []);
    const refresh = vi.fn(() => {
      void fetchCardLibraryItems('movies');
    });
    const unsubscribe = onLibraryRefresh(refresh);
    const handlers = mocks.subscribe.mock.calls[0][1] as TopicHandlers;
    if (cause === 'completed') {
      handlers.onEvents([
        { event: { kind: 'acquisition_changed', state: 'completed' } },
      ] as Parameters<TopicHandlers['onEvents']>[0]);
    } else handlers.onResync();
    handlers.onResync(); // A second delivery shares the pending refresh.
    expect(mocks.get).toHaveBeenCalledTimes(1);
    expect(refresh).not.toHaveBeenCalled();
    if (cause === 'failed request') first.reject(new Error('offline'));
    else first.resolve({ items: [] });
    await staleSettled;
    await vi.waitFor(() => expect(mocks.get).toHaveBeenCalledTimes(2));
    expect(refresh).toHaveBeenCalledTimes(1);
    await fetchCardLibraryItems('movies');
    unsubscribe();
  },
);

it('signed-out reset rejects late snapshots and preserves the next session request', async () => {
  const old = deferred();
  const next = deferred();
  mocks.get.mockReturnValueOnce(old.promise).mockReturnValueOnce(next.promise);
  const stale = fetchCardLibraryItems('movies');
  const refresh = vi.fn();
  const unsubscribe = onLibraryRefresh(refresh);
  const handlers = mocks.subscribe.mock.calls[0][1] as TopicHandlers;
  handlers.onResync();
  resetCardLibrary();
  const current = fetchCardLibraryItems('movies');
  old.resolve({ items: [] });
  await stale;
  expect(storeValue(cardLibrary)).toEqual({ movies: null, series: null });
  expect(fetchCardLibraryItems('movies')).toBe(current);
  await Promise.resolve();
  expect(refresh).not.toHaveBeenCalled();
  next.resolve({ items: [] });
  await current;
  expect(storeValue(cardLibrary).movies).toEqual([]);
  unsubscribe();
});

it('unsubscribing cancels a refresh waiting on a list', async () => {
  const first = deferred();
  mocks.get.mockReturnValueOnce(first.promise);
  const request = fetchCardLibraryItems('series');
  const refresh = vi.fn();
  const unsubscribe = onLibraryRefresh(refresh);
  const handlers = mocks.subscribe.mock.calls[0][1] as TopicHandlers;
  handlers.onResync();
  unsubscribe();
  first.resolve({ items: [] });
  await request;
  await Promise.resolve();
  expect(refresh).not.toHaveBeenCalled();
});

it('carries managed TVDB identity into a TMDB discovery card transfer lookup', () => {
  const series = mapToSeries({
    library_id: '1',
    title: 'Series',
    tvdb_id: 42,
    tmdb_id: 900,
    monitored: true,
    genres: [],
  } as unknown as LibraryItemDto);
  const transfers = indexCardTransfers([
    { state: 'DOWNLOADING', media_kind: 'series', tvdb_id: 42 },
  ]);
  const transfer = cardTransfer(transfers, {
    kind: 'series',
    tmdbId: 900,
    tvdbId: series.cardState?.tvdbId,
  });
  expect(series.cardState?.tvdbId).toBe(42);
  expect(mediaCardStatus({ kind: 'series', library: series.cardState, transfer }).label).toBe(
    'Downloading',
  );
});

it('shares concurrent lists and ignores progress-only frames', async () => {
  const first = deferred();
  mocks.get.mockReturnValueOnce(first.promise);
  const request = fetchCardLibraryItems('movies');
  expect(fetchCardLibraryItems('movies')).toBe(request);
  const refresh = vi.fn();
  const unsubscribe = onLibraryRefresh(refresh);
  const handlers = mocks.subscribe.mock.calls[0][1] as TopicHandlers;
  handlers.onEvents([
    { event: { kind: 'acquisition_changed', state: 'downloading' } },
  ] as Parameters<TopicHandlers['onEvents']>[0]);
  await Promise.resolve();
  expect(refresh).not.toHaveBeenCalled();
  expect(mocks.get).toHaveBeenCalledTimes(1);
  first.reject(new Error('offline'));
  await expect(request).rejects.toThrow('offline');
  expect(storeValue(cardLibrary)).toEqual({ movies: null, series: null });
  unsubscribe();
});

it('refreshes each new registration once, ignores progress, still refreshes completion', async () => {
  const refresh = vi.fn();
  const unsubscribe = onLibraryRefresh(refresh);
  const handlers = mocks.subscribe.mock.calls[0][1] as TopicHandlers;
  const emit = async (state: string, id = 'new-acquisition') => {
    handlers.onEvents([{ event: { kind: 'acquisition_changed', id, state } }] as Parameters<
      TopicHandlers['onEvents']
    >[0]);
    await Promise.resolve();
  };
  await emit('queued');
  expect(refresh).toHaveBeenCalledTimes(1);
  await emit('queued');
  await emit('resolving');
  await emit('downloading');
  await emit('importing');
  expect(refresh).toHaveBeenCalledTimes(1);
  await emit('resolving', 'another-acquisition');
  expect(refresh).toHaveBeenCalledTimes(2);
  await emit('queued', 'another-acquisition');
  expect(refresh).toHaveBeenCalledTimes(2);
  await emit('completed');
  expect(refresh).toHaveBeenCalledTimes(3);
  // Terminal cleanup permits an explicit retry of this acquisition.
  await emit('queued');
  expect(refresh).toHaveBeenCalledTimes(4);
  unsubscribe();
});
