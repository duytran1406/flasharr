import { render } from 'svelte/server';
import { expect, test } from 'vitest';
import SmartSearchOrbit from './SmartSearchOrbit.svelte';
import orbit from './SmartSearchOrbit.svelte?raw';
import { globePoints } from './globeGeometry';
import type { GroupedSource } from './searchProgress';

const sources: GroupedSource[] = [
  { source: 'fshare-catalog', label: 'Fshare', state: 'done', count: 3, startedAt: 0 },
  { source: 'one', group: 'stremio', label: 'Private addon one', state: 'failed', startedAt: 0 },
  { source: 'two', group: 'stremio', label: 'Private addon two', state: 'searching', startedAt: 0 },
  { source: 'three', group: 'prowlarr', label: 'Index three', state: 'searching', startedAt: 0 },
];

test('orbit shows one active family, a decorative canvas and accessible real progress without a source list', () => {
  const html = render(SmartSearchOrbit, { props: { sources, onCancel() {} } }).body;
  expect(html).toContain('(2/3) Stremio addons');
  expect(html).not.toContain('Private addon');
  expect(html).not.toContain('Index three');
  expect(html).not.toContain('source-list');
  expect(html).toContain('aria-live="polite"');
  expect(html).toContain('Cancel search');
  expect(html).not.toContain('Show results so far');
  expect(html).toContain('<canvas');
  expect(html).toContain('static-orbit');
  expect(html).toContain('data-search-cancel');
  expect(html).not.toContain('u080-p');
});

test('connecting, finalizing and partial-failure completion show live result counts cleanly', () => {
  expect(render(SmartSearchOrbit).body).toContain('Connecting to sources');
  expect(render(SmartSearchOrbit, { props: { sources, resultCount: 79 } }).body).toContain(
    '79 results found',
  );
  expect(render(SmartSearchOrbit, { props: { sources, resultCount: 1 } }).body).toContain(
    '1 result found',
  );
  const terminal = sources.map((source) => ({ ...source, state: 'timed_out' as const }));
  const finishing = render(SmartSearchOrbit, { props: { sources: terminal, resultCount: 0 } }).body;
  expect(finishing).toContain('Finishing search');
  expect(finishing).toContain('0 results found');
  expect(finishing).not.toContain('source groups checked');
  const html = render(SmartSearchOrbit, {
    props: { sources: terminal, resultCount: 0, done: true },
  }).body;
  expect(html).toContain('is-done');
  expect(html).toContain('Search complete');
  expect(html).toContain('No results found');
  expect(html).toContain('4 unavailable');
  expect(html).not.toContain('source groups checked');
  expect(html).not.toContain('Cancel search');
});

test('orbit animation loops continuously without an artificial 5-second cutoff', () => {
  expect(orbit).not.toContain('elapsed >= 5');
  expect(orbit).not.toContain('elapsed < 5');
});

test('searching uses the ordered Braille cycle instead of ellipsis; completion removes it', () => {
  const html = render(SmartSearchOrbit, { props: { sources } }).body;
  const frames = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
  let previous = -1;
  for (const frame of frames) {
    const position = html.indexOf(frame, previous + 1);
    expect(position).toBeGreaterThan(previous);
    previous = position;
  }
  expect(html).toContain('braille');
  expect(html).not.toContain('u080-dots');
  expect(render(SmartSearchOrbit, { props: { sources, done: true } }).body).not.toContain('⠋');
});

test('status heading uses one color so Braille and title do not clash', () => {
  expect(orbit).toMatch(/h3 \{[^}]*color: var\(--cui-primary\)/);
  expect(orbit).toMatch(/\.braille \{[^}]*color: inherit/);
});

test('the dotted globe reuses the original land sample on a unit sphere', () => {
  const points = globePoints();
  expect(globePoints()).toBe(points);
  expect(points.length).toBeGreaterThan(1500);
  expect(points.length).toBeLessThan(3200);
  expect(points.every(([x, y, z]) => Math.abs(Math.hypot(x, y, z) - 1) < 1e-10)).toBe(true);
});
