import { beforeEach, expect, it, vi } from 'vitest';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { TopicHandlers } from '$lib/api/socket';
import { buildTitleBatchGroups } from '$lib/components/downloads/batchHierarchy';

const mocks = vi.hoisted(() => ({ post: vi.fn(), subscribe: vi.fn() }));
vi.mock('$lib/api/client', () => ({ get: vi.fn(), del: vi.fn(), post: mocks.post }));
vi.mock('$lib/api/socket', () => ({ realtime: () => ({ subscribe: mocks.subscribe }) }));
vi.mock('./arr', () => ({ fetchLibraryOverview: vi.fn() }));
vi.mock('./toasts', () => ({ toasts: { success: vi.fn(), error: vi.fn() } }));
import { acquisitionToTask, downloadStore } from './downloads.svelte';

const files: AcquisitionDto['files'] = [
  {
    name: 'Show.S01E01.mkv',
    size_bytes: 100,
    placed_path: '/library/one.mkv',
    tracking: {
      index: 0,
      done_bytes: 100,
      selected: true,
      ready: true,
      state: 'imported',
      error: null,
      ticket: null,
    },
  },
  {
    name: 'Show.S01E02.mkv',
    size_bytes: 200,
    placed_path: null,
    tracking: {
      index: 1,
      done_bytes: 200,
      selected: true,
      ready: true,
      state: 'failed',
      error: 'Import failed',
      ticket: null,
    },
  },
];
const snapshot = {
  id: 'pack',
  title: 'Show.S01.Complete',
  state: 'importing',
  origin: 'ui',
  source: { kind: 'torrent', display: '' },
  progress: null,
  files,
  error: null,
  created_at: 1700000000000,
  updated_at: 1700000000000,
  step_index: 0,
  step_total: 1,
  fallback_reason: null,
  batch_id: null,
  batch_name: null,
  needs_evaluation: false,
} satisfies AcquisitionDto;
let handlers: TopicHandlers;

beforeEach(() => {
  vi.clearAllMocks();
  downloadStore.allTasks = new Map([['pack', acquisitionToTask(snapshot)]]);
  downloadStore.initWebSocket();
  handlers = (mocks.subscribe.mock.calls.at(-1)?.[1] ?? handlers) as TopicHandlers;
});

it('propagates live file checkpoints; legacy events preserve them without copying parent progress', () => {
  const changedFiles = files.map((file, index) =>
    index === 1
      ? {
          ...file,
          tracking: { ...file.tracking!, state: 'importing' as const, error: null },
        }
      : file,
  );
  const event = {
    kind: 'acquisition_changed',
    id: 'pack',
    state: 'importing',
    progress: { done_bytes: 300, total_bytes: 300, bytes_per_sec: 0 },
    step_index: 0,
    step_total: 1,
    fallback_reason: null,
    files: changedFiles,
  };
  handlers.onEvents([{ seq: 1, event }] as EventItem[]);
  expect(downloadStore.allTasks.get('pack')!.files).toEqual(changedFiles);
  const legacyEvent: Omit<typeof event, 'files'> & { files?: typeof event.files } = { ...event };
  delete legacyEvent.files;
  handlers.onEvents([
    {
      seq: 2,
      event: { ...legacyEvent, progress: { done_bytes: 0, total_bytes: 300, bytes_per_sec: 0 } },
    },
  ] as unknown as EventItem[]);
  const task = downloadStore.allTasks.get('pack')!;
  expect(task.files).toEqual(changedFiles);
  expect(
    buildTitleBatchGroups([task])[0]!.seasons![0]!.episodes.map((leaf) => leaf.task.state),
  ).toEqual(['COMPLETED', 'IMPORTING']);
  expect(mocks.post).not.toHaveBeenCalled();
});

it('retries only the failed file import by stable name, never the transfer retry endpoint', async () => {
  mocks.post.mockResolvedValue(snapshot);
  expect((await downloadStore.retryFileImport('pack', files[0]!.name)).success).toBe(false);
  expect(mocks.post).not.toHaveBeenCalled();
  expect((await downloadStore.retryFileImport('pack', files[1]!.name)).success).toBe(true);
  expect(mocks.post).toHaveBeenCalledExactlyOnceWith('/api/acquisitions/pack/files/retry-import', {
    name: files[1]!.name,
  });
  expect(downloadStore.allTasks.get('pack')!.files![0]!.tracking!.state).toBe('imported');
});

it('projects unconfirmed movies into standalone store rows, even with obsolete bulk labels', () => {
  const movie = (id: string, collectionId?: number) => ({
    ...acquisitionToTask(snapshot),
    id,
    filename: 'Movie.2020.mkv',
    media_kind: 'movie' as const,
    media_type: 'movie',
    files: [],
    batch_id: 'old-bulk',
    collection_id: collectionId,
  });
  downloadStore.allTasks = new Map([
    ['a', movie('a')],
    ['b', movie('b')],
  ]);
  const event = { kind: 'acquisition_changed', id: 'a', state: 'downloading', progress: null };
  handlers.onEvents([{ seq: 3, event }] as unknown as EventItem[]);
  expect(downloadStore.downloads.size).toBe(2);
  expect(downloadStore.batches.size).toBe(0);
  expect(downloadStore.displayRows).toEqual([
    { kind: 'download', id: 'a' },
    { kind: 'download', id: 'b' },
  ]);
  downloadStore.allTasks = new Map([
    ['a', movie('a', 9)],
    ['b', movie('b', 9)],
  ]);
  handlers.onEvents([{ seq: 4, event }] as unknown as EventItem[]);
  expect(downloadStore.downloads.size).toBe(0);
  expect(downloadStore.batches.size).toBe(1);
  expect(downloadStore.displayRows).toEqual([{ kind: 'batch', id: 'media:collection:9' }]);
});


it('preserves hydrated collection membership through progress-only events', () => {
  const task = { ...acquisitionToTask(snapshot), collection_id: 974787, collection_name: 'Confirmed collection' };
  downloadStore.allTasks = new Map([['pack', task]]);
  handlers.onEvents([{ seq: 7, event: {
    kind: 'acquisition_changed', id: 'pack', state: 'downloading',
    progress: { done_bytes: 10, total_bytes: 100, bytes_per_sec: 2 },
    step_index: 0, step_total: 1, fallback_reason: null, files,
  } }]);
  expect(downloadStore.allTasks.get('pack')?.collection_id).toBe(974787);
  expect(downloadStore.allTasks.get('pack')?.collection_name).toBe('Confirmed collection');
});

it('refetches hydrated acquisitions only on the collection metadata notification', () => {
  const refetch = vi.spyOn(downloadStore, 'fetchBatches').mockResolvedValue();
  handlers.onEvents([{ seq: 8, event: { kind: 'settings_changed', section: 'unrelated' } }]);
  expect(refetch).not.toHaveBeenCalled();
  handlers.onEvents([{ seq: 9, event: { kind: 'settings_changed', section: 'library_collections' } }]);
  expect(refetch).toHaveBeenCalledTimes(1);
  refetch.mockRestore();
});
