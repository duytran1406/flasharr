import { describe, expect, it } from 'vitest';

import type { PluginDto } from '$lib/api/generated/PluginDto';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import {
  initialForm,
  secretIsSet,
  toCreatePayload,
  toTestPayload,
  toUpdatePayload,
} from './pluginForm';

const plugin: PluginDto = {
  plugin: 'demo',
  name: 'Demo',
  ports: ['health'],
  fields: [
    { name: 'url', label: 'URL', kind: 'url', required: true, secret: false, help: null },
    { name: 'limit', label: 'Limit', kind: 'number', required: false, secret: false, help: null },
    { name: 'verbose', label: 'Verbose', kind: 'bool', required: false, secret: false, help: null },
    { name: 'api_key', label: 'API key', kind: 'text', required: true, secret: true, help: null },
    { name: 'token', label: 'Token', kind: 'text', required: false, secret: true, help: null },
  ],
};

const instance: PluginInstanceDto = {
  id: 'i1',
  plugin: 'demo',
  name: 'Main',
  enabled: false,
  settings: { url: 'http://demo.test', limit: 5, verbose: true },
  secrets: [
    { name: 'api_key', set: true },
    { name: 'token', set: true },
  ],
  created_at: 1,
  updated_at: 2,
};

describe('plugin form mapping', () => {
  it('uses the same LAN URL for media server test, create and update', () => {
    const jf = { ...plugin, plugin: 'jellyfin' };
    const form = initialForm(jf);
    for (const build of [toCreatePayload, toUpdatePayload, toTestPayload]) {
      form.values.url = '192.168.1.10:8096';
      expect(build(jf, form).payload.settings).toMatchObject({ url: 'http://192.168.1.10:8096' });
      form.values.url = 'https://media.example.org/jellyfin';
      expect(build(jf, form).payload.settings).toMatchObject({ url: form.values.url });
    }
  });

  it('normalizes bare host, IP:port and reverse-proxy URLs for Bazarr', () => {
    const bz = { ...plugin, plugin: 'bazarr' };
    const form = initialForm(bz);
    for (const build of [toCreatePayload, toUpdatePayload, toTestPayload]) {
      form.values.url = '192.168.1.10';
      expect(build(bz, form).payload.settings).toMatchObject({ url: 'http://192.168.1.10:6767' });
      form.values.url = '192.168.1.10:6767';
      expect(build(bz, form).payload.settings).toMatchObject({ url: 'http://192.168.1.10:6767' });
      form.values.url = 'https://subs.example.org/bazarr';
      expect(build(bz, form).payload.settings).toMatchObject({ url: form.values.url });
    }
  });

  it('starts a new form from the schema, with empty secrets', () => {
    const form = initialForm(plugin);
    expect(form).toEqual({
      name: 'Demo',
      enabled: true,
      values: { url: '', limit: '', verbose: false },
      secrets: { api_key: '', token: '' },
      cleared: [],
    });
  });

  it('starts an edit form from the stored settings, never from secret values', () => {
    const form = initialForm(plugin, instance);
    expect(form.values).toEqual({ url: 'http://demo.test', limit: '5', verbose: true });
    expect(form.secrets).toEqual({ api_key: '', token: '' });
    expect(form.enabled).toBe(false);
    expect(secretIsSet(instance, 'api_key')).toBe(true);
    expect(secretIsSet(undefined, 'api_key')).toBe(false);
  });

  it('turns values into typed settings and empty optional fields into null', () => {
    const form = initialForm(plugin);
    form.values = { url: ' http://x.test ', limit: '', verbose: true };
    form.secrets.api_key = 'k';
    const { payload, problems } = toCreatePayload(plugin, form);
    expect(problems).toEqual({});
    expect(payload.settings).toEqual({ url: 'http://x.test', limit: null, verbose: true });
    expect(payload.secrets).toEqual({ api_key: 'k' });
    expect(payload.plugin).toBe('demo');
  });

  it('reports a number field that is not a number before sending', () => {
    const form = initialForm(plugin);
    form.values.limit = 'ten';
    expect(toCreatePayload(plugin, form).problems).toEqual({ limit: 'Must be a number.' });
  });

  it('on update leaves an empty secret out, sends a typed one, and sends null for a cleared one', () => {
    const form = initialForm(plugin, instance);
    form.secrets.api_key = '';
    form.secrets.token = '';
    form.cleared = ['token'];
    expect(toUpdatePayload(plugin, form).payload.secrets).toEqual({ token: null });

    form.secrets.api_key = 'new-key';
    form.cleared = [];
    expect(toUpdatePayload(plugin, form).payload.secrets).toEqual({ api_key: 'new-key' });
  });

  it('never sends null on create and tests only typed secrets', () => {
    const form = initialForm(plugin);
    form.cleared = ['token'];
    form.secrets.api_key = 'k';
    expect(toCreatePayload(plugin, form).payload.secrets).toEqual({ api_key: 'k' });
    expect(toTestPayload(plugin, form).payload.secrets).toEqual({ api_key: 'k' });
  });
});
