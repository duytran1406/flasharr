import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import type { DownloadState, DownloadTask } from '$lib/stores/downloads.svelte';
import {
  buildTitleBatchGroups,
  failedTaskErrors,
  seasonToBatchGroup,
  titleGroupsToDisplayRows,
} from './batchHierarchy';
import DownloadsContextMenus from './DownloadsContextMenus.svelte';
import DownloadsMobileView from './DownloadsMobileView.svelte';
import DownloadsTable from './DownloadsTable.svelte';
import DownloadsTableLeafRow from './DownloadsTableLeafRow.svelte';

function makeTask(
  overrides: Partial<DownloadTask> & { id: string; filename?: string; state?: DownloadState },
): DownloadTask {
  return {
    ...overrides,
    id: overrides.id,
    filename: overrides.filename ?? `${overrides.id}.mkv`,
    state: overrides.state ?? 'DOWNLOADING',
    progress: overrides.progress ?? 0,
    size: overrides.size ?? 1_000_000_000,
    downloaded: overrides.downloaded ?? 0,
    speed: overrides.speed ?? 0,
    eta: overrides.eta ?? 0,
    host: overrides.host ?? 'fshare.vn',
    category: overrides.category ?? 'General',
    priority: overrides.priority ?? 0,
    segments: overrides.segments ?? 8,
    retry_count: overrides.retry_count ?? 0,
    created_at: overrides.created_at ?? '2026-09-01T10:00:00.000Z',
    started_at: overrides.started_at ?? null,
    completed_at: overrides.completed_at ?? null,
    wait_until: overrides.wait_until ?? null,
    error_message: overrides.error_message ?? null,
    download_source: overrides.download_source ?? 'fshare',
    external_provider: overrides.external_provider ?? 'Fshare',
    batch_id: overrides.batch_id ?? null,
    batch_name: overrides.batch_name ?? null,
  };
}

const ALL_COLUMNS = new Set([
  'Filename',
  'Source',
  'Status',
  'Size',
  'Progress',
  'Speed',
  'ETA',
  'Date added',
]);

function baseProps() {
  return {
    visibleColumns: ALL_COLUMNS,
    selectedRowId: null,
    selectedTaskIds: new Set<string>(),
    justCompletedIds: new Set<string>(),
    statusFilter: 'ALL' as const,
    sourceFilter: 'ALL' as const,
    searchQuery: '',
    filterCounts: {
      all: 3,
      downloading: 1,
      queued: 1,
      paused: 0,
      completed: 1,
      failed: 0,
      cancelled: 0,
    },
    sourceCounts: { all: 3, fshare: 3, torrent: 0, torbox: 0 },
    loading: false,
    currentPage: 1,
    totalPages: 1,
    sortBy: 'added' as const,
    sortDir: 'desc' as const,
    onSort: vi.fn(),
    onSourceFilter: vi.fn(),
    onStatusFilter: vi.fn(),
    onRowSelect: vi.fn(),
    onPage: vi.fn(),
    onToggleBatch: vi.fn(),
    onToggleTaskSelect: vi.fn(),
    onBatchContextMenu: vi.fn(),
    onDownloadContextMenu: vi.fn(),
  };
}

describe('DownloadsTable (origin/main exact port)', () => {
  it('renders table with inline Source/Status filter dropdowns, batch row and initially closed seasons', () => {
    const tasks: DownloadTask[] = [
      makeTask({
        id: 's1e1',
        filename: 'Severance.S01E01.Good.News.About.Hell.2160p.mkv',
        tvdb_id: 371980,
        tmdb_id: 95396,
        media_kind: 'series',
        media_type: 'tv',
        tmdb_title: 'Severance',
        target: { kind: 'episode', season: 1, episode: 1 },
        state: 'COMPLETED',
        progress: 100,
      }),
      makeTask({
        id: 's1e2',
        filename: 'Severance.S01E02.Half.Loop.2160p.mkv',
        tvdb_id: 371980,
        tmdb_id: 95396,
        media_kind: 'series',
        media_type: 'tv',
        tmdb_title: 'Severance',
        target: { kind: 'episode', season: 1, episode: 2 },
        state: 'DOWNLOADING',
        progress: 45,
        speed: 12_000_000,
      }),
      makeTask({
        id: 's2e1',
        filename: 'Severance.S02E01.Hello.Ms.Cobel.2160p.mkv',
        tvdb_id: 371980,
        tmdb_id: 95396,
        media_kind: 'series',
        media_type: 'tv',
        tmdb_title: 'Severance',
        target: { kind: 'episode', season: 2, episode: 1 },
        state: 'QUEUED',
        progress: 0,
      }),
    ];

    const groups = buildTitleBatchGroups(tasks);
    const displayRows = titleGroupsToDisplayRows(groups);
    const batchId = groups[0]!.batchId;

    const collapsed = render(DownloadsTable, {
      props: { ...baseProps(), displayRows, expandedBatches: new Set<string>() },
    }).body;
    expect(collapsed).toContain('<table');
    expect(collapsed).toContain('Filter downloads by source');
    expect(collapsed).toContain('Filter downloads by status');
    expect(collapsed).toContain('batch-header-row');
    expect(collapsed).toContain('progress-bar-v2');
    expect(collapsed).toContain('Severance');
    expect(collapsed).not.toContain('season-row');

    const expanded = render(DownloadsTable, {
      props: { ...baseProps(), displayRows, expandedBatches: new Set([batchId]) },
    }).body;
    expect(expanded).toContain('batch-expanded');
    expect(expanded).toContain('season-row');
    expect(expanded).toContain('season-name');
    expect(expanded).toContain('Season 01');
    expect(expanded).toContain('Season 02');
    expect(expanded).not.toContain('row-subline');
    expect(expanded).not.toContain('batch-child-row');
    expect(expanded).not.toContain('data-download-id="s1e1"');
  });

  it('applies column visibility classes, renders collection/movie rows, and empty state', () => {
    const tasks: DownloadTask[] = [
      makeTask({
        id: 'witch-1',
        filename: 'The.Witch.Part.1.2018.1080p.mkv',
        tmdb_id: 523849,
        collection_id: 974787,
        batch_id: 'media:collection:974787',
        batch_name: 'The Witch Collection',
        tmdb_title: 'The Witch: Part 1',
        media_kind: 'movie',
        media_type: 'movie',
        state: 'COMPLETED',
        progress: 100,
      }),
      makeTask({
        id: 'solo-movie',
        filename: 'Inception.2010.2160p.mkv',
        tmdb_id: 27205,
        tmdb_title: 'Inception',
        media_kind: 'movie',
        media_type: 'movie',
        state: 'PAUSED',
        progress: 30,
      }),
    ];

    const groups = buildTitleBatchGroups(tasks);
    const displayRows = titleGroupsToDisplayRows(groups);
    const html = render(DownloadsTable, {
      props: {
        ...baseProps(),
        displayRows,
        visibleColumns: new Set(['Filename', 'Status', 'Progress']),
        expandedBatches: new Set(['media:collection:974787']),
      },
    }).body;

    expect(html).toContain('hide-source');
    expect(html).toContain('hide-eta');
    expect(html).toContain('The Witch Collection');
    expect(html).toContain('The Witch: Part 1');
    expect(html).toContain('Inception');

    const empty = render(DownloadsTable, {
      props: { ...baseProps(), displayRows: [], expandedBatches: new Set<string>() },
    }).body;
    expect(empty).toContain('Queue empty.');
  });

  it('shows one failed job, counts numbered episodes, and offers the parent error on both menus', () => {
    const pack = makeTask({
      id: 'pack',
      filename: 'Show.S09E01.mp4',
      target: { kind: 'season', season: 9 },
      state: 'FAILED',
      error_message: 'Invalid video header',
      size: 6500,
      downloaded: 650,
      files: [
        ...Array.from({ length: 63 }, (_, i) => `Show.S09E${i + 1}.mp4`),
        'Promo.mkv',
        'Ad.mp4',
      ].map((name) => ({ name, size_bytes: 100, placed_path: null })),
    });
    const series = buildTitleBatchGroups([pack])[0]!;
    const season = series.seasons![0]!;
    const group = seasonToBatchGroup(series, season);
    expect(series.itemSummaryLabel).toBe('1 season · 63 episodes · 2 other files');
    expect(season.failedCount).toBe(1);
    expect(group).toMatchObject({ failedCount: 1, totalItems: 1, downloaded: 650, progress: 10 });
    expect(
      failedTaskErrors([
        pack,
        pack,
        { ...pack, id: 'other', error_message: 'Timeout' },
        { ...pack, state: 'COMPLETED', error_message: 'Stale' },
      ]),
    ).toEqual(['Invalid video header', 'Timeout']);

    const expanded = new Set([series.batchId]);
    const props = { ...baseProps(), displayRows: titleGroupsToDisplayRows([series]) };
    const desktop = render(DownloadsTable, { props: { ...props, expandedBatches: expanded } }).body;
    const noop = vi.fn();
    const mobile = render(DownloadsMobileView, {
      props: {
        ...props,
        expandedMobileCardId: null,
        expandedMobileBatches: expanded,
        longPressFired: false,
        onToggleMobileCard: noop,
        onToggleMobileBatch: noop,
        onStartCardLongPress: noop,
        onStartBatchLongPress: noop,
        onBatchContextMenu: noop,
        onAction: noop,
        onOpenInfo: noop,
        onShowTaskDetails: noop,
        onShowDeleteConfirm: noop,
        onCopySafeSource: noop,
        onCopyError: noop,
        onLongPressFiredReset: noop,
      },
    }).body;
    for (const html of [desktop, mobile]) {
      expect(html).toContain('1 job failed: Invalid video header');
      expect(html).not.toContain('UNTRACKED');
      expect(html).not.toContain('Promo.mkv');
      expect(html).not.toContain('Full Season Pack');
      expect(html).not.toContain('error-row');
    }
    for (const batchContextMenu of [series, group]) {
      const menu = render(DownloadsContextMenus, {
        props: {
          contextMenuId: null,
          contextMenuPos: { x: 0, y: 0 },
          batchContextMenu,
          batchContextMenuPos: { x: 0, y: 0 },
          allDownloads: [pack],
          onAction: noop,
          onOpenInfo: noop,
          onShowTaskDetails: noop,
          onCopySafeSource: noop,
          onCopyError: noop,
          onShowDeleteConfirm: noop,
          onBatchAction: noop,
          onShowBatchDetails: noop,
          onHide: noop,
        },
      }).body;
      expect(menu).toContain('Copy Error Message');
      expect(menu).toContain('Retry Failed (1)');
      expect(menu).toContain('Delete (1)');
    }
  });

  it('renders EVALUATE badge and inline Evaluate button for destination conflict tasks', () => {
    const conflictTask = makeTask({
      id: '57becff0dc074e3acb0b3650a43ecb97',
      filename: 'Spidey.S03E27E28.1080p.WEB-DL.mkv',
      state: 'FAILED',
      progress: 100,
      needs_evaluation: true,
      error_message:
        '/data/media/tv/Spidey and His Amazing Friends (2021)/Season 3/Spidey and His Amazing Friends (2021) - S03E27.mkv already exists.',
      tvdb_id: 404491,
      media_kind: 'series',
      media_type: 'tv',
      tmdb_title: 'Spidey and His Amazing Friends',
      target: { kind: 'season', season: 3 },
    });
    const [series] = buildTitleBatchGroups([conflictTask]);
    const html = render(DownloadsTableLeafRow, {
      props: {
        subItem: series!.seasons![0]!.episodes[0]!,
        tier: 3,
        selected: false,
        checked: false,
        justCompleted: false,
        onSelectRow: vi.fn(),
        onToggleCheck: vi.fn(),
        onShowDetails: vi.fn(),
        onContextMenu: vi.fn(),
        onEvaluateTask: vi.fn(),
      },
    }).body;

    expect(html).toContain('EVALUATE');
    expect(html).toContain('Evaluate');
  });
});
