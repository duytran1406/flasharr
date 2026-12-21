<!-- Hierarchical leaf row (Tier 2: Movie Part / File; Tier 3: TV Episode) -->
<script lang="ts">
  import { Square, SquareCheck } from 'lucide-svelte';
  import { Badge } from '@media-set/core-ui';
  import {
    formatBytes,
    formatETA,
    formatSpeed,
    type DownloadTask,
  } from '$lib/stores/downloads.svelte';
  import type { BatchSubItem } from './batchHierarchy';
  import {
    formatAddedDate,
    getStateColor,
    isActiveState,
    normalizeSource,
    taskSource,
  } from './downloadsHelpers';

  interface Props {
    subItem: BatchSubItem;
    tier: 2 | 3;
    selected: boolean;
    checked: boolean;
    justCompleted: boolean;
    onSelectRow: (taskId: string) => void;
    onToggleCheck: (taskId: string) => void;
    onShowDetails: (task: DownloadTask) => void;
    onContextMenu: (e: MouseEvent, taskId: string) => void;
  }

  let {
    subItem,
    tier,
    selected,
    checked,
    justCompleted,
    onSelectRow,
    onToggleCheck,
    onShowDetails,
    onContextMenu,
  }: Props = $props();

  let task = $derived(subItem.task);
  let stateColor = $derived(getStateColor(task.state));
  let active = $derived(isActiveState(task.state));
  let source = $derived(taskSource(task));

  function sourceLabelClass(rawSource: string | null | undefined): string {
    const s = normalizeSource(rawSource);
    if (s === 'torrent') return 'torrent';
    if (s === 'debrid') return 'torbox';
    return 'fshare';
  }

  function stateBadgeVariant(state: string) {
    if (state === 'COMPLETED' || state === 'Seeding') return 'success';
    if (state === 'FAILED') return 'danger';
    if (state === 'PAUSED') return 'warning';
    if (state === 'MIXED') return 'info';
    return 'primary';
  }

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

  function handleKeydown(e: KeyboardEvent) {
    if (e.shiftKey && e.key === 'F10') {
      e.preventDefault();
      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      onContextMenu(
        new MouseEvent('contextmenu', { clientX: rect.left + 24, clientY: rect.top + 24 }),
        task.id,
      );
    } else if (e.key === 'Enter') {
      e.preventDefault();
      onShowDetails(task);
    }
  }
</script>

<tr
  class="transfer-row leaf-row"
  class:tier-2={tier === 2}
  class:tier-3={tier === 3}
  class:error-row={task.state === 'FAILED'}
  class:selected-row={selected || checked}
  class:just-completed={justCompleted}
  data-id={task.id}
  data-download-id={task.id}
  tabindex="0"
  onclick={() => onSelectRow(task.id)}
  ondblclick={() => onShowDetails(task)}
  onkeydown={handleKeydown}
  oncontextmenu={(e) => onContextMenu(e, task.id)}
>
  <td class="filename-cell leaf-filename-cell" title={subItem.sublabel || subItem.label}>
    <div class="leaf-main-row">
      <button
        type="button"
        role="checkbox"
        aria-checked={checked}
        aria-label={`Select ${subItem.label}`}
        class="tree-check"
        class:is-checked={checked}
        onclick={(e) => {
          e.stopPropagation();
          onToggleCheck(task.id);
        }}
      >
        {#if checked}<SquareCheck size={16} aria-hidden="true" />{:else}<Square
            size={16}
            aria-hidden="true"
          />{/if}
      </button>
      <span class="tree-elbow" aria-hidden="true"></span>
      <div class="leaf-titles">
        <div class="leaf-primary-line">
          <span class="leaf-title">{subItem.label}</span>
          {#if task.quality}
            <Badge variant="purple" size="xs" title={task.quality}>
              {task.resolution || task.quality}
            </Badge>
          {/if}
        </div>
        {#if subItem.sublabel}
          <span class="leaf-sublabel">{subItem.sublabel}</span>
        {/if}
      </div>
    </div>
  </td>
  <td class="source-cell">
    <Badge variant="success" size="sm">
      <span class="source-label source-label--{sourceLabelClass(source)}">{source}</span>
    </Badge>
  </td>
  <td>
    <Badge
      variant={stateBadgeVariant(task.state)}
      size="sm"
      text={task.state}
      title={task.error_message || ''}
    />
    {#if task.error_message}
      <div class="error-preview" title={task.error_message}>{task.error_message}</div>
    {/if}
  </td>
  <td class="size-cell">{formatBytes(subItem.size)}</td>
  <td>
    <div class="progress-cell-v2">
      <div
        class="progress-bar-v2 u083-trk"
        class:is-det={!isIndeterminateTrack(task.state, task.progress)}
        class:is-done={task.state === 'COMPLETED'}
      >
        <span class="u083-seg a" aria-hidden="true"></span>
        <span class="u083-seg b" aria-hidden="true"></span>
        <div
          class="progress-fill-v2 u083-fill"
          style="--progress:{task.progress}%;--bar-color:{stateColor};"
        ></div>
      </div>
      <span class="progress-text-v2">{task.progress.toFixed(1)}%</span>
    </div>
  </td>
  <td class="speed-cell">{active && task.speed ? formatSpeed(task.speed) : '--'}</td>
  <td class="eta-cell">{active && task.eta ? formatETA(task.eta) : '--'}</td>
  <td class="date-cell">{formatAddedDate(task.created_at)}</td>
</tr>

<style>
  .leaf-row {
    background: var(--cui-surface-1);
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
    cursor: pointer;
  }
  .leaf-row:hover {
    background: var(--cui-surface-hover);
  }
  .leaf-row.error-row {
    background: color-mix(in srgb, var(--cui-danger) 6%, var(--cui-surface-1));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--cui-danger) 24%, transparent);
  }
  .leaf-row.selected-row {
    background: var(--cui-surface-selected);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--cui-primary) 34%, transparent);
  }
  .leaf-row.just-completed {
    animation: completion-celebrate 1.5s ease-out;
  }
  @keyframes completion-celebrate {
    0% {
      background: transparent;
    }
    15% {
      background: color-mix(in srgb, var(--cui-secondary) 25%, transparent);
      box-shadow: 0 0 30px color-mix(in srgb, var(--cui-secondary) 40%, transparent);
    }
    40% {
      background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
    }
    to {
      background: color-mix(in srgb, var(--cui-secondary) 3%, transparent);
    }
  }
  .leaf-row td {
    padding: 0.46rem 1rem;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    border-bottom: 1px solid var(--cui-glass-border);
    vertical-align: middle;
  }
  .leaf-row.tier-2 .leaf-filename-cell {
    padding-left: 1.9rem;
  }
  .leaf-row.tier-3 .leaf-filename-cell {
    padding-left: 3.1rem;
  }
  .leaf-main-row {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }
  .tree-check {
    flex-shrink: 0;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
  }
  .tree-check:hover,
  .tree-check.is-checked {
    color: var(--cui-primary);
  }
  @media (pointer: coarse) {
    .tree-check {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
    }
  }
  .tree-elbow {
    flex-shrink: 0;
    width: 10px;
    height: 10px;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    box-shadow: -1px 0 0 0 color-mix(in srgb, var(--cui-primary) 32%, var(--cui-glass-border));
    margin-top: -4px;
  }
  .leaf-titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  .leaf-primary-line {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .leaf-title {
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .leaf-sublabel {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .source-cell {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .source-label--fshare {
    color: var(--cui-danger);
  }
  .source-label--torrent {
    color: var(--cui-warning);
  }
  .source-label--torbox {
    color: var(--cui-secondary);
  }
  .progress-bar-v2 {
    position: relative;
    height: 4px;
    background: var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    overflow: hidden;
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
  .progress-fill-v2 {
    position: relative;
    height: 100%;
    width: var(--progress, 0%);
    background: var(--bar-color, var(--cui-primary));
    border-radius: var(--cui-radius-md);
    opacity: 0;
    transition:
      width var(--cui-duration-base) var(--cui-ease-standard),
      opacity 0.3s var(--cui-ease-standard),
      background-color 0.4s var(--cui-ease-standard);
  }
  .u083-trk.is-det .u083-seg {
    opacity: 0;
  }
  .u083-trk.is-det .progress-fill-v2 {
    opacity: 1;
  }
  .u083-trk.is-done .progress-fill-v2 {
    background: var(--cui-secondary);
  }
  .progress-cell-v2 {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .progress-text-v2 {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .error-preview {
    margin-top: 4px;
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .size-cell {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    white-space: nowrap;
  }
  .speed-cell {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    white-space: nowrap;
  }
  .eta-cell {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    white-space: nowrap;
  }
  .leaf-row td.date-cell {
    padding-inline: 0.45rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @media (prefers-reduced-motion: reduce) {
    .u083-seg.a,
    .u083-seg.b {
      animation: none !important;
      left: 0;
      right: 60%;
    }
    .leaf-row,
    .progress-fill-v2 {
      transition: none !important;
    }
    .leaf-row.just-completed {
      animation: none !important;
    }
  }
</style>
