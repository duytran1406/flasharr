/**
 * ACCEPTANCE B-RT-09 and B-RT-10: once loaded, the app makes no HTTP request on
 * window focus, tab switches or a timer; changes arrive as socket events, and an
 * event causes at most one reload of what it names.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { configureClient, resetClient } from '$lib/api/client';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { TopicHandlers } from '$lib/api/socket';
import { json, mockServer } from '$lib/testing/mockServer';
import { AuthStore } from './auth.svelte';
import { CapabilitiesStore } from './capabilities.svelte';
import { PluginsStore } from './plugins.svelte';
import { SettingsStore } from './settings.svelte';

class FakeSocket {
  handlers = new Map<string, TopicHandlers[]>();
  subscribe(topic: string, handlers: TopicHandlers): () => void {
    this.handlers.set(topic, [...(this.handlers.get(topic) ?? []), handlers]);
    return () => {};
  }
  emit(topic: string, items: EventItem[]): void {
    for (const handler of this.handlers.get(topic) ?? []) handler.onEvents(items);
  }
}

const status = {
  instance_id: 'i1',
  plugin: 'demo',
  name: 'Demo',
  enabled: true,
  last_check: null,
  checked_at: null,
};

function routes() {
  return {
    'GET /api/capabilities': json(200, { features: ['auth', 'settings', 'plugins'] }),
    'GET /api/setup/status': json(200, { setup_needed: false }),
    'GET /api/auth/me': json(200, { user: { id: 1, username: 'admin' } }),
    'GET /api/settings/general': json(200, { instance_name: 'Flasharr', public_url: null }),
    'GET /api/plugins': json(200, []),
    'GET /api/plugin-instances': json(200, []),
    'GET /api/providers/status': json(200, [status]),
  };
}

const flush = () => vi.advanceTimersByTimeAsync(1);

describe('no polling', () => {
  let target: EventTarget;

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['setInterval', 'setTimeout', 'Date'] });
    target = new EventTarget();
    vi.stubGlobal('window', target);
    vi.stubGlobal('document', Object.assign(new EventTarget(), { visibilityState: 'visible' }));
  });

  afterEach(() => {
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
    const settings = new SettingsStore();
    const plugins = new PluginsStore();
    await Promise.all([caps.load(), auth.init()]);
    settings.start(socket);
    plugins.start(socket);
    await Promise.all([settings.loadGeneral(), plugins.load()]);
    return { server, socket, auth, settings, plugins };
  }

  it('focusing the window or switching tabs sends no request', async () => {
    const { server, auth } = await loadedApp();
    expect(auth.phase).toBe('ready');
    const before = server.calls.length;
    window.dispatchEvent(new Event('focus'));
    window.dispatchEvent(new Event('blur'));
    document.dispatchEvent(new Event('visibilitychange'));
    window.dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
    await flush();
    expect(server.calls.slice(before)).toEqual([]);
  });

  it('a settings event reloads only the section it names, once', async () => {
    const { server, socket } = await loadedApp();
    const before = server.calls.length;
    socket.emit('settings', [
      { seq: 1, event: { kind: 'settings_changed', section: 'general' } },
      { seq: 2, event: { kind: 'settings_changed', section: 'something_else' } },
    ]);
    await vi.advanceTimersByTimeAsync(0);
    await flush();
    expect(server.calls.slice(before).map((call) => call.path)).toEqual(['/api/settings/general']);
  });

  it('a provider event updates the status without any request', async () => {
    const { server, socket, plugins } = await loadedApp();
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
  });
});
