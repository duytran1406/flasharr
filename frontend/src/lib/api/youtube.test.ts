import { afterEach, expect, it } from 'vitest';
import { configureClient, resetClient } from './client';
import {
  listYouTubeSources,
  saveYouTubeSource,
  searchYouTube,
  getYouTubeVideo,
  deleteYouTubeSource,
  testYouTubeSource,
} from './youtube';
import type { PluginInstanceDto } from './generated/PluginInstanceDto';

const source: PluginInstanceDto = {
  id: 'fixture/id',
  plugin: 'youtube',
  name: 'Fixture',
  enabled: true,
  settings: {},
  secrets: [{ name: 'api_key', set: true }],
  created_at: 0,
  updated_at: 0,
};
afterEach(resetClient);

it('writes keys only through secrets; blank edit preserves the encrypted key', async () => {
  const requests: { path: string; init?: RequestInit }[] = [];
  configureClient({
    fetch: async (input, init) => {
      requests.push({ path: String(input), init });
      return new Response(JSON.stringify(source));
    },
  });
  await saveYouTubeSource('Fixture', true, 'synthetic-fixture-key');
  await saveYouTubeSource('Updated', false, '', source);
  const create = JSON.parse(String(requests[0].init?.body));
  expect(create.settings).toEqual({});
  expect(create.secrets).toEqual({ api_key: 'synthetic-fixture-key' });
  expect(requests[0].path).not.toContain('synthetic-fixture-key');
  expect(requests[0].init?.method).toBe('POST');
  expect(JSON.parse(String(requests[1].init?.body)).secrets).toEqual({});
  expect(requests[1].path).toBe('/api/plugin-instances/fixture%2Fid');
  expect(requests[1].init?.method).toBe('PUT');
});

it('filters instances and uses scoped CRUD/test paths', async () => {
  const requests: string[] = [];
  configureClient({
    fetch: async (input, init) => {
      requests.push(`${init?.method} ${input}`);
      return new Response(
        JSON.stringify(requests.length === 1 ? [source, { ...source, plugin: 'other' }] : {}),
      );
    },
  });
  expect(await listYouTubeSources()).toEqual([source]);
  await testYouTubeSource(source.id);
  await deleteYouTubeSource(source.id);
  expect(requests).toEqual([
    'GET /api/plugin-instances',
    'POST /api/plugin-instances/fixture%2Fid/test',
    'DELETE /api/plugin-instances/fixture%2Fid',
  ]);
});

it('rejects invalid input before transport; search query uses client encoding', async () => {
  const requests: string[] = [];
  configureClient({
    fetch: async (input) => {
      requests.push(String(input));
      return new Response('[]');
    },
  });
  expect(() => saveYouTubeSource('', true, 'fixture')).toThrow();
  expect(() => saveYouTubeSource('Fixture', true, '')).toThrow();
  expect(() => getYouTubeVideo('https://example.invalid')).toThrow();
  expect(() => searchYouTube('')).toThrow();
  expect(() => searchYouTube('fixture', 'video', 51)).toThrow();
  expect(requests).toEqual([]);
  await searchYouTube('fixture & public');
  expect(requests).toEqual(['/api/youtube/search?q=fixture+%26+public&kind=video&limit=20']);
});
