import { afterEach, describe, expect, it, vi } from 'vitest';

import { configureClient, resetClient } from '$lib/api/client';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { TopicHandlers } from '$lib/api/socket';
import { featureForPath } from '$lib/features';
import { DubbingStore } from './dubbing.svelte';

class FakeSocket {
  handlers = new Map<string, TopicHandlers>();
  subscribed = false;
  unsubscribed = false;

  subscribe(topic: string, handlers: TopicHandlers): () => void {
    this.subscribed = true;
    this.handlers.set(topic, handlers);
    return () => {
      this.unsubscribed = true;
      this.handlers.delete(topic);
    };
  }

  emit(topic: string, items: EventItem[]): void {
    this.handlers.get(topic)?.onEvents(items);
  }
}

describe('DubbingStore', () => {
  afterEach(() => {
    resetClient();
  });

  it('gates /dubbing route under the dubbing capability', () => {
    expect(featureForPath('/dubbing')).toEqual({ feature: 'dubbing', label: 'Dubbing' });
  });

  it('tracks live WS dubbing events and unsubscribes on modal close', () => {
    const store = new DubbingStore();
    const socket = new FakeSocket();

    store.openHandover(
      {
        scope: 'episode',
        scope_ref: 'ep:1789',
        title: 'Peppa Pig S03E01',
        items: [],
      },
      socket,
    );
    expect(socket.subscribed).toBe(true);

    socket.emit('dubbing', [
      {
        seq: 1,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.needs_tts_reconciliation',
          batch_id: 'b1',
          job_id: 'j1',
          status: 'needs_tts_reconciliation',
          progress_bps: 7250,
          label: 'S03E01',
          message: 'Awaiting reconciliation',
          error: null,
          payload_json: '{"type":"job.needs_tts_reconciliation"}',
        },
      },
    ]);

    expect(store.liveByJobId.j1.status).toBe('needs_tts_reconciliation');
    expect(store.liveByJobId.j1.progress).toBeCloseTo(0.725);

    store.closeHandover();
    expect(socket.unsubscribed).toBe(true);
  });

  it('resumes an existing conflicting active batch and supports cancel-and-restart', async () => {
    const calls: string[] = [];
    const fetchMock = vi
      .fn()
      .mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        calls.push(`${method} ${url}`);
        if (url.endsWith('/api/dubbing/scope/expand')) {
          return new Response(
            JSON.stringify({
              scope: 'episode',
              scope_ref: 'ep:1789',
              title: 'Show S01E01',
              items: [
                {
                  library_file_id: 1789,
                  label: 'S01E01',
                  media_type: 'episode',
                  canonical_path: '/data/media/tv/Show/S01E01.mkv',
                  audio_tracks: [],
                  subtitle_tracks: [],
                },
              ],
            }),
            { status: 200, headers: { 'Content-Type': 'application/json' } },
          );
        }
        if (url.includes('/api/dubbing/batches?limit=50')) {
          return new Response(
            JSON.stringify({
              batches: [
                {
                  id: 'b-active',
                  scope: 'episode',
                  scope_ref: 'ep:1789',
                  status: 'awaiting_approval',
                  jobs: [{ id: 'j-1', file_id: '1789', status: 'awaiting_approval' }],
                },
              ],
            }),
            { status: 200, headers: { 'Content-Type': 'application/json' } },
          );
        }
        if (url.endsWith('/api/dubbing/batches/b-active')) {
          return new Response(
            JSON.stringify({
              id: 'b-active',
              scope: 'episode',
              scope_ref: 'ep:1789',
              status: 'awaiting_approval',
              jobs: [{ id: 'j-1', file_id: '1789', status: 'awaiting_approval', speakers: [] }],
            }),
            { status: 200, headers: { 'Content-Type': 'application/json' } },
          );
        }
        if (url.endsWith('/api/dubbing/batches/b-active/cancel')) {
          return new Response(JSON.stringify({ id: 'b-active', status: 'cancelled' }), {
            status: 200,
            headers: { 'Content-Type': 'application/json' },
          });
        }
        return new Response('{}', { status: 404 });
      });
    configureClient({ fetch: fetchMock });

    const store = new DubbingStore();
    const socket = new FakeSocket();
    await store.openForScope('episode', 'ep:1789', 'Show S01E01', socket);

    expect(store.resumedExisting).toBe(false);
    expect(store.activeBatchId).toBeNull();
    expect(store.conflictingBatch).not.toBeNull();
    expect(store.conflictingBatch?.id).toBe('b-active');

    store.trackConflictingBatch();
    expect(store.conflictingBatch).toBeNull();
    expect(store.resumedExisting).toBe(true);
    expect(store.activeBatchId).toBe('b-active');
    const revBefore = store.sessionRevision;

    const ok = await store.cancelActiveBatch(true);
    expect(ok).toBe(true);
    expect(store.activeBatchId).toBeNull();
    expect(store.resumedExisting).toBe(false);
    expect(store.sessionRevision).toBe(revBefore + 1);
    expect(calls).toContain('POST /api/dubbing/batches/b-active/cancel');

    store.closeHandover();
  });

  it('probes dict probe-status results and overlays active Dubarr batch phase', async () => {
    const fetchMock = vi.fn().mockImplementation(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.endsWith('/api/dubbing/probe-status')) {
        return new Response(
          JSON.stringify({
            results: {
              '/data/media/tv/Chi/S01E03.mkv': {
                canonical_path: '/data/media/tv/Chi/S01E03.mkv',
                has_managed_mkv_track: true,
                has_vi_mka: false,
                st_nlink: 1,
              },
              '/data/media/tv/Chi/S01E04.mkv': {
                canonical_path: '/data/media/tv/Chi/S01E04.mkv',
                has_managed_mkv_track: false,
                has_vi_mka: false,
                st_nlink: 1,
              },
            },
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        );
      }
      if (url.includes('/api/dubbing/batches?limit=50')) {
        return new Response(
          JSON.stringify({
            batches: [
              {
                id: 'b-run',
                status: 'running',
                jobs: [
                  {
                    id: 'j-4',
                    canonical_path: '/data/media/tv/Chi/S01E04.mkv',
                    status: 'synthesizing',
                  },
                ],
              },
            ],
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        );
      }
      return new Response('{}', { status: 404 });
    });
    configureClient({ fetch: fetchMock });

    const store = new DubbingStore();
    vi.spyOn(store, 'isAvailable').mockReturnValue(true);

    await store.probePaths(['/data/media/tv/Chi/S01E03.mkv', '/data/media/tv/Chi/S01E04.mkv']);
    expect(store.statusForPath('/data/media/tv/Chi/S01E03.mkv')).toBe('dubbed_mkv');
    expect(store.statusForPath('/data/media/tv/Chi/S01E04.mkv')).toBeNull();

    await store.syncActiveBatchPaths();
    expect(store.statusForPath('/data/media/tv/Chi/S01E04.mkv')).toBe('processing');
    expect(store.infoForPath('/data/media/tv/Chi/S01E04.mkv')?.activeBatchId).toBe('b-run');
  });

  it('debounces Topic::Dubbing lifecycle events to refresh batches, health, and open job detail', async () => {
    vi.useFakeTimers();
    const calls: string[] = [];
    const fetchMock = vi.fn().mockImplementation(async (input: RequestInfo | URL) => {
      const url = String(input);
      calls.push(url);
      if (url.endsWith('/api/dubbing/health')) {
        return new Response(JSON.stringify({ status: 'ok' }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      }
      if (url.includes('/api/dubbing/batches?limit=50')) {
        return new Response(JSON.stringify({ batches: [{ id: 'b1', jobs: [{ id: 'j1' }] }] }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      }
      if (url.endsWith('/api/dubbing/jobs/j1')) {
        return new Response(JSON.stringify({ id: 'j1', status: 'synthesizing' }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      }
      return new Response('{}', { status: 404 });
    });
    configureClient({ fetch: fetchMock });

    const store = new DubbingStore();
    const socket = new FakeSocket();
    const unmount = store.mountManagement(socket);

    // Closing handover modal must not drop WS subscription while management page is mounted.
    store.openHandover({ scope: 'movie', scope_ref: 'movie:1', title: 'M', items: [] }, socket);
    store.closeHandover();
    expect(socket.unsubscribed).toBe(false);

    await store.openJobInspector('j1');
    calls.length = 0;

    for (const [evType, batchId] of [
      ['job.queued', 'b1'],
      ['job.updated', 'b1'],
      ['batch.updated', 'b1'],
      ['batch.deleted', 'b-other'],
      ['settings.updated', 'b1'],
    ] as const) {
      socket.emit('dubbing', [
        {
          seq: 1,
          event: {
            kind: 'dubbing_event',
            event_type: evType,
            batch_id: batchId,
            job_id: 'j1',
            status: 'synthesizing',
            progress_bps: 5000,
            label: 'Ep 1',
            message: null,
            error: null,
            payload_json: '{}',
          },
        },
      ]);
    }

    expect(calls).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(650);
    expect(calls.some((u) => u.includes('/api/dubbing/batches?limit=50'))).toBe(true);
    expect(calls.some((u) => u.endsWith('/api/dubbing/health'))).toBe(true);
    expect(calls.some((u) => u.endsWith('/api/dubbing/jobs/j1'))).toBe(true);

    store.closeJobInspector();
    unmount();
    expect(socket.unsubscribed).toBe(true);
    vi.useRealTimers();
  });

  it('prunes jobs deleted in Dubarr miniUI immediately on WS delete and authoritative sync', async () => {
    const fetchMock = vi.fn().mockImplementation(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes('/api/dubbing/batches?limit=50')) {
        return new Response(
          JSON.stringify({
            batches: [
              { id: 'b-stale', title: 'Stale', jobs: [{ id: 'j-stale', status: 'failed' }] },
              { id: 'b-keep', title: 'Keep', jobs: [{ id: 'j-keep', status: 'queued' }] },
            ],
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        );
      }
      if (url.includes('/api/dubbing/jobs?limit=')) {
        return new Response(
          JSON.stringify({
            jobs: [{ id: 'j-keep', batch_id: 'b-keep', status: 'synthesizing' }],
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        );
      }
      return new Response('{}', { status: 404 });
    });
    configureClient({ fetch: fetchMock });

    const store = new DubbingStore();
    const socket = new FakeSocket();
    const unmount = store.mountManagement(socket);

    await store.refreshBatches(50);
    expect(store.batches).toHaveLength(1);
    expect(store.batches[0].id).toBe('b-keep');
    expect(store.lastSyncedAt).not.toBeNull();

    socket.emit('dubbing', [
      {
        seq: 2,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.deleted',
          batch_id: 'b-keep',
          job_id: 'j-keep',
          status: null,
          progress_bps: null,
          label: null,
          message: null,
          error: null,
          payload_json: '{}',
        },
      },
    ]);
    expect(store.batches).toHaveLength(0);
    unmount();
  });

  it('tracks background jobs in Notification Center with href and status and opens unified inspector modal', async () => {
    const fetchMock = vi.fn().mockImplementation(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.endsWith('/api/dubbing/jobs/j-track')) {
        return new Response(
          JSON.stringify({
            id: 'j-track',
            batch_id: 'b-track',
            label: 'Bluey S03E01',
            scope: 'episode',
            status: 'synthesizing',
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        );
      }
      if (url.endsWith('/api/dubbing/batches/b-track')) {
        return new Response(
          JSON.stringify({
            id: 'b-track',
            title: 'Bluey S03E01',
            jobs: [{ id: 'j-track', status: 'synthesizing' }],
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        );
      }
      return new Response('{}', { status: 404 });
    });
    configureClient({ fetch: fetchMock });

    const { toasts } = await import('$lib/stores/toasts');
    const { get } = await import('svelte/store');
    toasts.clearHistory();

    const store = new DubbingStore();
    const socket = new FakeSocket();
    await store.openJobInspector('j-track', socket);
    expect(store.modalOpen).toBe(true);
    expect(store.modalMode).toBe('inspector');
    expect(store.selectedDetailJobId).toBe('j-track');

    store.trackBackgroundJob({
      jobId: 'j-track',
      batchId: 'b-track',
      title: 'Bluey S03E01',
      status: 'synthesizing',
      progress: 0.4,
    });
    store.closeModal();
    expect(store.modalOpen).toBe(false);
    expect(socket.unsubscribed).toBe(false);

    const initialHistory = get(toasts.history);
    expect(initialHistory[0].href).toBe('/dubbing?job=j-track');
    expect(initialHistory[0].status).toBe('TTS Synth');

    socket.emit('dubbing', [
      {
        seq: 3,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.completed',
          batch_id: 'b-track',
          job_id: 'j-track',
          status: 'completed',
          progress_bps: 10000,
          label: 'Bluey S03E01',
          message: 'Done',
          error: null,
          payload_json: '{}',
        },
      },
    ]);

    const finalHistory = get(toasts.history);
    expect(finalHistory[0].title).toBe('Vietnamese Dubbing complete');
    expect(finalHistory[0].href).toBe('/dubbing?job=j-track');
    expect(finalHistory[0].status).toBe('Completed');
    expect(socket.unsubscribed).toBe(true);
  });

  it('merges partial WS events without wiping live progress/message or injecting bogus log rows', () => {
    const store = new DubbingStore();
    const socket = new FakeSocket();
    store.openHandover(
      { scope: 'episode', scope_ref: 'ep:1', title: 'Partial Test', items: [] },
      socket,
    );

    socket.emit('dubbing', [
      {
        seq: 1,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.demucs',
          batch_id: 'b1',
          job_id: 'j1',
          status: 'demucs',
          progress_bps: 3500,
          label: 'Ep 1',
          message: 'Separating stems chunk 4/10',
          error: null,
          payload_json: '{}',
        },
      },
      {
        seq: 2,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.updated',
          batch_id: 'b1',
          job_id: 'j1',
          status: 'demucs',
          progress_bps: null,
          label: null,
          message: null,
          error: null,
          payload_json: '{}',
        },
      },
    ]);

    expect(store.liveByJobId.j1.progress).toBeCloseTo(0.35);
    expect(store.liveByJobId.j1.message).toBe('Separating stems chunk 4/10');
    expect(store.liveByJobId.j1.label).toBe('Ep 1');
    expect(store.activityLogByJobId.j1).toHaveLength(1);
    expect(store.activityLogByJobId.j1[0].message).toBe('Separating stems chunk 4/10');

    // A transition back to active status clears any prior stale error.
    socket.emit('dubbing', [
      {
        seq: 3,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.failed',
          batch_id: 'b1',
          job_id: 'j1',
          status: 'failed',
          progress_bps: 3500,
          label: 'Ep 1',
          message: null,
          error: 'Transient crash',
          payload_json: '{}',
        },
      },
      {
        seq: 4,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.updated',
          batch_id: 'b1',
          job_id: 'j1',
          status: 'synthesizing',
          progress_bps: 5500,
          label: null,
          message: null,
          error: null,
          payload_json: '{}',
        },
      },
    ]);
    expect(store.liveByJobId.j1.error).toBeNull();
    expect(store.liveByJobId.j1.status).toBe('synthesizing');

    store.closeModal();
    expect(store.activeBatch).toBeNull();
    expect(store.activeBatchId).toBeNull();
  });

  it('pre-seeds selectedJobDetail from cached batches and clears stale activeBatch when opening a different job', async () => {
    let resolveDetail!: (r: Response) => void;
    const fetchMock = vi.fn().mockImplementation(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.endsWith('/api/dubbing/jobs/j-cached')) {
        return new Promise<Response>((res) => {
          resolveDetail = res;
        });
      }
      if (url.endsWith('/api/dubbing/jobs/j-missing')) {
        return new Response(JSON.stringify({ id: 'j-missing', status: 'queued' }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      }
      if (url.endsWith('/api/dubbing/batches/b-cached')) {
        return new Response(
          JSON.stringify({ id: 'b-cached', jobs: [{ id: 'j-cached', status: 'demucs' }] }),
          {
            status: 200,
            headers: { 'Content-Type': 'application/json' },
          },
        );
      }
      return new Response('{}', { status: 404 });
    });
    configureClient({ fetch: fetchMock });

    const store = new DubbingStore();
    const socket = new FakeSocket();
    store.batches = [
      {
        id: 'b-cached',
        batch_id: 'b-cached',
        title: 'Cached Series',
        status: 'demucs',
        jobs: [
          {
            id: 'j-cached',
            batch_id: 'b-cached',
            label: 'Cached Ep 1',
            status: 'demucs',
            progress: 0.25,
          },
        ],
      },
    ];

    const openPromise = store.openJobInspector('j-cached', socket);
    expect(store.selectedJobLoading).toBe(false);
    expect(store.selectedJobDetail?.id).toBe('j-cached');
    expect(store.activeBatchId).toBe('b-cached');

    resolveDetail(
      new Response(
        JSON.stringify({
          id: 'j-cached',
          batch_id: 'b-cached',
          label: 'Cached Ep 1',
          status: 'demucs',
          progress: 0.3,
        }),
        { status: 200, headers: { 'Content-Type': 'application/json' } },
      ),
    );
    await openPromise;
    expect(store.selectedJobDetail?.progress).toBe(0.3);

    // Opening an uncached standalone job must drop the stale b-cached batch immediately.
    await store.openJobInspector('j-missing', socket);
    expect(store.activeBatch).toBeNull();
    expect(store.activeBatchId).toBeNull();
    expect(store.selectedJobDetail?.id).toBe('j-missing');

    store.closeModal();
  });

  it('infers V6.3.0 queued_* and held statuses from SSE event_type when status field is omitted', () => {
    const store = new DubbingStore();
    const socket = new FakeSocket();
    store.openHandover(
      { scope: 'episode', scope_ref: 'ep:42', title: 'Test Ep', items: [] },
      socket,
    );

    socket.emit('dubbing', [
      {
        seq: 1,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.queued_gpu',
          batch_id: 'b63',
          job_id: 'j63',
          status: null,
          progress_bps: null,
          label: 'S01E01',
          message: null,
          error: null,
          payload_json: '{"type":"job.queued_gpu"}',
        },
      },
      {
        seq: 2,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.held',
          batch_id: 'b63',
          job_id: 'j64',
          status: null,
          progress_bps: null,
          label: 'S01E02',
          message: 'Paused by user',
          error: null,
          payload_json: '{"type":"job.held"}',
        },
      },
    ]);

    expect(store.liveByJobId.j63.status).toBe('queued_gpu');
    expect(store.liveByJobId.j64.status).toBe('held');
    expect(store.liveByJobId.j64.error).toBeNull();
    store.closeHandover();
  });

  it('applies job.delta, batch.delta, pool.telemetry, and dubbing.connection_state in-place without HTTP refetch', () => {
    const fetchMock = vi.fn();
    configureClient({ fetch: fetchMock as unknown as typeof fetch });

    const store = new DubbingStore();
    const socket = new FakeSocket();
    store.batches = [
      {
        id: 'b100',
        status: 'running',
        progress: 0.1,
        jobs: [{ id: 'j100', status: 'demucs', progress: 0.1 }],
      },
    ];
    store.health = { status: 'ok', lanes: { mode: 'v6' } };
    const unmount = store.mountManagement(socket);
    const refreshSpy = vi.spyOn(store, 'scheduleManagementRefresh');

    socket.emit('dubbing', [
      {
        seq: 1,
        event: {
          kind: 'dubbing_event',
          event_type: 'dubbing.connection_state',
          batch_id: null,
          job_id: null,
          status: 'connected',
          progress_bps: null,
          label: null,
          message: 'Connected',
          error: null,
          payload_json: JSON.stringify({
            type: 'dubbing.connection_state',
            data: { state: 'connected', message: 'Connected' },
          }),
        },
      },
      {
        seq: 2,
        event: {
          kind: 'dubbing_event',
          event_type: 'pool.telemetry',
          batch_id: null,
          job_id: null,
          status: null,
          progress_bps: null,
          label: null,
          message: null,
          error: null,
          payload_json: JSON.stringify({
            type: 'pool.telemetry',
            data: { pools: { gpu_vram: { active_count: 1, base_max_units: 2 } } },
          }),
        },
      },
      {
        seq: 3,
        event: {
          kind: 'dubbing_event',
          event_type: 'job.delta',
          batch_id: 'b100',
          job_id: 'j100',
          status: 'mixing',
          progress_bps: 7500,
          label: null,
          message: 'Mixing audio',
          error: null,
          payload_json: JSON.stringify({
            type: 'job.delta',
            data: { batch_id: 'b100', job_id: 'j100', delta: { stage_note: 'ok' } },
          }),
        },
      },
      {
        seq: 4,
        event: {
          kind: 'dubbing_event',
          event_type: 'batch.delta',
          batch_id: 'b100',
          job_id: null,
          status: 'mixing',
          progress_bps: 8000,
          label: null,
          message: null,
          error: null,
          payload_json: JSON.stringify({
            type: 'batch.delta',
            data: { batch_id: 'b100', delta: { completed_count: 1 } },
          }),
        },
      },
    ]);

    expect(store.connectionState).toBe('connected');
    expect(store.health?.lanes).toMatchObject({
      mode: 'v6',
      pools: { gpu_vram: { active_count: 1, base_max_units: 2 } },
    });
    expect(store.batches[0].status).toBe('mixing');
    expect(store.batches[0].progress).toBeCloseTo(0.8);
    expect((store.batches[0] as Record<string, unknown>).completed_count).toBe(1);
    const jobs = store.batches[0].jobs;
    if (!jobs) throw new Error('Missing batch jobs');
    expect(jobs[0].status).toBe('mixing');
    expect(jobs[0].progress).toBeCloseTo(0.75);
    expect((jobs[0] as Record<string, unknown>).stage_note).toBe('ok');
    expect(refreshSpy).not.toHaveBeenCalled();
    expect(fetchMock).not.toHaveBeenCalled();

    unmount();
  });
});

describe('DubbingStore unified overlay state machine', () => {
  it('enforces mutual exclusion across subtitle, wizard, and tracker surfaces while preserving Wizard draft', async () => {
    const store = new DubbingStore();
    store.reset();
    expect(store.activeSurface).toBe('none');

    const ctx = {
      scope: 'episode' as const,
      scope_ref: 'ep:42',
      title: 'Test Show · S01E01',
      items: [
        {
          canonical_path: '/media/tv/Test.S01E01.mkv',
          library_file_id: 42,
          library_series_id: 7,
          tmdb_id: 999,
          season_number: 1,
          episode_number: 1,
          media_type: 'tv',
          label: 'Test Show · S01E01',
          title: 'Test Show',
          audio_tracks: [],
          subtitle_tracks: [],
        },
      ],
    };

    const socket = { subscribe: () => () => {} };
    store.openWizard(ctx, socket);
    const revBefore = store.sessionRevision;
    expect(store.activeSurface).toBe('wizard');
    expect(store.modalOpen).toBe(true);
    expect(store.subtitleHubOpen).toBe(false);

    // Suspend Wizard -> open Subtitle Hub (draft & sessionRevision untouched)
    store.openSubtitleHub(
      {
        title: 'Test Show · S01E01',
        fileId: 42,
        seriesId: 7,
        tmdbId: 999,
        season: 1,
        episode: 1,
        hasFile: true,
        canonicalPath: '/media/tv/Test.S01E01.mkv',
        mediaType: 'tv',
      },
      { returnToWizard: true },
    );
    expect(store.activeSurface).toBe('subtitle');
    expect(store.subtitleHubReturnToWizard).toBe(true);
    expect(store.modalOpen).toBe(true);
    expect(store.sessionRevision).toBe(revBefore);
    expect(store.context).toBe(ctx);

    // Esc/close from Subtitle Hub returns cleanly to suspended Wizard and bumps return revision
    const returnRevBefore = store.subtitleHubReturnRevision;
    store.closeSubtitleHub();
    expect(store.activeSurface).toBe('wizard');
    expect(store.subtitleHubOpen).toBe(false);
    expect(store.subtitleHubTarget).toBeNull();
    expect(store.subtitleHubReturnRevision).toBe(returnRevBefore + 1);
    expect(store.sessionRevision).toBe(revBefore);
    expect(store.context).toBe(ctx);

    // Switching directly to tracker clears any open Subtitle Hub
    store.openSubtitleHub({ title: 'Standalone', fileId: 10, hasFile: true });
    expect(store.activeSurface).toBe('subtitle');
    expect(store.subtitleHubReturnToWizard).toBe(false);

    store.openTracker({ batch_id: 'b-1', scope: 'episode', title: 'Batch 1', jobs: [] }, socket);
    expect(store.activeSurface).toBe('tracker');
    expect(store.subtitleHubOpen).toBe(false);
    expect(store.subtitleHubTarget).toBeNull();

    // closeModal clears all surfaces
    store.openSubtitleHub({ title: 'Leftover', fileId: 11, hasFile: true });
    store.closeModal();
    expect(store.activeSurface).toBe('none');
    expect(store.subtitleHubOpen).toBe(false);
    expect(store.modalOpen).toBe(false);
  });

  it('hands over from Subtitle Hub to Dubbing scope and to Job Tracker cleanly', async () => {
    const store = new DubbingStore();
    store.reset();

    const openScopeSpy = vi.spyOn(store, 'openForScope').mockResolvedValue(undefined);
    const openInspectorSpy = vi.spyOn(store, 'openJobInspector').mockResolvedValue(undefined);

    store.openSubtitleHub({
      title: 'Movie A',
      fileId: 55,
      movieId: 9,
      hasFile: true,
      dubbingScope: {
        scope: 'movie',
        scopeRef: 'movie:9',
        fallbackTitle: 'Movie A',
        fileId: 55,
      },
    });
    await store.handoverSubtitleHubToDubbing();
    expect(store.subtitleHubOpen).toBe(false);
    expect(store.subtitleHubTarget).toBeNull();
    expect(openScopeSpy).toHaveBeenCalledWith('movie', 'movie:9', 'Movie A', { fileId: 55 });

    store.openSubtitleHub({ title: 'Movie A', fileId: 55, hasFile: true });
    await store.openJobFromSubtitleHub('job-abc');
    expect(store.subtitleHubOpen).toBe(false);
    expect(store.subtitleHubTarget).toBeNull();
    expect(openInspectorSpy).toHaveBeenCalledWith('job-abc');
  });
});
