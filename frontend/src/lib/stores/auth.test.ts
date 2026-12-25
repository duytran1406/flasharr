import { afterEach, describe, expect, it, vi } from 'vitest';

import { configureClient, get, resetClient } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import { apiError, json, mockServer } from '$lib/testing/mockServer';
import { AuthStore } from './auth.svelte';
import { downloadStore } from './downloads.svelte';

const user = { id: 1, username: 'admin' };

function setup(routes: Parameters<typeof mockServer>[0]) {
  const server = mockServer(routes);
  const store = new AuthStore();
  const onSessionRequired = vi.fn(() => store.sessionExpired());
  configureClient({ fetch: server.fetch, onSessionRequired });
  return { server, store, onSessionRequired };
}

afterEach(() => resetClient());

describe('AuthStore', () => {
  it('shows the setup wizard when no account exists, then shows the key once and enters', async () => {
    const { store, server } = setup({
      'GET /api/setup/status': json(200, { setup_needed: true }),
      'POST /api/setup': json(200, { user, api_key: 'flasharr_abc' }),
    });
    await store.init();
    expect(store.phase).toBe('setup');
    expect(server.calls.map((c) => c.path)).toEqual(['/api/setup/status']);

    await store.setup('admin', 'correct horse battery');
    expect(store.phase).toBe('setup');
    expect(store.setupApiKey).toBe('flasharr_abc');

    store.finishSetup();
    expect(store.phase).toBe('ready');
    expect(store.setupApiKey).toBeNull();
    expect(store.user).toEqual(user);
  });

  it('asks for login when the session is missing, then logs in', async () => {
    const { store, onSessionRequired } = setup({
      'GET /api/setup/status': json(200, { setup_needed: false }),
      'GET /api/auth/me': apiError(401, 'session_required'),
      'POST /api/auth/login': json(200, { user }),
    });
    await store.init();
    expect(store.phase).toBe('login');
    // The bootstrap probe skips the client-level redirect (which reloads at / and
    // loops); the auth store's own catch block renders the login gate instead.
    expect(onSessionRequired).not.toHaveBeenCalled();

    await store.login('admin', 'correct horse battery');
    expect(store.phase).toBe('ready');
    expect(store.user).toEqual(user);
  });

  it('keeps the login form on wrong credentials and passes the server error on', async () => {
    const { store } = setup({
      'GET /api/setup/status': json(200, { setup_needed: false }),
      'GET /api/auth/me': apiError(401, 'session_required'),
      'POST /api/auth/login': apiError(401, 'auth_failed', 'Wrong username or password.'),
    });
    await store.init();
    const failure = await store.login('admin', 'nope').catch((error: unknown) => error);
    expect(failure).toBeInstanceOf(ApiError);
    expect((failure as ApiError).code).toBe('auth_failed');
    expect(store.phase).toBe('login');
  });

  it('returns to the login form when any request later answers session_required', async () => {
    const { store, onSessionRequired } = setup({
      'GET /api/setup/status': json(200, { setup_needed: false }),
      'GET /api/auth/me': json(200, { user }),
      'GET /api/settings/general': apiError(401, 'session_required'),
    });
    await store.init();
    expect(store.phase).toBe('ready');
    await expect(get('/api/settings/general')).rejects.toBeInstanceOf(ApiError);
    expect(onSessionRequired).toHaveBeenCalledTimes(1);
    expect(store.phase).toBe('login');
    expect(store.user).toBeNull();
  });

  it('routes an expired queue refresh to login without a second download error', async () => {
    const { store, onSessionRequired } = setup({
      'GET /api/setup/status': json(200, { setup_needed: false }),
      'GET /api/auth/me': json(200, { user }),
      'GET /api/acquisitions': apiError(401, 'session_required'),
    });
    await store.init();
    await downloadStore.fetchAll();
    expect(onSessionRequired).toHaveBeenCalledTimes(1);
    expect(store.phase).toBe('login');
    expect(downloadStore.loading).toBe(false);
    expect(downloadStore.error).toBeNull();
  });

  it('does not treat auth_failed as an expired session', async () => {
    const { store, onSessionRequired } = setup({
      'GET /api/setup/status': json(200, { setup_needed: false }),
      'GET /api/auth/me': json(200, { user }),
      'PUT /api/auth/password': apiError(401, 'auth_failed', 'The current password is wrong.'),
    });
    await store.init();
    await expect(store.changePassword('wrong', 'a-new-long-password')).rejects.toBeInstanceOf(
      ApiError,
    );
    expect(onSessionRequired).not.toHaveBeenCalled();
    expect(store.phase).toBe('ready');
  });

  it('offers a retry when the server cannot be reached', async () => {
    const store = new AuthStore();
    configureClient({
      fetch: async () => {
        throw new TypeError('connection refused');
      },
    });
    await store.init();
    expect(store.phase).toBe('unreachable');
    expect(store.error).toBe('The server could not be reached.');
  });

  it('logs out even if the server call fails', async () => {
    const { store } = setup({
      'GET /api/setup/status': json(200, { setup_needed: false }),
      'GET /api/auth/me': json(200, { user }),
      'POST /api/auth/logout': apiError(503, 'unavailable'),
    });
    await store.init();
    await store.logout().catch(() => {});
    expect(store.phase).toBe('login');
  });
});
