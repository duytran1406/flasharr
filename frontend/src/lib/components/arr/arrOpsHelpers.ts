import type { BadgeVariant } from '@media-set/core-ui';
import type { CustomFormatRuleDto } from '$lib/api/generated/CustomFormatRuleDto';
import type { ProfileScoringRulesDto } from '$lib/api/generated/ProfileScoringRulesDto';
import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
import type { TrashGuidePackDto } from '$lib/api/generated/TrashGuidePackDto';

// ============================================================================
// Media Kind & Monogram Helpers (Zero raw "radarr" / "sonarr" in UI)
// ============================================================================

export interface ArrMediaKindMeta {
  kind: 'movie' | 'series';
  label: 'Movie' | 'TV Series';
  pluralLabel: 'Movies' | 'TV Series';
  icon: 'movie' | 'live_tv';
  badgeVariant: BadgeVariant;
}

export function formatArrMediaKind(libraryOrKind: string): ArrMediaKindMeta {
  const clean = libraryOrKind.trim().toLowerCase();
  if (clean === 'radarr' || clean === 'movie' || clean === 'movies') {
    return {
      kind: 'movie',
      label: 'Movie',
      pluralLabel: 'Movies',
      icon: 'movie',
      badgeVariant: 'success',
    };
  }
  return {
    kind: 'series',
    label: 'TV Series',
    pluralLabel: 'TV Series',
    icon: 'live_tv',
    badgeVariant: 'primary',
  };
}

const LEADING_ARTICLES = new Set(['the', 'a', 'an']);

export function buildMediaMonogram(title: string): string {
  const cleaned = title.replace(/[._[\]()-]+/g, ' ').trim();
  if (!cleaned) return 'FL';
  const rawWords = cleaned.split(/\s+/).filter(Boolean);
  const words =
    rawWords.length > 1 && LEADING_ARTICLES.has(rawWords[0]!.toLowerCase())
      ? rawWords.slice(1)
      : rawWords;

  if (words.length >= 2) {
    const a = words[0]![0] ?? '';
    const b = words[1]![0] ?? '';
    const pair = `${a}${b}`.toUpperCase();
    if (/^[A-Z0-9]{2}$/.test(pair)) return pair;
  }

  const single = (words[0] ?? cleaned)
    .replace(/[^A-Za-z0-9]/g, '')
    .slice(0, 2)
    .toUpperCase();
  return single.length > 0 ? single.padEnd(2, '·') : 'FL';
}

export function extractReleaseTraits(releaseTitle: string): string[] {
  const traits: string[] = [];
  const raw = releaseTitle;
  if (/\b(2160p|4k|uhd)\b/i.test(raw)) traits.push('4K 2160p');
  else if (/\b1080p\b/i.test(raw)) traits.push('1080p');
  else if (/\b720p\b/i.test(raw)) traits.push('720p');
  else if (/\b480p\b/i.test(raw)) traits.push('480p');

  if (/\bremux\b/i.test(raw)) traits.push('Remux');
  else if (/\b(blu[-.\s]?ray|bdrip|brrip)\b/i.test(raw)) traits.push('Blu-ray');
  else if (/\bweb[-.\s]?dl\b/i.test(raw)) traits.push('WEB-DL');
  else if (/\bwebrip\b/i.test(raw)) traits.push('WEBRip');

  if (/\b(dv|dovi|dolby[-.\s]?vision)\b/i.test(raw)) traits.push('Dolby Vision');
  else if (/\bhdr10\+|hdr10plus\b/i.test(raw)) traits.push('HDR10+');
  else if (/\bhdr(10)?\b/i.test(raw)) traits.push('HDR');

  if (/\batmos\b/i.test(raw)) traits.push('Atmos');
  if (/\bav1\b/i.test(raw)) traits.push('AV1');
  else if (/\b(hevc|x265|h\.?265)\b/i.test(raw)) traits.push('HEVC');

  if (/\b(vietdub|thuyet[-.\s]?minh|long[-.\s]?tieng)\b/i.test(raw)) traits.push('VietDub');
  if (/\b(vietsub|phu[-.\s]?de)\b/i.test(raw)) traits.push('VietSub');
  if (/\bdual[-.\s]?audio\b/i.test(raw)) traits.push('Dual Audio');

  return traits.slice(0, 5);
}

// ============================================================================
// Activity Queue Humanizers
// ============================================================================

export interface QueueStageMeta {
  label: string;
  detail: string;
  variant: BadgeVariant;
  isHeld: boolean;
  isLive: boolean;
  isTerminal: boolean;
  isDone: boolean;
}

export function humanizeQueueStage(status: string, progress: number = 0): QueueStageMeta {
  const clean = status.trim().toLowerCase();
  const pct = Number.isFinite(progress) ? progress : 0;

  switch (clean) {
    case 'downloading':
      return {
        label: 'Downloading',
        detail: 'Transferring media segments to staging storage.',
        variant: 'primary',
        isHeld: false,
        isLive: true,
        isTerminal: false,
        isDone: pct >= 100,
      };
    case 'resolving':
      return {
        label: 'Resolving Link',
        detail: 'Negotiating direct VIP / Debrid stream or swarm metadata.',
        variant: 'info',
        isHeld: false,
        isLive: true,
        isTerminal: false,
        isDone: false,
      };
    case 'placing':
      return {
        label: 'Placing File',
        detail: 'Linking completed file into your permanent Library Folder.',
        variant: 'info',
        isHeld: false,
        isLive: true,
        isTerminal: false,
        isDone: false,
      };
    case 'importing':
      return {
        label: 'Importing & Probing',
        detail: 'Verifying MKV/MP4 video, audio, and subtitle tracks.',
        variant: 'success',
        isHeld: false,
        isLive: true,
        isTerminal: false,
        isDone: false,
      };
    case 'held':
      return {
        label: 'Delay Hold',
        detail: 'Waiting briefly to see if a higher-scored VIP or Debrid copy arrives.',
        variant: 'warning',
        isHeld: true,
        isLive: true,
        isTerminal: false,
        isDone: false,
      };
    case 'searching':
      return {
        label: 'Searching Sources',
        detail: 'Querying Fshare VIP catalog, Debrid cache, and enabled trackers.',
        variant: 'warning',
        isHeld: true,
        isLive: true,
        isTerminal: false,
        isDone: false,
      };
    case 'waiting':
      return {
        label: 'Waiting for Gate',
        detail: 'Queued until release / air-date window or worker slot opens.',
        variant: 'warning',
        isHeld: true,
        isLive: true,
        isTerminal: false,
        isDone: false,
      };
    case 'queued':
      return {
        label: 'Queued',
        detail: 'Ready in download queue; waiting for next active worker.',
        variant: 'primary',
        isHeld: false,
        isLive: true,
        isTerminal: false,
        isDone: false,
      };
    case 'paused':
      return {
        label: 'Paused',
        detail: 'Transfer paused; progress on disk is preserved.',
        variant: 'grey',
        isHeld: false,
        isLive: false,
        isTerminal: true,
        isDone: false,
      };
    case 'completed':
      return {
        label: 'Imported',
        detail: 'Placed into Library Folder and verified.',
        variant: 'success',
        isHeld: false,
        isLive: false,
        isTerminal: true,
        isDone: true,
      };
    case 'failed':
      return {
        label: 'Transfer Failed',
        detail: 'Download or import failed — remove or trigger failover.',
        variant: 'danger',
        isHeld: false,
        isLive: false,
        isTerminal: true,
        isDone: false,
      };
    case 'cancelled':
      return {
        label: 'Cancelled',
        detail: 'Cancelled and removed from active workers.',
        variant: 'danger',
        isHeld: false,
        isLive: false,
        isTerminal: true,
        isDone: false,
      };
    default: {
      const pretty = clean
        ? clean
            .split(/[_\s-]+/)
            .filter(Boolean)
            .map((w) => w[0]!.toUpperCase() + w.slice(1))
            .join(' ')
        : 'Queued';
      return {
        label: pretty,
        detail: 'Managed by embedded library pipeline.',
        variant: 'primary',
        isHeld: false,
        isLive: true,
        isTerminal: false,
        isDone: pct >= 100,
      };
    }
  }
}

export function formatQueueBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes <= 0) return '-';
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const scaled = bytes / Math.pow(1024, index);
  return `${scaled >= 100 ? scaled.toFixed(0) : scaled.toFixed(1)} ${units[index]}`;
}

export function formatQueueEta(etaSeconds: number, status: string): string {
  const clean = status.trim().toLowerCase();
  if (!Number.isFinite(etaSeconds) || etaSeconds <= 0) {
    if (clean === 'held') return 'Delay hold';
    if (clean === 'waiting') return 'Gate hold';
    if (clean === 'searching') return 'Scanning';
    if (clean === 'completed') return 'Done';
    return '-';
  }
  const total = Math.round(etaSeconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  if (hours > 0) return `${hours}h ${String(minutes).padStart(2, '0')}m`;
  if (minutes > 0) return `${minutes}m ${String(secs).padStart(2, '0')}s`;
  return `${secs}s`;
}

// ============================================================================
// Import History & Blocklist Humanizers
// ============================================================================

export type HistoryEventBucket = 'grabbed' | 'imported' | 'failed' | 'other';

export interface HistoryEventMeta {
  bucket: HistoryEventBucket;
  label: string;
  icon: string;
  variant: BadgeVariant;
  explanation: string;
}

export function humanizeHistoryEvent(eventType: string, failed: boolean): HistoryEventMeta {
  const norm = eventType.trim().toLowerCase();

  if (failed || norm.includes('fail') || norm.includes('reject') || norm.includes('error')) {
    return {
      bucket: 'failed',
      label: 'Import Failed',
      icon: 'error_outline',
      variant: 'danger',
      explanation:
        'Download or media probe failed. Use Block & Search Again to blocklist this release and grab a working replacement.',
    };
  }

  if (norm.includes('upgrade')) {
    return {
      bucket: 'imported',
      label: 'Quality Upgraded',
      icon: 'upgrade',
      variant: 'success',
      explanation:
        'Higher-scoring release verified and atomically replaced the previous edition on disk.',
    };
  }

  if (norm.includes('import') || norm.includes('complete')) {
    return {
      bucket: 'imported',
      label: 'Imported to Library',
      icon: 'check_circle',
      variant: 'success',
      explanation: 'Container tracks probed and placed cleanly into your permanent Library Folder.',
    };
  }

  if (norm.includes('grab')) {
    return {
      bucket: 'grabbed',
      label: 'Release Grabbed',
      icon: 'cloud_download',
      variant: 'primary',
      explanation: 'Matched your Quality Profile rules and dispatched to the download engine.',
    };
  }

  const fallbackLabel = norm
    ? norm
        .split(/[_\s-]+/)
        .filter(Boolean)
        .map((part) => part[0]!.toUpperCase() + part.slice(1))
        .join(' ')
    : 'Recorded Event';

  return {
    bucket: 'other',
    label: fallbackLabel,
    icon: 'history',
    variant: 'default',
    explanation: 'Recorded by Flasharr embedded library automation.',
  };
}

export function humanizeBlocklistReason(quality: string | null): string {
  if (quality && quality.trim()) {
    return `Suppressed after a failed ${quality.trim()} import or manual failover — automatic RSS and Wanted searches skip this release until unblocked.`;
  }
  return 'Suppressed after an import failure or manual failover — automatic RSS and Wanted searches skip this release until unblocked.';
}

// ============================================================================
// Locale-Safe Relative & Exact Timestamps
// ============================================================================

const EXACT_DATE_FMT = new Intl.DateTimeFormat('en-US', {
  year: 'numeric',
  month: 'short',
  day: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
  hour12: false,
});

export function formatExactTimestamp(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) return 'Not recorded yet';
  return EXACT_DATE_FMT.format(new Date(ms));
}

export function formatRelativeTime(
  ms: number | null | undefined,
  nowMs: number = Date.now(),
  emptyLabel: string = 'Awaiting first run',
): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) return emptyLabel;
  const diffSec = Math.max(0, Math.round((nowMs - ms) / 1000));
  if (diffSec < 10) return 'Just now';
  if (diffSec < 60) return `${diffSec}s ago`;
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 48) return `${diffHr}h ago`;
  return `${Math.floor(diffHr / 24)}d ago`;
}

export function formatRelativeFuture(
  ms: number | null | undefined,
  nowMs: number = Date.now(),
): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) return 'Scheduled';
  const diffSec = Math.round((ms - nowMs) / 1000);
  if (diffSec <= 0) return 'Due on next tick';
  if (diffSec < 60) return `in ${diffSec}s`;
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `in ${diffMin}m`;
  const diffHr = Math.floor(diffMin / 60);
  const remMin = diffMin % 60;
  return remMin > 0 ? `in ${diffHr}h ${remMin}m` : `in ${diffHr}h`;
}

// ============================================================================
// Delay Profile Helpers (Human Minutes <-> Wire Seconds)
// ============================================================================

export interface DelayProtocolOption {
  value: string;
  label: string;
  shortLabel: string;
  badge: BadgeVariant;
  description: string;
}

export const DELAY_PROTOCOL_OPTIONS: readonly DelayProtocolOption[] = [
  {
    value: 'debrid_direct',
    label: 'Fshare VIP & Cached Debrid First (Instant HTTP)',
    shortLabel: 'Fshare VIP / Debrid',
    badge: 'vip',
    description: 'Grabs Fshare VIP or cached TorBox Debrid immediately; holds P2P torrents.',
  },
  {
    value: 'direct_http',
    label: 'Direct HTTP / DDL Stream First',
    shortLabel: 'Direct HTTP',
    badge: 'primary',
    description: 'Prefers direct HTTP mirrors before falling back to BitTorrent.',
  },
  {
    value: 'torrent',
    label: 'Built-in BitTorrent First',
    shortLabel: 'Built-in BitTorrent',
    badge: 'purple',
    description: 'Allows BitTorrent swarm grabs without waiting for direct HTTP uploads.',
  },
  {
    value: 'usenet',
    label: 'Usenet Compatibility',
    shortLabel: 'Usenet',
    badge: 'grey',
    description: 'Legacy Arr protocol mapping for imported Sonarr/Radarr rules.',
  },
];

export const DELAY_MINUTE_PRESETS: readonly { minutes: number; label: string }[] = [
  { minutes: 0, label: '0 min · Instant' },
  { minutes: 15, label: '15 min' },
  { minutes: 30, label: '30 min' },
  { minutes: 60, label: '1 hour' },
  { minutes: 120, label: '2 hours' },
];

export function delayMinutesToSeconds(minutes: number): number {
  if (!Number.isFinite(minutes) || minutes <= 0) return 0;
  return Math.max(0, Math.round(minutes * 60));
}

export function delaySecondsToMinutes(seconds: number): number {
  if (!Number.isFinite(seconds) || seconds <= 0) return 0;
  return Math.max(0, Math.round(seconds / 60));
}

export function getDelayProtocolMeta(protocol: string): DelayProtocolOption {
  const clean = protocol.trim().toLowerCase();
  return (
    DELAY_PROTOCOL_OPTIONS.find((opt) => opt.value === clean) ?? {
      value: protocol || 'debrid_direct',
      label: protocol || 'Fshare VIP & Debrid',
      shortLabel: protocol || 'Custom',
      badge: 'default',
      description: 'Protocol preference rule.',
    }
  );
}

export function formatDelayWindowLabel(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return '0 min · Grab Immediately';
  const mins = delaySecondsToMinutes(seconds);
  if (mins === 0) return `${Math.round(seconds)}s hold`;
  if (mins < 60) return `Wait ${mins} min`;
  const hrs = Math.floor(mins / 60);
  const rem = mins % 60;
  return rem > 0 ? `Wait ${hrs}h ${rem}m` : `Wait ${hrs} ${hrs === 1 ? 'hour' : 'hours'}`;
}

export function formatDelayHoldSummary(seconds: number, protocol: string): string {
  const proto = getDelayProtocolMeta(protocol);
  const mins = delaySecondsToMinutes(seconds);
  if (mins <= 0) {
    return `Grabs matching releases immediately with zero wait, prioritizing ${proto.shortLabel}.`;
  }
  return `Waits ${mins} ${mins === 1 ? 'minute' : 'minutes'} for a higher-scored ${proto.shortLabel} release before downloading a fallback; bypasses the delay immediately when your top quality target is met.`;
}

// ============================================================================
// Quality Profile Presets, Ladder & TRaSH Rule Helpers
// ============================================================================

export type CustomFormatWeightKey =
  'viet_dub' | 'viet_sub' | 'dolby_vision' | 'hdr10_plus' | 'hdr' | 'av1' | 'hevc' | 'atmos';

export type CustomFormatWeightsMap = Record<CustomFormatWeightKey, number>;

export interface QualityRungDef {
  id: string;
  label: string;
  tier: '2160p' | '1080p' | '720p' | 'sd';
  sourceLabel: string;
  points: number;
}

export const QUALITY_RUNG_CATALOG: readonly QualityRungDef[] = [
  { id: 'CAM', label: 'CAM', tier: 'sd', sourceLabel: 'Theater Cam', points: 10 },
  { id: 'TELESYNC', label: 'Telesync', tier: 'sd', sourceLabel: 'Telesync', points: 15 },
  { id: 'SDTV', label: 'SDTV', tier: 'sd', sourceLabel: 'TV Capture', points: 20 },
  { id: 'DVD', label: 'DVD', tier: 'sd', sourceLabel: 'DVD Disc', points: 35 },
  {
    id: 'WEBRip-480p',
    label: 'WEBRip 480p',
    tier: 'sd',
    sourceLabel: '480p Stream Rip',
    points: 40,
  },
  {
    id: 'WEB-DL-480p',
    label: 'WEB-DL 480p',
    tier: 'sd',
    sourceLabel: '480p Direct Web',
    points: 45,
  },
  { id: 'BluRay-480p', label: 'BluRay 480p', tier: 'sd', sourceLabel: '480p Encode', points: 55 },
  { id: 'HDTV-720p', label: 'HDTV 720p', tier: '720p', sourceLabel: 'Broadcast HD', points: 75 },
  { id: 'WEBRip-720p', label: 'WEBRip 720p', tier: '720p', sourceLabel: 'Stream Rip', points: 95 },
  {
    id: 'WEB-DL-720p',
    label: 'WEB-DL 720p',
    tier: '720p',
    sourceLabel: 'Untouched Web',
    points: 100,
  },
  {
    id: 'BluRay-720p',
    label: 'BluRay 720p',
    tier: '720p',
    sourceLabel: 'Disc Encode',
    points: 110,
  },
  {
    id: 'HDTV-1080p',
    label: 'HDTV 1080p',
    tier: '1080p',
    sourceLabel: 'Broadcast 1080p',
    points: 115,
  },
  {
    id: 'WEBRip-1080p',
    label: 'WEBRip 1080p',
    tier: '1080p',
    sourceLabel: 'Stream Rip',
    points: 125,
  },
  {
    id: 'WEB-DL-1080p',
    label: 'WEB-DL 1080p',
    tier: '1080p',
    sourceLabel: 'Untouched Web',
    points: 130,
  },
  {
    id: 'BluRay-1080p',
    label: 'BluRay 1080p',
    tier: '1080p',
    sourceLabel: 'Disc Encode',
    points: 140,
  },
  {
    id: 'Remux-1080p',
    label: 'Remux 1080p',
    tier: '1080p',
    sourceLabel: 'Lossless Disc',
    points: 150,
  },
  {
    id: 'HDTV-2160p',
    label: 'HDTV 2160p',
    tier: '2160p',
    sourceLabel: 'Broadcast 4K',
    points: 155,
  },
  {
    id: 'WEBRip-2160p',
    label: 'WEBRip 2160p',
    tier: '2160p',
    sourceLabel: '4K Stream Rip',
    points: 165,
  },
  {
    id: 'WEB-DL-2160p',
    label: 'WEB-DL 2160p',
    tier: '2160p',
    sourceLabel: 'Untouched 4K Web',
    points: 170,
  },
  {
    id: 'BluRay-2160p',
    label: 'BluRay 2160p',
    tier: '2160p',
    sourceLabel: '4K Disc Encode',
    points: 180,
  },
  {
    id: 'Remux-2160p',
    label: 'Remux 2160p',
    tier: '2160p',
    sourceLabel: 'Lossless 4K Disc',
    points: 195,
  },
];

export interface CustomFormatTraitDef {
  key: CustomFormatWeightKey;
  label: string;
  shortLabel: string;
  group: 'Language' | 'HDR & Video' | 'Audio & Codec';
  recommendedBoost: number;
  badgeVariant: BadgeVariant;
  description: string;
}

export const CUSTOM_FORMAT_TRAITS: readonly CustomFormatTraitDef[] = [
  {
    key: 'viet_dub',
    label: 'Vietnamese Dub (Thuyết Minh / Lồng Tiếng)',
    shortLabel: 'VietDub',
    group: 'Language',
    recommendedBoost: 100,
    badgeVariant: 'vip',
    description: 'Boosts releases carrying Vietnamese voiceover or dubbing tracks.',
  },
  {
    key: 'viet_sub',
    label: 'Vietnamese Subtitles (Phụ Đề)',
    shortLabel: 'VietSub',
    group: 'Language',
    recommendedBoost: 80,
    badgeVariant: 'language',
    description: 'Boosts releases tagged with Vietnamese softsubs or muxed subtitles.',
  },
  {
    key: 'dolby_vision',
    label: 'Dolby Vision (DV / DoVi)',
    shortLabel: 'Dolby Vision',
    group: 'HDR & Video',
    recommendedBoost: 50,
    badgeVariant: 'dv',
    description: 'Dynamic scene-by-scene HDR metadata for OLED & DV displays.',
  },
  {
    key: 'hdr10_plus',
    label: 'HDR10+ Dynamic Mastering',
    shortLabel: 'HDR10+',
    group: 'HDR & Video',
    recommendedBoost: 35,
    badgeVariant: 'hdr',
    description: 'Dynamic HDR10+ metadata for Samsung & modern HDR TVs.',
  },
  {
    key: 'hdr',
    label: 'HDR10 / HLG',
    shortLabel: 'HDR10',
    group: 'HDR & Video',
    recommendedBoost: 30,
    badgeVariant: 'purple',
    description: 'Standard 10-bit High Dynamic Range transfer.',
  },
  {
    key: 'atmos',
    label: 'Dolby Atmos Spatial Audio',
    shortLabel: 'Atmos',
    group: 'Audio & Codec',
    recommendedBoost: 20,
    badgeVariant: 'success',
    description: 'TrueHD Atmos or DD+ Atmos object-based surround sound.',
  },
  {
    key: 'av1',
    label: 'AV1 10-Bit Modern Codec',
    shortLabel: 'AV1',
    group: 'Audio & Codec',
    recommendedBoost: 15,
    badgeVariant: 'primary',
    description: 'Next-gen compact high-efficiency video compression.',
  },
  {
    key: 'hevc',
    label: 'HEVC / x265 Codec',
    shortLabel: 'HEVC x265',
    group: 'Audio & Codec',
    recommendedBoost: 10,
    badgeVariant: 'info',
    description: 'Space-efficient 10-bit H.265 / x265 video stream.',
  },
];

export interface StarterQualityPreset {
  id: string;
  name: string;
  aliases: readonly string[];
  tagline: string;
  badgeVariant: BadgeVariant;
  description: string;
  rungs: string[];
  cutoff: string;
  upgradeAllowed: boolean;
  minCustomScore: number;
  cutoffCustomScore: number | null;
  weights: CustomFormatWeightsMap;
}

export const STARTER_QUALITY_PRESETS: readonly StarterQualityPreset[] = [
  {
    id: 'viet-vip',
    name: 'Vietnamese VIP Preferred',
    aliases: ['vietnamese vip preferred'],
    tagline: 'FSHARE VIP & VIET AUDIO',
    badgeVariant: 'vip',
    description:
      'Prioritizes Fshare VIP, VietDub (+100), VietSub (+80), and 4K Dolby Vision / HDR editions from 720p up to 4K Blu-ray.',
    rungs: [
      'WEBRip-720p',
      'WEB-DL-720p',
      'BluRay-720p',
      'WEBRip-1080p',
      'WEB-DL-1080p',
      'BluRay-1080p',
      'Remux-1080p',
      'WEBRip-2160p',
      'WEB-DL-2160p',
      'BluRay-2160p',
      'Remux-2160p',
    ],
    cutoff: 'BluRay-2160p',
    upgradeAllowed: true,
    minCustomScore: 0,
    cutoffCustomScore: null,
    weights: {
      viet_dub: 100,
      viet_sub: 80,
      dolby_vision: 50,
      hdr10_plus: 35,
      hdr: 30,
      av1: 10,
      hevc: 10,
      atmos: 15,
    },
  },
  {
    id: 'uhd-4k-remux',
    name: '4K UHD HDR / Remux',
    aliases: ['ultra-hd 4k', '4k uhd hdr / remux'],
    tagline: 'HOME THEATER 4K',
    badgeVariant: 'purple',
    description:
      '1080p fallback upgrading automatically to 4K WEB-DL, Blu-ray, and lossless Remux with Dolby Vision & Atmos priority.',
    rungs: [
      'WEB-DL-1080p',
      'BluRay-1080p',
      'Remux-1080p',
      'WEBRip-2160p',
      'WEB-DL-2160p',
      'BluRay-2160p',
      'Remux-2160p',
    ],
    cutoff: 'Remux-2160p',
    upgradeAllowed: true,
    minCustomScore: 0,
    cutoffCustomScore: null,
    weights: {
      viet_dub: 0,
      viet_sub: 0,
      dolby_vision: 50,
      hdr10_plus: 35,
      hdr: 30,
      av1: 15,
      hevc: 15,
      atmos: 25,
    },
  },
  {
    id: 'hd-1080p-web',
    name: '1080p High Quality WEB-DL',
    aliases: ['standard 1080p', '1080p high quality web-dl', '1080p high-quality web & blu-ray'],
    tagline: 'BALANCED 1080P',
    badgeVariant: 'primary',
    description:
      'Crisp 1080p streaming & Blu-ray editions without giant 60 GB 4K files. Upgrades 720p copies until BluRay-1080p.',
    rungs: [
      'HDTV-720p',
      'WEBRip-720p',
      'WEB-DL-720p',
      'BluRay-720p',
      'HDTV-1080p',
      'WEBRip-1080p',
      'WEB-DL-1080p',
      'BluRay-1080p',
      'Remux-1080p',
    ],
    cutoff: 'BluRay-1080p',
    upgradeAllowed: true,
    minCustomScore: 0,
    cutoffCustomScore: null,
    weights: {
      viet_dub: 0,
      viet_sub: 0,
      dolby_vision: 25,
      hdr10_plus: 20,
      hdr: 20,
      av1: 10,
      hevc: 10,
      atmos: 15,
    },
  },
  {
    id: 'space-saver-x265',
    name: 'Space Saver x265 / AV1',
    aliases: ['space saver x265', 'space-saver modern codec (hevc / av1)'],
    tagline: 'COMPACT STORAGE',
    badgeVariant: 'info',
    description:
      'Keeps disk usage small on NAS or laptops by strongly boosting AV1 (+45) and HEVC/x265 (+35) 720p–1080p releases.',
    rungs: [
      'WEBRip-720p',
      'WEB-DL-720p',
      'BluRay-720p',
      'WEBRip-1080p',
      'WEB-DL-1080p',
      'BluRay-1080p',
    ],
    cutoff: 'WEB-DL-1080p',
    upgradeAllowed: true,
    minCustomScore: 0,
    cutoffCustomScore: null,
    weights: {
      viet_dub: 0,
      viet_sub: 0,
      dolby_vision: 0,
      hdr10_plus: 0,
      hdr: 15,
      av1: 45,
      hevc: 35,
      atmos: 10,
    },
  },
];

export function zeroCustomWeights(): CustomFormatWeightsMap {
  return {
    viet_dub: 0,
    viet_sub: 0,
    dolby_vision: 0,
    hdr10_plus: 0,
    hdr: 0,
    av1: 0,
    hevc: 0,
    atmos: 0,
  };
}

function normRungToken(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]/g, '');
}

const RUNG_BY_TOKEN: Record<string, QualityRungDef | undefined> = (() => {
  const map: Record<string, QualityRungDef | undefined> = {};
  for (const r of QUALITY_RUNG_CATALOG) {
    map[normRungToken(r.id)] = r;
    map[normRungToken(r.label)] = r;
  }
  const aliases: readonly [string, string][] = [
    ['480p', 'WEB-DL-480p'],
    ['720p', 'WEB-DL-720p'],
    ['1080p', 'WEB-DL-1080p'],
    ['2160p', 'WEB-DL-2160p'],
    ['4k', 'WEB-DL-2160p'],
    ['uhd', 'WEB-DL-2160p'],
    ['bluray1080premux', 'Remux-1080p'],
    ['bluray2160premux', 'Remux-2160p'],
  ];
  for (const [alias, target] of aliases) {
    const found = QUALITY_RUNG_CATALOG.find((r) => r.id === target);
    if (found) map[alias] = found;
  }
  return map;
})();

const CF_KEY_ALIASES: Record<string, CustomFormatWeightKey> = Object.fromEntries(
  (
    [
      ['viet_dub', ['viet_dub', 'vietdub', 'longtieng', 'thuyetminh']],
      ['viet_sub', ['viet_sub', 'vietsub', 'phude']],
      ['dolby_vision', ['dolby_vision', 'dolbyvision', 'dv', 'dovi']],
      ['hdr10_plus', ['hdr10_plus', 'hdr10plus', 'hdr10+']],
      ['hdr', ['hdr', 'hdr10']],
      ['av1', ['av1']],
      ['hevc', ['hevc', 'x265', 'h265']],
      ['atmos', ['atmos', 'dolbyatmos']],
    ] as const
  ).flatMap(([key, names]) => names.map((n) => [n, key])),
);

export function resolveCanonicalRungId(raw: string): string | null {
  return RUNG_BY_TOKEN[normRungToken(raw)]?.id ?? null;
}

export function findStarterPreset(name: string): StarterQualityPreset | null {
  const clean = name.trim().toLowerCase();
  return (
    STARTER_QUALITY_PRESETS.find(
      (p) => p.name.toLowerCase() === clean || p.aliases.includes(clean),
    ) ?? null
  );
}

export interface ParsedQualityProfileModel {
  id: number;
  name: string;
  rungs: string[];
  cutoff: string;
  upgradeAllowed: boolean;
  minCustomScore: number;
  cutoffCustomScore: number | null;
  weights: CustomFormatWeightsMap;
  customFormats: CustomFormatRuleDto[];
  matchedPreset: StarterQualityPreset | null;
}

export function parseQualityProfileModel(
  dto: QualityProfileDto,
  rulesDto?: ProfileScoringRulesDto | null,
): ParsedQualityProfileModel {
  const matchedPreset = findStarterPreset(dto.name);
  const rungs: string[] = [];
  let legacyMeta = false;
  let parsedCutoff: string | null = null;
  let parsedUpgrade: boolean | null = null;
  const legacyWeights = zeroCustomWeights();

  for (const rawItem of dto.items) {
    const trimmed = rawItem.trim();
    if (!trimmed) continue;
    if (trimmed.startsWith('@cutoff:')) {
      legacyMeta = true;
      const target = trimmed.slice('@cutoff:'.length).trim();
      parsedCutoff = resolveCanonicalRungId(target) ?? target;
      continue;
    }
    if (trimmed.startsWith('@upgrade:')) {
      legacyMeta = true;
      const flag = trimmed.slice('@upgrade:'.length).trim().toLowerCase();
      parsedUpgrade = flag !== '0' && flag !== 'false' && flag !== 'off';
      continue;
    }
    if (trimmed.startsWith('@cf:')) {
      legacyMeta = true;
      const payload = trimmed.slice('@cf:'.length).trim();
      if (payload === 'none') continue;
      const eqIdx = payload.indexOf('=');
      if (eqIdx > 0) {
        const rawKey = payload.slice(0, eqIdx).trim().toLowerCase();
        const rawVal = Number.parseInt(payload.slice(eqIdx + 1).trim(), 10);
        const cfKey = CF_KEY_ALIASES[rawKey] ?? CF_KEY_ALIASES[normRungToken(rawKey)];
        if (cfKey && Number.isFinite(rawVal)) legacyWeights[cfKey] = rawVal;
      }
      continue;
    }
    const canonicalRung = resolveCanonicalRungId(trimmed);
    if (canonicalRung) {
      if (!rungs.includes(canonicalRung)) rungs.push(canonicalRung);
    }
  }

  const effectiveRungs =
    rungs.length > 0
      ? rungs
      : matchedPreset
        ? [...matchedPreset.rungs]
        : [...STARTER_QUALITY_PRESETS[2]!.rungs];

  const rulesCutoff = rulesDto?.cutoff_quality
    ? (resolveCanonicalRungId(rulesDto.cutoff_quality) ?? rulesDto.cutoff_quality)
    : null;

  const fallbackCutoff =
    matchedPreset && effectiveRungs.includes(matchedPreset.cutoff)
      ? matchedPreset.cutoff
      : (effectiveRungs[effectiveRungs.length - 1] ?? 'WEB-DL-1080p');

  const cutoff =
    rulesCutoff && effectiveRungs.includes(rulesCutoff)
      ? rulesCutoff
      : parsedCutoff && effectiveRungs.includes(parsedCutoff)
        ? parsedCutoff
        : fallbackCutoff;

  const upgradeAllowed =
    rulesDto !== undefined && rulesDto !== null
      ? rulesDto.upgrade_allowed
      : parsedUpgrade !== null
        ? parsedUpgrade
        : (matchedPreset?.upgradeAllowed ?? true);

  const weights: CustomFormatWeightsMap =
    rulesDto !== undefined && rulesDto !== null
      ? {
          viet_dub: rulesDto.viet_dub,
          viet_sub: rulesDto.viet_sub,
          dolby_vision: rulesDto.dolby_vision,
          hdr10_plus: rulesDto.hdr10_plus,
          hdr: rulesDto.hdr,
          av1: rulesDto.av1,
          hevc: rulesDto.hevc,
          atmos: rulesDto.atmos,
        }
      : legacyMeta
        ? legacyWeights
        : matchedPreset
          ? { ...matchedPreset.weights }
          : { ...STARTER_QUALITY_PRESETS[2]!.weights };

  return {
    id: dto.id,
    name: dto.name,
    rungs: effectiveRungs,
    cutoff,
    upgradeAllowed,
    minCustomScore: rulesDto?.min_custom_score ?? 0,
    cutoffCustomScore: rulesDto?.cutoff_custom_score ?? null,
    weights,
    customFormats: rulesDto?.custom_formats ? [...rulesDto.custom_formats] : [],
    matchedPreset,
  };
}

export function encodeQualityProfileItems(
  rungs: readonly string[],
  cutoff: string,
  upgradeAllowed: boolean,
  weights: CustomFormatWeightsMap,
): string[] {
  const validCutoff = rungs.includes(cutoff) ? cutoff : (rungs[rungs.length - 1] ?? 'WEB-DL-1080p');
  const cfTokens = CUSTOM_FORMAT_TRAITS.filter((cf) => weights[cf.key] !== 0).map(
    (cf) => `@cf:${cf.key}=${Math.trunc(weights[cf.key])}`,
  );
  return [
    `@cutoff:${validCutoff}`,
    `@upgrade:${upgradeAllowed ? '1' : '0'}`,
    ...(cfTokens.length > 0 ? cfTokens : ['@cf:none']),
    ...rungs,
  ];
}

export function buildScoringRulesPayload(
  profileId: number,
  name: string,
  cutoff: string,
  upgradeAllowed: boolean,
  minCustomScore: number,
  cutoffCustomScore: number | null,
  weights: CustomFormatWeightsMap,
  customFormats: readonly CustomFormatRuleDto[],
): ProfileScoringRulesDto {
  return {
    id: profileId,
    name: name.trim(),
    cutoff_quality: cutoff,
    upgrade_allowed: upgradeAllowed,
    min_custom_score: Math.trunc(minCustomScore || 0),
    cutoff_custom_score:
      cutoffCustomScore !== null && Number.isFinite(cutoffCustomScore)
        ? Math.trunc(cutoffCustomScore)
        : null,
    viet_dub: Math.trunc(weights.viet_dub || 0),
    viet_sub: Math.trunc(weights.viet_sub || 0),
    dolby_vision: Math.trunc(weights.dolby_vision || 0),
    hdr10_plus: Math.trunc(weights.hdr10_plus || 0),
    hdr: Math.trunc(weights.hdr || 0),
    av1: Math.trunc(weights.av1 || 0),
    hevc: Math.trunc(weights.hevc || 0),
    atmos: Math.trunc(weights.atmos || 0),
    custom_formats: [...customFormats],
  };
}

export function summarizeQualityProfile(input: {
  rungs: readonly string[];
  cutoff: string;
  upgradeAllowed: boolean;
  weights: CustomFormatWeightsMap;
  customFormatsCount?: number;
}): string {
  if (input.rungs.length === 0) {
    return 'Select at least one resolution tier below so Flasharr knows which releases to accept.';
  }
  const orderedDefs = QUALITY_RUNG_CATALOG.filter((r) => input.rungs.includes(r.id));
  const lowest = orderedDefs[0]?.label ?? input.rungs[0]!;
  const highest =
    orderedDefs[orderedDefs.length - 1]?.label ?? input.rungs[input.rungs.length - 1]!;
  const rangeText = lowest === highest ? lowest : `${lowest} up to ${highest}`;

  const activeBoosts = CUSTOM_FORMAT_TRAITS.filter((t) => input.weights[t.key] > 0)
    .sort((a, b) => input.weights[b.key] - input.weights[a.key])
    .slice(0, 3)
    .map((t) => `${t.shortLabel} (+${input.weights[t.key]})`);

  const boostClause = activeBoosts.length > 0 ? `, boosts ${activeBoosts.join(', ')}` : '';
  const trashClause =
    input.customFormatsCount && input.customFormatsCount > 0
      ? ` with ${input.customFormatsCount} TRaSH custom format ${input.customFormatsCount === 1 ? 'rule' : 'rules'}`
      : '';
  const cutoffDef = QUALITY_RUNG_CATALOG.find((r) => r.id === input.cutoff);
  const cutoffLabel = cutoffDef?.label ?? input.cutoff;
  const upgradeClause = input.upgradeAllowed
    ? `, and keeps upgrading existing files until ${cutoffLabel}.`
    : ', and keeps the first accepted file on disk without further upgrades.';

  return `Accepts ${rangeText}${boostClause}${trashClause}${upgradeClause}`;
}

export interface TrashPackSummary {
  boosts: CustomFormatRuleDto[];
  blocks: CustomFormatRuleDto[];
}

export function summarizeTrashPackRules(pack: Pick<TrashGuidePackDto, 'rules'>): TrashPackSummary {
  const boosts: CustomFormatRuleDto[] = [];
  const blocks: CustomFormatRuleDto[] = [];
  for (const rule of pack.rules) {
    if (rule.score < 0) blocks.push(rule);
    else boosts.push(rule);
  }
  boosts.sort((a, b) => b.score - a.score);
  blocks.sort((a, b) => a.score - b.score);
  return { boosts, blocks };
}
