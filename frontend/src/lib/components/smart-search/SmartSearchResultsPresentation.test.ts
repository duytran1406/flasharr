import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { expect, test } from 'vitest';
import SmartSearchSourceTabs from './SmartSearchSourceTabs.svelte';
import SmartSearchReleaseRow from './SmartSearchReleaseRow.svelte';
import SmartSearchEpisodeGroup from './SmartSearchEpisodeGroup.svelte';
import type { RawSearchResult } from './resultUtils';

const file: RawSearchResult = {
  name: 'Show.S01E01.1080p.mkv',
  provider: 'torrent',
  info_hash: 'abc',
  size: 1024 ** 3,
  seeders: 14,
  verdict: {
    accepted: false,
    total_score: 0,
    quality_rung: '1080p',
    source_tier: 'torrent',
    matched_traits: [],
    rejection_reasons: ['blocked'],
  },
};

test('source filters remain ordinary keyboard buttons; primary CTA promoted; clear cache moved out', () => {
  const html = render(SmartSearchSourceTabs, {
    props: {
      children: createRawSnippet(() => ({ render: () => '<p>Results</p>' })),
      onSmartGrab() {},
      onClearCache() {},
      results: { sources: { torrent: { state: 'failed', message: 'Tracker unavailable' } } },
    },
  }).body;
  expect(html).toContain('aria-pressed="true"');
  expect(html).not.toContain('role="tab');
  expect(html).not.toContain('tabindex="-1"');
  expect(html).toContain('Source counts cover the entire search');
  expect(html).toContain('Some sources unavailable');
  expect(html).toContain('Tracker unavailable');
  expect(html).toContain('Build season plan');
  expect(html).toContain('btn-dots');
  expect(html).not.toContain('u003-btn');
});

test('columnar release rows preserve rejection, override, provider details, and enable Grab pack', () => {
  const html = render(SmartSearchReleaseRow, { props: { file, onDownload: () => {} } }).body;
  expect(html).toContain('Force grab');
  expect(html).toContain('Details');
  expect(html).toContain('blocked');
  expect(html).toContain('14 seeders');
  expect(html).toContain('TORRENT');
  expect(html).not.toContain('>Speed<');
  expect(html).not.toContain('trait-chip');

  const readOnlyHtml = render(SmartSearchReleaseRow, { props: { file } }).body;
  expect(readOnlyHtml).not.toContain('Force grab');
  expect(readOnlyHtml).toContain('Details');

  const packHtml = render(SmartSearchReleaseRow, {
    props: {
      file: {
        name: 'Spidey.S01.COMPLETE.720p.HULU.WEB-DL',
        provider: 'torrent',
        download_ref: 'cand-pack-1',
        info_hash: 'def456',
        packageSelection: true,
      },
      onDownload: () => {},
    },
  }).body;
  expect(packHtml).toContain('Grab pack');
  expect(packHtml).toContain('PACK');
});

test('episode rows restore compact still thumbnails, canonical numbering, signals, and pack caution', () => {
  const html = render(SmartSearchEpisodeGroup, {
    props: {
      season: 4,
      ep: {
        episode_number: 7,
        name: 'Canonical episode',
        still_path: '/still.jpg',
        overview: 'Plot text',
        files: [file],
      },
    },
  }).body;
  expect(html).toContain('S04E07');
  expect(html).toContain('Canonical episode');
  expect(html).toContain('<img');
  expect(html).toContain('14 seeders');
  expect(html).not.toContain('Plot text');
  const packs = render(SmartSearchEpisodeGroup, {
    props: { season: 4, ep: { episode_number: 'PACKS' }, expanded: true },
  }).body;
  expect(packs).toContain('S04 PACK');
  expect(packs).toContain('Pack titles do not verify episode coverage');
});

test('live source statuses expose failures when result sources contain numeric counts', () => {
  for (const state of ['failed', 'timed_out'] as const) {
    const html = render(SmartSearchSourceTabs, {
      props: {
        children: createRawSnippet(() => ({ render: () => '<p>Results</p>' })),
        results: { sources: { fshare: 2, torrent: 0 } },
        sourceStatuses: [
          {
            source: 'fshare-catalog',
            label: 'Fshare catalog',
            state: 'done',
            count: 2,
            startedAt: 0,
          },
          {
            source: 'tracker-one',
            label: 'Private tracker',
            state,
            count: 0,
            message: 'Connection unavailable',
            startedAt: 0,
          },
        ],
      },
    }).body;
    expect(html).toContain('Some sources unavailable');
    expect(html).toContain('Fshare catalog');
    expect(html).toContain('2 results');
    expect(html).toContain('Private tracker');
    expect(html).toContain(state.replaceAll('_', ' '));
    expect(html).toContain('Connection unavailable');
  }
});
