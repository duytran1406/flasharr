import type { SearchLifecycleDto } from '$lib/api/generated/SearchLifecycleDto';
import type { SourceRow } from '$lib/stores/search.reducer';

export type GroupedSource = SourceRow & { group?: string };

export function searchProgressGroups(sources: GroupedSource[]) {
  const grouped = new Map<string, { key: string; label: string; state: SourceRow['state'] }>();
  for (const source of sources) {
    const identity = source.group ?? source.source;
    const key = source.source === 'fshare-catalog' ? 'fshare' : identity;
    const label =
      key === 'fshare'
        ? 'Fshare Catalog'
        : key === 'stremio'
          ? 'Stremio addons'
          : key === 'prowlarr'
            ? 'Prowlarr'
            : source.label;
    const previous = grouped.get(key);
    const state =
      previous?.state === 'searching' || source.state === 'searching'
        ? 'searching'
        : previous?.state === 'failed' || source.state === 'failed'
          ? 'failed'
          : previous?.state === 'timed_out' || source.state === 'timed_out'
            ? 'timed_out'
            : 'done';
    grouped.set(key, { key, label, state });
  }
  const order = ['fshare', 'stremio', 'prowlarr'];
  const groups = [...grouped.values()].sort(
    (a, b) =>
      (order.includes(a.key) ? order.indexOf(a.key) : 3) -
      (order.includes(b.key) ? order.indexOf(b.key) : 3),
  );
  const index = groups.findIndex((group) => group.state === 'searching');
  return {
    groups,
    active: index < 0 ? null : { index: index + 1, label: groups[index].label },
    settled: groups.filter((group) => group.state !== 'searching').length,
    total: groups.length,
    failed: sources.filter((source) => source.state === 'failed' || source.state === 'timed_out')
      .length,
  };
}

// Wait until every source has settled (session lifecycle finished) before switching to results.
export function searchResultsReady(starting: boolean, lifecycle: SearchLifecycleDto) {
  return !starting && lifecycle === 'finished';
}
