<!-- Lucian UX/UI Prompts #019, #038 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/ -->
<script lang="ts">
  import {
    AlertTriangle,
    ArrowUpDown,
    Check,
    ChevronDown,
    ChevronUp,
    ChevronsDownUp,
    ChevronsUpDown,
    Eye,
    FileAudio,
    FolderKanban,
    FunnelX,
    Inbox,
    MoreHorizontal,
    Pause,
    Play,
    RotateCcw,
    Search,
    Sparkles,
    X,
  } from 'lucide-svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import {
    Badge,
    Button,
    CuiTableCell,
    Modal,
    Tag,
    dubbingStatusBadge,
    sourceBadge,
    type CuiTableCellMenuItem,
  } from '@media-set/core-ui';
  import type {
    DubbingApprovePayload,
    DubbingBatchRecord,
    DubbingBulkQueueAction,
    RetryDubbingJobRequest,
  } from '$lib/api/dubbing';
  import type { DubbingLiveEvent, DubbingQueueFilter } from '$lib/stores/dubbing.svelte';
  import HoldToConfirmButton from '$lib/components/ui/HoldToConfirmButton.svelte';
  import LucianPagination from '$lib/components/ui/LucianPagination.svelte';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import DubbingContextMenu, { type ContextMenuItem } from './DubbingContextMenu.svelte';
  import DubbingStatusBadge from './DubbingStatusBadge.svelte';
  import LucianBulkDock, { type LucianBulkAction } from './lucian/LucianBulkDock.svelte';
  import { PAGE_SIZE_OPTIONS } from '$lib/components/downloads/downloadsHelpers';
  import { copyToClipboard } from '$lib/utils/clipboard';
  import { toasts } from '$lib/stores/toasts';
  import { resolveDubbingPosterUrl, type MediaPosterIndex } from '$lib/utils/mediaPosterLookup';
  import {
    buildDubbingQueueRows,
    buildPhaseChunks,
    countDubbingSources,
    countDubbingTypes,
    formatBatchBreakdown,
    formatCredits,
    formatDubbingPaginationSummary,
    formatDurationSec,
    formatIntroOutroBadge,
    formatRelativeTime,
    formatSourceFileName,
    formatStageLabel,
    sortDubbingQueueRows,
    statusBadgeTone,
    type DubbingQueueRow,
    type DubbingSortColumn,
    type DubbingSortDirection,
    type DubbingSourceFilter,
    type DubbingTypeFilter,
    type NormalizedQueueJob,
  } from './dubbingManagementHelpers';

  interface Props {
    batches: DubbingBatchRecord[];
    posterIndex?: MediaPosterIndex | null;
    loading: boolean;
    filter: DubbingQueueFilter;
    search: string;
    expandedBatches: Set<string>;
    liveByJobId: Record<string, DubbingLiveEvent>;
    busyIds?: Set<string>;
    busyActions?: Map<string, string>;
    bulkBusy?: boolean;
    readOnly?: boolean;
    onFilterChange: (filter: DubbingQueueFilter) => void;
    onSearchChange: (value: string) => void;
    onToggleBatch: (batchId: string) => void;
    onExpandAll: () => void;
    onCollapseAll: () => void;
    onOpenDetail: (jobId: string) => void;
    onApproveJob: (jobId: string, payload?: DubbingApprovePayload) => void;
    onApproveBatch?: (batchId: string, payload?: DubbingApprovePayload) => void;
    onPauseJob?: (jobId: string) => void;
    onResumeJob?: (jobId: string) => void;
    onPauseBatch?: (batchId: string) => void;
    onResumeBatch?: (batchId: string) => void;
    onBulkAction?: (payload: {
      action: DubbingBulkQueueAction;
      jobIds?: string[];
      batchIds?: string[];
    }) => void;
    onReviewCues?: (jobId: string) => void;
    onCancelJob: (jobId: string) => void;
    onRetryJob: (jobId: string, optionsOrEnableAsr?: boolean | RetryDubbingJobRequest) => void;
    onReconcileTts?: (jobId: string) => void;
    onDeleteJob: (jobId: string) => void;
    onCancelBatch: (batchId: string) => void;
    onDeleteBatch: (batchId: string) => void;
  }

  type PendingDestructiveAction =
    | {
        kind: 'cancel-job' | 'delete-job';
        id: string;
        title: string;
        status: string;
        detail: string;
      }
    | {
        kind: 'cancel-batch' | 'delete-batch';
        id: string;
        title: string;
        status: string;
        detail: string;
      }
    | {
        kind: 'bulk-cancel' | 'bulk-delete' | 'clean-completed';
        id: string;
        jobIds: string[];
        title: string;
        status: string;
        detail: string;
      };

  let {
    batches,
    posterIndex = null,
    loading,
    filter,
    search,
    expandedBatches,
    liveByJobId,
    busyIds = new Set<string>(),
    busyActions,
    bulkBusy = false,
    readOnly = false,
    onFilterChange,
    onSearchChange,
    onToggleBatch,
    onExpandAll,
    onCollapseAll,
    onOpenDetail,
    onApproveJob,
    onApproveBatch,
    onPauseJob,
    onResumeJob,
    onPauseBatch,
    onResumeBatch,
    onBulkAction,
    onReviewCues,
    onCancelJob,
    onRetryJob,
    onReconcileTts,
    onDeleteJob,
    onCancelBatch,
    onDeleteBatch,
  }: Props = $props();

  let sourceFilter = $state<DubbingSourceFilter>('all');
  let typeFilter = $state<DubbingTypeFilter>('all');
  let sortBy = $state<DubbingSortColumn>('status');
  let sortDir = $state<DubbingSortDirection>('asc');
  let selectedRowId = $state<string | null>(null);
  let selectedJobIds = new SvelteSet<string>();
  let lastCheckedJobId = $state<string | null>(null);
  let currentPage = $state(1);
  let pageSize = $state<number>(PAGE_SIZE_OPTIONS[0]);
  let pendingAction = $state<PendingDestructiveAction | null>(null);
  let failedPosters = new SvelteSet<string>();
  let ctxMenu = $state<{
    open: boolean;
    x: number;
    y: number;
    header: string;
    items: ContextMenuItem[];
  }>({ open: false, x: 0, y: 0, header: '', items: [] });

  const sourceCounts = $derived(countDubbingSources(batches));
  const typeCounts = $derived(countDubbingTypes(batches));
  const pageSizeOptions = PAGE_SIZE_OPTIONS.map((opt) => ({
    value: String(opt),
    label: `${opt} / page`,
  }));

  const view = $derived(buildDubbingQueueRows(batches, filter, search, liveByJobId, sourceFilter, typeFilter));
  const sortedRows = $derived(sortDubbingQueueRows(view.rows, sortBy, sortDir));
  const filteredJobCount = $derived(
    sortedRows.reduce((sum, row) => sum + (row.kind === 'batch' ? row.jobs.length : 1), 0),
  );
  const totalPages = $derived(Math.max(1, Math.ceil(sortedRows.length / pageSize)));
  const tableSlots = $derived(
    sortedRows.length === 0
      ? 0
      : totalPages > 1
        ? pageSize
        : Math.min(pageSize, sortedRows.length),
  );
  const effectivePage = $derived(Math.min(Math.max(1, currentPage), totalPages));
  const pagedRows = $derived(
    sortedRows.slice((effectivePage - 1) * pageSize, effectivePage * pageSize),
  );
  const paginationInfo = $derived(
    formatDubbingPaginationSummary(effectivePage, pageSize, sortedRows.length, filteredJobCount),
  );

  const hasMultiJobBatches = $derived(sortedRows.some((r) => r.kind === 'batch'));
  const allExpanded = $derived(
    hasMultiJobBatches &&
      sortedRows.every((r) => r.kind !== 'batch' || expandedBatches.has(r.batchId)),
  );
  const hasActiveFilters = $derived(
    filter !== 'all' || sourceFilter !== 'all' || typeFilter !== 'all' || search.trim().length > 0,
  );

  let prevResetSig = '';
  $effect(() => {
    const sig = `${filter}|${sourceFilter}|${typeFilter}|${search}|${sortBy}|${sortDir}|${pageSize}`;
    if (prevResetSig && sig !== prevResetSig) {
      currentPage = 1;
    }
    prevResetSig = sig;
  });

  const SOURCE_OPTIONS: ReadonlyArray<{ id: DubbingSourceFilter; label: string }> = [
    { id: 'all', label: 'All' },
    { id: 'flasharr', label: 'Flasharr' },
    { id: 'manual', label: 'Manual' },
  ];

  const TYPE_OPTIONS: ReadonlyArray<{ id: DubbingTypeFilter; label: string }> = [
    { id: 'all', label: 'All Types' },
    { id: 'dub', label: 'Dub' },
    { id: 'sub', label: 'Sub' },
  ];

  const STATUS_OPTIONS: ReadonlyArray<{ id: DubbingQueueFilter; label: string }> = [
    { id: 'all', label: 'All' },
    { id: 'active', label: 'Active' },
    { id: 'waiting', label: 'Waiting' },
    { id: 'paused_action', label: 'Paused / Action' },
    { id: 'completed', label: 'Completed' },
    { id: 'failed', label: 'Failed' },
  ];

  const visibleJobIds = $derived.by(() => {
    const ids: string[] = [];
    for (const row of pagedRows) {
      if (row.kind === 'single') {
        if (row.job.jobId) ids.push(row.job.jobId);
      } else {
        for (const j of row.jobs) {
          if (j.jobId) ids.push(j.jobId);
        }
      }
    }
    return ids;
  });

  const allVisibleSelected = $derived(
    visibleJobIds.length > 0 && visibleJobIds.every((id) => selectedJobIds.has(id)),
  );
  const someVisibleSelected = $derived(
    visibleJobIds.some((id) => selectedJobIds.has(id)),
  );

  const allPausableCount = $derived(view.counts.active + view.counts.waiting);
  const allResumableCount = $derived.by(() => {
    let n = 0;
    for (const row of view.rows) {
      if (row.kind === 'single') {
        if (row.job.actions.canResume) n += 1;
      } else {
        n += row.pausedCount;
      }
    }
    return n;
  });

  const bulkActions = $derived<LucianBulkAction[]>([
    { id: 'pause', label: 'Pause', disabled: bulkBusy },
    { id: 'resume', label: 'Resume', primary: true, disabled: bulkBusy },
    { id: 'approve_recommended', label: 'Approve', disabled: bulkBusy },
    { id: 'retry', label: 'Retry', disabled: bulkBusy },
    { id: 'cancel', label: 'Cancel…', disabled: bulkBusy },
    { id: 'delete', label: 'Delete…', disabled: bulkBusy },
    { id: 'clear', label: 'Clear', disabled: bulkBusy },
  ]);

  function toggleJobSelection(jobId: string, shiftKey = false) {
    if (!jobId) return;
    if (shiftKey && lastCheckedJobId) {
      const start = visibleJobIds.indexOf(lastCheckedJobId);
      const end = visibleJobIds.indexOf(jobId);
      if (start >= 0 && end >= 0) {
        const [lo, hi] = start <= end ? [start, end] : [end, start];
        const select = !selectedJobIds.has(jobId);
        for (let i = lo; i <= hi; i += 1) {
          if (select) selectedJobIds.add(visibleJobIds[i]);
          else selectedJobIds.delete(visibleJobIds[i]);
        }
        lastCheckedJobId = jobId;
        return;
      }
    }
    if (selectedJobIds.has(jobId)) selectedJobIds.delete(jobId);
    else selectedJobIds.add(jobId);
    lastCheckedJobId = jobId;
  }

  function toggleBatchSelection(row: Extract<DubbingQueueRow, { kind: 'batch' }>) {
    const ids = row.jobs.map((j) => j.jobId).filter(Boolean);
    if (ids.length === 0) return;
    const allSelected = ids.every((id) => selectedJobIds.has(id));
    for (const id of ids) {
      if (allSelected) selectedJobIds.delete(id);
      else selectedJobIds.add(id);
    }
  }

  function toggleSelectAllVisible() {
    if (allVisibleSelected) {
      for (const id of visibleJobIds) selectedJobIds.delete(id);
    } else {
      for (const id of visibleJobIds) selectedJobIds.add(id);
    }
  }

  function handleBulkDockAction(actionId: string) {
    if (actionId === 'clear') {
      selectedJobIds.clear();
      return;
    }
    const ids = [...selectedJobIds];
    if (ids.length === 0 || !onBulkAction) return;
    if (actionId === 'cancel') {
      requestDestructiveConfirm({
        kind: 'bulk-cancel',
        id: `${ids.length}-jobs`,
        jobIds: ids,
        title: `${ids.length} selected ${ids.length === 1 ? 'job' : 'jobs'}`,
        status: 'Bulk Cancel',
        detail: 'Active and waiting jobs in your selection will be cancelled. Checkpoints are preserved.',
      });
      return;
    }
    if (actionId === 'delete') {
      requestDestructiveConfirm({
        kind: 'bulk-delete',
        id: `${ids.length}-jobs`,
        jobIds: ids,
        title: `${ids.length} selected ${ids.length === 1 ? 'job' : 'jobs'}`,
        status: 'Bulk Delete',
        detail: 'Selected jobs will be permanently removed from Dubarr.',
      });
      return;
    }
    onBulkAction({ action: actionId as DubbingBulkQueueAction, jobIds: ids });
    selectedJobIds.clear();
  }

  function handleGlobalPauseAll() {
    if (!onBulkAction) return;
    const ids: string[] = [];
    for (const row of view.rows) {
      if (row.kind === 'single') {
        if (row.job.actions.canPause && row.job.jobId) ids.push(row.job.jobId);
      } else {
        for (const j of row.jobs) {
          if (j.actions.canPause && j.jobId) ids.push(j.jobId);
        }
      }
    }
    if (ids.length === 0) return;
    onBulkAction({ action: 'pause', jobIds: ids });
  }

  function handleGlobalResumeAll() {
    if (!onBulkAction) return;
    const ids: string[] = [];
    for (const row of view.rows) {
      if (row.kind === 'single') {
        if (row.job.actions.canResume && row.job.jobId) ids.push(row.job.jobId);
      } else {
        for (const j of row.jobs) {
          if (j.actions.canResume && j.jobId) ids.push(j.jobId);
        }
      }
    }
    if (ids.length === 0) return;
    onBulkAction({ action: 'resume', jobIds: ids });
  }

  function handleGlobalCleanCompleted() {
    if (!onBulkAction) return;
    requestDestructiveConfirm({
      kind: 'clean-completed',
      id: 'completed',
      jobIds: [],
      title: `${view.counts.completed} completed ${view.counts.completed === 1 ? 'job' : 'jobs'}`,
      status: 'Clean Completed',
      detail: 'Removes completed and published job records from the queue (published media files stay untouched on disk).',
    });
  }

  function openContextMenuAt(
    e: MouseEvent,
    header: string,
    items: ContextMenuItem[],
  ) {
    e.preventDefault();
    e.stopPropagation();
    const rect = (e.currentTarget as HTMLElement | null)?.getBoundingClientRect();
    const x = e.clientX || (rect ? rect.left : 120);
    const y = e.clientY || (rect ? rect.bottom + 4 : 120);
    ctxMenu = { open: true, x, y, header, items };
  }

  function toContextMenuItems(items: CuiTableCellMenuItem[]): ContextMenuItem[] {
    return items.map((item) => ({
      id: item.id,
      label: item.label,
      accent: item.tone === 'primary',
      danger: item.tone === 'danger',
      separatorBefore: item.separatorBefore,
      disabled: item.disabled,
      icon:
        item.id === 'inspect'
          ? 'inspect'
          : item.id === 'pause' || item.id === 'pause-batch'
            ? 'pause'
            : item.id === 'resume' || item.id === 'resume-batch'
              ? 'resume'
              : item.id.startsWith('approve')
                ? 'approve'
                : item.id.startsWith('retry') || item.id === 'reconcile-tts'
                  ? 'retry'
                  : item.id.startsWith('cancel')
                    ? 'cancel'
                    : item.id.startsWith('delete')
                      ? 'delete'
                      : item.id.startsWith('copy')
                        ? 'copy'
                        : undefined,
      onSelect: item.onSelect,
    }));
  }

  function statusOptionLabel(id: DubbingQueueFilter): string {
    return STATUS_OPTIONS.find((opt) => opt.id === id)?.label ?? 'All';
  }

  function sourceOptionLabel(id: DubbingSourceFilter): string {
    return SOURCE_OPTIONS.find((opt) => opt.id === id)?.label ?? 'All';
  }

  function resetFilters() {
    onFilterChange('all');
    sourceFilter = 'all';
    typeFilter = 'all';
    onSearchChange('');
  }

  function toggleSort(column: DubbingSortColumn) {
    if (sortBy === column) {
      sortDir = sortDir === 'asc' ? 'desc' : 'asc';
    } else {
      sortBy = column;
      sortDir = column === 'label' || column === 'status' ? 'asc' : 'desc';
    }
  }

  function getAriaSort(column: DubbingSortColumn): 'ascending' | 'descending' | 'none' {
    if (sortBy !== column) return 'none';
    return sortDir === 'asc' ? 'ascending' : 'descending';
  }

  function pct(progress: number | null): number {
    if (progress == null || !Number.isFinite(progress)) return 0;
    return Math.round(Math.max(0, Math.min(1, progress)) * 100);
  }

  function stageBarColor(status: string): string {
    const tone = statusBadgeTone(status);
    if (tone === 'success') return 'var(--cui-success)';
    if (tone === 'danger') return 'var(--cui-danger)';
    if (tone === 'warning') return 'var(--cui-warning)';
    if (tone === 'info') return 'var(--cui-info)';
    if (tone === 'neutral') return 'var(--cui-text-tertiary)';
    return 'var(--cui-primary)';
  }

  function shortId(id: string): string {
    const clean = id.trim();
    if (!clean) return '—';
    return clean.length > 12 ? clean.slice(0, 10) : clean;
  }

  function jobStatusSubline(job: NormalizedQueueJob): string | null {
    if (job.failedAtStep) {
      return `Failed at ${formatStageLabel(job.failedAtStep)}`;
    }
    if (job.resumableFromStep && job.statusGroup === 'stopped') {
      return `Resume: ${formatStageLabel(job.resumableFromStep)}`;
    }
    if (job.checkpoints.length > 0 && job.statusGroup !== 'completed') {
      return `${job.checkpoints.length} ${job.checkpoints.length === 1 ? 'checkpoint' : 'checkpoints'}`;
    }
    if (job.dubCueCount != null && job.dubCueCount > 0) {
      if (job.unknownCount != null && job.unknownCount > 0) {
        return `${job.dubCueCount} cues · ${job.unknownCount} unk`;
      }
      return `${job.dubCueCount} cues`;
    }
    return null;
  }

  function jobStageDetail(job: NormalizedQueueJob): string | null {
    if (job.message && job.message.trim()) return job.message.trim();
    if (job.gateTitle) return job.gateTitle;
    if (job.recheckHardBlockers.length > 0) return job.recheckHardBlockers[0];
    if (job.recheckReasons.length > 0) return job.recheckReasons[0];
    if (job.speakerCount != null && job.speakerCount > 0 && job.dubCueCount != null) {
      return `${job.dubCueCount} cues · ${job.speakerCount} speakers`;
    }
    if (job.statusGroup === 'completed') {
      return job.outputFormat === 'mkv'
        ? 'Remuxed MKV published'
        : job.outputFormat === 'mka'
          ? 'Sidecar MKA published'
          : 'All stages complete';
    }
    return null;
  }

  function jobCreditsDisplay(job: NormalizedQueueJob): {
    primary: string;
    sub: string | null;
    title: string;
  } {
    if (job.actualCredits != null) {
      const estPart = job.credits > 0 ? ` · Est: ${formatCredits(job.credits)}` : '';
      return {
        primary: formatCredits(job.actualCredits),
        sub: 'actual',
        title: `Actual credits spent: ${formatCredits(job.actualCredits)}${estPart}`,
      };
    }
    if (job.credits > 0) {
      return {
        primary: `~${formatCredits(job.credits)}`,
        sub: 'est.',
        title: `Estimated credits: ${formatCredits(job.credits)}`,
      };
    }
    return {
      primary: '0',
      sub: job.dubCueCount ? `${job.dubCueCount} cues` : null,
      title: 'No TTS credits recorded yet',
    };
  }

  function requestDestructiveConfirm(action: PendingDestructiveAction) {
    pendingAction = action;
  }

  function executePendingAction() {
    const target = pendingAction;
    if (!target) return;
    pendingAction = null;
    if (target.kind === 'cancel-job') onCancelJob(target.id);
    else if (target.kind === 'delete-job') onDeleteJob(target.id);
    else if (target.kind === 'cancel-batch') onCancelBatch(target.id);
    else if (target.kind === 'delete-batch') onDeleteBatch(target.id);
    else if (target.kind === 'bulk-cancel' && onBulkAction) {
      onBulkAction({ action: 'cancel', jobIds: target.jobIds });
      selectedJobIds.clear();
    } else if (target.kind === 'bulk-delete' && onBulkAction) {
      onBulkAction({ action: 'delete', jobIds: target.jobIds });
      selectedJobIds.clear();
    } else if (target.kind === 'clean-completed' && onBulkAction) {
      onBulkAction({ action: 'clean_completed' });
    }
  }

  function copyText(value: string, label: string) {
    void copyToClipboard(value).then((ok) => {
      if (ok) toasts.success(`${label} copied.`);
      else toasts.error(`Failed to copy ${label.toLowerCase()}.`);
    });
  }

  function buildJobMenuItems(job: NormalizedQueueJob): CuiTableCellMenuItem[] {
    const items: CuiTableCellMenuItem[] = [
      {
        id: 'inspect',
        label: 'Inspect Job Details',
        onSelect: () => onOpenDetail(job.jobId),
      },
    ];
    if (job.jobId) {
      items.push({
        id: 'copy-id',
        label: 'Copy Job ID',
        onSelect: () => copyText(job.jobId, 'Job ID'),
      });
    }
    if (job.sourcePath) {
      items.push({
        id: 'copy-path',
        label: 'Copy Source Path',
        onSelect: () => copyText(job.sourcePath, 'Source path'),
      });
    }
    if (readOnly) return items;
    if (job.actions.canResume && onResumeJob) {
      items.push({
        id: 'resume',
        label: 'Resume Job',
        tone: 'primary',
        separatorBefore: true,
        onSelect: () => onResumeJob(job.jobId),
      });
    } else if (job.actions.canPause && onPauseJob) {
      items.push({
        id: 'pause',
        label: 'Pause Job',
        tone: 'warning',
        separatorBefore: true,
        onSelect: () => onPauseJob(job.jobId),
      });
    }
    if (job.actions.canApprove) {
      items.push(
        {
          id: 'approve-fallback',
          label: 'Approve (Fallback)',
          tone: 'primary',
          separatorBefore: true,
          onSelect: () =>
            onApproveJob(job.jobId, {
              strategy: 'recommended_fallback',
              acknowledge_recheck: true,
            }),
        },
        {
          id: 'approve-original',
          label: 'Keep Original',
          onSelect: () =>
            onApproveJob(job.jobId, { strategy: 'keep_original', acknowledge_recheck: true }),
        },
      );
      if (job.actions.hasReviewExceptions && onReviewCues) {
        items.push({
          id: 'review-cues',
          label: `Review Exceptions (${job.actions.reviewExceptionCount})`,
          tone: 'warning',
          onSelect: () => onReviewCues(job.jobId),
        });
      }
    }
    if (job.actions.canRetryMediaAsr) {
      items.push({
        id: 'retry-media-asr',
        label: 'Retry with Whisper ASR',
        tone: 'primary',
        separatorBefore: true,
        onSelect: () => onRetryJob(job.jobId, { from_step: 'transcribing', enable_asr: true }),
      });
    } else if (job.actions.canReconcileTts && onReconcileTts) {
      items.push({
        id: 'reconcile-tts',
        label: 'Reconcile TTS & Resume',
        tone: 'primary',
        separatorBefore: true,
        onSelect: () => onReconcileTts(job.jobId),
      });
    } else if (job.actions.canRetryPublish) {
      items.push({
        id: 'retry-publish',
        label: 'Retry Publish ($0)',
        tone: 'primary',
        separatorBefore: true,
        onSelect: () => onRetryJob(job.jobId, { from_step: 'publishing' }),
      });
    } else if (job.actions.canRetry) {
      items.push({
        id: 'retry',
        label: job.actions.highlightRetryAsr ? 'Retry with Whisper ASR' : 'Retry Job',
        tone: 'primary',
        separatorBefore: true,
        onSelect: () =>
          onRetryJob(
            job.jobId,
            job.actions.highlightRetryAsr
              ? { from_step: 'transcribing', enable_asr: true }
              : { from_step: job.resumableFromStep ?? 'auto' },
          ),
      });
    }
    if (job.actions.canCancel) {
      items.push({
        id: 'cancel',
        label: 'Cancel Job…',
        tone: 'warning',
        separatorBefore: true,
        onSelect: () =>
          requestDestructiveConfirm({
            kind: 'cancel-job',
            id: job.jobId,
            title: job.label,
            status: formatStageLabel(job.status),
            detail:
              job.checkpoints.length > 0
                ? `${job.checkpoints.length} checkpoints on disk will be preserved for future resume.`
                : 'Active processing will stop immediately.',
          }),
      });
    }
    if (job.actions.canDelete) {
      items.push({
        id: 'delete',
        label: 'Delete Job…',
        tone: 'danger',
        separatorBefore: !job.actions.canCancel,
        onSelect: () =>
          requestDestructiveConfirm({
            kind: 'delete-job',
            id: job.jobId,
            title: job.label,
            status: formatStageLabel(job.status),
            detail: 'This permanently removes the job record and scratch state from Dubarr.',
          }),
      });
    }
    return items;
  }

  function buildBatchMenuItems(
    batch: Extract<DubbingQueueRow, { kind: 'batch' }>,
  ): CuiTableCellMenuItem[] {
    const items: CuiTableCellMenuItem[] = [
      {
        id: 'toggle-batch',
        label: expandedBatches.has(batch.batchId) ? 'Collapse Episodes' : 'Expand Episodes',
        onSelect: () => onToggleBatch(batch.batchId),
      },
      {
        id: 'copy-batch-id',
        label: 'Copy Batch ID',
        onSelect: () => copyText(batch.batchId, 'Batch ID'),
      },
    ];
    if (readOnly) return items;
    if (batch.canResumeBatch && onResumeBatch) {
      items.push({
        id: 'resume-batch',
        label: 'Resume Batch',
        tone: 'primary',
        separatorBefore: true,
        onSelect: () => onResumeBatch(batch.batchId),
      });
    }
    if (batch.canPauseBatch && onPauseBatch) {
      items.push({
        id: 'pause-batch',
        label: 'Pause Batch',
        tone: 'warning',
        separatorBefore: !batch.canResumeBatch,
        onSelect: () => onPauseBatch(batch.batchId),
      });
    }
    if (batch.canApproveBatch && onApproveBatch) {
      items.push({
        id: 'approve-batch',
        label: 'Approve All with Recommended',
        tone: 'primary',
        separatorBefore: true,
        onSelect: () =>
          onApproveBatch(batch.batchId, {
            strategy: 'recommended_fallback',
            acknowledge_recheck: true,
          }),
      });
    }
    if (batch.canCancel) {
      items.push({
        id: 'cancel-batch',
        label: 'Cancel Batch…',
        tone: 'warning',
        separatorBefore: true,
        onSelect: () =>
          requestDestructiveConfirm({
            kind: 'cancel-batch',
            id: batch.batchId,
            title: batch.title,
            status: `${batch.jobs.length} jobs · ${formatStageLabel(batch.aggregateStatus)}`,
            detail: 'All queued and active jobs in this batch will be cancelled.',
          }),
      });
    }
    if (batch.canDelete) {
      items.push({
        id: 'delete-batch',
        label: 'Delete Batch…',
        tone: 'danger',
        separatorBefore: !batch.canCancel,
        onSelect: () =>
          requestDestructiveConfirm({
            kind: 'delete-batch',
            id: batch.batchId,
            title: batch.title,
            status: `${batch.jobs.length} jobs · ${formatStageLabel(batch.aggregateStatus)}`,
            detail: 'This permanently removes this batch and all job records inside it.',
          }),
      });
    }
    return items;
  }

  function handleTableKeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || e.isComposing) return;
    const target = e.target as HTMLElement | null;
    if (!target || target.closest('input, select, textarea, button, a')) return;
    const table = target.closest('.data-table');
    if (!table) return;

    const navigable: string[] = [];
    for (const row of pagedRows) {
      if (row.kind === 'single') {
        navigable.push(row.job.jobId);
      } else {
        navigable.push(row.batchId);
        if (expandedBatches.has(row.batchId)) {
          for (const child of row.jobs) navigable.push(child.jobId);
        }
      }
    }
    if (navigable.length === 0) return;

    const idx = selectedRowId ? navigable.indexOf(selectedRowId) : -1;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      const nextId = idx < navigable.length - 1 ? navigable[idx + 1] : navigable[0];
      selectedRowId = nextId;
      table.querySelector<HTMLElement>(`[data-row-id="${CSS.escape(nextId)}"]`)?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      const prevId = idx > 0 ? navigable[idx - 1] : navigable[0];
      selectedRowId = prevId;
      table.querySelector<HTMLElement>(`[data-row-id="${CSS.escape(prevId)}"]`)?.focus();
    } else if (e.key === 'Escape') {
      selectedRowId = null;
    }
  }
</script>

{#snippet sortIcon(column: DubbingSortColumn)}
  <span class="sort-icon" class:active={sortBy === column} aria-hidden="true">
    {#if sortBy !== column}
      <ArrowUpDown size={13} />
    {:else if sortDir === 'asc'}
      <ChevronUp size={13} />
    {:else}
      <ChevronDown size={13} />
    {/if}
  </span>
{/snippet}

{#snippet jobLeadContent(job: NormalizedQueueJob, scopeFallback?: string | null)}
  {@const jSrc = sourceBadge(job.inputSource)}
  {@const fileName = formatSourceFileName(job.sourcePath)}
  {@const ioBadge = formatIntroOutroBadge(job.introOutro)}
  <div class="dq-title-row">
    <button
      type="button"
      class="dq-title-btn"
      title={`Inspect ${job.label}`}
      onclick={(e) => {
        e.stopPropagation();
        onOpenDetail(job.jobId);
      }}
    >
      {job.label}
    </button>
    {#if job.outputFormat}
      <Tag
        variant="format"
        size="xs"
        label={job.outputFormat.toUpperCase()}
        title={job.outputFormat === 'mkv' ? 'Remuxed MKV track' : 'Sidecar MKA track'}
      />
    {/if}
  </div>
  <div class="dq-meta-row">
    <Badge
      tone={job.jobType === 'sub' ? 'info' : 'primary'}
      size="xs"
      text={job.jobType === 'sub' ? 'SUB' : 'DUB'}
    />
    <Badge tone={jSrc.tone} size="xs" text={jSrc.label} />
    {#if fileName && fileName !== job.label}
      <span class="mono dq-filename" title={job.sourcePath}>{fileName}</span>
    {/if}
    <span class="mono dq-id" title={job.jobId || scopeFallback || ''}>
      #{shortId(job.jobId || scopeFallback || '')}
    </span>
  </div>
  {#if job.error}
    <div class="dq-error-line" title={job.error}>
      <AlertTriangle size={12} aria-hidden="true" />
      <span>{job.error}</span>
    </div>
  {/if}
  {#if (job.hybridAutoFallback?.applied && job.hybridAutoFallback.badge) || ioBadge || (job.actions.canApprove && job.recommendedFallbackVoice?.voice_name)}
    <div class="dq-policy-badges">
      {#if job.hybridAutoFallback?.applied && job.hybridAutoFallback.badge}
        <span class="dq-policy-badge" title={job.hybridAutoFallback.badge}>
          <Tag variant="filter" size="xs" label={job.hybridAutoFallback.badge} />
        </span>
      {/if}
      {#if ioBadge}
        <span class="dq-policy-badge" title={ioBadge}>
          <Tag variant="neutral" size="xs" label={ioBadge} />
        </span>
      {/if}
      {#if job.actions.canApprove && job.recommendedFallbackVoice?.voice_name}
        <span
          class="dq-policy-badge"
          title={`Recommended fallback voice: ${job.recommendedFallbackVoice.voice_name}`}
        >
          <Tag
            variant="neutral"
            size="xs"
            label={`Fallback: ${job.recommendedFallbackVoice.voice_name}`}
          />
        </span>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet jobActions(job: NormalizedQueueJob)}
  {@const isBusy = busyIds.has(job.jobId)}
  {@const busyAction = busyActions?.get(job.jobId)}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div
    class="dq-actions"
    onclick={(e) => e.stopPropagation()}
    ondblclick={(e) => e.stopPropagation()}
  >
    {#if !readOnly && job.actions.canApprove}
      {@const recName = job.recommendedFallbackVoice?.voice_name}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
        loading={busyAction === 'approve'}
        aria-label={`Approve ${job.label} with recommended fallback`}
        title={recName
          ? `Approve using recommended fallback voice: ${recName}`
          : 'Approve using recommended fallback voice'}
        onclick={(e) => {
          e.stopPropagation();
          onApproveJob(job.jobId, {
            strategy: 'recommended_fallback',
            acknowledge_recheck: true,
          });
        }}
      >
        <Check size={12} aria-hidden="true" /> Approve (Fallback)
      </Button>
      <Button
        variant="secondary"
        size="sm"
        disabled={isBusy}
        aria-label={`Keep original audio for UNKNOWN cues in ${job.label}`}
        title="Approve while keeping original audio for UNKNOWN cues (0 TTS credits)"
        onclick={(e) => {
          e.stopPropagation();
          onApproveJob(job.jobId, {
            strategy: 'keep_original',
            acknowledge_recheck: true,
          });
        }}
      >
        Keep Original
      </Button>
      {#if job.actions.hasReviewExceptions && onReviewCues}
        <Button
          variant="ghost"
          size="sm"
          disabled={isBusy}
          aria-label={`Review ${job.actions.reviewExceptionCount} exceptions for ${job.label}`}
          title="Open exception cue review"
          onclick={(e) => {
            e.stopPropagation();
            onReviewCues(job.jobId);
          }}
        >
          Review Exceptions ({job.actions.reviewExceptionCount})
        </Button>
      {/if}
    {/if}

    {#if !readOnly && job.actions.canRetryMediaAsr}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
        loading={busyAction === 'retry'}
        aria-label={`Retry ${job.label} with Whisper ASR`}
        title="Preserve stems and retry transcription with Whisper ASR"
        onclick={(e) => {
          e.stopPropagation();
          onRetryJob(job.jobId, { from_step: 'transcribing', enable_asr: true });
        }}
      >
        <RotateCcw size={12} aria-hidden="true" /> Retry with Whisper ASR
      </Button>
    {:else if !readOnly && job.actions.canReconcileTts && onReconcileTts}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
        loading={busyAction === 'reconcile'}
        aria-label={`Reconcile TTS and resume ${job.label}`}
        title="Reconcile uncertain TTS holds and resume synthesis"
        onclick={(e) => {
          e.stopPropagation();
          onReconcileTts(job.jobId);
        }}
      >
        <RotateCcw size={12} aria-hidden="true" /> Reconcile TTS &amp; Resume
      </Button>
    {:else if !readOnly && job.actions.canRetryPublish}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
        loading={busyAction === 'retry'}
        aria-label={`Retry publish for ${job.label}`}
        title="Republish existing mix at $0 TTS credit"
        onclick={(e) => {
          e.stopPropagation();
          onRetryJob(job.jobId, { from_step: 'publishing' });
        }}
      >
        <RotateCcw size={12} aria-hidden="true" /> Retry Publish ($0)
      </Button>
    {:else if !readOnly && job.actions.canRetry}
      <Button
        variant="secondary"
        size="sm"
        disabled={isBusy}
        loading={busyAction === 'retry'}
        aria-label={`Retry ${job.label}`}
        title={job.actions.highlightRetryAsr
          ? 'Retry transcription with Whisper ASR'
          : `Resume from ${job.resumableFromStep ?? 'auto'} checkpoint`}
        onclick={(e) => {
          e.stopPropagation();
          onRetryJob(
            job.jobId,
            job.actions.highlightRetryAsr
              ? { from_step: 'transcribing', enable_asr: true }
              : { from_step: job.resumableFromStep ?? 'auto' },
          );
        }}
      >
        <RotateCcw size={12} aria-hidden="true" /> Retry
      </Button>
    {/if}

    <Button
      variant="ghost"
      size="sm"
      aria-label={`Inspect details for ${job.label}`}
      title="Open Job Inspector: live pipeline steps, logs, checkpoints & audio preview"
      onclick={(e) => {
        e.stopPropagation();
        onOpenDetail(job.jobId);
      }}
    >
      <Eye size={12} aria-hidden="true" /> Details
    </Button>

    {#if !readOnly && job.actions.canResume && onResumeJob}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
        loading={busyAction === 'resume'}
        aria-label={`Resume ${job.label}`}
        title="Resume paused job"
        onclick={(e) => {
          e.stopPropagation();
          onResumeJob(job.jobId);
        }}
      >
        <Play size={12} aria-hidden="true" /> Resume
      </Button>
    {:else if !readOnly && job.actions.canPause && onPauseJob}
      <Button
        variant="ghost"
        size="sm"
        disabled={isBusy}
        loading={busyAction === 'pause'}
        aria-label={`Pause ${job.label}`}
        title="Cooperatively pause this job (checkpoints preserved)"
        onclick={(e) => {
          e.stopPropagation();
          onPauseJob(job.jobId);
        }}
      >
        <Pause size={12} aria-hidden="true" />
      </Button>
    {/if}

    {#if !readOnly && job.actions.canCancel}
      <HoldToConfirmButton
        label="Hold to Cancel"
        loadingLabel="Cancelling…"
        ariaLabel={`Hold to cancel ${job.label}`}
        title="Hold 1.1s to cancel this dubbing job"
        icon="cancel"
        iconOnly
        tone="warning"
        size="xs"
        holdMs={1100}
        disabled={isBusy}
        loading={busyAction === 'cancel'}
        stopPropagation
        onConfirm={() => onCancelJob(job.jobId)}
      />
    {:else if !readOnly && job.actions.canDelete}
      <HoldToConfirmButton
        label="Hold to Delete"
        loadingLabel="Deleting…"
        ariaLabel={`Hold to delete ${job.label}`}
        title="Hold 1.1s to permanently delete this job"
        icon="delete"
        iconOnly
        tone="danger"
        size="xs"
        holdMs={1100}
        disabled={isBusy}
        loading={busyAction === 'delete'}
        stopPropagation
        onConfirm={() => onDeleteJob(job.jobId)}
      />
    {/if}
    <button
      type="button"
      class="dq-more-btn"
      aria-label={`More actions for ${job.label}`}
      title="More actions"
      onclick={(e) => openContextMenuAt(e, job.label, toContextMenuItems(buildJobMenuItems(job)))}
      ondblclick={(e) => e.stopPropagation()}
    >
      <MoreHorizontal size={14} aria-hidden="true" />
    </button>
  </div>
{/snippet}

{#snippet phaseChunkStrip(job: NormalizedQueueJob)}
  {@const chunks = buildPhaseChunks(job)}
  <div
    class="dq-chunks dq-chunks--8"
    role="group"
    aria-label="8-segment pipeline phase progress: Probe, Sep, ASR, Diar, LLM, TTS, Mix, Pub"
  >
    {#each chunks as chunk (chunk.code)}
      <div
        class="dq-chunk"
        data-state={chunk.state}
        title={`${chunk.code} · ${chunk.label} (${chunk.pool}): ${chunk.state}`}
      >
        <span class="dq-chunk-bar" aria-hidden="true"></span>
        <span class="dq-chunk-label">{chunk.code}</span>
      </div>
    {/each}
  </div>
{/snippet}

{#snippet progressTrack(
  status: string,
  progress: number | null,
  indeterminate: boolean,
  stageCaption: string,
  detailLine?: string | null,
)}
  <div class="progress-cell-v2">
    <div class="progress-bar-v2" class:is-indeterminate={indeterminate}>
      <div
        class="progress-fill-v2"
        style="--progress:{indeterminate ? 35 : pct(progress)}%;--bar-color:{stageBarColor(status)};"
      ></div>
    </div>
    <div class="dq-progress-meta">
      <span class="dq-stage" title={stageCaption}>{stageCaption}</span>
      <span class="progress-text-v2">{indeterminate ? '…' : `${pct(progress)}%`}</span>
    </div>
    {#if detailLine}
      <div class="dq-stage-detail" title={detailLine}>{detailLine}</div>
    {/if}
  </div>
{/snippet}

<section class="section-box" aria-labelledby="dubbing-queue-heading">
  <div class="toolbar" role="toolbar" aria-label="Dubbing queue filters and controls">
    <h2 id="dubbing-queue-heading" class="sr-only">Dubbing Queue</h2>

    <div class="toolbar-filters">
      <div class="pill-group u019" role="group" aria-label="Filter dubbing queue by status">
        {#each STATUS_OPTIONS as opt (opt.id)}
          {@const count = view.counts[opt.id]}
          <button
            type="button"
            class="pill-btn"
            class:active={filter === opt.id}
            class:is-attention={opt.id === 'paused_action' && count > 0 && filter !== opt.id}
            class:is-danger={opt.id === 'failed' && count > 0 && filter !== opt.id}
            aria-pressed={filter === opt.id}
            onclick={() => onFilterChange(opt.id)}
          >
            <i aria-hidden="true">
              <svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg>
            </i>
            <span>{opt.label}</span>
            <span class="pill-count">{count}</span>
          </button>
        {/each}
      </div>

      <div class="source-pills" role="group" aria-label="Filter dubbing queue by source">
        {#each SOURCE_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="source-pill"
            class:active={sourceFilter === opt.id}
            aria-pressed={sourceFilter === opt.id}
            onclick={() => (sourceFilter = opt.id)}
          >
            <span>{opt.label}</span>
            <span class="pill-count">{sourceCounts[opt.id]}</span>
          </button>
        {/each}
      </div>

      <div class="source-pills" role="group" aria-label="Filter dubbing queue by job type">
        {#each TYPE_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="source-pill"
            class:active={typeFilter === opt.id}
            aria-pressed={typeFilter === opt.id}
            onclick={() => (typeFilter = opt.id)}
          >
            <span>{opt.label}</span>
            <span class="pill-count">{typeCounts[opt.id]}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="toolbar-actions">
      <div class="search">
        <Search size={15} aria-hidden="true" />
        <input
          type="search"
          placeholder="Search title, file, job ID…"
          aria-label="Search dubbing queue"
          value={search}
          oninput={(e) => onSearchChange((e.currentTarget as HTMLInputElement).value)}
        />
        {#if search.trim()}
          <button
            type="button"
            class="search-clear"
            aria-label="Clear search"
            onclick={() => onSearchChange('')}
          >
            <X size={13} aria-hidden="true" />
          </button>
        {/if}
      </div>

      {#if hasActiveFilters}
        <Button variant="ghost" size="sm" onclick={resetFilters} title="Reset all active filters">
          <FunnelX size={14} aria-hidden="true" /> Reset
        </Button>
      {/if}

      {#if !readOnly && onBulkAction}
        <Button
          variant="ghost"
          size="sm"
          disabled={bulkBusy || allPausableCount === 0}
          onclick={handleGlobalPauseAll}
          title="Cooperatively pause all active and waiting jobs"
        >
          <Pause size={13} aria-hidden="true" /> Pause All
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={bulkBusy || allResumableCount === 0}
          onclick={handleGlobalResumeAll}
          title="Resume all paused jobs"
        >
          <Play size={13} aria-hidden="true" /> Resume All
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={bulkBusy || view.counts.completed === 0}
          onclick={handleGlobalCleanCompleted}
          title="Clean completed jobs from the queue"
        >
          <Sparkles size={13} aria-hidden="true" /> Clean Completed
        </Button>
      {/if}

      {#if hasMultiJobBatches}
        <Button
          variant="secondary"
          size="sm"
          onclick={() => (allExpanded ? onCollapseAll() : onExpandAll())}
        >
          {#if allExpanded}
            <ChevronsDownUp size={14} aria-hidden="true" /> Collapse All
          {:else}
            <ChevronsUpDown size={14} aria-hidden="true" /> Expand All
          {/if}
        </Button>
      {/if}
    </div>
  </div>

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="table-wrapper"
    style={tableSlots > 0 ? `--cui-table-slots: ${tableSlots};` : undefined}
    onkeydown={handleTableKeydown}
  >
    <table class="data-table" aria-label="Dubarr job queue">
      <thead>
        <tr>
          {#if !readOnly}
            <th class="dq-check-th">
              <input
                type="checkbox"
                class="dq-checkbox"
                aria-label="Select all visible jobs"
                checked={allVisibleSelected}
                indeterminate={someVisibleSelected && !allVisibleSelected}
                onclick={(e) => e.stopPropagation()}
                onchange={toggleSelectAllVisible}
              />
            </th>
          {/if}
          <th style="width:29%;" aria-sort={getAriaSort('label')}>
            <button type="button" class="sort-button" onclick={() => toggleSort('label')}>
              <span class="th-label">Media / Job</span>
              {@render sortIcon('label')}
            </button>
          </th>
          <th style="width:12.5%;" aria-sort={getAriaSort('status')}>
            <button type="button" class="sort-button" onclick={() => toggleSort('status')}>
              <span class="th-label">Status</span>
              {@render sortIcon('status')}
            </button>
          </th>
          <th style="width:15.5%;" aria-sort={getAriaSort('progress')}>
            <button type="button" class="sort-button" onclick={() => toggleSort('progress')}>
              <span class="th-label">Stage &amp; Progress</span>
              {@render sortIcon('progress')}
            </button>
          </th>
          <th style="width:9%;" class="num-th" aria-sort={getAriaSort('credits')}>
            <button
              type="button"
              class="sort-button sort-button--num"
              onclick={() => toggleSort('credits')}
            >
              <span class="th-label">Credits</span>
              {@render sortIcon('credits')}
            </button>
          </th>
          <th style="width:9%;" class="num-th" aria-sort={getAriaSort('updated')}>
            <button
              type="button"
              class="sort-button sort-button--num"
              onclick={() => toggleSort('updated')}
            >
              <span class="th-label">Updated</span>
              {@render sortIcon('updated')}
            </button>
          </th>
          <th style="width:24%;" class="num-th">
            <div class="th-content th-content--num"><span class="th-label">Actions</span></div>
          </th>
        </tr>
      </thead>
      <tbody>
        {#if loading && pagedRows.length === 0}
          {#each [1, 2, 3, 4] as idx (idx)}
            <tr class="skeleton-row">
              <td><div class="skeleton-box" style="width:72%;"></div></td>
              <td><div class="skeleton-box" style="width:84px;"></div></td>
              <td><div class="skeleton-box progress-skeleton" style="width:100%;"></div></td>
              <td class="num-cell"><div class="skeleton-box" style="width:46px;margin-left:auto;"></div></td>
              <td class="num-cell"><div class="skeleton-box" style="width:54px;margin-left:auto;"></div></td>
              <td class="actions-cell"><div class="skeleton-box" style="width:130px;margin-left:auto;"></div></td>
            </tr>
          {/each}
        {:else if pagedRows.length === 0}
          <tr>
            <td colspan={readOnly ? 6 : 7} class="table-empty-cell">
              <div class="empty-state-inline" role="status" aria-live="polite">
                <Inbox size={18} aria-hidden="true" />
                <span>
                  {#if filter !== 'all'}
                    No {statusOptionLabel(filter).toLowerCase()} dubbing jobs.
                    <button
                      type="button"
                      class="inline-link"
                      onclick={() => onFilterChange('all')}
                    >
                      Show all
                    </button>
                  {:else if sourceFilter !== 'all'}
                    No jobs from {sourceOptionLabel(sourceFilter)}.
                    <button
                      type="button"
                      class="inline-link"
                      onclick={() => (sourceFilter = 'all')}
                    >
                      Show all sources
                    </button>
                  {:else if search}
                    No matching jobs for "{search}".
                    <button type="button" class="inline-link" onclick={() => onSearchChange('')}>
                      Clear search
                    </button>
                  {:else}
                    Queue empty. Launch dubbing from a movie or series detail page.
                  {/if}
                </span>
              </div>
            </td>
          </tr>
        {:else}
          {#each pagedRows as row (row.key)}
            {#if row.kind === 'single'}
              {@const job = row.job}
              {@const jSt = dubbingStatusBadge(job.status)}
              {@const creditsView = jobCreditsDisplay(job)}
              {@const statusSub = jobStatusSubline(job)}
              {@const stageDetail = jobStageDetail(job)}
              {@const jobPoster = resolveDubbingPosterUrl(posterIndex, {
                scopeRef: row.batch.scope_ref,
                title: row.batch.title,
                label: job.label,
                sourcePath: job.sourcePath,
                raw: job.raw,
              })}
              <CuiTableCell
                class={`transfer-row${job.status === 'failed' ? ' error-row' : ''}${selectedRowId === job.jobId ? ' selected-row' : ''}`}
                rowId={job.jobId}
                selected={selectedRowId === job.jobId}
                error={job.status === 'failed'}
                interactive={true}
                statusColor={stageBarColor(job.status)}
                statusLabel={formatStageLabel(job.status)}
                leadClass="filename-cell"
                menuLabel={job.label}
                menuItems={buildJobMenuItems(job)}
                onclick={() => (selectedRowId = job.jobId)}
                ondblclick={() => onOpenDetail(job.jobId)}
                onkeydown={(e) => {
                  if (e.target !== e.currentTarget) return;
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    onOpenDetail(job.jobId);
                  }
                }}
              >
                {#snippet prefixCells()}
                  {#if !readOnly}
                    <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
                    <td
                      class="dq-check-td"
                      onclick={(e) => e.stopPropagation()}
                      ondblclick={(e) => e.stopPropagation()}
                    >
                      <input
                        type="checkbox"
                        class="dq-checkbox"
                        aria-label={`Select ${job.label}`}
                        checked={selectedJobIds.has(job.jobId)}
                        onclick={(e) => {
                          e.stopPropagation();
                          toggleJobSelection(job.jobId, e.shiftKey);
                        }}
                        ondblclick={(e) => e.stopPropagation()}
                      />
                    </td>
                  {/if}
                {/snippet}

                {#snippet banner()}
                  {#if jobPoster && !failedPosters.has(jobPoster)}
                    <span class="dq-poster-thumb">
                      <img
                        src={jobPoster}
                        alt=""
                        loading="lazy"
                        onerror={() => failedPosters.add(jobPoster)}
                      />
                    </span>
                  {:else}
                    <span class="dq-row-banner">
                      <FileAudio size={15} aria-hidden="true" />
                    </span>
                  {/if}
                {/snippet}

                {#snippet lead()}
                  {@render jobLeadContent(job, row.batch.scope_ref)}
                {/snippet}

                {#snippet cells()}
                  <td>
                    <DubbingStatusBadge status={job.status} showPool />
                    {#if statusSub}
                      <div class="row-subline" title={statusSub}>{statusSub}</div>
                    {/if}
                  </td>
                  <td>
                    {@render progressTrack(
                      job.status,
                      job.progress,
                      job.indeterminate,
                      `Step ${job.stepIndex}/${job.stepTotal} · ${formatStageLabel(job.status)}`,
                      stageDetail,
                    )}
                    {@render phaseChunkStrip(job)}
                  </td>
                  <td class="num-cell" title={creditsView.title}>
                    <div class="num-primary">{creditsView.primary}</div>
                    {#if creditsView.sub}
                      <div class="row-subline">{creditsView.sub}</div>
                    {/if}
                  </td>
                  <td class="num-cell" title={job.updatedAt ?? job.createdAt ?? ''}>
                    <div class="num-primary">{formatRelativeTime(job.updatedAt ?? job.createdAt)}</div>
                    {#if job.elapsedSeconds != null && job.elapsedSeconds > 0}
                      <div class="row-subline">{formatDurationSec(job.elapsedSeconds)}</div>
                    {:else if job.durationSec != null && job.durationSec > 0}
                      <div class="row-subline">{formatDurationSec(job.durationSec)}</div>
                    {/if}
                  </td>
                  <td class="actions-cell">{@render jobActions(job)}</td>
                {/snippet}
              </CuiTableCell>
            {:else}
              {@const expanded = expandedBatches.has(row.batchId)}
              {@const bBusy = busyIds.has(row.batchId)}
              {@const bBusyAction = busyActions?.get(row.batchId)}
              {@const bSrc = sourceBadge(row.inputSource)}
              {@const bSt = dubbingStatusBadge(row.aggregateStatus)}
              {@const breakdown = formatBatchBreakdown(row)}
              {@const batchPoster = resolveDubbingPosterUrl(posterIndex, {
                scopeRef: row.scope,
                title: row.title,
                sourcePath: row.jobs[0]?.sourcePath,
                raw: row.jobs[0]?.raw,
              })}
              <CuiTableCell
                class={`batch-header-row${expanded ? ' batch-expanded' : ''}${selectedRowId === row.batchId ? ' selected-row' : ''}`}
                rowId={row.batchId}
                selected={selectedRowId === row.batchId}
                collapsible={true}
                {expanded}
                expandLabel={`Toggle batch ${row.title}`}
                ariaLabel={`Toggle batch ${row.title}`}
                statusColor={stageBarColor(row.aggregateStatus)}
                statusLabel={formatStageLabel(row.aggregateStatus)}
                leadClass="filename-cell"
                menuLabel={row.title}
                menuItems={buildBatchMenuItems(row)}
                onToggle={() => {
                  selectedRowId = row.batchId;
                  onToggleBatch(row.batchId);
                }}
                onclick={() => {
                  selectedRowId = row.batchId;
                  onToggleBatch(row.batchId);
                }}
              >
                {#snippet prefixCells()}
                  {#if !readOnly}
                    {@const batchIds = row.jobs.map((j) => j.jobId).filter(Boolean)}
                    {@const allBatchSelected =
                      batchIds.length > 0 && batchIds.every((id) => selectedJobIds.has(id))}
                    {@const someBatchSelected = batchIds.some((id) => selectedJobIds.has(id))}
                    <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
                    <td
                      class="dq-check-td"
                      onclick={(e) => e.stopPropagation()}
                      ondblclick={(e) => e.stopPropagation()}
                    >
                      <input
                        type="checkbox"
                        class="dq-checkbox"
                        aria-label={`Select batch ${row.title}`}
                        checked={allBatchSelected}
                        indeterminate={someBatchSelected && !allBatchSelected}
                        onclick={(e) => {
                          e.stopPropagation();
                          toggleBatchSelection(row);
                        }}
                        ondblclick={(e) => e.stopPropagation()}
                      />
                    </td>
                  {/if}
                {/snippet}

                {#snippet banner()}
                  {#if batchPoster && !failedPosters.has(batchPoster)}
                    <span class="dq-poster-thumb">
                      <img
                        src={batchPoster}
                        alt=""
                        loading="lazy"
                        onerror={() => failedPosters.add(batchPoster)}
                      />
                    </span>
                  {:else}
                    <span class="dq-row-banner is-batch">
                      <FolderKanban size={15} aria-hidden="true" />
                    </span>
                  {/if}
                {/snippet}

                {#snippet lead()}
                  <div class="batch-name-row">
                    <span class="batch-name" title={row.title}>{row.title}</span>
                    <span class="batch-count">
                      ({row.jobs.length} {row.jobs.length === 1 ? 'job' : 'jobs'})
                    </span>
                    <Tag variant="neutral" size="xs" label={row.scope.toUpperCase()} />
                  </div>
                  <div class="dq-meta-row">
                    <Badge
                      tone={row.jobType === 'sub' ? 'info' : 'primary'}
                      size="xs"
                      text={row.jobType === 'sub' ? 'SUB' : 'DUB'}
                    />
                    <Badge tone={bSrc.tone} size="xs" text={bSrc.label} />
                    <span class="mono dq-id" title={row.batchId}>#{shortId(row.batchId)}</span>
                  </div>
                {/snippet}

                {#snippet cells()}
                  <td>
                    <Badge
                      tone={statusBadgeTone(row.aggregateStatus)}
                      dot={bSt.dot}
                      size="xs"
                      text={formatStageLabel(row.aggregateStatus)}
                    />
                    {#if breakdown.length > 0}
                      <div class="batch-breakdown">
                        {#each breakdown as part, idx (part.label)}
                          {#if idx > 0}<span class="bd-sep">·</span>{/if}
                          <span class="bd-item" data-tone={part.tone}>{part.label}</span>
                        {/each}
                      </div>
                    {/if}
                  </td>
                  <td>
                    {@render progressTrack(
                      row.aggregateStatus,
                      row.aggregateProgress,
                      row.indeterminate,
                      `${row.doneCount}/${row.jobs.length} complete`,
                      row.awaitingCount > 0
                        ? `${row.awaitingCount} awaiting approval`
                        : row.activeCount > 0
                          ? `${row.activeCount} active in pipeline`
                          : null,
                    )}
                  </td>
                  <td class="num-cell" title={`Total credits across ${row.jobs.length} jobs`}>
                    <div class="num-primary">{formatCredits(row.totalCredits)}</div>
                    <div class="row-subline">total</div>
                  </td>
                  <td class="num-cell" title={row.updatedAt ?? ''}>
                    <div class="num-primary">{formatRelativeTime(row.updatedAt)}</div>
                    <div class="row-subline">{row.jobs.length} ep</div>
                  </td>
                  <td class="actions-cell">
                    <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
                    <div
                      class="dq-actions"
                      onclick={(e) => e.stopPropagation()}
                      ondblclick={(e) => e.stopPropagation()}
                    >
                      {#if !readOnly && row.canApproveBatch && onApproveBatch}
                        <Button
                          variant="primary"
                          size="sm"
                          disabled={bBusy}
                          loading={bBusyAction === 'approve'}
                          title={`Approve ${row.approvableCount} pending ${row.approvableCount === 1 ? 'job' : 'jobs'} with recommended fallback`}
                          onclick={(e) => {
                            e.stopPropagation();
                            onApproveBatch(row.batchId, {
                              strategy: 'recommended_fallback',
                              acknowledge_recheck: true,
                            });
                          }}
                        >
                          <Check size={12} aria-hidden="true" /> Approve All with Recommended
                        </Button>
                      {/if}
                      {#if !readOnly && row.canResumeBatch && onResumeBatch}
                        <Button
                          variant="primary"
                          size="sm"
                          disabled={bBusy}
                          loading={bBusyAction === 'resume'}
                          aria-label={`Resume batch ${row.title}`}
                          title="Resume all paused jobs in this batch"
                          onclick={(e) => {
                            e.stopPropagation();
                            onResumeBatch(row.batchId);
                          }}
                        >
                          <Play size={12} aria-hidden="true" /> Resume
                        </Button>
                      {/if}
                      {#if !readOnly && row.canPauseBatch && onPauseBatch}
                        <Button
                          variant="ghost"
                          size="sm"
                          disabled={bBusy}
                          loading={bBusyAction === 'pause'}
                          aria-label={`Pause batch ${row.title}`}
                          title="Pause active and waiting jobs in this batch"
                          onclick={(e) => {
                            e.stopPropagation();
                            onPauseBatch(row.batchId);
                          }}
                        >
                          <Pause size={12} aria-hidden="true" />
                        </Button>
                      {/if}
                      {#if !readOnly && row.canCancel}
                        <HoldToConfirmButton
                          label="Hold to Cancel Batch"
                          loadingLabel="Cancelling…"
                          ariaLabel={`Hold to cancel batch ${row.title}`}
                          title="Hold 1.2s to cancel all active jobs in this batch"
                          icon="cancel"
                          iconOnly
                          tone="warning"
                          size="xs"
                          holdMs={1200}
                          disabled={bBusy}
                          loading={bBusyAction === 'cancel'}
                          stopPropagation
                          onConfirm={() => onCancelBatch(row.batchId)}
                        />
                      {:else if !readOnly && row.canDelete}
                        <HoldToConfirmButton
                          label="Hold to Delete"
                          loadingLabel="Deleting…"
                          ariaLabel={`Hold to delete batch ${row.title}`}
                          title="Hold 1.2s to permanently delete this batch"
                          icon="delete"
                          iconOnly
                          tone="danger"
                          size="xs"
                          holdMs={1200}
                          disabled={bBusy}
                          loading={bBusyAction === 'delete'}
                          stopPropagation
                          onConfirm={() => onDeleteBatch(row.batchId)}
                        />
                      {/if}
                      <button
                        type="button"
                        class="dq-more-btn"
                        aria-label={`More actions for batch ${row.title}`}
                        title="More batch actions"
                        onclick={(e) =>
                          openContextMenuAt(
                            e,
                            row.title,
                            toContextMenuItems(buildBatchMenuItems(row)),
                          )}
                        ondblclick={(e) => e.stopPropagation()}
                      >
                        <MoreHorizontal size={14} aria-hidden="true" />
                      </button>
                    </div>
                  </td>
                {/snippet}

                {#snippet expandedContent()}
                  {#each row.jobs as child, childIdx (child.jobId)}
                    {@const isLastChild = childIdx === row.jobs.length - 1}
                    {@const childCredits = jobCreditsDisplay(child)}
                    {@const childSub = jobStatusSubline(child)}
                    {@const childDetail = jobStageDetail(child)}
                    <CuiTableCell
                      class={`transfer-row batch-child-row${child.status === 'failed' ? ' error-row' : ''}${selectedRowId === child.jobId ? ' selected-row' : ''}`}
                      tier={2}
                      rowId={child.jobId}
                      selected={selectedRowId === child.jobId}
                      error={child.status === 'failed'}
                      interactive={true}
                      statusColor={stageBarColor(child.status)}
                      statusLabel={formatStageLabel(child.status)}
                      leadClass="filename-cell batch-child-filename"
                      menuLabel={child.label}
                      menuItems={buildJobMenuItems(child)}
                      onclick={() => (selectedRowId = child.jobId)}
                      ondblclick={() => onOpenDetail(child.jobId)}
                      onkeydown={(e) => {
                        if (e.target !== e.currentTarget) return;
                        if (e.key === 'Enter' || e.key === ' ') {
                          e.preventDefault();
                          onOpenDetail(child.jobId);
                        }
                      }}
                    >
                      {#snippet prefixCells()}
                        {#if !readOnly}
                          <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
                          <td
                            class="dq-check-td"
                            onclick={(e) => e.stopPropagation()}
                            ondblclick={(e) => e.stopPropagation()}
                          >
                            <input
                              type="checkbox"
                              class="dq-checkbox"
                              aria-label={`Select ${child.label}`}
                              checked={selectedJobIds.has(child.jobId)}
                              onclick={(e) => {
                                e.stopPropagation();
                                toggleJobSelection(child.jobId, e.shiftKey);
                              }}
                              ondblclick={(e) => e.stopPropagation()}
                            />
                          </td>
                        {/if}
                      {/snippet}

                      {#snippet banner()}
                        <span class="dq-ltree-branch" aria-hidden="true">
                          <svg viewBox="0 0 14 28" width="14" height="28" fill="none">
                            <path
                              d={isLastChild ? 'M3 0V14H14' : 'M3 0V28M3 14H14'}
                              stroke="currentColor"
                              stroke-width="1.25"
                            />
                          </svg>
                        </span>
                        <span class="dq-row-banner is-child">
                          <FileAudio size={14} aria-hidden="true" />
                        </span>
                      {/snippet}

                      {#snippet lead()}
                        {@render jobLeadContent(child, row.batchId)}
                      {/snippet}

                      {#snippet cells()}
                        <td>
                          <DubbingStatusBadge status={child.status} showPool />
                          {#if childSub}
                            <div class="row-subline" title={childSub}>{childSub}</div>
                          {/if}
                        </td>
                        <td>
                          {@render progressTrack(
                            child.status,
                            child.progress,
                            child.indeterminate,
                            `Step ${child.stepIndex}/${child.stepTotal} · ${formatStageLabel(child.status)}`,
                            childDetail,
                          )}
                          {@render phaseChunkStrip(child)}
                        </td>
                        <td class="num-cell" title={childCredits.title}>
                          <div class="num-primary">{childCredits.primary}</div>
                          {#if childCredits.sub}
                            <div class="row-subline">{childCredits.sub}</div>
                          {/if}
                        </td>
                        <td class="num-cell" title={child.updatedAt ?? child.createdAt ?? ''}>
                          <div class="num-primary">
                            {formatRelativeTime(child.updatedAt ?? child.createdAt)}
                          </div>
                          {#if child.elapsedSeconds != null && child.elapsedSeconds > 0}
                            <div class="row-subline">{formatDurationSec(child.elapsedSeconds)}</div>
                          {:else if child.durationSec != null && child.durationSec > 0}
                            <div class="row-subline">{formatDurationSec(child.durationSec)}</div>
                          {/if}
                        </td>
                        <td class="actions-cell">{@render jobActions(child)}</td>
                      {/snippet}
                    </CuiTableCell>
                  {/each}
                {/snippet}
              </CuiTableCell>
            {/if}
          {/each}
        {/if}
      </tbody>
    </table>
  </div>

  <div class="pagination-footer-v2">
    <div class="dq-page-meta">
      <span class="page-info-v2">{paginationInfo}</span>
      <div class="dq-pagesize">
        <span class="sr-only">Rows per page</span>
        <LucianSelect
          ariaLabel="Rows per page"
          compact
          preferUp
          options={pageSizeOptions}
          value={String(pageSize)}
          onchange={(v) => {
            pageSize = Number(v) || PAGE_SIZE_OPTIONS[0];
          }}
        />
      </div>
    </div>
    <LucianPagination
      currentPage={effectivePage}
      {totalPages}
      onPage={(p) => (currentPage = p)}
      ariaLabel="Dubbing queue pagination"
    />
  </div>
</section>

{#if !readOnly && selectedJobIds.size > 0 && onBulkAction}
  <div class="dq-bulk-float" role="region" aria-label="Bulk queue actions">
    <LucianBulkDock
      selectedCount={selectedJobIds.size}
      totalCount={view.counts.all}
      countLabel={`${selectedJobIds.size} selected`}
      actions={bulkActions}
      alwaysVisible={false}
      onaction={handleBulkDockAction}
    />
  </div>
{/if}

<DubbingContextMenu
  open={ctxMenu.open}
  x={ctxMenu.x}
  y={ctxMenu.y}
  header={ctxMenu.header}
  items={ctxMenu.items}
  onClose={() => (ctxMenu = { ...ctxMenu, open: false })}
/>

<Modal
  open={pendingAction !== null}
  onClose={() => (pendingAction = null)}
  maxWidth="460px"
  accent={pendingAction?.kind.startsWith('cancel') ? 'var(--cui-warning)' : 'var(--cui-danger)'}
  ariaLabel="Confirm dubbing action"
>
  {#snippet header()}
    {#if pendingAction}
      {@const isCancel = pendingAction.kind.startsWith('cancel')}
      <div class="dq-confirm-head">
        <h3 class="modal-title">
          {pendingAction.kind === 'cancel-batch'
            ? 'Cancel Dubbing Batch'
            : pendingAction.kind === 'delete-batch'
              ? 'Delete Dubbing Batch'
              : isCancel
                ? 'Cancel Dubbing Job'
                : 'Delete Dubbing Job'}
        </h3>
        <button
          type="button"
          class="cui-icon-button"
          aria-label="Close confirmation"
          onclick={() => (pendingAction = null)}
        >
          <X size={18} aria-hidden="true" />
        </button>
      </div>
    {/if}
  {/snippet}

  {#if pendingAction}
    {@const isCancel = pendingAction.kind.startsWith('cancel')}
    <div class="dq-confirm-body">
      <div class="dq-confirm-target">
        <strong>{pendingAction.title}</strong>
        <span class="mono dq-confirm-status">{pendingAction.status} · #{shortId(pendingAction.id)}</span>
      </div>
      <p class="dq-confirm-detail">{pendingAction.detail}</p>
      <div class="dq-confirm-footer">
        <Button variant="ghost" size="sm" onclick={() => (pendingAction = null)}>Keep</Button>
        <HoldToConfirmButton
          label={isCancel ? 'Hold to Confirm Cancel' : 'Hold to Confirm Delete'}
          loadingLabel={isCancel ? 'Cancelling…' : 'Deleting…'}
          icon={isCancel ? 'cancel' : 'delete'}
          tone={isCancel ? 'warning' : 'danger'}
          size="md"
          holdMs={1200}
          onConfirm={executePendingAction}
        />
      </div>
    </div>
  {/if}
</Modal>

<style>
  .section-box {
    --section-edge: color-mix(in srgb, var(--cui-line-strong) 78%, var(--cui-primary) 16%);
    flex: none;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-width: 0;
    background:
      linear-gradient(135deg, var(--section-edge) 0 9.8px, transparent 10.1px),
      linear-gradient(315deg, var(--section-edge) 0 9.8px, transparent 10.1px),
      linear-gradient(
          90deg,
          transparent,
          color-mix(in srgb, var(--cui-primary) 42%, transparent) 24% 76%,
          transparent
        )
        top center / 92% 1px no-repeat,
      linear-gradient(
        180deg,
        color-mix(in srgb, var(--cui-surface-3) 82%, var(--cui-info) 4%) 0%,
        color-mix(in srgb, var(--cui-surface-2) 86%, transparent) 100%
      );
    background-origin: border-box;
    border: 1px solid color-mix(in srgb, var(--cui-line-strong) 78%, var(--cui-primary) 12%);
    border-radius: 0;
    clip-path: var(--cui-chamfer-lg);
    box-shadow:
      0 18px 42px var(--cui-shadow-color-strong),
      inset 0 1px 0 color-mix(in srgb, var(--cui-text-primary) 8%, transparent);
  }

  .toolbar {
    flex: none;
    padding: var(--cui-space-sm) var(--cui-space-md);
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 14px;
    background: color-mix(in srgb, var(--cui-surface-3) 82%, var(--cui-primary) 3%);
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line-strong) 78%, transparent);
  }

  .toolbar-filters {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 10px;
    min-width: 0;
  }

  .toolbar-actions {
    display: flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 8px;
    min-width: 0;
    margin-left: auto;
  }

  .pill-group {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    max-width: 100%;
  }

  .pill-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs) / 1.2 var(--cui-font-body);
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition:
      background-color 0.25s var(--ux-ease),
      color 0.2s var(--ux-ease),
      border-color 0.2s var(--ux-ease),
      transform 0.35s var(--ux-spring);
  }

  .pill-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-2);
  }

  .pill-btn:active {
    transform: scale(0.95);
  }

  .pill-btn.active {
    --pill-edge: var(--cui-glass-border-active);
    color: var(--cui-primary);
    border-color: var(--pill-edge);
    background:
      linear-gradient(135deg, var(--pill-edge) 0 4.5px, transparent 4.8px),
      linear-gradient(315deg, var(--pill-edge) 0 4.5px, transparent 4.8px),
      var(--cui-surface-active);
    background-origin: border-box;
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 22%, transparent));
  }

  .pill-btn.is-attention {
    color: var(--cui-warning);
    background: color-mix(in srgb, var(--cui-warning) 9%, transparent);
  }

  .pill-btn.is-danger {
    color: var(--cui-danger);
    background: color-mix(in srgb, var(--cui-danger) 9%, transparent);
  }

  .u019 .pill-btn i {
    display: grid;
    place-items: center;
    width: 0;
    height: 15px;
    overflow: hidden;
    opacity: 0;
    margin-right: -6px;
    transition:
      width 0.4s var(--ux-spring),
      margin 0.4s var(--ux-spring),
      opacity 0.2s var(--ux-ease);
  }

  .u019 .pill-btn svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u019 [aria-pressed='true'] i {
    width: 15px;
    margin-right: 0;
    opacity: 1;
  }

  .pill-count {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 700;
    opacity: 0.85;
  }

  .source-pills {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    background: color-mix(in srgb, var(--cui-surface-1) 88%, var(--cui-surface-3) 12%);
    border: 1px solid color-mix(in srgb, var(--cui-line-strong) 75%, transparent);
    clip-path: var(--cui-chamfer-xs);
  }

  .source-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 26px;
    padding: 0 8px;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    font-size: 0.7rem;
    font-weight: 600;
    cursor: pointer;
    clip-path: var(--cui-chamfer-xs);
    transition:
      background-color 0.2s var(--ux-ease),
      color 0.2s var(--ux-ease);
  }

  .source-pill:hover {
    color: var(--cui-text-primary);
  }

  .source-pill.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
  }

  .search {
    height: 32px;
    width: 220px;
    min-width: 150px;
    flex: 0 1 220px;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0 10px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background: color-mix(in srgb, var(--cui-surface-1) 88%, var(--cui-surface-3) 12%);
    border: 1px solid color-mix(in srgb, var(--cui-input-border) 78%, transparent);
    color: var(--cui-text-secondary);
  }

  .search:focus-within {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font: inherit;
    font-size: var(--cui-text-xs);
  }

  .search-clear {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
  }

  .search-clear:hover {
    color: var(--cui-text-primary);
  }

  .table-wrapper {
    --cui-table-thead-h: 44px;
    --cui-table-row-h: 68px;
    flex: none;
    min-height: calc(var(--cui-table-thead-h) + var(--cui-table-slots, 8) * var(--cui-table-row-h));
    box-sizing: border-box;
    overflow-x: auto;
    overflow-y: visible;
    overscroll-behavior-x: contain;
    scrollbar-gutter: stable;
    scrollbar-color: color-mix(in srgb, var(--cui-primary) 35%, transparent) transparent;
    scrollbar-width: thin;
  }

  .data-table {
    --cui-table-row-h: 68px;
    width: 100%;
    min-width: 840px;
    border-collapse: collapse;
    table-layout: fixed;
  }

  .data-table thead {
    position: sticky;
    top: 0;
    height: 44px;
    background: color-mix(in srgb, var(--cui-surface-3) 96%, var(--cui-info) 4%);
    z-index: 10;
    -webkit-backdrop-filter: blur(10px);
    backdrop-filter: blur(10px);
  }

  .data-table th {
    height: 44px;
    padding: 0.5rem 0.65rem;
    text-align: left;
    font-size: 0.7rem;
    font-weight: 800;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line-strong) 85%, var(--cui-primary) 15%);
    user-select: none;
  }

  .data-table th.num-th {
    text-align: right;
  }

  .sort-button {
    display: flex;
    width: calc(100% + 1.3rem);
    min-height: 34px;
    align-items: center;
    gap: 4px;
    margin: -0.5rem -0.65rem;
    padding: 0.5rem 0.65rem;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-transform: inherit;
    letter-spacing: inherit;
    white-space: nowrap;
    cursor: pointer;
  }

  .sort-button:hover {
    color: var(--cui-text-primary);
  }

  .sort-button--num {
    justify-content: flex-end;
  }

  .sort-button:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }

  .th-content {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .th-content--num {
    justify-content: flex-end;
  }

  .sort-icon {
    display: inline-flex;
    opacity: 0.45;
  }

  .sort-icon.active {
    opacity: 1;
    color: var(--cui-primary);
  }

  .data-table :global(td) {
    padding: 0.5rem 0.65rem;
    font-size: var(--cui-text-xs);
    line-height: 1.35;
    color: var(--cui-text-secondary);
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 72%, transparent);
    vertical-align: middle;
  }

  .dq-poster-thumb {
    display: grid;
    place-items: center;
    width: 32px;
    height: 48px;
    overflow: hidden;
    background: var(--cui-surface-3);
    border: 1px solid color-mix(in srgb, var(--cui-line) 75%, transparent);
    clip-path: var(--cui-chamfer-xs);
  }

  .dq-poster-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .dq-row-banner {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    background: color-mix(in srgb, var(--cui-surface-3) 85%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-line) 75%, transparent);
    color: var(--cui-text-secondary);
    clip-path: var(--cui-chamfer-xs);
  }

  .dq-row-banner.is-batch {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-3));
    border-color: color-mix(in srgb, var(--cui-primary) 32%, transparent);
    color: var(--cui-primary);
  }

  .dq-row-banner.is-child {
    width: 24px;
    height: 24px;
    opacity: 0.85;
  }

  .dq-check-th,
  .dq-check-td {
    width: 34px;
    text-align: center;
    padding: 0.5rem 0.35rem !important;
  }

  .dq-checkbox {
    width: 15px;
    height: 15px;
    accent-color: var(--cui-primary);
    cursor: pointer;
    vertical-align: middle;
  }

  .dq-ltree-branch {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 28px;
    margin-right: 4px;
    color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-line-strong));
    flex: none;
  }

  .dq-more-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 1px solid transparent;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    clip-path: var(--cui-chamfer-xs);
  }

  .dq-more-btn:hover {
    color: var(--cui-primary);
    background: var(--cui-surface-3);
    border-color: var(--cui-line);
  }

  .dq-chunks {
    display: grid;
    grid-template-columns: repeat(8, minmax(0, 1fr));
    gap: 2px;
    width: 100%;
    margin-top: 4px;
  }

  .dq-chunk {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 7.5px;
    font-weight: 700;
    letter-spacing: 0.01em;
    line-height: 1;
  }

  .dq-chunk-bar {
    display: block;
    width: 100%;
    height: 4px;
    border-radius: 1px;
    background: color-mix(in srgb, var(--cui-line-strong) 55%, var(--cui-surface-0));
    transition: background-color 0.25s ease, box-shadow 0.25s ease;
  }

  .dq-chunk-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
  }

  .dq-chunk[data-state='done'] {
    color: var(--cui-success);
  }

  .dq-chunk[data-state='done'] .dq-chunk-bar {
    background: var(--cui-success);
  }

  .dq-chunk[data-state='active'] {
    color: var(--cui-primary);
  }

  .dq-chunk[data-state='active'] .dq-chunk-bar {
    background: linear-gradient(
      90deg,
      var(--cui-primary) 0%,
      color-mix(in srgb, var(--cui-primary) 60%, white) 50%,
      var(--cui-primary) 100%
    );
    background-size: 200% 100%;
    animation: dq-chunk-pulse 1.6s ease-in-out infinite;
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .dq-chunk[data-state='waiting'] {
    color: var(--cui-info);
  }

  .dq-chunk[data-state='waiting'] .dq-chunk-bar {
    background: color-mix(in srgb, var(--cui-info) 65%, transparent);
  }

  .dq-chunk[data-state='paused'] {
    color: var(--cui-warning);
  }

  .dq-chunk[data-state='paused'] .dq-chunk-bar {
    background: var(--cui-warning);
  }

  .dq-chunk[data-state='error'] {
    color: var(--cui-danger);
  }

  .dq-chunk[data-state='error'] .dq-chunk-bar {
    background: var(--cui-danger);
  }

  @keyframes dq-chunk-pulse {
    0%, 100% {
      background-position: 0% 50%;
    }
    50% {
      background-position: 100% 50%;
    }
  }

  .dq-bulk-float {
    position: sticky;
    bottom: 12px;
    z-index: 30;
    margin-top: 8px;
  }

  .data-table :global(tr.transfer-row) {
    background: color-mix(in srgb, var(--cui-surface-2) 76%, var(--cui-surface-3) 14%);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
    cursor: pointer;
  }

  .data-table :global(tr.transfer-row:hover) {
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-3) 76%);
  }

  .data-table :global(tr.error-row) {
    background: color-mix(in srgb, var(--cui-danger) 7%, var(--cui-surface-2) 86%);
  }

  .data-table :global(tr.selected-row) {
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2) 84%);
  }

  .data-table :global(tr.batch-header-row) {
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-3) 84%);
    cursor: pointer;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .data-table :global(tr.batch-header-row:hover) {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-3) 86%);
  }

  .data-table :global(tr.batch-header-row.batch-expanded) {
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-3) 86%);
  }

  .data-table :global(tr.batch-child-row) {
    background: color-mix(in srgb, var(--cui-surface-2) 90%, var(--cui-surface-3) 10%);
  }

  .data-table :global(tr.transfer-row:focus-visible),
  .data-table :global(tr.batch-header-row:focus-visible) {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }

  .dq-title-row,
  .batch-name-row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  .dq-title-btn {
    padding: 0;
    border: 0;
    background: transparent;
    font-family: inherit;
    font-size: 0.8125rem;
    font-weight: 600;
    color: var(--cui-text-primary);
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
    min-width: 0;
  }

  .dq-title-btn:hover {
    color: var(--cui-primary);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .batch-name {
    font-size: 0.8125rem;
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .batch-count {
    flex: none;
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    color: var(--cui-text-secondary);
  }

  .dq-meta-row {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 3px;
    min-width: 0;
  }

  .dq-filename {
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }

  .dq-id {
    flex: none;
    font-size: 0.66rem;
    color: var(--cui-text-tertiary);
  }

  .dq-error-line {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
    font-size: 0.68rem;
    color: var(--cui-danger);
    min-width: 0;
  }

  .dq-error-line :global(svg) {
    flex: none;
  }

  .dq-error-line span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dq-policy-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 5px;
  }

  .dq-policy-badge {
    max-width: 100%;
    min-width: 0;
  }

  .row-subline {
    margin-top: 3px;
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .batch-breakdown {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 3px;
    margin-top: 4px;
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
  }

  .bd-sep {
    color: var(--cui-text-tertiary);
  }

  .bd-item[data-tone='success'] {
    color: var(--cui-success);
  }

  .bd-item[data-tone='warning'] {
    color: var(--cui-warning);
  }

  .bd-item[data-tone='danger'] {
    color: var(--cui-danger);
  }

  .bd-item[data-tone='primary'] {
    color: var(--cui-primary);
  }

  .bd-item[data-tone='neutral'] {
    color: var(--cui-text-tertiary);
  }

  .progress-cell-v2 {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .progress-bar-v2 {
    position: relative;
    height: 6px;
    background: color-mix(in srgb, var(--cui-text-primary) 12%, var(--cui-surface-0));
    overflow: hidden;
  }

  .progress-fill-v2 {
    height: 100%;
    width: var(--progress, 0%);
    background: var(--bar-color, var(--cui-primary));
    transition: width 0.3s ease;
  }

  .progress-bar-v2.is-indeterminate .progress-fill-v2 {
    position: absolute;
    inset: 0 auto 0 0;
    animation: dq-indeterminate 1.4s ease-in-out infinite;
  }

  @keyframes dq-indeterminate {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(300%);
    }
  }

  .dq-progress-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .dq-stage {
    font-size: 0.68rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dq-stage-detail {
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .progress-text-v2 {
    font-size: 0.68rem;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    flex: none;
  }

  .num-cell {
    text-align: right;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .num-primary {
    font-size: 0.74rem;
    font-weight: 600;
    color: var(--cui-text-primary);
  }

  .actions-cell {
    text-align: right;
  }

  .dq-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 5px;
    max-width: 100%;
  }

  .dq-actions :global(button:not(.u003-btn)) {
    min-height: 28px;
    height: 28px;
    padding: 0 8px;
    gap: 4px;
    font-family: var(--cui-font-body);
    font-size: 0.7rem;
    font-weight: 600;
    letter-spacing: 0.01em;
    text-transform: none;
    max-width: 100%;
  }

  .table-empty-cell {
    text-align: center;
    padding: 2.5rem 1rem !important;
    color: var(--cui-text-tertiary);
  }

  .empty-state-inline {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }

  .inline-link {
    background: transparent;
    border: 0;
    color: var(--cui-primary);
    text-decoration: underline;
    cursor: pointer;
    margin-left: 0.35rem;
  }

  .pagination-footer-v2 {
    flex: none;
    padding: 0.55rem 1rem;
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.6rem 1rem;
    border-top: 1px solid color-mix(in srgb, var(--cui-line-strong) 78%, transparent);
    background: color-mix(in srgb, var(--cui-surface-3) 82%, transparent);
  }

  .dq-page-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.75rem;
  }

  .page-info-v2 {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    font-weight: 600;
  }

  .dq-pagesize {
    min-width: 136px;
    width: 136px;
  }

  .skeleton-box {
    height: 16px;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-text-primary) 3%, transparent) 25%,
      color-mix(in srgb, var(--cui-text-primary) 8%, transparent),
      color-mix(in srgb, var(--cui-text-primary) 3%, transparent) 75%
    );
    background-size: 200% 100%;
    animation: dq-shimmer 1.5s infinite;
  }

  .progress-skeleton {
    height: 8px;
  }

  @keyframes dq-shimmer {
    0% {
      background-position: -200% 0;
    }
    100% {
      background-position: 200% 0;
    }
  }

  .dq-confirm-head {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }

  .dq-confirm-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .dq-confirm-target {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 10px 12px;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    clip-path: var(--cui-chamfer-sm);
  }

  .dq-confirm-target strong {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }

  .dq-confirm-status {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .dq-confirm-detail {
    margin: 0;
    font-size: var(--cui-text-sm);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }

  .dq-confirm-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--cui-space-sm);
    padding-top: var(--cui-space-xs);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }

  @media (max-width: 768px) {
    .table-wrapper {
      min-height: 0;
    }

    .toolbar {
      padding: var(--cui-space-sm);
    }

    .toolbar-actions {
      width: 100%;
      margin-left: 0;
      flex-wrap: wrap;
    }

    .search {
      width: 100%;
      flex: 1 1 180px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .data-table :global(tr.transfer-row),
    .data-table :global(tr.batch-header-row),
    .progress-fill-v2,
    .pill-btn,
    .u019 .pill-btn i {
      transition: none !important;
    }
    .pill-btn:active {
      transform: none;
    }
    .progress-bar-v2.is-indeterminate .progress-fill-v2,
    .skeleton-box {
      animation: none !important;
    }
  }
</style>
