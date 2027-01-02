import { afterEach, describe, expect, it, vi } from 'vitest';
import { configureClient, resetClient } from './client';
import {
  deleteStreamSource,
  listStreamSources,
  parseSourceHeaders,
  publicSourceUrl,
  saveStreamSource,
  testStreamSource,
} from './streamSources';

const instance = {
  id: 'source/one',
  plugin: 'web_stream',
  name: 'Fixture',
  enabled: false,
  settings: { base_url: 'https://example.com/api' },
  secrets: [{ name: 'headers', set: true }],
  created_at: 0,
  updated_at: 0,
};
const input = { name: 'Fixture', enabled: false, settings: instance.settings, secrets: {} };
const reply = (body: unknown) =>
  new Response(JSON.stringify(body), {
    headers: { 'Content-Type': 'application/json' },
  });
afterEach(resetClient);

describe('stream source API', () => {
  it('filters masked instances by plugin', async () => {
    const transport = vi
      .fn<typeof fetch>()
      .mockResolvedValue(reply([instance, { ...instance, plugin: 'nuvio' }]));
    configureClient({ fetch: transport });
    expect(await listStreamSources('web_stream')).toEqual([instance]);
    expect(transport.mock.calls[0][0]).toBe('/api/plugin-instances');
    expect(transport.mock.calls[0][1]?.credentials).toBe('same-origin');
  });

  it('creates and updates with write-only secrets; blank retains, null clears', async () => {
    const transport = vi.fn<typeof fetch>().mockImplementation(async () => reply(instance));
    configureClient({ fetch: transport });
    await saveStreamSource('web_stream', {
      ...input,
      secrets: { headers: '{"X-Fixture":"synthetic"}' },
    });
    const created = JSON.parse(String(transport.mock.calls[0][1]?.body));
    expect(created.plugin).toBe('web_stream');
    expect(created.settings).not.toHaveProperty('headers');
    expect(created.secrets.headers).toContain('synthetic');
    await saveStreamSource('web_stream', input, instance.id);
    expect(transport.mock.calls[1][0]).toBe('/api/plugin-instances/source%2Fone');
    expect(transport.mock.calls[1][1]?.method).toBe('PUT');
    expect(JSON.parse(String(transport.mock.calls[1][1]?.body)).secrets).toEqual({});
    await saveStreamSource(
      'web_stream',
      { ...input, secrets: { headers: null, aes_key: null } },
      instance.id,
    );
    expect(JSON.parse(String(transport.mock.calls[2][1]?.body)).secrets).toEqual({
      headers: null,
      aes_key: null,
    });
  });

  it('tests and deletes encoded instance IDs', async () => {
    const transport = vi
      .fn<typeof fetch>()
      .mockResolvedValueOnce(reply({ healthy: true, message: 'Fixture', latency_ms: 1 }))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    configureClient({ fetch: transport });
    expect((await testStreamSource(instance.id)).healthy).toBe(true);
    await deleteStreamSource(instance.id);
    expect(transport.mock.calls.map(([url, options]) => [url, options?.method])).toEqual([
      ['/api/plugin-instances/source%2Fone/test', 'POST'],
      ['/api/plugin-instances/source%2Fone', 'DELETE'],
    ]);
  });

  it('rejects secret fields in public settings before transport', () => {
    const transport = vi.fn<typeof fetch>();
    configureClient({ fetch: transport });
    expect(() =>
      saveStreamSource('web_stream', { ...input, settings: { headers: 'synthetic' } }),
    ).toThrow('encrypted');
    expect(transport).not.toHaveBeenCalled();
  });
});

describe('source boundary validation', () => {
  it('requires HTTPS public settings without credentials/query/fragment', () => {
    expect(publicSourceUrl(' https://example.com/api ')).toBe('https://example.com/api');
    for (const url of [
      'http://example.com',
      'file:///a',
      'https://fixture:fixture@example.com',
      'https://example.com?token=fixture',
      'https://example.com#fixture',
      'not a URL',
    ]) {
      expect(() => publicSourceUrl(url)).toThrow();
    }
  });

  it('validates header JSON without exposing supplied content', () => {
    expect(parseSourceHeaders('{"X-Fixture":"synthetic"}')).toBe('{"X-Fixture":"synthetic"}');
    for (const value of [
      'synthetic',
      '[]',
      'null',
      '{"X-Fixture":1}',
      '{"X-Fixture":"synthetic\\r\\nvalue"}',
    ]) {
      expect(() => parseSourceHeaders(value)).toThrow();
      try {
        parseSourceHeaders(value);
        throw new Error('Expected rejection');
      } catch (error) {
        expect(String(error)).not.toContain('synthetic');
      }
    }
  });
});
