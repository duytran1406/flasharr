/**
 * Embedded Library Automation Store (KR5.3).
 *
 * Drives Flasharr's built-in Embedded Radarr-lite (Movies) & Sonarr-lite (Series)
 * automation views: queue, wanted (missing + cutoff unmet), release & upgrade
 * history, release blocklist, scheduled automation tasks, health, disk-space,
 * status, and configuration (root folders, quality/delay profiles, tags, collections).
 *
 * Zero interval polling: `/arr/queue` syncs reactively from `/api/ws`
 * `acquisition` events via `realtime()` plus explicit manual refresh.
 */

import { api } from '$lib/api/client';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { QueueListDto } from '$lib/api/generated/QueueListDto';
import type { QueueItemDto } from '$lib/api/generated/QueueItemDto';
import type { HistoryListDto } from '$lib/api/generated/HistoryListDto';
import type { HistoryItemDto } from '$lib/api/generated/HistoryItemDto';
import type { BlocklistDto } from '$lib/api/generated/BlocklistDto';
import type { BlocklistItemDto } from '$lib/api/generated/BlocklistItemDto';
import type { WantedListDto } from '$lib/api/generated/WantedListDto';
import type { WantedItemDto } from '$lib/api/generated/WantedItemDto';
import type { TaskListDto } from '$lib/api/generated/TaskListDto';
import type { ScheduledTaskDto } from '$lib/api/generated/ScheduledTaskDto';
import type { DiskSpaceListDto } from '$lib/api/generated/DiskSpaceListDto';
import type { HealthListDto } from '$lib/api/generated/HealthListDto';
import type { InstanceStatusListDto } from '$lib/api/generated/InstanceStatusListDto';
import type { SweepResultDto } from '$lib/api/generated/SweepResultDto';
import type { AdminCommandDto } from '$lib/api/generated/AdminCommandDto';
import type { InstanceActionResultDto } from '$lib/api/generated/InstanceActionResultDto';
import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
import type { DelayProfileDto } from '$lib/api/generated/DelayProfileDto';
import type { TagDto } from '$lib/api/generated/TagDto';
import type { CollectionDto } from '$lib/api/generated/CollectionDto';
import type { AddRootFolderRequest } from '$lib/api/generated/AddRootFolderRequest';
import type { SaveTagRequest } from '$lib/api/generated/SaveTagRequest';
import type { BulkCollectionRequest } from '$lib/api/generated/BulkCollectionRequest';
import type { RunTaskRequest } from '$lib/api/generated/RunTaskRequest';
import type { WantedSearchRequest } from '$lib/api/generated/WantedSearchRequest';
import { toasts } from './toasts';

// ============================================================================
// Embedded Automation Metadata & Helpers
// ============================================================================

export type LibraryScopeFilter = 'all' | 'movies' | 'series';

export type EmbeddedAutomationJobKey =
  'release_gates' | 'rss_sync' | 'wanted_search' | 'metadata_refresh' | 'library_rescan';

export interface EmbeddedAutomationJobMeta {
  key: EmbeddedAutomationJobKey;
  wireAliases: readonly string[];
  defaultWireName: string;
  title: string;
  scope: string;
  defaultInterval: string;
  summary: string;
}

export const EMBEDDED_AUTOMATION_JOBS: readonly EmbeddedAutomationJobMeta[] = [
  {
    key: 'release_gates',
    wireAliases: ['release_gates', 'air_date_gates'],
    defaultWireName: 'air_date_gates',
    title: 'Release & Delay Gates',
    scope: 'Movies + Series',
    defaultInterval: '1 minute',
    summary:
      'Unlocks monitored movies and episodes as release/air-date gates pass and promotes delay-held candidates once hold windows expire.',
  },
  {
    key: 'rss_sync',
    wireAliases: ['rss_sync'],
    defaultWireName: 'rss_sync',
    title: 'RSS & Catalog Delta Sync',
    scope: 'Fshare FTS5 + Torznab + Trackers',
    defaultInterval: '15 minutes',
    summary:
      'Polls enabled RSS feeds and Fshare FTS5 catalog deltas, scoring new releases against active quality profiles and custom format rules.',
  },
  {
    key: 'wanted_search',
    wireAliases: ['wanted_search'],
    defaultWireName: 'wanted_search',
    title: 'Wanted & Cutoff Search',
    scope: 'Movies + Series',
    defaultInterval: '30 minutes',
    summary:
      'Runs staggered searches for missing monitored titles and cutoff-unmet quality upgrades across Fshare VIP, TorBox, and BitTorrent.',
  },
  {
    key: 'metadata_refresh',
    wireAliases: ['metadata_refresh'],
    defaultWireName: 'metadata_refresh',
    title: 'Metadata & Air-Date Refresh',
    scope: 'TMDB + TVDB',
    defaultInterval: '12 hours',
    summary:
      'Refreshes monitored movie and series metadata, newly announced episodes, and air dates in the embedded SQLite catalog.',
  },
  {
    key: 'library_rescan',
    wireAliases: ['library_rescan'],
    defaultWireName: 'library_rescan',
    title: 'Library Disk Rescan',
    scope: 'Root Folders + MediaProbe',
    defaultInterval: '24 hours',
    summary:
      'Scans configured movie and series root folders on disk, probes MKV/MP4 video/audio/subtitle streams, and adopts untracked files.',
  },
] as const;

export function canonicalAutomationJobKey(name: string): EmbeddedAutomationJobKey | null {
  const normalized = name.trim().toLowerCase();
  for (const job of EMBEDDED_AUTOMATION_JOBS) {
    if (job.wireAliases.includes(normalized)) return job.key;
  }
  return null;
}

export function getAutomationJobMeta(name: string): EmbeddedAutomationJobMeta | null {
  const key = canonicalAutomationJobKey(name);
  if (!key) return null;
  return EMBEDDED_AUTOMATION_JOBS.find((job) => job.key === key) ?? null;
}

export function formatLibraryLabel(library: string): 'Movies' | 'Series' {
  return library.trim().toLowerCase() === 'radarr' ? 'Movies' : 'Series';
}

export function matchesLibraryScope(library: string, scope: LibraryScopeFilter): boolean {
  if (scope === 'all') return true;
  const normalized = library.trim().toLowerCase();
  return scope === 'movies' ? normalized === 'radarr' : normalized === 'sonarr';
}

export function itemRowKey(library: string, id: number): string {
  return `${library.trim().toLowerCase()}:${id}`;
}

const STALE_EXTERNAL_ARR_PATTERN =
  /no\s+sonarr\s+or\s+radarr\s+instance|(?:sonarr|radarr)\s+is\s+not\s+configured|configure\s+an?\s+external\s+(?:sonarr|radarr)/i;

/**
 * Normalizes API error text for the built-in EmbeddedLibraryManager so stale
 * copy referencing external Sonarr/Radarr instance setup never leaks to users.
 */
export function sanitizeEmbeddedError(err: unknown, fallback: string): string {
  if (!(err instanceof Error) || !err.message.trim()) return fallback;
  const raw = err.message.trim();
  if (STALE_EXTERNAL_ARR_PATTERN.test(raw)) {
    return 'Embedded library automation engine is temporarily unavailable. Retry refresh or verify root folders in Automation Settings.';
  }
  return raw;
}

/**
 * Merges duplicate task rows returned across Embedded Movies (Radarr-lite) and
 * Embedded Series (Sonarr-lite) managers into one canonical entry per job.
 */
export function deduplicateScheduledTasks(items: readonly ScheduledTaskDto[]): ScheduledTaskDto[] {
  const byKey: Record<string, ScheduledTaskDto | undefined> = {};
  const extraOrder: string[] = [];

  for (const item of items) {
    const canonical = canonicalAutomationJobKey(item.name);
    const mapKey = canonical ?? `custom:${item.name}`;
    const existing = byKey[mapKey];
    if (!existing) {
      byKey[mapKey] = { ...item };
      if (!canonical) extraOrder.push(mapKey);
      continue;
    }

    const lastExecution =
      existing.last_execution !== null && item.last_execution !== null
        ? Math.max(existing.last_execution, item.last_execution)
        : (existing.last_execution ?? item.last_execution);

    const nextExecution =
      existing.next_execution !== null && item.next_execution !== null
        ? Math.min(existing.next_execution, item.next_execution)
        : (existing.next_execution ?? item.next_execution);

    byKey[mapKey] = {
      name: existing.name,
      interval: existing.interval ?? item.interval,
      last_execution: lastExecution,
      next_execution: nextExecution,
    };
  }

  const ordered: ScheduledTaskDto[] = [];
  for (const job of EMBEDDED_AUTOMATION_JOBS) {
    const found = byKey[job.key];
    if (found) ordered.push(found);
  }
  for (const customKey of extraOrder) {
    const found = byKey[customKey];
    if (found) ordered.push(found);
  }
  return ordered;
}

// ============================================================================
// Store
// ============================================================================

export class ArrAdminStore {
  // -- data -----------------------------------------------------------------
  queue = $state<QueueItemDto[]>([]);
  history = $state<HistoryItemDto[]>([]);
  blocklist = $state<BlocklistItemDto[]>([]);
  wantedMissing = $state<WantedItemDto[]>([]);
  wantedCutoff = $state<WantedItemDto[]>([]);
  tasks = $state<ScheduledTaskDto[]>([]);
  diskSpace = $state<DiskSpaceListDto['items']>([]);
  health = $state<HealthListDto['items']>([]);
  status = $state<InstanceStatusListDto['items']>([]);

  rootFolders = $state<RootFolderDto[]>([]);
  qualityProfiles = $state<QualityProfileDto[]>([]);
  delayProfiles = $state<DelayProfileDto[]>([]);
  tags = $state<TagDto[]>([]);
  collections = $state<CollectionDto[]>([]);

  // -- ui state -------------------------------------------------------------
  loading = $state(false);
  error = $state<string | null>(null);
  autoGrabEnabled = $state(false);
  autoGrabBusy = $state(false);
  lastQueueSyncAt = $state<number | null>(null);
  queueBusy = $state(false);
  wantedSearching = $state<'missing' | 'cutoff' | null>(null);
  resolvingHistoryKeys = $state<Record<string, boolean>>({});
  removingBlocklistKeys = $state<Record<string, boolean>>({});
  bulkBlocklistBusy = $state(false);
  runningTasks = $state<Record<string, boolean>>({});

  private queueFetchInFlight: Promise<void> | null = null;
  private queueRefetchQueued = false;

  // =========================================================================
  // Queue (reactive via /api/ws `acquisition` topic — zero timers)
  // =========================================================================

  async fetchQueue(options: { silent?: boolean } = {}): Promise<void> {
    if (this.queueFetchInFlight) {
      this.queueRefetchQueued = true;
      return this.queueFetchInFlight;
    }

    const silent = options.silent === true;
    if (!silent) {
      this.loading = true;
      this.error = null;
    }

    const run = async (): Promise<void> => {
      try {
        const data = await api.get<QueueListDto>('/api/arr/queue');
        this.queue = data.items;
        this.lastQueueSyncAt = Date.now();
        if (silent) this.error = null;
      } catch (err) {
        if (!silent || this.queue.length === 0) {
          this.error = sanitizeEmbeddedError(
            err,
            'Could not load the embedded automation queue. Click Refresh to retry.',
          );
        }
      } finally {
        if (!silent) this.loading = false;
        this.queueFetchInFlight = null;
        if (this.queueRefetchQueued) {
          this.queueRefetchQueued = false;
          void this.fetchQueue({ silent: true });
        }
      }
    };

    this.queueFetchInFlight = run();
    return this.queueFetchInFlight;
  }

  /**
   * Processes `/api/ws` `acquisition` topic events to refresh queue state
   * reactively without background timers.
   */
  handleAcquisitionEvents(items: readonly EventItem[]): void {
    const relevant = items.some(
      (item) =>
        item.event.kind === 'acquisition_changed' || item.event.kind === 'acquisition_removed',
    );
    if (relevant) {
      void this.fetchQueue({ silent: true });
    }
  }

  async removeQueueItem(id: number, library?: string): Promise<void> {
    try {
      await api.del(`/api/arr/queue/${id}`, library ? { query: { library } } : undefined);
      this.queue = this.queue.filter((q) => !(q.id === id && (!library || q.library === library)));
      this.lastQueueSyncAt = Date.now();
      toasts.success('Removed item from automation queue');
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to remove queue item'));
    }
  }

  async grabQueueItem(id: number, library?: string): Promise<void> {
    try {
      await api.post<InstanceActionResultDto>(
        `/api/arr/queue/grab/${id}`,
        undefined,
        library ? { query: { library } } : undefined,
      );
      toasts.success('Promoted candidate to active download');
      await this.fetchQueue({ silent: true });
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to grab queue candidate'));
    }
  }

  async sweepQueue(): Promise<void> {
    this.queueBusy = true;
    try {
      const result = await api.post<SweepResultDto>('/api/arr/queue/sweep');
      toasts.success(`Swept ${result.removed} blocklisted or stale entries`);
      await this.fetchQueue({ silent: true });
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to sweep automation queue'));
    } finally {
      this.queueBusy = false;
    }
  }

  // =========================================================================
  // History & Failed-Import Failover
  // =========================================================================

  async fetchHistory(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<HistoryListDto>('/api/arr/history');
      this.history = data.items;
    } catch (err) {
      this.error = sanitizeEmbeddedError(
        err,
        'Could not load release and upgrade history. Click Refresh to retry.',
      );
    } finally {
      this.loading = false;
    }
  }

  /**
   * Blocklists a failed/bad release and queues an automated failover search
   * (`POST /api/arr/history/:id/failed` -> `EmbeddedLibraryManager::resolve_failed_import`).
   */
  async resolveFailedImport(id: number, library?: string): Promise<void> {
    const key = itemRowKey(library ?? 'any', id);
    this.resolvingHistoryKeys = { ...this.resolvingHistoryKeys, [key]: true };
    try {
      await api.post<InstanceActionResultDto>(
        `/api/arr/history/${id}/failed`,
        undefined,
        library ? { query: { library } } : undefined,
      );
      toasts.success('Release blocklisted and failover search queued');
      await this.fetchHistory();
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to trigger import failover'));
    } finally {
      const next = { ...this.resolvingHistoryKeys };
      delete next[key];
      this.resolvingHistoryKeys = next;
    }
  }

  async markFailed(id: number, library?: string): Promise<void> {
    await this.resolveFailedImport(id, library);
  }

  isHistoryResolving(id: number, library?: string): boolean {
    return Boolean(
      this.resolvingHistoryKeys[itemRowKey(library ?? 'any', id)] ||
      this.resolvingHistoryKeys[itemRowKey('any', id)],
    );
  }

  // =========================================================================
  // Blocklist (Single & Bulk Removal)
  // =========================================================================

  async fetchBlocklist(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<BlocklistDto>('/api/arr/blocklist');
      this.blocklist = data.items;
    } catch (err) {
      this.error = sanitizeEmbeddedError(
        err,
        'Could not load the release blocklist. Click Refresh to retry.',
      );
    } finally {
      this.loading = false;
    }
  }

  async removeBlocklistItem(id: number, library?: string): Promise<void> {
    const key = itemRowKey(library ?? 'any', id);
    this.removingBlocklistKeys = { ...this.removingBlocklistKeys, [key]: true };
    try {
      await api.del(`/api/arr/blocklist/${id}`, library ? { query: { library } } : undefined);
      this.blocklist = this.blocklist.filter(
        (b) => !(b.id === id && (!library || b.library === library)),
      );
      toasts.success('Release removed from blocklist');
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to remove blocklist entry'));
    } finally {
      const next = { ...this.removingBlocklistKeys };
      delete next[key];
      this.removingBlocklistKeys = next;
    }
  }

  /**
   * Removes multiple selected blocklist items in parallel.
   */
  async removeBlocklistItems(
    targets: ReadonlyArray<{ id: number; library?: string }>,
  ): Promise<number> {
    if (targets.length === 0) return 0;
    this.bulkBlocklistBusy = true;
    try {
      const outcomes = await Promise.allSettled(
        targets.map((target) =>
          api.del(
            `/api/arr/blocklist/${target.id}`,
            target.library ? { query: { library: target.library } } : undefined,
          ),
        ),
      );

      const removedKeys: Record<string, true | undefined> = {};
      let removedCount = 0;
      let failedCount = 0;
      outcomes.forEach((outcome, index) => {
        const target = targets[index];
        if (!target) return;
        if (outcome.status === 'fulfilled') {
          const key = itemRowKey(target.library ?? '', target.id);
          if (!removedKeys[key]) {
            removedKeys[key] = true;
            removedCount += 1;
          }
        } else {
          failedCount += 1;
        }
      });

      if (removedCount > 0) {
        this.blocklist = this.blocklist.filter((item) => {
          const exactKey = itemRowKey(item.library, item.id);
          const bareKey = itemRowKey('', item.id);
          return !removedKeys[exactKey] && !removedKeys[bareKey];
        });
        toasts.success(`Removed ${removedCount} selected releases from blocklist`);
      }

      if (failedCount > 0) {
        toasts.error(`${failedCount} blocklist entries could not be removed. Refresh and retry.`);
      }

      return removedCount;
    } finally {
      this.bulkBlocklistBusy = false;
    }
  }

  async clearBlocklist(): Promise<void> {
    this.bulkBlocklistBusy = true;
    try {
      const result = await api.del<SweepResultDto>('/api/arr/blocklist');
      this.blocklist = [];
      toasts.success(`Cleared ${result?.removed ?? 0} releases from blocklist`);
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to clear blocklist'));
    } finally {
      this.bulkBlocklistBusy = false;
    }
  }

  isBlocklistRemoving(id: number, library?: string): boolean {
    return Boolean(
      this.removingBlocklistKeys[itemRowKey(library ?? 'any', id)] ||
      this.removingBlocklistKeys[itemRowKey('any', id)],
    );
  }

  // =========================================================================
  // Wanted (Missing & Cutoff Unmet)
  // =========================================================================

  async fetchWantedMissing(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<WantedListDto>('/api/arr/wanted/missing');
      this.wantedMissing = data.items;
    } catch (err) {
      this.error = sanitizeEmbeddedError(
        err,
        'Could not load missing monitored titles. Click Refresh to retry.',
      );
    } finally {
      this.loading = false;
    }
  }

  async fetchWantedCutoff(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<WantedListDto>('/api/arr/wanted/cutoff');
      this.wantedCutoff = data.items;
    } catch (err) {
      this.error = sanitizeEmbeddedError(
        err,
        'Could not load cutoff-unmet titles. Click Refresh to retry.',
      );
    } finally {
      this.loading = false;
    }
  }

  async fetchAllWanted(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const [missing, cutoff] = await Promise.all([
        api.get<WantedListDto>('/api/arr/wanted/missing'),
        api.get<WantedListDto>('/api/arr/wanted/cutoff'),
      ]);
      this.wantedMissing = missing.items;
      this.wantedCutoff = cutoff.items;
    } catch (err) {
      this.error = sanitizeEmbeddedError(
        err,
        'Could not load wanted titles from the embedded catalog. Click Refresh to retry.',
      );
    } finally {
      this.loading = false;
    }
  }

  async searchWanted(cutoff: boolean): Promise<void> {
    this.wantedSearching = cutoff ? 'cutoff' : 'missing';
    try {
      const body: WantedSearchRequest = { cutoff };
      const ticket = await api.post<AdminCommandDto>('/api/arr/wanted/search', body);
      const label = cutoff ? 'Cutoff-unmet upgrade search' : 'Missing-release search';
      toasts.success(`${label} queued (${ticket.id})`);
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to start wanted search'));
    } finally {
      this.wantedSearching = null;
    }
  }

  // =========================================================================
  // Automation Tasks
  // =========================================================================

  async fetchTasks(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<TaskListDto>('/api/arr/tasks');
      this.tasks = deduplicateScheduledTasks(data.items);
    } catch (err) {
      this.error = sanitizeEmbeddedError(
        err,
        'Could not load embedded automation tasks. Click Refresh to retry.',
      );
    } finally {
      this.loading = false;
    }
  }

  private resolveWireTaskName(taskName: string): string {
    const trimmed = taskName.trim();
    if (this.tasks.some((t) => t.name === trimmed)) return trimmed;
    const canonical = canonicalAutomationJobKey(trimmed);
    if (canonical) {
      const matched = this.tasks.find((t) => canonicalAutomationJobKey(t.name) === canonical);
      if (matched) return matched.name;
    }
    return trimmed;
  }

  async runTask(taskName: string): Promise<void> {
    const wireName = this.resolveWireTaskName(taskName);
    const canonical = canonicalAutomationJobKey(wireName) ?? wireName;
    this.runningTasks = { ...this.runningTasks, [canonical]: true, [wireName]: true };
    try {
      const body: RunTaskRequest = { task_name: wireName };
      const ticket = await api.post<AdminCommandDto>('/api/arr/tasks/run', body);
      const meta = getAutomationJobMeta(wireName);
      const label = meta ? meta.title : wireName;
      toasts.success(`${label} triggered (${ticket.id})`);
      await this.fetchTasks();
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, `Failed to run task "${taskName}"`));
    } finally {
      const next = { ...this.runningTasks };
      delete next[canonical];
      delete next[wireName];
      this.runningTasks = next;
    }
  }

  isTaskRunning(taskName: string): boolean {
    const canonical = canonicalAutomationJobKey(taskName);
    return Boolean(
      this.runningTasks[taskName] || (canonical ? this.runningTasks[canonical] : false),
    );
  }

  // =========================================================================
  // System
  // =========================================================================

  async fetchDiskSpace(): Promise<void> {
    try {
      const data = await api.get<DiskSpaceListDto>('/api/arr/disk-space');
      this.diskSpace = data.items;
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to load disk space'));
    }
  }

  async fetchHealth(): Promise<void> {
    try {
      const data = await api.get<HealthListDto>('/api/arr/health');
      this.health = data.items;
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to load health checks'));
    }
  }

  async fetchStatus(): Promise<void> {
    try {
      const data = await api.get<InstanceStatusListDto>('/api/arr/status');
      this.status = data.items;
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to load engine status'));
    }
  }

  // =========================================================================
  // Config: Root Folders
  // =========================================================================

  async fetchRootFolders(): Promise<void> {
    this.loading = true;
    try {
      this.rootFolders = await api.get<RootFolderDto[]>('/api/arr/config/root-folders');
    } catch (err) {
      this.error = sanitizeEmbeddedError(err, 'Failed to load root folders');
    } finally {
      this.loading = false;
    }
  }

  async addRootFolder(path: string): Promise<void> {
    try {
      const body: AddRootFolderRequest = { path };
      await api.post('/api/arr/config/root-folders', body);
      toasts.success('Root folder added');
      await this.fetchRootFolders();
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to add root folder'));
    }
  }

  async removeRootFolder(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/config/root-folders/${id}`);
      this.rootFolders = this.rootFolders.filter((f) => f.id !== id);
      toasts.success('Root folder removed');
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to remove root folder'));
    }
  }

  // =========================================================================
  // Config: Quality Profiles
  // =========================================================================

  async fetchQualityProfiles(): Promise<void> {
    this.loading = true;
    try {
      this.qualityProfiles = await api.get<QualityProfileDto[]>('/api/arr/config/quality-profiles');
    } catch (err) {
      this.error = sanitizeEmbeddedError(err, 'Failed to load quality profiles');
    } finally {
      this.loading = false;
    }
  }

  async saveQualityProfile(profile: QualityProfileDto): Promise<void> {
    try {
      if (profile.id === 0) {
        await api.post('/api/arr/config/quality-profiles', profile);
      } else {
        await api.put(`/api/arr/config/quality-profiles/${profile.id}`, profile);
      }
      toasts.success('Quality profile saved');
      await this.fetchQualityProfiles();
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to save quality profile'));
    }
  }

  async removeQualityProfile(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/config/quality-profiles/${id}`);
      this.qualityProfiles = this.qualityProfiles.filter((p) => p.id !== id);
      toasts.success('Quality profile removed');
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to remove quality profile'));
    }
  }

  // =========================================================================
  // Config: Delay Profiles
  // =========================================================================

  async fetchDelayProfiles(): Promise<void> {
    this.loading = true;
    try {
      this.delayProfiles = await api.get<DelayProfileDto[]>('/api/arr/config/delay-profiles');
    } catch (err) {
      this.error = sanitizeEmbeddedError(err, 'Failed to load delay profiles');
    } finally {
      this.loading = false;
    }
  }

  async saveDelayProfile(profile: DelayProfileDto): Promise<void> {
    try {
      if (profile.id === 0) {
        await api.post('/api/arr/config/delay-profiles', profile);
      } else {
        await api.put(`/api/arr/config/delay-profiles/${profile.id}`, profile);
      }
      toasts.success('Delay profile saved');
      await this.fetchDelayProfiles();
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to save delay profile'));
    }
  }

  async removeDelayProfile(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/config/delay-profiles/${id}`);
      this.delayProfiles = this.delayProfiles.filter((p) => p.id !== id);
      toasts.success('Delay profile removed');
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to remove delay profile'));
    }
  }

  // =========================================================================
  // Config: Tags
  // =========================================================================

  async fetchTags(): Promise<void> {
    this.loading = true;
    try {
      this.tags = await api.get<TagDto[]>('/api/arr/config/tags');
    } catch (err) {
      this.error = sanitizeEmbeddedError(err, 'Failed to load tags');
    } finally {
      this.loading = false;
    }
  }

  async saveTag(tag: TagDto): Promise<void> {
    try {
      const body: SaveTagRequest = { label: tag.label };
      if (tag.id === 0) {
        await api.post('/api/arr/config/tags', body);
      } else {
        await api.put(`/api/arr/config/tags/${tag.id}`, body);
      }
      toasts.success('Tag saved');
      await this.fetchTags();
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to save tag'));
    }
  }

  async removeTag(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/config/tags/${id}`);
      this.tags = this.tags.filter((t) => t.id !== id);
      toasts.success('Tag removed');
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to remove tag'));
    }
  }

  // =========================================================================
  // Config: Collections
  // =========================================================================

  async fetchCollections(): Promise<void> {
    this.loading = true;
    try {
      this.collections = await api.get<CollectionDto[]>('/api/arr/config/collections');
    } catch (err) {
      this.error = sanitizeEmbeddedError(err, 'Failed to load collections');
    } finally {
      this.loading = false;
    }
  }

  async saveCollection(collection: CollectionDto): Promise<void> {
    try {
      await api.put(`/api/arr/config/collections/${collection.id}`, collection);
      toasts.success('Collection saved');
      await this.fetchCollections();
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to save collection'));
    }
  }

  async bulkUpdateCollections(ids: number[]): Promise<void> {
    try {
      const body: BulkCollectionRequest = { ids };
      await api.put('/api/arr/config/collections', body);
      toasts.success('Collections updated');
      await this.fetchCollections();
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to update collections'));
    }
  }

  // =========================================================================
  // Global Background Auto-Grab Gate (`/api/settings/library`)
  // =========================================================================

  async fetchAutoGrab(): Promise<void> {
    try {
      const data = await api.get<{ auto_grab_enabled?: boolean }>('/api/settings/library');
      this.autoGrabEnabled = Boolean(data.auto_grab_enabled);
    } catch {
      // Keep default false on transient failure so UI never misleads as active.
    }
  }

  async setAutoGrabEnabled(enabled: boolean): Promise<void> {
    if (this.autoGrabBusy) return;
    this.autoGrabBusy = true;
    try {
      const current = await api.get<Record<string, unknown>>('/api/settings/library');
      const saved = await api.put<{ auto_grab_enabled?: boolean }>('/api/settings/library', {
        ...current,
        auto_grab_enabled: enabled,
      });
      this.autoGrabEnabled = Boolean(saved.auto_grab_enabled);
      toasts.success(
        this.autoGrabEnabled
          ? 'Background Auto-Grab enabled.'
          : 'Background Auto-Grab paused. Manual searches still work.',
      );
    } catch (err) {
      toasts.error(sanitizeEmbeddedError(err, 'Failed to update Auto-Grab setting'));
    } finally {
      this.autoGrabBusy = false;
    }
  }
}

export default new ArrAdminStore();
