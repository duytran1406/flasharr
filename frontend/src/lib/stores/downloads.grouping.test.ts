/**
 * Unit tests for the downloads store pure functions: acquisitionToTask adapter,
 * groupRows grouping, state mapping, batch filter.
 */
import { describe, expect, it } from 'vitest';
import type { AcquisitionDto } from '$lib/api/generated/AcquisitionDto';
import { acquisitionToTask, groupRows, type DownloadTask } from './downloads.svelte';

function dto(overrides: Partial<AcquisitionDto> = {}): AcquisitionDto {
  return {
    id: 'acq-1',
    origin: 'ui',
    title: 'Test.mkv',
    state: 'downloading',
    source: { kind: 'hosted_file', display: 'https://host.example/...' },
    progress: { done_bytes: 500, total_bytes: 1000, bytes_per_sec: 100, percent: 50 },
    files: [{ name: 'test.mkv', size_bytes: 1000, placed_path: null }],
    error: null,
    created_at: 1700000000000,
    updated_at: 1700000001000,
    step_index: 0,
    step_total: 1,
    fallback_reason: null,
    batch_id: null,
    batch_name: null,
    needs_evaluation: false,
    ...overrides,
  };
}

function task(overrides: Partial<DownloadTask> = {}): DownloadTask {
  return {
    id: 't-1',
    filename: 'Test.mkv',
    state: 'DOWNLOADING',
    progress: 50,
    size: 1000,
    downloaded: 500,
    speed: 100,
    host: '',
    category: '',
    priority: 0,
    segments: 0,
    retry_count: 0,
    created_at: new Date(1700000000000).toISOString(),
    started_at: null,
    completed_at: null,
    wait_until: null,
    error_message: null,
    ...overrides,
  };
}

describe('acquisitionToTask', () => {
  it('maps snake_case states to legacy uppercase', () => {
    const pairs: [string, string][] = [
      ['queued', 'QUEUED'],
      ['resolving', 'STARTING'],
      ['downloading', 'DOWNLOADING'],
      ['placing', 'EXTRACTING'],
      ['importing', 'IMPORTING'],
      ['completed', 'COMPLETED'],
      ['paused', 'PAUSED'],
      ['waiting', 'WAITING'],
      ['failed', 'FAILED'],
      ['cancelled', 'CANCELLED'],
    ];
    for (const [v2, legacy] of pairs) {
      const result = acquisitionToTask(dto({ state: v2 as AcquisitionDto['state'] }));
      expect(result.state).toBe(legacy);
    }
  });

  it('maps title to filename', () => {
    const result = acquisitionToTask(dto({ title: 'Breaking.Bad.S01E01.mkv' }));
    expect(result.filename).toBe('Breaking.Bad.S01E01.mkv');
  });

  it('maps progress fields', () => {
    const result = acquisitionToTask(
      dto({ progress: { done_bytes: 250, total_bytes: 500, bytes_per_sec: 42, percent: 50 } }),
    );
    expect(result.progress).toBe(50);
    expect(result.size).toBe(500);
    expect(result.downloaded).toBe(250);
    expect(result.speed).toBe(42);
    expect(result.eta).toBe(0);
  });

  it('defaults progress to 0 when null', () => {
    const result = acquisitionToTask(dto({ progress: null }));
    expect(result.progress).toBe(0);
    expect(result.size).toBe(0);
    expect(result.downloaded).toBe(0);
    expect(result.speed).toBe(0);
  });

  it('maps source.kind to download_source', () => {
    expect(
      acquisitionToTask(dto({ source: { kind: 'torrent', display: '' } })).download_source,
    ).toBe('torrent');
    expect(
      acquisitionToTask(dto({ source: { kind: 'debrid_item', display: '' } })).download_source,
    ).toBe('torbox');
    expect(
      acquisitionToTask(dto({ source: { kind: 'hosted_file', display: '' } })).download_source,
    ).toBe('fshare');
    expect(
      acquisitionToTask(dto({ source: { kind: 'hosted_folder', display: '' } })).download_source,
    ).toBe('fshare');
    expect(
      acquisitionToTask(
        dto({
          source: { kind: 'hosted_file', display: 'https://comet.elfhosted.com/…' },
          transport: 'debrid_http',
          provider_label: 'Debrid',
        }),
      ).download_source,
    ).toBe('torbox');
    expect(
      acquisitionToTask(
        dto({
          source: { kind: 'hosted_file', display: 'https://cdn.example.com/…' },
          provider_label: 'Direct HTTP',
        }),
      ).download_source,
    ).toBe('http');
  });

  it('carries batch_id and batch_name', () => {
    const result = acquisitionToTask(dto({ batch_id: 'b-1', batch_name: 'Season 1' }));
    expect(result.batch_id).toBe('b-1');
    expect(result.batch_name).toBe('Season 1');
  });

  it('maps error.message to error_message', () => {
    const result = acquisitionToTask(dto({ error: { class: 'transient', message: 'timeout' } }));
    expect(result.error_message).toBe('timeout');
  });

  it('converts created_at ms to ISO string', () => {
    const result = acquisitionToTask(dto({ created_at: 1700000000000 }));
    expect(result.created_at).toBe(new Date(1700000000000).toISOString());
  });

  it('populates Debrid provider, BTIH info_hash, plan step, and release quality tags', () => {
    const hash = 'a72d693a32bedcd1df1520e636abbbf101234567';
    const result = acquisitionToTask(
      dto({
        title: 'How to Rob a Bank 2026 1080P AMZN WEB-DL DD+5.1 X265 POOTLED.mkv',
        source: { kind: 'debrid_item', display: hash },
        info_hash: hash,
        provider_label: 'TorBox',
        transport: 'debrid_http',
        step_index: 0,
        step_total: 2,
      }),
    );
    expect(result.download_source).toBe('torbox');
    expect(result.external_provider).toBe('TorBox');
    expect(result.info_hash).toBe(hash);
    expect(result.external_id).toBe(hash);
    expect(result.execution_strategy).toBe('debrid_http');
    expect(result.resolution).toBe('1080p');
    expect(result.quality).toBe('1080p · WEB-DL · x265');
    expect(result.step_index).toBe(0);
    expect(result.step_total).toBe(2);
  });

  it('populates Embedded BitTorrent provider and BTIH hash for native torrents', () => {
    const hash = '6162636465666768696a6b6c6d6e6f7071727374';
    const result = acquisitionToTask(
      dto({
        source: { kind: 'torrent', display: hash },
        info_hash: hash,
        provider_label: 'Embedded BitTorrent',
        transport: 'bittorrent',
      }),
    );
    expect(result.download_source).toBe('torrent');
    expect(result.external_provider).toBe('Embedded BitTorrent');
    expect(result.info_hash).toBe(hash);
    expect(result.external_id).toBe(hash);
    expect(result.execution_strategy).toBe('bittorrent');
  });

  it('maps target (episode/season/movie) and TMDB collection metadata onto DownloadTask', () => {
    const epTask = acquisitionToTask(
      dto({
        title: 'Severance.S01E03.In.Perpetuity.2160p.WEB-DL.mkv',
        media_kind: 'series',
        tvdb_id: 371980,
        tmdb_id: 95396,
        media_ref: {
          type: 'series',
          tmdb: 95396,
          tvdb: 371980,
          imdb: null,
          title: 'Severance',
          year: 2022,
        },
        target: { kind: 'episode', season: 1, episode: 3 },
      }),
    );
    expect(epTask.tmdb_title).toBe('Severance');
    expect(epTask.tmdb_year).toBe(2022);
    expect(epTask.tmdb_season).toBe(1);
    expect(epTask.tmdb_episode).toBe(3);

    const collTask = acquisitionToTask(
      dto({
        title: 'The.Witch.2018.1080p.BluRay.x265.mkv',
        media_kind: 'movie',
        tmdb_id: 523849,
        batch_id: 'media:collection:974787',
        batch_name: 'The Witch Collection',
        media_ref: {
          type: 'movie',
          tmdb: 523849,
          tvdb: null,
          imdb: null,
          title: 'The Witch: Part 1 - The Subversion',
          year: 2018,
          collection_id: 974787,
          collection_name: 'The Witch Collection',
        },
        target: { kind: 'movie' },
      }),
    );
    expect(collTask.collection_id).toBe(974787);
    expect(collTask.collection_name).toBe('The Witch Collection');
    expect(collTask.tmdb_year).toBe(2018);
  });
});

describe('groupRows', () => {
  it('returns standalone tasks ungrouped', () => {
    const tasks = [task({ id: 't-1' }), task({ id: 't-2' })];
    const result = groupRows(tasks);
    expect(result.batches).toHaveLength(0);
    expect(result.standalone).toHaveLength(2);
    expect(result.rows).toHaveLength(2);
    expect(result.rows.every((r) => r.kind === 'download')).toBe(true);
  });

  it('groups tasks by batch_id', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'Season 1', state: 'DOWNLOADING' }),
      task({ id: 't-2', batch_id: 'b-1', batch_name: 'Season 1', state: 'COMPLETED' }),
      task({ id: 't-3', batch_id: 'b-2', batch_name: 'Season 2', state: 'FAILED' }),
    ];
    const result = groupRows(tasks);
    expect(result.batches).toHaveLength(2);
    expect(result.standalone).toHaveLength(0);
    expect(result.rows).toHaveLength(2);
    expect(result.rows.every((r) => r.kind === 'batch')).toBe(true);
  });

  it('derives correct per-state counters', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'B', state: 'DOWNLOADING' }),
      task({ id: 't-2', batch_id: 'b-1', batch_name: 'B', state: 'COMPLETED' }),
      task({ id: 't-3', batch_id: 'b-1', batch_name: 'B', state: 'FAILED' }),
      task({ id: 't-4', batch_id: 'b-1', batch_name: 'B', state: 'PAUSED' }),
      task({ id: 't-5', batch_id: 'b-1', batch_name: 'B', state: 'QUEUED' }),
    ];
    const result = groupRows(tasks);
    const batch = result.batches[0]!;
    expect(batch.total_items).toBe(5);
    expect(batch.downloading_items).toBe(1);
    expect(batch.completed_items).toBe(1);
    expect(batch.failed_items).toBe(1);
    expect(batch.paused_items).toBe(1);
    expect(batch.queued_items).toBe(1);
  });

  it('computes weighted progress and speed sum', () => {
    const tasks = [
      task({
        id: 't-1',
        batch_id: 'b-1',
        batch_name: 'B',
        size: 1000,
        downloaded: 500,
        speed: 100,
        state: 'DOWNLOADING',
      }),
      task({
        id: 't-2',
        batch_id: 'b-1',
        batch_name: 'B',
        size: 1000,
        downloaded: 1000,
        speed: 0,
        state: 'COMPLETED',
      }),
    ];
    const result = groupRows(tasks);
    const batch = result.batches[0]!;
    expect(batch.total_size).toBe(2000);
    expect(batch.downloaded_size).toBe(1500);
    expect(batch.progress).toBe(75);
    expect(batch.speed).toBe(100);
  });

  it('puts batches before standalone in rows', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'B', state: 'DOWNLOADING' }),
      task({ id: 't-2', state: 'QUEUED' }),
    ];
    const result = groupRows(tasks);
    expect(result.rows[0]!.kind).toBe('batch');
    expect(result.rows[1]!.kind).toBe('download');
  });

  it('uses earliest created_at for batch', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'B', created_at: '2026-01-02T00:00:00.000Z' }),
      task({ id: 't-2', batch_id: 'b-1', batch_name: 'B', created_at: '2026-01-01T00:00:00.000Z' }),
    ];
    const result = groupRows(tasks);
    expect(result.batches[0]!.created_at).toBe('2026-01-01T00:00:00.000Z');
  });

  it('picks FAILED aggregate state when any member is failed', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'B', state: 'COMPLETED' }),
      task({ id: 't-2', batch_id: 'b-1', batch_name: 'B', state: 'FAILED' }),
    ];
    const result = groupRows(tasks);
    expect(result.batches[0]!.state).toBe('FAILED');
  });

  it('picks DOWNLOADING when any member is active and none failed', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'B', state: 'COMPLETED' }),
      task({ id: 't-2', batch_id: 'b-1', batch_name: 'B', state: 'DOWNLOADING' }),
    ];
    const result = groupRows(tasks);
    expect(result.batches[0]!.state).toBe('DOWNLOADING');
  });

  it('counts STARTING and IMPORTING as downloading_items', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'B', state: 'STARTING' }),
      task({ id: 't-2', batch_id: 'b-1', batch_name: 'B', state: 'IMPORTING' }),
      task({ id: 't-3', batch_id: 'b-1', batch_name: 'B', state: 'EXTRACTING' }),
    ];
    const result = groupRows(tasks);
    expect(result.batches[0]!.downloading_items).toBe(3);
  });

  it('counts WAITING as queued_items', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'B', state: 'WAITING' }),
      task({ id: 't-2', batch_id: 'b-1', batch_name: 'B', state: 'QUEUED' }),
    ];
    const result = groupRows(tasks);
    expect(result.batches[0]!.queued_items).toBe(2);
  });

  it('counts CANCELLED and SKIPPED as failed_items', () => {
    const tasks = [
      task({ id: 't-1', batch_id: 'b-1', batch_name: 'B', state: 'CANCELLED' }),
      task({ id: 't-2', batch_id: 'b-1', batch_name: 'B', state: 'SKIPPED' }),
    ];
    const result = groupRows(tasks);
    expect(result.batches[0]!.failed_items).toBe(2);
  });
});
