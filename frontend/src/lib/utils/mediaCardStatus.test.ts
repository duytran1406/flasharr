import { describe, expect, it } from 'vitest';
import { cardCoverage, cardTransfer, episodeCardStatus, indexCardTransfers, indexEpisodeTransfers, mediaCardStatus } from './mediaCardStatus';
import { mapToSeries, mapToMovie } from '$lib/stores/arr';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';

describe('main media card status backed by v3 truth', () => {
  it('separates ownership from monitoring and release date', () => {
    for (const monitored of [true, false]) {
      const input = { kind: 'movie' as const, library: { monitored, hasFile: true } };
      expect(mediaCardStatus(input).label).toBe(
        `Downloaded · ${monitored ? 'monitored' : 'unmonitored'}`,
      );
      expect(mediaCardStatus({ ...input, releaseDate: '2999-01-01' }).label).toContain(
        'Downloaded',
      );
      expect(mediaCardStatus({ ...input, library: { monitored, hasFile: false } }).label).toBe(
        `Missing · ${monitored ? 'monitored' : 'unmonitored'}`,
      );
    }
    expect(mediaCardStatus({ kind: 'movie', library: null }).label).toBe('Not in library');
    expect(mediaCardStatus({ kind: 'movie' }).label).toBe('Library status unavailable');
    expect(
      mediaCardStatus({
        kind: 'movie',
        library: { monitored: true, hasFile: false },
        releaseDate: '2999-01-01',
      }).label,
    ).toBe('Monitored · unreleased');
    expect(
      mediaCardStatus({
        kind: 'movie',
        library: { monitored: true, hasFile: false, releaseDate: '2999-01-01' },
        releaseDate: '',
      }).label,
    ).toBe('Monitored · unreleased');
  });
  it('uses released regular coverage rather than any file, future episodes or specials', () => {
    const library = {
      monitored: true,
      hasFile: true,
      status: 'continuing',
      episodeCount: 20,
      episodeFileCount: 12,
      coverageEpisodeCount: 10,
      coverageFileCount: 9,
    };
    expect(mediaCardStatus({ kind: 'series', library })).toMatchObject({
      total: 10,
      owned: 9,
      progress: 90,
      label: 'Monitored · incomplete',
      verified: true,
    });
    expect(
      mediaCardStatus({ kind: 'series', library: { ...library, coverageFileCount: 10 } }).label,
    ).toBe('Continuing · fully caught up');
    expect(
      mediaCardStatus({ kind: 'series', library: { ...library, status: 'ended' } }).label,
    ).toBe('Monitored · incomplete');
    expect(
      mediaCardStatus({
        kind: 'series',
        library: { ...library, coverageEpisodeCount: 0, coverageFileCount: 0 },
      }).progress,
    ).toBe(0);
    expect(
      mediaCardStatus({
        kind: 'series',
        library: {
          ...library,
          episodeCount: null,
          episodeFileCount: null,
          coverageEpisodeCount: null,
          coverageFileCount: null,
        },
      }).label,
    ).toContain('coverage unknown');
    expect(cardCoverage({ episodeCount: 10, episodeFileCount: 12 })).toMatchObject({
      progress: 100,
      owned: 12,
      total: 10,
      verified: false,
    });
    expect(
      mediaCardStatus({
        kind: 'series',
        library: { monitored: true, status: 'ended', episodeCount: 10, episodeFileCount: 10 },
      }).label,
    ).toBe('Catalog covered · monitored');
    expect(cardCoverage({ coverageEpisodeCount: 200, coverageFileCount: 199 }).progress).toBe(99);
    expect(cardCoverage({ episodeCount: -1, episodeFileCount: NaN })).toMatchObject({
      total: null,
      owned: null,
      progress: 0,
    });
  });
  it('matches kind and provider IDs, never routes or title substrings', () => {
    const index = indexCardTransfers([
      { state: 'DOWNLOADING', media_kind: 'movie', tmdb_id: 7 },
      { state: 'PAUSED', media_kind: 'series', tmdb_id: 7, tvdb_id: 70 },
      { state: 'QUEUED', media_kind: 'series', tmdb_id: 8, tvdb_id: 80 },
      { state: 'IMPORTING', media_kind: 'series', tmdb_id: 8, tvdb_id: 80 },
      { state: 'FAILED', media_kind: 'movie', tmdb_id: 9 },
      { state: 'COMPLETED', media_kind: 'movie', tmdb_id: 10 },
      { state: 'CANCELLED', media_kind: 'movie', tmdb_id: 11 },
      { state: 'DOWNLOADING', tmdb_id: 12, media_kind: null, media_type: 'movie' } as {
        state: string;
        tmdb_id: number;
        media_kind: null;
      },
      { state: 'DOWNLOADING', media_kind: 'movie', tmdb_id: 1_955_000_111 },
    ]);
    expect(cardTransfer(index, { kind: 'movie', tmdbId: 7 })).toBe('DOWNLOADING');
    expect(cardTransfer(index, { kind: 'series', tmdbId: 7, tvdbId: 70 })).toBe('PAUSED');
    expect(cardTransfer(index, { kind: 'series', tmdbId: 7, tvdbId: 71 })).toBeNull();
    expect(cardTransfer(index, { kind: 'series', tvdbId: 80 })).toBe('IMPORTING');
    expect(cardTransfer(index, { kind: 'movie', tmdbId: 9 })).toBe('FAILED');
    for (const tmdbId of [10, 11, 12, 1_955_000_111])
      expect(cardTransfer(index, { kind: 'movie', tmdbId })).toBeNull();
    expect(
      mediaCardStatus({
        kind: 'movie',
        library: { hasFile: false, monitored: false },
        transfer: 'COMPLETED',
      }).label,
    ).toBe('Missing · unmonitored');
    for (const transfer of ['PAUSED', 'WAITING', 'QUEUED', 'IMPORTING'])
      expect(mediaCardStatus({ kind: 'movie', transfer }).label.toUpperCase()).toBe(transfer);
  });
  it('reports failures, prioritizes live work and suppresses stale failure history', () => {
    const failed = { state: 'FAILED', media_kind: 'movie', tmdb_id: 7, created_at: '2026-01-01' };
    const complete = { ...failed, state: 'COMPLETED', created_at: '2026-01-02' };
    const lookup = (tasks: Parameters<typeof indexCardTransfers>[0]) =>
      cardTransfer(indexCardTransfers(tasks), { kind: 'movie', tmdbId: 7 });
    expect(lookup([failed])).toBe('FAILED');
    expect(mediaCardStatus({ kind: 'movie', transfer: lookup([failed]) })).toMatchObject({
      label: 'Download failed',
      color: 'var(--cui-danger)',
    });
    for (const tasks of [
      [failed, complete],
      [complete, failed],
    ])
      expect(lookup(tasks)).toBeNull();
    const latestFailure = { ...failed, created_at: '2026-01-03' };
    for (const tasks of [
      [latestFailure, complete],
      [complete, latestFailure],
    ])
      expect(lookup(tasks)).toBe('FAILED');
    for (const state of [
      'QUEUED',
      'RESOLVING',
      'STARTING',
      'DOWNLOADING',
      'PLACING',
      'EXTRACTING',
      'IMPORTING',
      'PAUSED',
      'WAITING',
    ]) {
      const live = { ...failed, state, created_at: '2025-01-01' };
      expect(lookup([live, latestFailure, complete])).toBe(state);
      expect(lookup([complete, latestFailure, live])).toBe(state);
    }
    for (const created_at of [undefined, 'invalid', complete.created_at]) {
      const unknownFailure = { ...failed, created_at };
      expect(lookup([unknownFailure, complete])).toBeNull();
      expect(lookup([complete, unknownFailure])).toBeNull();
    }
    const transfer = lookup([failed, complete]);
    expect(mediaCardStatus({ kind: 'movie', library: { hasFile: false }, transfer }).label).toBe(
      'Missing · unmonitored',
    );
    expect(mediaCardStatus({ kind: 'movie', library: undefined, transfer }).label).toBe(
      'Library status unavailable',
    );
    expect(mediaCardStatus({ kind: 'movie', library: null, transfer }).label).toBe(
      'Not in library',
    );
    expect(
      mediaCardStatus({
        kind: 'series',
        library: { coverageEpisodeCount: 10, coverageFileCount: 9 },
        transfer,
      }).label,
    ).toContain('incomplete');
  });
  it('preserves raw facts in shared adapters, never treats next episode air date as premiere', () => {
    const item = {
      library_id: 1n,
      library: 'sonarr',
      title: 'Series',
      monitored: true,
      has_file: true,
      total_episode_count: 20,
      episode_file_count: 12,
      coverage_episode_count: 10,
      coverage_file_count: 9,
      air_date: 9_999_999_999_999n,
    } as LibraryItemDto;
    const series = mapToSeries(item);
    expect(series.statistics).toMatchObject({ episodeCount: 10, episodeFileCount: 9 });
    expect(series.cardState).toMatchObject({
      episodeCount: 20,
      episodeFileCount: 12,
      coverageEpisodeCount: 10,
      coverageFileCount: 9,
      releaseDate: null,
    });
    expect(mapToMovie({ ...item, library: 'radarr' }).cardState?.releaseDate).toBeTruthy();
  });
});

describe('episodeCardStatus and indexEpisodeTransfers', () => {
  it('maps Media Card tones consistently for complete, missing, unaired, downloading, paused, and failed', () => {
    expect(episodeCardStatus({ hasFile: true, monitored: true, isUpcoming: false })).toMatchObject({
      label: 'Complete',
      tone: 'success',
      color: 'var(--cui-success)',
    });
    expect(episodeCardStatus({ hasFile: false, monitored: true, isUpcoming: false })).toMatchObject({
      label: 'Missing',
      tone: 'danger',
      color: 'var(--cui-danger)',
    });
    expect(episodeCardStatus({ hasFile: false, monitored: false, isUpcoming: false })).toMatchObject({
      label: 'Missing',
      tone: 'warning',
      color: 'var(--cui-warning)',
    });
    expect(episodeCardStatus({ hasFile: false, monitored: true, isUpcoming: true })).toMatchObject({
      label: 'Unaired',
      tone: 'info',
      color: 'var(--cui-info)',
    });
    expect(episodeCardStatus({ hasFile: false, monitored: true, isUpcoming: false, transfer: 'DOWNLOADING' })).toMatchObject({
      label: 'Downloading',
      tone: 'accent',
      color: 'var(--cui-accent)',
    });
    expect(episodeCardStatus({ hasFile: false, monitored: true, isUpcoming: false, transfer: 'PAUSED' })).toMatchObject({
      label: 'Paused',
      tone: 'warning',
      color: 'var(--cui-warning)',
    });
    expect(episodeCardStatus({ hasFile: false, monitored: true, isUpcoming: false, transfer: 'FAILED' })).toMatchObject({
      label: 'Failed',
      tone: 'danger',
      color: 'var(--cui-danger)',
    });
  });

  it('indexes active episode and season transfers by SxEy / Sx for the matching series', () => {
    const idx = indexEpisodeTransfers(
      [
        { state: 'DOWNLOADING', media_kind: 'series', tvdb_id: 10, tmdb_id: 20, tmdb_season: 1, tmdb_episode: 3 },
        { state: 'QUEUED', media_kind: 'series', tvdb_id: 10, tmdb_id: 20, tmdb_season: 2, tmdb_episode: null },
        { state: 'DOWNLOADING', media_kind: 'series', tvdb_id: 99, tmdb_id: 99, tmdb_season: 1, tmdb_episode: 1 },
        { state: 'COMPLETED', media_kind: 'series', tvdb_id: 10, tmdb_id: 20, tmdb_season: 1, tmdb_episode: 4 },
      ],
      { tvdbId: 10, tmdbId: 20 },
    );
    expect(idx.get('S1E3')).toBe('DOWNLOADING');
    expect(idx.get('S2')).toBe('QUEUED');
    expect(idx.has('S1E1')).toBe(false);
    expect(idx.has('S1E4')).toBe(false);
  });
});
