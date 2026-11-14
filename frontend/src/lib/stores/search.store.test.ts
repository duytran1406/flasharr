import { beforeEach, expect, it, vi } from 'vitest';
import { SearchStore, type Subscriber } from './search.svelte';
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
