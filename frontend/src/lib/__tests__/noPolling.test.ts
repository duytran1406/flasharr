/**
 * ACCEPTANCE B-RT-09, B-RT-10, M1 KR1.4 & M5 KR5.3:
 * - Once loaded, Flasharr makes zero HTTP requests on window focus, tab visibility
 *   switches, or background timers across all active stores and mounted components
 *   (`settings.ts`, `plugins.svelte.ts`, `search.svelte.ts`, `auth.svelte.ts`,
 *   `library-write.svelte.ts`, `capabilities.svelte.ts`, `system.ts`,
 *   `downloads.svelte.ts`, `StatusChecker.svelte`, `+layout.svelte`,
 *   `downloads/+page.svelte`).
 * - Flasharr opens ONLY the single multiplexed `/api/ws` socket (`realtime()`),
 *   never the purged legacy `wsClient` (`$lib/stores/websocket`).
 * - Purged 0-importer M1–M7 & qBittorrent orphaned stores/components remain absent.
 * - `+layout.svelte` respects `flasharr_setup_dismissed === '1'` and exposes
 *   the ordered primary navigation plus all `/arr/*` Automation / Library Ops routes with `--cui-*` tokens.
 */
import { get as getStoreValue } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import statusCheckerSrc from '$lib/components/dashboard/StatusChecker.svelte?raw';
import { NAV_ITEMS } from '$lib/components/layout/navigation';
import navigationSrc from '$lib/components/layout/navigation.ts?raw';
import arrAdminStoreSrc from '$lib/stores/arr-admin.svelte.ts?raw';
import authStoreSrc from '$lib/stores/auth.svelte.ts?raw';
import downloadsStoreSrc from '$lib/stores/downloads.svelte.ts?raw';
import libraryWriteSrc from '$lib/stores/library-write.svelte.ts?raw';
import pluginsStoreSrc from '$lib/stores/plugins.svelte.ts?raw';
import searchStoreSrc from '$lib/stores/search.svelte.ts?raw';
import settingsStoreSrc from '$lib/stores/settings.ts?raw';
import subtitlesStoreSrc from '$lib/stores/subtitles.svelte.ts?raw';
import systemSrc from '$lib/stores/system.ts?raw';
import layoutSrc from '../../routes/+layout.svelte?raw';
import arrQueuePageSrc from '../../routes/arr/queue/+page.svelte?raw';
import arrSettingsPageSrc from '../../routes/arr/settings/+page.svelte?raw';
import downloadsPageSrc from '../../routes/downloads/+page.svelte?raw';
import settingsPageSrc from '../../routes/settings/+page.svelte?raw';

import { configureClient, resetClient } from '$lib/api/client';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
import type { TargetDto } from '$lib/api/generated/TargetDto';
import { RealtimeSocket, type TopicHandlers, type WebSocketLike } from '$lib/api/socket';
import { AuthStore } from '$lib/stores/auth.svelte';
import { CapabilitiesStore } from '$lib/stores/capabilities.svelte';
import { downloadStore } from '$lib/stores/downloads.svelte';
import { libraryWrite } from '$lib/stores/library-write.svelte';
import { PluginsStore } from '$lib/stores/plugins.svelte';
import { SearchStore } from '$lib/stores/search.svelte';
import { settingsStore } from '$lib/stores/settings';
import {
  ensureRealtimeStatusSync,
  isRealtimeConnected,
  realtimeConnectionIndicator,
  realtimeStatus,
  systemStore,
} from '$lib/stores/system';
import { json, mockServer } from '$lib/testing/mockServer';

const ALL_LIB_FILES = import.meta.glob<string>(['../**/*.ts', '../**/*.svelte'], {
  query: '?raw',
  import: 'default',
});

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
  needs_evaluation: false,
  created_at: 1_700_000_000_000,
  updated_at: 1_700_000_000_000,
};

const sampleSearchMedia: MediaRefDto = {
  type: 'movie',
  title: 'The Matrix',
  year: 1999,
  tmdb: 603,
  tvdb: null,
  imdb: null,
};

const sampleSearchTarget: TargetDto = { kind: 'movie' };

function routes() {
  return {
    'GET /api/capabilities': json(200, {
      features: ['auth', 'settings', 'plugins', 'downloads', 'search', 'library'],
    }),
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
    'GET /api/health': json(200, { status: 'ok', version: '3.0.0' }),
    'GET /api/acquisitions': json(200, {
      items: [sampleAcquisition],
      total: 1,
      next_cursor: null,
    }),
    'POST /api/searches': json(200, {
      id: 's1',
      topic: 'search:s1',
      media: sampleSearchMedia,
      target: sampleSearchTarget,
    }),
    'DELETE /api/searches/s1': json(204, null),
    'POST /api/library/movies/1/refresh': json(200, { id: 'cmd-refresh-1' }),
  };
}

const flush = () => vi.advanceTimersByTimeAsync(1);

describe('no polling, dead-code hygiene & single multiplexed WebSocket (KR1.4 / KR5.3 / B-RT-09 / B-RT-10)', () => {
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
    libraryWrite.reset();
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
    const plugins = new PluginsStore();
    const search = new SearchStore();

    await Promise.all([caps.load(), auth.init()]);
    plugins.start(socket);
    systemStore.initIntegrationStatusSync(socket);

    await Promise.all([
      settingsStore.fetchSettings(),
      settingsStore.fetchAccounts(),
      plugins.load(),
      search.start(sampleSearchMedia, sampleSearchTarget, socket),
      systemStore.refreshIntegrationState(),
      systemStore.fetchDownloadSettings(),
      downloadStore.fetchAll(),
    ]);

    return { server, socket, auth, plugins, search };
  }

  it('sends zero HTTP requests on window focus, visibilitychange, or 10 minutes of timers across mounted active stores', async () => {
    const { server, auth, search } = await bootMountedStores();
    expect(auth.phase).toBe('ready');
    expect(search.session?.id).toBe('s1');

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
    await search.close();
  });

  it('reloads plugin instances only when named in a settings socket event and ignores unrelated sections', async () => {
    const { server, socket, search } = await bootMountedStores();
    const before = server.calls.length;

    socket.emit('settings', [
      { seq: 1, event: { kind: 'settings_changed', section: 'unrelated_section' } },
    ]);
    await vi.advanceTimersByTimeAsync(0);
    await flush();
    expect(server.calls.slice(before)).toEqual([]);

    socket.emit('settings', [
      { seq: 2, event: { kind: 'settings_changed', section: 'plugin_instances' } },
    ]);
    await vi.advanceTimersByTimeAsync(0);
    await flush();

    const reloadedPaths = server.calls.slice(before).map((call) => call.path);
    expect(reloadedPaths).toContain('/api/plugin-instances');
    expect(reloadedPaths).toContain('/api/providers/status');

    const afterEvent = server.calls.length;
    await vi.advanceTimersByTimeAsync(5 * 60 * 1000);
    expect(server.calls.slice(afterEvent)).toEqual([]);
    await search.close();
  });

  it('updates PluginsStore status in-place on provider events and keeps libraryWrite & SearchStore non-polling', async () => {
    const { server, socket, plugins, search } = await bootMountedStores();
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

    // SearchStore processes search stream events purely from WebSocket frames without polling
    const beforeSearchEvent = server.calls.length;
    socket.emit('search:s1', [{ seq: 1, event: { kind: 'search_done', search: 's1', total: 4 } }]);
    await vi.advanceTimersByTimeAsync(3_000);
    expect(search.state.lifecycle).toBe('finished');
    expect(search.state.total).toBe(4);
    expect(server.calls.slice(beforeSearchEvent)).toEqual([]);

    // libraryWrite mutates strictly on explicit user command and schedules zero timers
    const ticket = await libraryWrite.refresh('movies', 1);
    expect(ticket).toEqual({ id: 'cmd-refresh-1' });
    const afterMutation = server.calls.length;
    await vi.advanceTimersByTimeAsync(5 * 60 * 1000);
    expect(server.calls.slice(afterMutation)).toEqual([]);

    await search.close();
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

  it('guarantees active stores, StatusChecker.svelte, settings/+page.svelte, and arr/queue/+page.svelte have zero interval polling or focus/visibility listeners', () => {
    for (const [name, src] of [
      ['system.ts', systemSrc],
      ['downloads.svelte.ts', downloadsStoreSrc],
      ['settings.ts', settingsStoreSrc],
      ['plugins.svelte.ts', pluginsStoreSrc],
      ['search.svelte.ts', searchStoreSrc],
      ['auth.svelte.ts', authStoreSrc],
      ['library-write.svelte.ts', libraryWriteSrc],
      ['arr-admin.svelte.ts', arrAdminStoreSrc],
      ['subtitles.svelte.ts', subtitlesStoreSrc],
      ['StatusChecker.svelte', statusCheckerSrc],
      ['routes/settings/+page.svelte', settingsPageSrc],
      ['routes/arr/queue/+page.svelte', arrQueuePageSrc],
      ['routes/arr/settings/+page.svelte', arrSettingsPageSrc],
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

  it('guarantees purged 0-importer M1–M7 & qBittorrent orphaned stores/components remain absent', () => {
    const libPaths = Object.keys(ALL_LIB_FILES);
    expect(libPaths.length).toBeGreaterThan(20);

    for (const purgedSuffix of [
      '/stores/websocket.ts',
      '/stores/acquisitions.svelte.ts',
      '/stores/acquisitions.reducer.ts',
      '/stores/settings.svelte.ts',
      '/stores/library.svelte.ts',
      '/stores/movie-detail.svelte.ts',
      '/stores/collection-detail.svelte.ts',
      '/stores/discover.svelte.ts',
      '/stores/home.svelte.ts',
      '/components/media-card/MediaCard.svelte',
      '/components/media-card/index.ts',
      '/components/torrents/torrentFormat.ts',
      '/components/torrents/add/addTorrent.ts',
    ]) {
      expect(
        libPaths.some((p) => p.endsWith(purgedSuffix)),
        `${purgedSuffix} was purged in KR5.3 and must not return`,
      ).toBe(false);
    }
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

    // Navigation shell (+layout.svelte + its layout/navigation.ts table) exposes ordered primary nav and all 6 Automation / Library Ops routes
    expect(layoutSrc).toContain('$lib/components/layout/navigation');
    expect(NAV_ITEMS.map((item) => item.href)).toEqual([
      '/',
      '/discover',
      '/calendar',
      '/library',
      '/arr/wanted',
      '/downloads',
      '/dubbing',
      '/settings',
    ]);
    expect(NAV_ITEMS.map((item) => item.label)).toEqual([
      'Dashboard',
      'Discover',
      'Calendar',
      'Library',
      'Library Ops',
      'Downloads',
      'Dubbing',
      'Settings',
    ]);
    const navigationShellSrc = `${layoutSrc}\n${navigationSrc}`;
    expect(navigationShellSrc).not.toContain("'/search'");
    for (const route of [
      '/arr/wanted',
      '/arr/queue',
      '/arr/history',
      '/arr/blocklist',
      '/arr/tasks',
      '/arr/settings',
    ]) {
      expect(navigationShellSrc, `navigation shell must expose ${route}`).toContain(route);
    }

    // Cyber-Dark Elite token contract: zero raw hex literals in +layout.svelte styles
    const styleMatch = layoutSrc.match(/<style>([\s\S]*?)<\/style>/);
    expect(styleMatch).not.toBeNull();
    expect(styleMatch![1]).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
  });
});
