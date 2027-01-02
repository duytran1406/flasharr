/**
 * Dubbing handover modal state, on-demand status probe cache, and WS `'dubbing'`
 * realtime subscription (zero background polling).
 */

import {
  cancelDubbingBatch,
  classifyBatchPhase,
  expandDubbingScope,
  fetchDubbingBatch,
  fetchDubbingBatches,
  fetchDubbingHealth,
  fetchDubbingSettings,
  findConflictingActiveBatch,
  formatDubbingApiError,
  getJobDetail,
  isTerminalDubbingStatus,
  listJobs,
  parseProbeStatusResponse,
  probeDubbingStatus,
  reorderDubbingBatches,
  reorderDubbingBatchJobs,
  type DubbingBatchPhase,
  type DubbingBatchRecord,
  type DubbingGateInfo,
  type DubbingHandoverContext,
  type DubbingHealthResponse,
  type DubbingJobDetail,
  type DubbingJobRecord,
  type DubbingOptionsOverride,
  type DubbingPathProbeInfo,
  type DubbingScope,
  type DubbingStageLogEntry,
} from '$lib/api/dubbing';
import {
  batchIdOf,
  formatStageLabel,
  jobIdOf,
  reconcileBatchesWithJobs,
} from '$lib/components/dubbing/dubbingManagementHelpers';
import type { EventItem } from '$lib/api/generated/EventItem';
import { realtime, type TopicHandlers } from '$lib/api/socket';
import { capabilities } from '$lib/stores/capabilities.svelte';
import { toasts } from '$lib/stores/toasts';

const HYDRATE_ON_STATUSES = new Set([
  'awaiting_approval',
  'held',
  'needs_media_recheck',
  'needs_auto_recheck',
  'needs_casting_review',
  'needs_studio_review',
  'needs_gpu',
  'needs_tts_reconciliation',
  'needs_publish_recheck',
  'completed',
  'published',
  'failed',
  'cancelled',
]);

const PROBE_CHUNK_SIZE = 60;
const PROBE_COALESCE_MS = 30;
const MANAGEMENT_REFRESH_DEBOUNCE_MS = 600;
const BATCHES_REFRESH_MIN_INTERVAL_MS = 1500;
const DETAIL_REFRESH_MIN_INTERVAL_MS = 3000;
const HEALTH_REFRESH_MIN_INTERVAL_MS = 10_000;
const HEALTH_SILENT_GRACE_MS = 15_000;

export type DubbingQueueFilter =
  | 'all'
  | 'active'
  | 'waiting'
  | 'paused_action'
  | 'completed'
  | 'failed';

export interface DubbingLiveEvent {
  event_type: string;
  batch_id: string | null;
  job_id: string | null;
  status: string | null;
  progress: number | null;
  label: string | null;
  message: string | null;
  error: string | null;
  payload: Record<string, unknown>;
}

export interface SocketLikeSubscribe {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}

export interface SubtitleHubMissingEpisode {
  fileId?: number | null;
  canonicalPath?: string | null;
  season?: number | null;
  episode?: number | null;
  label?: string;
}

export interface SubtitleHubDubbingScope {
  scope: DubbingScope;
  scopeRef: string;
  fallbackTitle: string;
  fileId?: number | null;
}

export interface SubtitleHubTarget {
  title: string;
  fileId?: number | null;
  movieId?: number | null;
  tmdbId?: number | null;
  seriesId?: number | null;
  season?: number | null;
  episode?: number | null;
  hasFile?: boolean;
  canonicalPath?: string | null;
  mediaType?: 'tv' | 'movie' | string | null;
  seasonMissingEpisodes?: SubtitleHubMissingEpisode[];
  initialTab?: 'tracks' | 'ai' | 'archive';
  dubbingScope?: SubtitleHubDubbingScope | null;
  onChanged?: () => void;
}

export class DubbingStore {
  modalOpen = $state(false);
  subtitleHubOpen = $state(false);
  subtitleHubTarget = $state<SubtitleHubTarget | null>(null);
  subtitleHubReturnToWizard = $state(false);
  subtitleHubReturnRevision = $state(0);
  expanding = $state(false);
  expandError = $state<string | null>(null);
  context = $state<DubbingHandoverContext | null>(null);
  initialStep = $state<number>(1);

  activeBatchId = $state<string | null>(null);
  activeBatch = $state<Record<string, unknown> | null>(null);
  conflictingBatch = $state<Record<string, unknown> | null>(null);
  resumedExisting = $state(false);
  cancelling = $state(false);
  sessionRevision = $state(0);
  liveByJobId = $state<Record<string, DubbingLiveEvent>>({});
  activityLogByJobId = $state<Record<string, DubbingStageLogEntry[]>>({});
  lastEvent = $state<DubbingLiveEvent | null>(null);
  lastEventAt = $state<number | null>(null);
  connectionState = $state<'connected' | 'disconnected' | 'reconnecting' | 'unknown'>('unknown');
  connectionMessage = $state<string | null>(null);

  probeStatusByPath = $state<Record<string, string>>({});
  probeInfoByPath = $state<Record<string, DubbingPathProbeInfo>>({});
  activePhaseByPath = $state<Record<string, { batchId: string; phase: DubbingBatchPhase }>>({});

  // Management page state (/dubbing)
  health = $state<DubbingHealthResponse | null>(null);
  healthError = $state<string | null>(null);
  dubbingPublicUrl = $state<string | null>(null);
  batches = $state<DubbingBatchRecord[]>([]);
  batchesLoading = $state(false);
  queueReorderPending = $state(false);
  lastSyncedAt = $state<number | null>(null);
  filter = $state<DubbingQueueFilter>('all');
  search = $state('');
  expandedBatches = $state<Set<string>>(new Set());
  modalMode = $state<'handover' | 'inspector' | 'wizard' | 'tracker'>('handover');
  selectedDetailJobId = $state<string | null>(null);
  selectedJobDetail = $state<DubbingJobDetail | null>(null);
  selectedJobLoading = $state(false);
  selectedJobError = $state<string | null>(null);
  reviewJobId = $state<string | null>(null);
  runtimeSettingsOpen = $state(false);
  managementMounted = $state(false);
  optionsOverrideByJobId = $state<Record<string, DubbingOptionsOverride>>({});
  optionsOverrideByBatchId = $state<Record<string, DubbingOptionsOverride>>({});
  gateInfoByJobId = $state<Record<string, DubbingGateInfo>>({});

  private unsubscribeWs: (() => void) | null = null;
  private socketOverride: SocketLikeSubscribe | null = null;
  private pendingProbePaths = new Set<string>();
  private inFlightProbePaths = new Set<string>();
  private probeFlushTimer: ReturnType<typeof setTimeout> | null = null;
  private managementRefreshTimer: ReturnType<typeof setTimeout> | null = null;
  private lastDetailRefreshAt = 0;
  private lastBatchesRefreshAt = 0;
  private lastHealthRefreshAt = 0;
  private inFlightActiveSync: Promise<void> | null = null;
  private trackedBackgroundJobs = new Map<
    string,
    {
      toastId: string;
      jobId: string | null;
      batchId: string | null;
      title: string;
      lastStatus: string;
      onOpen: () => void;
    }
  >();

  isAvailable(): boolean {
    return capabilities.has('dubbing');
  }

  get uiMode(): 'wizard' | 'tracker' {
    if (this.modalMode === 'tracker' || this.modalMode === 'inspector' || this.resumedExisting) {
      return 'tracker';
    }
    return 'wizard';
  }

  get activeSurface(): 'none' | 'subtitle' | 'wizard' | 'tracker' {
    if (this.subtitleHubOpen && this.subtitleHubTarget) return 'subtitle';
    if (this.modalOpen && this.uiMode === 'tracker') return 'tracker';
    if (this.modalOpen) return 'wizard';
    return 'none';
  }

  private clearSubtitleHub(): void {
    this.subtitleHubOpen = false;
    this.subtitleHubTarget = null;
    this.subtitleHubReturnToWizard = false;
  }

  openSubtitleHub(
    target: SubtitleHubTarget,
    options?: { returnToWizard?: boolean },
  ): void {
    this.subtitleHubTarget = target;
    this.subtitleHubReturnToWizard = Boolean(
      options?.returnToWizard && this.modalOpen && this.uiMode !== 'tracker',
    );
    this.subtitleHubOpen = true;
  }

  returnToWizardFromSubtitleHub(): void {
    this.clearSubtitleHub();
    this.subtitleHubReturnRevision += 1;
  }

  closeSubtitleHub(): void {
    if (this.subtitleHubReturnToWizard) {
      this.returnToWizardFromSubtitleHub();
      return;
    }
    this.clearSubtitleHub();
  }

  async openJobFromSubtitleHub(jobId: string): Promise<void> {
    this.clearSubtitleHub();
    await this.openJobInspector(jobId);
  }

  async handoverSubtitleHubToDubbing(): Promise<void> {
    const scope = this.subtitleHubTarget?.dubbingScope ?? null;
    this.clearSubtitleHub();
    if (!scope) return;
    await this.openForScope(scope.scope, scope.scopeRef, scope.fallbackTitle, {
      fileId: scope.fileId ?? null,
    });
  }

  openWizard(ctx: DubbingHandoverContext, socket?: SocketLikeSubscribe): void {
    this.openHandover(ctx, socket);
    this.modalMode = 'wizard';
  }

  openTracker(batchOrJob: Record<string, unknown>, socket?: SocketLikeSubscribe): void {
    if (Array.isArray(batchOrJob.jobs) || typeof batchOrJob.batch_id === 'string') {
      this.openExistingBatch(batchOrJob, 4, socket);
      this.modalMode = 'tracker';
      return;
    }
    const jobId =
      typeof batchOrJob.job_id === 'string'
        ? batchOrJob.job_id
        : typeof batchOrJob.id === 'string'
          ? batchOrJob.id
          : '';
    if (jobId) {
      void this.openJobInspector(jobId, socket);
      this.modalMode = 'tracker';
    }
  }

  openHandover(ctx: DubbingHandoverContext, socket?: SocketLikeSubscribe): void {
    this.clearSubtitleHub();
    this.modalMode = 'handover';
    this.selectedDetailJobId = null;
    this.selectedJobDetail = null;
    this.selectedJobError = null;
    this.selectedJobLoading = false;
    this.context = ctx;
    this.expandError = null;
    this.expanding = false;
    this.resumedExisting = false;
    this.cancelling = false;
    this.initialStep = 1;
    this.sessionRevision += 1;
    this.modalOpen = true;
    this.startLiveSubscription(socket);
  }

  openExistingBatch(batch: Record<string, unknown>, startStep = 4, socket?: SocketLikeSubscribe): void {
    this.clearSubtitleHub();
    this.modalMode = 'handover';
    const batchId =
      typeof batch.batch_id === 'string'
        ? batch.batch_id
        : typeof batch.id === 'string'
          ? batch.id
          : null;
    const rawScope = String(batch.scope ?? 'episode');
    const scope: DubbingScope =
      rawScope === 'movie' ||
      rawScope === 'episode' ||
      rawScope === 'season' ||
      rawScope === 'series' ||
      rawScope === 'collection'
        ? rawScope
        : 'episode';
    this.activeBatchId = batchId;
    this.activeBatch = batch;
    this.resumedExisting = true;
    this.cancelling = false;
    const jobs = Array.isArray(batch.jobs) ? batch.jobs : [];
    const first = jobs[0] && typeof jobs[0] === 'object' ? (jobs[0] as DubbingJobRecord) : null;
    const firstJobId = first ? jobIdOf(first) : '';
    this.selectedDetailJobId = firstJobId || null;
    this.selectedJobDetail = first ? ({ ...first } as DubbingJobDetail) : null;
    this.selectedJobError = null;
    this.selectedJobLoading = false;
    this.context = {
      scope,
      scope_ref: String(batch.scope_ref ?? batchId ?? ''),
      title: String(batch.title ?? batchId ?? 'Dubbing Batch'),
      items: [],
    };
    this.initialStep = startStep;
    this.expanding = false;
    this.expandError = null;
    this.sessionRevision += 1;
    this.modalOpen = true;
    this.startLiveSubscription(socket);
    if (firstJobId) {
      void this.refreshSelectedJobDetail();
    }
  }

  async openForScope(
    scope: DubbingScope,
    scopeRef: string,
    fallbackTitle = 'Vietnamese Dub',
    socketOrOptions?:
      | SocketLikeSubscribe
      | {
          fileId?: number | null;
          socket?: SocketLikeSubscribe;
        },
  ): Promise<void> {
    this.clearSubtitleHub();
    const isOptions =
      socketOrOptions !== undefined && typeof (socketOrOptions as SocketLikeSubscribe).subscribe !== 'function';
    const fileId = isOptions
      ? ((socketOrOptions as { fileId?: number | null }).fileId ?? null)
      : null;
    const socket = isOptions
      ? (socketOrOptions as { socket?: SocketLikeSubscribe }).socket
      : (socketOrOptions as SocketLikeSubscribe | undefined);

    this.modalMode = 'wizard';
    this.modalOpen = true;
    this.expanding = true;
    this.expandError = null;
    this.initialStep = 1;
    this.activeBatchId = null;
    this.activeBatch = null;
    this.conflictingBatch = null;
    this.selectedDetailJobId = null;
    this.selectedJobDetail = null;
    this.selectedJobError = null;
    this.selectedJobLoading = false;
    this.resumedExisting = false;
    this.cancelling = false;
    this.liveByJobId = {};
    this.context = {
      scope,
      scope_ref: scopeRef,
      title: fallbackTitle,
      items: [],
    };
    this.startLiveSubscription(socket);
    try {
      const expanded = await expandDubbingScope(scope, scopeRef);
      const resolvedContext: DubbingHandoverContext =
        fileId !== null && fileId > 0
          ? (() => {
              const matched = expanded.items.filter((item) => Number(item.library_file_id) === fileId);
              return {
                ...expanded,
                title: fallbackTitle || expanded.title,
                items: matched.length > 0 ? matched : expanded.items,
              };
            })()
          : expanded;

      this.context = resolvedContext;

      const listRes = await fetchDubbingBatches(50).catch(() => null);
      const batches = Array.isArray(listRes?.batches)
        ? (listRes.batches as Record<string, unknown>[])
        : [];
      const conflict = findConflictingActiveBatch(batches, resolvedContext);
      if (conflict) {
        const conflictId =
          typeof conflict.id === 'string'
            ? conflict.id
            : typeof conflict.batch_id === 'string'
              ? conflict.batch_id
              : '';
        const fullBatch = conflictId
          ? await fetchDubbingBatch(conflictId).catch(() => conflict)
          : conflict;
        this.conflictingBatch = fullBatch;
      }
      this.sessionRevision += 1;
    } catch (err) {
      this.expandError =
        err instanceof Error ? err.message : 'Could not expand media scope from library.';
    } finally {
      this.expanding = false;
    }
  }

  trackConflictingBatch(): void {
    const conflict = this.conflictingBatch;
    if (!conflict) return;
    this.conflictingBatch = null;
    this.openTracker(conflict);
  }

  dismissConflictingBatch(): void {
    this.conflictingBatch = null;
  }

  async cancelActiveBatch(restart = false): Promise<boolean> {
    const batchId = this.activeBatchId;
    if (!batchId) return false;
    this.cancelling = true;
    try {
      await cancelDubbingBatch(batchId);
      this.activeBatchId = null;
      this.activeBatch = null;
      this.resumedExisting = false;
      this.liveByJobId = {};
      if (restart) {
        this.sessionRevision += 1;
      }
      return true;
    } finally {
      this.cancelling = false;
    }
  }

  async refreshActiveBatch(): Promise<Record<string, unknown> | null> {
    if (!this.activeBatchId) return null;
    const batch = await fetchDubbingBatch(this.activeBatchId);
    this.activeBatch = batch;
    return batch;
  }

  closeModal(): void {
    this.clearSubtitleHub();
    this.modalOpen = false;
    this.conflictingBatch = null;
    this.activeBatch = null;
    this.activeBatchId = null;
    this.selectedDetailJobId = null;
    this.selectedJobDetail = null;
    this.selectedJobError = null;
    this.selectedJobLoading = false;
    this.maybeStopLiveSubscription();
  }

  closeHandover(): void {
    this.closeModal();
  }

  private maybeStopLiveSubscription(): void {
    if (!this.managementMounted && !this.modalOpen && this.trackedBackgroundJobs.size === 0) {
      this.stopLiveSubscription();
    }
  }

  trackBackgroundJob(info: {
    jobId: string | null;
    batchId: string | null;
    title: string;
    status: string;
    progress?: number | null;
    onOpen?: () => void;
  }): string | null {
    const key = (info.jobId ?? info.batchId ?? '').trim();
    if (!key) return null;
    const href = info.jobId
      ? `/dubbing?job=${encodeURIComponent(info.jobId)}`
      : '/dubbing';
    const statusLabel = formatStageLabel(info.status);
    const pctLine =
      info.progress != null && Number.isFinite(info.progress)
        ? `Progress: ${Math.round(Math.max(0, Math.min(1, info.progress)) * 100)}%`
        : null;
    const details = [
      `Target: ${info.title}`,
      `Status: ${statusLabel}`,
      pctLine,
      info.jobId ? `Job ID: ${info.jobId}` : null,
      info.batchId ? `Batch ID: ${info.batchId}` : null,
      `Page: ${href}`,
    ]
      .filter(Boolean)
      .join('\n');

    const reopen =
      info.onOpen ??
      (() => {
        if (info.jobId) void this.openJobInspector(info.jobId);
        else if (this.activeBatch) this.openExistingBatch(this.activeBatch);
      });

    const existing = this.trackedBackgroundJobs.get(key);
    if (existing) {
      existing.lastStatus = info.status;
      existing.onOpen = reopen;
      toasts.update(existing.toastId, {
        status: statusLabel,
        href,
        details,
        onClick: reopen,
      });
      this.startLiveSubscription();
      return existing.toastId;
    }

    const toastId = toasts.info(
      `Started dubbing ${info.title}. Track live progress in Dubbing.`,
      {
        title: 'Dubbing queued',
        status: statusLabel,
        href,
        actionLabel: 'Track',
        duration: 6000,
        details,
        onClick: reopen,
      },
    );
    this.trackedBackgroundJobs.set(key, {
      toastId,
      jobId: info.jobId,
      batchId: info.batchId,
      title: info.title,
      lastStatus: info.status,
      onOpen: reopen,
    });
    this.startLiveSubscription();
    return toastId;
  }

  mountManagement(socket?: SocketLikeSubscribe): () => void {
    this.managementMounted = true;
    this.startLiveSubscription(socket);
    return () => {
      this.managementMounted = false;
      if (this.managementRefreshTimer) {
        clearTimeout(this.managementRefreshTimer);
        this.managementRefreshTimer = null;
      }
      this.maybeStopLiveSubscription();
    };
  }

  async loadPublicUrl(): Promise<string | null> {
    try {
      const cfg = await fetchDubbingSettings();
      const url = typeof cfg?.url === 'string' && cfg.url.trim() ? cfg.url.trim() : null;
      if (url) this.dubbingPublicUrl = url;
      return url;
    } catch {
      return this.dubbingPublicUrl;
    }
  }

  async refreshHealth(silent = false): Promise<DubbingHealthResponse | null> {
    this.lastHealthRefreshAt = Date.now();
    try {
      const h = await fetchDubbingHealth();
      this.health = h;
      this.healthError = null;
      if (!this.dubbingPublicUrl) {
        void this.loadPublicUrl();
      }
      return h;
    } catch (err) {
      const recentStreamActivity =
        silent &&
        this.health !== null &&
        this.lastEventAt !== null &&
        Date.now() - this.lastEventAt < HEALTH_SILENT_GRACE_MS;
      if (!recentStreamActivity) {
        this.healthError = formatDubbingApiError(err, 'Dubarr did not respond.');
      }
      return null;
    }
  }

  async refreshBatches(
    limit = 50,
    jobType: 'all' | 'dub' | 'sub' = 'all',
  ): Promise<DubbingBatchRecord[]> {
    this.lastBatchesRefreshAt = Date.now();
    this.batchesLoading = true;
    try {
      const jobsLimit = Math.min(500, Math.max(limit * 4, 500));
      const [batchesRes, jobsRes] = await Promise.allSettled([
        fetchDubbingBatches(limit),
        listJobs({ limit: jobsLimit, job_type: jobType === 'all' ? undefined : jobType }),
      ]);

      const rawBatches =
        batchesRes.status === 'fulfilled'
          ? (Array.isArray(batchesRes.value.batches)
              ? batchesRes.value.batches
              : Array.isArray(batchesRes.value.items)
                ? batchesRes.value.items
                : []
            ).filter((item): item is DubbingBatchRecord => Boolean(item && typeof item === 'object'))
          : null;

      const liveJobs =
        jobsRes.status === 'fulfilled'
          ? (Array.isArray(jobsRes.value.jobs)
              ? jobsRes.value.jobs
              : Array.isArray(jobsRes.value.items)
                ? jobsRes.value.items
                : []
            ).filter((item): item is DubbingJobRecord => Boolean(item && typeof item === 'object'))
          : null;

      let reconciled: DubbingBatchRecord[] | null = null;
      if (liveJobs !== null) {
        const pruneMissing = jobType === 'all' && liveJobs.length < jobsLimit;
        reconciled = reconcileBatchesWithJobs(rawBatches ?? this.batches, liveJobs, {
          pruneMissing,
        });
      } else if (rawBatches !== null) {
        reconciled = rawBatches.filter((b) => Array.isArray(b.jobs) && b.jobs.length > 0);
      }

      if (reconciled !== null) {
        this.batches = reconciled;
        const aliveJobIds = new Set<string>();
        const aliveBatchIds = new Set<string>();
        for (const b of reconciled) {
          const bId = batchIdOf(b);
          if (bId) aliveBatchIds.add(bId);
          for (const j of Array.isArray(b.jobs) ? b.jobs : []) {
            const jId = jobIdOf(j);
            if (jId) aliveJobIds.add(jId);
          }
        }

        // Prune deleted jobs from liveByJobId unless belonging to an active modal session.
        const nextLive: Record<string, DubbingLiveEvent> = {};
        for (const [jId, ev] of Object.entries(this.liveByJobId)) {
          if (
            aliveJobIds.has(jId) ||
            (this.modalOpen && ev.batch_id && ev.batch_id === this.activeBatchId)
          ) {
            nextLive[jId] = ev;
          }
        }
        this.liveByJobId = nextLive;

        // Prune collapsed/expanded batch IDs that no longer exist.
        const nextExpanded = new Set<string>();
        for (const id of this.expandedBatches) {
          if (aliveBatchIds.has(id)) nextExpanded.add(id);
        }
        this.expandedBatches = nextExpanded;

        // Close inspector cleanly if the open job was deleted externally (for example in miniUI).
        const snapshotExhaustive =
          (rawBatches !== null && rawBatches.length < limit) ||
          (liveJobs !== null && liveJobs.length < jobsLimit);
        if (
          this.selectedDetailJobId &&
          !this.selectedJobLoading &&
          snapshotExhaustive &&
          !aliveJobIds.has(this.selectedDetailJobId)
        ) {
          const removedId = this.selectedDetailJobId;
          this.closeModal();
          toasts.info(`Dubbing job ${removedId} was removed on Dubarr.`);
        }

        this.lastSyncedAt = Date.now();
      }
      return this.batches;
    } catch {
      return this.batches;
    } finally {
      this.batchesLoading = false;
    }
  }

  async refreshSelectedJobDetail(): Promise<DubbingJobDetail | null> {
    const jobId = this.selectedDetailJobId;
    if (!jobId) return null;
    try {
      const detail = await getJobDetail(jobId);
      if (this.selectedDetailJobId === jobId) {
        this.selectedJobDetail = detail;
        this.selectedJobError = null;
        this.lastEventAt = Date.now();
      }
      return detail;
    } catch (err) {
      if (this.selectedDetailJobId === jobId) {
        this.selectedJobError = formatDubbingApiError(err, 'Could not load job details.');
      }
      return null;
    }
  }

  async openJobInspector(jobId: string, socket?: SocketLikeSubscribe): Promise<void> {
    this.clearSubtitleHub();
    this.modalMode = 'inspector';
    this.modalOpen = true;
    this.selectedDetailJobId = jobId;
    this.selectedJobError = null;
    this.expanding = false;
    this.expandError = null;

    // Pre-seed immediately from the cached queue list to avoid an empty-state or stale-batch flash.
    let seededBatch: DubbingBatchRecord | null = null;
    let seededJob: DubbingJobRecord | null = null;
    for (const batch of this.batches) {
      const jobs = Array.isArray(batch.jobs) ? batch.jobs : [];
      const found = jobs.find((j) => jobIdOf(j) === jobId);
      if (found) {
        seededBatch = batch;
        seededJob = found;
        break;
      }
    }
    if (seededBatch && seededJob) {
      this.activeBatch = seededBatch;
      this.activeBatchId = batchIdOf(seededBatch) || null;
      this.selectedJobDetail = { ...seededJob } as DubbingJobDetail;
      this.selectedJobLoading = false;
    } else {
      const currentBatchJobs = Array.isArray(this.activeBatch?.jobs)
        ? (this.activeBatch.jobs as DubbingJobRecord[])
        : [];
      if (!currentBatchJobs.some((j) => jobIdOf(j) === jobId)) {
        this.activeBatch = null;
        this.activeBatchId = null;
      }
      this.selectedJobDetail = null;
      this.selectedJobLoading = true;
    }

    this.startLiveSubscription(socket);
    try {
      const detail = await getJobDetail(jobId);
      if (this.selectedDetailJobId !== jobId) return;
      this.selectedJobDetail = detail;
      const bId =
        typeof detail.batch_id === 'string' && detail.batch_id.trim()
          ? detail.batch_id.trim()
          : null;
      this.context = {
        scope:
          detail.scope === 'movie' ||
          detail.scope === 'episode' ||
          detail.scope === 'season' ||
          detail.scope === 'series' ||
          detail.scope === 'collection'
            ? detail.scope
            : 'episode',
        scope_ref: String(detail.scope_ref ?? bId ?? jobId),
        title: String(detail.label || detail.title || detail.batch_title || jobId),
        items: [],
      };
      if (bId) {
        this.activeBatchId = bId;
        const batch = await fetchDubbingBatch(bId).catch(() => null);
        if (batch && this.selectedDetailJobId === jobId) {
          this.activeBatch = batch;
        }
      }
    } catch (err) {
      if (this.selectedDetailJobId === jobId) {
        this.selectedJobError = formatDubbingApiError(err, 'Could not load job details.');
      }
    } finally {
      if (this.selectedDetailJobId === jobId) {
        this.selectedJobLoading = false;
      }
    }
  }

  closeJobInspector(): void {
    this.closeModal();
  }

  openCueReview(jobId: string): void {
    this.reviewJobId = jobId;
  }

  closeCueReview(): void {
    this.reviewJobId = null;
  }

  toggleBatchExpanded(batchId: string): void {
    const next = new Set(this.expandedBatches);
    if (next.has(batchId)) next.delete(batchId);
    else next.add(batchId);
    this.expandedBatches = next;
  }

  expandAllBatches(): void {
    const next = new Set<string>();
    for (const batch of this.batches) {
      const id = String(batch.batch_id ?? batch.id ?? '').trim();
      const jobs = Array.isArray(batch.jobs) ? batch.jobs : [];
      if (id && jobs.length > 1) next.add(id);
    }
    this.expandedBatches = next;
  }

  collapseAllBatches(): void {
    this.expandedBatches = new Set();
  }

  scheduleManagementRefresh(): void {
    if (!this.managementMounted || this.managementRefreshTimer) return;
    this.managementRefreshTimer = setTimeout(() => {
      this.managementRefreshTimer = null;
      if (!this.managementMounted) return;
      const now = Date.now();
      if (now - this.lastBatchesRefreshAt >= BATCHES_REFRESH_MIN_INTERVAL_MS) {
        void this.refreshBatches();
      }
      if (now - this.lastHealthRefreshAt >= HEALTH_REFRESH_MIN_INTERVAL_MS) {
        void this.refreshHealth(true);
      }
      if (this.selectedDetailJobId && now - this.lastDetailRefreshAt >= DETAIL_REFRESH_MIN_INTERVAL_MS) {
        this.lastDetailRefreshAt = now;
        void this.refreshSelectedJobDetail();
      }
    }, MANAGEMENT_REFRESH_DEBOUNCE_MS);
  }

  setActiveBatch(batchId: string | null, batch?: Record<string, unknown> | null): void {
    this.activeBatchId = batchId;
    if (batch !== undefined) this.activeBatch = batch;
  }

  startLiveSubscription(socket?: SocketLikeSubscribe): void {
    if (this.unsubscribeWs) return;
    const target = socket ?? this.socketOverride ?? realtime();
    this.socketOverride = socket ?? this.socketOverride;
    this.unsubscribeWs = target.subscribe('dubbing', {
      onEvents: (items) => this.handleWsEvents(items),
      onResync: () => {
        if (this.activeBatchId) {
          void fetchDubbingBatch(this.activeBatchId)
            .then((batch) => {
              this.activeBatch = batch;
            })
            .catch(() => {
              /* Keep last known state on transient resync failure. */
            });
        }
        if (this.managementMounted) {
          this.scheduleManagementRefresh();
        }
      },
    });
  }

  stopLiveSubscription(): void {
    if (this.unsubscribeWs) {
      this.unsubscribeWs();
      this.unsubscribeWs = null;
    }
  }

  handleWsEvents(items: EventItem[]): void {
    let shouldHydrate = false;
    let sawStructuralChange = false;
    for (const item of items) {
      const ev = item.event;
      if (ev.kind !== 'dubbing_event') continue;
      let payload: Record<string, unknown> = {};
      try {
        const parsed = JSON.parse(ev.payload_json) as unknown;
        if (parsed && typeof parsed === 'object') payload = parsed as Record<string, unknown>;
      } catch {
        payload = {};
      }
      const unwrapped =
        payload.data && typeof payload.data === 'object' && !Array.isArray(payload.data)
          ? (payload.data as Record<string, unknown>)
          : payload;

      if (ev.event_type === 'dubbing.connection_state') {
        const rawState = String(unwrapped.state ?? ev.status ?? '').trim().toLowerCase();
        if (rawState === 'connected' || rawState === 'disconnected' || rawState === 'reconnecting') {
          this.connectionState = rawState;
        }
        this.connectionMessage = ev.message ?? (typeof unwrapped.message === 'string' ? unwrapped.message : null);
        this.lastEventAt = Date.now();
        continue;
      }

      if (ev.event_type === 'pool.telemetry') {
        const nextLanes =
          unwrapped.lanes && typeof unwrapped.lanes === 'object' && !Array.isArray(unwrapped.lanes)
            ? (unwrapped.lanes as Record<string, unknown>)
            : unwrapped;
        const prevHealth: DubbingHealthResponse = this.health ?? { status: 'ok' };
        const prevLanes =
          prevHealth.lanes && typeof prevHealth.lanes === 'object'
            ? (prevHealth.lanes as Record<string, unknown>)
            : {};
        this.health = {
          ...prevHealth,
          lanes: {
            ...prevLanes,
            ...nextLanes,
          },
        };
        this.healthError = null;
        this.lastEventAt = Date.now();
        continue;
      }

      const live: DubbingLiveEvent = {
        event_type: ev.event_type,
        batch_id: ev.batch_id,
        job_id: ev.job_id,
        status: ev.status,
        progress: ev.progress_bps != null ? ev.progress_bps / 10_000 : null,
        label: ev.label,
        message: ev.message,
        error: ev.error,
        payload,
      };
      this.lastEvent = live;
      this.lastEventAt = Date.now();
      if (live.event_type === 'job.deleted' && live.job_id) {
        const deletedJobId = live.job_id;
        const nextLive = { ...this.liveByJobId };
        delete nextLive[deletedJobId];
        this.liveByJobId = nextLive;
        const nextLogs = { ...this.activityLogByJobId };
        delete nextLogs[deletedJobId];
        this.activityLogByJobId = nextLogs;
        this.batches = this.batches
          .map((b) => ({
            ...b,
            jobs: Array.isArray(b.jobs)
              ? b.jobs.filter((j) => jobIdOf(j) !== deletedJobId)
              : [],
          }))
          .filter((b) => b.jobs.length > 0);
        this.trackedBackgroundJobs.delete(deletedJobId);
        if (this.selectedDetailJobId === deletedJobId) {
          this.closeModal();
        }
        this.maybeStopLiveSubscription();
        continue;
      }

      if (live.event_type === 'batch.deleted' && live.batch_id) {
        const deletedBatchId = live.batch_id;
        this.batches = this.batches.filter((b) => batchIdOf(b) !== deletedBatchId);
        if (this.expandedBatches.has(deletedBatchId)) {
          const nextExpanded = new Set(this.expandedBatches);
          nextExpanded.delete(deletedBatchId);
          this.expandedBatches = nextExpanded;
        }
        if (this.activeBatchId === deletedBatchId) {
          this.activeBatchId = null;
          this.activeBatch = null;
        }
        for (const [k, entry] of [...this.trackedBackgroundJobs.entries()]) {
          if (entry.batchId === deletedBatchId) this.trackedBackgroundJobs.delete(k);
        }
        this.maybeStopLiveSubscription();
        continue;
      }

      if (live.job_id) {
        const prevLive = this.liveByJobId[live.job_id];
        const inferredFromEvent = (() => {
          if (!live.event_type.startsWith('job.')) return null;
          const suffix = live.event_type.slice('job.'.length).trim().toLowerCase();
          if (
            suffix === 'queued_gpu' ||
            suffix === 'queued_cpu_dsp' ||
            suffix === 'queued_llm' ||
            suffix === 'queued_tts' ||
            suffix === 'queued_mix' ||
            suffix === 'queued_publish' ||
            suffix === 'held' ||
            suffix === 'queued' ||
            suffix === 'approved'
          ) {
            return suffix;
          }
          return null;
        })();
        const incomingStatus =
          (typeof live.status === 'string' && live.status.trim() ? live.status.trim() : null) ??
          inferredFromEvent;
        const nextStatus = incomingStatus ?? prevLive?.status ?? null;
        const statusLower = (nextStatus ?? '').toLowerCase();
        const isErrorOrGatedStatus =
          statusLower === 'failed' ||
          statusLower === 'cancelled' ||
          statusLower.startsWith('needs_');
        const nextError =
          typeof live.error === 'string' && live.error.trim()
            ? live.error.trim()
            : incomingStatus && !isErrorOrGatedStatus
              ? null
              : (prevLive?.error ?? null);
        const mergedLive: DubbingLiveEvent = {
          event_type: live.event_type,
          batch_id: live.batch_id ?? prevLive?.batch_id ?? null,
          job_id: live.job_id,
          status: nextStatus,
          progress: live.progress ?? prevLive?.progress ?? null,
          label:
            typeof live.label === 'string' && live.label.trim()
              ? live.label
              : (prevLive?.label ?? null),
          message:
            typeof live.message === 'string' && live.message.trim()
              ? live.message
              : (prevLive?.message ?? null),
          error: nextError,
          payload: live.payload,
        };
        this.liveByJobId = {
          ...this.liveByJobId,
          [live.job_id]: mergedLive,
        };

        const incomingError = typeof live.error === 'string' ? live.error.trim() : '';
        const incomingMessage = typeof live.message === 'string' ? live.message.trim() : '';
        const statusChanged =
          Boolean(incomingStatus) &&
          incomingStatus!.toLowerCase() !== (prevLive?.status ?? '').toLowerCase();
        const logMsg =
          incomingError ||
          incomingMessage ||
          (statusChanged && incomingStatus ? formatStageLabel(incomingStatus) : '');
        if (logMsg) {
          const prev = this.activityLogByJobId[live.job_id] ?? [];
          const stage = (mergedLive.status ?? 'queued').trim().toLowerCase() || 'queued';
          const last = prev[prev.length - 1];
          if (!last || last.stage !== stage || last.message !== logMsg) {
            const entry: DubbingStageLogEntry = {
              stage,
              progress: mergedLive.progress,
              message: logMsg,
              ts: new Date().toISOString(),
              level: incomingError ? 'error' : undefined,
            };
            const next = [...prev, entry];
            this.activityLogByJobId = {
              ...this.activityLogByJobId,
              [live.job_id]: next.length > 200 ? next.slice(next.length - 200) : next,
            };
          }
        }
      }

      if (live.event_type === 'job.options_patched' && live.job_id) {
        const patchedOptions =
          unwrapped.options_override && typeof unwrapped.options_override === 'object'
            ? (unwrapped.options_override as DubbingOptionsOverride)
            : unwrapped.patched && typeof unwrapped.patched === 'object'
              ? (unwrapped.patched as DubbingOptionsOverride)
              : (unwrapped as DubbingOptionsOverride);
        const existingOverride = this.optionsOverrideByJobId[live.job_id] ?? {};
        const mergedOverride: DubbingOptionsOverride = { ...existingOverride, ...patchedOptions };
        this.optionsOverrideByJobId = {
          ...this.optionsOverrideByJobId,
          [live.job_id]: mergedOverride,
        };
        if (this.selectedDetailJobId === live.job_id && this.selectedJobDetail) {
          this.selectedJobDetail = {
            ...this.selectedJobDetail,
            options_override: mergedOverride,
            ...(unwrapped.gate_info && typeof unwrapped.gate_info === 'object'
              ? { gate_info: unwrapped.gate_info as DubbingGateInfo }
              : {}),
          };
        }
        if (unwrapped.gate_info && typeof unwrapped.gate_info === 'object') {
          this.gateInfoByJobId = {
            ...this.gateInfoByJobId,
            [live.job_id]: unwrapped.gate_info as DubbingGateInfo,
          };
        }
        shouldHydrate = Boolean(this.activeBatchId && live.batch_id === this.activeBatchId);
      } else if (live.event_type === 'batch.options_patched' && live.batch_id) {
        const patchedBatchOptions =
          unwrapped.options_override && typeof unwrapped.options_override === 'object'
            ? (unwrapped.options_override as DubbingOptionsOverride)
            : unwrapped.patched && typeof unwrapped.patched === 'object'
              ? (unwrapped.patched as DubbingOptionsOverride)
              : (unwrapped as DubbingOptionsOverride);
        const existingBatchOverride = this.optionsOverrideByBatchId[live.batch_id] ?? {};
        const mergedBatchOverride: DubbingOptionsOverride = {
          ...existingBatchOverride,
          ...patchedBatchOptions,
        };
        this.optionsOverrideByBatchId = {
          ...this.optionsOverrideByBatchId,
          [live.batch_id]: mergedBatchOverride,
        };
        if (this.activeBatchId === live.batch_id && this.activeBatch) {
          this.activeBatch = {
            ...this.activeBatch,
            options_override: mergedBatchOverride,
          };
          shouldHydrate = true;
        }
      } else if (live.job_id && unwrapped.gate_info && typeof unwrapped.gate_info === 'object') {
        const nextGate = unwrapped.gate_info as DubbingGateInfo;
        this.gateInfoByJobId = {
          ...this.gateInfoByJobId,
          [live.job_id]: nextGate,
        };
        if (this.selectedDetailJobId === live.job_id && this.selectedJobDetail) {
          this.selectedJobDetail = {
            ...this.selectedJobDetail,
            gate_info: nextGate,
          };
        }
      }

      if (live.job_id && this.selectedDetailJobId === live.job_id && this.selectedJobDetail) {
        const patch: Partial<DubbingJobDetail> = {};
        if (Array.isArray(unwrapped.checkpoints)) {
          patch.checkpoints = unwrapped.checkpoints.filter(
            (entry): entry is string => typeof entry === 'string',
          );
        }
        if ('failed_at_step' in unwrapped && (typeof unwrapped.failed_at_step === 'string' || unwrapped.failed_at_step === null)) {
          patch.failed_at_step = unwrapped.failed_at_step;
        }
        if ('resumable_from_step' in unwrapped && (typeof unwrapped.resumable_from_step === 'string' || unwrapped.resumable_from_step === null)) {
          patch.resumable_from_step = unwrapped.resumable_from_step;
        }
        if (typeof unwrapped.actual_credits === 'number' && Number.isFinite(unwrapped.actual_credits)) {
          patch.actual_credits = unwrapped.actual_credits;
        }
        if (unwrapped.hybrid_auto_fallback && typeof unwrapped.hybrid_auto_fallback === 'object') {
          patch.hybrid_auto_fallback = unwrapped.hybrid_auto_fallback as DubbingJobDetail['hybrid_auto_fallback'];
        }
        if (Object.keys(patch).length > 0) {
          this.selectedJobDetail = {
            ...this.selectedJobDetail,
            ...patch,
          };
        }
      }

      if (live.event_type === 'job.delta' && live.job_id) {
        const deltaPatch =
          unwrapped.delta && typeof unwrapped.delta === 'object' && !Array.isArray(unwrapped.delta)
            ? (unwrapped.delta as Record<string, unknown>)
            : unwrapped;
        const jobPatch: Record<string, unknown> = { ...deltaPatch };
        if (live.status) jobPatch.status = live.status;
        if (live.progress !== null) jobPatch.progress = live.progress;
        if (live.error !== null) jobPatch.error = live.error;
        if (live.message !== null) jobPatch.message = live.message;
        const applied = this.applyJobPatchInPlace(live.job_id, jobPatch);
        if (!applied && this.managementMounted) {
          sawStructuralChange = true;
        }
        this.updateTrackedBackgroundFromEvent(live);
        continue;
      }

      if (live.event_type === 'queue.reordered') {
        if (!this.queueReorderPending && this.managementMounted) {
          sawStructuralChange = true;
        }
        continue;
      }

      if (live.event_type === 'batch.delta' && live.batch_id) {
        const action = typeof unwrapped.action === 'string' ? unwrapped.action : '';
        if (action === 'reordered' || action === 'jobs_reordered') {
          if (!this.queueReorderPending && this.managementMounted) {
            sawStructuralChange = true;
          }
          continue;
        }
        const deltaPatch =
          unwrapped.delta && typeof unwrapped.delta === 'object' && !Array.isArray(unwrapped.delta)
            ? (unwrapped.delta as Record<string, unknown>)
            : unwrapped;
        const batchPatch: Record<string, unknown> = { ...deltaPatch };
        if (live.status) batchPatch.status = live.status;
        if (live.progress !== null) batchPatch.progress = live.progress;
        const applied = this.applyBatchPatchInPlace(live.batch_id, batchPatch);
        if (!applied && this.managementMounted) {
          sawStructuralChange = true;
        }
        continue;
      }

      if (live.event_type === 'batch.delta' && !live.batch_id) {
        const action = typeof unwrapped.action === 'string' ? unwrapped.action : '';
        if (action === 'reordered' && !this.queueReorderPending && this.managementMounted) {
          sawStructuralChange = true;
        }
        continue;
      }

      if (live.job_id && (live.status !== null || live.progress !== null)) {
        const progressPatch: Record<string, unknown> = {};
        if (live.status !== null) progressPatch.status = live.status;
        if (live.progress !== null) progressPatch.progress = live.progress;
        if (live.error !== null) progressPatch.error = live.error;
        const applied = this.applyJobPatchInPlace(live.job_id, progressPatch);
        if (!applied && this.managementMounted) {
          sawStructuralChange = true;
        }
      }

      this.updateTrackedBackgroundFromEvent(live);

      const isStructuralLifecycle =
        live.event_type === 'job.queued' ||
        live.event_type === 'job.created' ||
        live.event_type === 'batch.created' ||
        live.event_type === 'batch.updated' ||
        live.event_type === 'batch.paused' ||
        live.event_type === 'batch.resumed' ||
        live.event_type === 'queue.bulk' ||
        live.event_type === 'job.held' ||
        live.event_type === 'job.awaiting_approval' ||
        live.event_type === 'job.completed' ||
        live.event_type === 'job.published' ||
        live.event_type === 'job.failed' ||
        live.event_type === 'job.cancelled' ||
        live.event_type === 'job.options_patched' ||
        live.event_type === 'batch.options_patched' ||
        live.event_type === 'settings.updated' ||
        live.event_type === 'series_policy.updated' ||
        live.event_type === 'series_policy.deleted';

      if (isStructuralLifecycle) {
        sawStructuralChange = true;
      }

      if (
        this.activeBatchId &&
        live.batch_id === this.activeBatchId &&
        ((live.status && HYDRATE_ON_STATUSES.has(live.status.toLowerCase())) ||
          live.event_type === 'batch.updated' ||
          live.event_type === 'batch.paused' ||
          live.event_type === 'batch.resumed' ||
          live.event_type === 'queue.bulk' ||
          live.event_type === 'job.held' ||
          live.event_type === 'job.completed' ||
          live.event_type === 'job.failed' ||
          live.event_type === 'job.options_patched' ||
          live.event_type === 'batch.options_patched')
      ) {
        shouldHydrate = true;
      }
    }
    if (sawStructuralChange && this.managementMounted) {
      this.scheduleManagementRefresh();
    }
    if (shouldHydrate && this.activeBatchId) {
      const targetId = this.activeBatchId;
      void fetchDubbingBatch(targetId)
        .then((batch) => {
          if (this.activeBatchId === targetId) {
            this.activeBatch = batch;
          }
          const jobs = Array.isArray(batch.jobs) ? batch.jobs : [];
          const paths: string[] = [];
          for (const rawJob of jobs) {
            if (!rawJob || typeof rawJob !== 'object') continue;
            const job = rawJob as Record<string, unknown>;
            if (typeof job.canonical_path === 'string' && job.canonical_path.trim()) {
              paths.push(job.canonical_path.trim());
            }
          }
          if (paths.length > 0) {
            void this.probePaths(paths, true);
          }
          void this.syncActiveBatchPaths();
        })
        .catch(() => {
          /* Keep last known state on transient refresh error. */
        });
    }
  }

  async reorderBatches(batchIds: string[]): Promise<boolean> {
    if (this.queueReorderPending || batchIds.length === 0) return false;
    const snapshot = this.batches.map((b) => ({ ...b }));
    const orderRank = new Map<string, number>();
    batchIds.forEach((id, idx) => orderRank.set(id, (idx + 1) * 10));

    let nextRank = (batchIds.length + 1) * 10;
    const reordered = this.batches
      .map((b) => {
        const id = batchIdOf(b);
        const rank = orderRank.get(id);
        return {
          ...b,
          queue_order: rank ?? nextRank++,
        } as DubbingBatchRecord;
      })
      .toSorted((a, b) => Number(a.queue_order ?? 0) - Number(b.queue_order ?? 0));

    this.queueReorderPending = true;
    this.batches = reordered;
    try {
      const res = await reorderDubbingBatches(batchIds);
      if (Array.isArray(res?.order) && res.order.length > 0) {
        const persisted = new Map<string, number>();
        res.order.forEach((id, idx) => persisted.set(id, (idx + 1) * 10));
        this.batches = this.batches
          .map((b) => {
            const id = batchIdOf(b);
            const r = persisted.get(id);
            return r != null ? ({ ...b, queue_order: r } as DubbingBatchRecord) : b;
          })
          .toSorted((a, b) => Number(a.queue_order ?? 0) - Number(b.queue_order ?? 0));
      }
      return true;
    } catch (err) {
      this.batches = snapshot;
      toasts.error(formatDubbingApiError(err, 'Failed to reorder batches. Order restored.'));
      return false;
    } finally {
      this.queueReorderPending = false;
    }
  }

  async reorderBatchJobs(batchId: string, jobIds: string[]): Promise<boolean> {
    if (this.queueReorderPending || !batchId || jobIds.length === 0) return false;
    const targetIdx = this.batches.findIndex((b) => batchIdOf(b) === batchId);
    if (targetIdx < 0) return false;

    const targetBatch = this.batches[targetIdx];
    const origJobs = Array.isArray(targetBatch.jobs) ? targetBatch.jobs.map((j) => ({ ...j })) : [];
    const orderRank = new Map<string, number>();
    jobIds.forEach((id, idx) => orderRank.set(id, (idx + 1) * 10));
    let nextRank = (jobIds.length + 1) * 10;

    const reorderedJobs = origJobs
      .map((j) => {
        const id = jobIdOf(j);
        const rank = orderRank.get(id);
        return { ...j, queue_order: rank ?? nextRank++ } as DubbingJobRecord;
      })
      .toSorted((a, b) => Number(a.queue_order ?? 0) - Number(b.queue_order ?? 0));

    this.queueReorderPending = true;
    this.batches = this.batches.map((b, i) =>
      i === targetIdx ? ({ ...b, jobs: reorderedJobs } as DubbingBatchRecord) : b,
    );
    try {
      const res = await reorderDubbingBatchJobs(batchId, jobIds);
      if (Array.isArray(res?.order) && res.order.length > 0) {
        const persisted = new Map<string, number>();
        res.order.forEach((id, idx) => persisted.set(id, (idx + 1) * 10));
        this.batches = this.batches.map((b) => {
          if (batchIdOf(b) !== batchId || !Array.isArray(b.jobs)) return b;
          const sorted = b.jobs
            .map((j) => {
              const id = jobIdOf(j);
              const r = persisted.get(id);
              return r != null ? ({ ...j, queue_order: r } as DubbingJobRecord) : j;
            })
            .toSorted((a, b2) => Number(a.queue_order ?? 0) - Number(b2.queue_order ?? 0));
          return { ...b, jobs: sorted } as DubbingBatchRecord;
        });
      }
      return true;
    } catch (err) {
      this.batches = this.batches.map((b) =>
        batchIdOf(b) === batchId ? ({ ...b, jobs: origJobs } as DubbingBatchRecord) : b,
      );
      toasts.error(formatDubbingApiError(err, 'Failed to reorder jobs. Order restored.'));
      return false;
    } finally {
      this.queueReorderPending = false;
    }
  }

  private applyJobPatchInPlace(jobId: string, patch: Record<string, unknown>): boolean {
    let found = false;
    const nextBatches = this.batches.map((batch) => {
      if (!Array.isArray(batch.jobs)) return batch;
      let changed = false;
      const nextJobs = batch.jobs.map((job) => {
        if (jobIdOf(job) !== jobId) return job;
        changed = true;
        found = true;
        return { ...job, ...patch } as DubbingJobRecord;
      });
      return changed ? ({ ...batch, jobs: nextJobs } as DubbingBatchRecord) : batch;
    });
    if (found) {
      this.batches = nextBatches;
    }
    if (this.selectedDetailJobId === jobId && this.selectedJobDetail) {
      this.selectedJobDetail = { ...this.selectedJobDetail, ...patch } as DubbingJobDetail;
      found = true;
    }
    if (this.activeBatch && Array.isArray(this.activeBatch.jobs)) {
      let activeChanged = false;
      const nextJobs = (this.activeBatch.jobs as DubbingJobRecord[]).map((job) => {
        if (jobIdOf(job) !== jobId) return job;
        activeChanged = true;
        found = true;
        return { ...job, ...patch } as DubbingJobRecord;
      });
      if (activeChanged) {
        this.activeBatch = { ...this.activeBatch, jobs: nextJobs };
      }
    }
    return found;
  }

  private applyBatchPatchInPlace(batchId: string, patch: Record<string, unknown>): boolean {
    let found = false;
    const nextBatches = this.batches.map((batch) => {
      if (batchIdOf(batch) !== batchId) return batch;
      found = true;
      return { ...batch, ...patch } as DubbingBatchRecord;
    });
    if (found) {
      this.batches = nextBatches;
    }
    if (this.activeBatchId === batchId && this.activeBatch) {
      this.activeBatch = { ...this.activeBatch, ...patch };
      found = true;
    }
    return found;
  }

  private updateTrackedBackgroundFromEvent(live: DubbingLiveEvent): void {
    const key =
      (live.job_id && this.trackedBackgroundJobs.has(live.job_id) ? live.job_id : null) ??
      (live.batch_id && this.trackedBackgroundJobs.has(live.batch_id) ? live.batch_id : null) ??
      [...this.trackedBackgroundJobs.entries()].find(
        ([, entry]) =>
          (live.job_id && entry.jobId === live.job_id) ||
          (live.batch_id && entry.batchId === live.batch_id),
      )?.[0] ??
      null;
    if (!key) return;
    const entry = this.trackedBackgroundJobs.get(key);
    if (!entry) return;

    const status = (live.status ?? entry.lastStatus ?? '').trim().toLowerCase();
    const prev = entry.lastStatus.trim().toLowerCase();
    entry.lastStatus = status;

    const href = entry.jobId
      ? `/dubbing?job=${encodeURIComponent(entry.jobId)}`
      : '/dubbing';
    const statusLabel = formatStageLabel(status || 'queued');
    const pctLine =
      live.progress != null && Number.isFinite(live.progress)
        ? `Progress: ${Math.round(Math.max(0, Math.min(1, live.progress)) * 100)}%`
        : null;
    toasts.update(entry.toastId, {
      status: statusLabel,
      href,
      details: [
        `Target: ${entry.title}`,
        `Status: ${statusLabel}`,
        pctLine,
        live.message ? `Stage: ${live.message}` : null,
        `Page: ${href}`,
      ]
        .filter(Boolean)
        .join('\n'),
    });

    if (status === prev) return;
    if (status === 'awaiting_approval') {
      toasts.warning(`${entry.title} is ready for casting review and approval.`, {
        title: 'Dubbing ready for review',
        status: 'Awaiting Approval',
        href,
        actionLabel: 'Review & Approve',
        duration: 8000,
        onClick: entry.onOpen,
      });
    } else if (status === 'completed' || status === 'published') {
      toasts.success(`${entry.title} finished dubbing.`, {
        title: 'Vietnamese Dubbing complete',
        status: 'Completed',
        href,
        actionLabel: 'View in Dubbing',
        duration: 8000,
        onClick: entry.onOpen,
      });
      this.trackedBackgroundJobs.delete(key);
      this.maybeStopLiveSubscription();
    } else if (status === 'failed') {
      toasts.error(live.error || `${entry.title} failed during dubbing.`, {
        title: 'Vietnamese Dubbing failed',
        status: 'Failed',
        href,
        actionLabel: 'Inspect error',
        duration: 10_000,
        onClick: entry.onOpen,
      });
      this.trackedBackgroundJobs.delete(key);
      this.maybeStopLiveSubscription();
    } else if (status === 'cancelled') {
      this.trackedBackgroundJobs.delete(key);
      this.maybeStopLiveSubscription();
    }
  }

  requestProbe(paths: string[], force = false): void {
    if (!this.isAvailable()) return;
    let added = false;
    for (const raw of paths) {
      const p = raw.trim();
      if (!p) continue;
      if (!force && (p in this.probeInfoByPath || this.inFlightProbePaths.has(p))) continue;
      if (!this.pendingProbePaths.has(p)) {
        this.pendingProbePaths.add(p);
        added = true;
      }
    }
    if (!added || this.probeFlushTimer) return;
    this.probeFlushTimer = setTimeout(() => {
      this.probeFlushTimer = null;
      const batch = [...this.pendingProbePaths];
      this.pendingProbePaths.clear();
      if (batch.length > 0) {
        void this.probePaths(batch, true);
      }
    }, PROBE_COALESCE_MS);
  }

  async probePaths(paths: string[], force = false): Promise<void> {
    if (!this.isAvailable()) return;
    const unique = [...new Set(paths.map((p) => p.trim()).filter(Boolean))];
    const targets = force
      ? unique
      : unique.filter((p) => !(p in this.probeInfoByPath) && !this.inFlightProbePaths.has(p));
    if (targets.length === 0) return;

    for (const p of targets) this.inFlightProbePaths.add(p);
    try {
      for (let i = 0; i < targets.length; i += PROBE_CHUNK_SIZE) {
        const chunk = targets.slice(i, i + PROBE_CHUNK_SIZE);
        const res = await probeDubbingStatus(chunk);
        const parsed = parseProbeStatusResponse(res);
        const nextInfo = { ...this.probeInfoByPath };
        const nextStatus = { ...this.probeStatusByPath };

        for (const p of chunk) {
          const entry = parsed[p] ?? {
            path: p,
            status: 'none' as const,
            hasManagedMkvTrack: false,
            hasSidecarMka: false,
            hasViSub: false,
            stNlink: null,
            activeBatchId: null,
            activePhase: null,
          };
          nextInfo[p] = entry;
          nextStatus[p] = entry.status;
        }
        for (const [p, entry] of Object.entries(parsed)) {
          nextInfo[p] = entry;
          nextStatus[p] = entry.status;
        }
        this.probeInfoByPath = nextInfo;
        this.probeStatusByPath = nextStatus;
      }
    } catch {
      /* Probe badge is best-effort; never interrupt browsing. */
    } finally {
      for (const p of targets) this.inFlightProbePaths.delete(p);
    }
  }

  async syncActiveBatchPaths(): Promise<void> {
    if (!this.isAvailable()) return;
    if (this.inFlightActiveSync) return this.inFlightActiveSync;
    this.inFlightActiveSync = (async () => {
      try {
        const res = await fetchDubbingBatches(50);
        const batches = Array.isArray(res?.batches)
          ? (res.batches as Record<string, unknown>[])
          : [];
        const next: Record<string, { batchId: string; phase: DubbingBatchPhase }> = {};
        for (const batch of batches) {
          if (!batch || typeof batch !== 'object') continue;
          if (isTerminalDubbingStatus(batch.status)) continue;
          const batchId =
            typeof batch.id === 'string'
              ? batch.id
              : typeof batch.batch_id === 'string'
                ? batch.batch_id
                : '';
          if (!batchId) continue;
          const phase = classifyBatchPhase(batch, this.liveByJobId);
          if (phase === 'completed' || phase === 'failed' || phase === 'cancelled') continue;
          const jobs = Array.isArray(batch.jobs) ? batch.jobs : [];
          for (const rawJob of jobs) {
            if (!rawJob || typeof rawJob !== 'object') continue;
            const job = rawJob as Record<string, unknown>;
            if (isTerminalDubbingStatus(job.status)) continue;
            for (const key of [job.canonical_path, job.source_path]) {
              if (typeof key === 'string' && key.trim()) {
                next[key.trim()] = { batchId, phase };
              }
            }
          }
        }
        this.activePhaseByPath = next;
      } catch {
        /* Active overlay is best-effort; keep previous snapshot. */
      } finally {
        this.inFlightActiveSync = null;
      }
    })();
    return this.inFlightActiveSync;
  }

  async invalidatePaths(paths: string[]): Promise<void> {
    const clean = [...new Set(paths.map((p) => p.trim()).filter(Boolean))];
    if (clean.length === 0) return;
    const nextInfo = { ...this.probeInfoByPath };
    const nextStatus = { ...this.probeStatusByPath };
    const nextActive = { ...this.activePhaseByPath };
    for (const p of clean) {
      delete nextInfo[p];
      delete nextStatus[p];
      delete nextActive[p];
    }
    this.probeInfoByPath = nextInfo;
    this.probeStatusByPath = nextStatus;
    this.activePhaseByPath = nextActive;
    await Promise.all([this.probePaths(clean, true), this.syncActiveBatchPaths()]);
  }

  infoForPath(path: string | null | undefined): DubbingPathProbeInfo | null {
    if (!path) return null;
    const key = path.trim();
    if (!key) return null;
    const active = this.activePhaseByPath[key];
    const base = this.probeInfoByPath[key];
    if (active) {
      return {
        path: key,
        status: active.phase === 'review' ? 'review' : 'processing',
        hasManagedMkvTrack: base?.hasManagedMkvTrack ?? false,
        hasSidecarMka: base?.hasSidecarMka ?? false,
        hasViSub: base?.hasViSub ?? false,
        stNlink: base?.stNlink ?? null,
        activeBatchId: active.batchId,
        activePhase: active.phase,
      };
    }
    return base ?? null;
  }

  statusForPath(path: string | null | undefined): string | null {
    const info = this.infoForPath(path);
    return info && info.status !== 'none' ? info.status : null;
  }

  reset(): void {
    this.stopLiveSubscription();
    if (this.probeFlushTimer) {
      clearTimeout(this.probeFlushTimer);
      this.probeFlushTimer = null;
    }
    if (this.managementRefreshTimer) {
      clearTimeout(this.managementRefreshTimer);
      this.managementRefreshTimer = null;
    }
    this.pendingProbePaths.clear();
    this.inFlightProbePaths.clear();
    this.inFlightActiveSync = null;
    this.lastDetailRefreshAt = 0;
    this.lastBatchesRefreshAt = 0;
    this.lastHealthRefreshAt = 0;
    this.clearSubtitleHub();
    this.subtitleHubReturnRevision = 0;
    this.modalOpen = false;
    this.expanding = false;
    this.expandError = null;
    this.context = null;
    this.initialStep = 1;
    this.activeBatchId = null;
    this.activeBatch = null;
    this.conflictingBatch = null;
    this.resumedExisting = false;
    this.cancelling = false;
    this.sessionRevision = 0;
    this.liveByJobId = {};
    this.activityLogByJobId = {};
    this.lastEvent = null;
    this.lastEventAt = null;
    this.connectionState = 'unknown';
    this.connectionMessage = null;
    this.probeStatusByPath = {};
    this.probeInfoByPath = {};
    this.activePhaseByPath = {};
    this.health = null;
    this.healthError = null;
    this.batches = [];
    this.batchesLoading = false;
    this.lastSyncedAt = null;
    this.filter = 'all';
    this.search = '';
    this.expandedBatches = new Set();
    this.modalMode = 'handover';
    this.selectedDetailJobId = null;
    this.selectedJobDetail = null;
    this.selectedJobLoading = false;
    this.selectedJobError = null;
    this.reviewJobId = null;
    this.runtimeSettingsOpen = false;
    this.managementMounted = false;
    this.optionsOverrideByJobId = {};
    this.optionsOverrideByBatchId = {};
    this.gateInfoByJobId = {};
    this.trackedBackgroundJobs.clear();
  }
}

export const dubbingStore = new DubbingStore();
