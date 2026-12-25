import { describe, expect, it } from 'vitest';
import { summarizeDiskSpace } from './diskSpace';

describe('summarizeDiskSpace', () => {
  it('deduplicates shared roots via volume_id and server unique totals', () => {
    const summary = summarizeDiskSpace({
      items: [
        {
          path: '/data/media/movies',
          free_space: 1_840_784_474_112,
          total_space: 6_570_251_649_024,
          volume_id: 'dev:47',
        },
        {
          path: '/data/media/tv',
          free_space: 1_840_784_474_112,
          total_space: 6_570_251_649_024,
          volume_id: 'dev:47',
        },
      ],
      unique_total_space: 6_570_251_649_024,
      unique_free_space: 1_840_784_474_112,
    });

    expect(summary.totalBytes).toBe(6_570_251_649_024);
    expect(summary.freeBytes).toBe(1_840_784_474_112);
    expect(summary.usedPercent).toBe(72);
    expect(summary.uniqueVolumes).toBe(1);
    expect(summary.rootCount).toBe(2);
  });

  it('deduplicates shared pool when older backend omits volume_id', () => {
    const summary = summarizeDiskSpace({
      items: [
        {
          path: '/data/media/movies',
          free_space: 1_840_784_474_112,
          total_space: 6_570_251_649_024,
        },
        {
          path: '/data/media/tv',
          free_space: 1_840_784_474_112 + 1024,
          total_space: 6_570_251_649_024,
        },
      ],
    });

    expect(summary.totalBytes).toBe(6_570_251_649_024);
    expect(summary.uniqueVolumes).toBe(1);
    expect(summary.rootCount).toBe(2);
  });

  it('sums distinct volumes with different volume_ids even when sizes match', () => {
    const summary = summarizeDiskSpace({
      items: [
        {
          path: '/mnt/pool-a/movies',
          free_space: 2_000_000_000_000,
          total_space: 6_000_000_000_000,
          volume_id: 'dev:47',
        },
        {
          path: '/mnt/pool-b/tv',
          free_space: 2_000_000_000_000,
          total_space: 6_000_000_000_000,
          volume_id: 'dev:48',
        },
      ],
    });

    expect(summary.totalBytes).toBe(12_000_000_000_000);
    expect(summary.freeBytes).toBe(4_000_000_000_000);
    expect(summary.uniqueVolumes).toBe(2);
  });

  it('sums distinct volumes without volume_id when capacities differ', () => {
    const summary = summarizeDiskSpace({
      items: [
        {
          path: '/mnt/movies',
          free_space: 2_000_000_000_000,
          total_space: 6_000_000_000_000,
        },
        {
          path: '/mnt/tv',
          free_space: 1_000_000_000_000,
          total_space: 4_000_000_000_000,
        },
      ],
    });

    expect(summary.totalBytes).toBe(10_000_000_000_000);
    expect(summary.freeBytes).toBe(3_000_000_000_000);
    expect(summary.uniqueVolumes).toBe(2);
  });
});
