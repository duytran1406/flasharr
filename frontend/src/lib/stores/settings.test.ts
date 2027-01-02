import { afterEach, expect, it } from 'vitest';
import { get } from 'svelte/store';
import { configureClient, resetClient } from '$lib/api/client';
import { json, mockServer } from '$lib/testing/mockServer';
import { accounts, formatExpiry, settingsStore } from './settings';

const inst = { id: 'f1', plugin: 'fshare', name: 'Shared label', enabled: true,
  settings: { email: 'fixture@example.test' }, secrets: [], created_at: 1, updated_at: 1 };
const vip = { healthy: true, message: 'Vip account, VIP until 2027-08-02', latency_ms: 1 };
const blocked = { ...vip, healthy: false, message: 'Fshare: login blocked by server/WAF (HTTP 400 HTML); cooling down' };
const status = { instance_id: inst.id, plugin: inst.plugin, name: inst.name, enabled: true,
  checked_at: 2, last_check: vip };

afterEach(resetClient);

it('trusts fresh healthy checks for the exact instance, not a name match', async () => {
  const server = mockServer({
    'GET /api/plugin-instances': json(200, [inst]),
    'GET /api/providers/status': json(200, [{ ...status, instance_id: 'other' }, status]),
  });
  configureClient({ fetch: server.fetch });
  await settingsStore.fetchAccounts();
  expect(get(accounts)[0].rank).toBe('VIP');
  expect(formatExpiry(get(accounts)[0].valid_until)).toBe('Aug 2, 2027');
  for (const [last_check, rank] of [
    [{ ...vip, message: 'Free account, not VIP: downloads may be slow' }, 'Free'],
    [{ ...vip, message: 'Member account (VIP)' }, 'VIP'],
    [{ ...vip, message: 'Logged in through the Fshare website; account details are not available.' }, 'Web'],
    [{ ...vip, healthy: false }, ''],
  ] as const) {
    settingsStore.applyProviderStatuses([{ ...status, last_check }]);
    expect(get(accounts)[0]).toMatchObject({ rank, valid_until: 0 });
  }
});

it('saves without retrying login, ignores stale VIP, reports a failed explicit check', async () => {
  let saved = inst;
  const server = mockServer({
    'GET /api/plugin-instances': () => json(200, [saved]),
    'GET /api/providers/status': json(200, [status]),
    'PUT /api/plugin-instances/f1': () => json(200, saved = { ...inst, updated_at: 3 }),
    'POST /api/plugin-instances/f1/test': json(200, blocked),
  });
  configureClient({ fetch: server.fetch });
  expect(await settingsStore.addAccount(inst.settings.email, 'fixture-password')).toMatchObject({ success: true });
  expect(server.calls.some((call) => call.path.endsWith('/test'))).toBe(false);
  expect(get(accounts)[0]).toMatchObject({ rank: '', valid_until: 0 });
  expect(await settingsStore.refreshAccount(inst.settings.email)).toEqual({ success: false, message: blocked.message });
  expect(get(accounts)[0].last_check).toEqual(blocked);
});
