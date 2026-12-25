import { describe, expect, it } from 'vitest';
import type { CalendarEntry } from '$lib/stores/arr';
import { formatEpisodeRangeCode, groupCalendarDayEntries } from './calendarHelpers';

function ep(
  id: number,
  seriesId: number,
  seriesTitle: string,
  seasonNumber: number,
  episodeNumber: number,
  hasFile = false,
  title?: string,
): CalendarEntry {
  return {
    id,
    seriesId,
    seasonNumber,
    episodeNumber,
    hasFile,
    mediaKind: 'series',
    title: title ?? `Episode ${episodeNumber}`,
    series: { id: seriesId, title: seriesTitle },
  };
}

describe('calendarHelpers episode range formatting', () => {
  it('formats single, contiguous, and non-contiguous runs compactly', () => {
    expect(formatEpisodeRangeCode(2, [1])).toBe('S02E01');
    expect(formatEpisodeRangeCode(2, [8, 3, 1, 2, 4, 5, 6, 7])).toBe('S02E01→S02E08');
    expect(formatEpisodeRangeCode(2, [1, 2, 3, 6, 7])).toBe('S02E01→E03, E06→E07');
    expect(formatEpisodeRangeCode(2, [1, 5])).toBe('S02E01, E05');
  });
});

describe('groupCalendarDayEntries', () => {
  it('collapses a full season drop into one item with range code and episode count', () => {
    const entries = Array.from({ length: 8 }, (_, idx) =>
      ep(100 + idx, 42, '3 Body Problem', 2, idx + 1, false, `Chapter ${idx + 1}`),
    );
    const grouped = groupCalendarDayEntries('2026-12-24', entries);
    expect(grouped).toHaveLength(1);
    expect(grouped[0].kind).toBe('season_batch');
    expect(grouped[0].title).toBe('3 Body Problem');
    expect(grouped[0].code).toBe('S02E01→S02E08');
    expect(grouped[0].subtitle).toBe('Season 2 · 8 episodes');
    expect(grouped[0].episodeCount).toBe(8);
    expect(grouped[0].allAcquired).toBe(false);
    expect(grouped[0].partialAcquired).toBe(false);
    expect(grouped[0].tooltip).toContain('S02E01 · Chapter 1');
  });

  it('tracks partial and complete acquisition states on grouped drops', () => {
    const partial = groupCalendarDayEntries('2026-12-24', [
      ep(1, 42, '3 Body Problem', 2, 1, true),
      ep(2, 42, '3 Body Problem', 2, 2, true),
      ep(3, 42, '3 Body Problem', 2, 3, true),
      ep(4, 42, '3 Body Problem', 2, 4, false),
    ]);
    expect(partial[0].partialAcquired).toBe(true);
    expect(partial[0].allAcquired).toBe(false);
    expect(partial[0].subtitle).toBe('Season 2 · 3/4 on disk');

    const complete = groupCalendarDayEntries('2026-12-24', [
      ep(1, 42, '3 Body Problem', 2, 1, true),
      ep(2, 42, '3 Body Problem', 2, 2, true),
    ]);
    expect(complete[0].allAcquired).toBe(true);
    expect(complete[0].partialAcquired).toBe(false);
    expect(complete[0].subtitle).toBe('Season 2 · 2 episodes');
  });

  it('keeps distinct seasons and movies separated', () => {
    const entries: CalendarEntry[] = [
      ep(1, 42, '3 Body Problem', 1, 1),
      ep(2, 42, '3 Body Problem', 2, 1),
      ep(3, 42, '3 Body Problem', 2, 2),
      {
        id: 99,
        seriesId: 0,
        tmdbId: 550,
        seasonNumber: 0,
        episodeNumber: 0,
        hasFile: true,
        mediaKind: 'movie',
        title: 'Dune',
      },
    ];
    const grouped = groupCalendarDayEntries('2026-12-24', entries);
    expect(grouped).toHaveLength(3);
    expect(grouped[0].kind).toBe('episode');
    expect(grouped[0].code).toBe('S01E01');
    expect(grouped[1].kind).toBe('season_batch');
    expect(grouped[1].code).toBe('S02E01→S02E02');
    expect(grouped[2].kind).toBe('movie');
    expect(grouped[2].code).toBe('MOVIE');
  });
});
