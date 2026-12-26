import type { TvRouteResolution } from '$lib/services/tmdb';
import { realExternalId } from '$lib/services/libraryCrud';

export const TV_TMDB_SOURCE = 'tmdb' as const;

export function isTmdbRouteSource(source: string | null | undefined): boolean {
  return source === TV_TMDB_SOURCE;
}

export function tvRouteKey(id: string, source: string | null | undefined): string {
  return `${id}:${isTmdbRouteSource(source) ? TV_TMDB_SOURCE : ''}`;
}

export function appendTvTmdbSource(basePath: string): string {
  return `${basePath}?source=${TV_TMDB_SOURCE}`;
}

function positiveId(value: number | null | undefined): number | null {
  return typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : null;
}

/**
 * Build a `/tv/:id` route path from TVDB/TMDB IDs.
 * Prefers canonical TVDB ID; falls back to TMDB ID tagged with `?source=tmdb`
 * so the detail page never confuses it with a colliding TVDB ID.
 */
export function buildTvRoutePath(ids: {
  tvdbId?: number | null;
  tmdbId?: number | null;
}): string | null {
  const tvdb = positiveId(ids.tvdbId);
  if (tvdb !== null) return `/tv/${tvdb}`;
  const tmdb = positiveId(ids.tmdbId);
  if (tmdb !== null) return appendTvTmdbSource(`/tv/${tmdb}`);
  return null;
}

export function parseTvInfoPath(
  infoPath: string | null | undefined,
): { id: string; source?: typeof TV_TMDB_SOURCE } | null {
  if (!infoPath) return null;
  const match = /^\/tv\/([1-9]\d*)(?:\?([^#]*))?$/.exec(infoPath);
  if (!match) return null;
  const id = match[1];
  const query = match[2];
  if (query) {
    const params = new URLSearchParams(query);
    if (params.get('source') === TV_TMDB_SOURCE) {
      return { id, source: TV_TMDB_SOURCE };
    }
  }
  return { id };
}

export interface TvRouteSeriesCandidate {
  tvdbId?: number | null;
  tmdbId?: number | null;
}

export interface InitialTvRouteIdsResult<T extends TvRouteSeriesCandidate> {
  matchedSeries: T | null;
  resolvedTvdbId: number | null;
  resolvedTmdbId: number | null;
  shouldCanonicalize: boolean;
}

export async function resolveInitialTvRouteIds<T extends TvRouteSeriesCandidate>(params: {
  numericId: number;
  isTmdbSource: boolean;
  allSeries: T[];
  resolveTvRoute: (id: number) => Promise<TvRouteResolution | null>;
  findSeriesInList: (list: T[], tvdbId: number | null, tmdbId: number | null) => T | null;
}): Promise<InitialTvRouteIdsResult<T>> {
  const { numericId, isTmdbSource, allSeries, resolveTvRoute, findSeriesInList } = params;

  if (isTmdbSource) {
    const byTmdb = allSeries.find((s) => s.tmdbId === numericId) ?? null;
    return {
      matchedSeries: byTmdb,
      resolvedTvdbId: byTmdb?.tvdbId && byTmdb.tvdbId > 0 ? byTmdb.tvdbId : null,
      resolvedTmdbId: realExternalId(numericId),
      shouldCanonicalize: false,
    };
  }

  const byTvdb = allSeries.find((s) => s.tvdbId === numericId) ?? null;
  const byTmdb = !byTvdb ? (allSeries.find((s) => s.tmdbId === numericId) ?? null) : null;

  if (byTvdb) {
    return {
      matchedSeries: byTvdb,
      resolvedTvdbId: byTvdb.tvdbId ?? numericId,
      resolvedTmdbId: byTvdb.tmdbId && byTvdb.tmdbId > 0 ? byTvdb.tmdbId : null,
      shouldCanonicalize: false,
    };
  }

  if (byTmdb) {
    const resolvedTvdbId = byTmdb.tvdbId ?? null;
    return {
      matchedSeries: byTmdb,
      resolvedTvdbId,
      resolvedTmdbId: numericId,
      shouldCanonicalize: Boolean(resolvedTvdbId && resolvedTvdbId !== numericId),
    };
  }

  const resolvableId = realExternalId(numericId);
  const route = resolvableId !== null ? await resolveTvRoute(resolvableId) : null;
  if (route) {
    const resolvedTvdbId = route.canonical_tvdb_id > 0 ? route.canonical_tvdb_id : null;
    const resolvedTmdbId = route.legacy_tmdb_id > 0 ? route.legacy_tmdb_id : null;
    return {
      matchedSeries: findSeriesInList(allSeries, resolvedTvdbId, resolvedTmdbId),
      resolvedTvdbId,
      resolvedTmdbId,
      shouldCanonicalize: Boolean(
        !route.is_canonical_tv_route && resolvedTvdbId && resolvedTvdbId !== numericId,
      ),
    };
  }

  return {
    matchedSeries: null,
    resolvedTvdbId: null,
    resolvedTmdbId: resolvableId,
    shouldCanonicalize: false,
  };
}
