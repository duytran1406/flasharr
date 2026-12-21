<!-- Lucian UX/UI Prompt #038 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#038 -->
<script lang="ts">
  import {
    Bug,
    CloudDownload,
    Copy,
    ExternalLink,
    Info,
    Pause,
    Play,
    RefreshCw,
    ScrollText,
    Trash2,
  } from 'lucide-svelte';
  import { tick } from 'svelte';
  import type { DownloadTask } from '$lib/stores/downloads.svelte';
  import {
    computeContextMenuPlacement,
    copySourceLabel,
    type BatchGroup,
    type ContextMenuPosition,
  } from './downloadsHelpers';

  type DownloadAction = 'pause' | 'resume' | 'retry' | 'redownload' | 'delete';
  type BatchAction = 'pause' | 'resume' | 'retry' | 'redownload' | 'delete';

  interface Props {
    contextMenuId: string | null;
    contextMenuPos: ContextMenuPosition;
    batchContextMenu: BatchGroup | null;
    batchContextMenuPos: ContextMenuPosition;
    allDownloads: DownloadTask[];
    onAction: (action: DownloadAction, id: string) => void;
    onOpenInfo: (task: DownloadTask) => void;
    onShowTaskDetails: (task: DownloadTask) => void;
    onCopySafeSource: (task: DownloadTask) => void;
    onCopyError: (message: string) => void;
    onShowDeleteConfirm: (task: DownloadTask) => void;
    onBatchAction: (action: BatchAction, group: BatchGroup) => void;
    onShowBatchDetails: (batch: BatchGroup) => void;
    onHide: () => void;
  }

  let {
    contextMenuId,
    contextMenuPos,
    batchContextMenu,
    batchContextMenuPos,
    allDownloads,
    onAction,
    onOpenInfo,
    onShowTaskDetails,
    onCopySafeSource,
    onCopyError,
    onShowDeleteConfirm,
    onBatchAction,
    onShowBatchDetails,
    onHide,
  }: Props = $props();

  let contextTask = $derived(
    contextMenuId ? allDownloads.find((task) => task.id === contextMenuId) : undefined,
  );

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
    tick().then(() => node.querySelector<HTMLElement>('[role="menuitem"]')?.focus());
    const onKeydown = (e: KeyboardEvent) => {
      const items = [...node.querySelectorAll<HTMLElement>('[role="menuitem"]:not([disabled])')];
      const index = items.indexOf(document.activeElement as HTMLElement);
      if (e.key === 'Escape') {
        e.preventDefault();
        onHide();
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
   * `offsetWidth`/`offsetHeight` (unaffected by the #038 `scale(0.85)` entrance
   * keyframe) and updates cleanly whenever the user right-clicks a new spot.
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
  {#key `${contextMenuId}:${contextMenuPos.x}:${contextMenuPos.y}`}
    <div
      class="context-menu"
      role="menu"
      tabindex="-1"
      style="left:{contextMenuPos.x}px;top:{contextMenuPos.y}px;"
      use:portal
      use:anchorAtPointer={contextMenuPos}
      use:menuKeyboard
      onclick={(e) => e.stopPropagation()}
      oncontextmenu={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === 'Escape' && onHide()}
    >
      <div class="context-header">{truncate(contextTask.filename)}</div>
      {#if contextTask.state === 'DOWNLOADING' || contextTask.state === 'STARTING'}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('pause', contextMenuId)}
          ><Pause size={16} aria-hidden="true" />Pause Download</button
        >
      {:else if contextTask.state === 'PAUSED'}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('resume', contextMenuId)}
          ><Play size={16} aria-hidden="true" />Resume Download</button
        >
      {:else if contextTask.state === 'QUEUED' || contextTask.state === 'WAITING'}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('resume', contextMenuId)}
          ><Play size={16} aria-hidden="true" />Start Now</button
        >
      {/if}
      {#if contextTask.state === 'FAILED'}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onAction('retry', contextMenuId)}
          ><RefreshCw size={16} aria-hidden="true" />Retry Download</button
        >
      {/if}
      {#if contextTask.state === 'COMPLETED' || contextTask.state === 'FAILED' || contextTask.state === 'PAUSED' || contextTask.state === 'CANCELLED'}
        <button
          role="menuitem"
          class="context-item"
          style="color:var(--cui-secondary)"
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
      <div class="context-divider"></div>
      <button
        role="menuitem"
        class="context-item"
        onclick={() => {
          onCopySafeSource(contextTask);
          onHide();
        }}><Copy size={16} aria-hidden="true" /> {copySourceLabel(contextTask)}</button
      >
      {#if contextTask.error_message}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onCopyError(contextTask.error_message ?? '')}
          ><Bug size={16} aria-hidden="true" />Copy Error Message</button
        >
      {/if}
      <div class="context-divider"></div>
      <button
        role="menuitem"
        class="context-item danger"
        onclick={() => onShowDeleteConfirm(contextTask)}
        ><Trash2 size={16} aria-hidden="true" />Delete Task</button
      >
    </div>
  {/key}
{/if}

{#if batchContextMenu}
  {#key `${batchContextMenu.batchId}:${batchContextMenuPos.x}:${batchContextMenuPos.y}`}
    <div
      class="context-menu"
      role="menu"
      tabindex="-1"
      style="left:{batchContextMenuPos.x}px;top:{batchContextMenuPos.y}px;"
      use:portal
      use:anchorAtPointer={batchContextMenuPos}
      use:menuKeyboard
      onclick={(e) => e.stopPropagation()}
      oncontextmenu={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === 'Escape' && onHide()}
    >
      <div class="context-header">{truncate(batchContextMenu.batchName)}</div>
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
      {#if batchContextMenu.failedCount > 0}
        <button
          role="menuitem"
          class="context-item"
          onclick={() => onBatchAction('retry', batchContextMenu)}
          ><RefreshCw size={16} aria-hidden="true" />Retry Failed ({batchContextMenu.failedCount})</button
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
        ><Trash2 size={16} aria-hidden="true" />Delete ({batchContextMenu.totalItems})</button
      >
    </div>
  {/key}
{/if}

<style>
  .context-menu {
    position: fixed;
    background: var(--cui-glass-heavy);
    -webkit-backdrop-filter: blur(24px);
    backdrop-filter: blur(24px);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: 0.5rem;
    min-width: 220px;
    max-height: calc(100dvh - 20px);
    overflow: auto;
    box-shadow: var(--cui-shadow-glass);
    z-index: var(--cui-z-overlay);
    transform-origin: left top;
    /* Lucian #038 bloom from the cursor-origin corner */
    animation: ctx-bloom var(--cui-duration-slow) cubic-bezier(0.34, 1.45, 0.64, 1);
  }
  @keyframes ctx-bloom {
    0% {
      opacity: 0;
      transform: scale(0.85);
    }
    60% {
      opacity: 1;
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }
  .context-item {
    width: 100%;
    min-height: var(--cui-touch-min);
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border: none;
    background: transparent;
    color: var(--cui-text-primary);
    font-size: 0.8rem;
    font-weight: 500;
    cursor: pointer;
    border-radius: 8px;
    text-align: left;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .context-item:hover {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }
  .context-item:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .context-item :global(svg) {
    color: var(--cui-text-tertiary);
  }
  .context-item.danger:hover {
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
    color: var(--cui-danger);
  }
  .context-item.danger:hover :global(svg) {
    color: var(--cui-danger);
  }
  .context-divider {
    height: 1px;
    background: var(--cui-glass-border);
    margin: 0.5rem 0;
  }
  .context-header {
    padding: 0.75rem 1rem;
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    border-bottom: 1px solid var(--cui-glass-border);
    margin-bottom: 0.5rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @media (max-width: 767px) and (hover: none) and (pointer: coarse),
    (hover: none) and (pointer: coarse) and (max-height: 500px) {
    .context-menu {
      left: 50% !important;
      top: calc(50% - 36px) !important;
      transform: translate(-50%, -50%) !important;
      min-width: 260px;
      max-width: calc(100vw - 2rem);
      max-height: calc(100dvh - 92px);
    }
    .context-item {
      min-height: var(--cui-touch-min);
    }
  }
</style>
