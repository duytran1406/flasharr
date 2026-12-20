/**
 * Pure intake detection, normalization, validation, and encoding helpers for
 * the unified Add Download modal.
 */

import type { TmdbMetadata } from '$lib/stores/downloads.svelte';

/** Maximum `.torrent` file size accepted by client & server (4 MiB). */
export const MAX_TORRENT_FILE_BYTES = 4 * 1024 * 1024;

export type IntakeKind =
  | 'magnet'
  | 'info_hash'
  | 'torrent_url'
  | 'fshare_file'
  | 'fshare_folder'
  | 'torbox'
  | 'direct_http'
  | 'invalid';

export type IntakeChipTone = 'torrent' | 'fshare' | 'torbox' | 'http' | 'danger';

export interface ParsedIntakeItem {
  /** Trimmed raw line entered by the user. */
  raw: string;
  /** Canonical URL ready for `POST /api/acquisitions`. */
  normalizedUrl: string;
  kind: IntakeKind;
  /** Human-readable validation message when `kind === 'invalid'`. */
  error?: string;
}

export interface IntakeChip {
  key: string;
  label: string;
  icon: string;
  tone: IntakeChipTone;
  count: number;
}

export interface LibraryMetadataDraft {
  enabled: boolean;
  mediaType: 'movie' | 'tv';
  title: string;
  year: string;
  season: string;
  episode: string;
}

const HEX_BTIH_RE = /^[0-9a-fA-F]{40}$/;
const BASE32_BTIH_RE = /^[A-Za-z2-7]{32}$/;
const SCHEME_PREFIX_RE = /^([a-zA-Z][a-zA-Z0-9+.-]*):/;
const MAGNET_BTIH_PARAM_RE = /(?:[?&])xt=urn:btih:([0-9a-fA-F]{40}|[A-Za-z2-7]{32})(?:[&#]|$)/i;
const MAGNET_BTMH_PARAM_RE = /(?:[?&])xt=urn:btmh:[0-9a-fA-F]+(?:[&#]|$)/i;

/**
 * Classify and normalize a single non-empty trimmed line.
 */
export function classifyIntakeLine(line: string): ParsedIntakeItem {
  const raw = line.trim();

  // 1. Bare 40-char hex or 32-char RFC-4648 base32 BitTorrent v1 InfoHash
  if (HEX_BTIH_RE.test(raw)) {
    return {
      raw,
      normalizedUrl: `magnet:?xt=urn:btih:${raw.toLowerCase()}`,
      kind: 'info_hash',
    };
  }
  if (BASE32_BTIH_RE.test(raw)) {
    return {
      raw,
      normalizedUrl: `magnet:?xt=urn:btih:${raw.toUpperCase()}`,
      kind: 'info_hash',
    };
  }

  // 2. Magnet URI (case-insensitive `magnet:`)
  if (raw.length >= 7 && raw.slice(0, 7).toLowerCase() === 'magnet:') {
    const normalizedMagnet = `magnet:${raw.slice(7)}`;
    if (
      !MAGNET_BTIH_PARAM_RE.test(normalizedMagnet) &&
      !MAGNET_BTMH_PARAM_RE.test(normalizedMagnet)
    ) {
      return {
        raw,
        normalizedUrl: normalizedMagnet,
        kind: 'invalid',
        error: 'Magnet link is missing a valid info hash (xt=urn:btih:...)',
      };
    }
    return {
      raw,
      normalizedUrl: normalizedMagnet,
      kind: 'magnet',
    };
  }

  // 3. Explicit non-http(s) URI scheme
  const schemeMatch = raw.match(SCHEME_PREFIX_RE);
  if (schemeMatch) {
    const scheme = schemeMatch[1]!.toLowerCase();
    if (scheme !== 'http' && scheme !== 'https') {
      return {
        raw,
        normalizedUrl: raw,
        kind: 'invalid',
        error: `Unsupported scheme "${scheme}:" — only magnet:, http://, and https:// links are supported`,
      };
    }
  } else {
    return {
      raw,
      normalizedUrl: raw,
      kind: 'invalid',
      error: 'Enter a magnet link, 40-char info hash, or http(s):// URL',
    };
  }

  // 4. HTTP / HTTPS URL classification
  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    return {
      raw,
      normalizedUrl: raw,
      kind: 'invalid',
      error: 'Invalid URL format',
    };
  }

  const host = parsed.hostname.toLowerCase();
  if (!host || !host.includes('.')) {
    // Allow localhost / IPv4 / IPv6 for local test or self-hosted indexers
    const isLocalOrIp =
      host === 'localhost' || /^\d{1,3}(\.\d{1,3}){3}$/.test(host) || host.startsWith('[');
    if (!isLocalOrIp) {
      return {
        raw,
        normalizedUrl: raw,
        kind: 'invalid',
        error: 'Invalid URL hostname',
      };
    }
  }

  const pathname = parsed.pathname;
  const lastSegment = pathname.split('/').pop() ?? '';
  if (lastSegment.length > '.torrent'.length && lastSegment.toLowerCase().endsWith('.torrent')) {
    return {
      raw,
      normalizedUrl: raw,
      kind: 'torrent_url',
    };
  }

  if (host === 'fshare.vn' || host.endsWith('.fshare.vn')) {
    const lowerPath = pathname.toLowerCase();
    if (lowerPath === '/folder' || lowerPath.startsWith('/folder/')) {
      return {
        raw,
        normalizedUrl: raw,
        kind: 'fshare_folder',
      };
    }
    return {
      raw,
      normalizedUrl: raw,
      kind: 'fshare_file',
    };
  }

  if (host === 'torbox.app' || host.endsWith('.torbox.app') || host.endsWith('.tb-cdn.st')) {
    return {
      raw,
      normalizedUrl: raw,
      kind: 'torbox',
    };
  }

  return {
    raw,
    normalizedUrl: raw,
    kind: 'direct_http',
  };
}

/**
 * Parse multi-line intake textarea text into deduplicated classified items.
 * Blank lines and `#` comments are ignored.
 */
export function parseIntakeLines(rawText: string): ParsedIntakeItem[] {
  if (!rawText) return [];
  const seen = new Set<string>();
  const items: ParsedIntakeItem[] = [];

  for (const line of rawText.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const item = classifyIntakeLine(trimmed);
    const dedupeKey = item.kind === 'invalid' ? `invalid:${item.raw}` : item.normalizedUrl;
    if (seen.has(dedupeKey)) continue;
    seen.add(dedupeKey);
    items.push(item);
  }

  return items;
}

/**
 * Group parsed items into live preview chips (`1 Magnet · BTIH`, `2 Fshare VIP`, etc.).
 */
export function summarizeIntakeChips(items: ParsedIntakeItem[]): IntakeChip[] {
  let magnets = 0;
  let torrentUrls = 0;
  let fshareFiles = 0;
  let fshareFolders = 0;
  let torbox = 0;
  let directHttp = 0;
  let invalid = 0;

  for (const item of items) {
    switch (item.kind) {
      case 'magnet':
      case 'info_hash':
        magnets++;
        break;
      case 'torrent_url':
        torrentUrls++;
        break;
      case 'fshare_file':
        fshareFiles++;
        break;
      case 'fshare_folder':
        fshareFolders++;
        break;
      case 'torbox':
        torbox++;
        break;
      case 'direct_http':
        directHttp++;
        break;
      case 'invalid':
        invalid++;
        break;
    }
  }

  const chips: IntakeChip[] = [];
  if (magnets > 0) {
    chips.push({
      key: 'magnet',
      label: `${magnets} ${magnets === 1 ? 'Magnet' : 'Magnets'} · BTIH`,
      icon: 'hub',
      tone: 'torrent',
      count: magnets,
    });
  }
  if (torrentUrls > 0) {
    chips.push({
      key: 'torrent_url',
      label: `${torrentUrls} .torrent ${torrentUrls === 1 ? 'URL' : 'URLs'}`,
      icon: 'description',
      tone: 'torrent',
      count: torrentUrls,
    });
  }
  if (fshareFiles > 0) {
    chips.push({
      key: 'fshare_file',
      label: `${fshareFiles} Fshare VIP`,
      icon: 'bolt',
      tone: 'fshare',
      count: fshareFiles,
    });
  }
  if (fshareFolders > 0) {
    chips.push({
      key: 'fshare_folder',
      label: `${fshareFolders} Fshare ${fshareFolders === 1 ? 'Folder' : 'Folders'}`,
      icon: 'folder',
      tone: 'fshare',
      count: fshareFolders,
    });
  }
  if (torbox > 0) {
    chips.push({
      key: 'torbox',
      label: `${torbox} TorBox Cloud`,
      icon: 'cloud_done',
      tone: 'torbox',
      count: torbox,
    });
  }
  if (directHttp > 0) {
    chips.push({
      key: 'direct_http',
      label: `${directHttp} Direct HTTP`,
      icon: 'language',
      tone: 'http',
      count: directHttp,
    });
  }
  if (invalid > 0) {
    chips.push({
      key: 'invalid',
      label: `${invalid} Invalid`,
      icon: 'error_outline',
      tone: 'danger',
      count: invalid,
    });
  }

  return chips;
}

/**
 * Returns the folder URL when the user pasted a single `fshare.vn/folder/...` link,
 * enabling a 1-click "Browse Folder Files" helper action.
 */
export function getSingleFshareFolderUrl(items: ParsedIntakeItem[]): string | null {
  if (items.length === 1 && items[0]?.kind === 'fshare_folder') {
    return items[0].normalizedUrl;
  }
  return null;
}

/**
 * Validate a `.torrent` file before staging it in the dropzone.
 * Returns an error message string when invalid, or `null` when valid.
 */
export function validateTorrentFile(file: { name: string; size: number }): string | null {
  const trimmedName = file.name.trim();
  if (!trimmedName.toLowerCase().endsWith('.torrent')) {
    return `"${trimmedName || 'file'}" is not a .torrent file`;
  }
  if (file.size <= 0) {
    return `"${trimmedName}" is empty (0 B)`;
  }
  if (file.size > MAX_TORRENT_FILE_BYTES) {
    return `"${trimmedName}" (${formatTorrentSize(file.size)}) exceeds the 4 MiB limit`;
  }
  return null;
}

const B64_ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

/**
 * Pure RFC-4648 base64 encoder for `Uint8Array` (safe for multi-MB payloads
 * without `String.fromCharCode` stack limits or Node `Buffer` dependencies).
 */
export function uint8ToBase64(bytes: Uint8Array): string {
  const len = bytes.length;
  const parts: string[] = [];
  for (let i = 0; i < len; i += 3) {
    const b0 = bytes[i]!;
    const has1 = i + 1 < len;
    const has2 = i + 2 < len;
    const b1 = has1 ? bytes[i + 1]! : 0;
    const b2 = has2 ? bytes[i + 2]! : 0;

    const c0 = B64_ALPHABET[b0 >> 2]!;
    const c1 = B64_ALPHABET[((b0 & 0x03) << 4) | (b1 >> 4)]!;
    const c2 = has1 ? B64_ALPHABET[((b1 & 0x0f) << 2) | (b2 >> 6)]! : '=';
    const c3 = has2 ? B64_ALPHABET[b2 & 0x3f]! : '=';
    parts.push(c0 + c1 + c2 + c3);
  }
  return parts.join('');
}

export function arrayBufferToBase64(buffer: ArrayBuffer): string {
  return uint8ToBase64(new Uint8Array(buffer));
}

/** Human-readable byte size for staged `.torrent` files. */
export function formatTorrentSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

/**
 * Validate and build optional `TmdbMetadata` from the collapsible Library Metadata form.
 */
export function buildLibraryMetadata(draft: LibraryMetadataDraft): {
  tmdb?: TmdbMetadata;
  error?: string;
} {
  if (!draft.enabled) return {};
  const title = draft.title.trim();
  const yearRaw = draft.year.trim();
  const seasonRaw = draft.season.trim();
  const episodeRaw = draft.episode.trim();

  // If expanded with every field empty, treat as omitted rather than blocking submission.
  if (!title && !yearRaw && !seasonRaw && !episodeRaw) {
    return {};
  }
  if (!title) {
    return { error: 'Enter a Title in Library Metadata (or collapse the section to skip).' };
  }

  let year: number | null = null;
  if (yearRaw) {
    const parsedYear = Number(yearRaw);
    if (!Number.isInteger(parsedYear) || parsedYear < 1888 || parsedYear > 2100) {
      return { error: 'Library Metadata Year must be a 4-digit year (1888–2100).' };
    }
    year = parsedYear;
  }

  if (draft.mediaType === 'movie') {
    return {
      tmdb: {
        media_type: 'movie',
        title,
        year,
      },
    };
  }

  let season: number | null = null;
  if (seasonRaw) {
    const parsedSeason = Number(seasonRaw);
    if (!Number.isInteger(parsedSeason) || parsedSeason < 1 || parsedSeason > 999) {
      return { error: 'Season number must be a positive integer (1–999).' };
    }
    season = parsedSeason;
  }

  let episode: number | null = null;
  if (episodeRaw) {
    if (season == null) {
      return { error: 'Enter a Season number when specifying an Episode.' };
    }
    const parsedEpisode = Number(episodeRaw);
    if (!Number.isInteger(parsedEpisode) || parsedEpisode < 1 || parsedEpisode > 9999) {
      return { error: 'Episode number must be a positive integer (1–9999).' };
    }
    episode = parsedEpisode;
  }

  return {
    tmdb: {
      media_type: 'tv',
      title,
      year,
      season,
      episode,
    },
  };
}

/** Generate an opaque client batch ID (<= 128 bytes, ADR 0017). */
export function createClientBatchId(): string {
  const rand = Math.random().toString(36).slice(2, 10);
  return `batch-${Date.now().toString(36)}-${rand}`;
}
