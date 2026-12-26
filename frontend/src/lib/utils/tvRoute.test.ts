import { describe, expect, it, vi } from 'vitest';
import {
  appendTvTmdbSource,
  buildTvRoutePath,
  isTmdbRouteSource,
  parseTvInfoPath,
  resolveInitialTvRouteIds,
  tvRouteKey,
  type TvRouteSeriesCandidate,
} from './tvRoute';

describe('tvRoute helpers', () => {
  it('detects tmdb route source and builds route keys', () => {
    expect(isTmdbRouteSource('tmdb')).toBe(true);
    expect(isTmdbRouteSource('tvdb')).toBe(false);
    expect(isTmdbRouteSource(null)).toBe(false);
    expect(isTmdbRouteSource(undefined)).toBe(false);

    expect(tvRouteKey('294484', 'tmdb')).toBe('294484:tmdb');
    expect(tvRouteKey('294484', null)).toBe('294484:');
    expect(tvRouteKey('294484', 'other')).toBe('294484:');
    expect(appendTvTmdbSource('/tv/294484')).toBe('/tv/294484?source=tmdb');
  });

  it('builds /tv paths preferring TVDB id and tagging TMDB-only fallbacks', () => {
    expect(buildTvRoutePath({ tvdbId: 371980, tmdbId: 95396 })).toBe('/tv/371980');
    expect(buildTvRoutePath({ tvdbId: null, tmdbId: 294484 })).toBe('/tv/294484?source=tmdb');
    expect(buildTvRoutePath({ tvdbId: 0, tmdbId: 294484 })).toBe('/tv/294484?source=tmdb');
    expect(buildTvRoutePath({ tvdbId: null, tmdbId: null })).toBeNull();
    expect(buildTvRoutePath({ tvdbId: 0, tmdbId: -1 })).toBeNull();
  });

  it('parses /tv info paths with optional source=tmdb query param', () => {
    expect(parseTvInfoPath('/tv/371980')).toEqual({ id: '371980' });
    expect(parseTvInfoPath('/tv/294484?source=tmdb')).toEqual({ id: '294484', source: 'tmdb' });
    expect(parseTvInfoPath('/tv/294484?foo=1&source=tmdb')).toEqual({
      id: '294484',
      source: 'tmdb',
    });
    expect(parseTvInfoPath('/tv/294484?foo=1')).toEqual({ id: '294484' });
    expect(parseTvInfoPath('/movie/550')).toBeNull();
    expect(parseTvInfoPath(null)).toBeNull();
  });
});

describe('resolveInitialTvRouteIds', () => {
  const findSeriesInList = (
    list: TvRouteSeriesCandidate[],
    tvdbId: number | null,
    tmdbId: number | null,
  ) =>
    (tvdbId ? list.find((s) => s.tvdbId === tvdbId) : undefined) ??
    (tmdbId ? list.find((s) => s.tmdbId === tmdbId) : undefined) ??
    null;

  it('treats 294484 with source=tmdb strictly as TMDB id and avoids Ex-Girlfriend Club collision', async () => {
    const resolveTvRoute = vi.fn().mockResolvedValue({
      canonical_tvdb_id: 294484,
      legacy_tmdb_id: 62461,
      is_canonical_tv_route: true,
    });
    const exGirlfriendClub = { tvdbId: 294484, tmdbId: 62461 };

    const res = await resolveInitialTvRouteIds({
      numericId: 294484,
      isTmdbSource: true,
      allSeries: [exGirlfriendClub],
      resolveTvRoute,
      findSeriesInList,
    });

    expect(resolveTvRoute).not.toHaveBeenCalled();
    expect(res).toEqual({
      matchedSeries: null,
      resolvedTvdbId: null,
      resolvedTmdbId: 294484,
      shouldCanonicalize: false,
    });
  });

  it('matches library series by tmdbId when source=tmdb and returns its tvdbId', async () => {
    const resolveTvRoute = vi.fn();
    const collidingOther = { tvdbId: 294484, tmdbId: 62461 };
    const usInWonderland = { tvdbId: 455555, tmdbId: 294484 };

    const res = await resolveInitialTvRouteIds({
      numericId: 294484,
      isTmdbSource: true,
      allSeries: [collidingOther, usInWonderland],
      resolveTvRoute,
      findSeriesInList,
    });

    expect(resolveTvRoute).not.toHaveBeenCalled();
    expect(res).toEqual({
      matchedSeries: usInWonderland,
      resolvedTvdbId: 455555,
      resolvedTmdbId: 294484,
      shouldCanonicalize: false,
    });
  });

  it('keeps default TVDB-first resolution when source is omitted', async () => {
    const resolveTvRoute = vi.fn().mockResolvedValue({
      canonical_tvdb_id: 294484,
      legacy_tmdb_id: 62461,
      is_canonical_tv_route: true,
    });

    const res = await resolveInitialTvRouteIds({
      numericId: 294484,
      isTmdbSource: false,
      allSeries: [],
      resolveTvRoute,
      findSeriesInList,
    });

    expect(resolveTvRoute).toHaveBeenCalledWith(294484);
    expect(res).toEqual({
      matchedSeries: null,
      resolvedTvdbId: 294484,
      resolvedTmdbId: 62461,
      shouldCanonicalize: false,
    });
  });
});
