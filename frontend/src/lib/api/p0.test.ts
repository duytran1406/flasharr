import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from './client';
import { fetchSystemDoctor, fetchTrailer } from './p0';
import { adaptSearchRowToRaw } from '$lib/components/smart-search/resultUtils';
import type { SearchRowDto } from './generated/SearchRowDto';

vi.mock('./client', () => ({
  api: {
    get: vi.fn(),
    post: vi.fn(),
    put: vi.fn(),
    del: vi.fn(),
  },
}));

describe('HolyArrs P0 frontend adapters & helpers', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('memoizes trailer lookups per media kind and id and rejects non-positive ids', async () => {
    expect(await fetchTrailer('movie', 0)).toBeNull();
    expect(await fetchTrailer('tv', -5)).toBeNull();
    expect(api.get).not.toHaveBeenCalled();

    vi.mocked(api.get).mockResolvedValueOnce({
      youtube_key: 'Way9Dexny3w',
      name: 'Official Trailer',
      official: true,
    });
    const first = await fetchTrailer('movie', 693134);
    const second = await fetchTrailer('movie', 693134);
    expect(first?.youtube_key).toBe('Way9Dexny3w');
    expect(second?.youtube_key).toBe('Way9Dexny3w');
    expect(api.get).toHaveBeenCalledTimes(1);
  });

  it('requests cached report by default and live probes when live=true', async () => {
    vi.mocked(api.get).mockResolvedValue({
      overall_status: 'OK',
      checked_at_ms: 1,
      summary: { ok: 1, warn: 0, fail: 0 },
      seeding: [],
      checks: [],
    });

    await fetchSystemDoctor();
    expect(api.get).toHaveBeenNthCalledWith(1, '/api/system/doctor', { query: undefined });

    await fetchSystemDoctor({ live: true });
    expect(api.get).toHaveBeenNthCalledWith(2, '/api/system/doctor', {
      query: { live: 'true' },
    });
  });

  it('adapts SearchRowDto explainable verdict scores, rung, and traits cleanly', () => {
    const row: SearchRowDto = {
      id: 'row-1',
      name: 'Dune.Part.Two.2024.2160p.WEB-DL.DV.VietDub-FLUX.mkv',
      coverage: { kind: 'movie' },
      quality: 2160,
      size_bytes: 18_500_000_000,
      seeders: null,
      cache: { kind: 'cached', provider: 'fshare' },
      candidates: ['cand-1'],
      sources: ['fshare'],
      verdict: {
        accepted: true,
        total_score: 295,
        quality_rung: 'WEBDL-2160p',
        source_tier: 'fshare_vip',
        matched_traits: [
          { label: 'VietDub', points: 100 },
          { label: 'Dolby Vision', points: 50 },
        ],
        rejection_reasons: [],
      },
    };

    const adapted = adaptSearchRowToRaw(row);
    expect(adapted.quality).toBe('WEBDL-2160p');
    expect(adapted.total_score).toBe(295);
    expect(adapted.verdict?.accepted).toBe(true);
    expect(adapted.verdict?.matched_traits).toHaveLength(2);
  });
});
