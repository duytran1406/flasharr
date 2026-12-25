import type { DiskSpaceDto } from '$lib/api/generated/DiskSpaceDto';
import type { DiskSpaceListDto } from '$lib/api/generated/DiskSpaceListDto';

const FALLBACK_FREE_DELTA_BYTES = 128 * 1024 * 1024;

export interface DiskSpaceSummary {
  totalBytes: number;
  freeBytes: number;
  usedBytes: number;
  usedPercent: number;
  uniqueVolumes: number;
  rootCount: number;
  paths: string[];
}

function normalizePath(rawPath: string): string {
  const trimmed = rawPath.trim().replace(/\/+$/, '');
  return trimmed || '/';
}

function isSameBucket(a: DiskSpaceDto, b: DiskSpaceDto): boolean {
  const volA = a.volume_id?.trim() || '';
  const volB = b.volume_id?.trim() || '';
  if (volA && volB) {
    return volA === volB;
  }
  if (normalizePath(a.path) === normalizePath(b.path)) {
    return true;
  }
  // Fallback when talking to an older backend without `volume_id`: two roots
  // reporting identical capacity and nearly identical free space share a pool.
  if (!volA || !volB) {
    return (
      a.total_space > 0 &&
      a.total_space === b.total_space &&
      Math.abs(a.free_space - b.free_space) <= FALLBACK_FREE_DELTA_BYTES
    );
  }
  return false;
}

export function summarizeDiskSpace(
  diskList: DiskSpaceListDto | null | undefined,
): DiskSpaceSummary {
  const items = diskList?.items ?? [];
  if (items.length === 0) {
    return {
      totalBytes: 0,
      freeBytes: 0,
      usedBytes: 0,
      usedPercent: 0,
      uniqueVolumes: 0,
      rootCount: 0,
      paths: [],
    };
  }

  const buckets: DiskSpaceDto[] = [];
  for (const item of items) {
    if (!buckets.some((existing) => isSameBucket(existing, item))) {
      buckets.push(item);
    }
  }

  const hasServerTotals =
    typeof diskList?.unique_total_space === 'number' &&
    typeof diskList?.unique_free_space === 'number';

  const totalBytes = hasServerTotals
    ? Math.max(0, diskList.unique_total_space ?? 0)
    : buckets.reduce((sum, item) => sum + Math.max(0, item.total_space), 0);
  const freeBytes = hasServerTotals
    ? Math.max(0, diskList.unique_free_space ?? 0)
    : buckets.reduce((sum, item) => sum + Math.max(0, item.free_space), 0);
  const usedBytes = Math.max(0, totalBytes - freeBytes);
  const usedPercent =
    totalBytes > 0 ? Math.min(100, Math.round((usedBytes / totalBytes) * 100)) : 0;

  return {
    totalBytes,
    freeBytes,
    usedBytes,
    usedPercent,
    uniqueVolumes: buckets.length,
    rootCount: items.length,
    paths: items.map((item) => item.path),
  };
}
