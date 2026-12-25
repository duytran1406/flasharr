import { beforeEach, expect, it, vi } from 'vitest';
import {
  SMART_SEARCH_CACHE_TTL_MS,
  SearchStore,
  resetSmartSearchWarmCache,
  smartSearchCacheKey,
  type Subscriber,
} from './search.svelte';
import { del, get, post } from '$lib/api/client';
import type { TopicHandlers } from '$lib/api/socket';
vi.mock('$lib/api/client', () => ({ del: vi.fn(), get: vi.fn(), post: vi.fn() }));
const media = {
  type: 'movie' as const,
  title: 'Test',
  year: null,
  tmdb: null,
  tvdb: null,
  imdb: null,
};
const target = { kind: 'movie' as const };
const session = { id: 'one', topic: 'search:one' };
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}
let handlers: TopicHandlers;
const stop = vi.fn();
const socket: Subscriber = {
  subscribe: vi.fn((_topic, value) => {
    handlers = value;
    return stop;
  }),
};
beforeEach(() => {
  vi.resetAllMocks();
  resetSmartSearchWarmCache();
  vi.mocked(del).mockResolvedValue(undefined);
});
it('cancels late opening response after close without subscribing', async () => {
  const response = deferred<typeof session>();
  vi.mocked(post).mockReturnValue(response.promise);
  const store = new SearchStore();
  const opening = store.start(media, target, socket);
  await store.close();
  response.resolve(session);
  await opening;
  expect(del).toHaveBeenCalledWith('/api/searches/one');
  expect(socket.subscribe).not.toHaveBeenCalled();
  expect(store.session).toBeNull();
});
it('old close completion cannot clear new session', async () => {
  vi.mocked(post)
    .mockResolvedValueOnce(session)
    .mockResolvedValueOnce({ id: 'two', topic: 'search:two' });
  const store = new SearchStore();
  await store.start(media, target, socket);
  const closing = deferred<void>();
  vi.mocked(del).mockReturnValueOnce(closing.promise);
  const oldClose = store.close();
  await store.start(media, target, socket);
  closing.resolve();
  await oldClose;
  expect(store.session?.id).toBe('two');
  await store.close();
});
it('buffers events arriving during snapshot recovery', async () => {
  vi.mocked(post).mockResolvedValue(session);
  const store = new SearchStore();
  await store.start(media, target, socket);
  const snapshot = deferred<unknown>();
  vi.mocked(get).mockReturnValue(snapshot.promise);
  handlers.onResync();
  handlers.onEvents([{ seq: 1, event: { kind: 'search_done', total: 9 } }] as Parameters<
    TopicHandlers['onEvents']
  >[0]);
  snapshot.resolve({ id: 'one', state: 'running', rows: [], sources: [] });
  await vi.waitFor(() => expect(store.state.lifecycle).toBe('finished'));
  expect(store.state.total).toBe(9);
  await store.close();
});
it('ignores snapshot from closed session', async () => {
  vi.mocked(post).mockResolvedValue(session);
  const store = new SearchStore();
  await store.start(media, target, socket);
  const snapshot = deferred<unknown>();
  vi.mocked(get).mockReturnValue(snapshot.promise);
  handlers.onResync();
  await store.close();
  snapshot.resolve({ id: 'one', state: 'finished', rows: [], sources: [] });
  await Promise.resolve();
  expect(store.session).toBeNull();
  expect(store.state.lifecycle).toBe('running');
});

it('publishes releases before search_done and expires highlights once per batch', async () => {
  vi.mocked(post).mockResolvedValue(session);
  const store = new SearchStore();
  await store.start(media, target, socket);
  vi.useFakeTimers();
  try {
    const rows = ['a', 'b'].map((id) => ({
      id,
      name: id,
      coverage: { kind: 'movie' as const },
      quality: 1080,
      size_bytes: null,
      seeders: null,
      cache: { kind: 'unknown' as const },
      candidates: [id],
      sources: ['tracker'],
    }));
    handlers.onEvents([
      {
        seq: 1,
        event: {
          kind: 'search_candidates',
          search: session.id,
          source: 'tracker',
          rows,
          placements: rows.map(({ id }, index) => ({ candidate: id, index })),
        },
      },
    ]);
    expect(store.state.lifecycle).toBe('running');
    expect(store.state.rows.map((row) => row.new)).toEqual([true, true]);
    expect(vi.getTimerCount()).toBe(1);
    vi.advanceTimersByTime(2500);
    expect(store.state.rows.map((row) => row.new)).toEqual([false, false]);
    handlers.onEvents([{ seq: 2, event: { kind: 'search_done', search: session.id, total: 2 } }]);
    expect(store.state.lifecycle).toBe('finished');
    expect(store.state.rows.map((row) => row.id)).toEqual(['a', 'b']);
  } finally {
    vi.useRealTimers();
    await store.close();
  }
});

it('builds distinct canonical keys per target', () => {
  const tv = {
    type: 'series' as const,
    title: 'Severance',
    year: 2022,
    tmdb: 95396,
    tvdb: 371980,
    imdb: null,
  };
  expect(smartSearchCacheKey(tv, { kind: 'season', season: 1 })).not.toBe(
    smartSearchCacheKey(tv, { kind: 'episode', season: 1, episode: 1 }),
  );
  expect(smartSearchCacheKey(media, target)).toBe('movie:title:test::movie');
});

it('detaches on close, notifies once on background completion, and serves warm cache on reopen', async () => {
  vi.mocked(post).mockResolvedValue({ ...session, media, target, cached: false, resumed: false });
  const onBackgroundComplete = vi.fn();
  const store = new SearchStore();

  await store.open(media, target, {
    label: 'Test Movie',
    socket,
    onBackgroundComplete,
  });
  expect(post).toHaveBeenCalledTimes(1);

  // Closing the modal detaches without cancelling the backend search.
  const detachedRunning = store.detach();
  expect(del).not.toHaveBeenCalled();
  expect(detachedRunning).toMatchObject({
    label: 'Test Movie',
    wasRunning: true,
    rowCount: 0,
  });

  // Reopening while still running resumes the live session with no second POST.
  await store.open(media, target, { label: 'Test Movie', socket, onBackgroundComplete });
  expect(post).toHaveBeenCalledTimes(1);
  expect(store.resumed).toBe(true);
  expect(store.fromCache).toBe(false);

  // Detach again, then finish in background -> triggers toast callback once.
  expect(store.detach()?.wasRunning).toBe(true);
  handlers.onEvents([
    {
      seq: 1,
      event: {
        kind: 'search_candidates',
        search: session.id,
        source: 'tracker',
        rows: [
          {
            id: 'r1',
            name: 'Test.2026.1080p',
            coverage: { kind: 'movie' },
            quality: 1080,
            size_bytes: null,
            seeders: 10,
            cache: { kind: 'unknown' },
            candidates: ['c1'],
            sources: ['tracker'],
          },
        ],
        placements: [{ candidate: 'c1', index: 0 }],
      },
    },
    { seq: 2, event: { kind: 'search_done', search: session.id, total: 1 } },
  ]);
  expect(onBackgroundComplete).toHaveBeenCalledTimes(1);
  expect(onBackgroundComplete).toHaveBeenCalledWith(
    expect.objectContaining({ label: 'Test Movie', rowCount: 1, sessionId: 'one' }),
  );
  expect(stop).toHaveBeenCalledTimes(1);

  // Reopening within 45 min serves cached results instantly with zero HTTP calls.
  await store.open(media, target, { label: 'Test Movie', socket, onBackgroundComplete });
  expect(post).toHaveBeenCalledTimes(1);
  expect(store.fromCache).toBe(true);
  expect(store.resumed).toBe(false);
  expect(store.cachedAt).not.toBeNull();
  expect(store.state.rows.map((r) => r.id)).toEqual(['r1']);
});

it('forceRefresh clears cache and starts a fresh backend search', async () => {
  vi.mocked(post)
    .mockResolvedValueOnce({ ...session, media, target, cached: false, resumed: false })
    .mockResolvedValueOnce({
      id: 'two',
      topic: 'search:two',
      media,
      target,
      cached: false,
      resumed: false,
    });
  const store = new SearchStore();
  await store.open(media, target, { socket });
  handlers.onEvents([{ seq: 1, event: { kind: 'search_done', search: 'one', total: 0 } }]);

  await store.open(media, target, { forceRefresh: true, socket });
  expect(post).toHaveBeenCalledTimes(2);
  expect(post).toHaveBeenLastCalledWith('/api/searches', {
    media,
    target,
    force_refresh: true,
  });
  expect(store.session?.id).toBe('two');
  expect(store.fromCache).toBe(false);
});

it('expires local warm cache after 45 minutes', async () => {
  vi.useFakeTimers();
  try {
    vi.mocked(post)
      .mockResolvedValueOnce({ ...session, media, target, cached: false, resumed: false })
      .mockResolvedValueOnce({
        id: 'two',
        topic: 'search:two',
        media,
        target,
        cached: false,
        resumed: false,
      });
    const store = new SearchStore();
    await store.open(media, target, { socket });
    handlers.onEvents([{ seq: 1, event: { kind: 'search_done', search: 'one', total: 0 } }]);

    vi.advanceTimersByTime(SMART_SEARCH_CACHE_TTL_MS + 1);
    await store.open(media, target, { socket });
    expect(post).toHaveBeenCalledTimes(2);
    expect(store.session?.id).toBe('two');
  } finally {
    vi.useRealTimers();
  }
});

it('cancelCurrent cancels on the backend and evicts from warm cache', async () => {
  vi.mocked(post)
    .mockResolvedValueOnce({ ...session, media, target, cached: false, resumed: false })
    .mockResolvedValueOnce({
      id: 'two',
      topic: 'search:two',
      media,
      target,
      cached: false,
      resumed: false,
    });
  const store = new SearchStore();
  await store.open(media, target, { socket });
  await store.cancelCurrent();
  expect(del).toHaveBeenCalledWith('/api/searches/one');
  expect(store.session).toBeNull();

  await store.open(media, target, { socket });
  expect(post).toHaveBeenCalledTimes(2);
  expect(store.session?.id).toBe('two');
});

it('hydrates backend warm-cache hit via status snapshot', async () => {
  vi.mocked(post).mockResolvedValueOnce({
    ...session,
    media,
    target,
    cached: true,
    resumed: false,
    cached_age_secs: 120,
  });
  vi.mocked(get).mockResolvedValueOnce({
    id: 'one',
    state: 'finished',
    rows: [
      {
        id: 'cached-row',
        name: 'Cached.2026.1080p',
        coverage: { kind: 'movie' },
        quality: 1080,
        size_bytes: null,
        seeders: 4,
        cache: { kind: 'unknown' },
        candidates: ['cc'],
        sources: ['tracker'],
      },
    ],
    sources: [{ source: 'tracker', state: 'done', count: 1 }],
  });
  const store = new SearchStore();
  await store.open(media, target, { socket });
  expect(get).toHaveBeenCalledWith('/api/searches/one');
  expect(store.fromCache).toBe(true);
  expect(store.state.lifecycle).toBe('finished');
  expect(store.state.rows.map((r) => r.id)).toEqual(['cached-row']);
  expect(socket.subscribe).not.toHaveBeenCalled();
  expect(store.detach()?.wasRunning).toBe(false);
});

it('notifies once when resync snapshot finishes while detached', async () => {
  vi.mocked(post).mockResolvedValueOnce({
    ...session,
    media,
    target,
    cached: false,
    resumed: false,
  });
  const onBackgroundComplete = vi.fn();
  const store = new SearchStore();

  await store.open(media, target, { label: 'Snapshot Movie', socket, onBackgroundComplete });
  expect(store.detach()?.wasRunning).toBe(true);

  const snapshot = deferred<unknown>();
  vi.mocked(get).mockReturnValueOnce(snapshot.promise);
  handlers.onResync();
  snapshot.resolve({
    id: 'one',
    state: 'finished',
    rows: [
      {
        id: 'snap-1',
        name: 'Snapshot.2026.1080p',
        coverage: { kind: 'movie' },
        quality: 1080,
        size_bytes: null,
        seeders: 7,
        cache: { kind: 'unknown' },
        candidates: ['c-snap'],
        sources: ['tracker'],
      },
    ],
    sources: [{ source: 'tracker', state: 'done', count: 1 }],
  });

  await vi.waitFor(() => expect(onBackgroundComplete).toHaveBeenCalledTimes(1));
  expect(onBackgroundComplete).toHaveBeenCalledWith(
    expect.objectContaining({
      label: 'Snapshot Movie',
      rowCount: 1,
      candidateCount: 1,
      sessionId: 'one',
    }),
  );
});
