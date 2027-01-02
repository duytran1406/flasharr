<!-- Lucian UX/UI Prompt #038 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#038 -->
<script lang="ts">
  import {
    Bug,
    CloudDownload,
    Copy,
    ExternalLink,
    Info,
    Magnet,
    Network,
    Pause,
    Play,
    Radio,
    RefreshCw,
    Scale,
    ScrollText,
    ShieldCheck,
    Square,
    Trash2,
  } from 'lucide-svelte';
  import { tick } from 'svelte';
  import type { DownloadTask } from '$lib/stores/downloads.svelte';
  import { failedTaskErrors, type BatchSubItem } from './batchHierarchy';
  import {
    computeContextMenuPlacement,
    copySourceLabel,
    isDebridTask,
    isTorrentTask,
    resolveBatchMediaInfoPath,
    type BatchGroup,
    type ContextMenuPosition,
  } from './downloadsHelpers';

  type DownloadAction = 'pause' | 'resume' | 'retry' | 'redownload' | 'delete';
  type BatchAction = 'pause' | 'resume' | 'retry' | 'redownload' | 'delete';

  interface Props {
    contextMenuId: string | null;
    readOnly?: boolean;
    contextSubItem?: BatchSubItem | null;
    contextMenuPos: ContextMenuPosition;
    batchContextMenu: BatchGroup | null;
    batchContextMenuPos: ContextMenuPosition;
    allDownloads: DownloadTask[];
    onAction: (action: DownloadAction, id: string) => void;
    onOpenInfo: (task: DownloadTask) => void;
    onShowTaskDetails: (task: DownloadTask) => void;
    onEvaluateTask?: (task: DownloadTask) => void;
    onRetryFileImport?: (taskId: string, fileName: string) => void;
    onReannounceTorrent?: (taskId: string) => void;
    onRecheckTorrent?: (taskId: string) => void;
    onStopSeedingTorrent?: (taskId: string) => void;
    onCopyMagnetLink?: (task: DownloadTask) => void;
    onCopyFilePath?: (filePath: string) => void;
    onCopySafeSource: (task: DownloadTask) => void;
    onCopyError: (message: string) => void;
    onShowDeleteConfirm: (task: DownloadTask) => void;
    onBatchAction: (action: BatchAction, group: BatchGroup) => void;
    onShowBatchDetails: (batch: BatchGroup) => void;
    onOpenBatchInfo?: (group: BatchGroup) => void;
    onHide: () => void;
  }

  let {
    contextMenuId,
    readOnly = false,
    contextSubItem = null,
    contextMenuPos,
    batchContextMenu,
    batchContextMenuPos,
    allDownloads,
    onAction,
    onOpenInfo,
    onShowTaskDetails,
    onEvaluateTask,
    onRetryFileImport,
    onReannounceTorrent,
    onRecheckTorrent,
    onStopSeedingTorrent,
    onCopyMagnetLink,
    onCopyFilePath,
    onCopySafeSource,
    onCopyError,
    onShowDeleteConfirm,
    onBatchAction,
    onShowBatchDetails,
    onOpenBatchInfo,
    onHide,
  }: Props = $props();

  let contextTask = $derived(
    contextMenuId ? allDownloads.find((task) => task.id === contextMenuId) : undefined,
  );
  let activeSubItem = $derived(
    contextSubItem && contextTask && contextSubItem.task.id === contextTask.id
      ? contextSubItem
      : null,
  );
  let errorMessage = $derived(activeSubItem?.task.error_message?.trim() || contextTask?.error_message);
  let isPackFile = $derived(Boolean(activeSubItem?.isPackFile));
  let isNativeTorrent = $derived(
    Boolean(contextTask && isTorrentTask(contextTask) && !isDebridTask(contextTask)),
  );
  let headerTitle = $derived(activeSubItem ? activeSubItem.label : (contextTask?.filename ?? ''));

  /**
   * Portals the menu to `document.body` so ancestor transforms (such as
   * `.transition-wrapper` route entrance animations) or backdrop-filters never
   * create an offset containing block for `position: fixed`.
   */
  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return {
      destroy() {
        node.remove();
      },
    };
  }

  function menuKeyboard(node: HTMLElement) {
    const previous = document.activeElement;
    tick().then(() => node.querySelector<HTMLElement>('[role="menuitem"]')?.focus());
    const onKeydown = (e: KeyboardEvent) => {
      const items = [...node.querySelectorAll<HTMLElement>('[role="menuitem"]:not([disabled])')];
      const index = items.indexOf(document.activeElement as HTMLElement);
      if (e.key === 'Escape' || e.key === 'Tab') {
        e.preventDefault();
        e.stopPropagation();
        onHide();
        if (previous instanceof HTMLElement) previous.focus();
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        items[(index + 1) % items.length]?.focus();
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        items[(index - 1 + items.length) % items.length]?.focus();
      } else if (e.key === 'Home') {
        e.preventDefault();
        items[0]?.focus();
      } else if (e.key === 'End') {
        e.preventDefault();
        items.at(-1)?.focus();
      }
    };
    node.addEventListener('keydown', onKeydown);
    return {
      destroy() {
        node.removeEventListener('keydown', onKeydown);
      },
    };
  }

  /**
   * Positions the menu directly at `pointer` `(clientX, clientY)` using unscaled
   * `offsetWidth`/`offsetHeight`; updates whenever the pointer anchor changes.
   */
  function anchorAtPointer(node: HTMLElement, initialPos: ContextMenuPosition) {
    let pos = initialPos;
    const apply = () => {
      const placed = computeContextMenuPlacement(
        pos,
        { width: node.offsetWidth, height: node.offsetHeight },
        { width: window.innerWidth, height: window.innerHeight },
      );
      node.style.left = `${placed.left}px`;
      node.style.top = `${placed.top}px`;
      node.style.transformOrigin = `${placed.originX} ${placed.originY}`;
    };
    apply();
    const rafId = requestAnimationFrame(apply);
    window.addEventListener('resize', apply);
    return {
      update(nextPos: ContextMenuPosition) {
        pos = nextPos;
        apply();
      },
      destroy() {
        cancelAnimationFrame(rafId);
        window.removeEventListener('resize', apply);
      },
    };
  }

  function truncate(text: string): string {
    return text.length > 40 ? text.substring(0, 40) + '...' : text;
  }
</script>

{#if contextMenuId && contextTask}
  {#key `${activeSubItem?.key ?? contextMenuId}:${contextMenuPos.x}:${contextMenuPos.y}`}
    <div
      class="context-menu cui-menu"
      role="menu"
      tabindex="-1"
      style="left:{contextMenuPos.x}px;top:{contextMenuPos.y}px;"
      use:portal
      use:anchorAtPointer={contextMenuPos}
      use:menuKeyboard
      onclick={(e) => e.stopPropagation()}
      oncontextmenu={(e) => e.stopPropagation()}
      onkeydown={(e) => e.stopPropagation()}
    >
      <div class="context-header">{truncate(headerTitle)}</div>
      {#if isPackFile && activeSubItem?.fileName}
        <div class="context-sub" title={activeSubItem.fileName}>{activeSubItem.fileName}</div>
      {/if}
      {#if !readOnly && isPackFile && activeSubItem?.fileName && activeSubItem.task.file_state === 'failed' && onRetryFileImport}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onRetryFileImport(contextTask.id, activeSubItem.fileName!)}
          ><RefreshCw size={16} aria-hidden="true" />Retry File Import</button
        >
      {/if}
      {#if !readOnly && (contextTask.state === 'DOWNLOADING' || contextTask.state === 'STARTING')}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('pause', contextMenuId)}
          ><Pause size={16} aria-hidden="true" />Pause Download</button
        >
      {:else if !readOnly && contextTask.state === 'PAUSED'}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('resume', contextMenuId)}
          ><Play size={16} aria-hidden="true" />Resume Download</button
        >
      {:else if !readOnly && (contextTask.state === 'QUEUED' || contextTask.state === 'WAITING')}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('resume', contextMenuId)}
          ><Play size={16} aria-hidden="true" />Start Now</button
        >
      {/if}
      {#if contextTask.needs_evaluation && onEvaluateTask}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onEvaluateTask(contextTask)}
          ><Scale size={16} aria-hidden="true" />Evaluate Conflict</button
        >
      {/if}
      {#if !readOnly && contextTask.state === 'FAILED'}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('retry', contextMenuId)}
          ><RefreshCw size={16} aria-hidden="true" />{isPackFile ? 'Retry Pack' : 'Retry Download'}</button
        >
      {/if}
      {#if !readOnly && (contextTask.state === 'COMPLETED' || contextTask.state === 'FAILED' || contextTask.state === 'PAUSED' || contextTask.state === 'CANCELLED')}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('redownload', contextMenuId)}
          ><CloudDownload size={16} aria-hidden="true" />Re-download Task</button
        >
      {/if}
      <button role="menuitem" class="context-item" onclick={() => onOpenInfo(contextTask)}
        ><ExternalLink size={16} aria-hidden="true" />Open Media Info</button
      >
      <button role="menuitem" class="context-item" onclick={() => onShowTaskDetails(contextTask)}
        ><Info size={16} aria-hidden="true" />View Details</button
      >
      {#if isNativeTorrent}
        <div class="context-divider"></div>
        <button role="menuitem" class="context-item" onclick={() => onShowTaskDetails(contextTask)}
          ><Network size={16} aria-hidden="true" />Torrent Swarm &amp; Peers</button
        >
        {#if !readOnly && (contextTask.state === 'DOWNLOADING' || contextTask.state === 'STARTING' || contextTask.state === 'COMPLETED') && onReannounceTorrent}
          <button
            role="menuitem"
            class="context-item"
            onclick={() => onReannounceTorrent(contextTask.id)}
            ><Radio size={16} aria-hidden="true" />Re-announce Trackers</button
          >
        {/if}
        {#if !readOnly && (contextTask.state === 'DOWNLOADING' || contextTask.state === 'STARTING' || contextTask.state === 'PAUSED' || contextTask.state === 'QUEUED') && onRecheckTorrent}
          <button
            role="menuitem"
            class="context-item"
            onclick={() => onRecheckTorrent(contextTask.id)}
            ><ShieldCheck size={16} aria-hidden="true" />Force Recheck Files</button
          >
        {/if}
        {#if !readOnly && contextTask.state === 'COMPLETED' && onStopSeedingTorrent}
          <button
            role="menuitem"
            class="context-item"
            onclick={() => onStopSeedingTorrent(contextTask.id)}
            ><Square size={16} aria-hidden="true" />Stop Seeding</button
          >
        {/if}
        {#if contextTask.info_hash && onCopyMagnetLink}
          <button
            role="menuitem"
            class="context-item"
            onclick={() => {
              onCopyMagnetLink(contextTask);
              onHide();
            }}><Magnet size={16} aria-hidden="true" />Copy Magnet Link</button
          >
        {/if}
      {/if}
      <div class="context-divider"></div>
      {#if activeSubItem?.task.destination && onCopyFilePath}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onCopyFilePath(activeSubItem.task.destination!)}
          ><Copy size={16} aria-hidden="true" />Copy File Path</button
        >
      {/if}
      <button
        role="menuitem"
        class="context-item"
        onclick={() => {
          onCopySafeSource(contextTask);
          onHide();
        }}><Copy size={16} aria-hidden="true" /> {copySourceLabel(contextTask)}</button
      >
      {#if errorMessage}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onCopyError(errorMessage ?? '')}
          ><Bug size={16} aria-hidden="true" />Copy Error Message</button
        >
      {/if}
      {#if !readOnly}
        <div class="context-divider"></div>
        <button
          role="menuitem"
          class="context-item danger"
          onclick={() => onShowDeleteConfirm(contextTask)}
          ><Trash2 size={16} aria-hidden="true" />{isPackFile ? 'Delete Pack Task' : 'Delete Task'}</button
        >
      {/if}
    </div>
  {/key}
{/if}

{#if batchContextMenu}
  {@const batchMediaTarget = resolveBatchMediaInfoPath(batchContextMenu)}
  {@const errors = failedTaskErrors(batchContextMenu.downloads)}
  {@const actionTaskIds = batchContextMenu.actionTaskIds}
  {@const actionCount = actionTaskIds?.length ?? batchContextMenu.totalItems}
  {@const retryCount = actionTaskIds
    ? batchContextMenu.downloads.filter((task) => actionTaskIds.includes(task.id) && task.state === 'FAILED').length
    : batchContextMenu.downloads.filter((task) => task.state === 'FAILED').length}
  {#key `${batchContextMenu.batchId}:${batchContextMenuPos.x}:${batchContextMenuPos.y}`}
    <div
      class="context-menu cui-menu"
      role="menu"
      tabindex="-1"
      style="left:{batchContextMenuPos.x}px;top:{batchContextMenuPos.y}px;"
      use:portal
      use:anchorAtPointer={batchContextMenuPos}
      use:menuKeyboard
      onclick={(e) => e.stopPropagation()}
      oncontextmenu={(e) => e.stopPropagation()}
      onkeydown={(e) => e.stopPropagation()}
    >
      <div class="context-header">{truncate(batchContextMenu.batchName)}</div>
      {#if !readOnly && actionCount > 0}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onBatchAction('resume', batchContextMenu)}
          ><Play size={16} aria-hidden="true" />Resume All</button
        >
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onBatchAction('pause', batchContextMenu)}
          ><Pause size={16} aria-hidden="true" />Pause All</button
        >
        {#if retryCount > 0}
          <button
            role="menuitem"
            class="context-item"
            onclick={() => onBatchAction('retry', batchContextMenu)}
            ><RefreshCw size={16} aria-hidden="true" />Retry Failed ({retryCount})</button
          >
        {/if}
      {/if}
      {#if errors.length}
        <button
          type="button"
          role="menuitem"
          class="context-item"
          onclick={() => onCopyError(errors.join('\n'))}
          ><Bug size={16} aria-hidden="true" />Copy Error Message</button
        >
      {/if}
      {#if batchMediaTarget && onOpenBatchInfo}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onOpenBatchInfo(batchContextMenu)}
          ><ExternalLink size={16} aria-hidden="true" />Open Media Info</button
        >
      {/if}
      <button
        role="menuitem"
        class="context-item"
        onclick={() => onShowBatchDetails(batchContextMenu)}
        ><Info size={16} aria-hidden="true" />View Details</button
      >
      {#if batchContextMenu.downloads.length === 1}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onShowTaskDetails(batchContextMenu.downloads[0]!)}
          ><ScrollText size={16} aria-hidden="true" />View Transfer Plan</button
        >
      {/if}
      {#if !readOnly && actionCount > 0}
        <button
          role="menuitem"
          class="context-item"
          style="color:var(--cui-secondary)"
          onclick={() => onBatchAction('redownload', batchContextMenu)}
          ><CloudDownload size={16} aria-hidden="true" />Re-download All Tasks</button
        >
        <div class="context-divider"></div>
        <button
          role="menuitem"
          class="context-item danger"
          onclick={() => onBatchAction('delete', batchContextMenu)}
          ><Trash2 size={16} aria-hidden="true" />Delete ({actionCount})</button
        >
      {/if}
    </div>
  {/key}
{/if}

<style>
  .context-menu {
    position: fixed;
    min-width: 240px;
    max-width: min(360px, calc(100vw - 24px));
    max-height: calc(100dvh - 24px);
    overflow: auto;
    z-index: var(--cui-z-overlay);
  }
  .context-item.danger {
    color: var(--cui-danger);
  }
  @media (hover: hover) {
    .context-item.danger:hover {
      background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
    }
  }
  .context-header {
    padding: var(--cui-space-xs) var(--cui-space-sm) var(--cui-space-sm);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .context-sub {
    padding: 0 var(--cui-space-sm) var(--cui-space-xs);
    margin-top: -6px;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .context-divider {
    height: 1px;
    margin: var(--cui-space-xs) 0;
    background: var(--cui-line);
  }
  @media (pointer: coarse) {
    .context-item {
      min-height: 44px;
    }
  }
</style>
