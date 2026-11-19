/**
 * Arr Admin Store (M7-14).
 *
 * Covers queue, history, blocklist, wanted, tasks, disk-space, health, status,
 * and config (root-folders, quality/delay profiles, tags, collections).
 *
 * No WebSocket topics exist for arr data — queue page polls; other pages
 * load on mount with a manual refresh.
 */

import { api } from '$lib/api/client';
import { toasts } from './toasts';
import type { QueueListDto } from '$lib/api/generated/QueueListDto';
import type { QueueItemDto } from '$lib/api/generated/QueueItemDto';
import type { HistoryListDto } from '$lib/api/generated/HistoryListDto';
import type { BlocklistDto } from '$lib/api/generated/BlocklistDto';
import type { WantedListDto } from '$lib/api/generated/WantedListDto';
import type { TaskListDto } from '$lib/api/generated/TaskListDto';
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

// ============================================================================
// Store
// ============================================================================

class ArrAdminStore {
  // -- data -----------------------------------------------------------------
  queue = $state<QueueItemDto[]>([]);
  history = $state<HistoryListDto['items']>([]);
  blocklist = $state<BlocklistDto['items']>([]);
  wantedMissing = $state<WantedListDto['items']>([]);
  wantedCutoff = $state<WantedListDto['items']>([]);
  tasks = $state<TaskListDto['items']>([]);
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

  // =========================================================================
  // Queue
  // =========================================================================

  async fetchQueue(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<QueueListDto>('/api/arr/queue');
      this.queue = data.items;
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load queue';
    } finally {
      this.loading = false;
    }
  }

  async removeQueueItem(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/queue/${id}`);
      this.queue = this.queue.filter((q) => q.id !== id);
      toasts.success('Queue item removed');
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to remove queue item');
    }
  }

  async grabQueueItem(id: number): Promise<void> {
    try {
      await api.post<InstanceActionResultDto>(`/api/arr/queue/grab/${id}`);
      toasts.success('Queue item grabbed');
      await this.fetchQueue();
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to grab queue item');
    }
  }

  async sweepQueue(): Promise<void> {
    try {
      const result = await api.post<SweepResultDto>('/api/arr/queue/sweep');
      toasts.success(`Swept ${result.removed} items from queue`);
      await this.fetchQueue();
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to sweep queue');
    }
  }

  // =========================================================================
  // History
  // =========================================================================

  async fetchHistory(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<HistoryListDto>('/api/arr/history');
      this.history = data.items;
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load history';
    } finally {
      this.loading = false;
    }
  }

  async markFailed(id: number): Promise<void> {
    try {
      await api.post<InstanceActionResultDto>(`/api/arr/history/${id}/failed`);
      toasts.success('Marked as failed');
      await this.fetchHistory();
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to mark as failed');
    }
  }

  // =========================================================================
  // Blocklist
  // =========================================================================

  async fetchBlocklist(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<BlocklistDto>('/api/arr/blocklist');
      this.blocklist = data.items;
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load blocklist';
    } finally {
      this.loading = false;
    }
  }

  async removeBlocklistItem(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/blocklist/${id}`);
      this.blocklist = this.blocklist.filter((b) => b.id !== id);
      toasts.success('Blocklist item removed');
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to remove blocklist item');
    }
  }

  async clearBlocklist(): Promise<void> {
    try {
      const result = await api.del<SweepResultDto>('/api/arr/blocklist');
      toasts.success(`Cleared ${result?.removed ?? 0} items from blocklist`);
      this.blocklist = [];
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to clear blocklist');
    }
  }

  // =========================================================================
  // Wanted
  // =========================================================================

  async fetchWantedMissing(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<WantedListDto>('/api/arr/wanted/missing');
      this.wantedMissing = data.items;
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load wanted (missing)';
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
      this.error = err instanceof Error ? err.message : 'Failed to load wanted (cutoff)';
    } finally {
      this.loading = false;
    }
  }

  async searchWanted(cutoff: boolean): Promise<void> {
    try {
      const body: WantedSearchRequest = { cutoff };
      const ticket = await api.post<AdminCommandDto>('/api/arr/wanted/search', body);
      toasts.success(`Search started (${ticket.id})`);
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to start search');
    }
  }

  // =========================================================================
  // Tasks
  // =========================================================================

  async fetchTasks(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      const data = await api.get<TaskListDto>('/api/arr/tasks');
      this.tasks = data.items;
    } catch (err) {
      this.error = err instanceof Error ? err.message : 'Failed to load tasks';
    } finally {
      this.loading = false;
    }
  }

  async runTask(taskName: string): Promise<void> {
    try {
      const body: RunTaskRequest = { task_name: taskName };
      const ticket = await api.post<AdminCommandDto>('/api/arr/tasks/run', body);
      toasts.success(`Task "${taskName}" started (${ticket.id})`);
      await this.fetchTasks();
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to run task');
    }
  }

  // =========================================================================
  // System
  // =========================================================================

  async fetchDiskSpace(): Promise<void> {
    try {
      const data = await api.get<DiskSpaceListDto>('/api/arr/disk-space');
      this.diskSpace = data.items;
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to load disk space');
    }
  }

  async fetchHealth(): Promise<void> {
    try {
      const data = await api.get<HealthListDto>('/api/arr/health');
      this.health = data.items;
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to load health');
    }
  }

  async fetchStatus(): Promise<void> {
    try {
      const data = await api.get<InstanceStatusListDto>('/api/arr/status');
      this.status = data.items;
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to load status');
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
      this.error = err instanceof Error ? err.message : 'Failed to load root folders';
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
      toasts.error(err instanceof Error ? err.message : 'Failed to add root folder');
    }
  }

  async removeRootFolder(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/config/root-folders/${id}`);
      this.rootFolders = this.rootFolders.filter((f) => f.id !== id);
      toasts.success('Root folder removed');
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to remove root folder');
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
      this.error = err instanceof Error ? err.message : 'Failed to load quality profiles';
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
      toasts.error(err instanceof Error ? err.message : 'Failed to save quality profile');
    }
  }

  async removeQualityProfile(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/config/quality-profiles/${id}`);
      this.qualityProfiles = this.qualityProfiles.filter((p) => p.id !== id);
      toasts.success('Quality profile removed');
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to remove quality profile');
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
      this.error = err instanceof Error ? err.message : 'Failed to load delay profiles';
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
      toasts.error(err instanceof Error ? err.message : 'Failed to save delay profile');
    }
  }

  async removeDelayProfile(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/config/delay-profiles/${id}`);
      this.delayProfiles = this.delayProfiles.filter((p) => p.id !== id);
      toasts.success('Delay profile removed');
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to remove delay profile');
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
      this.error = err instanceof Error ? err.message : 'Failed to load tags';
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
      toasts.error(err instanceof Error ? err.message : 'Failed to save tag');
    }
  }

  async removeTag(id: number): Promise<void> {
    try {
      await api.del(`/api/arr/config/tags/${id}`);
      this.tags = this.tags.filter((t) => t.id !== id);
      toasts.success('Tag removed');
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to remove tag');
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
      this.error = err instanceof Error ? err.message : 'Failed to load collections';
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
      toasts.error(err instanceof Error ? err.message : 'Failed to save collection');
    }
  }

  async bulkUpdateCollections(ids: number[]): Promise<void> {
    try {
      const body: BulkCollectionRequest = { ids };
      await api.put('/api/arr/config/collections', body);
      toasts.success('Collections updated');
      await this.fetchCollections();
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Failed to update collections');
    }
  }
}

export default new ArrAdminStore();
