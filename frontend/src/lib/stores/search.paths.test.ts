import { expect, it } from 'vitest';
import { canChoosePath } from './search.paths';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { SearchRowDto } from '$lib/api/generated/SearchRowDto';

function instance(id: string, plugin: string, enabled = true): PluginInstanceDto {
  return {
    id,
    plugin,
    name: id,
    enabled,
    settings: {},
    secrets: [],
    created_at: 0,
    updated_at: 0,
  };
}
function row(cache: SearchRowDto['cache']): SearchRowDto {
  return {
    id: 'row',
    name: 'Release',
    coverage: { kind: 'movie' },
    quality: 1,
    size_bytes: null,
    seeders: null,
    cache,
    candidates: ['candidate'],
    sources: ['torbox'],
  };
}
const both = [instance('box', 'torbox')];

it('offers the cached path for a cached row with an enabled client', () => {
  expect(canChoosePath(row({ kind: 'cached', provider: 'box' }), both)).toBe(true);
});

it('hides the chooser without a cached response', () => {
  expect(canChoosePath(row({ kind: 'not_cached' }), both)).toBe(false);
});

it('hides the chooser when the reporting client is disabled', () => {
  expect(
    canChoosePath(row({ kind: 'cached', provider: 'box' }), [instance('box', 'torbox', false)]),
  ).toBe(false);
});

it('requires the enabled instance that reported the cache hit', () => {
  expect(canChoosePath(row({ kind: 'cached', provider: 'other' }), both)).toBe(false);
  expect(
    canChoosePath(row({ kind: 'cached', provider: 'box' }), [instance('box', 'torbox', false)]),
  ).toBe(false);
});
