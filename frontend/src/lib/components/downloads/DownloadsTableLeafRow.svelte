<script lang="ts">
  import { Badge, CuiTableCell, Tag, downloadStatusBadge, sourceBadge } from '@media-set/core-ui';
  import { File, FileArchive, FileText, FileVideo, Film, Tv } from 'lucide-svelte';
  import {
    formatBytes,
    formatETA,
    formatSpeed,
    type DownloadTask,
  } from '$lib/stores/downloads.svelte';
  import { leafStatus, type BatchSubItem } from './batchHierarchy';
  import {
    downloadRowStatusColor,
    formatAddedDate,
    getStateColor,
    isActiveState,
    taskSource,
  } from './downloadsHelpers';

  interface Props {
    subItem: BatchSubItem;
    tier: 1 | 2 | 3;
    posterUrl?: string | null;
    selected: boolean;
    checked: boolean;
    justCompleted: boolean;
    isLast?: boolean;
    parentHasMoreSiblings?: boolean;
    showCheckboxGutter?: boolean;
    hasAnySelection?: boolean;
    visibleColumns?: Set<string>;
    sortRowId?: string;
    rankDelta?: number;
    activeSortBy?: string;
    onSelectRow: (taskId: string) => void;
    onToggleCheck: (taskId: string) => void;
    onShowDetails: (task: DownloadTask) => void;
    onEvaluateTask?: (task: DownloadTask) => void;
    onContextMenu: (e: MouseEvent, taskId: string, subItem?: BatchSubItem) => void;
    onRetryFileImport?: (taskId: string, name: string) => void;
  }

  // eslint-disable-next-line svelte/no-unused-props
  let {
    subItem,
    tier,
    posterUrl = null,
    selected,
    justCompleted,
    sortRowId,
    onSelectRow,
    onShowDetails,
    onEvaluateTask,
    onContextMenu,
    onRetryFileImport,
  }: Props = $props();

  let imgError = $state(false);
  $effect(() => {
    void posterUrl;
    imgError = false;
  });

  let task = $derived(subItem.task);
  let stateColor = $derived(getStateColor(task.state));
  let active = $derived(isActiveState(task.state));
  let source = $derived(taskSource(task));
  let displayState = $derived(task.needs_evaluation ? 'EVALUATE' : leafStatus(task));
  let statusLineColor = $derived(
    task.needs_evaluation ? 'var(--cui-warning)' : downloadRowStatusColor(displayState),
  );

  function fileTypeKind(name: string): 'video' | 'archive' | 'text' | 'file' {
    if (/\.(mkv|mp4|avi|m2ts|ts|mov|wmv|webm|m4v|iso)$/i.test(name)) return 'video';
    if (/\.(rar|zip|7z|tar|gz|bz2|xz)$/i.test(name)) return 'archive';
    if (/\.(srt|ass|ssa|vtt|sub|nfo|txt)$/i.test(name)) return 'text';
    return 'file';
  }

  let fileKind = $derived(fileTypeKind(subItem.fileName || task.filename || subItem.label));
  let showPoster = $derived(Boolean(posterUrl && !imgError && tier < 3 && !subItem.isPackFile));
  let srcBadge = $derived(sourceBadge(source));
  let stBadge = $derived(
    task.needs_evaluation
      ? { tone: 'warning' as const, label: 'EVALUATE', dot: true }
      : downloadStatusBadge(displayState),
  );

  function handleKeydown(e: KeyboardEvent) {
    if (e.target !== e.currentTarget) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      onShowDetails(task);
    }
  }
</script>

<CuiTableCell
  class={`transfer-row${tier >= 2 ? ' batch-child-row' : ''}${tier === 3 ? ' tier-3' : ''}${displayState === 'FAILED' ? ' error-row' : ''}${selected ? ' selected-row' : ''}${justCompleted ? ' just-completed' : ''}`}
  {tier}
  {selected}
  error={displayState === 'FAILED'}
  highlighted={justCompleted}
  interactive={true}
  statusColor={statusLineColor}
  statusLabel={displayState}
  id={`desktop-file-${encodeURIComponent(subItem.key)}`}
  dataId={subItem.key}
  dataDownloadId={task.id}
  dataSortRowId={sortRowId}
  leadClass={`filename-cell${tier >= 2 ? ' batch-child-filename' : ''}${tier === 3 ? ' batch-child-filename--deep' : ''}`}
  leadTitle={subItem.sublabel || subItem.label}
  onclick={() => onSelectRow(subItem.key)}
  ondblclick={() => onShowDetails(task)}
  onkeydown={handleKeydown}
  onContextMenu={(e) => onContextMenu(e, task.id, subItem)}
>
  {#snippet banner()}
    {#if showPoster}
      <span class="dl-leaf-poster" class:is-child={tier >= 2}>
        <img src={posterUrl} alt="" loading="lazy" onerror={() => (imgError = true)} />
      </span>
    {:else}
      <span class="dl-leaf-banner" class:is-child={tier >= 2}>
        {#if tier >= 2 || subItem.isPackFile}
          {#if fileKind === 'video'}
            <FileVideo size={14} aria-hidden="true" />
          {:else if fileKind === 'archive'}
            <FileArchive size={14} aria-hidden="true" />
          {:else if fileKind === 'text'}
            <FileText size={14} aria-hidden="true" />
          {:else}
            <File size={14} aria-hidden="true" />
          {/if}
        {:else if task.media_type === 'tv'}
          <Tv size={14} aria-hidden="true" />
        {:else}
          <Film size={14} aria-hidden="true" />
        {/if}
      </span>
    {/if}
  {/snippet}

  {#snippet lead()}
    <div class="dl-leaf-copy">
      <span class="filename-text" class:episode-title={tier >= 2}>{subItem.label}</span>
      {#if task.quality}
        <Tag
          variant="format"
          size="xs"
          label={task.resolution || task.quality}
          title={task.quality}
        />
      {/if}
      {#if task.needs_evaluation && onEvaluateTask}
        <button
          type="button"
          class="inline-evaluate-btn"
          onclick={(e) => {
            e.stopPropagation();
            onEvaluateTask(task);
          }}>Evaluate</button
        >
      {/if}
      {#if subItem.isPackFile && subItem.fileName && task.file_state === 'failed' && onRetryFileImport}
        <button
          type="button"
          class="inline-retry-btn"
          onclick={(e) => {
            e.stopPropagation();
            onRetryFileImport(task.id, subItem.fileName!);
          }}>Retry import</button
        >
      {/if}
      {#if subItem.sublabel}
        <span class="episode-filename">{subItem.sublabel}</span>
      {/if}
    </div>
  {/snippet}

  {#snippet cells()}
    <td class="source-cell">
      <Badge tone={srcBadge.tone} size="xs" text={srcBadge.label} />
    </td>
    <td>
      <Badge
        tone={stBadge.tone}
        dot={stBadge.dot}
        size="xs"
        text={stBadge.label}
        title={task.error_message || (displayState === 'UNTRACKED' ? 'File status not reported' : '')}
      />
      {#if task.error_message}
        <div class="error-preview" title={task.error_message}>{task.error_message.slice(0, 40)}</div>
      {/if}
    </td>
    <td class="size-cell">
      {task.file_size_known === false ? '—' : formatBytes(subItem.size)}
    </td>
    <td>
      <div class="progress-cell-v2">
        {#if subItem.progressKnown !== false}
          <div class="progress-bar-v2">
            <div
              class="progress-fill-v2"
              style="--progress:{task.progress}%;--bar-color:{stateColor};"
            ></div>
          </div>
          <span class="progress-text-v2">{task.progress.toFixed(1)}%</span>
        {:else}
          <span class="progress-text-v2" title="File progress not reported">—</span>
        {/if}
      </div>
    </td>
    <td class="speed-cell">{active && task.speed ? formatSpeed(task.speed) : '—'}</td>
    <td class="eta-cell">{active && task.eta ? formatETA(task.eta) : '—'}</td>
    <td class="date-cell">{formatAddedDate(task.created_at)}</td>
  {/snippet}
</CuiTableCell>

<style>
  .dl-leaf-poster {
    display: grid;
    place-items: center;
    width: 32px;
    height: 48px;
    overflow: hidden;
    background: var(--cui-surface-3);
    border: 1px solid color-mix(in srgb, var(--cui-line) 75%, transparent);
    clip-path: var(--cui-chamfer-xs);
  }

  .dl-leaf-poster.is-child {
    width: 26px;
    height: 38px;
  }

  .dl-leaf-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .dl-leaf-banner {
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

  .dl-leaf-banner.is-child {
    width: 24px;
    height: 24px;
    opacity: 0.85;
  }

  .dl-leaf-copy {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
  }

  .inline-retry-btn {
    border: 0;
    background: transparent;
    color: var(--cui-primary);
    font-size: 0.65rem;
    font-weight: 600;
    cursor: pointer;
    padding: 0 4px;
    text-decoration: underline;
  }

  .inline-evaluate-btn {
    border: 1px solid color-mix(in srgb, var(--cui-warning) 55%, transparent);
    background: color-mix(in srgb, var(--cui-warning) 12%, transparent);
    color: var(--cui-warning);
    font-size: 0.64rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    cursor: pointer;
    padding: 1px 6px;
  }

  .inline-evaluate-btn:hover {
    background: color-mix(in srgb, var(--cui-warning) 20%, transparent);
  }
</style>
