import { describe, expect, it } from 'vitest';

import {
  byteStyles,
  durationStyles,
  formatBytes,
  formatDuration,
  formatSpeed,
  speedStyles,
} from './format';

const GB_1_5 = 1.5 * 1024 ** 3;
/** The inputs recorded for the legacy formatters in `format.legacy.test.ts`. */
const INPUTS = [0, 1023, 1024, GB_1_5, undefined, -1];

describe('formatBytes', () => {
  it('uses 1024-based units with whole bytes and one decimal by default', () => {
    expect(INPUTS.map((value) => formatBytes(value))).toEqual([
      '0 B',
      '1023 B',
      '1.0 KB',
      '1.5 GB',
      '—',
      '—',
    ]);
  });

  it('never shows NaN or undefined for bad input', () => {
    for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, -5, null, undefined]) {
      expect(formatBytes(bad)).toBe('—');
    }
    expect(formatBytes(undefined, { placeholder: '?' })).toBe('?');
  });

  it('moves to the next unit when rounding reaches 1024', () => {
    expect(formatBytes(1024 * 1024 - 1)).toBe('1.0 MB');
    expect(formatBytes(1024 * 1024 - 1, { precision: 3 })).toBe('1023.999 KB');
  });

  it('stops at petabytes', () => {
    expect(formatBytes(1024 ** 6)).toBe('1024.0 PB');
  });

  it('trims zeros and honours a minimum unit', () => {
    expect(formatBytes(1024, { precision: 2, trimZeros: true })).toBe('1 KB');
    expect(formatBytes(1023, { minUnit: 'MB' })).toBe('0.0 MB');
  });
});

describe('formatSpeed', () => {
  it('appends /s and accepts numeric strings', () => {
    expect(formatSpeed(1024)).toBe('1.0 KB/s');
    expect(formatSpeed('2048')).toBe('2.0 KB/s');
    expect(formatSpeed(0)).toBe('0 B/s');
    expect(formatSpeed('abc')).toBe('—');
  });
});

describe('formatDuration', () => {
  it('shows hours and minutes, or minutes and seconds', () => {
    expect(formatDuration(3900)).toBe('1h 5m');
    expect(formatDuration(200)).toBe('3m 20s');
    expect(formatDuration(45)).toBe('45s');
    expect(formatDuration(45, { seconds: false })).toBe('<1m');
  });

  it('shows the placeholder for zero, negative, missing and infinite values', () => {
    for (const bad of [0, -1, undefined, null, Number.NaN]) {
      expect(formatDuration(bad)).toBe('—');
    }
    expect(formatDuration(8_640_000, { infiniteAt: 8_640_000 })).toBe('—');
  });
});

/**
 * The presets against the recorded legacy outputs for the same six inputs.
 * Where a value differs from the legacy one, the comment says what it was.
 */
describe('legacy presets', () => {
  const bytes = (style: keyof typeof byteStyles) =>
    INPUTS.map((value) => formatBytes(value, byteStyles[style]));

  it('downloads: same except whole bytes', () => {
    // Legacy: "1023.00 B".
    expect(bytes('downloads')).toEqual(['0 B', '1023 B', '1.00 KB', '1.50 GB', '0 B', '0 B']);
  });

  it('disk (arr store): same except whole bytes and no NaN', () => {
    // Legacy: "1023.0 B", and "NaN undefined" for undefined and -1.
    expect(bytes('disk')).toEqual(['0 B', '1023 B', '1.0 KB', '1.5 GB', '—', '—']);
  });

  it('results (search, detail modals, dashboard): same for valid sizes', () => {
    // Legacy: undefined gave "0 B" (results, modals) or "NaN undefined" (dashboard);
    // -1 gave "NaN undefined".
    expect(bytes('results')).toEqual(['0 B', '1023 B', '1 KB', '1.5 GB', '—', '—']);
  });

  it('torrents: identical', () => {
    expect(bytes('torrents')).toEqual(['0 B', '1023 B', '1.0 KB', '1.5 GB', '0 B', '0 B']);
  });

  it('library (settings): same for valid sizes', () => {
    // Legacy: "NaN TB" for undefined and "-0.0 MB" for -1.
    expect(bytes('library')).toEqual(['0.0 MB', '0.0 MB', '0.0 MB', '1.5 GB', '—', '—']);
  });

  it('speeds', () => {
    // Downloads legacy: "1023.00 B/s". Torrents: identical.
    expect(INPUTS.map((value) => formatSpeed(value, speedStyles.downloads))).toEqual([
      '0 B/s',
      '1023 B/s',
      '1.00 KB/s',
      '1.50 GB/s',
      '0 B/s',
      '0 B/s',
    ]);
    expect(INPUTS.map((value) => formatSpeed(value, speedStyles.torrents))).toEqual([
      '—',
      '1023 B/s',
      '1.0 KB/s',
      '1.5 GB/s',
      '—',
      '—',
    ]);
  });

  it('durations', () => {
    // Downloads: identical. Torrents legacy: "-1h -1m" for -1.
    expect(INPUTS.map((value) => formatDuration(value, durationStyles.downloads))).toEqual([
      '--',
      '17m 3s',
      '17m 4s',
      '447392h 25m',
      '--',
      '--',
    ]);
    expect(INPUTS.map((value) => formatDuration(value, durationStyles.torrents))).toEqual([
      '—',
      '17m',
      '17m',
      '—',
      '—',
      '—',
    ]);
  });
});
