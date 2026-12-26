import { describe, expect, it } from 'vitest';
import type { DownloadState, DownloadTask } from '$lib/stores/downloads.svelte';
import {
  buildPaginationItems,
  computeContextMenuPlacement,
  copySourceLabel,
  countSources,
  filterStandaloneDownloads,
  formatPaginationRange,
  getDefaultSortDirection,
  isDebridTask,
  isTorrentTask,
  matchesSourceFilter,
  matchesStatusFilter,
  parseSourceFilter,
  resolveBatchMediaInfoPath,
  sortDisplayRows,
  taskSource,
  type BatchGroup,
  type DisplayRow,
} from './downloadsHelpers';

function makeTask(
  overrides: Partial<DownloadTask> & { id: string; filename?: string; state?: DownloadState },
): DownloadTask {
  return {
    ...overrides,
    id: overrides.id,
    filename: overrides.filename ?? `${overrides.id}.mkv`,
    state: overrides.state ?? 'QUEUED',
    progress: overrides.progress ?? 0,
    size: overrides.size ?? 1000,
    downloaded: overrides.downloaded ?? 0,
    speed: overrides.speed ?? 0,
    eta: overrides.eta ?? 0,
    host: overrides.host ?? 'fshare',
    category: overrides.category ?? 'tv',
    priority: overrides.priority ?? 0,
    segments: overrides.segments ?? 1,
    retry_count: overrides.retry_count ?? 0,
    created_at: overrides.created_at ?? '2026-09-01T10:00:00.000Z',
    started_at: overrides.started_at ?? null,
    completed_at: overrides.completed_at ?? null,
    wait_until: overrides.wait_until ?? null,
    error_message: overrides.error_message ?? null,
    download_source: overrides.download_source ?? null,
    external_provider: overrides.external_provider ?? null,
    batch_id: overrides.batch_id ?? null,
  };
}

function makeBatch(overrides: Partial<BatchGroup> & { batchId: string }): BatchGroup {
  return {
    batchId: overrides.batchId,
    batchName: overrides.batchName ?? overrides.batchId,
    downloads: overrides.downloads ?? [],
    totalItems: overrides.totalItems ?? 4,
    totalSize: overrides.totalSize ?? 4000,
    downloaded: overrides.downloaded ?? 0,
    progress: overrides.progress ?? 0,
    speed: overrides.speed ?? 0,
    source: overrides.source ?? 'fshare',
    activeCount: overrides.activeCount ?? 0,
    completedCount: overrides.completedCount ?? 0,
    failedCount: overrides.failedCount ?? 0,
    pausedCount: overrides.pausedCount ?? 0,
    queuedCount: overrides.queuedCount ?? 0,
    createdAt: overrides.createdAt ?? '2026-09-01T10:00:00.000Z',
    hierarchyKind: overrides.hierarchyKind,
  };
}

const dlRow = (task: DownloadTask): DisplayRow => ({
  id: task.id,
  kind: 'download',
  download: task,
});

const batchRow = (group: BatchGroup): DisplayRow => ({
  id: group.batchId,
  kind: 'batch',
  group,
});

describe('computeContextMenuPlacement', () => {
  const menuSize = { width: 230, height: 280 };
  const viewport = { width: 1440, height: 900 };

  it('opens with top-left corner directly at the pointer when space permits', () => {
    expect(computeContextMenuPlacement({ x: 420, y: 310 }, menuSize, viewport)).toEqual({
      left: 420,
      top: 310,
      originX: 'left',
      originY: 'top',
    });
  });

  it('flips horizontally to the left of the pointer near the right viewport edge', () => {
    expect(computeContextMenuPlacement({ x: 1320, y: 310 }, menuSize, viewport)).toEqual({
      left: 1320 - 230,
      top: 310,
      originX: 'right',
      originY: 'top',
    });
  });

  it('flips vertically above the pointer near the bottom viewport edge', () => {
    expect(computeContextMenuPlacement({ x: 420, y: 760 }, menuSize, viewport)).toEqual({
      left: 420,
      top: 760 - 280,
      originX: 'left',
      originY: 'bottom',
    });
  });

  it('flips both axes in the bottom-right corner so bottom-right touches the pointer', () => {
    expect(computeContextMenuPlacement({ x: 1380, y: 820 }, menuSize, viewport)).toEqual({
      left: 1380 - 230,
      top: 820 - 280,
      originX: 'right',
      originY: 'bottom',
    });
  });

  it('clamps cleanly inside viewport margins when viewport is smaller than flipped space', () => {
    const smallViewport = { width: 320, height: 340 };
    expect(computeContextMenuPlacement({ x: 150, y: 180 }, menuSize, smallViewport, 10)).toEqual({
      left: 320 - 230 - 10,
      top: 340 - 280 - 10,
      originX: 'right',
      originY: 'bottom',
    });
  });
});

describe('getDefaultSortDirection', () => {
  it('picks intuitive initial directions for every table column', () => {
    expect(getDefaultSortDirection('filename')).toBe('asc');
    expect(getDefaultSortDirection('source')).toBe('asc');
    expect(getDefaultSortDirection('status')).toBe('asc');
    expect(getDefaultSortDirection('eta')).toBe('asc');

    expect(getDefaultSortDirection('added')).toBe('desc');
    expect(getDefaultSortDirection('size')).toBe('desc');
    expect(getDefaultSortDirection('progress')).toBe('desc');
    expect(getDefaultSortDirection('speed')).toBe('desc');
  });
});

describe('sortDisplayRows across all 8 columns (mixed batches + standalone downloads)', () => {
  it('sorts filename naturally and case-insensitively across batches and downloads without mutating input', () => {
    const rows: DisplayRow[] = [
      dlRow(makeTask({ id: 'd10', filename: 'Episode 10.mkv' })),
      batchRow(makeBatch({ batchId: 'b2', batchName: 'episode 2 pack' })),
      dlRow(makeTask({ id: 'd1', filename: 'EPISODE 1.mkv' })),
    ];
    const snapshot = [...rows];

    expect(sortDisplayRows(rows, 'filename', 'asc').map((r) => r.id)).toEqual(['d1', 'b2', 'd10']);
    expect(sortDisplayRows(rows, 'filename', 'desc').map((r) => r.id)).toEqual(['d10', 'b2', 'd1']);
    expect(rows).toEqual(snapshot);
  });

  it('sorts normalized source labels across batches and standalone downloads', () => {
    const rows: DisplayRow[] = [
      dlRow(makeTask({ id: 'd-torrent', download_source: 'torrent' })),
      batchRow(makeBatch({ batchId: 'b-debrid', source: 'torbox' })), // normalizes to 'debrid'
      dlRow(makeTask({ id: 'd-fshare', download_source: 'flasharr-http' })), // normalizes to 'fshare'
    ];

    expect(sortDisplayRows(rows, 'source', 'asc').map((r) => r.id)).toEqual([
      'b-debrid',
      'd-fshare',
      'd-torrent',
    ]);
    expect(sortDisplayRows(rows, 'source', 'desc').map((r) => r.id)).toEqual([
      'd-torrent',
      'd-fshare',
      'b-debrid',
    ]);
  });

  it('sorts status by urgency priority (including mixed batches) and tie-breaks by progress', () => {
    const rows: DisplayRow[] = [
      dlRow(makeTask({ id: 'd-done', state: 'COMPLETED', progress: 100 })),
      batchRow(
        makeBatch({
          batchId: 'b-mixed-active',
          activeCount: 2,
          completedCount: 2,
          totalItems: 4,
          progress: 65,
        }),
      ),
      dlRow(makeTask({ id: 'd-active-low', state: 'DOWNLOADING', progress: 25 })),
      dlRow(makeTask({ id: 'd-paused', state: 'PAUSED', progress: 40 })),
      batchRow(
        makeBatch({
          batchId: 'b-failed',
          failedCount: 1,
          completedCount: 3,
          totalItems: 4,
          progress: 75,
        }),
      ),
    ];

    // asc: FAILED (1) -> DOWNLOADING (3, 65% before 25%) -> PAUSED (7) -> COMPLETED (10)
    expect(sortDisplayRows(rows, 'status', 'asc').map((r) => r.id)).toEqual([
      'b-failed',
      'b-mixed-active',
      'd-active-low',
      'd-paused',
      'd-done',
    ]);

    // desc: COMPLETED -> PAUSED -> DOWNLOADING (65% before 25% tie-break) -> FAILED
    expect(sortDisplayRows(rows, 'status', 'desc').map((r) => r.id)).toEqual([
      'd-done',
      'd-paused',
      'b-mixed-active',
      'd-active-low',
      'b-failed',
    ]);
  });

  it('sorts size across batch totalSize and standalone download size', () => {
    const rows: DisplayRow[] = [
      dlRow(makeTask({ id: 'd-mid', size: 1_500_000_000 })),
      batchRow(makeBatch({ batchId: 'b-large', totalSize: 24_000_000_000 })),
      dlRow(makeTask({ id: 'd-small', size: 350_000_000 })),
    ];

    expect(sortDisplayRows(rows, 'size', 'desc').map((r) => r.id)).toEqual([
      'b-large',
      'd-mid',
      'd-small',
    ]);
    expect(sortDisplayRows(rows, 'size', 'asc').map((r) => r.id)).toEqual([
      'd-small',
      'd-mid',
      'b-large',
    ]);
  });

  it('sorts progress across batches and standalone downloads', () => {
    const rows: DisplayRow[] = [
      dlRow(makeTask({ id: 'd-10', progress: 10.5 })),
      batchRow(makeBatch({ batchId: 'b-88', progress: 88.2 })),
      dlRow(makeTask({ id: 'd-45', progress: 45.0 })),
    ];

    expect(sortDisplayRows(rows, 'progress', 'desc').map((r) => r.id)).toEqual([
      'b-88',
      'd-45',
      'd-10',
    ]);
    expect(sortDisplayRows(rows, 'progress', 'asc').map((r) => r.id)).toEqual([
      'd-10',
      'd-45',
      'b-88',
    ]);
  });

  it('sorts speed keeping inactive (--) downloads and batches at the bottom when sorting desc', () => {
    const rows: DisplayRow[] = [
      // Completed download with stale speed value — displays '--', must NOT rank at the top
      dlRow(makeTask({ id: 'd-completed-stale', state: 'COMPLETED', speed: 99_000_000 })),
      dlRow(makeTask({ id: 'd-stalled-active', state: 'DOWNLOADING', speed: 0 })),
      batchRow(makeBatch({ batchId: 'b-fast', speed: 12_500_000, activeCount: 2 })),
      dlRow(makeTask({ id: 'd-mid', state: 'IMPORTING', speed: 3_200_000 })),
    ];

    expect(sortDisplayRows(rows, 'speed', 'desc').map((r) => r.id)).toEqual([
      'b-fast',
      'd-mid',
      'd-stalled-active',
      'd-completed-stale',
    ]);
    expect(sortDisplayRows(rows, 'speed', 'asc').map((r) => r.id)).toEqual([
      'd-completed-stale',
      'd-stalled-active',
      'd-mid',
      'b-fast',
    ]);
  });

  it('sorts eta using computed batch ETA and active download ETA while keeping inactive (--) rows at the bottom', () => {
    const rows: DisplayRow[] = [
      dlRow(makeTask({ id: 'd-inactive', state: 'PAUSED', eta: 15 })),
      batchRow(makeBatch({ batchId: 'b-inactive', speed: 0, totalSize: 1000, downloaded: 200 })),
      // Batch ETA = (1000 - 400) / 10 = 60s
      batchRow(makeBatch({ batchId: 'b-60s', speed: 10, totalSize: 1000, downloaded: 400 })),
      dlRow(makeTask({ id: 'd-25s', state: 'DOWNLOADING', eta: 25 })),
      dlRow(makeTask({ id: 'd-300s', state: 'STARTING', eta: 300 })),
    ];

    expect(sortDisplayRows(rows, 'eta', 'asc').map((r) => r.id)).toEqual([
      'd-25s',
      'b-60s',
      'd-300s',
      'd-inactive',
      'b-inactive',
    ]);
    expect(sortDisplayRows(rows, 'eta', 'desc').map((r) => r.id)).toEqual([
      'd-300s',
      'b-60s',
      'd-25s',
      'd-inactive',
      'b-inactive',
    ]);
  });

  it('sorts added timestamp respecting both asc and desc across batches and downloads', () => {
    const rows: DisplayRow[] = [
      dlRow(makeTask({ id: 'd-mid', created_at: '2026-09-02T12:00:00.000Z' })),
      batchRow(makeBatch({ batchId: 'b-newest', createdAt: '2026-09-03T08:30:00.000Z' })),
      dlRow(makeTask({ id: 'd-oldest', created_at: '2026-09-01T04:15:00.000Z' })),
    ];

    expect(sortDisplayRows(rows, 'added', 'desc').map((r) => r.id)).toEqual([
      'b-newest',
      'd-mid',
      'd-oldest',
    ]);
    expect(sortDisplayRows(rows, 'added', 'asc').map((r) => r.id)).toEqual([
      'd-oldest',
      'd-mid',
      'b-newest',
    ]);
  });
});

describe('standalone statusFilter matching', () => {
  const sampleTasks: DownloadTask[] = [
    makeTask({ id: 'dl', state: 'DOWNLOADING' }),
    makeTask({ id: 'st', state: 'STARTING' }),
    makeTask({ id: 'ex', state: 'EXTRACTING' }),
    makeTask({ id: 'im', state: 'IMPORTING' }),
    makeTask({ id: 'qu', state: 'QUEUED' }),
    makeTask({ id: 'wa', state: 'WAITING' }),
    makeTask({ id: 'pa', state: 'PAUSED' }),
    makeTask({ id: 'co', state: 'COMPLETED' }),
    makeTask({ id: 'fa', state: 'FAILED' }),
    makeTask({ id: 'ca', state: 'CANCELLED' }),
  ];

  it('matches active bucket for DOWNLOADING and waiting bucket for QUEUED', () => {
    expect(
      filterStandaloneDownloads(sampleTasks, '', 'ALL', 'filename', 'asc', 'ALL').map((t) => t.id),
    ).toHaveLength(10);

    expect(
      filterStandaloneDownloads(sampleTasks, '', 'ALL', 'filename', 'asc', 'DOWNLOADING').map(
        (t) => t.id,
      ),
    ).toEqual(['dl', 'ex', 'im', 'st']);

    expect(
      filterStandaloneDownloads(sampleTasks, '', 'ALL', 'filename', 'asc', 'QUEUED').map(
        (t) => t.id,
      ),
    ).toEqual(['qu', 'wa']);
  });

  it('matches exact terminal and paused states', () => {
    expect(matchesStatusFilter('PAUSED', 'PAUSED')).toBe(true);
    expect(matchesStatusFilter('PAUSED', 'QUEUED')).toBe(false);
    expect(
      filterStandaloneDownloads(sampleTasks, '', 'ALL', 'filename', 'asc', 'COMPLETED').map(
        (t) => t.id,
      ),
    ).toEqual(['co']);
    expect(
      filterStandaloneDownloads(sampleTasks, '', 'ALL', 'filename', 'asc', 'FAILED').map(
        (t) => t.id,
      ),
    ).toEqual(['fa']);
    expect(
      filterStandaloneDownloads(sampleTasks, '', 'ALL', 'filename', 'asc', 'CANCELLED').map(
        (t) => t.id,
      ),
    ).toEqual(['ca']);
  });
});

describe('buildPaginationItems and formatPaginationRange', () => {
  it('returns every page without ellipsis when totalPages <= 7', () => {
    expect(buildPaginationItems(1, 1)).toEqual([1]);
    expect(buildPaginationItems(2, 5)).toEqual([1, 2, 3, 4, 5]);
    expect(buildPaginationItems(4, 7)).toEqual([1, 2, 3, 4, 5, 6, 7]);
  });

  it('renders smart ellipsis at start, middle, and end windows when totalPages > 7', () => {
    expect(buildPaginationItems(1, 12)).toEqual([1, 2, 3, 4, 5, '...', 12]);
    expect(buildPaginationItems(4, 12)).toEqual([1, 2, 3, 4, 5, '...', 12]);
    expect(buildPaginationItems(5, 12)).toEqual([1, '...', 4, 5, 6, '...', 12]);
    expect(buildPaginationItems(8, 12)).toEqual([1, '...', 7, 8, 9, '...', 12]);
    expect(buildPaginationItems(9, 12)).toEqual([1, '...', 8, 9, 10, 11, 12]);
    expect(buildPaginationItems(12, 12)).toEqual([1, '...', 8, 9, 10, 11, 12]);
  });

  it('clamps out-of-range page and total inputs gracefully', () => {
    expect(buildPaginationItems(0, 0)).toEqual([1]);
    expect(buildPaginationItems(99, 10)).toEqual([1, '...', 6, 7, 8, 9, 10]);
  });

  it('formats crisp mono item range badges accurately', () => {
    expect(formatPaginationRange(1, 20, 0)).toBe('Showing 0 items');
    expect(formatPaginationRange(1, 20, 1)).toBe('Showing 1\u20131 of 1 item');
    expect(formatPaginationRange(1, 20, 57)).toBe('Showing 1\u201320 of 57 items');
    expect(formatPaginationRange(2, 20, 57)).toBe('Showing 21\u201340 of 57 items');
    expect(formatPaginationRange(3, 20, 57)).toBe('Showing 41\u201357 of 57 items');
  });
});

describe('Debrid, Torrent, and Fshare source classification & filtering', () => {
  it('classifies debrid/torbox items as debrid and counts them in the Debrid (torbox) bucket', () => {
    const debridTask = makeTask({
      id: 'd-debrid',
      download_source: 'torbox',
      external_provider: 'TorBox',
      info_hash: '6162636465666768696a6b6c6d6e6f7071727374',
    });
    const btTask = makeTask({
      id: 'd-bt',
      download_source: 'torrent',
      external_provider: 'Embedded BitTorrent',
    });
    const fshareTask = makeTask({
      id: 'd-fs',
      download_source: 'fshare',
      external_provider: 'Fshare',
    });

    expect(taskSource(debridTask)).toBe('debrid');
    expect(isDebridTask(debridTask)).toBe(true);
    expect(isTorrentTask(debridTask)).toBe(false);
    expect(copySourceLabel(debridTask)).toBe('Copy info hash');
    expect(copySourceLabel(btTask)).toBe('Copy info hash');
    expect(copySourceLabel(fshareTask)).toBe('Copy source host');

    const counts = countSources([debridTask, btTask, fshareTask], []);
    expect(counts).toEqual({ all: 3, fshare: 1, torrent: 1, torbox: 1 });

    expect(matchesSourceFilter('torbox', taskSource(debridTask))).toBe(true);
    expect(matchesSourceFilter('direct', taskSource(debridTask))).toBe(true);
    expect(matchesSourceFilter('torrent', taskSource(debridTask))).toBe(false);
    expect(parseSourceFilter('debrid')).toBe('torbox');
    expect(
      filterStandaloneDownloads(
        [debridTask, btTask, fshareTask],
        '',
        'torbox',
        'added',
        'desc',
      ).map((t) => t.id),
    ).toEqual(['d-debrid']);
  });
});

describe('resolveBatchMediaInfoPath', () => {
  it('routes TV series batches and season sub-groups to /tv/<id>', () => {
    const byTvdb = makeBatch({
      batchId: 'media:tv:371980',
      hierarchyKind: 'series',
      downloads: [makeTask({ id: 't1', tvdb_id: 371980, tmdb_id: 95396 })],
    });
    expect(resolveBatchMediaInfoPath(byTvdb)).toEqual({
      kind: 'tv',
      id: '371980',
      path: '/tv/371980',
    });

    const seasonByBatchId = makeBatch({
      batchId: 'media:tv:12345:s:1',
      hierarchyKind: 'series',
      downloads: [makeTask({ id: 't2' })],
    });
    expect(resolveBatchMediaInfoPath(seasonByBatchId)).toEqual({
      kind: 'tv',
      id: '12345',
      path: '/tv/12345',
    });

    const byTmdb = makeBatch({
      batchId: 'media:tv-tmdb:95396',
      hierarchyKind: 'series',
      downloads: [makeTask({ id: 't3', tmdb_id: 95396 })],
    });
    expect(resolveBatchMediaInfoPath(byTmdb)).toEqual({
      kind: 'tv',
      id: '95396',
      path: '/tv/95396?source=tmdb',
      source: 'tmdb',
    });

    const byInfoPathTmdb = makeBatch({
      batchId: 'media:tv-info:294484',
      hierarchyKind: 'series',
      downloads: [makeTask({ id: 't4', info_path: '/tv/294484?source=tmdb' })],
    });
    expect(resolveBatchMediaInfoPath(byInfoPathTmdb)).toEqual({
      kind: 'tv',
      id: '294484',
      path: '/tv/294484?source=tmdb',
      source: 'tmdb',
    });
  });

  it('routes movie collection batches to /collection/<id> and returns null for general batches', () => {
    const colByField = makeBatch({
      batchId: 'batch-1',
      hierarchyKind: 'collection',
      downloads: [makeTask({ id: 'c1', collection_id: 10 })],
    });
    expect(resolveBatchMediaInfoPath(colByField)).toEqual({
      kind: 'collection',
      id: '10',
      path: '/collection/10',
    });

    const colByBatchId = makeBatch({
      batchId: 'media:collection:87359',
      hierarchyKind: 'collection',
      downloads: [makeTask({ id: 'c2' })],
    });
    expect(resolveBatchMediaInfoPath(colByBatchId)).toEqual({
      kind: 'collection',
      id: '87359',
      path: '/collection/87359',
    });

    const general = makeBatch({
      batchId: 'general:archive',
      hierarchyKind: 'general',
      downloads: [makeTask({ id: 'g1' })],
    });
    expect(resolveBatchMediaInfoPath(general)).toBeNull();
  });
});
