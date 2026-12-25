<!-- Lucian UX/UI Prompt #038 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#038 -->
<script lang="ts">
  import {
    ArrowUpDown,
    Check,
    ChevronDown,
    ChevronUp,
    ChevronsDownUp,
    ChevronsUpDown,
    Eye,
    FileAudio,
    FolderKanban,
    Inbox,
    RotateCcw,
    Search,
    Square,
    Trash2,
  } from 'lucide-svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import {
    Badge,
    Button,
    CuiTableCell,
    Tag,
    dubbingStatusBadge,
    sourceBadge,
    type CuiTableCellMenuItem,
  } from '@media-set/core-ui';
  import type {
    DubbingApprovePayload,
    DubbingBatchRecord,
    RetryDubbingJobRequest,
  } from '$lib/api/dubbing';
  import type { DubbingLiveEvent, DubbingQueueFilter } from '$lib/stores/dubbing.svelte';
  import LucianPagination from '$lib/components/ui/LucianPagination.svelte';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import {
    formatPaginationRange,
    PAGE_SIZE_OPTIONS,
  } from '$lib/components/downloads/downloadsHelpers';
  import { resolveDubbingPosterUrl, type MediaPosterIndex } from '$lib/utils/mediaPosterLookup';
  import {
    buildDubbingQueueRows,
    countDubbingSources,
    formatCredits,
    formatIntroOutroBadge,
    formatStageLabel,
    sortDubbingQueueRows,
    statusBadgeTone,
    type DubbingQueueRow,
    type DubbingSortColumn,
    type DubbingSortDirection,
    type DubbingSourceFilter,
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
    readOnly?: boolean;
    onFilterChange: (filter: DubbingQueueFilter) => void;
    onSearchChange: (value: string) => void;
    onToggleBatch: (batchId: string) => void;
    onExpandAll: () => void;
    onCollapseAll: () => void;
    onOpenDetail: (jobId: string) => void;
    onApproveJob: (jobId: string, payload?: DubbingApprovePayload) => void;
    onApproveBatch?: (batchId: string, payload?: DubbingApprovePayload) => void;
    onReviewCues?: (jobId: string) => void;
    onCancelJob: (jobId: string) => void;
    onRetryJob: (jobId: string, optionsOrEnableAsr?: boolean | RetryDubbingJobRequest) => void;
    onReconcileTts?: (jobId: string) => void;
    onDeleteJob: (jobId: string) => void;
    onCancelBatch: (batchId: string) => void;
    onDeleteBatch: (batchId: string) => void;
  }

  let {
    batches,
    posterIndex = null,
    loading,
    filter,
    search,
    expandedBatches,
    liveByJobId,
    busyIds = new Set<string>(),
    readOnly = false,
    onFilterChange,
    onSearchChange,
    onToggleBatch,
    onExpandAll,
    onCollapseAll,
    onOpenDetail,
    onApproveJob,
    onApproveBatch,
    onReviewCues,
    onCancelJob,
    onRetryJob,
    onReconcileTts,
    onDeleteJob,
    onCancelBatch,
    onDeleteBatch,
  }: Props = $props();

  let sourceFilter = $state<DubbingSourceFilter>('all');
  let sortBy = $state<DubbingSortColumn>('label');
  let sortDir = $state<DubbingSortDirection>('asc');
  let selectedRowId = $state<string | null>(null);
  let currentPage = $state(1);
  let pageSize = $state<number>(8);

  let isSourceDropdownOpen = $state(false);
  let isStatusDropdownOpen = $state(false);
  let failedPosters = new SvelteSet<string>();

  const sourceCounts = $derived(countDubbingSources(batches));
  const pageSizeOptions = PAGE_SIZE_OPTIONS.map((opt) => ({
    value: String(opt),
    label: `${opt} / page`,
  }));

  const view = $derived(buildDubbingQueueRows(batches, filter, search, liveByJobId, sourceFilter));
  const sortedRows = $derived(sortDubbingQueueRows(view.rows, sortBy, sortDir));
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
    formatPaginationRange(effectivePage, pageSize, sortedRows.length),
  );

  const hasMultiJobBatches = $derived(sortedRows.some((r) => r.kind === 'batch'));
  const allExpanded = $derived(
    hasMultiJobBatches &&
      sortedRows.every((r) => r.kind !== 'batch' || expandedBatches.has(r.batchId)),
  );

  let prevResetSig = '';
  $effect(() => {
    const sig = `${filter}|${sourceFilter}|${search}|${sortBy}|${sortDir}|${pageSize}`;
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

  const STATUS_OPTIONS: ReadonlyArray<{ id: DubbingQueueFilter; label: string }> = [
    { id: 'all', label: 'All' },
    { id: 'active', label: 'Running' },
    { id: 'awaiting', label: 'Awaiting' },
    { id: 'done', label: 'Done' },
    { id: 'stopped', label: 'Failed / Cancelled' },
  ];

  function statusOptionLabel(id: DubbingQueueFilter): string {
    return STATUS_OPTIONS.find((opt) => opt.id === id)?.label ?? 'All';
  }

  function sourceOptionLabel(id: DubbingSourceFilter): string {
    return SOURCE_OPTIONS.find((opt) => opt.id === id)?.label ?? 'All';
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

  function buildJobMenuItems(job: NormalizedQueueJob): CuiTableCellMenuItem[] {
    const items: CuiTableCellMenuItem[] = [
      {
        id: 'inspect',
        label: 'Inspect Job',
        onSelect: () => onOpenDetail(job.jobId),
      },
    ];
    if (readOnly) return items;
    if (job.actions.canApprove) {
      items.push(
        {
          id: 'approve-fallback',
          label: 'Approve (Fallback)',
          tone: 'primary',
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
    if (job.actions.canCancel) {
      items.push({
        id: 'cancel',
        label: 'Cancel Job',
        onSelect: () => onCancelJob(job.jobId),
      });
    }
    if (job.actions.canRetryMediaAsr) {
      items.push({
        id: 'retry-media-asr',
        label: 'Retry with Whisper ASR',
        tone: 'primary',
        onSelect: () => onRetryJob(job.jobId, { from_step: 'transcribing', enable_asr: true }),
      });
    } else if (job.actions.canReconcileTts && onReconcileTts) {
      items.push({
        id: 'reconcile-tts',
        label: 'Reconcile TTS & Resume',
        tone: 'primary',
        onSelect: () => onReconcileTts(job.jobId),
      });
    } else if (job.actions.canRetryPublish) {
      items.push({
        id: 'retry-publish',
        label: 'Retry Publish ($0)',
        tone: 'primary',
        onSelect: () => onRetryJob(job.jobId, { from_step: 'publishing' }),
      });
    } else if (job.actions.canRetry) {
      items.push({
        id: 'retry',
        label: job.actions.highlightRetryAsr ? 'Retry with Whisper ASR' : 'Retry Job',
        tone: 'primary',
        onSelect: () =>
          onRetryJob(
            job.jobId,
            job.actions.highlightRetryAsr
              ? { from_step: 'transcribing', enable_asr: true }
              : { from_step: job.resumableFromStep ?? 'auto' },
          ),
      });
    }
    if (job.actions.canDelete) {
      items.push({
        id: 'delete',
        label: 'Delete Job',
        tone: 'danger',
        separatorBefore: true,
        onSelect: () => onDeleteJob(job.jobId),
      });
    }
    return items;
  }

  function buildBatchMenuItems(
    batch: Extract<DubbingQueueRow, { kind: 'batch' }>,
  ): CuiTableCellMenuItem[] {
    const items: CuiTableCellMenuItem[] = [];
    if (readOnly) return items;
    if (batch.canApproveBatch && onApproveBatch) {
      items.push({
        id: 'approve-batch',
        label: 'Approve All with Recommended',
        tone: 'primary',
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
        label: 'Cancel Batch',
        onSelect: () => onCancelBatch(batch.batchId),
      });
    }
    if (batch.canDelete) {
      items.push({
        id: 'delete-batch',
        label: 'Delete Batch',
        tone: 'danger',
        separatorBefore: items.length > 0,
        onSelect: () => onDeleteBatch(batch.batchId),
      });
    }
    return items;
  }

  function hideContextMenu() {
    isSourceDropdownOpen = false;
    isStatusDropdownOpen = false;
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
      hideContextMenu();
    }
  }
</script>

<svelte:window
  onclick={hideContextMenu}
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      isSourceDropdownOpen = false;
      isStatusDropdownOpen = false;
      hideContextMenu();
    }
  }}
/>

{#snippet sortIcon(column: DubbingSortColumn)}
  <span class="sort-icon" class:active={sortBy === column} aria-hidden="true">
    {#if sortBy !== column}
      <ArrowUpDown size={14} />
    {:else if sortDir === 'asc'}
      <ChevronUp size={14} />
    {:else}
      <ChevronDown size={14} />
    {/if}
  </span>
{/snippet}

{#snippet jobActions(job: NormalizedQueueJob)}
  {@const isBusy = busyIds.has(job.jobId)}
  <div class="dq-actions">
    <Button
      variant="ghost"
      size="sm"
      iconOnly
      aria-label={`Inspect ${job.label}`}
      title="Job Inspector"
      onclick={(e) => {
        e.stopPropagation();
        onOpenDetail(job.jobId);
      }}
    >
      <Eye size={14} aria-hidden="true" />
    </Button>
    {#if !readOnly && job.actions.canApprove}
      {@const recName = job.recommendedFallbackVoice?.voice_name}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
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
        <Check size={13} aria-hidden="true" /> Approve (Fallback)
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
    {#if !readOnly && job.actions.canCancel}
      <Button
        variant="ghost"
        size="sm"
        iconOnly
        disabled={isBusy}
        aria-label={`Cancel ${job.label}`}
        title="Cancel job"
        onclick={(e) => {
          e.stopPropagation();
          onCancelJob(job.jobId);
        }}
      >
        <Square size={13} aria-hidden="true" />
      </Button>
    {/if}
    {#if !readOnly && job.actions.canRetryMediaAsr}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
        aria-label={`Retry ${job.label} with Whisper ASR`}
        title="Preserve stems and retry with Whisper ASR"
        onclick={(e) => {
          e.stopPropagation();
          onRetryJob(job.jobId, { from_step: 'transcribing', enable_asr: true });
        }}
      >
        Retry with Whisper ASR
      </Button>
    {:else if !readOnly && job.actions.canReconcileTts && onReconcileTts}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
        aria-label={`Reconcile TTS and resume ${job.label}`}
        title="Reconcile uncertain TTS holds and resume synthesis"
        onclick={(e) => {
          e.stopPropagation();
          onReconcileTts(job.jobId);
        }}
      >
        Reconcile TTS &amp; Resume
      </Button>
    {:else if !readOnly && job.actions.canRetryPublish}
      <Button
        variant="primary"
        size="sm"
        disabled={isBusy}
        aria-label={`Retry publish for ${job.label}`}
        title="Republish existing mix at $0 TTS credit"
        onclick={(e) => {
          e.stopPropagation();
          onRetryJob(job.jobId, { from_step: 'publishing' });
        }}
      >
        Retry Publish ($0)
      </Button>
    {:else if !readOnly && job.actions.canRetry}
      <Button
        variant="ghost"
        size="sm"
        iconOnly
        disabled={isBusy}
        aria-label={`Retry ${job.label}`}
        title={job.actions.highlightRetryAsr ? 'Retry with Whisper ASR' : 'Retry job'}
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
        <RotateCcw size={14} aria-hidden="true" />
      </Button>
    {/if}
    {#if !readOnly && job.actions.canDelete}
      <Button
        variant="danger"
        size="sm"
        iconOnly
        disabled={isBusy}
        aria-label={`Delete ${job.label}`}
        title="Delete job"
        onclick={(e) => {
          e.stopPropagation();
          onDeleteJob(job.jobId);
        }}
      >
        <Trash2 size={14} aria-hidden="true" />
      </Button>
    {/if}
  </div>
{/snippet}

{#snippet progressTrack(status: string, progress: number | null, indeterminate: boolean)}
  <div class="progress-cell-v2">
    <div class="progress-bar-v2" class:is-indeterminate={indeterminate}>
      <div
        class="progress-fill-v2"
        style="--progress:{indeterminate ? 35 : pct(progress)}%;--bar-color:{stageBarColor(status)};"
      ></div>
    </div>
    <div class="dq-progress-meta">
      <span class="dq-stage">{formatStageLabel(status)}</span>
      <span class="progress-text-v2">{indeterminate ? '…' : `${pct(progress)}%`}</span>
    </div>
  </div>
{/snippet}

<section class="section-box" aria-labelledby="dubbing-queue-heading">
  <div class="toolbar">
    <div class="toolbar-left">
      <h2 id="dubbing-queue-heading" class="sr-only">Dubbing Queue</h2>
      <div class="search">
        <Search size={15} aria-hidden="true" />
        <input
          type="search"
          placeholder="Search title, label, job ID, path…"
          aria-label="Search dubbing queue"
          value={search}
          oninput={(e) => onSearchChange((e.currentTarget as HTMLInputElement).value)}
        />
      </div>
      <span class="mono dq-count">{view.counts.all} {view.counts.all === 1 ? 'job' : 'jobs'}</span>
    </div>

    <div class="toolbar-actions">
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
      <div class="dq-pagesize">
        <span class="sr-only">Rows per page</span>
        <LucianSelect
          ariaLabel="Rows per page"
          options={pageSizeOptions}
          value={String(pageSize)}
          onchange={(v) => {
            pageSize = Number(v) || 20;
          }}
        />
      </div>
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
          <th style="width:31%;" aria-sort={getAriaSort('label')}>
            <button type="button" class="sort-button" onclick={() => toggleSort('label')}>
              <span class="th-label">Media / Job</span>
              {@render sortIcon('label')}
            </button>
          </th>
          <th style="width:12%;" class="status-filter-th" aria-label="Source">
            <div class="th-content status-filter-header">
              <div class="status-dropdown-wrapper">
                <button
                  type="button"
                  class="status-dropdown-trigger"
                  class:open={isSourceDropdownOpen}
                  aria-label="Filter dubbing queue by source"
                  aria-haspopup="menu"
                  aria-expanded={isSourceDropdownOpen}
                  onclick={(e) => {
                    e.stopPropagation();
                    isStatusDropdownOpen = false;
                    isSourceDropdownOpen = !isSourceDropdownOpen;
                  }}
                >
                  <span class="filter-label">Source</span>
                  {#if sourceFilter === 'all'}
                    <Badge tone="neutral" size="xs" text="All" />
                  {:else}
                    {@const sfBadge = sourceBadge(sourceFilter)}
                    <Badge tone={sfBadge.tone} size="xs" text={sfBadge.label} />
                  {/if}
                  <span class="dropdown-count">({sourceCounts[sourceFilter]})</span>
                  <span class="dropdown-arrow" class:open={isSourceDropdownOpen}>
                    <ChevronDown size={13} aria-hidden="true" />
                  </span>
                </button>
                {#if isSourceDropdownOpen}
                  <button
                    type="button"
                    class="dropdown-backdrop"
                    aria-label="Close source filter"
                    onclick={() => (isSourceDropdownOpen = false)}
                  ></button>
                  <div class="status-dropdown-menu" role="menu" aria-label="Source filter">
                    {#each SOURCE_OPTIONS as opt (opt.id)}
                      <button
                        type="button"
                        role="menuitemradio"
                        class="status-option"
                        class:selected={sourceFilter === opt.id}
                        aria-checked={sourceFilter === opt.id}
                        onclick={() => {
                          sourceFilter = opt.id;
                          isSourceDropdownOpen = false;
                        }}
                      >
                        {#if opt.id === 'all'}
                          <Badge tone="neutral" size="xs" text={opt.label} />
                        {:else}
                          {@const optSrc = sourceBadge(opt.id)}
                          <Badge tone={optSrc.tone} size="xs" text={optSrc.label} />
                        {/if}
                        <span class="count">({sourceCounts[opt.id]})</span>
                        {#if sourceFilter === opt.id}
                          <span class="check-icon"><Check size={14} aria-hidden="true" /></span>
                        {/if}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            </div>
          </th>
          <th style="width:15%;" class="status-filter-th" aria-label="Status">
            <div class="th-content status-filter-header">
              <div class="status-dropdown-wrapper">
                <button
                  type="button"
                  class="status-dropdown-trigger"
                  class:open={isStatusDropdownOpen}
                  aria-label="Filter dubbing queue by status"
                  aria-haspopup="menu"
                  aria-expanded={isStatusDropdownOpen}
                  onclick={(e) => {
                    e.stopPropagation();
                    isSourceDropdownOpen = false;
                    isStatusDropdownOpen = !isStatusDropdownOpen;
                  }}
                >
                  <span class="filter-label">Status</span>
                  {#if filter === 'all'}
                    <Badge tone="neutral" size="xs" text="All" />
                  {:else}
                    {@const curDub = dubbingStatusBadge(filter)}
                    <Badge
                      tone={curDub.tone}
                      dot={curDub.dot}
                      size="xs"
                      text={statusOptionLabel(filter)}
                    />
                  {/if}
                  <span class="dropdown-count">({view.counts[filter]})</span>
                  <span class="dropdown-arrow" class:open={isStatusDropdownOpen}>
                    <ChevronDown size={13} aria-hidden="true" />
                  </span>
                </button>
                {#if isStatusDropdownOpen}
                  <button
                    type="button"
                    class="dropdown-backdrop"
                    aria-label="Close status filter"
                    onclick={() => (isStatusDropdownOpen = false)}
                  ></button>
                  <div class="status-dropdown-menu" role="menu" aria-label="Status filter">
                    {#each STATUS_OPTIONS as opt (opt.id)}
                      <button
                        type="button"
                        role="menuitemradio"
                        class="status-option"
                        class:selected={filter === opt.id}
                        aria-checked={filter === opt.id}
                        onclick={() => {
                          onFilterChange(opt.id);
                          isStatusDropdownOpen = false;
                        }}
                      >
                        {#if opt.id === 'all'}
                          <Badge tone="neutral" size="xs" text={opt.label} />
                        {:else}
                          {@const optDub = dubbingStatusBadge(opt.id)}
                          <Badge
                            tone={optDub.tone}
                            dot={optDub.dot}
                            size="xs"
                            text={opt.label}
                          />
                        {/if}
                        <span class="count">({view.counts[opt.id]})</span>
                        {#if filter === opt.id}
                          <span class="check-icon"><Check size={14} aria-hidden="true" /></span>
                        {/if}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            </div>
          </th>
          <th style="width:16%;" aria-sort={getAriaSort('progress')}>
            <button type="button" class="sort-button" onclick={() => toggleSort('progress')}>
              <span class="th-label">Stage &amp; Progress</span>
              {@render sortIcon('progress')}
            </button>
          </th>
          <th style="width:8%;" class="num-th" aria-sort={getAriaSort('credits')}>
            <button
              type="button"
              class="sort-button sort-button--num"
              onclick={() => toggleSort('credits')}
            >
              <span class="th-label">Credits</span>
              {@render sortIcon('credits')}
            </button>
          </th>
          <th style="width:18%;" class="num-th">
            <div class="th-content th-content--num"><span class="th-label">Actions</span></div>
          </th>
        </tr>
      </thead>
      <tbody>
        {#if loading && pagedRows.length === 0}
          {#each [1, 2, 3, 4] as idx (idx)}
            <tr class="skeleton-row">
              <td><div class="skeleton-box" style="width:65%;"></div></td>
              <td><div class="skeleton-box" style="width:55px;"></div></td>
              <td><div class="skeleton-box" style="width:75px;"></div></td>
              <td><div class="skeleton-box progress-skeleton" style="width:100%;"></div></td>
              <td class="size-cell"><div class="skeleton-box" style="width:50px;"></div></td>
              <td class="actions-cell"><div class="skeleton-box" style="width:90px;"></div></td>
            </tr>
          {/each}
        {:else if pagedRows.length === 0}
          <tr>
            <td colspan="6" class="table-empty-cell">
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
                statusLabel={job.status || 'unknown'}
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
                  <div class="dq-title" title={job.label}>{job.label}</div>
                  <div class="mono dq-meta" title={job.sourcePath}>
                    {job.jobId || row.batch.scope_ref || '—'}
                  </div>
                  {#if (job.hybridAutoFallback?.applied && job.hybridAutoFallback.badge) || formatIntroOutroBadge(job.introOutro)}
                    {@const ioBadge = formatIntroOutroBadge(job.introOutro)}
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
                    </div>
                  {/if}
                {/snippet}

                {#snippet cells()}
                  {@const jSrc = sourceBadge(job.inputSource)}
                  {@const jSt = dubbingStatusBadge(job.status)}
                  <td class="source-cell">
                    <Badge tone={jSrc.tone} size="xs" text={jSrc.label} />
                  </td>
                  <td>
                    <Badge
                      tone={statusBadgeTone(job.status)}
                      dot={jSt.dot}
                      size="xs"
                      text={job.status || 'unknown'}
                    />
                  </td>
                  <td>{@render progressTrack(job.status, job.progress, job.indeterminate)}</td>
                  <td class="size-cell">{formatCredits(job.credits)}</td>
                  <td class="actions-cell">{@render jobActions(job)}</td>
                {/snippet}
              </CuiTableCell>
            {:else}
              {@const expanded = expandedBatches.has(row.batchId)}
              {@const bBusy = busyIds.has(row.batchId)}
              {@const doneCount = row.jobs.filter((j) => j.statusGroup === 'done').length}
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
                statusLabel={row.aggregateStatus}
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
                  </div>
                  <div class="mono dq-meta">{row.scope} · {row.batchId}</div>
                {/snippet}

                {#snippet cells()}
                  <td class="source-cell">
                    <Badge
                      tone={row.inputSource === 'flasharr' ? 'primary' : 'neutral'}
                      size="xs"
                      mono
                    >
                      {row.inputSource}
                    </Badge>
                  </td>
                  <td>
                    <Badge tone={statusBadgeTone(row.aggregateStatus)} size="xs" mono>
                      {row.aggregateStatus}
                    </Badge>
                    <div class="row-subline">{doneCount}/{row.jobs.length} done</div>
                  </td>
                  <td>
                    {@render progressTrack(
                      row.aggregateStatus,
                      row.aggregateProgress,
                      row.indeterminate,
                    )}
                  </td>
                  <td class="size-cell">{formatCredits(row.totalCredits)}</td>
                  <td class="actions-cell">
                    <div class="dq-actions">
                      {#if !readOnly && row.canApproveBatch && onApproveBatch}
                        <Button
                          variant="primary"
                          size="sm"
                          disabled={bBusy}
                          title={`Approve ${row.approvableCount} pending ${row.approvableCount === 1 ? 'job' : 'jobs'} with recommended fallback`}
                          onclick={(e) => {
                            e.stopPropagation();
                            onApproveBatch(row.batchId, {
                              strategy: 'recommended_fallback',
                              acknowledge_recheck: true,
                            });
                          }}
                        >
                          <Check size={13} aria-hidden="true" /> Approve All with Recommended
                        </Button>
                      {/if}
                      {#if !readOnly && row.canCancel}
                        <Button
                          variant="ghost"
                          size="sm"
                          disabled={bBusy}
                          onclick={(e) => {
                            e.stopPropagation();
                            onCancelBatch(row.batchId);
                          }}
                        >
                          Cancel Batch
                        </Button>
                      {/if}
                      {#if !readOnly && row.canDelete}
                        <Button
                          variant="danger"
                          size="sm"
                          iconOnly
                          disabled={bBusy}
                          aria-label={`Delete batch ${row.title}`}
                          title="Delete batch"
                          onclick={(e) => {
                            e.stopPropagation();
                            onDeleteBatch(row.batchId);
                          }}
                        >
                          <Trash2 size={14} aria-hidden="true" />
                        </Button>
                      {/if}
                    </div>
                  </td>
                {/snippet}

                {#snippet expandedContent()}
                  {#each row.jobs as child (child.jobId)}
                    <CuiTableCell
                      class={`transfer-row batch-child-row${child.status === 'failed' ? ' error-row' : ''}${selectedRowId === child.jobId ? ' selected-row' : ''}`}
                      tier={2}
                      rowId={child.jobId}
                      selected={selectedRowId === child.jobId}
                      error={child.status === 'failed'}
                      interactive={true}
                      statusColor={stageBarColor(child.status)}
                      statusLabel={child.status}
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
                      {#snippet banner()}
                        <span class="dq-row-banner is-child">
                          <FileAudio size={14} aria-hidden="true" />
                        </span>
                      {/snippet}

                      {#snippet lead()}
                        <div class="dq-title" title={child.label}>{child.label}</div>
                        <div class="mono dq-meta" title={child.sourcePath}>{child.jobId}</div>
                        {#if (child.hybridAutoFallback?.applied && child.hybridAutoFallback.badge) || formatIntroOutroBadge(child.introOutro)}
                          {@const childIoBadge = formatIntroOutroBadge(child.introOutro)}
                          <div class="dq-policy-badges">
                            {#if child.hybridAutoFallback?.applied && child.hybridAutoFallback.badge}
                              <span class="dq-policy-badge" title={child.hybridAutoFallback.badge}>
                                <Tag
                                  variant="filter"
                                  size="xs"
                                  label={child.hybridAutoFallback.badge}
                                />
                              </span>
                            {/if}
                            {#if childIoBadge}
                              <span class="dq-policy-badge" title={childIoBadge}>
                                <Tag variant="neutral" size="xs" label={childIoBadge} />
                              </span>
                            {/if}
                          </div>
                        {/if}
                      {/snippet}

                      {#snippet cells()}
                        {@const cSrc = sourceBadge(child.inputSource)}
                        {@const cSt = dubbingStatusBadge(child.status)}
                        <td class="source-cell">
                          <Badge tone={cSrc.tone} size="xs" text={cSrc.label} />
                        </td>
                        <td>
                          <Badge
                            tone={statusBadgeTone(child.status)}
                            dot={cSt.dot}
                            size="xs"
                            text={child.status}
                          />
                        </td>
                        <td>
                          {@render progressTrack(child.status, child.progress, child.indeterminate)}
                        </td>
                        <td class="size-cell">{formatCredits(child.credits)}</td>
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
    <span class="page-info-v2">{paginationInfo}</span>
    <LucianPagination
      currentPage={effectivePage}
      {totalPages}
      onPage={(p) => (currentPage = p)}
      ariaLabel="Dubbing queue pagination"
    />
  </div>
</section>

<style>
  .section-box {
    --section-edge: color-mix(in srgb, var(--cui-line-strong) 78%, var(--cui-primary) 16%);
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-width: 0;
    background:
      linear-gradient(135deg, var(--section-edge) 0 9.8px, transparent 10.1px),
      linear-gradient(315deg, var(--section-edge) 0 9.8px, transparent 10.1px),
      var(--cui-surface-1);
    background-origin: border-box;
    border: 1px solid var(--section-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
  }

  .toolbar {
    flex: none;
    min-height: 46px;
    padding: 7px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 12px;
    background: color-mix(in srgb, var(--cui-surface-3) 82%, var(--cui-primary) 3%);
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line-strong) 78%, transparent);
  }

  .toolbar-left,
  .toolbar-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    flex-wrap: wrap;
  }

  .toolbar-left {
    flex: 1 1 280px;
  }

  .search {
    height: 32px;
    flex: 1 1 220px;
    max-width: 420px;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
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
    font-size: var(--cui-text-sm);
  }

  .dq-count {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }

  .dq-pagesize-select {
    width: auto;
    min-width: 104px;
    min-height: 32px;
    height: 32px;
    padding-inline: 10px 26px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    font-size: var(--cui-text-xs);
    font-family: var(--cui-font-mono);
  }

  .table-wrapper {
    --cui-table-thead-h: 44px;
    --cui-table-row-h: 64px;
    flex: 1;
    min-height: calc(var(--cui-table-thead-h) + var(--cui-table-slots, 8) * var(--cui-table-row-h));
    overflow-y: auto;
    overflow-x: auto;
    overscroll-behavior: contain;
    scroll-padding-top: 44px;
    scrollbar-gutter: stable;
    scrollbar-color: color-mix(in srgb, var(--cui-primary) 35%, transparent) transparent;
    scrollbar-width: thin;
  }

  @media (max-width: 768px) {
    .table-wrapper {
      min-height: 0;
    }
  }

  .data-table {
    --cui-table-row-h: 64px;
    width: 100%;
    min-width: 920px;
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
    padding: 0.5rem 0.75rem;
    text-align: left;
    font-size: 0.7rem;
    font-weight: 800;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line-strong) 85%, var(--cui-primary) 15%);
    user-select: none;
  }

  .data-table th.num-th {
    text-align: right;
  }

  .sort-button {
    display: flex;
    width: calc(100% + 1.5rem);
    min-height: 34px;
    align-items: center;
    gap: 6px;
    margin: -0.5rem -0.75rem;
    padding: 0.5rem 0.75rem;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-transform: inherit;
    letter-spacing: inherit;
    cursor: pointer;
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

  .status-filter-th {
    padding: 0 !important;
  }

  .status-filter-header {
    position: relative;
    padding: 0.4rem 0.5rem;
  }

  .status-dropdown-wrapper {
    position: relative;
    display: block;
    width: 100%;
    max-width: 170px;
  }

  .status-dropdown-trigger {
    --sdt-edge: color-mix(in srgb, var(--cui-line-strong) 88%, transparent);
    display: flex;
    align-items: center;
    gap: 0.3rem;
    width: 100%;
    min-width: 0;
    padding: 0.35rem 0.45rem;
    background:
      linear-gradient(135deg, var(--sdt-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--sdt-edge) 0 4px, transparent 4.3px),
      color-mix(in srgb, var(--cui-surface-2) 92%, var(--cui-text-primary) 4%);
    background-origin: border-box;
    border: 1px solid var(--sdt-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    color: var(--cui-text-primary);
    font: inherit;
    cursor: pointer;
  }

  .status-dropdown-trigger.open {
    --sdt-edge: color-mix(in srgb, var(--cui-primary) 38%, var(--cui-line-strong));
    border-color: var(--sdt-edge);
    border-bottom-color: transparent;
    clip-path: polygon(4px 0%, 100% 0%, 100% 100%, 0% 100%, 0% 4px);
    background:
      linear-gradient(135deg, var(--sdt-edge) 0 4px, transparent 4.3px),
      color-mix(in srgb, var(--cui-surface-1) 96%, transparent);
    background-origin: border-box;
  }

  .filter-label {
    font-size: 0.64rem;
    font-weight: 800;
    flex-shrink: 0;
  }

  .dropdown-count {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    color: var(--cui-text-secondary);
    font-weight: 500;
    flex-shrink: 0;
  }

  .dropdown-arrow {
    display: inline-flex;
    margin-left: auto;
    color: var(--cui-text-tertiary);
    transition: transform var(--cui-duration-fast) var(--cui-ease-out);
  }

  .dropdown-arrow.open {
    transform: rotate(180deg);
  }

  .dropdown-backdrop {
    position: fixed;
    inset: 0;
    z-index: 999;
    background: transparent;
    border: 0;
    cursor: default;
  }

  .status-dropdown-menu {
    position: absolute;
    top: 100%;
    left: 0;
    z-index: 1000;
    min-width: 184px;
    width: max-content;
    padding: 0.4rem;
    background: color-mix(in srgb, var(--cui-surface-2) 98%, transparent);
    -webkit-backdrop-filter: blur(12px);
    backdrop-filter: blur(12px);
    border: 1px solid var(--cui-line-strong);
    border-top: none;
    border-radius: 0;
    clip-path: polygon(0 0, 100% 0, 100% calc(100% - 6px), calc(100% - 6px) 100%, 0 100%);
    box-shadow: 0 12px 36px var(--cui-shadow-color-strong);
  }

  .status-option {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.45rem 0.6rem;
    border: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: transparent;
    cursor: pointer;
    text-align: left;
  }

  .status-option:hover {
    background: color-mix(in srgb, var(--cui-text-primary) 6%, transparent);
  }

  .status-option.selected {
    background: color-mix(in srgb, var(--cui-primary) 10%, transparent);
  }

  .status-option .count {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
  }

  .check-icon {
    display: inline-flex;
    margin-left: auto;
    color: var(--cui-primary);
  }

  .data-table :global(td) {
    padding: 0.5rem 0.75rem;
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

  .batch-name-row {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .batch-name,
  .dq-title {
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

  .dq-meta {
    margin-top: 2px;
    font-size: 0.68rem;
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dq-meta-indent {
    padding-inline-start: 22px;
  }

  .row-subline {
    margin-top: 3px;
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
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

  .progress-cell-v2 {
    display: flex;
    flex-direction: column;
    gap: 4px;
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
    font-size: 0.66rem;
    color: var(--cui-text-secondary);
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

  .size-cell {
    text-align: right;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .actions-cell {
    text-align: right;
  }

  .dq-actions {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 5px;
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
    padding: 0.45rem 1rem;
    display: flex;
    justify-content: space-between;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.5rem 1rem;
    border-top: 1px solid color-mix(in srgb, var(--cui-line-strong) 78%, transparent);
    background: color-mix(in srgb, var(--cui-surface-3) 82%, transparent);
  }

  .page-info-v2 {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
    font-weight: 600;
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

  .context-menu {
    position: fixed;
    min-width: 220px;
    max-width: min(320px, calc(100vw - 24px));
    z-index: var(--cui-z-overlay);
  }

  .context-header {
    padding: var(--cui-space-xs) var(--cui-space-sm) var(--cui-space-sm);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .context-divider {
    height: 1px;
    margin: var(--cui-space-xs) 0;
    background: var(--cui-line);
  }

  .context-item.danger {
    color: var(--cui-danger);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 900px), (max-height: 620px) {
    .section-box {
      flex: none;
    }
    .table-wrapper {
      flex: none;
      overflow-y: visible;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .transfer-row,
    .batch-header-row,
    .progress-fill-v2,
    .dropdown-arrow {
      transition: none !important;
    }
    .progress-bar-v2.is-indeterminate .progress-fill-v2,
    .skeleton-box {
      animation: none !important;
    }
  }
</style>
