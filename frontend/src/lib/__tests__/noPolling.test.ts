/**
 * ACCEPTANCE B-RT-09, B-RT-10 & M1 KR1.4:
 * - Once loaded, Flasharr makes zero HTTP requests on window focus, tab visibility
 *   switches, or background timers across both v2 rune stores and mounted app
 *   stores/components (`system.ts`, `downloads.svelte.ts`, `StatusChecker.svelte`,
 *   `+layout.svelte`, `downloads/+page.svelte`).
 * - Flasharr opens ONLY the single multiplexed `/api/ws` socket (`realtime()`),
 *   never the legacy `wsClient` (`$lib/stores/websocket`).
 * - `+layout.svelte` respects `flasharr_setup_dismissed === '1'` and exposes
 *   `/search` plus all `/arr/*` Automation / Library Ops routes with `--cui-*` tokens.
 */
import { get as getStoreValue } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import statusCheckerSrc from '$lib/components/StatusChecker.svelte?raw';
import downloadsStoreSrc from '$lib/stores/downloads.svelte.ts?raw';
import systemSrc from '$lib/stores/system.ts?raw';
import layoutSrc from '../../routes/+layout.svelte?raw';
import downloadsPageSrc from '../../routes/downloads/+page.svelte?raw';

import { configureClient, resetClient } from '$lib/api/client';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { EventItem } from '$lib/api/generated/EventItem';
import { RealtimeSocket, type TopicHandlers, type WebSocketLike } from '$lib/api/socket';
import { AcquisitionsStore } from '$lib/stores/acquisitions.svelte';
import { AuthStore } from '$lib/stores/auth.svelte';
import { CapabilitiesStore } from '$lib/stores/capabilities.svelte';
import { downloadStore } from '$lib/stores/downloads.svelte';
import { PluginsStore } from '$lib/stores/plugins.svelte';
import { SettingsStore } from '$lib/stores/settings.svelte';
import {
  ensureRealtimeStatusSync,
  isRealtimeConnected,
  realtimeConnectionIndicator,
  realtimeStatus,
  systemStore,
} from '$lib/stores/system';
import { json, mockServer } from '$lib/testing/mockServer';

class FakeSubscriber {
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
    for (const handler of this.handlers.get(topic) ?? []) {
      handler.onEvents(items);
    }
  }
}

class FakeWebSocket implements WebSocketLike {
  readyState = 0;
  sent: unknown[] = [];
  onopen: ((event: unknown) => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: ((event: unknown) => void) | null = null;
  onerror: ((event: unknown) => void) | null = null;

  send(data: string): void {
    this.sent.push(JSON.parse(data));
  }
  close(): void {
    this.readyState = 3;
    this.onclose?.({});
  }
  open(): void {
    this.readyState = 1;
    this.onopen?.({});
  }
  drop(): void {
    this.readyState = 3;
    this.onclose?.({});
  }
}

const providerStatus = {
  instance_id: 'i1',
  plugin: 'fshare',
  name: 'Fshare VIP',
  enabled: true,
  last_check: { healthy: true, message: 'VIP account', latency_ms: 42 },
  checked_at: 1_700_000_000_000,
};

const sampleAcquisition: AcquisitionDto = {
  id: 'acq-1',
  origin: 'ui',
  title: 'The.Matrix.1999.2160p.mkv',
  state: 'downloading',
  source: { kind: 'hosted_file', display: 'https://www.fshare.vn/file/ABC123' },
  progress: {
    done_bytes: 500_000,
    total_bytes: 1_000_000,
    percent: 50,
    bytes_per_sec: 125_000,
  },
  files: [],
  error: null,
  step_index: 0,
  step_total: 1,
  fallback_reason: null,
  batch_id: null,
  batch_name: null,
  created_at: 1_700_000_000_000,
  updated_at: 1_700_000_000_000,
};

function routes() {
  return {
    'GET /api/capabilities': json(200, { features: ['auth', 'settings', 'plugins', 'downloads'] }),
    'GET /api/setup/status': json(200, { setup_needed: false }),
    'GET /api/auth/me': json(200, { user: { id: 1, username: 'admin' } }),
    'GET /api/settings/general': json(200, { instance_name: 'Flasharr', public_url: null }),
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
    'GET /api/providers/status': json(200, [providerStatus]),
    'GET /api/health': json(200, { status: 'ok', version: '2.0.0' }),
    'GET /api/acquisitions': json(200, {
      items: [sampleAcquisition],
      total: 1,
      next_cursor: null,
    }),
  };
}

const flush = () => vi.advanceTimersByTimeAsync(1);

describe('no polling & single multiplexed WebSocket (KR1.4 / B-RT-09 / B-RT-10)', () => {
  let winTarget: EventTarget;
  let docTarget: EventTarget & { visibilityState: string };

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['setInterval', 'setTimeout', 'Date'] });
    winTarget = new EventTarget();
    docTarget = Object.assign(new EventTarget(), { visibilityState: 'visible' });
    vi.stubGlobal('window', winTarget);
    vi.stubGlobal('document', docTarget);
  });

  afterEach(() => {
    systemStore.stopIntegrationStatusSync();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    resetClient();
  });

  async function bootMountedStores() {
    const server = mockServer(routes());
    configureClient({ fetch: server.fetch });
    const socket = new FakeSubscriber();

    const auth = new AuthStore();
    const caps = new CapabilitiesStore();
    const settings = new SettingsStore();
    const plugins = new PluginsStore();
    const acquisitions = new AcquisitionsStore();

    await Promise.all([caps.load(), auth.init()]);
    settings.start(socket);
    plugins.start(socket);
    acquisitions.start(socket);
    systemStore.initIntegrationStatusSync(socket);

    await Promise.all([
      settings.loadGeneral(),
      plugins.load(),
      acquisitions.load(),
      systemStore.refreshIntegrationState(),
      systemStore.fetchDownloadSettings(),
      downloadStore.fetchAll(),
    ]);

    return { server, socket, auth, settings, plugins, acquisitions };
  }

  it('sends zero HTTP requests on window focus, visibilitychange, or 10 minutes of timers across mounted stores', async () => {
    const { server, auth } = await bootMountedStores();
    expect(auth.phase).toBe('ready');

    const before = server.calls.length;

    window.dispatchEvent(new Event('focus'));
    window.dispatchEvent(new Event('blur'));
    docTarget.visibilityState = 'hidden';
    document.dispatchEvent(new Event('visibilitychange'));
    docTarget.visibilityState = 'visible';
    document.dispatchEvent(new Event('visibilitychange'));
    window.dispatchEvent(new Event('focus'));
    window.dispatchEvent(new Event('online'));

    // Advance 10 full minutes to catch any 5s / 30s / 60s / 5m stealth setInterval
    await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
    await flush();

    expect(server.calls.slice(before)).toEqual([]);
  });

  it('reloads only the named settings section on a settings socket event and stays silent afterwards', async () => {
    const { server, socket } = await bootMountedStores();
    const before = server.calls.length;

    socket.emit('settings', [
      { seq: 1, event: { kind: 'settings_changed', section: 'general' } },
      { seq: 2, event: { kind: 'settings_changed', section: 'unrelated_section' } },
    ]);
    await vi.advanceTimersByTimeAsync(0);
    await flush();

    expect(server.calls.slice(before).map((call) => call.path)).toEqual(['/api/settings/general']);

    const afterEvent = server.calls.length;
    await vi.advanceTimersByTimeAsync(5 * 60 * 1000);
    expect(server.calls.slice(afterEvent)).toEqual([]);
  });

  it('updates PluginsStore status in-place on provider events and does not start background polling', async () => {
    const { server, socket, plugins } = await bootMountedStores();
    const before = server.calls.length;

    socket.emit('provider', [
      {
        seq: 1,
        event: {
          kind: 'provider_status_changed',
          instance: 'i1',
          healthy: false,
          message: 'VIP expired',
        },
      },
    ]);
    await vi.advanceTimersByTimeAsync(0);
    await flush();

    expect(plugins.statuses.i1.last_check).toEqual({
      healthy: false,
      message: 'VIP expired',
      latency_ms: null,
    });
    // systemStore refreshes /api/providers/status at most once on the event, then zero timer calls
    expect(server.calls.slice(before).map((call) => call.path)).toEqual(['/api/providers/status']);

    const afterEvent = server.calls.length;
    await vi.advanceTimersByTimeAsync(5 * 60 * 1000);
    expect(server.calls.slice(afterEvent)).toEqual([]);
  });

  it('tracks RealtimeSocket status transitions reactively without timers', () => {
    const sockets: FakeWebSocket[] = [];
    const rt = new RealtimeSocket({
      url: () => 'ws://test/api/ws',
      createSocket: () => {
        const ws = new FakeWebSocket();
        sockets.push(ws);
        return ws;
      },
      setTimer: () => 1,
      clearTimer: () => {},
    });

    ensureRealtimeStatusSync(rt);
    expect(getStoreValue(realtimeStatus)).toBe('idle');
    expect(getStoreValue(isRealtimeConnected)).toBe(false);

    const stop = rt.subscribe('acquisition', { onEvents: () => {}, onResync: () => {} });
    expect(getStoreValue(realtimeStatus)).toBe('connecting');
    expect(getStoreValue(realtimeConnectionIndicator).text).toBe('Connecting…');

    sockets[0].open();
    expect(getStoreValue(realtimeStatus)).toBe('open');
    expect(getStoreValue(isRealtimeConnected)).toBe(true);
    expect(getStoreValue(realtimeConnectionIndicator).text).toBe('Connected');

    sockets[0].drop();
    expect(getStoreValue(realtimeStatus)).toBe('waiting');
    expect(getStoreValue(isRealtimeConnected)).toBe(false);
    expect(getStoreValue(realtimeConnectionIndicator).text).toBe('Reconnecting…');

    stop();
    expect(getStoreValue(realtimeStatus)).toBe('idle');
    expect(sockets).toHaveLength(1);
  });

  it('guarantees system.ts, downloads.svelte.ts, and StatusChecker.svelte have zero interval polling or focus/visibility listeners', () => {
    for (const [name, src] of [
      ['system.ts', systemSrc],
      ['downloads.svelte.ts', downloadsStoreSrc],
      ['StatusChecker.svelte', statusCheckerSrc],
    ] as const) {
      expect(src, `${name} must not call setInterval`).not.toMatch(/\bsetInterval\s*\(/);
      expect(src, `${name} must not refetch on window focus`).not.toMatch(
        /addEventListener\s*\(\s*['"]focus['"]/,
      );
      expect(src, `${name} must not refetch on visibilitychange`).not.toMatch(
        /addEventListener\s*\(\s*['"]visibilitychange['"]/,
      );
    }

    // StatusChecker subscribes to /api/ws topics and preserves manual user click refresh
    expect(statusCheckerSrc).toContain("socket.subscribe('provider'");
    expect(statusCheckerSrc).toContain("socket.subscribe('settings'");
    expect(statusCheckerSrc).toContain('handleManualRefresh');
  });

  it('guarantees +layout.svelte and downloads/+page.svelte open zero legacy wsClient connections and wire setup skip + navigation', () => {
    // Single multiplexed WebSocket: zero legacy stores/websocket imports
    expect(layoutSrc).not.toContain('stores/websocket');
    expect(layoutSrc).not.toContain('wsClient');
    expect(downloadsPageSrc).not.toContain('stores/websocket');
    expect(downloadsPageSrc).not.toContain('wsClient');
    expect(downloadsPageSrc).toContain('isRealtimeConnected');
    expect(downloadsPageSrc).toContain('realtimeConnectionIndicator');

    // Setup wizard skip-for-now loop prevention
    expect(layoutSrc).toContain('flasharr_setup_dismissed');

    // Navigation shell exposes /search and all 6 Automation / Library Ops routes
    for (const route of [
      '/search',
      '/arr/wanted',
      '/arr/queue',
      '/arr/history',
      '/arr/blocklist',
      '/arr/tasks',
      '/arr/settings',
    ]) {
      expect(layoutSrc, `+layout.svelte must expose ${route}`).toContain(route);
    }

    // Cyber-Dark Elite token contract: zero raw hex literals in +layout.svelte styles
    const styleMatch = layoutSrc.match(/<style>([\s\S]*?)<\/style>/);
    expect(styleMatch).not.toBeNull();
    expect(styleMatch![1]).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
  });
});
