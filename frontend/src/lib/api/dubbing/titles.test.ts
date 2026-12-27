import { describe, expect, it } from 'vitest';
import {
  canonicalScopeKey,
  dubbingVoicesBibleHref,
  parseCanonicalScopeKey,
} from './titles';

describe('canonical TMDB scope_key helpers', () => {
  it('maps tv/series/season/episode to tmdb:tv:{id} and movie to tmdb:movie:{id}', () => {
    expect(canonicalScopeKey('tv', 9001)).toBe('tmdb:tv:9001');
    expect(canonicalScopeKey('series', 9001)).toBe('tmdb:tv:9001');
    expect(canonicalScopeKey('season', 9001)).toBe('tmdb:tv:9001');
    expect(canonicalScopeKey('episode', 9001)).toBe('tmdb:tv:9001');
    expect(canonicalScopeKey('movie', 603)).toBe('tmdb:movie:603');
    expect(canonicalScopeKey('movie', 0)).toBeNull();
    expect(canonicalScopeKey('movie', null)).toBeNull();
    expect(canonicalScopeKey('collection', 42)).toBeNull();
  });

  it('parses valid canonical scope keys', () => {
    expect(parseCanonicalScopeKey('tmdb:tv:9001')).toEqual({ mediaType: 'tv', tmdbId: 9001 });
    expect(parseCanonicalScopeKey('tmdb:movie:603')).toEqual({ mediaType: 'movie', tmdbId: 603 });
    expect(parseCanonicalScopeKey('tmdb:collection:12')).toBeNull();
    expect(parseCanonicalScopeKey('invalid')).toBeNull();
  });

  it('builds safe deep-links to /dubbing Voices & Series Bible tab', () => {
    const href = dubbingVoicesBibleHref({
      scopeKey: 'tmdb:tv:9001',
      title: 'Starlight Academy',
      from: '/library/series/42',
    });
    expect(href).toBe(
      '/dubbing?section=voices&scope=tmdb%3Atv%3A9001&title=Starlight+Academy&from=%2Flibrary%2Fseries%2F42',
    );
    // Rejects open-redirect style `from`
    const safeHref = dubbingVoicesBibleHref({
      scopeKey: 'tmdb:movie:603',
      from: 'https://evil.example',
    });
    expect(safeHref).toBe('/dubbing?section=voices&scope=tmdb%3Amovie%3A603');
  });
});
