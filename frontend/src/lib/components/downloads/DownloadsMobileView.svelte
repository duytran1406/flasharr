<!-- Lucian UX/UI Prompt #102 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#102 -->
<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { ProgressBar } from '@media-set/core-ui';
  import {
    ChevronRight,
    CloudDownload,
    Copy,
    ExternalLink,
    Gauge,
    HardDrive,
    Inbox,
    Info,
    Link,
    Pause,
    Play,
    RefreshCw,
    Scale,
    Trash2,
  } from 'lucide-svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { Badge, Tag, downloadStatusBadge, mediaKindBadge, sourceBadge } from '@media-set/core-ui';
  import LucianPagination from '$lib/components/ui/LucianPagination.svelte';
  import { formatBytes, formatSpeed, type DownloadTask, type StatusCounts } from '$lib/stores/downloads.svelte';
  import {
    leafStatus,
    seasonFailure,
    seasonToBatchGroup,
    type BatchHierarchyKind,
    type BatchSubItem,
  } from './batchHierarchy';
  import {
    formatPaginationRange,
    getBatchStatus,
    getStateColor,
    isActiveState,
    DOWNLOAD_PAGE_SIZE_DEFAULT,
    DOWNLOAD_PAGE_SIZE_OPTIONS,
    sourceSubline,
    statusBadgeTone,
    taskSource,
    type BatchGroup,
    type DisplayRow,
    type StatusFilter,
  } from './downloadsHelpers';

  type DownloadAction = 'pause' | 'resume' | 'retry' | 'redownload' | 'delete';

  interface Props {
    displayRows: DisplayRow[];
    expandedMobileCardId: string | null;
    expandedMobileBatches: Set<string>;
    statusFilter: StatusFilter;
    searchQuery: string;
    filterCounts: StatusCounts;
    longPressFired: boolean;
    currentPage: number;
    totalPages: number;
    totalItems?: number;
    pageSize?: number;
    onStatusFilter: (status: string) => void;
    onToggleMobileCard: (id: string) => void;
    onToggleMobileBatch: (batchId: string) => void;
    onStartCardLongPress: (e: PointerEvent, id: string) => void;
    onStartBatchLongPress: (e: PointerEvent, group: BatchGroup) => void;
    onBatchContextMenu: (e: MouseEvent, group: BatchGroup) => void;
    onMoveLongPress?: (e: PointerEvent) => void;
    onCancelLongPress?: (e: PointerEvent) => void;
    onAction: (action: DownloadAction, id: string) => void;
    onOpenInfo: (task: DownloadTask) => void;
    onShowTaskDetails: (task: DownloadTask) => void;
    onEvaluateTask?: (task: DownloadTask) => void;
    onRetryFileImport?: (taskId: string, name: string) => void;
    onShowDeleteConfirm: (task: DownloadTask) => void;
    onCopySafeSource: (task: DownloadTask) => void;
    onCopyError: (message: string) => void;
    onPage: (page: number) => void;
    onPageSizeChange?: (size: number) => void;
    onResumeAll?: () => void;
    onPauseAll?: () => void;
    onRefresh?: () => void;
    onLongPressFiredReset: () => void;
  }

  let {
    displayRows,
    expandedMobileCardId,
    expandedMobileBatches,
    statusFilter,
    searchQuery,
    filterCounts,
    longPressFired,
    currentPage,
    totalPages,
    totalItems,
    pageSize,
    onStatusFilter,
    onToggleMobileCard,
    onToggleMobileBatch,
    onStartCardLongPress,
    onStartBatchLongPress,
    onBatchContextMenu,
    onMoveLongPress,
    onCancelLongPress,
    onAction,
    onOpenInfo,
    onShowTaskDetails,
    onEvaluateTask,
    onRetryFileImport,
    onShowDeleteConfirm,
    onCopySafeSource,
    onCopyError,
    onPage,
    onPageSizeChange,
    onResumeAll,
    onPauseAll,
    onRefresh,
    onLongPressFiredReset,
  }: Props = $props();

  let effectivePageSize = $derived(pageSize ?? DOWNLOAD_PAGE_SIZE_DEFAULT);
  let effectiveTotalItems = $derived(totalItems ?? displayRows.length);
  let paginationRangeText = $derived(
    formatPaginationRange(currentPage, effectivePageSize, effectiveTotalItems),
  );

  const STATUS_CHIPS: { label: string; key: string; count: (c: StatusCounts) => number }[] = [
    { label: 'All', key: 'ALL', count: (c) => c.all },
    { label: 'Active', key: 'DOWNLOADING', count: (c) => c.downloading },
    { label: 'Queued', key: 'QUEUED', count: (c) => c.queued },
    { label: 'Paused', key: 'PAUSED', count: (c) => c.paused },
    { label: 'Done', key: 'COMPLETED', count: (c) => c.completed },
    { label: 'Failed', key: 'FAILED', count: (c) => c.failed },
    { label: 'Cancelled', key: 'CANCELLED', count: (c) => c.cancelled },
  ];

  /** "More" toggles the card unless a long press just opened the context menu. */
  function handleMoreClick(e: MouseEvent, id: string) {
    e.stopPropagation();
    if (longPressFired) {
      e.preventDefault();
      onLongPressFiredReset();
      return;
    }
    onToggleMobileCard(id);
  }

  let expandedMobileSeasons = new SvelteSet<string>();

  function isMobileSeasonExpanded(seasonKey: string): boolean {
    return expandedMobileSeasons.has(seasonKey);
  }

  function toggleMobileSeason(seasonKey: string) {
    if (expandedMobileSeasons.has(seasonKey)) expandedMobileSeasons.delete(seasonKey);
    else expandedMobileSeasons.add(seasonKey);
  }

  function slideDuration(): number {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return 220;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 220;
  }

  function fallbackSubItems(group: BatchGroup): BatchSubItem[] {
    if (group.subItems && group.subItems.length > 0) return group.subItems;
    return group.downloads.map((task) => ({
      key: task.id,
      label: task.tmdb_title || task.filename,
      sublabel: task.tmdb_title && task.tmdb_title !== task.filename ? task.filename : null,
      task,
      size: task.size || 0,
    }));
  }

  function kindTag(kind?: BatchHierarchyKind): string {
    if (kind === 'series') return 'SERIES';
    if (kind === 'collection') return 'COLLECTION';
    if (kind === 'movie') return 'MOVIE';
    return 'BATCH';
  }
</script>

{#snippet primaryAction(task: DownloadTask)}
  {#if task.needs_evaluation && onEvaluateTask}
    <button
      class="mobile-action-btn action-retry"
      onclick={(e) => {
        e.stopPropagation();
        onEvaluateTask(task);
      }}><Scale size={16} aria-hidden="true" />Evaluate</button
    >
  {:else if task.state === 'DOWNLOADING' || task.state === 'STARTING'}
    <button
      class="mobile-action-btn action-pause"
      onclick={(e) => {
        e.stopPropagation();
        onAction('pause', task.id);
      }}><Pause size={16} aria-hidden="true" />Pause</button
    >
  {:else if task.state === 'PAUSED'}
    <button
      class="mobile-action-btn action-resume"
      onclick={(e) => {
        e.stopPropagation();
        onAction('resume', task.id);
      }}><Play size={16} aria-hidden="true" />Resume</button
    >
  {:else if task.state === 'FAILED'}
    <button
      class="mobile-action-btn action-retry"
      onclick={(e) => {
        e.stopPropagation();
        onAction('retry', task.id);
      }}><RefreshCw size={16} aria-hidden="true" />Retry</button
    >
  {:else if task.state === 'QUEUED' || task.state === 'WAITING'}
    <button
      class="mobile-action-btn action-start"
      onclick={(e) => {
        e.stopPropagation();
        onAction('resume', task.id);
      }}><Play size={16} aria-hidden="true" />Start</button
    >
  {/if}
{/snippet}

{#snippet redownloadAction(task: DownloadTask)}
  {#if task.state === 'COMPLETED' || task.state === 'FAILED' || task.state === 'PAUSED' || task.state === 'CANCELLED'}
    <button
      class="mobile-action-btn"
      style="color:var(--cui-secondary)"
      onclick={(e) => {
        e.stopPropagation();
        onAction('redownload', task.id);
      }}><CloudDownload size={16} aria-hidden="true" />Re-download</button
    >
  {/if}
{/snippet}

{#snippet mobileSubItemCard(subItem: BatchSubItem, tier: 2 | 3)}
  {@const task = subItem.task}
  {@const stateColor = getStateColor(leafStatus(task))}
  {@const active = isActiveState(task.state)}
  {@const cardExpanded = expandedMobileCardId === subItem.key}
  {@const mSt = task.needs_evaluation
    ? { tone: 'warning' as const, label: 'EVALUATE', dot: true }
    : downloadStatusBadge(leafStatus(task))}
  {@const mSrc = sourceBadge(taskSource(task))}
  <div
    class="download-card-mobile"
    class:expanded={cardExpanded}
    class:tier-3-mobile={tier === 3}
    role="group"
  >
    <div
      class="card-header-mobile"
      role="presentation"
      onpointerdown={(e) => {
        if (!subItem.isPackFile) onStartCardLongPress(e, task.id);
      }}
      onpointermove={onMoveLongPress}
      onpointerup={onCancelLongPress}
      onpointercancel={onCancelLongPress}
      onlostpointercapture={onCancelLongPress}
    >
      <div class="card-name-stack">
        <div class="card-name" title={subItem.label}>
          {subItem.label}
          {#if task.quality}
            <Tag
              variant="format"
              size="xs"
              class="ml-[6px]"
              label={task.resolution || task.quality}
              title={task.quality}
            />
          {/if}
        </div>
        {#if subItem.sublabel}
          <div class="card-raw-sublabel" title={subItem.sublabel}>{subItem.sublabel}</div>
        {/if}
      </div>
      <span class="status-badge-wrap">
        <Badge tone={mSt.tone} dot={mSt.dot} size="xs" text={mSt.label} />
      </span>
      <button
        type="button"
        class="mobile-more-btn"
        aria-label={`More actions for ${subItem.label}`}
        aria-expanded={cardExpanded}
        onclick={(e) => handleMoreClick(e, subItem.key)}>More</button
      >
    </div>
    <div class="mobile-subline">{sourceSubline(taskSource(task))}</div>
    {#if subItem.progressKnown !== false}
      <ProgressBar
        label={`Progress for ${subItem.label}`}
        progress={task.progress}
        state={task.state}
        color={stateColor}
      />
    {:else}<div class="mobile-subline">Progress not reported</div>{/if}
    <div class="card-meta-mobile">
      <div class="meta-item">
        <HardDrive size={16} aria-hidden="true" /><span
          >{task.file_size_known === false ? 'Size not reported' : formatBytes(subItem.size)}</span
        >
      </div>
      <div class="meta-item">
        <Gauge size={16} aria-hidden="true" /><span style="color:{stateColor};"
          >{!subItem.isPackFile && active ? `${formatBytes(task.speed || 0)}/s` : '-'}</span
        >
      </div>
      {#if subItem.progressKnown !== false}<div class="meta-item">
          <span>{Math.round(task.progress)}%</span>
        </div>{/if}
      <div class="meta-item">
        <Badge tone={mSrc.tone} size="xs" text={mSrc.label} />
      </div>
    </div>
    {#if task.error_message}
      <div class="card-error-mobile">⚠ {task.error_message}</div>
    {/if}
    <div class="mobile-card-actions">
      {#if !subItem.isPackFile}
        {@render primaryAction(task)}
        {@render redownloadAction(task)}
        {#if task.info_path}
          <button
            type="button"
            class="mobile-action-btn"
            onclick={(e) => {
              e.stopPropagation();
              onOpenInfo(task);
            }}><ExternalLink size={16} aria-hidden="true" />Info</button
          >
        {:else}
          <button
            type="button"
            class="mobile-action-btn"
            onclick={(e) => {
              e.stopPropagation();
              onCopySafeSource(task);
            }}><Link size={16} aria-hidden="true" />Copy Link</button
          >
        {/if}
      {/if}
      {#if task.error_message}
        <button
          type="button"
          class="mobile-action-btn"
          onclick={() => onCopyError(task.error_message!)}
          ><Copy size={16} aria-hidden="true" />Copy Error Message</button
        >
      {/if}
      {#if subItem.isPackFile && subItem.fileName && task.file_state === 'failed' && onRetryFileImport}
        <button
          type="button"
          class="mobile-action-btn"
          onclick={() => onRetryFileImport?.(task.id, subItem.fileName!)}>Retry import</button
        >
      {/if}
      <button
        type="button"
        class="mobile-action-btn action-details"
        onclick={(e) => {
          e.stopPropagation();
          onShowTaskDetails(task);
        }}
        ><Info size={16} aria-hidden="true" />{subItem.isPackFile
          ? 'Pack details'
          : 'Details'}</button
      >
      {#if !subItem.isPackFile}
        <button
          type="button"
          class="mobile-action-btn action-delete"
          onclick={(e) => {
            e.stopPropagation();
            onShowDeleteConfirm(task);
          }}><Trash2 size={16} aria-hidden="true" />Delete</button
        >
      {/if}
    </div>
  </div>
{/snippet}

<div class="mobile-cards">
  <div class="mobile-status-chips" role="group" aria-label="Filter downloads by status">
    {#each STATUS_CHIPS as chip (chip.key)}
      <button
        class="mobile-status-chip"
        class:active={statusFilter === chip.key}
        aria-pressed={statusFilter === chip.key}
        onclick={() => onStatusFilter(chip.key)}
        >{chip.label} <span class="chip-count">({chip.count(filterCounts)})</span></button
      >
    {/each}
  </div>

  {#each displayRows as row (row.id)}
    {#if row.kind === 'batch'}
      {@const group = row.group}
      {@const batchStatus = getBatchStatus(group)}
      {@const expanded = expandedMobileBatches.has(group.batchId)}
      {@const mKind = mediaKindBadge(group.hierarchyKind || 'batch')}
      {@const mbSrc = sourceBadge(group.source)}
      <div class="mobile-batch-card">
        <button
          type="button"
          class="mobile-batch-header u102-folder"
          aria-expanded={expanded}
          aria-controls={expanded ? `mobile-batch-${group.batchId}` : undefined}
          onclick={(e) => {
            if (longPressFired) {
              e.preventDefault();
              onLongPressFiredReset();
              e.stopPropagation();
              return;
            }
            e.currentTarget.focus();
            onToggleMobileBatch(group.batchId);
          }}
          oncontextmenu={(e) => onBatchContextMenu(e, group)}
          onpointerdown={(e) => onStartBatchLongPress(e, group)}
          onpointermove={onMoveLongPress}
          onpointerup={onCancelLongPress}
          onpointercancel={onCancelLongPress}
          onlostpointercapture={onCancelLongPress}
        >
          <div class="batch-header-top">
            <span class="expand-icon u102-arrow"><ChevronRight size={16} aria-hidden="true" /></span>
            <Badge tone={mKind.tone} size="xs" text={kindTag(group.hierarchyKind)} />
            <span class="batch-name">{group.batchName}</span>
            <span class="batch-ratio-badge">
              <Badge tone={statusBadgeTone(batchStatus.state)} size="xs" mono dot
                >{group.completedCount}/{group.totalItems}</Badge
              >
            </span>
          </div>
          <div class="batch-progress-mobile">
            <ProgressBar
              label={`Progress for ${group.batchName}`}
              progress={group.progress}
              state={batchStatus.state}
              color={batchStatus.color}
              done={group.totalItems > 0 && group.completedCount === group.totalItems}
            />
            <div class="batch-meta-mobile">
              <span class="batch-pct-mobile">{Math.round(group.progress)}%</span>
              <Badge tone={mbSrc.tone} size="xs" text={mbSrc.label} />
              {#if group.activeCount > 0}
                <span class="batch-speed-mobile" style="color:{batchStatus.color};"
                  >{formatBytes(group.speed)}/s</span
                >
              {:else}
                <span class="batch-count-mobile"
                  >{group.itemSummaryLabel ?? `${group.totalItems} files`}</span
                >
              {/if}
            </div>
            <div class="mobile-subline">{sourceSubline(group.source)}</div>
          </div>
        </button>
        {#if expanded}
          <div
            class="mobile-batch-children u102-branch"
            id={`mobile-batch-${group.batchId}`}
            transition:slide={{ duration: slideDuration(), easing: cubicOut }}
          >
            {#if group.hierarchyKind === 'series' && group.seasons && group.seasons.length > 0}
              {#each group.seasons as season (season.key)}
                {@const seasonOpen = isMobileSeasonExpanded(season.key)}
                {@const seasonGroup = seasonToBatchGroup(group, season)}
                {@const failure = seasonFailure(season)}
                {@const seasonStatus = getBatchStatus(failure ? seasonGroup : season)}
                <div class="mobile-season-block">
                  <button
                    type="button"
                    class="mobile-season-header u102-folder"
                    aria-expanded={seasonOpen}
                    aria-controls={seasonOpen ? `mobile-season-${season.key}` : undefined}
                    onclick={(e) => {
                      if (longPressFired) {
                        e.preventDefault();
                        onLongPressFiredReset();
                        e.stopPropagation();
                        return;
                      }
                      e.currentTarget.focus();
                      toggleMobileSeason(season.key);
                    }}
                    oncontextmenu={(e) => onBatchContextMenu(e, seasonGroup)}
                    onpointerdown={(e) => onStartBatchLongPress(e, seasonGroup)}
                    onpointermove={onMoveLongPress}
                    onpointerup={onCancelLongPress}
                    onpointercancel={onCancelLongPress}
                    onlostpointercapture={onCancelLongPress}
                  >
                    <span class="mobile-season-chevron u102-arrow"
                      ><ChevronRight size={16} aria-hidden="true" /></span
                    >
                    <span class="mobile-season-info">
                      <strong class="mobile-season-title">{season.label}</strong>
                      <span class="mobile-season-count">{season.itemSummaryLabel}</span>
                      {#if failure}<span class="mobile-season-failure">{failure}</span>{/if}
                    </span>
                    <span class="season-pct-badge">
                      <Badge tone={statusBadgeTone(seasonStatus.state)} size="xs" mono
                        >{seasonStatus.state} · {Math.round(season.progress)}%{season.speed > 0 ? ` · ${formatSpeed(season.speed)}` : ''}</Badge
                      >
                    </span>
                  </button>
                  {#if seasonOpen}
                    <div
                      class="mobile-season-episodes u102-branch"
                      id={`mobile-season-${season.key}`}
                      transition:slide={{ duration: slideDuration(), easing: cubicOut }}
                    >
                      {#each season.episodes as ep (ep.key)}
                        {@render mobileSubItemCard(ep, 3)}
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            {:else}
              {#each fallbackSubItems(group) as subItem (subItem.key)}
                {@render mobileSubItemCard(subItem, 2)}
              {/each}
            {/if}
          </div>
        {/if}
      </div>
    {:else}
      {#if row.showJob !== false}
        {@render mobileSubItemCard(
          {
            key: row.download.id,
            label: row.download.tmdb_title || row.download.filename,
            sublabel:
              row.download.tmdb_title && row.download.tmdb_title !== row.download.filename
                ? row.download.filename
                : null,
            task: row.download,
            size: row.download.size || 0,
          },
          2,
        )}
      {/if}
      {#each row.subItems ?? [] as subItem (subItem.key)}
        {@render mobileSubItemCard(subItem, 3)}
      {/each}
    {/if}
  {/each}

  {#if displayRows.length === 0}
    <div class="empty-state-inline" style="padding:2rem;text-align:center;">
      <Inbox size={28} aria-hidden="true" />
      <p style="margin-top:.5rem;color:var(--cui-text-tertiary);font-size:.8rem;">
        {#if statusFilter !== 'ALL'}
          No {statusFilter.toLowerCase()} downloads. Show all to continue.
        {:else if searchQuery}
          No results for "{searchQuery}".
        {:else}
          Queue empty. Add from Search or Discover; torrent-backed tasks appear here too.
        {/if}
      </p>
    </div>
  {/if}

  <div class="mobile-bottom-bar">
    <div class="mobile-pagination-meta">
      <span class="mobile-range-info">{paginationRangeText}</span>
      {#if onPageSizeChange}
        <div class="mobile-page-size-pills" role="group" aria-label="Rows per page">
          {#each DOWNLOAD_PAGE_SIZE_OPTIONS as size (size)}
            <button
              type="button"
              class="mobile-page-size-pill"
              class:active={effectivePageSize === size}
              aria-pressed={effectivePageSize === size}
              aria-label={`${size} items per page`}
              onclick={() => {
                if (effectivePageSize !== size) onPageSizeChange(size);
              }}>{size}</button
            >
          {/each}
        </div>
      {/if}
    </div>
    <div class="mobile-bar-controls">
      <div class="mobile-bar-actions">
        <button
          type="button"
          class="mobile-bar-btn btn-success"
          aria-label="Resume all downloads"
          title="Resume"
          onclick={onResumeAll}><Play size={16} aria-hidden="true" /></button
        >
        <button
          type="button"
          class="mobile-bar-btn btn-danger"
          aria-label="Pause all downloads"
          title="Pause"
          onclick={onPauseAll}><Pause size={16} aria-hidden="true" /></button
        >
        <button
          type="button"
          class="mobile-bar-btn"
          aria-label="Refresh downloads"
          title="Refresh"
          onclick={onRefresh}><RefreshCw size={16} aria-hidden="true" /></button
        >
      </div>
      <div class="mobile-bar-pagination">
        <LucianPagination
          {currentPage}
          {totalPages}
          {onPage}
          ariaLabel="Downloads pagination"
        />
      </div>
    </div>
  </div>
</div>

<style>
  .mobile-cards {
    display: none;
  }
  .status-badge-wrap,
  .batch-ratio-badge {
    flex-shrink: 0;
  }
  .season-pct-badge {
    margin-inline-start: auto;
    flex-shrink: 0;
  }
  .empty-state-inline {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    color: var(--cui-text-tertiary);
    font-size: 0.8rem;
  }
  .mobile-subline {
    margin: -0.25rem 0 0.55rem;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }
  .expand-icon,
  .mobile-season-chevron,
  .u102-arrow {
    display: inline-flex;
    transition: transform 200ms;
  }
  .u102-folder[aria-expanded='true'] > .mobile-season-chevron,
  .u102-folder[aria-expanded='true'] > .batch-header-top > .expand-icon {
    transform: rotate(90deg);
  }
  .mobile-season-header:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .expand-icon,
    .mobile-season-chevron,
    .u102-arrow {
      transition: none;
    }
  }
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .mobile-cards {
      display: flex;
      flex-direction: column;
      gap: var(--cui-space-xs);
      padding-bottom: calc(5.5rem + env(safe-area-inset-bottom, 0px));
    }
    .download-card-mobile {
      background: var(--cui-surface-1);
      border-top: 1px solid var(--cui-glass-border);
      padding: 1rem;
    }
    .download-card-mobile:focus-visible {
      outline: 2px solid var(--cui-primary);
      outline-offset: 2px;
    }
    .card-header-mobile {
      display: flex;
      justify-content: space-between;
      align-items: flex-start;
      gap: 0.5rem;
      margin-bottom: 0.75rem;
    }
    .card-name {
      font-size: var(--cui-text-sm);
      font-weight: 600;
      color: var(--cui-text-primary);
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      flex: 1;
      min-width: 0;
    }
    .card-name-stack {
      display: flex;
      flex-direction: column;
      gap: 2px;
      flex: 1;
      min-width: 0;
    }
    .card-raw-sublabel {
      font-family: var(--cui-font-mono);
      font-size: var(--cui-text-xs);
      color: var(--cui-text-tertiary);
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .mobile-kind-tag {
      flex-shrink: 0;
      padding: 2px 5px;
      border-radius: 4px;
      font-family: var(--cui-font-mono);
      font-size: var(--cui-text-xs);
      font-weight: 800;
      letter-spacing: 0.06em;
      border: 1px solid var(--cui-glass-border);
      background: var(--cui-surface-2);
      color: var(--cui-text-secondary);
    }
    .mobile-kind-tag--series {
      color: var(--cui-primary);
      border-color: color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
      background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
    }
    .mobile-kind-tag--collection {
      color: var(--cui-gold);
      border-color: color-mix(in srgb, var(--cui-gold) 36%, var(--cui-glass-border));
      background: color-mix(in srgb, var(--cui-gold) 10%, var(--cui-surface-2));
    }
    .mobile-kind-tag--movie {
      color: var(--cui-secondary);
      border-color: color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-glass-border));
      background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-2));
    }
    .mobile-batch-header,
    .mobile-season-header {
      -webkit-user-select: none;
      user-select: none;
      -webkit-touch-callout: none;
    }
    .mobile-season-info {
      min-width: 0;
      display: grid;
      gap: 0.2rem;
    }
    .mobile-season-failure {
      color: var(--cui-danger);
      font-size: var(--cui-text-xs);
      overflow-wrap: anywhere;
    }
    .mobile-season-block {
      min-width: 0;
    }
    .mobile-season-header {
      width: 100%;
      min-height: var(--cui-touch-min);
      padding: 8px 0;
      display: flex;
      align-items: center;
      gap: 10px;
      background: transparent;
      border: none;
      color: var(--cui-text-primary);
      text-align: left;
      cursor: pointer;
    }
    .mobile-season-chevron {
      font-size: 16px;
      color: var(--cui-primary);
      flex-shrink: 0;
    }
    .mobile-season-title {
      font-family: var(--cui-font-mono);
      font-size: var(--cui-text-xs);
      font-weight: 800;
      text-transform: uppercase;
      letter-spacing: 0.06em;
    }
    .mobile-season-count {
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-size: var(--cui-text-xs);
      color: var(--cui-text-tertiary);
    }
    .mobile-batch-children,
    .mobile-season-episodes,
    .u102-branch {
      margin-inline-start: 14px;
      padding-inline-start: 12px;
      border-inline-start: 1px solid var(--ux-line-2);
      min-width: 0;
    }
    .mobile-batch-children .download-card-mobile {
      padding: 12px 10px 12px 10px;
      border: 0;
      background: color-mix(in srgb, var(--cui-surface-0) 65%, var(--cui-surface-1));
    }
    .mobile-batch-children .download-card-mobile.expanded {
      background: var(--ux-accent-soft);
      box-shadow: inset 2px 0 var(--ux-accent);
    }
    .mobile-batch-children .card-name {
      white-space: normal;
      overflow-wrap: anywhere;
    }
    .card-meta-mobile {
      margin-top: var(--cui-space-sm);
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.45rem 0.9rem;
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-size: var(--cui-text-xs);
      color: var(--cui-text-tertiary);
    }
    .meta-item {
      display: flex;
      align-items: center;
      gap: 0.25rem;
      min-width: 0;
    }

    .card-error-mobile {
      margin-top: 0.5rem;
      font-size: var(--cui-text-xs);
      color: var(--cui-danger);
      padding: 0.5rem;
      background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
      border: 1px solid color-mix(in srgb, var(--cui-danger) 25%, transparent);
    }
    .mobile-status-chips {
      display: flex;
      gap: 0.5rem;
      overflow-x: auto;
      overflow-y: hidden;
      flex-wrap: nowrap;
      padding-bottom: 0.25rem;
      scrollbar-width: none;
      -webkit-overflow-scrolling: touch;
    }
    .mobile-status-chips::-webkit-scrollbar {
      display: none;
    }
    .mobile-status-chip {
      flex-shrink: 0;
      padding: 0.35rem 0.85rem;
      background: var(--cui-surface-hover);
      border: 1px solid var(--cui-glass-border);
      border-radius: var(--cui-radius-control);
      color: var(--cui-text-secondary);
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-size: var(--cui-text-xs);
      font-weight: 600;
      cursor: pointer;
      white-space: nowrap;
      transition:
        background var(--cui-duration-fast) var(--cui-ease-standard),
        border-color var(--cui-duration-fast) var(--cui-ease-standard),
        color var(--cui-duration-fast) var(--cui-ease-standard);
      min-height: var(--cui-touch-min);
      display: flex;
      align-items: center;
      gap: 0.3rem;
    }
    .mobile-status-chip.active {
      background: var(--cui-surface-active);
      border-color: var(--cui-glass-border-active);
      color: var(--cui-primary);
    }
    .chip-count {
      font-size: var(--cui-text-xs);
    }
    .mobile-batch-card {
      background: var(--cui-surface-1);
      border-top: 1px solid var(--cui-glass-border);
      overflow: hidden;
      min-width: 0;
    }
    .mobile-batch-card:has(.mobile-batch-header[aria-expanded='true']) {
      border-top-color: color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
      box-shadow: inset 2px 0 var(--cui-primary);
    }
    .mobile-batch-header {
      width: 100%;
      padding: 0.85rem 1rem;
      cursor: pointer;
      display: flex;
      flex-direction: column;
      gap: 0.5rem;
      min-height: var(--cui-touch-comfortable);
      justify-content: center;
      transition: background var(--cui-duration-fast) var(--cui-ease-standard);
      -webkit-user-select: none;
      user-select: none;
      background: none;
      border: none;
      color: inherit;
      text-align: left;
    }
    .mobile-batch-header:active {
      background: var(--cui-surface-hover);
    }
    .mobile-batch-header:focus-visible {
      outline: 2px solid var(--cui-primary);
      outline-offset: -2px;
    }
    .batch-header-top {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.5rem;
    }
    .batch-header-top .expand-icon {
      font-size: 1.1rem;
      opacity: 0.6;
      flex-shrink: 0;
      color: var(--cui-primary);
    }
    .batch-header-top .batch-name {
      flex: 1 1 8rem;
      font-size: var(--cui-text-sm);
      font-weight: 700;
      color: var(--cui-text-primary);
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      min-width: 0;
    }
    .batch-progress-mobile {
      display: flex;
      flex-direction: column;
      gap: 0.3rem;
      padding-left: 1.6rem;
    }
    .batch-meta-mobile {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.75rem;
    }
    .batch-pct-mobile {
      font-size: var(--cui-text-xs);
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      color: var(--cui-text-tertiary);
      font-weight: 700;
    }
    .batch-speed-mobile {
      font-size: var(--cui-text-xs);
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-weight: 700;
    }
    .batch-count-mobile {
      font-size: var(--cui-text-xs);
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      color: var(--cui-text-tertiary);
    }
    .mobile-batch-children {
      border-top: 1px solid var(--cui-line);
      padding-block: 4px;
      display: flex;
      flex-direction: column;
      gap: 2px;
      overflow-wrap: anywhere;
    }
    .mobile-card-actions {
      display: none;
      flex-wrap: nowrap;
      gap: 0.35rem;
      padding-top: 0.75rem;
      margin-top: 0.5rem;
      border-top: 1px solid var(--cui-glass-border);
      overflow-x: auto;
      overflow-y: hidden;
      -ms-overflow-style: none;
      scrollbar-width: none;
    }
    .mobile-card-actions::-webkit-scrollbar {
      display: none;
    }
    .download-card-mobile.expanded .mobile-card-actions {
      display: flex;
    }
    .mobile-action-btn,
    .mobile-more-btn {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 0.3rem;
      padding: 0.4rem 0.65rem;
      background: var(--cui-surface-hover);
      border: 1px solid var(--cui-glass-border);
      border-radius: 6px;
      color: var(--cui-text-secondary);
      font-size: var(--cui-text-xs);
      font-weight: 600;
      cursor: pointer;
      transition:
        background var(--cui-duration-fast) var(--cui-ease-standard),
        border-color var(--cui-duration-fast) var(--cui-ease-standard);
      min-height: var(--cui-touch-min);
      white-space: nowrap;
    }
    .mobile-more-btn {
      flex: 0 0 auto;
    }
    .mobile-action-btn:active {
      background: var(--cui-surface-active);
    }

    .mobile-action-btn.action-pause {
      color: var(--cui-warning);
      border-color: color-mix(in srgb, var(--cui-warning) 28%, transparent);
      background: color-mix(in srgb, var(--cui-warning) 8%, transparent);
    }
    .mobile-action-btn.action-resume {
      color: var(--cui-secondary);
      border-color: color-mix(in srgb, var(--cui-secondary) 28%, transparent);
      background: color-mix(in srgb, var(--cui-secondary) 8%, transparent);
    }
    .mobile-action-btn.action-retry {
      color: var(--cui-info);
      border-color: color-mix(in srgb, var(--cui-info) 28%, transparent);
      background: color-mix(in srgb, var(--cui-info) 8%, transparent);
    }
    .mobile-action-btn.action-start {
      color: var(--cui-secondary);
      border-color: color-mix(in srgb, var(--cui-secondary) 28%, transparent);
      background: color-mix(in srgb, var(--cui-secondary) 8%, transparent);
    }
    .mobile-action-btn.action-details {
      color: var(--cui-primary);
      border-color: color-mix(in srgb, var(--cui-primary) 24%, transparent);
    }
    .mobile-action-btn.action-delete {
      color: var(--cui-danger);
      border-color: color-mix(in srgb, var(--cui-danger) 24%, transparent);
      background: color-mix(in srgb, var(--cui-danger) 7%, transparent);
    }
    .mobile-bottom-bar {
      display: flex;
      flex-direction: column;
      gap: 0.6rem;
      padding-block: var(--cui-space-sm);
      margin-top: 1rem;
      background: var(--cui-surface-1);
      border-top: 1px solid var(--cui-glass-border);
      overflow: hidden;
    }
    .mobile-pagination-meta {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 0.45rem;
      padding-bottom: 0.5rem;
      border-bottom: 1px solid var(--cui-glass-border);
    }
    .mobile-range-info {
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-size: var(--cui-text-xs);
      font-weight: 700;
      color: var(--cui-text-secondary);
    }
    .mobile-page-size-pills {
      display: inline-flex;
      align-items: center;
      gap: 2px;
      padding: 2px;
      background: var(--cui-input-bg);
      border: 1px solid var(--cui-glass-border);
      border-radius: 7px;
    }
    .mobile-page-size-pill {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
      padding: 0 0.45rem;
      border: 1px solid transparent;
      border-radius: 5px;
      background: transparent;
      color: var(--cui-text-tertiary);
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-size: var(--cui-text-xs);
      font-weight: 700;
      cursor: pointer;
    }
    .mobile-page-size-pill.active {
      background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
      color: var(--cui-primary);
      border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
    }
    .mobile-bar-controls {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.5rem;
      width: 100%;
    }
    .mobile-bar-actions {
      display: flex;
      gap: 0.5rem;
      flex-shrink: 0;
    }
    .mobile-bar-btn {
      display: flex;
      align-items: center;
      justify-content: center;
      width: var(--cui-touch-min);
      height: var(--cui-touch-min);
      border-radius: 8px;
      border: 1px solid var(--cui-glass-border);
      background: var(--cui-surface-hover);
      color: var(--cui-text-primary);
      cursor: pointer;
      transition: background var(--cui-duration-fast) var(--cui-ease-standard);
    }
    .mobile-bar-btn:active {
      background: var(--cui-surface-active);
    }

    .mobile-bar-btn.btn-success {
      color: var(--cui-secondary);
      border-color: color-mix(in srgb, var(--cui-secondary) 25%, transparent);
    }
    .mobile-bar-btn.btn-danger {
      color: var(--cui-warning);
      border-color: color-mix(in srgb, var(--cui-warning) 25%, transparent);
    }

    .mobile-bar-pagination {
      display: flex;
      align-items: center;
      flex: 1 1 auto;
      justify-content: flex-end;
      min-width: 0;
      max-width: 100%;
    }
  }
</style>
