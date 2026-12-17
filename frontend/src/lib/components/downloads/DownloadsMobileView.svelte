<!-- Lucian UX/UI Prompt #083 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#083 -->
<script lang="ts">
  import { Badge } from '@media-set/core-ui';
  import { formatBytes, type DownloadTask, type StatusCounts } from '$lib/stores/downloads.svelte';
  import {
    getBatchStatus,
    getStateColor,
    isActiveState,
    normalizeSource,
    sourceSubline,
    taskSource,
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
    onStatusFilter: (status: string) => void;
    onToggleMobileCard: (id: string) => void;
    onToggleMobileBatch: (batchId: string) => void;
    onStartCardLongPress: (e: PointerEvent, id: string) => void;
    onStartBatchLongPress: (e: PointerEvent, batchId: string) => void;
    onMoveLongPress?: (e: PointerEvent) => void;
    onCancelLongPress?: (e: PointerEvent) => void;
    onAction: (action: DownloadAction, id: string) => void;
    onOpenInfo: (task: DownloadTask) => void;
    onShowTaskDetails: (task: DownloadTask) => void;
    onShowDeleteConfirm: (task: DownloadTask) => void;
    onCopySafeSource: (task: DownloadTask) => void;
    onPage: (page: number) => void;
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
    onStatusFilter,
    onToggleMobileCard,
    onToggleMobileBatch,
    onStartCardLongPress,
    onStartBatchLongPress,
    onMoveLongPress,
    onCancelLongPress,
    onAction,
    onOpenInfo,
    onShowTaskDetails,
    onShowDeleteConfirm,
    onCopySafeSource,
    onPage,
    onResumeAll,
    onPauseAll,
    onRefresh,
    onLongPressFiredReset,
  }: Props = $props();

  type RowOf<K extends DisplayRow['kind']> = Extract<DisplayRow, { kind: K }>;

  let batchRows = $derived(
    displayRows.filter((row): row is RowOf<'batch'> => row.kind === 'batch'),
  );
  let downloadRows = $derived(
    displayRows.filter((row): row is RowOf<'download'> => row.kind === 'download'),
  );

  const STATUS_CHIPS: { label: string; key: string; count: (c: StatusCounts) => number }[] = [
    { label: 'All', key: 'ALL', count: (c) => c.all },
    { label: 'Active', key: 'DOWNLOADING', count: (c) => c.downloading },
    { label: 'Queued', key: 'QUEUED', count: (c) => c.queued },
    { label: 'Paused', key: 'PAUSED', count: (c) => c.paused },
    { label: 'Done', key: 'COMPLETED', count: (c) => c.completed },
    { label: 'Failed', key: 'FAILED', count: (c) => c.failed },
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

  /** True while queued/resolving at 0% so Lucian #083 dual-segment sweep animates. */
  function isIndeterminateTrack(state: string, progress: number): boolean {
    const s = state.toUpperCase();
    if (
      s === 'COMPLETED' ||
      s === 'SEEDING' ||
      s === 'FAILED' ||
      s === 'PAUSED' ||
      s === 'CANCELLED'
    ) {
      return false;
    }
    return (
      progress < 0.5 &&
      (s === 'QUEUED' ||
        s === 'WAITING' ||
        s === 'STARTING' ||
        s === 'RESOLVING' ||
        s === 'DOWNLOADING')
    );
  }
</script>

{#snippet primaryAction(task: DownloadTask)}
  {#if task.state === 'DOWNLOADING' || task.state === 'STARTING'}
    <button
      class="mobile-action-btn action-pause"
      onclick={(e) => {
        e.stopPropagation();
        onAction('pause', task.id);
      }}><span class="material-icons">pause</span>Pause</button
    >
  {:else if task.state === 'PAUSED'}
    <button
      class="mobile-action-btn action-resume"
      onclick={(e) => {
        e.stopPropagation();
        onAction('resume', task.id);
      }}><span class="material-icons">play_arrow</span>Resume</button
    >
  {:else if task.state === 'FAILED'}
    <button
      class="mobile-action-btn action-retry"
      onclick={(e) => {
        e.stopPropagation();
        onAction('retry', task.id);
      }}><span class="material-icons">refresh</span>Retry</button
    >
  {:else if task.state === 'QUEUED' || task.state === 'WAITING'}
    <button
      class="mobile-action-btn action-start"
      onclick={(e) => {
        e.stopPropagation();
        onAction('resume', task.id);
      }}><span class="material-icons">play_arrow</span>Start</button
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
      }}><span class="material-icons">cloud_download</span>Re-download</button
    >
  {/if}
{/snippet}

<div class="mobile-cards">
  <div class="mobile-status-chips">
    {#each STATUS_CHIPS as chip (chip.key)}
      <button
        class="mobile-status-chip"
        class:active={statusFilter === chip.key}
        onclick={() => onStatusFilter(chip.key)}
        >{chip.label} <span class="chip-count">({chip.count(filterCounts)})</span></button
      >
    {/each}
  </div>

  {#each batchRows as row (row.id)}
    {@const group = row.group}
    {@const batchStatus = getBatchStatus(group)}
    {@const expanded = expandedMobileBatches.has(group.batchId)}
    <div class="mobile-batch-card">
      <button
        type="button"
        class="mobile-batch-header"
        aria-expanded={expanded}
        aria-controls={`mobile-batch-${group.batchId}`}
        onclick={(e) => {
          if (longPressFired) {
            e.preventDefault();
            onLongPressFiredReset();
            e.stopPropagation();
            return;
          }
          onToggleMobileBatch(group.batchId);
        }}
        onpointerdown={(e) => onStartBatchLongPress(e, group.batchId)}
        onpointermove={onMoveLongPress}
        onpointerup={onCancelLongPress}
        onpointercancel={onCancelLongPress}
        onlostpointercapture={onCancelLongPress}
      >
        <div class="batch-header-top">
          <span class="material-icons expand-icon">{expanded ? 'expand_less' : 'expand_more'}</span>
          <span class="batch-name">{group.batchName}</span>
          <span class="status-badge-v2" style="--badge-accent:{batchStatus.color};flex-shrink:0;"
            >{group.completedCount}/{group.totalItems}</span
          >
        </div>
        <div class="batch-progress-mobile">
          <div
            class="batch-progress-bar-mobile u083-trk"
            class:is-det={!isIndeterminateTrack(batchStatus.state, group.progress)}
            class:is-done={group.completedCount === group.totalItems && group.totalItems > 0}
          >
            <span class="u083-seg a" aria-hidden="true"></span>
            <span class="u083-seg b" aria-hidden="true"></span>
            <div
              class="batch-progress-fill-mobile u083-fill"
              style="width:{group.progress}%;background:{batchStatus.color};"
            ></div>
          </div>
          <div class="batch-meta-mobile">
            <span class="batch-pct-mobile">{Math.round(group.progress)}%</span>
            <span class="source-badge">{normalizeSource(group.source)}</span>
            {#if group.activeCount > 0}
              <span class="batch-speed-mobile" style="color:{batchStatus.color};"
                >{formatBytes(group.speed)}/s</span
              >
            {:else}
              <span class="batch-count-mobile">{group.totalItems} files</span>
            {/if}
          </div>
          <div class="mobile-subline">{sourceSubline(group.source)}</div>
        </div>
      </button>
      {#if expanded}
        <div class="mobile-batch-children" id={`mobile-batch-${group.batchId}`}>
          {#each group.downloads as task (task.id)}
            {@const stateColor = getStateColor(task.state)}
            {@const active = isActiveState(task.state)}
            {@const cardExpanded = expandedMobileCardId === task.id}
            <div class="download-card-mobile" class:expanded={cardExpanded} role="group">
              <div
                class="card-header-mobile"
                role="presentation"
                onpointerdown={(e) => onStartCardLongPress(e, task.id)}
                onpointermove={onMoveLongPress}
                onpointerup={onCancelLongPress}
                onpointercancel={onCancelLongPress}
                onlostpointercapture={onCancelLongPress}
              >
                <div class="card-name">
                  {task.filename}
                  {#if task.quality}
                    <Badge variant="purple" size="xs" class="ml-[6px]" title={task.quality}>
                      {task.resolution || task.quality}
                    </Badge>
                  {/if}
                </div>
                <span class="status-badge-v2" style="--badge-accent:{stateColor};"
                  >{task.state}</span
                >
                <button
                  class="mobile-more-btn"
                  aria-label={`More actions for ${task.filename}`}
                  aria-expanded={cardExpanded}
                  onclick={(e) => handleMoreClick(e, task.id)}>More</button
                >
              </div>
              <div class="mobile-subline">{sourceSubline(taskSource(task))}</div>
              <div
                class="card-progress-mobile u083-trk"
                class:is-det={!isIndeterminateTrack(task.state, task.progress)}
                class:is-done={task.state === 'COMPLETED'}
              >
                <span class="u083-seg a" aria-hidden="true"></span>
                <span class="u083-seg b" aria-hidden="true"></span>
                <div
                  class="progress-fill-v2 u083-fill"
                  style="width:{task.progress}%;background:{stateColor};"
                ></div>
              </div>
              <div class="card-meta-mobile">
                <div class="meta-item">
                  <span class="material-icons">storage</span><span>{formatBytes(task.size)}</span>
                </div>
                <div class="meta-item">
                  <span class="material-icons">speed</span><span style="color:{stateColor};"
                    >{active ? `${formatBytes(task.speed || 0)}/s` : '-'}</span
                  >
                </div>
                <div class="meta-item"><span>{Math.round(task.progress)}%</span></div>
                <div class="meta-item"><span class="source-badge">{taskSource(task)}</span></div>
              </div>
              {#if task.error_message}
                <div class="card-error-mobile">⚠ {task.error_message}</div>
              {/if}
              <div class="mobile-card-actions">
                {@render primaryAction(task)}
                {@render redownloadAction(task)}
                <button
                  class="mobile-action-btn"
                  onclick={(e) => {
                    e.stopPropagation();
                    onOpenInfo(task);
                  }}><span class="material-icons">open_in_new</span>Info</button
                >
                <button
                  class="mobile-action-btn action-details"
                  onclick={(e) => {
                    e.stopPropagation();
                    onShowTaskDetails(task);
                  }}><span class="material-icons">info_outline</span>Details</button
                >
                <button
                  class="mobile-action-btn action-delete"
                  onclick={(e) => {
                    e.stopPropagation();
                    onShowDeleteConfirm(task);
                  }}><span class="material-icons">delete_outline</span>Delete</button
                >
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/each}

  {#each downloadRows as row (row.id)}
    {@const task = row.download}
    {@const stateColor = getStateColor(task.state)}
    {@const active = isActiveState(task.state)}
    {@const cardExpanded = expandedMobileCardId === task.id}
    <div class="download-card-mobile" class:expanded={cardExpanded} role="group">
      <div
        class="card-header-mobile"
        role="presentation"
        onpointerdown={(e) => onStartCardLongPress(e, task.id)}
        onpointermove={onMoveLongPress}
        onpointerup={onCancelLongPress}
        onpointercancel={onCancelLongPress}
        onlostpointercapture={onCancelLongPress}
      >
        <div class="card-name">
          {task.filename}
          {#if task.quality}
            <Badge variant="purple" size="xs" class="ml-[6px]" title={task.quality}>
              {task.resolution || task.quality}
            </Badge>
          {/if}
        </div>
        <span class="status-badge-v2" style="--badge-accent:{stateColor};">{task.state}</span>
        <button
          class="mobile-more-btn"
          aria-label={`More actions for ${task.filename}`}
          aria-expanded={cardExpanded}
          onclick={(e) => handleMoreClick(e, task.id)}>More</button
        >
      </div>
      <div class="mobile-subline">{sourceSubline(taskSource(task))}</div>
      <div
        class="card-progress-mobile u083-trk"
        class:is-det={!isIndeterminateTrack(task.state, task.progress)}
        class:is-done={task.state === 'COMPLETED'}
      >
        <span class="u083-seg a" aria-hidden="true"></span>
        <span class="u083-seg b" aria-hidden="true"></span>
        <div
          class="progress-fill-v2 u083-fill"
          style="width:{task.progress}%;background:{stateColor};"
        ></div>
      </div>
      <div class="card-meta-mobile">
        <div class="meta-item">
          <span class="material-icons">storage</span><span>{formatBytes(task.size)}</span>
        </div>
        <div class="meta-item">
          <span class="material-icons">speed</span><span style="color:{stateColor};"
            >{active ? `${formatBytes(task.speed || 0)}/s` : '-'}</span
          >
        </div>
        <div class="meta-item"><span>{Math.round(task.progress)}%</span></div>
        <div class="meta-item"><span class="source-badge">{taskSource(task)}</span></div>
      </div>
      {#if task.error_message}
        <div class="card-error-mobile">⚠ {task.error_message}</div>
      {/if}
      <div class="mobile-card-actions">
        {@render primaryAction(task)}
        {@render redownloadAction(task)}
        <button
          class="mobile-action-btn"
          onclick={(e) => {
            e.stopPropagation();
            onCopySafeSource(task);
          }}><span class="material-icons">link</span>Copy Link</button
        >
        <button
          class="mobile-action-btn action-details"
          onclick={(e) => {
            e.stopPropagation();
            onShowTaskDetails(task);
          }}><span class="material-icons">info_outline</span>Details</button
        >
        <button
          class="mobile-action-btn action-delete"
          onclick={(e) => {
            e.stopPropagation();
            onShowDeleteConfirm(task);
          }}><span class="material-icons">delete_outline</span>Delete</button
        >
      </div>
    </div>
  {/each}

  {#if displayRows.length === 0}
    <div class="empty-state-inline" style="padding:2rem;text-align:center;">
      <span class="material-icons" style="font-size:36px;opacity:.3;">inbox</span>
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
    <div class="mobile-bar-actions">
      <button
        class="mobile-bar-btn btn-success"
        aria-label="Resume all downloads"
        title="Resume"
        onclick={onResumeAll}
        ><span class="material-icons" aria-hidden="true">play_arrow</span></button
      >
      <button
        class="mobile-bar-btn btn-danger"
        aria-label="Pause all downloads"
        title="Pause"
        onclick={onPauseAll}><span class="material-icons" aria-hidden="true">pause</span></button
      >
      <button
        class="mobile-bar-btn"
        aria-label="Refresh downloads"
        title="Refresh"
        onclick={onRefresh}><span class="material-icons" aria-hidden="true">refresh</span></button
      >
    </div>
    <div class="mobile-bar-divider"></div>
    <div class="mobile-bar-pagination">
      <button
        class="mobile-bar-page-btn"
        aria-label="Previous page"
        disabled={currentPage === 1}
        onclick={() => onPage(currentPage - 1)}
        ><span class="material-icons">chevron_left</span></button
      >
      <span class="mobile-bar-page-info">{currentPage} / {totalPages}</span>
      <button
        class="mobile-bar-page-btn"
        aria-label="Next page"
        disabled={currentPage === totalPages}
        onclick={() => onPage(currentPage + 1)}
        ><span class="material-icons">chevron_right</span></button
      >
    </div>
  </div>
</div>

<style>
  .mobile-cards {
    display: none;
  }
  .status-badge-v2 {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 7px;
    font-size: 0.55rem;
    font-weight: 800;
    color: var(--badge-accent, var(--cui-primary));
    background: color-mix(in srgb, var(--badge-accent, var(--cui-primary)) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--badge-accent, var(--cui-primary)) 30%, transparent);
    border-radius: var(--cui-radius-full);
    text-transform: uppercase;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.07em;
  }
  .status-badge-v2:before {
    content: '';
    display: inline-block;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.8;
    flex-shrink: 0;
  }
  .source-badge {
    display: inline-flex;
    align-items: center;
    padding: 2px 7px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, transparent);
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-primary) 8%, transparent);
    color: var(--cui-secondary);
    font-size: 0.55rem;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    font-family: var(--cui-font-mono);
    white-space: nowrap;
  }
  .progress-fill-v2 {
    position: relative;
    height: 100%;
    border-radius: var(--cui-radius-md);
    opacity: 0;
    transition:
      width var(--cui-duration-base) var(--cui-ease-standard),
      opacity 0.3s var(--cui-ease-standard),
      background-color 0.4s var(--cui-ease-standard);
  }
  .u083-trk {
    position: relative;
  }
  .u083-seg {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: inherit;
    background: var(--cui-primary);
    transition: opacity 0.4s var(--cui-ease-standard);
  }
  .u083-seg.a {
    animation: u083-a 1.6s cubic-bezier(0.65, 0.05, 0.35, 1) infinite;
  }
  .u083-seg.b {
    animation: u083-b 1.6s cubic-bezier(0.25, 0.6, 0.4, 1) 0.55s infinite;
  }
  @keyframes u083-a {
    0% {
      left: -35%;
      right: 100%;
    }
    60%,
    100% {
      left: 100%;
      right: -90%;
    }
  }
  @keyframes u083-b {
    0% {
      left: -200%;
      right: 100%;
    }
    60%,
    100% {
      left: 107%;
      right: -8%;
    }
  }
  .u083-trk.is-det .u083-seg {
    opacity: 0;
  }
  .u083-trk.is-det .u083-fill {
    opacity: 1;
  }
  .u083-trk.is-done .u083-fill {
    background: var(--cui-secondary) !important;
  }
  @media (prefers-reduced-motion: reduce) {
    .u083-seg.a,
    .u083-seg.b {
      animation: none !important;
      left: 0;
      right: 60%;
    }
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
    font-size: 0.66rem;
    line-height: 1.4;
  }
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .mobile-cards {
      display: flex;
      flex-direction: column;
      gap: 0.85rem;
      padding-bottom: calc(5.5rem + env(safe-area-inset-bottom, 0px));
    }
    .download-card-mobile {
      background: var(--cui-glass);
      border: 1px solid var(--cui-glass-border);
      border-radius: var(--cui-radius-md);
      padding: 1rem;
      box-shadow: var(--cui-shadow-glass);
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
      font-size: 0.8rem;
      font-weight: 600;
      color: var(--cui-text-primary);
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      flex: 1;
      min-width: 0;
    }
    .card-progress-mobile {
      height: 4px;
      background: var(--cui-glass-border);
      border-radius: 2px;
      overflow: hidden;
      margin-bottom: 0.75rem;
    }
    .card-meta-mobile {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.45rem 0.9rem;
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-size: 0.7rem;
      color: var(--cui-text-tertiary);
    }
    .meta-item {
      display: flex;
      align-items: center;
      gap: 0.25rem;
      min-width: 0;
    }
    .meta-item .material-icons {
      font-size: 14px;
    }
    .card-error-mobile {
      margin-top: 0.5rem;
      font-size: 0.65rem;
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
      border-radius: var(--cui-radius-full);
      color: var(--cui-text-tertiary);
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-size: 0.7rem;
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
      opacity: 0.65;
      font-size: 0.65rem;
    }
    .mobile-batch-card {
      background: var(--cui-glass);
      border: 1px solid var(--cui-glass-border);
      border-radius: var(--cui-radius-md);
      overflow: hidden;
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
      flex: 1;
      font-size: 0.8rem;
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
    .batch-progress-bar-mobile {
      position: relative;
      height: 4px;
      background: var(--cui-glass-border);
      border-radius: var(--cui-radius-md);
      overflow: hidden;
    }
    .batch-progress-fill-mobile {
      position: relative;
      height: 100%;
      border-radius: var(--cui-radius-md);
      opacity: 0;
      transition:
        width var(--cui-duration-slow) var(--cui-ease-standard),
        opacity 0.3s var(--cui-ease-standard),
        background-color 0.4s var(--cui-ease-standard);
    }
    .batch-meta-mobile {
      display: flex;
      align-items: center;
      gap: 0.75rem;
    }
    .batch-pct-mobile {
      font-size: 0.65rem;
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      color: var(--cui-text-tertiary);
      font-weight: 700;
    }
    .batch-speed-mobile {
      font-size: 0.65rem;
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      font-weight: 700;
    }
    .batch-count-mobile {
      font-size: 0.65rem;
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      color: var(--cui-text-tertiary);
    }
    .mobile-batch-children {
      border-top: 1px solid var(--cui-glass-border);
      display: flex;
      flex-direction: column;
      gap: 0;
    }
    .mobile-batch-children .download-card-mobile {
      border-radius: 0;
      border: none;
      border-bottom: 1px solid var(--cui-glass-border);
      padding: 0.75rem 1rem;
    }
    .mobile-batch-children .download-card-mobile:last-child {
      border-bottom: none;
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
      font-size: 0.68rem;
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
    .mobile-action-btn .material-icons {
      font-size: 14px;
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
      align-items: center;
      gap: 0.75rem;
      padding: 0.75rem 1rem calc(0.75rem + env(safe-area-inset-bottom, 0px));
      margin-top: 1rem;
      background: var(--cui-glass);
      border: 1px solid var(--cui-glass-border);
      border-radius: var(--cui-radius-md);
      overflow: hidden;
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
    .mobile-bar-btn .material-icons {
      font-size: 18px;
    }
    .mobile-bar-btn.btn-success {
      color: var(--cui-secondary);
      border-color: color-mix(in srgb, var(--cui-secondary) 25%, transparent);
    }
    .mobile-bar-btn.btn-danger {
      color: var(--cui-warning);
      border-color: color-mix(in srgb, var(--cui-warning) 25%, transparent);
    }
    .mobile-bar-divider {
      width: 1px;
      height: 24px;
      background: var(--cui-glass-border);
      flex-shrink: 0;
    }
    .mobile-bar-pagination {
      display: flex;
      align-items: center;
      gap: 0.5rem;
      flex: 1;
      justify-content: flex-end;
      min-width: 0;
    }
    .mobile-bar-page-btn {
      display: flex;
      align-items: center;
      justify-content: center;
      width: var(--cui-touch-min);
      height: var(--cui-touch-min);
      border-radius: 6px;
      border: 1px solid var(--cui-glass-border);
      background: var(--cui-surface-hover);
      color: var(--cui-text-primary);
      cursor: pointer;
      transition: background var(--cui-duration-fast) var(--cui-ease-standard);
      flex-shrink: 0;
    }
    .mobile-bar-page-btn:disabled {
      opacity: 0.3;
      cursor: not-allowed;
    }
    .mobile-bar-page-btn:not(:disabled):active {
      background: var(--cui-surface-active);
    }
    .mobile-bar-page-btn .material-icons {
      font-size: 18px;
    }
    .mobile-bar-page-info {
      font-size: 0.7rem;
      font-weight: 700;
      color: var(--cui-primary);
      font-family: var(--cui-font-mono);
      font-variant-numeric: tabular-nums;
      white-space: nowrap;
      flex-shrink: 0;
    }
    :global(.context-menu) {
      left: 50% !important;
      top: 50% !important;
      transform: translate(-50%, -50%) !important;
      min-width: 260px;
      max-width: calc(100vw - 2rem);
    }
  }
</style>
