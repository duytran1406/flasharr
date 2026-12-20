/**
 * Per-title library controller shared by every panel on `/movie/[id]` and
 * `/tv/[id]` (desktop sidebar + compact mobile panels + hero + episode list).
 *
 * It loads the title's live library state once per title id, deduplicates
 * option requests, and runs every Radarr / Sonarr-style mutation against the
 * existing `library_write.rs` routes. Zero timers, zero polling.
 */

import { api } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { BulkResultDto } from '$lib/api/generated/BulkResultDto';
import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';
import type { DeleteResultDto } from '$lib/api/generated/DeleteResultDto';
import type { ImportedFileDto } from '$lib/api/generated/ImportedFileDto';
import type { InstanceActionResultDto } from '$lib/api/generated/InstanceActionResultDto';
import type { LibraryFileDto } from '$lib/api/generated/LibraryFileDto';
import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
import type { MonitorRequest } from '$lib/api/generated/MonitorRequest';
import type { MovieDetailDto } from '$lib/api/generated/MovieDetailDto';
import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
import type { SearchRequest } from '$lib/api/generated/SearchRequest';
import type { SeasonSummaryDto } from '$lib/api/generated/SeasonSummaryDto';
import type { SeriesDetailDto } from '$lib/api/generated/SeriesDetailDto';
import type { TagDto } from '$lib/api/generated/TagDto';
import type { TitleBlocklistItemDto } from '$lib/api/generated/TitleBlocklistItemDto';
import type { TitleHistoryItemDto } from '$lib/api/generated/TitleHistoryItemDto';
import type { TitleWantedItemDto } from '$lib/api/generated/TitleWantedItemDto';
import { toasts } from '$lib/stores/toasts';
import {
  arrLibraryFor,
  buildEditTitleRequest,
  buildRemoveQuery,
  buildTitleImportRequest,
  episodeKey,
  invalidateLibraryOptions,
  loadLibraryOptions,
  matchQualityProfile,
  matchRootFolder,
  normalizeMinimumAvailability,
  type EditTitleChoices,
  type LibraryTitleKind,
  type MovieMinimumAvailability,
} from './libraryCrud';

const RUNG_SHORT_NAMES: Record<string, string> = {
  'remux-2160p': '4K Remux',
  'bluray-2160p': '4K Blu-ray',
  'webdl-2160p': '4K WEB-DL',
  'web-dl-2160p': '4K WEB-DL',
  'webrip-2160p': '4K WEBRip',
  'hdtv-2160p': '4K HDTV',
  'remux-1080p': '1080p Remux',
  'bluray-1080p': '1080p Blu-ray',
  'webdl-1080p': '1080p WEB-DL',
  'web-dl-1080p': '1080p WEB-DL',
  'webrip-1080p': '1080p WEBRip',
  'hdtv-1080p': '1080p HDTV',
  'bluray-720p': '720p Blu-ray',
  'webdl-720p': '720p WEB-DL',
  'web-dl-720p': '720p WEB-DL',
  'webrip-720p': '720p WEBRip',
  'hdtv-720p': '720p HDTV',
};

function shortRungLabel(raw: string): string {
  const trimmed = raw.trim();
  return (
    RUNG_SHORT_NAMES[trimmed.toLowerCase()] ??
    trimmed.replace(/\bWEBDL\b/gi, 'WEB-DL').replace(/\bBluray\b/gi, 'Blu-ray')
  );
}

/** Plain-English 1-line summary of what a Quality Profile allows automatically. */
export function describeQualityProfile(profile: QualityProfileDto | null | undefined): string {
  if (!profile) {
    return 'Uses your active quality and custom-format rules.';
  }
  const items = profile.items.filter((i) => i.trim().length > 0);
  if (items.length === 0) {
    return `Profile "${profile.name}" scores releases against your format rules.`;
  }
  const preview = items.slice(0, 3).map(shortRungLabel);
  const rest = items.length - preview.length;
  return rest > 0 ? `Allows ${preview.join(', ')} (+${rest} more)` : `Allows ${preview.join(', ')}`;
}

/** What the page already knows about the title before the detail call returns. */
export interface LibraryTitleSeed {
  id: number;
  title?: string;
  monitored?: boolean;
  path?: string;
  qualityProfileId?: number;
}

export interface EpisodeFileInfo {
  hasFile: boolean;
  fileId: number | null;
  path: string | null;
}

export type MonitorPreset = 'all' | 'missing' | 'latest' | 'none';

function errorText(err: unknown, fallback: string): string {
  if (err instanceof ApiError || err instanceof Error) return err.message || fallback;
  return fallback;
}

function toPositiveNumber(value: unknown): number | null {
  const n = typeof value === 'bigint' ? Number(value) : typeof value === 'number' ? value : NaN;
  return Number.isFinite(n) && n > 0 ? n : null;
}

/** Runs `tasks` with at most `limit` in flight; resolves to the number that succeeded. */
async function runLimited(tasks: Array<() => Promise<unknown>>, limit = 4): Promise<number> {
  let ok = 0;
  let cursor = 0;
  const worker = async () => {
    while (cursor < tasks.length) {
      const task = tasks[cursor++];
      try {
        await task();
        ok += 1;
      } catch {
        // counted as failed
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(limit, tasks.length) }, worker));
  return ok;
}

export class LibraryTitleController {
  readonly kind: LibraryTitleKind;

  titleId = $state<number | null>(null);
  titleName = $state<string>('');
  monitored = $state(true);
  qualityProfiles = $state<QualityProfileDto[]>([]);
  rootFolders = $state<RootFolderDto[]>([]);
  allTags = $state<TagDto[]>([]);
  activeProfileId = $state<number | null>(null);
  activeProfileName = $state<string | null>(null);
  rootFolderPath = $state<string | null>(null);
  titlePath = $state<string | null>(null);
  activeTags = $state<string[]>([]);
  sizeOnDisk = $state<number | null>(null);
  hasFile = $state(false);
  cutoffMet = $state(false);
  minimumAvailability = $state<MovieMinimumAvailability>('released');
  seasonFolder = $state(true);
  seriesType = $state<string | null>(null);
  network = $state<string | null>(null);
  overview = $state<string | null>(null);
  imdbId = $state<string | null>(null);
  files = $state<LibraryFileDto[]>([]);
  history = $state<TitleHistoryItemDto[]>([]);
  blocklist = $state<TitleBlocklistItemDto[]>([]);
  wanted = $state<TitleWantedItemDto[]>([]);
  seasonSummaries = $state<SeasonSummaryDto[]>([]);
  episodeFiles = $state<Record<string, EpisodeFileInfo>>({});
  /** Persisted monitoring state loaded from SQLite (`S01` or `S01E02` keys). */
  persistedMonitor = $state<Record<string, boolean>>({});
  /** Monitoring changes made in this session (`S01` or `S01E02` keys). */
  monitorOverrides = $state<Record<string, boolean>>({});
  /** Bumps after any mutation that changes files or membership. */
  revision = $state(0);

  togglingMonitor = $state(false);
  savingProfile = $state(false);
  savingAvailability = $state(false);
  savingSeasonFolder = $state(false);
  savingFolder = $state(false);
  savingTags = $state(false);
  searching = $state(false);
  refreshing = $state(false);
  renaming = $state(false);
  importing = $state(false);
  removing = $state(false);
  applyingPreset = $state(false);
  deletingFileId = $state<number | null>(null);
  actingHistoryId = $state<number | null>(null);
  actingBlocklistId = $state<number | null>(null);
  actingWantedId = $state<number | null>(null);
  monitorBusyKey = $state<string | null>(null);

  private loadedId: number | null = null;
  private inFlightId: number | null = null;

  constructor(kind: LibraryTitleKind) {
    this.kind = kind;
  }

  get activeRootFolder(): RootFolderDto | null {
    return matchRootFolder(this.titlePath ?? this.rootFolderPath, this.rootFolders);
  }

  get primaryFile(): LibraryFileDto | null {
    return this.files[0] ?? null;
  }

  get filesNeedingRenameCount(): number {
    return this.files.filter((f) => f.needs_rename).length;
  }

  fileById(fileId: number | null | undefined): LibraryFileDto | null {
    if (!fileId || fileId <= 0) return null;
    return this.files.find((f) => f.id === fileId) ?? null;
  }

  fileForEpisode(season: number, episode: number): LibraryFileDto | null {
    const info = this.episodeFiles[episodeKey(season, episode)];
    if (info?.fileId) {
      const exact = this.fileById(info.fileId);
      if (exact) return exact;
    }
    return this.files.find((f) => f.season === season && f.episodes.includes(episode)) ?? null;
  }

  private base(id: number): string {
    return `/api/library/${this.kind}/${id}`;
  }

  private resetTitleState(): void {
    this.titleName = '';
    this.monitored = true;
    this.activeProfileId = null;
    this.activeProfileName = null;
    this.rootFolderPath = null;
    this.titlePath = null;
    this.activeTags = [];
    this.sizeOnDisk = null;
    this.hasFile = false;
    this.cutoffMet = false;
    this.minimumAvailability = 'released';
    this.seasonFolder = true;
    this.seriesType = null;
    this.network = null;
    this.overview = null;
    this.imdbId = null;
    this.files = [];
    this.history = [];
    this.blocklist = [];
    this.wanted = [];
    this.seasonSummaries = [];
    this.episodeFiles = {};
    this.persistedMonitor = {};
    this.monitorOverrides = {};
  }

  /** Point the controller at a title (or clear it). Loads detail once per id. */
  sync(seed: LibraryTitleSeed | null): void {
    if (!seed || !Number.isFinite(seed.id) || seed.id <= 0) {
      this.titleId = null;
      this.loadedId = null;
      this.inFlightId = null;
      this.resetTitleState();
      return;
    }
    if (this.titleId !== seed.id) {
      this.resetTitleState();
      this.titleId = seed.id;
      this.titleName = seed.title ?? '';
      this.monitored = seed.monitored ?? true;
      this.titlePath = seed.path ?? null;
      this.activeProfileId = seed.qualityProfileId ?? null;
    }
    if (this.loadedId === seed.id || this.inFlightId === seed.id) return;
    void this.load(seed);
  }

  /** Re-read the title's library state after an external change. */
  async reload(): Promise<void> {
    if (this.titleId === null) return;
    this.loadedId = null;
    await this.load({ id: this.titleId });
  }

  private async fetchItem(id: number): Promise<{
    item: LibraryItemDto | null;
    episodes: SeriesDetailDto['episodes'];
    seriesDetail: SeriesDetailDto | null;
    movieDetail: MovieDetailDto | null;
  }> {
    if (this.kind === 'series') {
      const detail = await api.get<SeriesDetailDto>(this.base(id)).catch(() => null);
      return {
        item: detail?.series ?? null,
        episodes: detail?.episodes ?? [],
        seriesDetail: detail,
        movieDetail: null,
      };
    }
    const detail = await api.get<MovieDetailDto>(this.base(id)).catch(() => null);
    if (detail) {
      return {
        item: detail.movie,
        episodes: [],
        seriesDetail: null,
        movieDetail: detail,
      };
    }
    const list = await api.get<LibraryListDto>('/api/library/movies').catch(() => null);
    const item = list?.items.find((m) => Number(m.library_id) === id) ?? null;
    return { item, episodes: [], seriesDetail: null, movieDetail: null };
  }

  private async load(seed: LibraryTitleSeed): Promise<void> {
    const targetId = seed.id;
    this.inFlightId = targetId;
    const [{ item, episodes, seriesDetail, movieDetail }, options] = await Promise.all([
      this.fetchItem(targetId),
      loadLibraryOptions(this.kind),
    ]);
    if (this.titleId !== targetId) return;
    this.inFlightId = null;
    this.loadedId = targetId;

    this.qualityProfiles = options.qualityProfiles;
    this.rootFolders = options.rootFolders;
    this.allTags = options.tags;

    if (item) {
      this.titleName = item.title || this.titleName;
      this.monitored = item.monitored;
      this.titlePath = item.path ?? this.titlePath;
      this.rootFolderPath = item.root_folder_path ?? null;
      this.activeTags = [...item.tags];
      this.sizeOnDisk = item.size_on_disk ?? null;
      this.hasFile = item.has_file;
      this.activeProfileName = item.quality_profile ?? null;
    }

    if (movieDetail) {
      this.files = movieDetail.files ?? [];
      this.history = movieDetail.history ?? [];
      this.blocklist = movieDetail.blocklist ?? [];
      this.wanted = movieDetail.wanted ?? [];
      this.cutoffMet = movieDetail.cutoff_met;
      this.minimumAvailability = normalizeMinimumAvailability(movieDetail.minimum_availability);
      this.overview = movieDetail.overview ?? null;
      this.imdbId = movieDetail.imdb_id ?? null;
    } else if (seriesDetail) {
      this.files = seriesDetail.files ?? [];
      this.history = seriesDetail.history ?? [];
      this.blocklist = seriesDetail.blocklist ?? [];
      this.wanted = seriesDetail.wanted ?? [];
      this.seasonSummaries = seriesDetail.seasons ?? [];
      if (typeof seriesDetail.season_folder === 'boolean') {
        this.seasonFolder = seriesDetail.season_folder;
      }
      this.seriesType = seriesDetail.series_type ?? null;
      this.network = seriesDetail.network ?? null;
      this.overview = seriesDetail.overview ?? null;
      this.imdbId = seriesDetail.imdb_id ?? null;
      this.cutoffMet =
        episodes.length > 0 &&
        episodes.some((e) => e.has_file) &&
        episodes.filter((e) => e.has_file).every((e) => e.cutoff_met !== false);
    }

    const files: Record<string, EpisodeFileInfo> = {};
    const persisted: Record<string, boolean> = {};
    for (const s of seriesDetail?.seasons ?? []) {
      persisted[`S${String(s.season_number).padStart(2, '0')}`] = s.monitored;
    }
    for (const ep of episodes) {
      const key = episodeKey(ep.season, ep.episode);
      files[key] = {
        hasFile: ep.has_file,
        fileId: toPositiveNumber(ep.file_id),
        path: ep.file_path ?? null,
      };
      if (typeof ep.monitored === 'boolean') {
        persisted[key] = ep.monitored;
      }
    }
    this.episodeFiles = files;
    this.persistedMonitor = persisted;
    this.monitorOverrides = {};

    const detailProfileId =
      movieDetail?.quality_profile_id ?? seriesDetail?.quality_profile_id ?? seed.qualityProfileId;
    const byName = matchQualityProfile(this.activeProfileName, options.qualityProfiles);
    const byId =
      detailProfileId != null
        ? (options.qualityProfiles.find((p) => p.id === detailProfileId) ?? null)
        : null;
    const resolved = byId ?? byName;
    if (resolved) {
      this.activeProfileId = resolved.id;
      this.activeProfileName = resolved.name;
    } else if (this.activeProfileId === null && options.qualityProfiles.length > 0) {
      this.activeProfileId = options.qualityProfiles[0].id;
      this.activeProfileName = this.activeProfileName ?? options.qualityProfiles[0].name;
    }
  }

  private async patch(choices: EditTitleChoices): Promise<void> {
    if (this.titleId === null) throw new Error('This title is not in your library.');
    await api.patch<CommandTicketDto>(this.base(this.titleId), buildEditTitleRequest(choices));
  }

  async toggleMonitored(): Promise<void> {
    if (this.togglingMonitor || this.titleId === null) return;
    const next = !this.monitored;
    this.togglingMonitor = true;
    try {
      if (this.kind === 'series') {
        const body: MonitorRequest = {
          scope: 'series',
          season: null,
          episode: null,
          monitored: next,
        };
        await api.put<BulkResultDto>(`${this.base(this.titleId)}/monitor`, body);
      } else {
        await this.patch({ monitored: next });
      }
      this.monitored = next;
      this.wanted = this.wanted.map((w) => ({
        ...w,
        state: next ? (w.state === 'paused' ? 'wanted' : w.state) : 'paused',
      }));
      this.revision += 1;
      toasts.success(
        next
          ? this.kind === 'series'
            ? 'Auto-Grab on — new episodes and upgrades will download automatically'
            : 'Auto-Grab on — Flasharr will grab and upgrade this movie automatically'
          : 'Auto-Grab paused — existing files stay on disk',
      );
    } catch (err) {
      toasts.error(`Unable to change Auto-Grab: ${errorText(err, 'request failed')}. Try again.`);
    } finally {
      this.togglingMonitor = false;
    }
  }

  async changeQualityProfile(nextProfileId: number): Promise<void> {
    if (this.savingProfile || !Number.isFinite(nextProfileId) || nextProfileId <= 0) return;
    this.savingProfile = true;
    try {
      await this.patch({ qualityProfileId: nextProfileId });
      await this.reload();
      this.activeProfileId = nextProfileId;
      const found = this.qualityProfiles.find((p) => p.id === nextProfileId);
      if (found) this.activeProfileName = found.name;
      this.revision += 1;
      toasts.success(`Quality Profile set to ${found?.name ?? 'the selected profile'}`);
    } catch (err) {
      toasts.error(`Unable to save Quality Profile: ${errorText(err, 'request failed')}.`);
    } finally {
      this.savingProfile = false;
    }
  }

  async changeMinimumAvailability(next: MovieMinimumAvailability): Promise<void> {
    if (this.kind !== 'movies' || this.savingAvailability || this.titleId === null) return;
    this.savingAvailability = true;
    try {
      await this.patch({ minimumAvailability: next });
      this.minimumAvailability = next;
      const labels: Record<MovieMinimumAvailability, string> = {
        announced: 'Announced',
        in_cinemas: 'In Cinemas',
        released: 'Released (Digital / Physical)',
      };
      toasts.success(`Minimum Availability set to ${labels[next]}`);
    } catch (err) {
      toasts.error(`Unable to update Minimum Availability: ${errorText(err, 'request failed')}.`);
    } finally {
      this.savingAvailability = false;
    }
  }

  async toggleSeasonFolder(): Promise<void> {
    if (this.kind !== 'series' || this.savingSeasonFolder || this.titleId === null) return;
    const next = !this.seasonFolder;
    this.savingSeasonFolder = true;
    try {
      await this.patch({ seasonFolder: next });
      this.seasonFolder = next;
      toasts.success(
        next
          ? 'Season folders enabled — Organize & Rename will group episodes by Season XX'
          : 'Season folders disabled — Organize & Rename will place episodes in the series root',
      );
      await this.reload();
      this.revision += 1;
    } catch (err) {
      toasts.error(`Unable to update season folders: ${errorText(err, 'request failed')}.`);
    } finally {
      this.savingSeasonFolder = false;
    }
  }

  async changeRootFolder(folderId: number, moveFiles: boolean): Promise<boolean> {
    if (this.savingFolder || !Number.isFinite(folderId) || folderId <= 0) return false;
    this.savingFolder = true;
    try {
      await this.patch({ rootFolderId: folderId, moveFiles });
      const folder = this.rootFolders.find((f) => f.id === folderId);
      if (folder) this.rootFolderPath = folder.path;
      toasts.success(
        moveFiles
          ? `Moving files to ${folder?.path ?? 'the new library folder'}`
          : `Library folder set to ${folder?.path ?? 'the selected folder'}`,
      );
      await this.reload();
      this.revision += 1;
      return true;
    } catch (err) {
      toasts.error(`Unable to change library folder: ${errorText(err, 'request failed')}.`);
      return false;
    } finally {
      this.savingFolder = false;
    }
  }

  async saveTags(labels: string[]): Promise<boolean> {
    if (this.savingTags || this.titleId === null) return false;
    this.savingTags = true;
    try {
      await this.patch({ tags: labels });
      this.activeTags = [...labels];
      const knownLower = this.allTags.map((t) => t.label.toLowerCase());
      let nextId = this.allTags.reduce((max, t) => Math.max(max, t.id), 0) + 1;
      const added: TagDto[] = [];
      for (const label of labels) {
        if (!knownLower.includes(label.toLowerCase())) {
          knownLower.push(label.toLowerCase());
          added.push({ id: nextId++, label });
        }
      }
      if (added.length > 0) {
        this.allTags = [...this.allTags, ...added];
        invalidateLibraryOptions();
      }
      toasts.success(labels.length ? `Tags saved: ${labels.join(', ')}` : 'Tags cleared');
      return true;
    } catch (err) {
      toasts.error(`Unable to save tags: ${errorText(err, 'request failed')}.`);
      return false;
    } finally {
      this.savingTags = false;
    }
  }

  async autoSearch(target?: { season?: number; episode?: number }): Promise<void> {
    if (this.searching || this.titleId === null) return;
    this.searching = true;
    try {
      const body: SearchRequest =
        target?.season != null && target.episode != null
          ? { target: 'episode', season: target.season, episode: target.episode }
          : target?.season != null
            ? { target: 'season', season: target.season, episode: null }
            : { target: 'title', season: null, episode: null };
      await api.post<CommandTicketDto>(`${this.base(this.titleId)}/search`, body);
      const label = this.titleName ? `"${this.titleName}"` : 'this title';
      toasts.success(
        this.kind === 'series'
          ? `Searching for missing episodes of ${label} in the background`
          : `Searching for ${label} in the background`,
      );
    } catch (err) {
      toasts.error(`Unable to start the search: ${errorText(err, 'request failed')}.`);
    } finally {
      this.searching = false;
    }
  }

  async refresh(): Promise<void> {
    if (this.refreshing || this.titleId === null) return;
    this.refreshing = true;
    try {
      await api.post<CommandTicketDto>(`${this.base(this.titleId)}/refresh`);
      toasts.success('Refreshing metadata and rescanning files on disk');
      await this.reload();
      this.revision += 1;
    } catch (err) {
      toasts.error(`Unable to refresh: ${errorText(err, 'request failed')}.`);
    } finally {
      this.refreshing = false;
    }
  }

  async rename(): Promise<void> {
    if (this.renaming || this.titleId === null) return;
    this.renaming = true;
    try {
      await api.post<CommandTicketDto>(`${this.base(this.titleId)}/rename`);
      toasts.success('Organizing and renaming files to your naming format');
      await this.reload();
      this.revision += 1;
    } catch (err) {
      toasts.error(`Unable to rename files: ${errorText(err, 'request failed')}.`);
    } finally {
      this.renaming = false;
    }
  }

  async remove(options: { deleteFiles: boolean; addExclusion: boolean }): Promise<boolean> {
    if (this.removing || this.titleId === null) return false;
    this.removing = true;
    const name = this.titleName ? `"${this.titleName}"` : 'Title';
    try {
      const result = await api.del<DeleteResultDto>(this.base(this.titleId), {
        query: buildRemoveQuery(options),
      });
      const removed = result?.files_removed ?? 0;
      toasts.success(
        options.deleteFiles
          ? `${name} removed and ${removed} file${removed === 1 ? '' : 's'} deleted from disk`
          : `${name} removed from library — video files stay on disk`,
      );
      this.sync(null);
      this.revision += 1;
      return true;
    } catch (err) {
      toasts.error(`Unable to remove ${name}: ${errorText(err, 'request failed')}.`);
      return false;
    } finally {
      this.removing = false;
    }
  }

  async deleteFile(fileId: number, label: string): Promise<boolean> {
    if (this.deletingFileId !== null || !Number.isFinite(fileId) || fileId <= 0) return false;
    this.deletingFileId = fileId;
    try {
      await api.del<DeleteResultDto>(`/api/library/${this.kind}/files/${fileId}`);
      toasts.success(`Deleted file for ${label}. Auto-Grab can download a new copy.`);
      await this.reload();
      this.revision += 1;
      return true;
    } catch (err) {
      toasts.error(`Unable to delete file for ${label}: ${errorText(err, 'request failed')}.`);
      return false;
    } finally {
      this.deletingFileId = null;
    }
  }

  async manualImportForTitle(
    folder: string,
    files: readonly string[],
    upgrade: boolean,
  ): Promise<ImportedFileDto[] | null> {
    if (this.importing || this.titleId === null) return null;
    const req = buildTitleImportRequest(this.titleId, folder, files, upgrade);
    if (!req) return null;
    this.importing = true;
    try {
      const imported = await api.post<ImportedFileDto[]>(`/api/library/${this.kind}/import`, req);
      if (imported.length === 0) {
        toasts.info(
          'No matching video files were imported. Verify the path inside the container or enable upgrade replacement.',
        );
      } else {
        toasts.success(
          `Imported ${imported.length} video file${imported.length === 1 ? '' : 's'} into ${this.titleName || 'this title'}`,
        );
        await this.reload();
        this.revision += 1;
      }
      return imported;
    } catch (err) {
      toasts.error(`Manual import failed: ${errorText(err, 'request failed')}.`);
      return null;
    } finally {
      this.importing = false;
    }
  }

  async markHistoryFailed(historyId: number): Promise<boolean> {
    if (this.actingHistoryId !== null || !Number.isFinite(historyId) || historyId <= 0) {
      return false;
    }
    this.actingHistoryId = historyId;
    try {
      await api.post<InstanceActionResultDto>(`/api/arr/history/${historyId}/failed`, undefined, {
        query: { library: arrLibraryFor(this.kind) },
      });
      toasts.success('Release added to Blocklist — searching for a replacement copy');
      await this.reload();
      this.revision += 1;
      return true;
    } catch (err) {
      toasts.error(`Unable to block & retry release: ${errorText(err, 'request failed')}.`);
      return false;
    } finally {
      this.actingHistoryId = null;
    }
  }

  async unblockRelease(blocklistId: number): Promise<boolean> {
    if (this.actingBlocklistId !== null || !Number.isFinite(blocklistId) || blocklistId <= 0) {
      return false;
    }
    this.actingBlocklistId = blocklistId;
    try {
      await api.del<InstanceActionResultDto>(`/api/arr/blocklist/${blocklistId}`, {
        query: { library: arrLibraryFor(this.kind) },
      });
      toasts.success('Release removed from Blocklist and allowed again');
      await this.reload();
      this.revision += 1;
      return true;
    } catch (err) {
      toasts.error(`Unable to unblock release: ${errorText(err, 'request failed')}.`);
      return false;
    } finally {
      this.actingBlocklistId = null;
    }
  }

  async grabHeldWanted(wantedId: number): Promise<boolean> {
    if (this.actingWantedId !== null || !Number.isFinite(wantedId) || wantedId <= 0) {
      return false;
    }
    this.actingWantedId = wantedId;
    try {
      await api.post<InstanceActionResultDto>(`/api/arr/queue/grab/${wantedId}`, undefined, {
        query: { library: arrLibraryFor(this.kind) },
      });
      toasts.success('Hold bypassed — grabbing release immediately');
      await this.reload();
      this.revision += 1;
      return true;
    } catch (err) {
      toasts.error(`Unable to bypass hold: ${errorText(err, 'request failed')}.`);
      return false;
    } finally {
      this.actingWantedId = null;
    }
  }

  private async putMonitor(body: MonitorRequest): Promise<void> {
    if (this.titleId === null) throw new Error('This series is not in your library.');
    await api.put<BulkResultDto>(`${this.base(this.titleId)}/monitor`, body);
  }

  async setSeasonMonitored(season: number, monitored: boolean): Promise<void> {
    if (this.kind !== 'series' || this.monitorBusyKey !== null) return;
    const key = `S${String(season).padStart(2, '0')}`;
    this.monitorBusyKey = key;
    try {
      await this.putMonitor({ scope: 'season', season, episode: null, monitored });
      const next = { ...this.monitorOverrides, [key]: monitored };
      for (const epKey of Object.keys(next)) {
        if (epKey.startsWith(`${key}E`)) delete next[epKey];
      }
      this.monitorOverrides = next;
      const persistedNext = { ...this.persistedMonitor, [key]: monitored };
      for (const epKey of Object.keys(persistedNext)) {
        if (epKey.startsWith(`${key}E`)) persistedNext[epKey] = monitored;
      }
      this.persistedMonitor = persistedNext;
      toasts.success(
        monitored
          ? `Auto-Grab on for every episode in Season ${season}`
          : `Auto-Grab paused for Season ${season}`,
      );
    } catch (err) {
      toasts.error(`Unable to update Season ${season}: ${errorText(err, 'request failed')}.`);
    } finally {
      this.monitorBusyKey = null;
    }
  }

  async setEpisodeMonitored(season: number, episode: number, monitored: boolean): Promise<void> {
    if (this.kind !== 'series' || this.monitorBusyKey !== null) return;
    const key = episodeKey(season, episode);
    this.monitorBusyKey = key;
    try {
      await this.putMonitor({ scope: 'episode', season, episode, monitored });
      this.monitorOverrides = { ...this.monitorOverrides, [key]: monitored };
      toasts.success(monitored ? `Auto-Grab on for ${key}` : `Auto-Grab paused for ${key}`);
    } catch (err) {
      toasts.error(`Unable to update ${key}: ${errorText(err, 'request failed')}.`);
    } finally {
      this.monitorBusyKey = null;
    }
  }

  /** Persisted or session-updated monitoring state for an episode or season. */
  knownMonitorState(season: number, episode?: number): boolean | undefined {
    const seasonKey = `S${String(season).padStart(2, '0')}`;
    if (episode !== undefined) {
      const epKey = episodeKey(season, episode);
      if (this.monitorOverrides[epKey] !== undefined) return this.monitorOverrides[epKey];
      if (this.monitorOverrides[seasonKey] !== undefined) return this.monitorOverrides[seasonKey];
      if (this.persistedMonitor[epKey] !== undefined) return this.persistedMonitor[epKey];
      return this.persistedMonitor[seasonKey];
    }
    if (this.monitorOverrides[seasonKey] !== undefined) return this.monitorOverrides[seasonKey];
    return this.persistedMonitor[seasonKey];
  }

  /**
   * Sonarr-style monitoring presets. `missing` monitors every season and then
   * pauses episodes that already have a file; `latest` keeps only the newest
   * season monitored.
   */
  async applyMonitorPreset(preset: MonitorPreset, seasons: number[]): Promise<void> {
    if (this.kind !== 'series' || this.applyingPreset || this.titleId === null) return;
    const positive = seasons.filter((s) => s > 0);
    const regular = positive
      .filter((s, index) => positive.indexOf(s) === index)
      .sort((a, b) => a - b);
    const latest = regular[regular.length - 1];
    this.applyingPreset = true;
    try {
      const seriesOn = preset !== 'none';
      await this.putMonitor({ scope: 'series', season: null, episode: null, monitored: seriesOn });
      this.monitored = seriesOn;
      const seasonTasks = regular.map(
        (season) => () =>
          this.putMonitor({
            scope: 'season',
            season,
            episode: null,
            monitored: preset === 'latest' ? season === latest : seriesOn,
          }),
      );
      await runLimited(seasonTasks);
      const overrides: Record<string, boolean> = {};
      for (const season of regular) {
        overrides[`S${String(season).padStart(2, '0')}`] =
          preset === 'latest' ? season === latest : seriesOn;
      }
      if (preset === 'missing') {
        const withFiles = Object.entries(this.episodeFiles).filter(([, info]) => info.hasFile);
        const tasks = withFiles.map(([key]) => () => {
          const match = /^S(\d+)E(\d+)$/.exec(key);
          if (!match) return Promise.resolve();
          return this.putMonitor({
            scope: 'episode',
            season: Number(match[1]),
            episode: Number(match[2]),
            monitored: false,
          });
        });
        await runLimited(tasks);
        for (const [key] of withFiles) overrides[key] = false;
      }
      this.monitorOverrides = overrides;
      const copy: Record<MonitorPreset, string> = {
        all: 'Auto-Grab on for every season and episode',
        missing: 'Auto-Grab on for missing episodes only — files on disk will not be upgraded',
        latest: latest
          ? `Auto-Grab on for Season ${latest} only`
          : 'Auto-Grab on for the latest season',
        none: 'Auto-Grab paused for the whole series',
      };
      toasts.success(copy[preset]);
    } catch (err) {
      toasts.error(`Unable to apply monitoring preset: ${errorText(err, 'request failed')}.`);
    } finally {
      this.applyingPreset = false;
    }
  }
}

export const tvArrController = new LibraryTitleController('series');
export const movieArrController = new LibraryTitleController('movies');
