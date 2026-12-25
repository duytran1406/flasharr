import { get } from '$lib/api/client';
import type {
  DubbingHandoverContext,
  WizardCastingCharacter,
  WizardCastingRequest,
} from '$lib/api/dubbing';
import type { CreditEntryDto } from '$lib/api/generated/CreditEntryDto';
import type { DiscoveryDetailDto } from '$lib/api/generated/DiscoveryDetailDto';
import type { MediaCreditsDto } from '$lib/api/generated/MediaCreditsDto';
import {
  getEpisodeCredits,
  getMovieCredits,
  getPosterUrl,
  getSeasonCredits,
} from '$lib/services/tmdb';

export interface WizardTmdbMetadata {
  title?: string;
  original_title?: string;
  poster_url?: string;
  year?: number;
  runtime_minutes?: number;
  overview?: string;
  original_language?: string;
  genres: string[];
  origin_country: string[];
  content_rating?: string;
  keywords: string[];
}

const MAX_WIZARD_CAST = 24;

/** Normalize a character or actor name for fuzzy matching across TMDB, TVDB, and Dubarr. */
export function normalizeCastKey(raw: string | null | undefined): string {
  if (!raw) return '';
  let s = raw.trim().toLowerCase();
  while (s.endsWith(')')) {
    const idx = s.lastIndexOf('(');
    if (idx < 0) break;
    const inside = s.slice(idx + 1, -1);
    if (inside.includes('voice') || inside.includes('uncredited')) {
      s = s.slice(0, idx).trimEnd();
      continue;
    }
    break;
  }
  return s.replace(/\s+/g, ' ').trim();
}

/** Clean parenthetical `(voice)` / `(uncredited)` suffixes for display while keeping casing. */
export function cleanCharacterDisplayName(raw: string | null | undefined): string {
  if (!raw) return '';
  let s = raw.trim();
  while (s.endsWith(')')) {
    const idx = s.lastIndexOf('(');
    if (idx < 0) break;
    const inside = s.slice(idx + 1, -1).toLowerCase();
    if (inside.includes('voice') || inside.includes('uncredited')) {
      s = s.slice(0, idx).trimEnd();
      continue;
    }
    break;
  }
  return s.replace(/\s+/g, ' ').trim();
}

/** Resolve a TMDB profile path, TVDB artwork URL, or proxied URL to a safe `<img>` src. */
export function resolveCastImageUrl(
  raw: string | null | undefined,
  size: 'w185' | 'w342' = 'w185',
): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('/images/placeholder-')) return null;
  return getPosterUrl(trimmed, size);
}

/** Derive 1–2 uppercase monogram initials from a character or actor name. */
export function characterInitials(name: string | null | undefined): string {
  const cleaned = cleanCharacterDisplayName(name);
  if (!cleaned) return '?';
  const words = cleaned.split(/\s+/).filter(Boolean);
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return `${words[0][0] ?? ''}${words[words.length - 1][0] ?? ''}`.toUpperCase();
}

/** Fetch TMDB/TVDB credits best-effort for a dubbing handover context. Never throws. */
export async function fetchTmdbCreditsForContext(
  ctx: DubbingHandoverContext,
): Promise<MediaCreditsDto | null> {
  const first = ctx.items[0];
  if (!first) return null;
  const tmdbId = first.tmdb_id;
  if (typeof tmdbId !== 'number' || !Number.isFinite(tmdbId) || tmdbId <= 0) {
    return null;
  }
  const tvdbId =
    typeof first.tvdb_id === 'number' && Number.isFinite(first.tvdb_id) && first.tvdb_id > 0
      ? first.tvdb_id
      : undefined;
  if (first.media_type === 'movie' || ctx.scope === 'movie') {
    return getMovieCredits(tmdbId);
  }
  const season =
    typeof first.season_number === 'number' && Number.isFinite(first.season_number)
      ? first.season_number
      : 1;
  if (
    typeof first.season_number === 'number' &&
    typeof first.episode_number === 'number' &&
    Number.isFinite(first.episode_number)
  ) {
    return getEpisodeCredits(tmdbId, first.season_number, first.episode_number, tvdbId);
  }
  return getSeasonCredits(tmdbId, season, tvdbId);
}

/**
 * Fetch TMDB discovery detail metadata (genres, language, origin_country,
 * content_rating, keywords, overview) best-effort for 0-token genre inference.
 * Never throws.
 */
export async function fetchTmdbMetadataForContext(
  ctx: DubbingHandoverContext,
): Promise<WizardTmdbMetadata | null> {
  const first = ctx.items[0];
  if (!first) return null;
  const tmdbId = first.tmdb_id;
  if (typeof tmdbId !== 'number' || !Number.isFinite(tmdbId) || tmdbId <= 0) {
    return null;
  }
  const isMovie = first.media_type === 'movie' || ctx.scope === 'movie';
  const endpoint = isMovie
    ? `/api/discovery/movie/${Math.trunc(tmdbId)}`
    : `/api/discovery/series/${Math.trunc(tmdbId)}`;
  try {
    const dto = await get<DiscoveryDetailDto>(endpoint);
    if (!dto || typeof dto !== 'object') return null;

    const genres = Array.isArray(dto.genres)
      ? dto.genres
          .map((g) => (typeof g?.name === 'string' ? g.name.trim() : ''))
          .filter(Boolean)
      : [];
    const origin_country = Array.isArray(dto.origin_countries)
      ? dto.origin_countries
          .map((c) => (typeof c === 'string' ? c.trim() : ''))
          .filter(Boolean)
      : [];
    const keywords = Array.isArray(dto.keywords)
      ? dto.keywords
          .map((k) => (typeof k?.name === 'string' ? k.name.trim() : ''))
          .filter(Boolean)
      : [];

    let content_rating: string | undefined;
    if (isMovie && Array.isArray(dto.release_dates)) {
      const us = dto.release_dates.find(
        (r) =>
          typeof r?.country === 'string' &&
          r.country.trim().toUpperCase() === 'US' &&
          typeof r.certification === 'string' &&
          r.certification.trim().length > 0,
      );
      const anyCert = dto.release_dates.find(
        (r) => typeof r?.certification === 'string' && r.certification.trim().length > 0,
      );
      content_rating = (us?.certification ?? anyCert?.certification)?.trim() || undefined;
    } else if (!isMovie && Array.isArray(dto.content_ratings)) {
      const us = dto.content_ratings.find(
        (r) =>
          typeof r?.country === 'string' &&
          r.country.trim().toUpperCase() === 'US' &&
          typeof r.rating === 'string' &&
          r.rating.trim().length > 0,
      );
      const anyRating = dto.content_ratings.find(
        (r) => typeof r?.rating === 'string' && r.rating.trim().length > 0,
      );
      content_rating = (us?.rating ?? anyRating?.rating)?.trim() || undefined;
    }

    const original_language =
      typeof dto.original_language === 'string' && dto.original_language.trim()
        ? dto.original_language.trim()
        : undefined;
    const overview =
      typeof dto.item?.overview === 'string' && dto.item.overview.trim()
        ? dto.item.overview.trim()
        : undefined;
    const title =
      (typeof dto.item?.title === 'string' && dto.item.title.trim()) || ctx.title || undefined;
    const original_title =
      typeof dto.item?.original_title === 'string' && dto.item.original_title.trim()
        ? dto.item.original_title.trim()
        : undefined;
    const poster_url = resolveCastImageUrl(dto.item?.poster_path, 'w185') ?? undefined;
    const yearRaw =
      typeof dto.item?.release_date === 'string' ? dto.item.release_date.slice(0, 4) : '';
    const yearParsed = yearRaw ? Number.parseInt(yearRaw, 10) : Number.NaN;
    const year = Number.isFinite(yearParsed) && yearParsed > 1800 ? yearParsed : undefined;
    const rawRuntime = isMovie
      ? dto.runtime
      : Array.isArray(dto.episode_run_time)
        ? dto.episode_run_time[0]
        : null;
    const runtime_minutes =
      typeof rawRuntime === 'number' && Number.isFinite(rawRuntime) && rawRuntime > 0
        ? Math.round(rawRuntime)
        : undefined;

    return {
      title,
      original_title,
      poster_url,
      year,
      runtime_minutes,
      overview,
      original_language,
      genres,
      origin_country,
      content_rating,
      keywords,
    };
  } catch {
    return null;
  }
}

function collectCreditEntries(credits: MediaCreditsDto | null): CreditEntryDto[] {
  if (!credits) return [];
  const combined = [
    ...(Array.isArray(credits.cast) ? credits.cast : []),
    ...(Array.isArray(credits.season_aggregate_cast) ? credits.season_aggregate_cast : []),
    ...(Array.isArray(credits.guest_stars) ? credits.guest_stars : []),
  ];
  return combined.sort((a, b) => (a.order ?? 9999) - (b.order ?? 9999));
}

function entryCharacterNames(entry: CreditEntryDto): string[] {
  const out: string[] = [];
  if (entry.character) {
    for (const part of entry.character.split('/')) {
      const cleaned = cleanCharacterDisplayName(part);
      if (cleaned) out.push(cleaned);
    }
  }
  if (Array.isArray(entry.roles)) {
    for (const role of entry.roles) {
      const cleaned = cleanCharacterDisplayName(role.character);
      if (cleaned) out.push(cleaned);
    }
  }
  return [...new Set(out)];
}

function toUpstreamImageUrl(entry: CreditEntryDto): string | undefined {
  const charImg = entry.character_image?.trim();
  if (charImg) return charImg;
  const profile = entry.profile_path?.trim();
  if (!profile) return undefined;
  if (/^https?:\/\//i.test(profile)) return profile;
  const clean = profile.startsWith('/') ? profile : `/${profile}`;
  return `https://image.tmdb.org/t/p/w185${clean}`;
}

/**
 * Build Dubarr v6.1.3+ `WizardCastingRequest` `cast` and flat `cast_images`
 * (`Record<string, string>`) from Flasharr's TMDB/TVDB credits response.
 */
export function buildWizardCastingPayloadFromCredits(credits: MediaCreditsDto | null): {
  cast: NonNullable<WizardCastingRequest['cast']>;
  cast_images: Record<string, string>;
} {
  const entries = collectCreditEntries(credits);
  const cast: NonNullable<WizardCastingRequest['cast']> = [];
  const cast_images: Record<string, string> = {};
  const seenChar = new Set<string>();

  for (const entry of entries) {
    if (cast.length >= MAX_WIZARD_CAST) break;
    const names = entryCharacterNames(entry);
    const charName = names[0];
    if (!charName) continue;
    const key = normalizeCastKey(charName);
    if (!key || seenChar.has(key)) continue;
    seenChar.add(key);

    cast.push({
      name: charName,
      actor_name: entry.name || undefined,
      person_id: entry.person_id > 0 ? entry.person_id : undefined,
      gender: entry.gender === 1 ? 'female' : entry.gender === 2 ? 'male' : undefined,
      profile_path: entry.profile_path ?? undefined,
    });

    const imgUrl = toUpstreamImageUrl(entry);
    if (imgUrl && !cast_images[charName]) {
      cast_images[charName] = imgUrl;
    }
  }

  return { cast, cast_images };
}

/**
 * Overlay TMDB/TVDB character & actor portraits and actor names onto Dubarr's
 * casting characters without overwriting non-empty Dubarr fields.
 */
export function enrichCastingCharactersWithCredits(
  characters: WizardCastingCharacter[],
  credits: MediaCreditsDto | null,
): WizardCastingCharacter[] {
  const entries = collectCreditEntries(credits);
  const byChar = new Map<string, CreditEntryDto[]>();
  const byPersonName = new Map<string, CreditEntryDto>();
  const byPersonId = new Map<number, CreditEntryDto>();

  for (const entry of entries) {
    if (entry.person_id > 0 && !byPersonId.has(entry.person_id)) {
      byPersonId.set(entry.person_id, entry);
    }
    const pkey = normalizeCastKey(entry.name);
    if (pkey && !byPersonName.has(pkey)) {
      byPersonName.set(pkey, entry);
    }
    for (const cname of entryCharacterNames(entry)) {
      const ckey = normalizeCastKey(cname);
      if (!ckey) continue;
      const list = byChar.get(ckey);
      if (list) list.push(entry);
      else byChar.set(ckey, [entry]);
    }
  }

  return characters.map((char) => {
    const existingActors = [
      ...(Array.isArray(char.actor_names) ? char.actor_names : []),
      ...(Array.isArray(char.actors) ? char.actors : []),
    ]
      .filter((s): s is string => typeof s === 'string' && s.trim().length > 0)
      .map((s) => s.trim());

    const matchKeys = [
      normalizeCastKey(char.character_name),
      normalizeCastKey(char.name),
      normalizeCastKey(char.canonical_key?.replace(/_/g, ' ')),
      normalizeCastKey(char.localized_name),
    ].filter(Boolean);

    let matchedEntries: CreditEntryDto[] = [];
    for (const key of matchKeys) {
      const hit = byChar.get(key);
      if (hit?.length) {
        matchedEntries = hit;
        break;
      }
    }

    if (matchedEntries.length === 0 && Array.isArray(char.person_ids)) {
      for (const pid of char.person_ids) {
        if (typeof pid === 'number' && byPersonId.has(pid)) {
          matchedEntries = [byPersonId.get(pid)!];
          break;
        }
      }
    }

    if (matchedEntries.length === 0) {
      for (const actor of existingActors) {
        const hit = byPersonName.get(normalizeCastKey(actor));
        if (hit) {
          matchedEntries = [hit];
          break;
        }
      }
    }

    const primaryMatch = matchedEntries[0];
    const mergedActors = [...new Set([...existingActors, ...matchedEntries.map((e) => e.name)])];
    const resolvedActorImg =
      resolveCastImageUrl(char.actor_image_url, 'w185') ??
      resolveCastImageUrl(char.profile_path, 'w185') ??
      resolveCastImageUrl(primaryMatch?.profile_path, 'w185');
    const resolvedCharImg =
      resolveCastImageUrl(char.character_image_url, 'w185') ??
      resolveCastImageUrl(primaryMatch?.character_image, 'w185');
    const fallbackGender =
      char.gender ||
      (primaryMatch?.gender === 1 ? 'female' : primaryMatch?.gender === 2 ? 'male' : null);

    return {
      ...char,
      character_name: char.character_name || char.name || '',
      actor_names: mergedActors.length > 0 ? mergedActors : undefined,
      actor_image_url: resolvedActorImg,
      character_image_url: resolvedCharImg,
      gender: fallbackGender,
    };
  });
}
