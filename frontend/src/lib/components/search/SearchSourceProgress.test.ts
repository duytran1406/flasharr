import { render } from 'svelte/server';
import { expect, test } from 'vitest';
import type { SourceRow } from '$lib/stores/search.reducer';
import SmartSearchProgress from './SearchSourceProgress.svelte';

test('search progress reports real source responses, failures and zero results', () => {
  const sources: SourceRow[] = [
    { source: 'one', label: 'Index one', state: 'done', count: 0, startedAt: 0 },
    { source: 'two', label: 'Index two', state: 'failed', startedAt: 0 },
    { source: 'three', label: 'Index three', state: 'timed_out', startedAt: 0 },
    { source: 'four', label: 'Index four', state: 'searching', startedAt: 0 },
  ];
  const html = render(SmartSearchProgress, { props: { sources, onCancel() {} } }).body;
  expect(html).toMatch(/aria-valuemax="4" aria-valuenow="3"/);
  for (const text of [
    'Scanning sources',
    'Unavailable',
    'Timed out',
    'Searching',
    '0 releases',
    'Cancel search',
  ]) {
    expect(html).toContain(text);
  }
  const connecting = render(SmartSearchProgress).body;
  expect(connecting).toContain('Connecting to sources');
  expect(connecting).not.toContain('aria-valuenow=');
  const compact = render(SmartSearchProgress, { props: { sources, compact: true } }).body;
  expect(compact).not.toContain('Cancel search');
  expect(compact).not.toContain('Results appear as each source responds.');
  expect(compact).toContain('Index four');
});
