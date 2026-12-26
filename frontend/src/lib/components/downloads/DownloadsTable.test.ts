import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import type { DownloadState, DownloadTask } from '$lib/stores/downloads.svelte';
import { buildTitleBatchGroups, titleGroupsToDisplayRows } from './batchHierarchy';
import DownloadsTable from './DownloadsTable.svelte';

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
  it('renders table with inline Source/Status filter dropdowns, batch row, season row, and episodes', () => {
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
    expect(expanded).toContain('batch-child-row');
    expect(expanded).toContain('data-download-id="s1e1"');
    expect(expanded).toContain('Good News About Hell');
    expect(expanded).toContain('Hello Ms Cobel');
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
    const groups = buildTitleBatchGroups([conflictTask]);
    const displayRows = titleGroupsToDisplayRows(groups);
    const html = render(DownloadsTable, {
      props: {
        ...baseProps(),
        displayRows,
        expandedBatches: new Set(['media:tv:404491']),
        onEvaluateTask: vi.fn(),
      },
    }).body;

    expect(html).toContain('EVALUATE');
    expect(html).toContain('Evaluate');
  });
});
