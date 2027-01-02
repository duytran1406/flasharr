/**
 * Explainable Release Verdict & Delivery Speed-Tier Helpers (Track C — ADR 0020).
 *
 * Translates backend `ReleaseVerdictDto` + `RawSearchResult` telemetry into
 * plain-English Arr / TRaSH badges, delivery-speed indicators, custom-format
 * point breakdowns, and human-readable rejection explanations.
 */

import type { ReleaseVerdictDto } from '$lib/api/generated/ReleaseVerdictDto';
import {
  formatDebridBadgeCode,
  normalizeDebridProviderName,
  parseDebridStreamMeta,
} from '$lib/components/debrid/debridStreamParser';
import { resultSource, type RawSearchResult } from './resultUtils';

export type DeliveryTierTone = 'gold' | 'mint' | 'cyan' | 'purple' | 'warn';
export type DeliveryTierKind = 'fshare-vip' | 'instant-debrid' | 'direct-http' | 'torrent';

export interface DeliveryTierInfo {
  tier: DeliveryTierKind;
  badge: string;
  shortLabel: string;
  hint: string;
  tone: DeliveryTierTone;
  isInstant: boolean;
  lowSeeders: boolean;
  providerBadge: string | null;
}

export type VerdictKind = 'recommended' | 'upgrade' | 'eligible' | 'rejected';

export interface ExplainedTrait {
  label: string;
  rawLabel: string;
  points: number;
  formattedPoints: string;
}

export interface VerdictSummary {
  kind: VerdictKind;
  label: 'Recommended' | 'Quality Upgrade' | 'Matches Profile' | 'Rejected';
  pillText: string;
  scoreText: string;
  totalScore: number;
  qualityLabel: string | null;
  primaryReason: string;
  positives: ExplainedTrait[];
  negatives: ExplainedTrait[];
  allTraits: ExplainedTrait[];
  rejections: string[];
  compactRejections: string[];
  hasBreakdown: boolean;
}

const QUALITY_RUNG_LABELS: Record<string, string> = {
  'remux-2160p': '4K Blu-ray Remux',
  'bluray-2160p remux': '4K Blu-ray Remux',
  'bluray-2160p': '4K Blu-ray',
  'webdl-2160p': '4K WEB-DL',
  'web-dl-2160p': '4K WEB-DL',
  'webrip-2160p': '4K WEBRip',
  'hdtv-2160p': '4K HDTV',
  'raw-hd': 'Raw HD',
  'remux-1080p': '1080p Blu-ray Remux',
  'bluray-1080p remux': '1080p Blu-ray Remux',
  'bluray-1080p': '1080p Blu-ray',
  'webdl-1080p': '1080p WEB-DL',
  'web-dl-1080p': '1080p WEB-DL',
  'webrip-1080p': '1080p WEBRip',
  'hdtv-1080p': '1080p HDTV',
  'bluray-720p': '720p Blu-ray',
  'webdl-720p': '720p WEB-DL',
  'web-dl-720p': '720p WEB-DL',
  'webrip-720p': '720p WEBRip',
  'hdtv-720p': '720p HDTV',
  'bluray-576p': '576p Blu-ray',
  'bluray-480p': '480p Blu-ray',
  'webdl-480p': '480p WEB-DL',
  'web-dl-480p': '480p WEB-DL',
  'webrip-480p': '480p WEBRip',
  dvd: 'DVD (480p)',
  sdtv: 'SDTV (480p)',
  workprint: 'Workprint',
  telecine: 'Telecine',
  telesync: 'Telesync',
  cam: 'CAM',
};

const FORMAT_TRAIT_LABELS: Record<string, string> = {
  viet_dub: 'VietDub',
  vietdub: 'VietDub',
  viet_sub: 'VietSub',
  vietsub: 'VietSub',
  dolby_vision: 'Dolby Vision',
  hdr10_plus: 'HDR10+',
  'hdr10+': 'HDR10+',
  hdr: 'HDR',
  atmos: 'Atmos',
  av1: 'AV1',
  hevc: 'HEVC',
  fshare_vip: 'Fshare VIP Direct',
  'fshare vip': 'Fshare VIP Direct',
  cached_debrid: 'Instant Debrid Cache',
  'cached debrid': 'Instant Debrid Cache',
  direct_http: 'Direct HTTP',
  'direct http': 'Direct HTTP',
  native_torrent: 'BitTorrent',
  bittorrent: 'BitTorrent',
};

const SOURCE_TIER_LABELS = new Set([
  'fshare_vip',
  'fshare vip',
  'fshare vip direct',
  'cached_debrid',
  'cached debrid',
  'instant debrid cache',
  'direct_http',
  'direct http',
  'native_torrent',
  'bittorrent',
]);

/** Convert wire quality rung identifiers (`WEBDL-2160p`, `Bluray-1080p`) into clear human copy. */
export function humanizeQualityRung(rung: string | null | undefined): string {
  if (!rung || !rung.trim()) return '';
  const trimmed = rung.trim();
  const mapped = QUALITY_RUNG_LABELS[trimmed.toLowerCase()];
  if (mapped) return mapped;
  return trimmed
    .replace(/\bWEBDL\b/gi, 'WEB-DL')
    .replace(/\bBluray\b/gi, 'Blu-ray')
    .replaceAll('_', ' ');
}

/** Convert trait or custom-format wire keys into readable UI labels. */
export function humanizeTraitLabel(raw: string): string {
  if (!raw || !raw.trim()) return 'Rule';
  const trimmed = raw.trim();
  const lower = trimmed.toLowerCase();
  if (QUALITY_RUNG_LABELS[lower]) return QUALITY_RUNG_LABELS[lower];
  if (FORMAT_TRAIT_LABELS[lower]) return FORMAT_TRAIT_LABELS[lower];
  if (trimmed.includes('_')) {
    const clean = trimmed.replaceAll('_', ' ');
    return clean.charAt(0).toUpperCase() + clean.slice(1);
  }
  return trimmed;
}

/**
 * Classify how fast and over which transport a release will download so users
 * immediately see which option starts at full speed right now.
 */
export function classifyDeliveryTier(
  file: RawSearchResult,
  verdict?: ReleaseVerdictDto | null,
): DeliveryTierInfo {
  const tierSlug = (verdict?.source_tier ?? '').trim().toLowerCase();
  const src = resultSource(file);
  const parsed = parseDebridStreamMeta(
    file.raw_title ?? file.name ?? '',
    String(file.origin_provider ?? file.provider ?? file.origin_indexer ?? ''),
  );

  if (src === 'stream' || file.delivery_kind === 'hls_stream' || file.delivery_kind === 'direct_stream') {
    const isHls = file.delivery_kind === 'hls_stream';
    return {
      tier: 'direct-http',
      badge: isHls ? 'HLS → MKV' : 'Direct Stream',
      shortLabel: isHls ? 'HLS Stream' : 'Direct Stream',
      hint: isHls
        ? 'Downloads HLS segments in parallel and remuxes losslessly to MKV'
        : 'Downloads directly over HTTP with upstream stream headers',
      tone: isHls ? 'purple' : 'cyan',
      isInstant: true,
      lowSeeders: false,
      providerBadge: null,
    };
  }

  if (tierSlug === 'fshare_vip' || src === 'fshare') {
    return {
      tier: 'fshare-vip',
      badge: '⚡ Fshare VIP Direct',
      shortLabel: 'Fshare VIP Direct',
      hint: 'Downloads immediately at full VIP speed via 16× HTTP streams',
      tone: 'gold',
      isInstant: true,
      lowSeeders: false,
      providerBadge: null,
    };
  }

  const isInstantDebrid =
    tierSlug === 'cached_debrid' ||
    file.cached === true ||
    file.availability === 'cached' ||
    file.debrid_cache_state === 'instant' ||
    parsed.debridCacheState === 'instant' ||
    (src === 'debrid' && file.cached !== false);

  const resolvedProvider =
    file.debrid_provider ??
    normalizeDebridProviderName(file.origin_provider ?? file.originProvider ?? file.provider) ??
    parsed.debridProvider ??
    (isInstantDebrid ? 'TorBox' : null);

  const providerBadge =
    file.debrid_badge ??
    formatDebridBadgeCode(resolvedProvider, isInstantDebrid ? 'instant' : 'unknown');

  if (isInstantDebrid) {
    const hostLabel =
      resolvedProvider && resolvedProvider !== 'Debrid' ? resolvedProvider : 'Debrid';
    return {
      tier: 'instant-debrid',
      badge: '⚡ Instant Debrid Cache',
      shortLabel: 'Instant Debrid Cache',
      hint:
        hostLabel === 'Debrid'
          ? 'Already cached on Debrid — starts immediately over direct HTTP'
          : `Already cached on ${hostLabel} — starts immediately over direct HTTP`,
      tone: 'mint',
      isInstant: true,
      lowSeeders: false,
      providerBadge,
    };
  }

  const rawSourceLower = String(file.result_source ?? file.resultSource ?? '')
    .trim()
    .toLowerCase();
  if (tierSlug === 'direct_http' || rawSourceLower === 'direct_http' || rawSourceLower === 'http') {
    return {
      tier: 'direct-http',
      badge: 'Direct HTTP',
      shortLabel: 'Direct HTTP',
      hint: 'Direct HTTP stream without P2P swarm wait',
      tone: 'cyan',
      isInstant: true,
      lowSeeders: false,
      providerBadge: null,
    };
  }

  const seeders =
    typeof file.seeders === 'number' && Number.isFinite(file.seeders)
      ? file.seeders
      : parsed.extractedSeeders;
  const lowSeeders = seeders !== null && seeders < 3;
  const seederWord = seeders === 1 ? 'seeder' : 'seeders';
  const badge = seeders !== null ? `Torrent · ${seeders} ${seederWord}` : 'Torrent P2P';
  const hint =
    seeders === 0
      ? '0 active seeders — download may stall unless cached'
      : lowSeeders
        ? `Low seeders (${seeders}) — download may start slowly or stall`
        : 'Downloads via embedded BitTorrent peer swarm';

  return {
    tier: 'torrent',
    badge,
    shortLabel: badge,
    hint,
    tone: lowSeeders ? 'warn' : 'purple',
    isInstant: false,
    lowSeeders,
    providerBadge,
  };
}

/**
 * Turn backend rejection strings from `judge.rs` into clear, plain-English
 * explanations without exposing raw `btih:...` hashes as primary copy.
 */
export function humanizeRejectionReason(raw: string): string {
  const text = raw.trim();
  if (!text) return 'Rejected by active Quality Profile';

  if (/^blocklisted\b/i.test(text)) {
    return 'Blocklisted release — skipped because a previous grab failed or was manually blocked';
  }

  const groupMatch = text.match(/^Blocked release group:\s*(.+)$/i);
  if (groupMatch) {
    return `Release group ${groupMatch[1].trim()} is blocked by your Quality Profile`;
  }

  const reqFmtMatch = text.match(/^Missing required format:\s*(.+)$/i);
  if (reqFmtMatch) {
    return `Missing required format: ${humanizeTraitLabel(reqFmtMatch[1])}`;
  }

  if (/^Unrecognized resolution\/source quality$/i.test(text)) {
    return 'Unknown resolution or video source quality';
  }

  const disallowedMatch = text.match(/^Quality\s+(.+?)\s+not allowed by profile$/i);
  if (disallowedMatch) {
    return `${humanizeQualityRung(disallowedMatch[1])} is turned off in your Quality Profile`;
  }

  const customScoreMatch = text.match(/^Custom score\s+(-?\d+)\s+below minimum\s+(-?\d+)$/i);
  if (customScoreMatch) {
    const score = Number(customScoreMatch[1]);
    const min = Number(customScoreMatch[2]);
    if (score <= -5000) {
      return `Blocked by TRaSH / Custom Format rule (${score} pts, minimum ${min} pts)`;
    }
    return `Custom format score (${score} pts) is below profile minimum (${min} pts)`;
  }

  const floorMatch = text.match(/^Size below bitrate floor\s*\((.+)\)$/i);
  if (floorMatch) {
    return `File size is below minimum quality bitrate (${floorMatch[1].trim()})`;
  }

  const ceilingMatch = text.match(/^Size exceeds bitrate ceiling\s*\((.+)\)$/i);
  if (ceilingMatch) {
    return `File size exceeds maximum profile size limit (${ceilingMatch[1].trim()})`;
  }

  if (/^Quality upgrades disabled in profile$/i.test(text)) {
    return 'A file is already on disk and automatic quality upgrades are turned off';
  }

  const cutoffMatch = text.match(/^Cutoff already met\s*\((.+)\)$/i);
  if (cutoffMatch) {
    return `Below profile cutoff — ${humanizeQualityRung(cutoffMatch[1])} is already on disk`;
  }

  const downgradeMatch = text.match(/^Would downgrade quality\s*\((.+?)\s*->\s*(.+?)\)$/i);
  if (downgradeMatch) {
    return `Lower quality than existing file (${humanizeQualityRung(downgradeMatch[1])} → ${humanizeQualityRung(downgradeMatch[2])})`;
  }

  const gainMatch = text.match(
    /^Score gain\s+\+?(-?\d+)\s+below required\s+\+?(-?\d+)\s*\(current\s+(-?\d+)\)$/i,
  );
  if (gainMatch) {
    return `Score gain (+${gainMatch[1]} pts) is smaller than required upgrade step (+${gainMatch[2]} pts over current ${gainMatch[3]} pts)`;
  }

  const cleaned = text.replaceAll('_', ' ');
  return cleaned.charAt(0).toUpperCase() + cleaned.slice(1);
}

/** Short 2–4 word summary suitable for an inline verdict pill (`Rejected · Below profile cutoff`). */
export function compactRejectionReason(raw: string): string {
  const text = raw.trim();
  if (!text) return 'Blocked by profile';
  if (/^blocklisted\b/i.test(text)) return 'Blocklisted release';
  const groupMatch = text.match(/^Blocked release group:\s*(.+)$/i);
  if (groupMatch) return `Blocked group (${groupMatch[1].trim()})`;
  const reqFmtMatch = text.match(/^Missing required format:\s*(.+)$/i);
  if (reqFmtMatch) return `Missing ${humanizeTraitLabel(reqFmtMatch[1])}`;
  if (/^Unrecognized resolution\/source quality$/i.test(text)) return 'Unknown quality';
  const disallowedMatch = text.match(/^Quality\s+(.+?)\s+not allowed by profile$/i);
  if (disallowedMatch) return `${humanizeQualityRung(disallowedMatch[1])} not allowed`;
  const customScoreMatch = text.match(/^Custom score\s+(-?\d+)\s+below minimum\s+(-?\d+)$/i);
  if (customScoreMatch) {
    return Number(customScoreMatch[1]) <= -5000 ? 'Blocked by TRaSH rule' : 'Below minimum score';
  }
  if (/^Size below bitrate floor/i.test(text)) return 'Below bitrate floor';
  if (/^Size exceeds bitrate ceiling/i.test(text)) return 'Exceeds size limit';
  if (/^Quality upgrades disabled/i.test(text)) return 'Upgrades disabled';
  if (/^Cutoff already met/i.test(text)) return 'Below profile cutoff';
  if (/^Would downgrade quality/i.test(text)) return 'Lower than existing file';
  if (/^Score gain/i.test(text)) return 'Upgrade gain too small';
  return text.length > 28 ? `${text.slice(0, 26).trimEnd()}…` : text;
}

function isBaseRungOrTierTrait(rawLabel: string, qualityRung: string | null): boolean {
  const lower = rawLabel.trim().toLowerCase();
  if (qualityRung && lower === qualityRung.trim().toLowerCase()) return true;
  if (QUALITY_RUNG_LABELS[lower]) return true;
  return SOURCE_TIER_LABELS.has(lower);
}

/**
 * Summarize a backend `ReleaseVerdictDto` into an explainable Arr / TRaSH
 * verdict model (`Recommended`, `Quality Upgrade`, `Matches Profile`, `Rejected`).
 */
export function summarizeVerdict(
  file: RawSearchResult,
  verdict?: ReleaseVerdictDto | null,
  rank?: number,
): VerdictSummary | null {
  if (!verdict) return null;

  const delivery = classifyDeliveryTier(file, verdict);
  const qualityLabel = verdict.quality_rung ? humanizeQualityRung(verdict.quality_rung) : null;

  const allTraits: ExplainedTrait[] = verdict.matched_traits.map((t) => ({
    label: humanizeTraitLabel(t.label),
    rawLabel: t.label,
    points: t.points,
    formattedPoints: t.points >= 0 ? `+${t.points}` : `${t.points}`,
  }));

  const positives = allTraits.filter((t) => t.points >= 0);
  const negatives = allTraits.filter((t) => t.points < 0);
  const rejections = verdict.rejection_reasons.map(humanizeRejectionReason);
  const compactRejections = verdict.rejection_reasons.map(compactRejectionReason);
  const scoreText = `${verdict.total_score} pts`;
  const hasBreakdown =
    allTraits.length > 0 || rejections.length > 0 || Boolean(verdict.quality_rung);

  if (!verdict.accepted) {
    const shortRej = compactRejections[0];
    return {
      kind: 'rejected',
      label: 'Rejected',
      pillText: shortRej ? `Rejected · ${shortRej}` : 'Rejected',
      scoreText,
      totalScore: verdict.total_score,
      qualityLabel,
      primaryReason: rejections[0] ?? 'Does not meet active Quality Profile rules',
      positives,
      negatives,
      allTraits,
      rejections,
      compactRejections,
      hasBreakdown: true,
    };
  }

  const formatPositives = positives.filter(
    (t) => !isBaseRungOrTierTrait(t.rawLabel, verdict.quality_rung) && t.points > 0,
  );
  const formatBonusPoints = formatPositives.reduce((sum, t) => sum + t.points, 0);
  const hasExplicitUpgradeCue = positives.some((t) => /upgrade/i.test(t.rawLabel));

  let kind: VerdictKind;
  let label: VerdictSummary['label'];
  let pillText: string;

  if (rank === 1) {
    kind = 'recommended';
    label = 'Recommended';
    pillText = `★ Recommended · ${scoreText}`;
  } else if (formatBonusPoints >= 35 || hasExplicitUpgradeCue) {
    kind = 'upgrade';
    label = 'Quality Upgrade';
    pillText = `↑ Upgrade · ${scoreText}`;
  } else {
    kind = 'eligible';
    label = 'Matches Profile';
    pillText = `Matches Profile · ${scoreText}`;
  }

  const reasonParts: string[] = [];
  if (qualityLabel) reasonParts.push(qualityLabel);
  for (const trait of formatPositives.slice(0, 3)) {
    if (!reasonParts.some((p) => p.toLowerCase() === trait.label.toLowerCase())) {
      reasonParts.push(trait.label);
    }
  }
  if (!reasonParts.some((p) => p.toLowerCase() === delivery.shortLabel.toLowerCase())) {
    reasonParts.push(delivery.shortLabel);
  }

  return {
    kind,
    label,
    pillText,
    scoreText,
    totalScore: verdict.total_score,
    qualityLabel,
    primaryReason: reasonParts.join(' · '),
    positives,
    negatives,
    allTraits,
    rejections,
    compactRejections,
    hasBreakdown,
  };
}
