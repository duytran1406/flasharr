import { describe, expect, it } from 'vitest';
import type { DubbingRosterEntry } from '$lib/api/dubbing';
import type { MediaCreditsDto } from '$lib/api/generated/MediaCreditsDto';
import {
  actorInitials,
  buildCastCatalog,
  buildReviewNotices,
  formatSingingLockText,
  hasSingingSymbol,
  isCueSingingLocked,
  matchSpeakerToCast,
  stripSingingSymbols,
} from './dubbingReviewHelpers';
import cueReviewSrc from './DubbingCueReviewModal.svelte?raw';

describe('dubbingReviewHelpers', () => {
  const credits: MediaCreditsDto = {
    tmdb_id: 550,
    season_number: null,
    episode_number: null,
    source: 'tmdb',
    cast: [
      {
        profile_path: null,
        character_image: null,
        gender: null,
        person_id: 287,
        name: 'Brad Pitt',
        character: 'Tyler Durden',
        roles: [],
        order: 1,
        episode_count: null,
        known_for_department: 'Acting',
        credit_group: 'cast',
        source: 'tmdb',
      },
      {
        profile_path: null,
        character_image: null,
        gender: null,
        person_id: 819,
        name: 'Edward Norton',
        character: 'The Narrator',
        roles: [],
        order: 0,
        episode_count: null,
        known_for_department: 'Acting',
        credit_group: 'cast',
        source: 'tmdb',
      },
    ],
    guest_stars: [
      {
        profile_path: null,
        character_image: null,
        gender: null,
        person_id: 1283,
        name: 'Helena Bonham Carter',
        character: 'Marla Singer',
        roles: [],
        order: 0,
        episode_count: null,
        known_for_department: 'Acting',
        credit_group: 'guest_star',
        source: 'tmdb',
      },
    ],
    season_aggregate_cast: [],
  };

  const roster: DubbingRosterEntry[] = [
    {
      character_id: 'dubarr_tyler',
      character_name: 'Tyler Durden',
      person_ids: [287],
      actor_names: ['Brad Pitt'],
      appearance_verified: false,
    },
    {
      character_id: 'dubarr_bob',
      character_name: 'Robert Paulson',
      person_ids: [7499],
      actor_names: ['Meat Loaf'],
      appearance_verified: false,
    },
  ];

  it('merges TMDB credits with Dubarr roster, preserving Dubarr character_id and billing order', () => {
    const catalog = buildCastCatalog(credits, roster);
    expect(catalog.map((c) => c.characterName)).toEqual([
      'The Narrator',
      'Tyler Durden',
      'Marla Singer',
      'Robert Paulson',
    ]);
    // Preserves Dubarr ID when person_id matches.
    expect(catalog[1].characterId).toBe('dubarr_tyler');
    expect(catalog[1].actorName).toBe('Brad Pitt');
    // Appends unmatched roster entries at the end.
    expect(catalog[3].characterId).toBe('dubarr_bob');
    expect(catalog[3].source).toBe('roster');
  });

  it('matches speaker hints against cast catalog and ignores placeholders', () => {
    const catalog = buildCastCatalog(credits, roster);
    expect(
      matchSpeakerToCast({ speaker_id: 'SPEAKER_00' }, { character: 'Unknown' }, catalog),
    ).toBeNull();
    expect(
      matchSpeakerToCast({ speaker_id: 'SPEAKER_00' }, { character: 'Tyler Durden' }, catalog)
        ?.actorName,
    ).toBe('Brad Pitt');
    expect(
      matchSpeakerToCast({ speaker_id: 'SPEAKER_01', character_id: 'dubarr_bob' }, null, catalog)
        ?.characterName,
    ).toBe('Robert Paulson');
  });

  it('translates raw diarization hold message into plain actionable English without duplication', () => {
    const notices = buildReviewNotices({
      recheckHoldMessage:
        "Held for auto recheck before paid TTS: Diarization status is 'needs_review' (must be 'ok').",
      subtitleTimeoutWarning: '',
      isNonPreferredSubLang: false,
      actualSubLang: 'en',
    });

    expect(notices).toHaveLength(1);
    expect(notices[0].title).toBe('Voice separation needs a quick check');
    expect(notices[0].summary).not.toMatch(/Held for recheck: Held for auto recheck/i);
    expect(notices[0].action).toContain('Original clips');
    expect(notices[0].technicalDetail).toContain('needs_review');
  });

  it('returns concise notices for 503 subtitle timeout and non-VI/EN subtitle fallback', () => {
    const notices = buildReviewNotices({
      recheckHoldMessage: '',
      subtitleTimeoutWarning: 'OpenSubtitles timed out',
      isNonPreferredSubLang: true,
      actualSubLang: 'de',
    });
    expect(notices.map((n) => n.id)).toEqual(['subtitle-timeout', 'non-preferred-sub']);
    expect(notices[1].title).toBe('Using DE subtitles');
  });

  it('computes uppercase initials cleanly', () => {
    expect(actorInitials('Brad Pitt')).toBe('BP');
    expect(actorInitials('Helena Bonham Carter')).toBe('HC');
    expect(actorInitials('Zendaya')).toBe('ZE');
    expect(actorInitials('')).toBe('?');
  });

  it('enforces 3-layer Singing Lock helpers (keep_original, musical symbols, SINGING)', () => {
    expect(hasSingingSymbol('La la la')).toBe(false);
    expect(hasSingingSymbol('♩ Intro')).toBe(true);
    expect(hasSingingSymbol('♪ Verse')).toBe(true);
    expect(hasSingingSymbol('♫ Chorus')).toBe(true);
    expect(hasSingingSymbol('♬ Outro')).toBe(true);

    expect(isCueSingingLocked({ playbackPolicy: 'keep_original' })).toBe(true);
    expect(isCueSingingLocked({ characterName: 'SINGING' })).toBe(true);
    expect(isCueSingingLocked({ text: '♪ Happy birthday ♪' })).toBe(true);
    expect(
      isCueSingingLocked({ playbackPolicy: 'dub', characterName: 'Bandit', text: 'Hello' }),
    ).toBe(false);

    expect(formatSingingLockText('La la la')).toBe('♪ La la la ♪');
    expect(formatSingingLockText('♪ La la la ♪')).toBe('♪ La la la ♪');
    expect(formatSingingLockText('   ')).toBe('♪ Singing ♪');
    expect(stripSingingSymbols('♪ La ♫ la ♬')).toBe('La la');

    expect(cueReviewSrc).toContain('♪ Keep Original (0 cr)');
    expect(cueReviewSrc).toContain('♪ Lock Song');
    expect(cueReviewSrc).toContain('Unlock Dub');
    expect(cueReviewSrc).toContain('Save ($0)');
    expect(cueReviewSrc).toContain('disabled={locked || isBusy}');
    expect(cueReviewSrc).not.toContain('<select');
  });
});
