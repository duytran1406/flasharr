/**
 * Canonical TMDB `scope_key` helpers & Dubarr v7.1.0 Unified Titles API client.
 *
 * Single source of truth (SSOT) is Dubarr DB — Flasharr never stores shadow copies.
 */

import { get, patch, post, put } from '$lib/api/client';

export type CanonicalMediaKind = 'tv' | 'series' | 'season' | 'episode' | 'movie';

/**
 * Canonical cross-system TMDB `scope_key`:
 * - TV (`tv` / `series` / `season` / `episode`) -> `tmdb:tv:{tmdb_id}`
 * - Movie (`movie`) -> `tmdb:movie:{tmdb_id}`
 */
export function canonicalScopeKey(
  mediaType: CanonicalMediaKind | string | null | undefined,
  tmdbId: number | null | undefined,
): string | null {
  if (typeof tmdbId !== 'number' || !Number.isFinite(tmdbId) || tmdbId <= 0) return null;
  const id = Math.trunc(tmdbId);
  const kind = String(mediaType ?? '').trim().toLowerCase();
  if (kind === 'tv' || kind === 'series' || kind === 'season' || kind === 'episode') {
    return `tmdb:tv:${id}`;
  }
  if (kind === 'movie') {
    return `tmdb:movie:${id}`;
  }
  return null;
}

/** Parse a canonical `tmdb:tv:{id}` or `tmdb:movie:{id}` scope key. */
export function parseCanonicalScopeKey(
  scopeKey: string | null | undefined,
): { mediaType: 'tv' | 'movie'; tmdbId: number } | null {
  const match = String(scopeKey ?? '')
    .trim()
    .match(/^tmdb:(tv|movie):(\d+)$/i);
  if (!match) return null;
  const tmdbId = Number(match[2]);
  if (!Number.isFinite(tmdbId) || tmdbId <= 0) return null;
  return {
    mediaType: match[1].toLowerCase() === 'movie' ? 'movie' : 'tv',
    tmdbId,
  };
}

/** Build a deep-link from Library Detail into `/dubbing` Voices & Series Bible tab. */
export function dubbingVoicesBibleHref(params: {
  scopeKey: string;
  title?: string | null;
  from?: string | null;
}): string {
  const q = new URLSearchParams();
  q.set('section', 'voices');
  q.set('scope', params.scopeKey.trim());
  if (params.title?.trim()) q.set('title', params.title.trim());
  if (params.from?.trim() && params.from.startsWith('/') && !params.from.startsWith('//')) {
    q.set('from', params.from.trim());
  }
  return `/dubbing?${q.toString()}`;
}

export interface DubbingTitleSummary {
  scope_key: string;
  title: string;
  media_type?: string | null;
  poster_url?: string | null;
  character_count?: number;
  mapped_count?: number;
  updated_at?: string | null;
  [key: string]: unknown;
}

export interface DubbingTitlesListResponse {
  titles: DubbingTitleSummary[];
  total: number;
}

export interface DubbingTitleRosterEntry {
  character_id: string;
  name?: string;
  original_name?: string;
  localized_name?: string;
  actor_name?: string | null;
  actor_image_url?: string | null;
  role?: string | null;
  gender?: string | null;
  voice_id?: string | null;
  voice_name?: string | null;
  pitch_shift?: number | null;
  provider?: string | null;
  locked?: boolean;
  [key: string]: unknown;
}

export interface DubbingTitleBible {
  genre_preset?: string | null;
  tone_notes?: string | null;
  glossary?: Record<string, string>;
  honorific_pairs?: Record<string, string | Record<string, string>>;
  forbidden_terms?: string[];
  [key: string]: unknown;
}

export interface DubbingTitleVoiceMapping {
  voice_id?: string | null;
  voice_name?: string | null;
  pitch_shift?: number;
  provider?: string | null;
  locked?: boolean;
  [key: string]: unknown;
}

export interface DubbingUnifiedTitle {
  scope_key: string;
  title: string;
  media_type?: string | null;
  poster_url?: string | null;
  from_cache?: boolean;
  bible?: DubbingTitleBible;
  roster?: DubbingTitleRosterEntry[];
  voice_mappings?: Record<string, DubbingTitleVoiceMapping>;
  [key: string]: unknown;
}

export interface InitializeDubbingTitlePayload {
  scope_key?: string;
  tmdb_id: number;
  media_type: 'tv' | 'movie';
  title: string;
  source_lang?: string;
  target_lang?: string;
  force_refresh?: boolean;
}

export interface SaveDubbingTitlePayload {
  title?: string;
  bible?: DubbingTitleBible;
  roster?: DubbingTitleRosterEntry[];
  voice_mappings?: Record<string, DubbingTitleVoiceMapping>;
}

export function fetchDubbingTitles(
  params: { q?: string; media_type?: 'all' | 'tv' | 'movie' | string } = {},
): Promise<DubbingTitlesListResponse> {
  return get<DubbingTitlesListResponse>('/api/dubbing/titles', {
    query: {
      q: params.q?.trim() || undefined,
      media_type: params.media_type && params.media_type !== 'all' ? params.media_type : undefined,
    },
  });
}

export function fetchDubbingTitle(scopeKey: string): Promise<DubbingUnifiedTitle> {
  return get<DubbingUnifiedTitle>(`/api/dubbing/titles/${encodeURIComponent(scopeKey)}`);
}

export function initializeDubbingTitle(
  payload: InitializeDubbingTitlePayload,
): Promise<DubbingUnifiedTitle> {
  return post<DubbingUnifiedTitle>('/api/dubbing/titles/initialize', payload);
}

export interface TitleSubtitleArchiveItem {
  id: number;
  scope_key: string;
  file_path: string;
  sha256?: string;
  lang: string;
  origin: 'local_sidecar' | 'flasharr' | 'dub_generated' | 'sub_generated' | string;
  job_id?: string | null;
  episode_key?: string;
  cue_count?: number;
  mined_into_bible?: boolean | number;
  approved_by_user?: boolean | number;
  created_at?: string | null;
  updated_at?: string | null;
  [key: string]: unknown;
}

export interface TitleSubtitleArchiveResponse {
  scope_key: string;
  subtitles: TitleSubtitleArchiveItem[];
  total: number;
}

export interface TitleEvolveRequest {
  use_flasharr?: boolean;
  force_rescan?: boolean;
  max_episodes?: number;
  include_approved_generated?: boolean;
}

export interface TitleEvolveDiff {
  characters_added?: number;
  glossary_added?: number;
  honorifics_added?: number;
  forbidden_added?: number;
  locked_preserved?: number;
  [key: string]: unknown;
}

export interface TitleEvolveResult {
  evolved?: boolean;
  mined_count?: number;
  skipped_count?: number;
  cooldown_active?: boolean;
  cooldown_remaining_s?: number;
  source?: string | null;
  diff?: TitleEvolveDiff;
  [key: string]: unknown;
}

export interface TitleSubtitleApproveRequest {
  approved: boolean;
  evolve_now?: boolean;
}

export interface TitleSubtitleApproveResponse {
  ok: boolean;
  scope_key: string;
  entry_id: number;
  approved_by_user: boolean;
  evolve_result?: TitleEvolveResult | null;
}

export function evolveDubbingTitle(
  scopeKey: string,
  body: TitleEvolveRequest = {},
): Promise<TitleEvolveResult> {
  return post<TitleEvolveResult>(
    `/api/dubbing/titles/${encodeURIComponent(scopeKey)}/evolve`,
    body,
  );
}

export function fetchDubbingTitleSubtitles(
  scopeKey: string,
  query: { lang?: string; origin?: string } = {},
): Promise<TitleSubtitleArchiveResponse> {
  return get<TitleSubtitleArchiveResponse>(
    `/api/dubbing/titles/${encodeURIComponent(scopeKey)}/subtitles`,
    {
      query: {
        lang: query.lang?.trim() || undefined,
        origin: query.origin?.trim() || undefined,
      },
    },
  );
}

export function approveDubbingTitleSubtitle(
  scopeKey: string,
  entryId: number,
  body: TitleSubtitleApproveRequest,
): Promise<TitleSubtitleApproveResponse> {
  return patch<TitleSubtitleApproveResponse>(
    `/api/dubbing/titles/${encodeURIComponent(scopeKey)}/subtitles/${entryId}/approve`,
    body,
  );
}

export function saveDubbingTitle(
  scopeKey: string,
  payload: SaveDubbingTitlePayload,
): Promise<DubbingUnifiedTitle> {
  return put<DubbingUnifiedTitle>(`/api/dubbing/titles/${encodeURIComponent(scopeKey)}`, payload);
}
