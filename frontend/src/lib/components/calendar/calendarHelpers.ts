import type { CalendarEntry } from '$lib/stores/arr';

export interface CalendarDisplayItem {
  key: string;
  kind: 'movie' | 'episode' | 'season_batch';
  title: string;
  code: string;
  subtitle: string | null;
  tooltip: string;
  episodeCount: number;
  acquiredCount: number;
  allAcquired: boolean;
  partialAcquired: boolean;
  primaryEntry: CalendarEntry;
}

function pad2(n: number): string {
  return String(Math.max(0, Math.trunc(n))).padStart(2, '0');
}

function isMovieEntry(entry: CalendarEntry): boolean {
  return entry.mediaKind === 'movie' || (entry.seasonNumber <= 0 && entry.episodeNumber <= 0);
}

/**
 * Formats one or more episodes from the same season into a compact code:
 * - `[1]` -> `S02E01`
 * - `[1..8]` -> `S02E01→S02E08`
 * - `[1,2,3,6,7]` -> `S02E01→E03, E06→E07`
 * - `[1,5]` -> `S02E01, E05`
 */
export function formatEpisodeRangeCode(season: number, episodes: number[]): string {
  const uniqueSorted = [...new Set(episodes.filter((n) => Number.isFinite(n) && n >= 0))]
    .map((n) => Math.trunc(n))
    .sort((a, b) => a - b);

  const sPrefix = `S${pad2(season)}`;
  if (uniqueSorted.length === 0) return sPrefix;
  if (uniqueSorted.length === 1) return `${sPrefix}E${pad2(uniqueSorted[0])}`;

  const runs: Array<[number, number]> = [];
  let start = uniqueSorted[0];
  let end = uniqueSorted[0];

  for (let i = 1; i < uniqueSorted.length; i += 1) {
    const ep = uniqueSorted[i];
    if (ep === end + 1) {
      end = ep;
    } else {
      runs.push([start, end]);
      start = ep;
      end = ep;
    }
  }
  runs.push([start, end]);

  if (runs.length === 1) {
    const [a, b] = runs[0];
    return `${sPrefix}E${pad2(a)}→${sPrefix}E${pad2(b)}`;
  }

  return runs
    .map(([a, b], idx) => {
      const lead = idx === 0 ? `${sPrefix}E${pad2(a)}` : `E${pad2(a)}`;
      return a === b ? lead : `${lead}→E${pad2(b)}`;
    })
    .join(', ');
}

function seriesGroupIdentity(entry: CalendarEntry): string {
  if (entry.seriesId) return `sid:${entry.seriesId}`;
  if (entry.tvdbId) return `tvdb:${entry.tvdbId}`;
  if (entry.tmdbId) return `tmdb:${entry.tmdbId}`;
  const rawTitle = (entry.series?.title || entry.title || 'unknown').trim().toLowerCase();
  return `title:${rawTitle}`;
}

/**
 * Groups episodes from the same series & season airing on the same day into
 * a single Calendar row/card while preserving first-seen order.
 */
export function groupCalendarDayEntries(
  dateStr: string,
  entries: CalendarEntry[],
): CalendarDisplayItem[] {
  const buckets: Array<
    | { kind: 'movie'; entry: CalendarEntry; index: number }
    | { kind: 'series'; key: string; entries: CalendarEntry[] }
  > = [];
  const seriesBucketMap = new Map<string, { kind: 'series'; key: string; entries: CalendarEntry[] }>();

  for (let i = 0; i < entries.length; i += 1) {
    const entry = entries[i];
    if (isMovieEntry(entry)) {
      buckets.push({ kind: 'movie', entry, index: i });
      continue;
    }
    const groupKey = `${seriesGroupIdentity(entry)}:s:${entry.seasonNumber}`;
    const existing = seriesBucketMap.get(groupKey);
    if (existing) {
      existing.entries.push(entry);
    } else {
      const bucket: { kind: 'series'; key: string; entries: CalendarEntry[] } = {
        kind: 'series',
        key: groupKey,
        entries: [entry],
      };
      seriesBucketMap.set(groupKey, bucket);
      buckets.push(bucket);
    }
  }

  return buckets.map((bucket) => {
    if (bucket.kind === 'movie') {
      const entry = bucket.entry;
      const title = entry.series?.title || entry.title || 'Unknown';
      return {
        key: `${dateStr}:movie:${entry.id ?? bucket.index}`,
        kind: 'movie',
        title,
        code: 'MOVIE',
        subtitle: null,
        tooltip: title,
        episodeCount: 1,
        acquiredCount: entry.hasFile ? 1 : 0,
        allAcquired: entry.hasFile,
        partialAcquired: false,
        primaryEntry: entry,
      };
    }

    const sorted = [...bucket.entries].sort((a, b) => a.episodeNumber - b.episodeNumber);
    const primary = sorted[0];
    const title = primary.series?.title || primary.title || 'Unknown';
    const season = primary.seasonNumber;
    const episodeCount = sorted.length;
    const acquiredCount = sorted.filter((e) => e.hasFile).length;
    const allAcquired = acquiredCount === episodeCount;
    const partialAcquired = acquiredCount > 0 && acquiredCount < episodeCount;

    if (episodeCount === 1) {
      const code = formatEpisodeRangeCode(season, [primary.episodeNumber]);
      const subtitle =
        primary.title && primary.series?.title && primary.title !== primary.series.title
          ? primary.title
          : null;
      return {
        key: `${dateStr}:${bucket.key}:${primary.id ?? primary.episodeNumber}`,
        kind: 'episode',
        title,
        code,
        subtitle,
        tooltip: subtitle ? `${title} · ${code} · ${subtitle}` : `${title} · ${code}`,
        episodeCount: 1,
        acquiredCount,
        allAcquired,
        partialAcquired: false,
        primaryEntry: primary,
      };
    }

    const code = formatEpisodeRangeCode(
      season,
      sorted.map((e) => e.episodeNumber),
    );
    const subtitle = partialAcquired
      ? `Season ${season} · ${acquiredCount}/${episodeCount} on disk`
      : `Season ${season} · ${episodeCount} episodes`;

    const lines = sorted.slice(0, 10).map((e) => {
      const epCode = `S${pad2(e.seasonNumber)}E${pad2(e.episodeNumber)}`;
      return e.title && e.title !== title ? `${epCode} · ${e.title}` : epCode;
    });
    if (sorted.length > 10) {
      lines.push(`+${sorted.length - 10} more`);
    }

    return {
      key: `${dateStr}:${bucket.key}`,
      kind: 'season_batch',
      title,
      code,
      subtitle,
      tooltip: [`${title} — ${code} (${subtitle})`, ...lines].join('\n'),
      episodeCount,
      acquiredCount,
      allAcquired,
      partialAcquired,
      primaryEntry: primary,
    };
  });
}
