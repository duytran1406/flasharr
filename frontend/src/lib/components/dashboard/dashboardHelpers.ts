import type { CalendarEntry } from '$lib/stores/arr';
import type { DownloadTask } from '$lib/stores/downloads.svelte';
import type { SystemDoctorReportDto } from '$lib/api/generated/SystemDoctorReportDto';

export interface HeroDiscoveryItem {
  id: number | null;
  title: string;
  backdrop_path: string | null;
  poster_path: string | null;
  vote_average: number | null;
  release_date: string;
  overview: string;
  media_type: 'movie' | 'tv';
}

export type SystemSubStatusTone = 'success' | 'warning' | 'danger' | 'muted';

export interface SystemSubStatusItem {
  key: 'fshare' | 'debrid' | 'integrations' | 'stremio';
  label: string;
  value: string;
  tone: SystemSubStatusTone;
}

export interface SystemStatusSummary {
  label: 'Healthy' | 'Warning' | 'Degraded' | 'Setup';
  tone: 'success' | 'warning' | 'danger' | 'default';
  okChecks: number;
  totalChecks: number;
  items: SystemSubStatusItem[];
}

export interface ParsedQueueMedia {
  cleanTitle: string;
  year: number | null;
  episodeTag: string | null;
  kind: 'movie' | 'tv';
  monogram: string;
}

export interface WeekDaySlot {
  key: string;
  weekday: string;
  shortWeekday: string;
  dayNum: number;
  isToday: boolean;
  count: number;
  allReady: boolean;
}

export interface CalendarDayGroup {
  dateKey: string;
  heading: string;
  dateCaption: string;
  isToday: boolean;
  isTomorrow: boolean;
  isPast: boolean;
  items: CalendarEntry[];
}

export interface ProviderSummaryView {
  headline: string;
  subline: string;
  statusTag: string;
  tone: 'ready' | 'warn' | 'idle';
}

const RELEASE_STOP_TOKEN_RE =
  /\b(2160p|1080p|720p|576p|480p|4k|uhd|bluray|blu-ray|bdrip|brrip|remux|web-dl|webdl|webrip|hdtv|dvdrip|amzn|nf|atvp|dsnp|hmax|hevc|x265|h265|x264|h264|av1|ddp?5\.?1|dd\+5\.?1|truehd|atmos|dts|aac|hdr10\+?|dv|dovi|proper|repack)\b/i;

const EPISODE_TOKEN_RE = /\bS(\d{1,2})E(\d{1,3})\b|\bSeason[\s._-]*(\d{1,2})\b/i;
const YEAR_TOKEN_RE = /\b(19\d{2}|20\d{2})\b/;

export function makeMonogram(title: string): string {
  const words = title
    .replace(/[^a-zA-Z0-9\s]/g, ' ')
    .trim()
    .split(/\s+/)
    .filter((w) => w.length > 0 && !/^(the|a|an|to|of|in|on|at)$/i.test(w));
  if (words.length >= 2) {
    return `${words[0]![0] ?? ''}${words[1]![0] ?? ''}`.toUpperCase();
  }
  if (words.length === 1) {
    return words[0]!.slice(0, 2).toUpperCase();
  }
  return 'FL';
}

export function normalizeMediaLookupKey(title: string): string {
  return title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();
}

/**
 * Extracts a clean display title, year, `SxxExx` tag, and `movie` | `tv` kind
 * from a raw release filename or correlated `DownloadTask`.
 */
export function parseQueueMediaInfo(
  task: Pick<DownloadTask, 'filename' | 'tmdb_title' | 'media_type' | 'tmdb_id' | 'tvdb_id'>,
): ParsedQueueMedia {
  const rawBase = (task.filename || 'Untitled')
    .replace(/\.(mkv|mp4|avi|mov|ts|m4v|rar|zip|torrent|part)$/i, '')
    .replace(/[._]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();

  let episodeTag: string | null = null;
  const epMatch = rawBase.match(EPISODE_TOKEN_RE);
  if (epMatch) {
    if (epMatch[1] && epMatch[2]) {
      episodeTag = `S${epMatch[1].padStart(2, '0')}E${epMatch[2].padStart(2, '0')}`;
    } else if (epMatch[3]) {
      episodeTag = `S${epMatch[3].padStart(2, '0')}`;
    }
  }

  const kind: 'movie' | 'tv' =
    task.media_type === 'tv' || task.tvdb_id != null || episodeTag !== null ? 'tv' : 'movie';

  if (task.tmdb_title?.trim()) {
    const clean = task.tmdb_title.trim();
    const yearMatch = rawBase.match(YEAR_TOKEN_RE);
    return {
      cleanTitle: clean,
      year: yearMatch ? Number(yearMatch[1]) : null,
      episodeTag,
      kind,
      monogram: makeMonogram(clean),
    };
  }

  // Cut at the earliest episode marker, year (when followed by release tags), or technical stop token.
  let working = rawBase;
  let detectedYear: number | null = null;

  if (epMatch && epMatch.index !== undefined && epMatch.index > 1) {
    working = working.slice(0, epMatch.index).trim();
  }

  const stopMatch = working.match(RELEASE_STOP_TOKEN_RE);
  if (stopMatch && stopMatch.index !== undefined && stopMatch.index > 1) {
    working = working.slice(0, stopMatch.index).trim();
  }

  // Extract trailing release year like "How to Rob a Bank 2026" or "Movie (2024)"
  const trailingYear = working.match(/^(.*?)[(\s-]+(19\d{2}|20\d{2})\)?$/);
  if (trailingYear && trailingYear[1]!.trim().length >= 2) {
    working = trailingYear[1]!.trim();
    detectedYear = Number(trailingYear[2]);
  } else {
    const anyYear = rawBase.match(YEAR_TOKEN_RE);
    if (anyYear) detectedYear = Number(anyYear[1]);
  }

  const cleanTitle = working.replace(/[-([{]+$/, '').trim() || rawBase || 'Untitled';
  return {
    cleanTitle,
    year: kind === 'movie' ? detectedYear : null,
    episodeTag,
    kind,
    monogram: makeMonogram(cleanTitle),
  };
}

export function localDateKey(date: Date): string {
  const yyyy = date.getFullYear();
  const mm = String(date.getMonth() + 1).padStart(2, '0');
  const dd = String(date.getDate()).padStart(2, '0');
  return `${yyyy}-${mm}-${dd}`;
}

export function entryDateKey(airDateUtc?: string): string | null {
  if (!airDateUtc) return null;
  const parsed = new Date(airDateUtc);
  if (Number.isNaN(parsed.getTime())) return null;
  return localDateKey(parsed);
}

/** Builds a 7-day strip starting at `baseDate` (Today + 6 days) with release counts. */
export function buildCalendarWeekStrip(
  entries: CalendarEntry[],
  baseDate: Date = new Date(),
): WeekDaySlot[] {
  const counts = new Map<string, { total: number; ready: number }>();
  for (const entry of entries) {
    const key = entryDateKey(entry.airDateUtc);
    if (!key) continue;
    const prev = counts.get(key) ?? { total: 0, ready: 0 };
    counts.set(key, {
      total: prev.total + 1,
      ready: prev.ready + (entry.hasFile ? 1 : 0),
    });
  }

  const slots: WeekDaySlot[] = [];
  const start = new Date(baseDate.getFullYear(), baseDate.getMonth(), baseDate.getDate());
  for (let offset = 0; offset < 7; offset += 1) {
    const day = new Date(start);
    day.setDate(start.getDate() + offset);
    const key = localDateKey(day);
    const shortWeekday = day
      .toLocaleDateString('en-US', { weekday: 'short' })
      .slice(0, 3)
      .toUpperCase();
    const weekday = offset === 0 ? 'Today' : day.toLocaleDateString('en-US', { weekday: 'short' });
    const stat = counts.get(key) ?? { total: 0, ready: 0 };
    slots.push({
      key,
      weekday,
      shortWeekday,
      dayNum: day.getDate(),
      isToday: offset === 0,
      count: stat.total,
      allReady: stat.total > 0 && stat.ready === stat.total,
    });
  }
  return slots;
}

export function formatRelativeAirDay(airDateUtc?: string, baseDate: Date = new Date()): string {
  if (!airDateUtc) return 'TBA';
  const parsed = new Date(airDateUtc);
  if (Number.isNaN(parsed.getTime())) return 'TBA';

  const today = new Date(baseDate.getFullYear(), baseDate.getMonth(), baseDate.getDate());
  const target = new Date(parsed.getFullYear(), parsed.getMonth(), parsed.getDate());
  const diffDays = Math.round((target.getTime() - today.getTime()) / 86_400_000);

  if (diffDays === 0) return 'Today';
  if (diffDays === 1) return 'Tomorrow';
  if (diffDays > 1 && diffDays < 7) {
    return parsed.toLocaleDateString('en-US', { weekday: 'short', day: 'numeric' });
  }
  return parsed.toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
}

export function formatCalendarEntryCode(entry: CalendarEntry): string {
  if (entry.mediaKind === 'movie') {
    return entry.year ? `MOVIE · ${entry.year}` : 'MOVIE';
  }
  if (entry.episodeResolved === false) {
    return 'NEW EP';
  }
  if (entry.seasonNumber <= 0) {
    return 'SPECIAL';
  }
  return `S${String(entry.seasonNumber).padStart(2, '0')}E${String(entry.episodeNumber).padStart(2, '0')}`;
}

export function groupCalendarByDate(
  entries: CalendarEntry[],
  baseDate: Date = new Date(),
): CalendarDayGroup[] {
  const today = new Date(baseDate.getFullYear(), baseDate.getMonth(), baseDate.getDate());
  const buckets = new Map<string, { date: Date; items: CalendarEntry[] }>();

  for (const entry of entries) {
    if (!entry.airDateUtc) continue;
    const parsed = new Date(entry.airDateUtc);
    if (Number.isNaN(parsed.getTime())) continue;
    const day = new Date(parsed.getFullYear(), parsed.getMonth(), parsed.getDate());
    const key = localDateKey(day);
    const existing = buckets.get(key);
    if (existing) {
      existing.items.push(entry);
    } else {
      buckets.set(key, { date: day, items: [entry] });
    }
  }

  return Array.from(buckets.entries())
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([dateKey, { date, items }]) => {
      const diffDays = Math.round((date.getTime() - today.getTime()) / 86_400_000);
      const dateCaption = date
        .toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
        .toUpperCase();
      let heading: string;
      if (diffDays === 0) heading = 'TODAY';
      else if (diffDays === 1) heading = 'TOMORROW';
      else if (diffDays === -1) heading = 'YESTERDAY';
      else {
        heading = date
          .toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' })
          .toUpperCase();
      }
      return {
        dateKey,
        heading,
        dateCaption,
        isToday: diffDays === 0,
        isTomorrow: diffDays === 1,
        isPast: diffDays < 0,
        items,
      };
    });
}

const DEBRID_PLUGINS = new Set([
  'torbox',
  'realdebrid',
  'real-debrid',
  'real_debrid',
  'alldebrid',
  'all-debrid',
  'premiumize',
  'debridlink',
]);

const INDEXER_PLUGINS = new Set([
  'prowlarr',
  'torznab',
  'stremio',
  'nyaa',
  '1337x',
  'torrentgalaxy',
]);

function prettyDebridName(plugin: string): string {
  const p = plugin.toLowerCase();
  if (p === 'torbox') return 'TorBox';
  if (p.includes('real')) return 'Real-Debrid';
  if (p.includes('alldebrid')) return 'AllDebrid';
  if (p === 'premiumize') return 'Premiumize';
  return 'Debrid';
}

/**
 * Summarizes Fshare + Debrid + Indexer readiness cleanly for the Accounts card,
 * avoiding false alarm "No VIP / GUEST" warnings when Debrid is active.
 */
export function summarizeDashboardProviders(
  fshare: { email: string; rank: string; expiry: string },
  isFshareVip: boolean,
  instances: Array<{ id: string; plugin: string; name: string; enabled: boolean }>,
  statuses: Record<string, { last_check?: { healthy: boolean } | null }>,
): ProviderSummaryView {
  const enabled = instances.filter((inst) => inst.enabled);
  const debridInstances = enabled.filter((inst) => DEBRID_PLUGINS.has(inst.plugin.toLowerCase()));
  const indexerCount = enabled.filter((inst) =>
    INDEXER_PLUGINS.has(inst.plugin.toLowerCase()),
  ).length;
  const hasFshareAccount = Boolean(fshare.email && fshare.email !== 'No Account');

  const debridNames = [...new Set(debridInstances.map((d) => prettyDebridName(d.plugin)))];
  const healthyDebrid = debridInstances.some((d) => statuses[d.id]?.last_check?.healthy !== false);

  if (hasFshareAccount && isFshareVip) {
    const extras: string[] = [];
    if (debridNames.length > 0) extras.push(debridNames.join(' + '));
    if (fshare.expiry && fshare.expiry !== 'N/A') extras.push(`Exp ${fshare.expiry}`);
    else if (indexerCount > 0) extras.push(`${indexerCount} indexers`);
    return {
      headline: fshare.email,
      subline: extras.length > 0 ? extras.join(' · ') : 'Fshare VIP direct speed enabled',
      statusTag: debridNames.length > 0 ? 'VIP + Debrid' : 'Fshare VIP',
      tone: 'ready',
    };
  }

  if (debridNames.length > 0) {
    const primaryDebrid = debridNames.join(' · ');
    const details: string[] = [];
    if (hasFshareAccount) details.push(`Fshare (${fshare.rank})`);
    if (indexerCount > 0)
      details.push(`${indexerCount} ${indexerCount === 1 ? 'source' : 'sources'}`);
    return {
      headline: `${primaryDebrid} Cloud`,
      subline: details.length > 0 ? details.join(' · ') : 'Cached multi-segment HTTPS ready',
      statusTag: healthyDebrid ? 'Debrid Ready' : 'Check Key',
      tone: healthyDebrid ? 'ready' : 'warn',
    };
  }

  if (hasFshareAccount) {
    return {
      headline: fshare.email,
      subline:
        fshare.expiry && fshare.expiry !== 'N/A'
          ? `${fshare.rank} · Exp ${fshare.expiry}`
          : 'Standard tier · Upgrade to VIP for full speed',
      statusTag: fshare.rank,
      tone: 'warn',
    };
  }

  return {
    headline: 'No host account connected',
    subline:
      indexerCount > 0
        ? `${indexerCount} torrent sources active · Add Fshare or Debrid`
        : 'Connect Fshare VIP or TorBox in Settings',
    statusTag: indexerCount > 0 ? 'Torrent Only' : 'Setup',
    tone: 'idle',
  };
}

/**
 * Round-robin interleaves TMDB trending/popular movie & series lists into a single
 * deduplicated hero carousel sequence without invalid IDs.
 */
export function mixHeroDiscoveryItems(
  lists: ReadonlyArray<readonly HeroDiscoveryItem[]>,
  maxItems = 16,
): HeroDiscoveryItem[] {
  const seen = new Set<string>();
  const out: HeroDiscoveryItem[] = [];
  const maxLen = lists.reduce((max, list) => Math.max(max, list.length), 0);

  for (let idx = 0; idx < maxLen && out.length < maxItems; idx += 1) {
    for (const list of lists) {
      if (out.length >= maxItems) break;
      const item = list[idx];
      if (!item || !item.id || item.id <= 0) continue;
      const key = `${item.media_type}:${item.id}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(item);
    }
  }
  return out;
}

/**
 * Aggregates Fshare, Debrid, Integrations, and Stremio addon health alongside
 * System Doctor checks for the Dashboard System Status panel.
 */
export function summarizeDashboardSystemHealth(
  fshare: { email: string; rank: string; expiry: string },
  isFshareVip: boolean,
  instances: Array<{ id: string; plugin: string; name: string; enabled: boolean }>,
  statuses: Record<string, { last_check?: { healthy: boolean } | null }>,
  doctorReport: SystemDoctorReportDto | null,
): SystemStatusSummary {
  const enabled = instances.filter((inst) => inst.enabled);
  const hasFshareAccount = Boolean(fshare.email && fshare.email !== 'No Account');

  const fshareInstances = enabled.filter((inst) => inst.plugin.toLowerCase() === 'fshare');
  const debridInstances = enabled.filter((inst) => DEBRID_PLUGINS.has(inst.plugin.toLowerCase()));
  const stremioInstances = enabled.filter((inst) => inst.plugin.toLowerCase() === 'stremio');
  const integrationInstances = enabled.filter((inst) => {
    const slug = inst.plugin.toLowerCase();
    return slug !== 'fshare' && slug !== 'stremio' && !DEBRID_PLUGINS.has(slug);
  });

  const healthyCount = (list: typeof enabled) =>
    list.filter((inst) => statuses[inst.id]?.last_check?.healthy !== false).length;

  let fshareItem: SystemSubStatusItem;
  if (fshareInstances.some((inst) => statuses[inst.id]?.last_check?.healthy === false)) {
    fshareItem = { key: 'fshare', label: 'Fshare', value: 'Error', tone: 'danger' };
  } else if (hasFshareAccount && isFshareVip) {
    fshareItem = { key: 'fshare', label: 'Fshare', value: 'VIP', tone: 'success' };
  } else if (hasFshareAccount) {
    fshareItem = {
      key: 'fshare',
      label: 'Fshare',
      value: fshare.rank || 'Standard',
      tone: 'warning',
    };
  } else if (fshareInstances.length > 0) {
    fshareItem = { key: 'fshare', label: 'Fshare', value: 'Connected', tone: 'success' };
  } else {
    fshareItem = { key: 'fshare', label: 'Fshare', value: 'Not set', tone: 'muted' };
  }

  let debridItem: SystemSubStatusItem;
  if (debridInstances.length === 0) {
    debridItem = { key: 'debrid', label: 'Debrid', value: 'Not set', tone: 'muted' };
  } else {
    const ok = healthyCount(debridInstances);
    const total = debridInstances.length;
    if (ok === total) {
      debridItem = {
        key: 'debrid',
        label: 'Debrid',
        value: total === 1 ? `${prettyDebridName(debridInstances[0]!.plugin)} OK` : `${ok}/${total} OK`,
        tone: 'success',
      };
    } else {
      debridItem = {
        key: 'debrid',
        label: 'Debrid',
        value: `${ok}/${total} OK`,
        tone: ok === 0 ? 'danger' : 'warning',
      };
    }
  }

  let integrationsItem: SystemSubStatusItem;
  if (integrationInstances.length === 0) {
    integrationsItem = {
      key: 'integrations',
      label: 'Integrations',
      value: 'Not set',
      tone: 'muted',
    };
  } else {
    const ok = healthyCount(integrationInstances);
    const total = integrationInstances.length;
    integrationsItem = {
      key: 'integrations',
      label: 'Integrations',
      value: `${ok}/${total} Healthy`,
      tone: ok === total ? 'success' : ok === 0 ? 'danger' : 'warning',
    };
  }

  let stremioItem: SystemSubStatusItem;
  if (stremioInstances.length === 0) {
    stremioItem = { key: 'stremio', label: 'Stremio', value: 'Not set', tone: 'muted' };
  } else {
    const ok = healthyCount(stremioInstances);
    const total = stremioInstances.length;
    stremioItem = {
      key: 'stremio',
      label: 'Stremio',
      value: `${ok}/${total} Healthy`,
      tone: ok === total ? 'success' : ok === 0 ? 'danger' : 'warning',
    };
  }

  const items: SystemSubStatusItem[] = [fshareItem, debridItem, integrationsItem, stremioItem];
  const okChecks = doctorReport?.summary.ok ?? 0;
  const totalChecks = doctorReport
    ? doctorReport.summary.ok + doctorReport.summary.warn + doctorReport.summary.fail
    : 0;

  let label: SystemStatusSummary['label'] = 'Setup';
  let tone: SystemStatusSummary['tone'] = 'default';
  if (doctorReport?.overall_status === 'FAIL' || items.some((item) => item.tone === 'danger')) {
    label = 'Degraded';
    tone = 'danger';
  } else if (
    doctorReport?.overall_status === 'WARN' ||
    items.some((item) => item.tone === 'warning')
  ) {
    label = 'Warning';
    tone = 'warning';
  } else if (doctorReport || items.some((item) => item.tone === 'success')) {
    label = 'Healthy';
    tone = 'success';
  }

  return { label, tone, okChecks, totalChecks, items };
}
