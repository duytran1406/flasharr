import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { expect, test } from 'vitest';
import SmartSearchResults from './SmartSearchResults.svelte';
import SmartSearchSourceTabs from './SmartSearchSourceTabs.svelte';
import SmartSearchReleaseRow from './SmartSearchReleaseRow.svelte';
import SmartSearchEpisodeGroup from './SmartSearchEpisodeGroup.svelte';
import SmartSearchSeasonGroup from './SmartSearchSeasonGroup.svelte';
import SeasonPackBatchItem from './SeasonPackBatchItem.svelte';
import QualityProfileForceGrabModal from './QualityProfileForceGrabModal.svelte';
import { adaptSearchRowToRaw, releaseSummary, resultSource, seasonReleaseView, sourceTabs, type RawSearchResult } from './resultUtils';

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
  expect(html).toContain('Source counts cover the entire search');
  expect(html).toContain('Some sources unavailable');
  expect(html).toContain('Tracker unavailable');
  expect(html).toContain('Smart Grab');
  expect(html).not.toContain('Build season plan');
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
      releases: [file],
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
    props: { season: 4, ep: { episode_number: 'PACKS' }, releases: [], expanded: true },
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

test('SeasonPackBatchItem shows debrid/torrent batch badges, coverage, size/ep, and files toggle', () => {
  const debridHtml = render(SeasonPackBatchItem, {
    props: {
      season: 1,
      totalSeasonEpisodes: 2,
      file: {
        name: 'Pursuit of Jade S01 2026 1080p WEB-DL',
        provider: 'torbox',
        result_source: 'debrid',
        cached: true,
        debrid_badge: 'TB INSTANT',
        download_ref: 'cand-tb-pack',
        size: 2 * 1024 ** 3,
        coveredEpisodes: [1, 2],
        packFiles: [
          {
            name: 'E01.mkv',
            path: 'Pursuit of Jade S01/E01.mkv',
            size_bytes: 1024 ** 3,
            season: 1,
            episodes: [1],
          },
          {
            name: 'E02.mkv',
            path: 'Pursuit of Jade S01/E02.mkv',
            size_bytes: 1024 ** 3,
            season: 1,
            episodes: [2],
          },
        ],
      },
      onGrabPack: () => {},
      onGrabFile: () => {},
      onDetails: () => {},
    },
  }).body;
  expect(debridHtml).toContain('DEBRID PACK');
  expect(debridHtml).toContain('Complete · 2/2 eps');
  expect(debridHtml).toContain('100%');
  expect(debridHtml).toContain('Files (2)');
  expect(debridHtml).toContain('Grab full pack');

  const unverifiedHtml = render(SeasonPackBatchItem, {
    props: {
      season: 1,
      totalSeasonEpisodes: 10,
      file: {
        name: 'Show.S01.1080p.WEB-DL-GRP',
        provider: 'torrent',
        result_source: 'torrent',
        seeders: 12,
        size: 10 * 1024 ** 3,
        download_ref: 'cand-tor-pack',
      },
      onGrabPack: () => {},
    },
  }).body;
  expect(unverifiedHtml).toContain('TORRENT PACK');
  expect(unverifiedHtml).toContain('Unverified contents');
  expect(unverifiedHtml).toContain('Unverified');
  expect(unverifiedHtml).toContain('12 seeders');
  expect(unverifiedHtml).toContain('Grab full pack');
});

test('single-episode season group hides packs, coverage bar, and sibling episodes', () => {
  const html = render(SmartSearchSeasonGroup, {
    props: {
      targetEpisode: 2,
      view: seasonReleaseView({
        season: 1,
        episode_count: 10,
        episode_metadata_known: true,
        packages: [
          {
            result: {
              name: 'Show.S01.COMPLETE.1080p',
              provider: 'torrent',
              download_ref: 'pack-1',
            },
            coveredEpisodes: [1, 2, 3],
          },
        ],
        episodes_grouped: [
          { episode_number: 1, name: 'Pilot', files: [file] },
          { episode_number: 2, name: 'Target Ep', files: [file] },
          { episode_number: 3, name: 'Other Ep', files: [file] },
        ],
      }, 'all', [], 'recommended', 2),
    },
  }).body;
  expect(html).toContain('Season 1 · Episode 2');
  expect(html).toContain('Target Ep');
  expect(html).not.toContain('Pilot');
  expect(html).not.toContain('Other Ep');
  expect(html).not.toContain('S01 PACKS');
  expect(html).not.toContain('episodes covered');
});

test('source tabs hide Smart Grab when onSmartGrab is undefined', () => {
  const html = render(SmartSearchSourceTabs, {
    props: {
      children: createRawSnippet(() => ({ render: () => '<p>Results</p>' })),
      results: { sources: { torrent: 1 } },
    },
  }).body;
  expect(html).not.toContain('Smart Grab');
});

test('QualityProfileForceGrabModal renders quality label, profile name, and action buttons', () => {
  const html = render(QualityProfileForceGrabModal, {
    props: {
      open: true,
      file,
      qualityRung: 'WEB-DL-720p',
      profileName: 'Standard 1080p',
      onCancel: () => {},
      onGrabOnly: () => {},
      onAddAndGrab: () => {},
    },
  }).body;
  expect(html).toContain('720p WEB-DL');
  expect(html).toContain('Standard 1080p');
  expect(html).toContain('Yes, add &amp; grab');
  expect(html).toContain('No, grab only');
});

test('one native results table retains source choices and available tag controls', () => {
  const html = render(SmartSearchResults, {
    props: { mediaType: 'movie', results: { groups: [{ files: [{ ...file, name: 'Movie.VIE.SUB.1080p' }] }] } },
  }).body;
  expect(html.match(/<table\b/g)).toHaveLength(1);
  expect(html).toMatch(/<th scope="col"[^>]*>Release<\/th>/);
  expect(html).toContain('aria-pressed="true"');
  expect(html).not.toContain('role="tab');
  for (const label of ['All', 'Debrid', 'Fshare', 'Torrent', 'VIE.SUB', 'Profile: highest score']) expect(html).toContain(label);
  expect(html).not.toContain('VIE.DUB');
});

test('smart search distinguishes HLS and direct stream rows from torrent and debrid', () => {
  expect(sourceTabs.map(([id]) => id)).toContain('stream');

  const hlsRaw = adaptSearchRowToRaw({
    id: 'c-hls',
    name: 'Movie 2026 1080p',
    coverage: { kind: 'movie' },
    quality: 1080,
    size_bytes: null,
    seeders: null,
    cache: { kind: 'unknown' },
    candidates: ['c-hls'],
    sources: ['stremio-moviebox'],
    delivery_kind: 'hls_stream',
  });
  expect(resultSource(hlsRaw)).toBe('stream');
  expect(releaseSummary(hlsRaw).health).toBe('HLS → MKV');
  const hlsHtml = render(SmartSearchReleaseRow, { props: { file: hlsRaw, onDownload() {} } }).body;
  expect(hlsHtml).toContain('HLS STREAM');

  const mp4Raw = adaptSearchRowToRaw({
    id: 'c-mp4',
    name: 'Movie 2026 1080p',
    coverage: { kind: 'movie' },
    quality: 1080,
    size_bytes: 500_000_000,
    seeders: null,
    cache: { kind: 'unknown' },
    candidates: ['c-mp4'],
    sources: ['stremio-moviebox'],
    delivery_kind: 'direct_stream',
  });
  expect(resultSource(mp4Raw)).toBe('stream');
  expect(releaseSummary(mp4Raw).health).toBe('Direct HTTP');
  const mp4Html = render(SmartSearchReleaseRow, { props: { file: mp4Raw, onDownload() {} } }).body;
  expect(mp4Html).toContain('STREAM');
});
