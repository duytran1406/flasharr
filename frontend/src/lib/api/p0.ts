/**
 * Typed frontend API helpers for HolyArrs P0 features (ADR 0020).
 * All requests go through `$lib/api/client` so auth, CSRF, and error mapping remain unified.
 */
import { api } from './client';
import type { AlertTestResponseDto } from './generated/AlertTestResponseDto';
import type { CalendarFeedTokenDto } from './generated/CalendarFeedTokenDto';
import type { IncompleteCollectionDto } from './generated/IncompleteCollectionDto';
import type { OutsideListDto } from './generated/OutsideListDto';
import type { OutsideListSyncResponseDto } from './generated/OutsideListSyncResponseDto';
import type { ProfileScoringRulesDto } from './generated/ProfileScoringRulesDto';
import type { SearchRowVerdictEntryDto } from './generated/SearchRowVerdictEntryDto';
import type { SystemDoctorReportDto } from './generated/SystemDoctorReportDto';
import type { TrailerDto } from './generated/TrailerDto';
import type { TrashGuidePackDto } from './generated/TrashGuidePackDto';
import type { TrashSyncRequestDto } from './generated/TrashSyncRequestDto';
import type { TrashSyncResponseDto } from './generated/TrashSyncResponseDto';
import type { UpsertOutsideListRequestDto } from './generated/UpsertOutsideListRequestDto';

const trailerMemo = new Map<string, Promise<TrailerDto | null>>();

export function fetchSystemDoctor(
  options: { live?: boolean } = {},
): Promise<SystemDoctorReportDto> {
  return api.get<SystemDoctorReportDto>('/api/system/doctor', {
    query: options.live ? { live: 'true' } : undefined,
  });
}

export function sendAlertTest(instanceId: string): Promise<AlertTestResponseDto> {
  return api.post<AlertTestResponseDto>(`/api/alerts/${encodeURIComponent(instanceId)}/test`, {});
}

export function fetchTrashPresets(): Promise<TrashGuidePackDto[]> {
  return api.get<TrashGuidePackDto[]>('/api/arr/config/trash-guides/presets');
}

export function syncTrashPreset(
  profileId: number,
  body: TrashSyncRequestDto,
): Promise<TrashSyncResponseDto> {
  return api.post<TrashSyncResponseDto>(
    `/api/arr/config/quality-profiles/${profileId}/trash-sync`,
    body,
  );
}

export function fetchProfileScoringRules(profileId: number): Promise<ProfileScoringRulesDto> {
  return api.get<ProfileScoringRulesDto>(`/api/arr/config/quality-profiles/${profileId}/rules`);
}

export function saveProfileScoringRules(
  profileId: number,
  body: ProfileScoringRulesDto,
): Promise<ProfileScoringRulesDto> {
  return api.put<ProfileScoringRulesDto>(
    `/api/arr/config/quality-profiles/${profileId}/rules`,
    body,
  );
}

export function fetchSearchVerdicts(
  searchId: string,
  params: { library?: 'radarr' | 'sonarr'; profile_id?: number } = {},
): Promise<SearchRowVerdictEntryDto[]> {
  return api.get<SearchRowVerdictEntryDto[]>(
    `/api/searches/${encodeURIComponent(searchId)}/verdicts`,
    {
      query: {
        library: params.library,
        profile_id: params.profile_id,
      },
    },
  );
}

export function fetchOutsideLists(): Promise<OutsideListDto[]> {
  return api.get<OutsideListDto[]>('/api/arr/lists');
}

export function createOutsideList(body: UpsertOutsideListRequestDto): Promise<OutsideListDto> {
  return api.post<OutsideListDto>('/api/arr/lists', body);
}

export function updateOutsideList(
  id: number,
  body: UpsertOutsideListRequestDto,
): Promise<OutsideListDto> {
  return api.put<OutsideListDto>(`/api/arr/lists/${id}`, body);
}

export function deleteOutsideList(id: number): Promise<void> {
  return api.del<void>(`/api/arr/lists/${id}`);
}

export function syncOutsideListNow(id: number): Promise<OutsideListSyncResponseDto> {
  return api.post<OutsideListSyncResponseDto>(`/api/arr/lists/${id}/sync`, {});
}

export function fetchCalendarFeedToken(): Promise<CalendarFeedTokenDto> {
  return api.get<CalendarFeedTokenDto>('/api/discovery/calendar/feed-token');
}

export function fetchIncompleteCollections(): Promise<IncompleteCollectionDto[]> {
  return api.get<IncompleteCollectionDto[]>('/api/discovery/collections/incomplete');
}

export function fetchTrailer(kind: 'movie' | 'tv', id: number): Promise<TrailerDto | null> {
  if (!Number.isFinite(id) || id <= 0) return Promise.resolve(null);
  const key = `${kind}:${id}`;
  const existing = trailerMemo.get(key);
  if (existing) return existing;
  const req = api.get<TrailerDto | null>(`/api/discovery/trailer/${kind}/${id}`).catch(() => null);
  trailerMemo.set(key, req);
  return req;
}

/** Returns true when automatic hover video previews should stay suppressed. */
export function shouldSuppressHoverPreview(): boolean {
  if (typeof window === 'undefined') return true;
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return true;
  const nav = navigator as Navigator & { connection?: { saveData?: boolean } };
  return Boolean(nav.connection?.saveData);
}
