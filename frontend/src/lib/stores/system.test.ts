import { beforeEach, expect, it, vi } from 'vitest';
import { get, put } from '$lib/api/client';
import { downloadSettings, fetchDownloadSettings, saveDownloadSettings } from './system';

vi.mock('$lib/api/client', () => ({ get: vi.fn(), put: vi.fn(), post: vi.fn(), del: vi.fn() }));

const stored = {
  download_root: '/downloads',
  max_concurrent: 3,
  speed_limit_kib: null,
  segments_per_file: 8,
  max_reassign_kib: 1024,
  auto_speed_up: true,
};

beforeEach(() => vi.resetAllMocks());

it('reads all three M11 fields from the downloads section', async () => {
  vi.mocked(get).mockResolvedValue(stored);
  expect(await fetchDownloadSettings()).toBe(true);
  let value;
  const unsubscribe = downloadSettings.subscribe((next) => (value = next));
  expect(value).toMatchObject({
    segments_per_file: 8,
    max_reassign_kib: 1024,
    auto_speed_up: true,
  });
  unsubscribe();
});

it('writes all three M11 fields so a save does not reset them', async () => {
  vi.mocked(put).mockResolvedValue(undefined);
  const result = await saveDownloadSettings({
    directory: '/downloads',
    max_concurrent: 3,
    segments_per_file: 8,
    max_reassign_kib: 1024,
    auto_speed_up: true,
  });
  expect(result.success).toBe(true);
  expect(vi.mocked(put).mock.calls[0][1]).toMatchObject(stored);
});
