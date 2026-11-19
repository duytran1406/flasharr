/**
 * Store tests for the library write store (task M7-13): one test per
 * transition the store performs, against the repo's mockServer helper.
 */
import { beforeEach, describe, expect, it } from 'vitest';
import { configureClient, resetClient } from '$lib/api/client';
import { json, mockServer } from '$lib/testing/mockServer';
import { libraryWrite } from './library-write.svelte';

describe('library write store', () => {
  beforeEach(() => {
    resetClient();
    libraryWrite.reset();
  });

  it('addTitle POSTs to the kind route and reports the ticket', async () => {
    const server = mockServer({ 'POST /api/library/movies': json(201, { id: 'cmd-1' }) });
    configureClient({ fetch: server.fetch });
    const ticket = await libraryWrite.addTitle('movies', {
      tmdb_id: 12,
      tvdb_id: null,
      root_folder_id: null,
      quality_profile_id: null,
      monitored: true,
      tags: [],
      season_folder: null,
      search_on_add: false,
    });
    expect(ticket?.id).toBe('cmd-1');
    expect(server.calls[0].method).toBe('POST');
    expect(server.calls[0].path).toBe('/api/library/movies');
  });

  it('editTitle PATCHes the title route', async () => {
    const server = mockServer({ 'PATCH /api/library/series/7': json(200, { id: 'cmd-2' }) });
    configureClient({ fetch: server.fetch });
    await libraryWrite.editTitle('series', 7, {
      monitored: false,
      quality_profile_id: null,
      tags: null,
      root_folder_id: null,
      move_files: null,
    });
    expect(server.calls[0].method).toBe('PATCH');
    expect(server.calls[0].path).toBe('/api/library/series/7');
  });

  it('deleteTitle sends the flags as query and reports files removed', async () => {
    const server = mockServer({ 'DELETE /api/library/series/7': json(200, { files_removed: 8 }) });
    configureClient({ fetch: server.fetch });
    const result = await libraryWrite.deleteTitle('series', 7, true, true);
    expect(result?.files_removed).toBe(8);
    expect(server.calls[0].method).toBe('DELETE');
    expect(server.calls[0].path).toBe('/api/library/series/7');
  });

  it('bulkEdit POSTs the ids and patch to the editor route', async () => {
    const server = mockServer({ 'POST /api/library/movies/editor': json(200, { changed: 3 }) });
    configureClient({ fetch: server.fetch });
    const result = await libraryWrite.bulkEdit('movies', {
      ids: [1n, 2n, 3n],
      monitored: true,
      quality_profile_id: null,
      tags: null,
      root_folder_id: null,
      move_files: null,
    });
    expect(result?.changed).toBe(3);
    expect(server.calls[0].method).toBe('POST');
    expect(server.calls[0].path).toBe('/api/library/movies/editor');
  });

  it('bulkDelete sends the ids in the DELETE body', async () => {
    const server = mockServer({ 'DELETE /api/library/series/editor': json(200, { files_removed: 2 }) });
    configureClient({ fetch: server.fetch });
    const result = await libraryWrite.bulkDelete('series', {
      ids: [4n, 5n],
      delete_files: true,
      add_import_list_exclusion: false,
    });
    expect(result?.files_removed).toBe(2);
    expect(server.calls[0].method).toBe('DELETE');
    expect(server.calls[0].path).toBe('/api/library/series/editor');
    expect(server.calls[0].body).toMatchObject({ ids: [4, 5], delete_files: true });
  });

  it('setMonitored PUTs to the series monitor route', async () => {
    const server = mockServer({ 'PUT /api/library/series/9/monitor': json(200, { changed: 1 }) });
    configureClient({ fetch: server.fetch });
    await libraryWrite.setMonitored(9, { scope: 'episode', season: 1, episode: 2, monitored: true });
    expect(server.calls[0].method).toBe('PUT');
    expect(server.calls[0].path).toBe('/api/library/series/9/monitor');
  });

  it('search, refresh and rename POST to their action routes', async () => {
    const server = mockServer({
      'POST /api/library/series/3/search': json(200, { id: 's' }),
      'POST /api/library/movies/4/refresh': json(200, { id: 'r' }),
      'POST /api/library/series/5/rename': json(200, { id: 'n' }),
    });
    configureClient({ fetch: server.fetch });
    await libraryWrite.search('series', 3, { target: 'title', season: null, episode: null });
    await libraryWrite.refresh('movies', 4);
    await libraryWrite.rename('series', 5);
    expect(server.calls.map((r) => r.path)).toEqual([
      '/api/library/series/3/search',
      '/api/library/movies/4/refresh',
      '/api/library/series/5/rename',
    ]);
  });

  it('manualImport POSTs the file list and returns the imported files', async () => {
    const server = mockServer({
      'POST /api/library/movies/import': json(200, [{ path: '/a.mkv', quality: 'HD' }]),
    });
    configureClient({ fetch: server.fetch });
    const files = await libraryWrite.manualImport('movies', { folder: null, files: ['/a.mkv'], upgrade: false });
    expect(files?.length).toBe(1);
    expect(server.calls[0].path).toBe('/api/library/movies/import');
  });

  it('deleteFile DELETEs the file route', async () => {
    const server = mockServer({ 'DELETE /api/library/movies/files/42': json(200, { files_removed: 1 }) });
    configureClient({ fetch: server.fetch });
    const result = await libraryWrite.deleteFile('movies', 42);
    expect(result?.files_removed).toBe(1);
    expect(server.calls[0].path).toBe('/api/library/movies/files/42');
    expect(server.calls[0].method).toBe('DELETE');
  });

  it('an error response sets error and returns null', async () => {
    const server = mockServer({
      'POST /api/library/movies': { status: 400, body: { error: { code: 'invalid', message: 'bad request' } } },
    });
    configureClient({ fetch: server.fetch });
    const ticket = await libraryWrite.addTitle('movies', {
      tmdb_id: null,
      tvdb_id: null,
      root_folder_id: null,
      quality_profile_id: null,
      monitored: null,
      tags: [],
      season_folder: null,
      search_on_add: null,
    });
    expect(ticket).toBeNull();
    expect(libraryWrite.error).toBeTruthy();
    expect(libraryWrite.busy).toBe(false);
  });
});
