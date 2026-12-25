import { describe, expect, it, vi } from 'vitest';
import * as apiClient from '$lib/api/client';
import type { MediaCreditsDto } from '$lib/api/generated/MediaCreditsDto';
import type { DubbingHandoverContext, WizardCastingCharacter } from '$lib/api/dubbing';
import * as tmdb from '$lib/services/tmdb';
import {
  buildWizardCastingPayloadFromCredits,
  characterInitials,
  cleanCharacterDisplayName,
  enrichCastingCharactersWithCredits,
  fetchTmdbCreditsForContext,
  fetchTmdbMetadataForContext,
  normalizeCastKey,
  resolveCastImageUrl,
} from './dubbingCastHelpers';

const sampleCredits: MediaCreditsDto = {
  tmdb_id: 12225,
  season_number: 3,
  episode_number: 1,
  source: 'TMDB',
  cast: [
    {
      person_id: 101,
      name: 'Richard Ridings',
      character: 'Daddy Pig (voice)',
      roles: [{ character: 'Daddy Pig (voice)', episode_count: 20 }],
      order: 0,
      episode_count: 20,
      known_for_department: 'Acting',
      credit_group: 'cast',
      source: 'TMDB',
      profile_path: '/richard.jpg',
      character_image: 'https://artworks.thetvdb.com/banners/char/daddy.jpg',
      gender: 2,
    },
    {
      person_id: 102,
      name: 'Morwenna Banks',
      character: 'Mummy Pig / Madame Gazelle',
      roles: [
        { character: 'Mummy Pig', episode_count: 20 },
        { character: 'Madame Gazelle', episode_count: 8 },
      ],
      order: 1,
      episode_count: 20,
      known_for_department: 'Acting',
      credit_group: 'cast',
      source: 'TMDB',
      profile_path: 'https://image.tmdb.org/t/p/original/morwenna.jpg',
      character_image: null,
      gender: 1,
    },
  ],
  guest_stars: [],
  season_aggregate_cast: [],
};

describe('dubbingCastHelpers', () => {
  it('normalizes names and strips voice/uncredited suffixes', () => {
    expect(normalizeCastKey('Daddy Pig (voice)')).toBe('daddy pig');
    expect(normalizeCastKey('  Tanjiro Kamado (uncredited) ')).toBe('tanjiro kamado');
    expect(cleanCharacterDisplayName('Peppa Pig (voice)')).toBe('Peppa Pig');
    expect(characterInitials('Daddy Pig (voice)')).toBe('DP');
    expect(characterInitials('Narrator')).toBe('NA');
  });

  it('resolves TMDB paths via image proxy and preserves TVDB artwork URLs', () => {
    expect(resolveCastImageUrl('/richard.jpg', 'w185')).toBe('/api/images/w185/richard.jpg');
    expect(resolveCastImageUrl('https://image.tmdb.org/t/p/original/morwenna.jpg', 'w185')).toBe(
      '/api/images/w185/morwenna.jpg',
    );
    expect(
      resolveCastImageUrl('https://artworks.thetvdb.com/banners/char/daddy.jpg', 'w185'),
    ).toBe('https://artworks.thetvdb.com/banners/char/daddy.jpg');
    expect(resolveCastImageUrl('/images/placeholder-poster.svg')).toBeNull();
    expect(resolveCastImageUrl(null)).toBeNull();
  });

  it('builds flat string cast_images matching Dubarr WizardCastingRequest OpenAPI', () => {
    const payload = buildWizardCastingPayloadFromCredits(sampleCredits);
    expect(payload.cast).toHaveLength(2);
    expect(payload.cast[0]).toEqual({
      name: 'Daddy Pig',
      actor_name: 'Richard Ridings',
      person_id: 101,
      gender: 'male',
      profile_path: '/richard.jpg',
    });
    expect(payload.cast_images['Daddy Pig']).toBe(
      'https://artworks.thetvdb.com/banners/char/daddy.jpg',
    );
    expect(payload.cast_images['Mummy Pig']).toBe('https://image.tmdb.org/t/p/original/morwenna.jpg');
    for (const v of Object.values(payload.cast_images)) {
      expect(typeof v).toBe('string');
    }
  });

  it('overlays TMDB/TVDB portraits and actor names onto cached Dubarr bible characters', () => {
    const cached: WizardCastingCharacter[] = [
      {
        character_id: 'chr_1',
        character_name: 'Daddy Pig',
        name: 'Daddy Pig',
        localized_name: 'Heo Bo',
        actors: [],
        actor_image_url: null,
        character_image_url: null,
      },
      {
        character_id: 'chr_2',
        character_name: 'Madame Gazelle',
        name: 'Madame Gazelle',
        actor_image_url: null,
        character_image_url: null,
      },
    ];

    const enriched = enrichCastingCharactersWithCredits(cached, sampleCredits);
    expect(enriched[0].actor_names).toEqual(['Richard Ridings']);
    expect(enriched[0].actor_image_url).toBe('/api/images/w185/richard.jpg');
    expect(enriched[0].character_image_url).toBe(
      'https://artworks.thetvdb.com/banners/char/daddy.jpg',
    );
    expect(enriched[0].gender).toBe('male');

    expect(enriched[1].actor_names).toEqual(['Morwenna Banks']);
    expect(enriched[1].actor_image_url).toBe('/api/images/w185/morwenna.jpg');
    expect(enriched[1].gender).toBe('female');
  });

  it('dispatches episode, season, and movie credit calls cleanly', async () => {
    const movieSpy = vi.spyOn(tmdb, 'getMovieCredits').mockResolvedValue(sampleCredits);
    const epSpy = vi.spyOn(tmdb, 'getEpisodeCredits').mockResolvedValue(sampleCredits);
    const seasonSpy = vi.spyOn(tmdb, 'getSeasonCredits').mockResolvedValue(sampleCredits);

    const baseCtx: DubbingHandoverContext = {
      scope: 'episode',
      scope_ref: 'ep:1',
      title: 'Peppa Pig',
      items: [
        {
          library_file_id: 1,
          tmdb_id: 12225,
          tvdb_id: 78804,
          season_number: 3,
          episode_number: 1,
          canonical_path: '/data/media/tv/Peppa.mkv',
          label: 'S03E01',
          media_type: 'episode',
          audio_tracks: [],
          subtitle_tracks: [],
        },
      ],
    };

    await fetchTmdbCreditsForContext(baseCtx);
    expect(epSpy).toHaveBeenCalledWith(12225, 3, 1, 78804);

    await fetchTmdbCreditsForContext({
      ...baseCtx,
      scope: 'season',
      items: [{ ...baseCtx.items[0], episode_number: undefined }],
    });
    expect(seasonSpy).toHaveBeenCalledWith(12225, 3, 78804);

    await fetchTmdbCreditsForContext({
      ...baseCtx,
      scope: 'movie',
      items: [{ ...baseCtx.items[0], media_type: 'movie', tmdb_id: 550 }],
    });
    expect(movieSpy).toHaveBeenCalledWith(550);
  });

  it('extracts TMDB metadata for TV series and movies for 0-token infer-genre', async () => {
    const getSpy = vi
      .spyOn(apiClient, 'get')
      .mockResolvedValueOnce({
        item: { title: 'Renegade Immortal', overview: 'A mortal cultivates immortality.' },
        original_language: 'zh',
        genres: [{ id: 16, name: 'Animation' }, { id: 14, name: 'Fantasy' }],
        origin_countries: ['CN'],
        content_ratings: [
          { country: 'CN', rating: '12+' },
          { country: 'US', rating: 'TV-14' },
        ],
        keywords: [{ id: 1, name: 'xianxia' }, { id: 2, name: 'cultivation' }],
      })
      .mockResolvedValueOnce({
        item: { title: 'Sample Movie', overview: 'A heist thriller.' },
        original_language: 'en',
        genres: [{ id: 80, name: 'Crime' }],
        origin_countries: ['US'],
        release_dates: [
          { country: 'GB', certification: '15' },
          { country: 'US', certification: 'R' },
        ],
        keywords: [{ id: 3, name: 'heist' }],
      });

    const tvMeta = await fetchTmdbMetadataForContext({
      scope: 'season',
      scope_ref: 'tv:1:s01',
      title: 'Renegade Immortal',
      items: [
        {
          library_file_id: 1,
          tmdb_id: 230001,
          canonical_path: '/data/media/tv/Show/S01E01.mkv',
          label: 'S01E01',
          media_type: 'episode',
          audio_tracks: [],
          subtitle_tracks: [],
        },
      ],
    });
    expect(getSpy).toHaveBeenNthCalledWith(1, '/api/discovery/series/230001');
    expect(tvMeta).toEqual({
      title: 'Renegade Immortal',
      overview: 'A mortal cultivates immortality.',
      original_language: 'zh',
      genres: ['Animation', 'Fantasy'],
      origin_country: ['CN'],
      content_rating: 'TV-14',
      keywords: ['xianxia', 'cultivation'],
    });

    const movieMeta = await fetchTmdbMetadataForContext({
      scope: 'movie',
      scope_ref: 'movie:1',
      title: 'Sample Movie',
      items: [
        {
          library_file_id: 2,
          tmdb_id: 550,
          canonical_path: '/data/media/movies/Sample.mkv',
          label: 'Sample Movie',
          media_type: 'movie',
          audio_tracks: [],
          subtitle_tracks: [],
        },
      ],
    });
    expect(getSpy).toHaveBeenNthCalledWith(2, '/api/discovery/movie/550');
    expect(movieMeta).toEqual({
      title: 'Sample Movie',
      overview: 'A heist thriller.',
      original_language: 'en',
      genres: ['Crime'],
      origin_country: ['US'],
      content_rating: 'R',
      keywords: ['heist'],
    });
  });
});
