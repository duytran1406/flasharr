import { describe, expect, it } from 'vitest';
import {
  addQualityRungToProfileItems,
  extractDisallowedQualityRung,
} from './qualityProfilePrompt';

describe('qualityProfilePrompt helpers', () => {
  it('extracts canonical disallowed quality rung from rejected verdicts', () => {
    expect(
      extractDisallowedQualityRung({
        accepted: false,
        total_score: 80,
        quality_rung: 'WEBDL-720p',
        source_tier: 'torrent',
        matched_traits: [],
        rejection_reasons: ['Quality WEBDL-720p not allowed by profile'],
      }),
    ).toBe('WEB-DL-720p');

    expect(
      extractDisallowedQualityRung({
        accepted: false,
        total_score: 170,
        quality_rung: 'WEB-DL-2160p',
        source_tier: 'cached_debrid',
        matched_traits: [],
        rejection_reasons: ['Quality WEB-DL-2160p not allowed by profile'],
      }),
    ).toBe('WEB-DL-2160p');
  });

  it('returns null for accepted verdicts or non-quality rejections', () => {
    expect(
      extractDisallowedQualityRung({
        accepted: true,
        total_score: 150,
        quality_rung: 'WEB-DL-1080p',
        source_tier: 'fshare_vip',
        matched_traits: [],
        rejection_reasons: ['Quality WEB-DL-720p not allowed by profile'],
      }),
    ).toBeNull();

    expect(
      extractDisallowedQualityRung({
        accepted: false,
        total_score: -5000,
        quality_rung: 'WEB-DL-1080p',
        source_tier: 'torrent',
        matched_traits: [],
        rejection_reasons: [
          'Blocklisted (btih:abc)',
          'Custom score -5000 below minimum 0',
        ],
      }),
    ).toBeNull();

    expect(extractDisallowedQualityRung(null)).toBeNull();
  });

  it('inserts a missing rung in canonical order while preserving metadata tokens', () => {
    const initial = [
      '@cutoff:Bluray-1080p',
      '@upgrade:1',
      '@cf:viet_sub=80',
      'WEB-DL-1080p',
      'Bluray-1080p',
    ];
    const addedLow = addQualityRungToProfileItems(initial, 'WEBDL-720p');
    expect(addedLow.changed).toBe(true);
    expect(addedLow.items).toEqual([
      '@cutoff:Bluray-1080p',
      '@upgrade:1',
      '@cf:viet_sub=80',
      'WEB-DL-720p',
      'WEB-DL-1080p',
      'BluRay-1080p',
    ]);

    const addedHigh = addQualityRungToProfileItems(addedLow.items, 'WEB-DL-2160p');
    expect(addedHigh.changed).toBe(true);
    expect(addedHigh.items).toEqual([
      '@cutoff:Bluray-1080p',
      '@upgrade:1',
      '@cf:viet_sub=80',
      'WEB-DL-720p',
      'WEB-DL-1080p',
      'BluRay-1080p',
      'WEB-DL-2160p',
    ]);

    const duplicate = addQualityRungToProfileItems(addedHigh.items, 'WEB-DL-1080p');
    expect(duplicate.changed).toBe(false);
    expect(duplicate.items).toEqual(addedHigh.items);
  });
});
