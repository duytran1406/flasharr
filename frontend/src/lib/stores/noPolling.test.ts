/**
 * ACCEPTANCE B-RT-09, B-RT-10 & M5 KR5.3:
 * Once loaded, active stores (`auth.svelte.ts`, `capabilities.svelte.ts`,
 * `settings.ts`, `plugins.svelte.ts`, `search.svelte.ts`, `library-write.svelte.ts`)
 * make zero HTTP requests on window focus, tab switches, or background timers;
 * changes arrive via WebSocket events, and each event causes at most one reload
 * of the named section.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { configureClient, resetClient } from '$lib/api/client';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
import type { TargetDto } from '$lib/api/generated/TargetDto';
import type { TopicHandlers } from '$lib/api/socket';
import { json, mockServer } from '$lib/testing/mockServer';
import { AuthStore } from './auth.svelte';
import { CapabilitiesStore } from './capabilities.svelte';
import { libraryWrite } from './library-write.svelte';
import { PluginsStore } from './plugins.svelte';
import { SearchStore } from './search.svelte';
import { settingsStore } from './settings';

class FakeSocket {
  handlers = new Map<string, TopicHandlers[]>();
  subscribe(topic: string, handlers: TopicHandlers): () => void {
    this.handlers.set(topic, [...(this.handlers.get(topic) ?? []), handlers]);
    return () => {
      const list = this.handlers.get(topic) ?? [];
      this.handlers.set(
        topic,
        list.filter((h) => h !== handlers),
      );
    };
  }
  emit(topic: string, items: EventItem[]): void {
    for (const handler of this.handlers.get(topic) ?? []) handler.onEvents(items);
  }
}

const status = {
  instance_id: 'i1',
  plugin: 'fshare',
  name: 'Fshare VIP',
  enabled: true,
  last_check: { healthy: true, message: 'VIP account', latency_ms: 28 },
  checked_at: 1_700_000_000_000,
};

const searchMedia: MediaRefDto = {
  type: 'movie',
  title: 'The Matrix',
  year: 1999,
  tmdb: 603,
  tvdb: null,
  imdb: null,
};

const searchTarget: TargetDto = { kind: 'movie' };

function routes() {
  return {
    'GET /api/capabilities': json(200, { features: ['auth', 'settings', 'plugins', 'search'] }),
    'GET /api/setup/status': json(200, { setup_needed: false }),
    'GET /api/auth/me': json(200, { user: { id: 1, username: 'admin' } }),
    'GET /api/settings/downloads': json(200, {
      download_root: '/downloads',
      max_concurrent: 3,
      speed_limit_kib: null,
      segments_per_file: 8,
      max_reassign_kib: 512,
      auto_speed_up: true,
    }),
    'GET /api/plugins': json(200, []),
    'GET /api/plugin-instances': json(200, []),
    'GET /api/providers/status': json(200, [status]),
    'POST /api/searches': json(200, {
      id: 's1',
      topic: 'search:s1',
      media: searchMedia,
      target: searchTarget,
    }),
    'DELETE /api/searches/s1': json(204, null),
    'POST /api/library/movies/1/refresh': json(200, { id: 'cmd-1' }),
  };
}

const flush = () => vi.advanceTimersByTimeAsync(1);

describe('no polling across active stores', () => {
  let target: EventTarget;

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['setInterval', 'setTimeout', 'Date'] });
    target = new EventTarget();
    vi.stubGlobal('window', target);
    vi.stubGlobal('document', Object.assign(new EventTarget(), { visibilityState: 'visible' }));
  });

  afterEach(() => {
    libraryWrite.reset();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    resetClient();
  });

  async function loadedApp() {
    const server = mockServer(routes());
    configureClient({ fetch: server.fetch });
    const socket = new FakeSocket();
    const auth = new AuthStore();
    const caps = new CapabilitiesStore();
    const plugins = new PluginsStore();
    const search = new SearchStore();

    await Promise.all([caps.load(), auth.init()]);
    plugins.start(socket);
    await Promise.all([
      settingsStore.fetchSettings(),
      settingsStore.fetchAccounts(),
      plugins.load(),
      search.start(searchMedia, searchTarget, socket),
    ]);
    return { server, socket, auth, plugins, search };
  }

  it('focusing the window or switching tabs sends no request across active stores', async () => {
    const { server, auth, search } = await loadedApp();
    expect(auth.phase).toBe('ready');
    expect(search.session?.id).toBe('s1');
    const before = server.calls.length;

    window.dispatchEvent(new Event('focus'));
    window.dispatchEvent(new Event('blur'));
    document.dispatchEvent(new Event('visibilitychange'));
    window.dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
    await flush();

    expect(server.calls.slice(before)).toEqual([]);
    await search.close();
  });

  it('a settings event reloads plugin_instances only when named, and ignores unrelated sections', async () => {
    const { server, socket, search } = await loadedApp();
    const before = server.calls.length;

    socket.emit('settings', [
      { seq: 1, event: { kind: 'settings_changed', section: 'something_else' } },
    ]);
    await vi.advanceTimersByTimeAsync(0);
    await flush();
    expect(server.calls.slice(before)).toEqual([]);

    socket.emit('settings', [
      { seq: 2, event: { kind: 'settings_changed', section: 'plugin_instances' } },
    ]);
    await vi.advanceTimersByTimeAsync(0);
    await flush();
    expect(server.calls.slice(before).map((call) => call.path)).toEqual([
      '/api/plugins',
      '/api/plugin-instances',
      '/api/providers/status',
    ]);

    await search.close();
  });

  it('a provider event updates status in-place and libraryWrite executes strictly on-demand', async () => {
    const { server, socket, plugins, search } = await loadedApp();
    const before = server.calls.length;

    socket.emit('provider', [
      {
        seq: 1,
        event: { kind: 'provider_status_changed', instance: 'i1', healthy: false, message: 'down' },
      },
    ]);
    expect(plugins.statuses.i1.last_check).toEqual({
      healthy: false,
      message: 'down',
      latency_ms: null,
    });
    await flush();
    expect(server.calls.length).toBe(before);

    const ticket = await libraryWrite.refresh('movies', 1);
    expect(ticket).toEqual({ id: 'cmd-1' });
    const afterMutation = server.calls.length;
    await vi.advanceTimersByTimeAsync(5 * 60 * 1000);
    expect(server.calls.slice(afterMutation)).toEqual([]);

    await search.close();
  });
});
