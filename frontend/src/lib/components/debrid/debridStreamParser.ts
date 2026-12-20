/**
 * DebridUI-inspired pure parser for Stremio addon & Debrid stream strings
 * (Torrentio, Comet, MediaFusion, StremThru, Jackettio, Debridio, TorBox, Fshare, Torznab).
 *
 * Extracts instant-cache vs cloud-download state, Debrid provider identity,
 * clean single-line release titles, tracker/indexer provenance, seeder/size
 * telemetry, and structured video/HDR/codec/audio/Vietnamese tags.
 */

export type DebridProviderName =
  | 'TorBox'
  | 'Real-Debrid'
  | 'AllDebrid'
  | 'Premiumize'
  | 'Debrid-Link'
  | 'EasyDebrid'
  | 'Offcloud'
  | 'Debrid';

export type DebridCacheState = 'instant' | 'download' | 'unknown';

export type QualityTagCategory = 'resolution' | 'hdr' | 'video' | 'audio' | 'language';

export interface StreamQualityTag {
  label: string;
  category: QualityTagCategory;
}

export interface ParsedDebridStreamMeta {
  /** Clean single-line release/file title stripped of noisy multi-line emoji clutter. */
  cleanTitle: string;
  /** Original unmodified input string. */
  rawTitle: string;
  /** Resolved Debrid provider, or null when plain torrent / Fshare / unknown. */
  debridProvider: DebridProviderName | null;
  /** Compact badge code (e.g. 'TB+', 'RD+', 'AD+', 'TB', 'RD') when a Debrid provider is resolved. */
  debridBadgeCode: string | null;
  /** 'instant' when cached on Debrid, 'download' when uncached download-to-cloud, else 'unknown'. */
  debridCacheState: DebridCacheState;
  /** Extracted indexer/tracker name (e.g. '1337x', 'Nyaa', 'TorrentGalaxy', 'RARBG'). */
  extractedIndexer: string | null;
  /** Extracted seeder count from emoji/text metadata tokens when present. */
  extractedSeeders: number | null;
  /** Extracted size in bytes from emoji/text metadata tokens when present. */
  extractedSizeBytes: number | null;
  /** Ordered flat list of structured video/HDR/audio/Vietnamese quality tags. */
  qualityTags: string[];
  /** Structured tags with semantic categories for Cyber-Dark pill styling. */
  structuredTags: StreamQualityTag[];
}

interface ProviderRule {
  provider: Exclude<DebridProviderName, 'Debrid'>;
  shortCode: string;
  /** Matches explicit instant-cached markers such as `[RD+]`, `(TB+)`, `RD+`, `[TorBox+]`, `TB⚡`. */
  instantRe: RegExp;
  /** Matches explicit download-to-debrid markers such as `[RD download]`, `[TB download]`, `[RD cloud]`. */
  downloadRe: RegExp;
  /** Matches bare bracketed/prefixed provider tags such as `[RD]`, `(TB)` without `+`. */
  bareBracketRe: RegExp;
  /** Matches provider names in `sourceHint` or provider fields. */
  hintRe: RegExp;
}

const PROVIDER_RULES: readonly ProviderRule[] = [
  {
    provider: 'TorBox',
    shortCode: 'TB',
    instantRe:
      /(?:\[\s*(?:⚡\s*)?(?:TB|TorBox)\s*(?:\+|⚡|✅|instant|cached)\s*\]|\(\s*(?:TB|TorBox)\s*\+\s*\)|(?:^|[\s|])(?:TB|TorBox)\+(?=$|[\s|\]:·•])|(?:TB|TorBox)\s*⚡)/i,
    downloadRe:
      /\[\s*(?:⏳\s*|☁️?\s*|📥\s*)?(?:TB|TorBox)\s*(?:download|dl|cloud|uncached|⏳)\s*\]/i,
    bareBracketRe: /(?:\[\s*(?:⏳\s*)?(?:TB|TorBox)\s*\]|\(\s*(?:TB|TorBox)\s*\))/i,
    hintRe: /\b(?:torbox|tb\+)\b/i,
  },
  {
    provider: 'Real-Debrid',
    shortCode: 'RD',
    instantRe:
      /(?:\[\s*(?:⚡\s*)?(?:RD|Real[- ]?Debrid)\s*(?:\+|⚡|✅|instant|cached)\s*\]|\(\s*(?:RD|Real[- ]?Debrid)\s*\+\s*\)|(?:^|[\s|])RD\+(?=$|[\s|\]:·•])|RD\s*⚡)/i,
    downloadRe:
      /\[\s*(?:⏳\s*|☁️?\s*|📥\s*)?(?:RD|Real[- ]?Debrid)\s*(?:download|dl|cloud|uncached|⏳)\s*\]/i,
    bareBracketRe:
      /(?:\[\s*(?:⏳\s*)?(?:RD|Real[- ]?Debrid)\s*\]|\(\s*(?:RD|Real[- ]?Debrid)\s*\))/i,
    hintRe: /\b(?:real[-_ ]?debrid|rd\+)\b/i,
  },
  {
    provider: 'AllDebrid',
    shortCode: 'AD',
    instantRe:
      /(?:\[\s*(?:⚡\s*)?(?:AD|All[- ]?Debrid)\s*(?:\+|⚡|✅|instant|cached)\s*\]|\(\s*(?:AD|All[- ]?Debrid)\s*\+\s*\)|(?:^|[\s|])AD\+(?=$|[\s|\]:·•])|AD\s*⚡)/i,
    downloadRe:
      /\[\s*(?:⏳\s*|☁️?\s*|📥\s*)?(?:AD|All[- ]?Debrid)\s*(?:download|dl|cloud|uncached|⏳)\s*\]/i,
    bareBracketRe: /(?:\[\s*(?:⏳\s*)?(?:AD|All[- ]?Debrid)\s*\]|\(\s*(?:AD|All[- ]?Debrid)\s*\))/i,
    hintRe: /\b(?:all[-_ ]?debrid|ad\+)\b/i,
  },
  {
    provider: 'Premiumize',
    shortCode: 'PM',
    instantRe:
      /(?:\[\s*(?:⚡\s*)?(?:PM|Premiumize)\s*(?:\+|⚡|✅|instant|cached)\s*\]|\(\s*(?:PM|Premiumize)\s*\+\s*\)|(?:^|[\s|])PM\+(?=$|[\s|\]:·•])|PM\s*⚡)/i,
    downloadRe:
      /\[\s*(?:⏳\s*|☁️?\s*|📥\s*)?(?:PM|Premiumize)\s*(?:download|dl|cloud|uncached|⏳)\s*\]/i,
    bareBracketRe: /(?:\[\s*(?:⏳\s*)?(?:PM|Premiumize)\s*\]|\(\s*(?:PM|Premiumize)\s*\))/i,
    hintRe: /\b(?:premiumize|pm\+)\b/i,
  },
  {
    provider: 'Debrid-Link',
    shortCode: 'DL',
    instantRe:
      /(?:\[\s*(?:⚡\s*)?(?:DL|Debrid[- ]?Link)\s*(?:\+|⚡|✅|instant|cached)\s*\]|\(\s*(?:DL|Debrid[- ]?Link)\s*\+\s*\)|(?:^|[\s|])DL\+(?=$|[\s|\]:·•])|(?<![A-Za-z-])DL\s*⚡)/i,
    downloadRe:
      /\[\s*(?:⏳\s*|☁️?\s*|📥\s*)?(?:DL|Debrid[- ]?Link)\s*(?:download|cloud|uncached|⏳)\s*\]/i,
    bareBracketRe: /(?:\[\s*(?:⏳\s*)?(?:DL|Debrid[- ]?Link)\s*\]|\(\s*Debrid[- ]?Link\s*\))/i,
    hintRe: /\b(?:debrid[-_ ]?link|dl\+)\b/i,
  },
  {
    provider: 'EasyDebrid',
    shortCode: 'ED',
    instantRe:
      /(?:\[\s*(?:⚡\s*)?(?:ED|Easy[- ]?Debrid)\s*(?:\+|⚡|✅|instant|cached)\s*\]|\(\s*(?:ED|Easy[- ]?Debrid)\s*\+\s*\)|(?:^|[\s|])ED\+(?=$|[\s|\]:·•])|ED\s*⚡)/i,
    downloadRe:
      /\[\s*(?:⏳\s*|☁️?\s*|📥\s*)?(?:ED|Easy[- ]?Debrid)\s*(?:download|dl|cloud|uncached|⏳)\s*\]/i,
    bareBracketRe:
      /(?:\[\s*(?:⏳\s*)?(?:ED|Easy[- ]?Debrid)\s*\]|\(\s*(?:ED|Easy[- ]?Debrid)\s*\))/i,
    hintRe: /\b(?:easy[-_ ]?debrid|ed\+)\b/i,
  },
  {
    provider: 'Offcloud',
    shortCode: 'OC',
    instantRe:
      /(?:\[\s*(?:⚡\s*)?(?:OC|Offcloud)\s*(?:\+|⚡|✅|instant|cached)\s*\]|\(\s*(?:OC|Offcloud)\s*\+\s*\)|(?:^|[\s|])OC\+(?=$|[\s|\]:·•])|OC\s*⚡)/i,
    downloadRe:
      /\[\s*(?:⏳\s*|☁️?\s*|📥\s*)?(?:OC|Offcloud)\s*(?:download|dl|cloud|uncached|⏳)\s*\]/i,
    bareBracketRe: /(?:\[\s*(?:⏳\s*)?(?:OC|Offcloud)\s*\]|\(\s*(?:OC|Offcloud)\s*\))/i,
    hintRe: /\b(?:offcloud|oc\+)\b/i,
  },
];

const SHORT_CODE_BY_PROVIDER: Record<DebridProviderName, string> = {
  TorBox: 'TB',
  'Real-Debrid': 'RD',
  AllDebrid: 'AD',
  Premiumize: 'PM',
  'Debrid-Link': 'DL',
  EasyDebrid: 'ED',
  Offcloud: 'OC',
  Debrid: 'DEBRID',
};

const GENERIC_INSTANT_RE = /(?:⚡\+?|✅|\[\s*(?:⚡\s*)?(?:instant|cached)\s*\])/i;
const GENERIC_UNCACHED_RE =
  /(?:⏳|\[\s*(?:uncached|download\s+to\s+debrid|cloud\s+download)\s*\])/i;
const GENERIC_DEBRID_HINT_RE = /\b(?:stremthru|debridio|cached_debrid|debrid)\b/i;

/** Normalize a raw provider slug/label (e.g. `'torbox'`, `'rd'`, `'real_debrid'`) to a display name. */
export function normalizeDebridProviderName(input?: string | null): DebridProviderName | null {
  if (!input) return null;
  const trimmed = input.trim();
  if (!trimmed) return null;
  const lower = trimmed.toLowerCase();

  if (lower === 'tb' || lower === 'tb+' || lower.includes('torbox')) return 'TorBox';
  if (lower === 'rd' || lower === 'rd+' || /real[-_ ]?debrid/.test(lower)) return 'Real-Debrid';
  if (lower === 'ad' || lower === 'ad+' || /all[-_ ]?debrid/.test(lower)) return 'AllDebrid';
  if (lower === 'pm' || lower === 'pm+' || lower.includes('premiumize')) return 'Premiumize';
  if (lower === 'dl' || lower === 'dl+' || /debrid[-_ ]?link/.test(lower)) return 'Debrid-Link';
  if (lower === 'ed' || lower === 'ed+' || /easy[-_ ]?debrid/.test(lower)) return 'EasyDebrid';
  if (lower === 'oc' || lower === 'oc+' || lower.includes('offcloud')) return 'Offcloud';

  for (const rule of PROVIDER_RULES) {
    if (rule.hintRe.test(trimmed)) return rule.provider;
  }
  if (GENERIC_DEBRID_HINT_RE.test(trimmed)) return 'Debrid';
  return null;
}

/** Format a compact Debrid badge code (e.g. `'TB+'`, `'RD+'`, `'TB'`) for a provider and cache state. */
export function formatDebridBadgeCode(
  provider: DebridProviderName | null,
  cacheState: DebridCacheState,
): string | null {
  if (!provider) return null;
  const base = SHORT_CODE_BY_PROVIDER[provider];
  return cacheState === 'instant' ? `${base}+` : base;
}

/** Return true if a string looks like an opaque 32-char hex plugin UUID. */
export function isOpaquePluginUuid(value?: string | null): boolean {
  if (!value) return false;
  return /^[0-9a-f]{32}$/i.test(value.trim());
}

function detectProviderAndCache(
  rawTitle: string,
  sourceHint?: string,
): { debridProvider: DebridProviderName | null; debridCacheState: DebridCacheState } {
  const hintProvider = normalizeDebridProviderName(sourceHint);

  for (const rule of PROVIDER_RULES) {
    if (rule.instantRe.test(rawTitle)) {
      return { debridProvider: rule.provider, debridCacheState: 'instant' };
    }
    if (rule.downloadRe.test(rawTitle)) {
      return { debridProvider: rule.provider, debridCacheState: 'download' };
    }
    if (rule.bareBracketRe.test(rawTitle)) {
      if (GENERIC_INSTANT_RE.test(rawTitle) && !GENERIC_UNCACHED_RE.test(rawTitle)) {
        return { debridProvider: rule.provider, debridCacheState: 'instant' };
      }
      return { debridProvider: rule.provider, debridCacheState: 'download' };
    }
  }

  const hasInstantToken = GENERIC_INSTANT_RE.test(rawTitle);
  const hasUncachedToken = GENERIC_UNCACHED_RE.test(rawTitle);

  if (hasInstantToken && !hasUncachedToken) {
    return {
      debridProvider: hintProvider ?? 'Debrid',
      debridCacheState: 'instant',
    };
  }

  if (hasUncachedToken) {
    return {
      debridProvider: hintProvider ?? 'Debrid',
      debridCacheState: 'download',
    };
  }

  if (hintProvider) {
    const lowerHint = (sourceHint ?? '').toLowerCase();
    if (lowerHint.includes('cached_debrid') || lowerHint.includes('instant')) {
      return { debridProvider: hintProvider, debridCacheState: 'instant' };
    }
    return { debridProvider: hintProvider, debridCacheState: 'unknown' };
  }

  return { debridProvider: null, debridCacheState: 'unknown' };
}

function extractSeeders(rawTitle: string): number | null {
  const emojiMatch = rawTitle.match(/(?:👤|👥|🌱)\s*(\d[\d,]*)/u);
  if (emojiMatch?.[1]) {
    const parsed = Number(emojiMatch[1].replaceAll(',', ''));
    return Number.isFinite(parsed) ? parsed : null;
  }
  const labeledMatch = rawTitle.match(/\bSeeds?:\s*(\d[\d,]*)\b/i);
  if (labeledMatch?.[1]) {
    const parsed = Number(labeledMatch[1].replaceAll(',', ''));
    return Number.isFinite(parsed) ? parsed : null;
  }
  return null;
}

function extractSizeBytes(rawTitle: string): number | null {
  const sizeMatch = rawTitle.match(
    /(?:💾|📦|💿)\s*(\d+(?:\.\d+)?)\s*(TiB|TB|GiB|GB|MiB|MB|KiB|KB)\b/iu,
  );
  if (!sizeMatch?.[1] || !sizeMatch?.[2]) return null;
  const amount = Number.parseFloat(sizeMatch[1]);
  if (!Number.isFinite(amount) || amount <= 0) return null;
  const unit = sizeMatch[2].toUpperCase();
  const power =
    unit === 'TIB' || unit === 'TB'
      ? 4
      : unit === 'GIB' || unit === 'GB'
        ? 3
        : unit === 'MIB' || unit === 'MB'
          ? 2
          : 1;
  return Math.round(amount * 1024 ** power);
}

const KNOWN_ADDON_NAMES_RE =
  /^(?:torrentio|comet|mediafusion|stremthru|jackettio|debridio|knightcrawler|annatar|orion|elfhosted|stremio)$/i;

function extractIndexer(rawTitle: string): string | null {
  // Match gear / link / antenna / magnifier tokens used by Torrentio, Comet, MediaFusion, StremThru, Jackettio
  const regex =
    /(?:⚙️|⚙|🔗|📡|🔎|🏷️|🏷)\s*([^\n\r👤👥🌱💾📦💿🇬🇧🇺🇸🇻🇳🇯🇵🇰🇷🇨🇳🇫🇷🇩🇪🇪🇸🇮🇹🇷🇺🔊💬⚡⏳✅☁️📥|•·]+)/gu;

  for (const match of rawTitle.matchAll(regex)) {
    const candidate = (match[1] ?? '')
      .replace(/\ufe0f/g, '')
      .replace(/^[\s:[\]()-]+|[\s:[\]().,/-]+$/g, '')
      .trim();
    if (!candidate || candidate.length > 48) continue;
    if (KNOWN_ADDON_NAMES_RE.test(candidate)) continue;
    if (/^\d+(?:\.\d+)?\s*(?:GB|GiB|MB|MiB|TB|TiB)$/i.test(candidate)) continue;
    return candidate;
  }
  return null;
}

const LEADING_DEBRID_PREFIX_RE =
  /^(?:\s*(?:\[\s*(?:⚡\s*|⏳\s*|☁️?\s*|📥\s*)?(?:TB|TorBox|RD|Real[- ]?Debrid|AD|All[- ]?Debrid|PM|Premiumize|DL|Debrid[- ]?Link|ED|Easy[- ]?Debrid|OC|Offcloud|Instant|Cached|Uncached|Debrid)(?:\s*(?:\+|⚡|✅|⏳|download|dl|cloud|instant|cached|uncached))?\s*\]|\(\s*(?:TB|TorBox|RD|Real[- ]?Debrid|AD|All[- ]?Debrid|PM|Premiumize|DL|Debrid[- ]?Link|ED|Easy[- ]?Debrid|OC|Offcloud)\+?\s*\)|(?:TB|TorBox|RD|AD|PM|DL|ED|OC)\+(?=[\s|:·•-])|⚡\+?|⏳|✅|☁️|📥|📄|📁|🎬|🎞️)+\s*[:|·•-]?\s*)+/iu;

const PURE_METADATA_LINE_RE =
  /^(?:👤|👥|🌱|💾|📦|💿|⚙️|⚙|🔗|📡|🔎|🏷️|🏷|🔊|💬|🌐|(?:[\u{1F1E6}-\u{1F1FF}]{2}[\s/|·•,]*)+)+/u;

const ADDON_BANNER_LINE_RE =
  /^(?:torrentio|comet|mediafusion|stremthru|jackettio|debridio|knightcrawler|annatar|orion|torbox(?:\s+stremio)?)(?:\s*[|\-·•]\s*\S+)*(?:\s+(?:4k|2160p|1440p|1080p|720p|480p|uhd|hdr|dv|cam|scr|unknown))?$/i;

const INLINE_ADDON_BANNER_PREFIX_RE =
  /^(?:torrentio|comet|mediafusion|stremthru|jackettio|debridio|knightcrawler|annatar|orion)(?:\s+(?:elfhosted|4k|2160p|1440p|1080p|720p|480p|uhd|hdr|dv))*\s*(?:\||·|•|—)\s*(?=\S)/i;

const INLINE_EMOJI_TAIL_RE = /\s*(?:[|·•-]\s*)?(?:👤|👥|🌱|💾|📦|💿|⚙️|⚙|🔗|📡|🔎)\s.*$/u;

function scoreReleaseLine(line: string): number {
  let score = 0;
  if (/\.(?:mkv|mp4|avi|mov|webm|m4v|ts|iso)$/i.test(line)) score += 50;
  if ((line.match(/\./g) ?? []).length >= 3) score += 25;
  if (/\b(?:19|20)\d{2}\b/.test(line)) score += 12;
  if (/\bS\d{1,2}(?:E\d{1,3})?\b/i.test(line)) score += 15;
  if (/\b(?:2160p|1080p|720p|480p|BluRay|WEB-?DL|WEBRip|REMUX|HEVC|x265|x264|AV1)\b/i.test(line)) {
    score += 15;
  }
  if (ADDON_BANNER_LINE_RE.test(line)) score -= 60;
  score += Math.min(line.length, 80) * 0.1;
  return score;
}

function cleanStreamLine(line: string): string {
  return line
    .replace(/\ufe0f/g, '')
    .replace(LEADING_DEBRID_PREFIX_RE, '')
    .replace(INLINE_ADDON_BANNER_PREFIX_RE, '')
    .replace(LEADING_DEBRID_PREFIX_RE, '')
    .replace(INLINE_EMOJI_TAIL_RE, '')
    .replace(/(?:\s+(?:[\u{1F1E6}-\u{1F1FF}]{2})(?:\s*[/|]\s*[\u{1F1E6}-\u{1F1FF}]{2})*)+$/u, '')
    .replace(/\s{2,}/g, ' ')
    .trim();
}

function extractCleanTitle(rawTitle: string): string {
  const rawLines = rawTitle
    .split(/[\r\n]+/)
    .map((l) => l.trim())
    .filter(Boolean);

  if (rawLines.length === 0) return '';

  const candidateLines: string[] = [];
  for (const rawLine of rawLines) {
    if (PURE_METADATA_LINE_RE.test(rawLine)) continue;
    const cleaned = cleanStreamLine(rawLine);
    if (!cleaned) continue;
    if (PURE_METADATA_LINE_RE.test(cleaned)) continue;
    candidateLines.push(cleaned);
  }

  if (candidateLines.length === 0) {
    return cleanStreamLine(rawLines[0]) || rawLines[0];
  }

  if (candidateLines.length === 1) {
    return candidateLines[0];
  }

  let bestLine = candidateLines[0];
  let bestScore = scoreReleaseLine(bestLine);
  for (let i = 1; i < candidateLines.length; i += 1) {
    const score = scoreReleaseLine(candidateLines[i]);
    if (score > bestScore) {
      bestScore = score;
      bestLine = candidateLines[i];
    }
  }
  return bestLine;
}

function extractStructuredTags(rawTitle: string): StreamQualityTag[] {
  const tags: StreamQualityTag[] = [];
  const seen = new Set<string>();
  const push = (label: string, category: QualityTagCategory) => {
    if (!seen.has(label)) {
      seen.add(label);
      tags.push({ label, category });
    }
  };

  // 1. Resolution (highest match wins)
  if (/\b(?:2160p|4k|uhd)\b/i.test(rawTitle)) {
    push('4K', 'resolution');
  } else if (/\b(?:1440p|2k)\b/i.test(rawTitle)) {
    push('1440p', 'resolution');
  } else if (/\b(?:1080p|1080i|fhd)\b/i.test(rawTitle)) {
    push('1080p', 'resolution');
  } else if (/\b720p\b/i.test(rawTitle)) {
    push('720p', 'resolution');
  } else if (/\b(?:480p|576p)\b/i.test(rawTitle)) {
    push('480p', 'resolution');
  }

  // 2. HDR / Dynamic Range
  if (/(?:^|[\s.[\](|_-])(?:dv|dovi|dolby[. ]?vision)(?=$|[\s.[\])|_-])/i.test(rawTitle)) {
    push('DV', 'hdr');
  }
  if (/(?:^|[\s.[\](|_-])hdr10(?:\+|plus)(?=$|[\s.[\])|_-])/i.test(rawTitle)) {
    push('HDR10+', 'hdr');
  } else if (/(?:^|[\s.[\](|_-])hdr(?:10)?(?=$|[\s.[\])|_-])/i.test(rawTitle)) {
    push('HDR', 'hdr');
  }
  if (/\bimax\b/i.test(rawTitle)) {
    push('IMAX', 'hdr');
  }

  // 3. Video Source & Codec
  if (/\bremux\b/i.test(rawTitle)) {
    push('REMUX', 'video');
  } else if (/\b(?:blu-?ray|bdrip|brrip)\b/i.test(rawTitle)) {
    push('BluRay', 'video');
  } else if (/\bweb-?dl\b/i.test(rawTitle)) {
    push('WEB-DL', 'video');
  } else if (/\bweb-?rip\b/i.test(rawTitle)) {
    push('WEBRip', 'video');
  }

  if (/\b(?:hevc|x265|h\.?265)\b/i.test(rawTitle)) {
    push('HEVC', 'video');
  } else if (/\bav1\b/i.test(rawTitle)) {
    push('AV1', 'video');
  }

  // 4. Audio
  if (/\batmos\b/i.test(rawTitle)) {
    push('Atmos', 'audio');
  }
  if (/\btrue-?hd\b/i.test(rawTitle)) {
    push('TrueHD', 'audio');
  }
  if (/(?:^|[\s.[\](|_-])dts(?:-?hd|:x|-x)(?=$|[\s.[\])|_-])/i.test(rawTitle)) {
    push('DTS-HD', 'audio');
  } else if (/(?:^|[\s.[\](|_-])(?:ddp|dd\+|e-?ac-?3)(?:\d|\b)/i.test(rawTitle)) {
    push('DDP', 'audio');
  }

  // 5. Vietnamese & Multi-Language Traits
  const hasVietDub =
    /(?:viet[. _-]?dub|thuyết\s*minh|thuyet[. _-]?minh|lồng\s*tiếng|long[. _-]?tieng)/iu.test(
      rawTitle,
    ) ||
    /(?:^|[\s.[\](|_-])vie(?=$|[\s.[\])|_-])/i.test(rawTitle) ||
    /(?:[[(._ -])(?:tm|lt)(?:[\])._ -]|$)/i.test(rawTitle);

  const hasVietSub =
    /(?:viet[. _-]?sub|phụ\s*đề|phu[. _-]?de)/iu.test(rawTitle) ||
    /(?:^|[.[\](_-])sub(?=$|[.[\])_-])/i.test(rawTitle);

  if (hasVietDub) {
    push('VietDub', 'language');
  }
  if (hasVietSub) {
    push('VietSub', 'language');
  }
  if (!hasVietDub && !hasVietSub && rawTitle.includes('🇻🇳')) {
    push('VIE', 'language');
  }
  if (/\b(?:multi|dual[. _-]?audio)\b/i.test(rawTitle)) {
    push('MULTI', 'language');
  }

  return tags;
}

/**
 * Parse Stremio addon / Debrid stream metadata from a raw stream title or release string.
 */
export function parseDebridStreamMeta(
  rawTitle: string,
  sourceHint?: string,
): ParsedDebridStreamMeta {
  const safeRaw = typeof rawTitle === 'string' ? rawTitle : '';
  const { debridProvider, debridCacheState } = detectProviderAndCache(safeRaw, sourceHint);
  const debridBadgeCode = formatDebridBadgeCode(debridProvider, debridCacheState);
  const cleanTitle = extractCleanTitle(safeRaw);
  const extractedIndexer = extractIndexer(safeRaw);
  const extractedSeeders = extractSeeders(safeRaw);
  const extractedSizeBytes = extractSizeBytes(safeRaw);
  const structuredTags = extractStructuredTags(safeRaw);
  const qualityTags = structuredTags.map((t) => t.label);

  return {
    cleanTitle,
    rawTitle: safeRaw,
    debridProvider,
    debridBadgeCode,
    debridCacheState,
    extractedIndexer,
    extractedSeeders,
    extractedSizeBytes,
    qualityTags,
    structuredTags,
  };
}
