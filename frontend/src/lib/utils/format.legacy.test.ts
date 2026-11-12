/**
 * What the legacy formatters return, recorded before `format.ts` replaced them
 * (task M1-9, AUDIT R22). Each formatter is taken from its source file as it is
 * today, transpiled and run, so the table below is the real behaviour, including
 * the formatters that are private to a component. If a source file changes or a
 * formatter is removed, this test fails and the record must be updated or retired.
 */

import ts from 'typescript';
import { describe, expect, it } from 'vitest';

import arrSource from '../stores/arr.ts?raw';
import downloadsSource from '../stores/downloads.svelte.ts?raw';
import netflowSource from '../components/dashboard/NetflowStats.svelte?raw';
import fshareModalSource from '../components/fshare/FshareDetailModal.svelte?raw';
import integrationCardsSource from '../components/settings/IntegrationCards.svelte?raw';
import resultUtilsSource from '../components/smart-search/resultUtils.ts?raw';
import torboxModalSource from '../components/torbox/TorboxDetailModal.svelte?raw';
import torrentModalSource from '../components/torrents/TorrentDetailModal.svelte?raw';
import torrentFormatSource from '../components/torrents/torrentFormat.ts?raw';

type Formatter = (value: unknown) => string;

/** The source text of `function name(...) { ... }`, found by brace matching. */
function extract(source: string, name: string): string {
  const match = new RegExp(`function\\s+${name}\\s*\\(`).exec(source);
  if (!match) throw new Error(`function ${name} not found`);
  const open = source.indexOf('{', source.indexOf(')', match.index));
  let depth = 0;
  for (let i = open; i < source.length; i += 1) {
    if (source[i] === '{') depth += 1;
    if (source[i] === '}') {
      depth -= 1;
      if (depth === 0) return source.slice(match.index, i + 1);
    }
  }
  throw new Error(`function ${name} is not closed`);
}

/** Builds a callable from the legacy source of `name` and the helpers it calls. */
function load(source: string, name: string, helpers: string[] = []): Formatter {
  const code = [...helpers, name].map((fn) => extract(source, fn)).join('\n');
  const js = ts.transpileModule(code, {
    compilerOptions: { target: ts.ScriptTarget.ES2022 },
  }).outputText;
  return new Function(`${js}\nreturn ${name};`)() as Formatter;
}

const GB_1_5 = 1.5 * 1024 ** 3;
const INPUTS: unknown[] = [0, 1023, 1024, GB_1_5, undefined, -1];

function record(fn: Formatter): string[] {
  return INPUTS.map((input) => {
    try {
      return fn(input);
    } catch (error) {
      return `throws: ${(error as Error).message}`;
    }
  });
}

describe('legacy byte formatters, for 0, 1023, 1024, 1.5 GB, undefined, -1', () => {
  it('downloads store formatBytes (stores/downloads.svelte.ts)', () => {
    expect(record(load(downloadsSource, 'formatBytes'))).toMatchInlineSnapshot(`
      [
        "0 B",
        "1023.00 B",
        "1.00 KB",
        "1.50 GB",
        "0 B",
        "0 B",
      ]
    `);
  });

  it('arr store formatDiskSize (stores/arr.ts)', () => {
    expect(record(load(arrSource, 'formatDiskSize'))).toMatchInlineSnapshot(`
      [
        "0 B",
        "1023.0 B",
        "1.0 KB",
        "1.5 GB",
        "NaN undefined",
        "NaN undefined",
      ]
    `);
  });

  it('smart search formatResultSize (components/smart-search/resultUtils.ts)', () => {
    expect(record(load(resultUtilsSource, 'formatResultSize'))).toMatchInlineSnapshot(`
      [
        "0 B",
        "1023 B",
        "1 KB",
        "1.5 GB",
        "0 B",
        "NaN undefined",
      ]
    `);
  });

  it('three detail modals have private copies identical to formatResultSize', () => {
    const reference = record(load(resultUtilsSource, 'formatResultSize'));
    for (const source of [torboxModalSource, fshareModalSource, torrentModalSource]) {
      expect(record(load(source, 'formatSize'))).toEqual(reference);
    }
  });

  it('dashboard NetflowStats formatBytes (components/dashboard/NetflowStats.svelte)', () => {
    expect(record(load(netflowSource, 'formatBytes'))).toMatchInlineSnapshot(`
      [
        "0 B",
        "1023 B",
        "1 KB",
        "1.5 GB",
        "NaN undefined",
        "NaN undefined",
      ]
    `);
  });

  it('torrents formatTorrentBytes (components/torrents/torrentFormat.ts)', () => {
    expect(record(load(torrentFormatSource, 'formatTorrentBytes'))).toMatchInlineSnapshot(`
      [
        "0 B",
        "1023 B",
        "1.0 KB",
        "1.5 GB",
        "0 B",
        "0 B",
      ]
    `);
  });

  it('settings formatLibrarySize (components/settings/IntegrationCards.svelte)', () => {
    expect(record(load(integrationCardsSource, 'formatLibrarySize'))).toMatchInlineSnapshot(`
      [
        "0.0 MB",
        "0.0 MB",
        "0.0 MB",
        "1.5 GB",
        "NaN TB",
        "-0.0 MB",
      ]
    `);
  });
});

describe('legacy speed formatters, same inputs in bytes per second', () => {
  it('downloads store formatSpeed', () => {
    expect(record(load(downloadsSource, 'formatSpeed', ['formatBytes']))).toMatchInlineSnapshot(`
      [
        "0 B/s",
        "1023.00 B/s",
        "1.00 KB/s",
        "1.50 GB/s",
        "0 B/s",
        "0 B/s",
      ]
    `);
  });

  it('torrents formatTorrentSpeed', () => {
    const fn = load(torrentFormatSource, 'formatTorrentSpeed', ['formatTorrentBytes']);
    expect(record(fn)).toMatchInlineSnapshot(`
      [
        "—",
        "1023 B/s",
        "1.0 KB/s",
        "1.5 GB/s",
        "—",
        "—",
      ]
    `);
  });
});

describe('legacy duration formatters, same inputs in seconds', () => {
  it('downloads store formatETA', () => {
    expect(record(load(downloadsSource, 'formatETA'))).toMatchInlineSnapshot(`
      [
        "--",
        "17m 3s",
        "17m 4s",
        "447392h 25m",
        "--",
        "--",
      ]
    `);
  });

  it('torrents formatTorrentEta', () => {
    expect(record(load(torrentFormatSource, 'formatTorrentEta'))).toMatchInlineSnapshot(`
      [
        "—",
        "17m",
        "17m",
        "—",
        "—",
        "-1h -1m",
      ]
    `);
  });
});
