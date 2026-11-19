import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { SearchRowDto } from '$lib/api/generated/SearchRowDto';

export type GrabPath = 'cached' | 'torrent_client';

export function canChoosePath(row: SearchRowDto, instances: PluginInstanceDto[]): boolean {
  const cache = row.cache;
  // M4 cache checks only mark torrent hashes; provider ids are instance ids.
  return (
    cache.kind === 'cached' &&
    instances.some((i) => i.enabled && i.plugin === 'torbox' && i.id === cache.provider) &&
    instances.some((i) => i.enabled && i.plugin === 'qbittorrent')
  );
}
