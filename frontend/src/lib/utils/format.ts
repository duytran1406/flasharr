/**
 * One set of formatters for sizes, speeds and durations (task M1-9, AUDIT R22).
 *
 * The app had six byte formatters, two speed formatters and two duration
 * formatters that disagreed (recorded in `format.legacy.test.ts`). Their
 * differences survive as named presets (`byteStyles`, `durationStyles`) so each
 * screen can keep its look when it moves here. Shared rules:
 * - Sizes use 1024-based units; whole bytes never show decimals.
 * - A missing, non-finite or negative value shows a placeholder, never "NaN".
 * - A value that rounds up to 1024 of a unit moves to the next unit.
 */

export type ByteUnit = 'B' | 'KB' | 'MB' | 'GB' | 'TB' | 'PB';

const UNITS: ByteUnit[] = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];

export interface BytesOptions {
  /** Decimals for KB and above. Default 1. */
  precision?: number;
  /** Drop trailing zeros: "1 KB", "1.5 GB". Default false. */
  trimZeros?: boolean;
  /** The smallest unit shown. Default "B". */
  minUnit?: ByteUnit;
  /** Shown for a missing, non-finite or negative value. Default "—". */
  placeholder?: string;
}

export interface SpeedOptions extends BytesOptions {
  /** Shown for a speed of exactly 0. Default: the size of 0 followed by "/s". */
  idle?: string;
}

export interface DurationOptions {
  /** Show seconds below one hour ("3m 20s"). Default true. */
  seconds?: boolean;
  /** Values at or above this many seconds mean "unknown" (qBittorrent uses 8640000). */
  infiniteAt?: number;
  /** Shown for a missing, zero, negative or infinite value. Default "—". */
  placeholder?: string;
}

/**
 * The legacy byte formats, by the screen that used them. Valid sizes format as
 * before except where noted; invalid ones now show the placeholder.
 */
export const byteStyles = {
  /** Downloads list: two fixed decimals ("1.50 GB"). Was also "1023.00 B". */
  downloads: { precision: 2, placeholder: '0 B' },
  /** Library disk sizes: one decimal ("1.5 GB"). Was also "1023.0 B". */
  disk: { precision: 1 },
  /** Search results, detail modals, dashboard: up to two decimals, trimmed ("1.5 GB", "1 KB"). */
  results: { precision: 2, trimZeros: true },
  /** Torrents page: one decimal, "0 B" when unknown. */
  torrents: { precision: 1, placeholder: '0 B' },
  /** Settings library size: megabytes at least ("0.0 MB"). */
  library: { precision: 1, minUnit: 'MB' },
} satisfies Record<string, BytesOptions>;

/** The legacy speed formats. */
export const speedStyles = {
  /** Downloads list: "1.50 GB/s"; "0 B/s" when idle or unknown. */
  downloads: { precision: 2, placeholder: '0 B/s' },
  /** Torrents page: "1.5 GB/s"; "—" when idle or unknown. */
  torrents: { precision: 1, idle: '—' },
} satisfies Record<string, SpeedOptions>;

/** The legacy duration formats. */
export const durationStyles = {
  /** Downloads list: "1h 5m", "3m 20s", "45s"; "--" when unknown. */
  downloads: { placeholder: '--' },
  /** Torrents page: "1h 5m", "12m"; qBittorrent's 8640000 means unknown. */
  torrents: { seconds: false, infiniteAt: 8_640_000 },
} satisfies Record<string, DurationOptions>;

function isUsable(value: number | null | undefined): value is number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0;
}

function unitIndex(bytes: number, minIndex: number): number {
  const natural = bytes > 0 ? Math.floor(Math.log(bytes) / Math.log(1024)) : 0;
  return Math.min(Math.max(natural, minIndex), UNITS.length - 1);
}

function render(value: number, decimals: number, trimZeros: boolean): string {
  const fixed = value.toFixed(decimals);
  return trimZeros ? String(Number(fixed)) : fixed;
}

/** A size in bytes, for example "1.5 GB". */
export function formatBytes(bytes: number | null | undefined, options: BytesOptions = {}): string {
  const { precision = 1, trimZeros = false, minUnit = 'B', placeholder = '—' } = options;
  if (!isUsable(bytes)) return placeholder;
  let index = unitIndex(bytes, UNITS.indexOf(minUnit));
  let value = bytes / 1024 ** index;
  const decimals = index === 0 ? 0 : precision;
  if (Number(value.toFixed(decimals)) >= 1024 && index < UNITS.length - 1) {
    index += 1;
    value = bytes / 1024 ** index;
  }
  const shownDecimals = index === 0 ? 0 : precision;
  return `${render(value, shownDecimals, trimZeros)} ${UNITS[index]}`;
}

/** A transfer speed in bytes per second, for example "1.5 MB/s". */
export function formatSpeed(
  bytesPerSecond: number | string | null | undefined,
  options: SpeedOptions = {},
): string {
  const value = typeof bytesPerSecond === 'string' ? Number(bytesPerSecond) : bytesPerSecond;
  if (!isUsable(value)) return options.placeholder ?? '—';
  if (value === 0 && options.idle !== undefined) return options.idle;
  return `${formatBytes(value, options)}/s`;
}

/** A duration in seconds, for example "1h 5m" or "3m 20s". */
export function formatDuration(
  seconds: number | null | undefined,
  options: DurationOptions = {},
): string {
  const { seconds: showSeconds = true, infiniteAt, placeholder = '—' } = options;
  if (!isUsable(seconds) || seconds === 0) return placeholder;
  if (infiniteAt !== undefined && seconds >= infiniteAt) return placeholder;
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const secs = Math.floor(seconds % 60);
  if (hours > 0) return `${hours}h ${minutes}m`;
  if (!showSeconds) return minutes > 0 ? `${minutes}m` : '<1m';
  if (minutes > 0) return `${minutes}m ${secs}s`;
  return `${secs}s`;
}
