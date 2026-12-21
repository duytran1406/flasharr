import { get as readStore } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { get, post, put } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import { settingsStore } from '$lib/stores/settings';
import { SETUP_DISMISSED_KEY, SetupStore, validateAbsolutePath } from '$lib/stores/setup.svelte';

vi.mock('$lib/api/client', () => ({
  get: vi.fn(),
  post: vi.fn(),
  put: vi.fn(),
  patch: vi.fn(),
  del: vi.fn(),
  delWithBody: vi.fn(),
}));

class MemoryStorage implements Storage {
  private map = new Map<string, string>();

  get length(): number {
    return this.map.size;
  }

  clear(): void {
    this.map.clear();
  }

  getItem(key: string): string | null {
    return this.map.get(key) ?? null;
  }

  key(index: number): string | null {
    return Array.from(this.map.keys())[index] ?? null;
  }

  removeItem(key: string): void {
    this.map.delete(key);
  }

  setItem(key: string, value: string): void {
    this.map.set(key, String(value));
  }
}

function makeInstance(
  overrides: Partial<PluginInstanceDto> & { id: string; plugin: string },
): PluginInstanceDto {
  return {
    name: overrides.name ?? overrides.plugin,
    enabled: overrides.enabled ?? true,
    settings: overrides.settings ?? {},
    secrets: overrides.secrets ?? [],
    created_at: 1_700_000_000_000,
    updated_at: 1_700_000_000_000,
    ...overrides,
  };
}

describe('SetupStore (KR1.3)', () => {
  let sessionStore: MemoryStorage;
  let localStore: MemoryStorage;

  beforeEach(() => {
    vi.resetAllMocks();
    sessionStore = new MemoryStorage();
    localStore = new MemoryStorage();
    vi.stubGlobal('sessionStorage', sessionStore);
    vi.stubGlobal('localStorage', localStore);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  describe('redirect loop prevention (checkStatus & dismissSetup)', () => {
    it('stays open on /setup after AuthGate creates admin but before any Fshare account exists', async () => {
      vi.mocked(get).mockImplementation(async (path: string) => {
        if (path === '/api/setup/status') return { setup_needed: false };
        if (path === '/api/plugin-instances') return [];
        if (path === '/api/providers/status') return [];
        throw new Error(`Unexpected GET ${path}`);
      });

      const store = new SetupStore();
      const shouldRedirectHome = await store.checkStatus();

      expect(shouldRedirectHome).toBe(false);
      expect(store.isComplete).toBe(false);
    });

    it('stays open when setup_needed is still true', async () => {
      vi.mocked(get).mockResolvedValueOnce({ setup_needed: true });

      const store = new SetupStore();
      expect(await store.checkStatus()).toBe(false);
      expect(store.isComplete).toBe(false);
    });

    it('redirects to / when admin exists and an Fshare account is already configured', async () => {
      const fshareInst = makeInstance({
        id: 'fshare-1',
        plugin: 'fshare',
        name: 'vip@example.com',
        settings: { email: 'vip@example.com' },
        secrets: [{ name: 'password', set: true }],
      });

      vi.mocked(get).mockImplementation(async (path: string) => {
        if (path === '/api/setup/status') return { setup_needed: false };
        if (path === '/api/plugin-instances') return [fshareInst];
        if (path === '/api/providers/status') {
          return [
            {
              instance_id: 'fshare-1',
              plugin: 'fshare',
              name: 'vip@example.com',
              enabled: true,
              last_check: { healthy: true, message: 'VIP account', latency_ms: 42 },
              checked_at: 1_700_000_000_000,
            },
          ];
        }
        throw new Error(`Unexpected GET ${path}`);
      });

      const store = new SetupStore();
      expect(await store.checkStatus()).toBe(true);
      expect(store.isComplete).toBe(true);
    });

    it('stays open on ?reconfigure=1 even when an Fshare account already exists', async () => {
      const store = new SetupStore();
      const shouldRedirectHome = await store.checkStatus({ reconfigure: true });

      expect(shouldRedirectHome).toBe(false);
      expect(store.isComplete).toBe(false);
      expect(vi.mocked(get)).not.toHaveBeenCalled();
    });

    it('records and clears flasharr_setup_dismissed across sessionStorage and localStorage', () => {
      const store = new SetupStore();
      expect(store.isDismissed()).toBe(false);

      store.dismissSetup();
      expect(store.isDismissed()).toBe(true);
      expect(sessionStore.getItem(SETUP_DISMISSED_KEY)).toBe('1');
      expect(localStore.getItem(SETUP_DISMISSED_KEY)).toBe('1');

      store.clearDismissed();
      expect(store.isDismissed()).toBe(false);
      expect(sessionStore.getItem(SETUP_DISMISSED_KEY)).toBeNull();
      expect(localStore.getItem(SETUP_DISMISSED_KEY)).toBeNull();
    });
  });

  describe('stateless connection probes', () => {
    it('probes Fshare, TorBox, TMDB, and TheTVDB through /api/plugins/:plugin/test', async () => {
      vi.mocked(post).mockResolvedValue({ healthy: true, message: 'OK', latency_ms: 18 });

      const store = new SetupStore();
      store.data.fshareEmail = 'vip@example.com';
      store.data.fsharePassword = 'secret-password';
      store.data.torboxApiKey = 'tb_live_token';
      store.data.tmdbApiKey = 'tmdb_v3_key';
      store.data.tvdbApiKey = 'tvdb_v4_key';

      expect(await store.validateFshare()).toBe(true);
      expect(store.fshareValidated).toBe(true);
      expect(vi.mocked(post)).toHaveBeenNthCalledWith(1, '/api/plugins/fshare/test', {
        settings: { email: 'vip@example.com' },
        secrets: { password: 'secret-password' },
      });

      expect(await store.testTorbox()).toBe(true);
      expect(store.torboxValidated).toBe(true);
      expect(vi.mocked(post)).toHaveBeenNthCalledWith(2, '/api/plugins/torbox/test', {
        settings: {},
        secrets: { api_key: 'tb_live_token' },
      });

      expect(await store.testTmdb()).toBe(true);
      expect(store.tmdbValidated).toBe(true);
      expect(vi.mocked(post)).toHaveBeenNthCalledWith(3, '/api/plugins/tmdb/test', {
        settings: {},
        secrets: { api_key: 'tmdb_v3_key' },
      });

      expect(await store.testTvdb()).toBe(true);
      expect(store.tvdbValidated).toBe(true);
      expect(vi.mocked(post)).toHaveBeenNthCalledWith(4, '/api/plugins/tvdb/test', {
        settings: {},
        secrets: { api_key: 'tvdb_v4_key' },
      });
    });

    it('records unhealthy probe messages and resets loading state on failure', async () => {
      vi.mocked(post).mockResolvedValueOnce({
        healthy: false,
        message: 'Wrong Fshare password.',
        latency_ms: 25,
      });

      const store = new SetupStore();
      store.data.fshareEmail = 'vip@example.com';
      store.data.fsharePassword = 'wrong';

      expect(await store.validateFshare()).toBe(false);
      expect(store.fshareValidated).toBe(false);
      expect(store.isLoading).toBe(false);
      expect(store.lastError).toBe('Wrong Fshare password.');
    });
  });

  describe('completeSetup persistence & idempotent upserts', () => {
    it('creates Fshare, TorBox, TMDB, TVDB instances, saves downloads & library roots, and reloads settingsStore', async () => {
      const instances: PluginInstanceDto[] = [];
      let nextId = 1;

      vi.mocked(get).mockImplementation(async (path: string) => {
        if (path === '/api/plugin-instances') return [...instances];
        if (path === '/api/providers/status') return [];
        if (path === '/api/settings/downloads') {
          return {
            download_root: '/data/downloads',
            max_concurrent: 5,
            speed_limit_kib: null,
            segments_per_file: 8,
            max_reassign_kib: 512,
            auto_speed_up: false,
          };
        }
        throw new Error(`Unexpected GET ${path}`);
      });

      vi.mocked(post).mockImplementation(async (path: string, body?: unknown) => {
        if (path === '/api/plugin-instances') {
          const payload = body as {
            plugin: string;
            name: string;
            enabled: boolean;
            settings: Record<string, unknown>;
            secrets: Record<string, string | null>;
          };
          const created = makeInstance({
            id: `${payload.plugin}-${nextId++}`,
            plugin: payload.plugin,
            name: payload.name,
            enabled: payload.enabled,
            settings: payload.settings,
            secrets: Object.keys(payload.secrets).map((name) => ({ name, set: true })),
          });
          instances.push(created);
          return created;
        }
        throw new Error(`Unexpected POST ${path}`);
      });

      vi.mocked(put).mockResolvedValue({});

      const store = new SetupStore();
      store.dismissSetup(); // Previously dismissed; persisting Fshare should clear dismissal
      store.data.fshareEmail = 'vip@fshare.vn';
      store.data.fsharePassword = 'vip-password-123';
      store.data.downloadPath = '/data/downloads';
      store.data.maxConcurrent = 5;
      store.data.segmentsPerFile = 8;
      store.data.moviesRoot = '/media/movies';
      store.data.seriesRoot = '/media/series';
      store.data.linkKind = 'hardlink';
      store.data.torboxEnabled = true;
      store.data.torboxApiKey = 'torbox_secret';
      store.data.tmdbEnabled = true;
      store.data.tmdbApiKey = 'tmdb_secret';
      store.data.tvdbEnabled = true;
      store.data.tvdbApiKey = 'tvdb_secret';

      const ok = await store.completeSetup();

      expect(ok).toBe(true);
      expect(store.isComplete).toBe(true);
      expect(store.isLoading).toBe(false);
      expect(store.isDismissed()).toBe(false);

      expect(vi.mocked(post)).toHaveBeenCalledTimes(4);
      expect(vi.mocked(post)).toHaveBeenNthCalledWith(1, '/api/plugin-instances', {
        plugin: 'fshare',
        name: 'vip@fshare.vn',
        enabled: true,
        settings: { email: 'vip@fshare.vn' },
        secrets: { password: 'vip-password-123' },
      });
      expect(vi.mocked(post)).toHaveBeenNthCalledWith(2, '/api/plugin-instances', {
        plugin: 'torbox',
        name: 'TorBox',
        enabled: true,
        settings: {},
        secrets: { api_key: 'torbox_secret' },
      });
      expect(vi.mocked(post)).toHaveBeenNthCalledWith(3, '/api/plugin-instances', {
        plugin: 'tmdb',
        name: 'TMDB',
        enabled: true,
        settings: {},
        secrets: { api_key: 'tmdb_secret' },
      });
      expect(vi.mocked(post)).toHaveBeenNthCalledWith(4, '/api/plugin-instances', {
        plugin: 'tvdb',
        name: 'TVDB',
        enabled: true,
        settings: {},
        secrets: { api_key: 'tvdb_secret' },
      });

      expect(vi.mocked(put)).toHaveBeenCalledWith('/api/settings/downloads', {
        download_root: '/data/downloads',
        max_concurrent: 5,
        speed_limit_kib: null,
        segments_per_file: 8,
        max_reassign_kib: 512,
        auto_speed_up: false,
      });
      expect(vi.mocked(put)).toHaveBeenCalledWith('/api/settings/library', {
        movies_root: '/media/movies',
        series_root: '/media/series',
        link_kind: 'hardlink',
        symlink_real_base: null,
        auto_grab_enabled: false,
      });

      const reloaded = readStore(settingsStore);
      expect(reloaded.settings.download_path).toBe('/data/downloads');
      expect(reloaded.settings.max_concurrent_downloads).toBe(5);
      expect(reloaded.accounts.map((a) => a.email)).toEqual(['vip@fshare.vn']);
    });

    it('updates existing plugin instances via PUT instead of creating duplicates', async () => {
      const existing: PluginInstanceDto[] = [
        makeInstance({
          id: 'inst-fshare',
          plugin: 'fshare',
          name: 'vip@fshare.vn',
          settings: { email: 'vip@fshare.vn' },
          secrets: [{ name: 'password', set: true }],
        }),
        makeInstance({
          id: 'inst-torbox',
          plugin: 'torbox',
          name: 'TorBox',
          settings: {},
          secrets: [{ name: 'api_key', set: true }],
        }),
        makeInstance({
          id: 'inst-tmdb',
          plugin: 'tmdb',
          name: 'TMDB',
          settings: {},
          secrets: [{ name: 'api_key', set: true }],
        }),
      ];

      vi.mocked(get).mockImplementation(async (path: string) => {
        if (path === '/api/plugin-instances') return existing;
        if (path === '/api/providers/status') return [];
        if (path === '/api/settings/downloads') {
          return { download_root: '/downloads', max_concurrent: 3 };
        }
        throw new Error(`Unexpected GET ${path}`);
      });

      vi.mocked(put).mockImplementation(async (path: string, body?: unknown) => {
        if (path.startsWith('/api/plugin-instances/')) {
          const id = decodeURIComponent(path.replace('/api/plugin-instances/', ''));
          const prev = existing.find((item) => item.id === id)!;
          return { ...prev, ...(body as Record<string, unknown>) };
        }
        return {};
      });

      const store = new SetupStore();
      store.data.fshareEmail = 'vip@fshare.vn';
      store.data.fsharePassword = ''; // Keep already-stored server secret
      store.data.torboxEnabled = true;
      store.data.torboxApiKey = 'rotated_torbox_key';
      store.data.tmdbEnabled = true;
      store.data.tmdbApiKey = ''; // Keep already-stored server secret

      expect(await store.completeSetup()).toBe(true);
      expect(vi.mocked(post)).not.toHaveBeenCalled();

      expect(vi.mocked(put)).toHaveBeenCalledWith('/api/plugin-instances/inst-fshare', {
        name: 'vip@fshare.vn',
        enabled: true,
        settings: { email: 'vip@fshare.vn' },
        secrets: {},
      });
      expect(vi.mocked(put)).toHaveBeenCalledWith('/api/plugin-instances/inst-torbox', {
        name: 'TorBox',
        enabled: true,
        settings: {},
        secrets: { api_key: 'rotated_torbox_key' },
      });
      expect(vi.mocked(put)).toHaveBeenCalledWith('/api/plugin-instances/inst-tmdb', {
        name: 'TMDB',
        enabled: true,
        settings: {},
        secrets: {},
      });
    });

    it('marks setup dismissed when completed without Fshare (e.g. TorBox + folders only) so / never loops back to /setup', async () => {
      vi.mocked(get).mockImplementation(async (path: string) => {
        if (path === '/api/plugin-instances') return [];
        if (path === '/api/providers/status') return [];
        if (path === '/api/settings/downloads') {
          return { download_root: '/downloads', max_concurrent: 3 };
        }
        throw new Error(`Unexpected GET ${path}`);
      });
      vi.mocked(post).mockResolvedValue(
        makeInstance({
          id: 'tb-1',
          plugin: 'torbox',
          name: 'TorBox',
          secrets: [{ name: 'api_key', set: true }],
        }),
      );
      vi.mocked(put).mockResolvedValue({});

      const store = new SetupStore();
      store.data.fshareEmail = '';
      store.data.fsharePassword = '';
      store.data.torboxEnabled = true;
      store.data.torboxApiKey = 'tb_only_key';

      expect(await store.completeSetup()).toBe(true);
      expect(sessionStore.getItem(SETUP_DISMISSED_KEY)).toBe('1');
    });
  });

  describe('validation, preloading & error handling', () => {
    it('validates absolute paths and rejects relative or parent-traversal paths before API writes', async () => {
      expect(validateAbsolutePath('', false, 'Download path')).toBe('Download path is required.');
      expect(validateAbsolutePath('', true, 'Movies root')).toBeNull();
      expect(validateAbsolutePath('relative/dir', false, 'Download path')).toContain(
        'must be an absolute path',
      );
      expect(validateAbsolutePath('/media/../etc', true, 'Movies root')).toContain(
        'must not contain ".."',
      );

      const store = new SetupStore();
      store.data.downloadPath = 'relative/downloads';

      expect(await store.completeSetup()).toBe(false);
      expect(store.isComplete).toBe(false);
      expect(store.lastError).toContain('must be an absolute path');
      expect(vi.mocked(get)).not.toHaveBeenCalled();
      expect(vi.mocked(put)).not.toHaveBeenCalled();
    });

    it('surfaces server ApiError failures cleanly and leaves wizard incomplete for retry', async () => {
      vi.mocked(get).mockResolvedValue([]);
      vi.mocked(post).mockResolvedValue(
        makeInstance({
          id: 'fshare-1',
          plugin: 'fshare',
          settings: { email: 'vip@fshare.vn' },
        }),
      );
      vi.mocked(put).mockImplementation(async (path: string) => {
        if (path === '/api/settings/downloads') return {};
        if (path === '/api/settings/library') {
          throw new ApiError('invalid', 'Library root is read-only.', 422);
        }
        return {};
      });

      const store = new SetupStore();
      store.data.fshareEmail = 'vip@fshare.vn';
      store.data.fsharePassword = 'secret';
      store.data.moviesRoot = '/readonly/movies';

      expect(await store.completeSetup()).toBe(false);
      expect(store.isComplete).toBe(false);
      expect(store.isLoading).toBe(false);
      expect(store.lastError).toBe('Library root is read-only.');
    });

    it('preloads existing download/library settings and configured providers via loadCurrentConfig', async () => {
      vi.mocked(get).mockImplementation(async (path: string) => {
        if (path === '/api/settings/downloads') {
          return {
            download_root: '/srv/downloads',
            max_concurrent: 6,
            segments_per_file: 12,
            max_reassign_kib: 1024,
            auto_speed_up: true,
            speed_limit_kib: 20480,
          };
        }
        if (path === '/api/settings/library') {
          return {
            movies_root: '/srv/movies',
            series_root: '/srv/tv',
            link_kind: 'symlink',
            symlink_real_base: '/mnt/host/downloads',
          };
        }
        if (path === '/api/plugin-instances') {
          return [
            makeInstance({
              id: 'fshare-1',
              plugin: 'fshare',
              settings: { email: 'saved@fshare.vn' },
              secrets: [{ name: 'password', set: true }],
            }),
            makeInstance({
              id: 'torbox-1',
              plugin: 'torbox',
              enabled: true,
              secrets: [{ name: 'api_key', set: true }],
            }),
          ];
        }
        throw new Error(`Unexpected GET ${path}`);
      });

      const store = new SetupStore();
      await store.loadCurrentConfig();

      expect(store.data.downloadPath).toBe('/srv/downloads');
      expect(store.data.maxConcurrent).toBe(6);
      expect(store.data.segmentsPerFile).toBe(12);
      expect(store.data.maxReassignKib).toBe(1024);
      expect(store.data.autoSpeedUp).toBe(true);
      expect(store.data.speedLimitKib).toBe(20480);
      expect(store.data.moviesRoot).toBe('/srv/movies');
      expect(store.data.seriesRoot).toBe('/srv/tv');
      expect(store.data.linkKind).toBe('symlink');
      expect(store.data.symlinkRealBase).toBe('/mnt/host/downloads');
      expect(store.data.fshareEmail).toBe('saved@fshare.vn');
      expect(store.fshareHasSavedPassword).toBe(true);
      expect(store.data.torboxEnabled).toBe(true);
      expect(store.torboxHasSavedKey).toBe(true);
    });
  });

  describe('6-step wizard navigation (including Import & Scan step 4 and Review step 5)', () => {
    it('supports steps 0 through 5 (totalSteps = 6) and clamps out-of-range transitions', () => {
      const store = new SetupStore();
      expect(store.totalSteps).toBe(6);
      expect(store.currentStep).toBe(0);

      for (let expected = 1; expected <= 5; expected += 1) {
        store.nextStep();
        expect(store.currentStep).toBe(expected);
      }
      // Clamps at step 5 (Review)
      store.nextStep();
      expect(store.currentStep).toBe(5);

      // Direct jump to Step 4 (Import & Scan) for ?reconfigure=1&step=4
      store.goToStep(4);
      expect(store.currentStep).toBe(4);

      // Rejects out-of-bounds step indices
      store.goToStep(-1);
      expect(store.currentStep).toBe(4);
      store.goToStep(6);
      expect(store.currentStep).toBe(4);

      store.prevStep();
      expect(store.currentStep).toBe(3);
    });
  });
});
