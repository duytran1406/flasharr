import type { DubbingRosterEntry } from '$lib/api/dubbing';
import type { CreditEntryDto } from '$lib/api/generated/CreditEntryDto';
import type { MediaCreditsDto } from '$lib/api/generated/MediaCreditsDto';

export interface CastCharacterOption {
  characterId: string;
  characterName: string;
  actorName: string | null;
  personId: number | null;
  billingOrder: number;
  isGuest: boolean;
  episodeCount: number | null;
  source: 'tmdb' | 'roster';
}

export interface ReviewNotice {
  id: string;
  severity: 'warning' | 'info';
  title: string;
  summary: string;
  action: string;
  technicalDetail?: string;
}

function norm(value: string | null | undefined): string {
  return (value ?? '').trim().toLowerCase().replace(/\s+/g, ' ');
}

function isPlaceholderHint(value: string | null | undefined): boolean {
  const n = norm(value);
  return !n || n === 'unknown' || n === 'unassigned' || /^speaker_\d+$/i.test(n);
}

function slugId(value: string, fallback: string): string {
  const clean = value
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '');
  return clean || fallback;
}

function creditCharacterName(entry: CreditEntryDto): string | null {
  if (entry.character?.trim()) return entry.character.trim();
  const firstRole = entry.roles.find((r) => r.character?.trim());
  return firstRole?.character?.trim() ?? null;
}

/**
 * Builds a single deduplicated list of Character ↔ Actor options from TMDB credits
 * and Dubarr's synced roster. When a TMDB entry matches a Dubarr roster entry, the
 * Dubarr `character_id` is preserved so cue/cluster overrides stay aligned.
 */
export function buildCastCatalog(
  credits: MediaCreditsDto | null | undefined,
  roster: DubbingRosterEntry[] = [],
): CastCharacterOption[] {
  const rosterByPerson = new Map<number, DubbingRosterEntry>();
  const rosterByChar = new Map<string, DubbingRosterEntry>();
  const usedRosterIds = new Set<string>();

  for (const r of roster) {
    if (!r?.character_id?.trim()) continue;
    for (const pid of r.person_ids ?? []) {
      if (Number.isFinite(pid) && pid > 0 && !rosterByPerson.has(pid)) {
        rosterByPerson.set(pid, r);
      }
    }
    const cname = norm(r.character_name);
    if (cname && !rosterByChar.has(cname)) {
      rosterByChar.set(cname, r);
    }
  }

  const out: CastCharacterOption[] = [];
  const seenKeys = new Set<string>();

  function pushTmdbEntry(entry: CreditEntryDto, isGuest: boolean, idx: number) {
    const rawChar = creditCharacterName(entry);
    const characterName = rawChar || entry.name?.trim();
    if (!characterName) return;

    const matchedRoster =
      rosterByPerson.get(entry.person_id) ?? rosterByChar.get(norm(characterName)) ?? null;
    if (matchedRoster) {
      usedRosterIds.add(matchedRoster.character_id);
    }

    const dedupeKey =
      entry.person_id > 0 ? `p:${entry.person_id}:${norm(characterName)}` : `c:${norm(characterName)}`;
    if (seenKeys.has(dedupeKey)) return;
    seenKeys.add(dedupeKey);

    const charId =
      matchedRoster?.character_id?.trim() ||
      (entry.person_id > 0
        ? `tmdb_${entry.person_id}_${slugId(characterName, String(idx))}`
        : slugId(characterName, `role_${idx}`));

    const orderBase = isGuest ? 1000 : 0;
    const billingOrder = orderBase + (entry.order != null ? entry.order : idx + 200);

    out.push({
      characterId: charId,
      characterName: matchedRoster?.character_name?.trim() || characterName,
      actorName: entry.name?.trim() || matchedRoster?.actor_names?.[0]?.trim() || null,
      personId: entry.person_id > 0 ? entry.person_id : null,
      billingOrder,
      isGuest,
      episodeCount: entry.episode_count ?? entry.roles[0]?.episode_count ?? null,
      source: 'tmdb',
    });
  }

  if (credits) {
    const mainList = credits.cast ?? [];
    mainList.forEach((entry, idx) => pushTmdbEntry(entry, false, idx));
    const aggList = credits.season_aggregate_cast ?? [];
    aggList.forEach((entry, idx) => pushTmdbEntry(entry, false, idx + mainList.length));
    const guestList = credits.guest_stars ?? [];
    guestList.forEach((entry, idx) => pushTmdbEntry(entry, true, idx));
  }

  // Append any Dubarr roster entries that were not already represented by TMDB credits.
  roster.forEach((r, idx) => {
    const charId = r?.character_id?.trim();
    const charName = r?.character_name?.trim();
    if (!charId || !charName || usedRosterIds.has(charId)) return;
    const key = `c:${norm(charName)}`;
    if (seenKeys.has(key)) return;
    seenKeys.add(key);

    out.push({
      characterId: charId,
      characterName: charName,
      actorName: r.actor_names?.[0]?.trim() || null,
      personId: r.person_ids?.[0] ?? null,
      billingOrder: 2000 + idx,
      isGuest: false,
      episodeCount: null,
      source: 'roster',
    });
  });

  return out.sort((a, b) => a.billingOrder - b.billingOrder);
}

/**
 * Matches a detected speaker cluster's existing casting / hint fields against the cast catalog.
 */
export function matchSpeakerToCast(
  speaker: Record<string, unknown>,
  rawCast: unknown,
  catalog: CastCharacterOption[],
): CastCharacterOption | null {
  if (catalog.length === 0) return null;

  const castObj = rawCast && typeof rawCast === 'object' ? (rawCast as Record<string, unknown>) : null;
  const candidateIds = [
    castObj?.character_id,
    speaker.character_id,
  ].filter((v): v is string => typeof v === 'string' && !isPlaceholderHint(v));

  for (const id of candidateIds) {
    const hit = catalog.find((c) => c.characterId === id.trim());
    if (hit) return hit;
  }

  const candidateNames = [
    castObj?.character_name,
    castObj?.character,
    speaker.character_name,
    speaker.character,
  ].filter((v): v is string => typeof v === 'string' && !isPlaceholderHint(v));

  for (const raw of candidateNames) {
    const target = norm(raw);
    const exact = catalog.find((c) => norm(c.characterName) === target || norm(c.actorName) === target);
    if (exact) return exact;
    const partial = catalog.find(
      (c) => norm(c.characterName).includes(target) || target.includes(norm(c.characterName)),
    );
    if (partial) return partial;
  }

  return null;
}

/**
 * Translates raw Dubarr pre-flight warnings into plain-English, actionable notices
 * without duplicated technical prefixes.
 */
export function buildReviewNotices(input: {
  recheckHoldMessage: string;
  subtitleTimeoutWarning: string;
  isNonPreferredSubLang: boolean;
  actualSubLang: string | null;
}): ReviewNotice[] {
  const notices: ReviewNotice[] = [];
  const hold = input.recheckHoldMessage.trim();

  if (hold) {
    const isDiarizationHold =
      /diarization/i.test(hold) || /needs_review/i.test(hold) || /must be ['"]?ok['"]?/i.test(hold);
    if (isDiarizationHold) {
      notices.push({
        id: 'diarization-recheck',
        severity: 'warning',
        title: 'Voice separation needs a quick check',
        summary:
          'Dubarr paused before paid voice generation because some dialogue lines may have overlapping or uncertain speakers.',
        action:
          'Play the Original clips in Voice Casting, adjust voices or characters if needed, then confirm on the final step to start dubbing.',
        technicalDetail: hold,
      });
    } else {
      const cleaned = hold.replace(/^held for auto recheck[^:]*:\s*/i, '').trim() || hold;
      notices.push({
        id: 'recheck-hold',
        severity: 'warning',
        title: 'Quick review required before starting',
        summary: cleaned,
        action: 'Check the casting and confirm on the final step to start dubbing.',
        technicalDetail: hold,
      });
    }
  }

  if (input.subtitleTimeoutWarning.trim()) {
    notices.push({
      id: 'subtitle-timeout',
      severity: 'warning',
      title: 'Subtitle provider timed out',
      summary: 'External subtitle search did not respond in time, so Whisper ASR was enabled as a fallback.',
      action: 'You can proceed normally with Whisper speech recognition, or cancel and retry later if you prefer downloaded subtitles.',
      technicalDetail: input.subtitleTimeoutWarning.trim(),
    });
  }

  if (input.isNonPreferredSubLang && input.actualSubLang?.trim()) {
    const lang = input.actualSubLang.trim().toUpperCase();
    notices.push({
      id: 'non-preferred-sub',
      severity: 'info',
      title: `Using ${lang} subtitles`,
      summary: `No Vietnamese or English subtitle track was selected for this run, so Dubarr fell back to ${lang}.`,
      action: 'Continue if the translation looks right, or cancel and restart if a VI/EN track is available.',
      technicalDetail: `source_lang=${input.actualSubLang.trim()}`,
    });
  }

  return notices;
}

/** Up to 2 uppercase initials for an actor/character avatar badge. */
export function actorInitials(name: string | null | undefined): string {
  const clean = (name ?? '').trim();
  if (!clean) return '?';
  const parts = clean.split(/\s+/).filter(Boolean);
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return `${parts[0][0] ?? ''}${parts[parts.length - 1][0] ?? ''}`.toUpperCase();
}

/** Matches any musical note symbol used by Dubarr v6.1.3 3-Layer Singing Lock. */
export const SINGING_SYMBOL_RE = /[♩♪♫♬]/;

/** Returns `true` when `text` contains any musical note symbol (`♩ ♪ ♫ ♬`). */
export function hasSingingSymbol(text: string | null | undefined): boolean {
  return typeof text === 'string' && SINGING_SYMBOL_RE.test(text);
}

/**
 * 3-Layer Singing Lock check (Dubarr v6.1.3):
 * Locked when ANY layer matches:
 * 1. `playback_policy === 'keep_original'`
 * 2. Translated text contains `[♩♪♫♬]`
 * 3. `character_name === 'SINGING'`
 */
export function isCueSingingLocked(input: {
  playbackPolicy?: string | null;
  characterName?: string | null;
  text?: string | null;
}): boolean {
  if ((input.playbackPolicy ?? '').trim().toLowerCase() === 'keep_original') return true;
  if ((input.characterName ?? '').trim().toUpperCase() === 'SINGING') return true;
  return hasSingingSymbol(input.text);
}

/** Strips `[♩♪♫♬]` musical note markers and normalizes surrounding whitespace. */
export function stripSingingSymbols(text: string | null | undefined): string {
  if (typeof text !== 'string') return '';
  return text.replace(/[♩♪♫♬]+/g, ' ').replace(/\s+/g, ' ').trim();
}

/** Wraps clean cue text in `♪ ... ♪` without duplicating existing musical symbols. */
export function formatSingingLockText(text: string | null | undefined): string {
  const clean = stripSingingSymbols(text);
  return clean ? `♪ ${clean} ♪` : '♪ Singing ♪';
}
