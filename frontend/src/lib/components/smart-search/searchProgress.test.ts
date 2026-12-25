import { expect, test } from 'vitest';
import type { GroupedSource } from './searchProgress';
import { searchProgressGroups, searchResultsReady } from './searchProgress';

const source = (id: string, group: string, state: GroupedSource['state']): GroupedSource => ({
  source: id,
  group,
  label: id,
  state,
  startedAt: 0,
});

test('counts source families, not addon instances; keeps a family active until its last response', () => {
  const sources = [
    source('prowlarr-instance', 'prowlarr', 'searching'),
    source('addon-one', 'stremio', 'failed'),
    source('fshare-catalog', '', 'done'),
    source('addon-two', 'stremio', 'searching'),
    source('addon-three', 'stremio', 'timed_out'),
  ];
  expect(searchProgressGroups(sources)).toMatchObject({
    total: 3,
    settled: 1,
    failed: 2,
    active: { index: 2, label: 'Stremio addons' },
  });
  sources[3].state = 'done';
  expect(searchProgressGroups(sources).active).toEqual({ index: 3, label: 'Prowlarr' });
  sources[0].state = 'timed_out';
  expect(searchProgressGroups(sources)).toMatchObject({ active: null, settled: 3, failed: 3 });
});

test('uses only participating groups; handles no sources and unknown plugin types', () => {
  expect(searchProgressGroups([])).toMatchObject({ total: 0, active: null, failed: 0 });
  expect(searchProgressGroups([source('addon', 'stremio', 'searching')])).toMatchObject({
    total: 1,
    active: { index: 1, label: 'Stremio addons' },
  });
  expect(searchProgressGroups([source('custom', 'custom-plugin', 'searching')]).active?.label).toBe(
    'custom',
  );
});

test('waits until all sources finish before switching to results', () => {
  expect(searchResultsReady(true, 'finished')).toBe(false);
  expect(searchResultsReady(false, 'running')).toBe(false);
  expect(searchResultsReady(false, 'cancelled')).toBe(false);
  expect(searchResultsReady(false, 'finished')).toBe(true);
});
