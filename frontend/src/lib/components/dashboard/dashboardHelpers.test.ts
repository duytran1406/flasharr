import { describe, expect, it } from 'vitest';
import type { CalendarEntry } from '$lib/stores/arr';
import {
  buildCalendarWeekStrip,
  formatCalendarEntryCode,
  formatRelativeAirDay,
  groupCalendarByDate,
  mixHeroDiscoveryItems,
  parseQueueMediaInfo,
  summarizeDashboardProviders,
  summarizeDashboardSystemHealth,
  type HeroDiscoveryItem,
} from './dashboardHelpers';

describe('parseQueueMediaInfo', () => {
  it('cleans raw movie release names and extracts year + monogram', () => {
    const parsed = parseQueueMediaInfo({
      filename: 'How to Rob a Bank 2026 1080P AMZN WEB-DL DD+5.1 X265 POOTLED.mkv',
      tmdb_title: null,
      media_type: null,
      tmdb_id: null,
      tvdb_id: null,
    });
    expect(parsed).toEqual({
      cleanTitle: 'How to Rob a Bank',
      year: 2026,
      episodeTag: null,
      kind: 'movie',
      monogram: 'HR',
    });
  });

  it('extracts series title and SxxExx episode code from TV releases', () => {
    const parsed = parseQueueMediaInfo({
      filename: 'Severance.S02E04.Woes.Hollow.2160p.ATVP.WEB-DL.DDP5.1.Atmos.x265.mkv',
      tmdb_title: null,
      media_type: null,
      tmdb_id: null,
      tvdb_id: null,
    });
    expect(parsed.cleanTitle).toBe('Severance');
    expect(parsed.episodeTag).toBe('S02E04');
    expect(parsed.kind).toBe('tv');
    expect(parsed.monogram).toBe('SE');
  });

  it('prefers correlated tmdb_title when present', () => {
    const parsed = parseQueueMediaInfo({
      filename: 'Stand.By.Me.Doraemon.2014.1080p.BluRay.x264.mkv',
      tmdb_title: 'Stand by Me Doraemon',
      media_type: 'movie',
      tmdb_id: 263109,
      tvdb_id: null,
    });
    expect(parsed.cleanTitle).toBe('Stand by Me Doraemon');
    expect(parsed.year).toBe(2014);
    expect(parsed.kind).toBe('movie');
  });
});

describe('buildCalendarWeekStrip and formatRelativeAirDay', () => {
  it('builds a 7-day strip starting at Today with accurate counts and ready state', () => {
    const base = new Date(2026, 11, 18, 12, 0, 0); // Dec 18, 2026 local
    const todayIso = new Date(2026, 11, 18, 20, 0, 0).toISOString();
    const tmrwIso = new Date(2026, 11, 19, 21, 0, 0).toISOString();
    const entries: CalendarEntry[] = [
      {
        id: 1,
        seriesId: 10,
        seasonNumber: 2,
        episodeNumber: 1,
        airDateUtc: todayIso,
        hasFile: true,
      },
      {
        id: 2,
        seriesId: 11,
        seasonNumber: 1,
        episodeNumber: 5,
        airDateUtc: tmrwIso,
        hasFile: false,
      },
      {
        id: 3,
        seriesId: 12,
        seasonNumber: 3,
        episodeNumber: 2,
        airDateUtc: tmrwIso,
        hasFile: true,
      },
    ];

    const strip = buildCalendarWeekStrip(entries, base);
    expect(strip).toHaveLength(7);
    expect(strip[0]).toMatchObject({
      weekday: 'Today',
      shortWeekday: 'FRI',
      dayNum: 18,
      isToday: true,
      count: 1,
      allReady: true,
    });
    expect(strip[1]).toMatchObject({
      shortWeekday: 'SAT',
      dayNum: 19,
      isToday: false,
      count: 2,
      allReady: false,
    });
    expect(strip[2]).toMatchObject({ dayNum: 20, count: 0 });

    expect(formatRelativeAirDay(todayIso, base)).toBe('Today');
    expect(formatRelativeAirDay(tmrwIso, base)).toBe('Tomorrow');

    const groups = groupCalendarByDate(entries, base);
    expect(groups).toHaveLength(2);
    expect(groups[0]).toMatchObject({ heading: 'TODAY', isToday: true });
    expect(groups[0]!.items).toHaveLength(1);
    expect(groups[1]).toMatchObject({ heading: 'TOMORROW', isTomorrow: true });
    expect(groups[1]!.items).toHaveLength(2);
  });

  it('formats movie releases and unresolved series entries without fake S01E01 codes', () => {
    expect(
      formatCalendarEntryCode({
        id: 100,
        seriesId: 100,
        seasonNumber: 0,
        episodeNumber: 0,
        hasFile: false,
        mediaKind: 'movie',
        year: 2026,
      }),
    ).toBe('MOVIE · 2026');

    expect(
      formatCalendarEntryCode({
        id: 101,
        seriesId: 101,
        seasonNumber: 1,
        episodeNumber: 1,
        hasFile: false,
        mediaKind: 'series',
        episodeResolved: false,
      }),
    ).toBe('NEW EP');

    expect(
      formatCalendarEntryCode({
        id: 102,
        seriesId: 102,
        seasonNumber: 2,
        episodeNumber: 7,
        hasFile: true,
        mediaKind: 'series',
        episodeResolved: true,
      }),
    ).toBe('S02E07');
  });
});

describe('summarizeDashboardProviders', () => {
  it('recognizes healthy TorBox Debrid without false No-VIP warnings when Fshare is absent', () => {
    const summary = summarizeDashboardProviders(
      { email: 'No Account', rank: 'GUEST', expiry: 'N/A' },
      false,
      [
        { id: 'tb-1', plugin: 'torbox', name: 'TorBox', enabled: true },
        { id: 'st-1', plugin: 'stremio', name: 'Torrentio', enabled: true },
      ],
      { 'tb-1': { last_check: { healthy: true } } },
    );
    expect(summary.tone).toBe('ready');
    expect(summary.statusTag).toBe('Debrid Ready');
    expect(summary.headline).toContain('TorBox');
    expect(summary.subline).toContain('1 source');
  });

  it('combines Fshare VIP and TorBox when both are active', () => {
    const summary = summarizeDashboardProviders(
      { email: 'vip@example.com', rank: 'VIP', expiry: '2027-05-01' },
      true,
      [{ id: 'tb-1', plugin: 'torbox', name: 'TorBox', enabled: true }],
      {},
    );
    expect(summary.tone).toBe('ready');
    expect(summary.statusTag).toBe('VIP + Debrid');
    expect(summary.headline).toBe('vip@example.com');
    expect(summary.subline).toContain('TorBox');
  });
});

describe('mixHeroDiscoveryItems', () => {
  const makeItem = (id: number | null, media_type: 'movie' | 'tv'): HeroDiscoveryItem => ({
    id,
    title: `${media_type}-${id}`,
    backdrop_path: null,
    poster_path: null,
    vote_average: 8.1,
    release_date: '2026-01-01',
    overview: '',
    media_type,
  });

  it('interleaves trending and popular movies/series, deduplicates, and skips invalid ids', () => {
    const mixed = mixHeroDiscoveryItems(
      [
        [makeItem(1, 'movie'), makeItem(null, 'movie'), makeItem(2, 'movie')],
        [makeItem(1, 'tv'), makeItem(10, 'tv')],
        [makeItem(1, 'movie'), makeItem(3, 'movie')],
        [makeItem(10, 'tv'), makeItem(11, 'tv')],
      ],
      5,
    );
    expect(mixed.map((item) => `${item.media_type}:${item.id}`)).toEqual([
      'movie:1',
      'tv:1',
      'tv:10',
      'movie:3',
      'tv:11',
    ]);
  });
});

describe('summarizeDashboardSystemHealth', () => {
  it('summarizes Fshare, Debrid, Integrations, and Stremio addons cleanly', () => {
    const health = summarizeDashboardSystemHealth(
      { email: 'vip@flasharr.local', rank: 'VIP', expiry: '2027-05-01' },
      true,
      [
        { id: 'fs-1', plugin: 'fshare', name: 'Fshare', enabled: true },
        { id: 'tb-1', plugin: 'torbox', name: 'TorBox', enabled: true },
        { id: 'pr-1', plugin: 'prowlarr', name: 'Prowlarr', enabled: true },
        { id: 'bz-1', plugin: 'bazarr', name: 'Bazarr', enabled: true },
        { id: 'st-1', plugin: 'stremio', name: 'Addon 1', enabled: true },
        { id: 'st-2', plugin: 'stremio', name: 'Addon 2', enabled: true },
        { id: 'st-3', plugin: 'stremio', name: 'Addon 3', enabled: true },
        { id: 'st-4', plugin: 'stremio', name: 'Addon 4', enabled: true },
        { id: 'st-5', plugin: 'stremio', name: 'Addon 5', enabled: true },
      ],
      {
        'fs-1': { last_check: { healthy: true } },
        'tb-1': { last_check: { healthy: true } },
        'pr-1': { last_check: { healthy: true } },
        'bz-1': { last_check: { healthy: true } },
        'st-1': { last_check: { healthy: true } },
        'st-2': { last_check: { healthy: true } },
        'st-3': { last_check: { healthy: true } },
        'st-4': { last_check: { healthy: false } },
        'st-5': { last_check: { healthy: false } },
      },
      {
        overall_status: 'OK',
        checked_at_ms: 1_700_000_000_000,
        summary: { ok: 6, warn: 0, fail: 0 },
        seeding: [],
        checks: [],
        telemetry: [],
      },
    );
    expect(health.label).toBe('Warning');
    expect(health.tone).toBe('warning');
    expect(health.okChecks).toBe(6);
    expect(health.totalChecks).toBe(6);
    expect(health.items).toEqual([
      { key: 'fshare', label: 'Fshare', value: 'VIP', tone: 'success' },
      { key: 'debrid', label: 'Debrid', value: 'TorBox OK', tone: 'success' },
      { key: 'integrations', label: 'Integrations', value: '2/2 Healthy', tone: 'success' },
      { key: 'stremio', label: 'Stremio', value: '3/5 Healthy', tone: 'warning' },
    ]);
  });

  it('reports Degraded when doctor fails or Fshare health check fails', () => {
    const health = summarizeDashboardSystemHealth(
      { email: 'user@flasharr.local', rank: 'VIP', expiry: 'N/A' },
      true,
      [{ id: 'fs-1', plugin: 'fshare', name: 'Fshare', enabled: true }],
      { 'fs-1': { last_check: { healthy: false } } },
      null,
    );
    expect(health.label).toBe('Degraded');
    expect(health.tone).toBe('danger');
    expect(health.items[0]).toEqual({
      key: 'fshare',
      label: 'Fshare',
      value: 'Error',
      tone: 'danger',
    });
  });
});
