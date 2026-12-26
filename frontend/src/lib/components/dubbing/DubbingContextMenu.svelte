<!-- Lucian UX/UI Prompt #038 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#038 -->
<script lang="ts">
  import {
    AudioLines,
    Ban,
    Captions,
    Check,
    Copy,
    Eye,
    FolderOpen,
    Pause,
    Play,
    RotateCcw,
    TextSearch,
    Trash2,
  } from 'lucide-svelte';
  import { tick } from 'svelte';
  import {
    computeContextMenuPlacement,
    type ContextMenuPosition,
  } from '$lib/components/downloads/downloadsHelpers';

  export type ContextMenuIcon =
    | 'dub'
    | 'subtitles'
    | 'search'
    | 'files'
    | 'pause'
    | 'resume'
    | 'inspect'
    | 'approve'
    | 'retry'
    | 'cancel'
    | 'delete'
    | 'copy';

  export interface ContextMenuItem {
    id: string;
    label: string;
    meta?: string;
    icon?: ContextMenuIcon;
    disabled?: boolean;
    accent?: boolean;
    danger?: boolean;
    separatorBefore?: boolean;
    onSelect: () => void;
  }

  interface Props {
    open: boolean;
    x: number;
    y: number;
    header?: string;
    items: ContextMenuItem[];
    onClose: () => void;
  }

  let { open, x, y, header = '', items, onClose }: Props = $props();

  const pos = $derived<ContextMenuPosition>({ x, y });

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
    tick().then(() =>
      node.querySelector<HTMLElement>('[role="menuitem"]:not([disabled])')?.focus(),
    );
    const onKeydown = (e: KeyboardEvent) => {
      const buttons = [...node.querySelectorAll<HTMLElement>('[role="menuitem"]:not([disabled])')];
      const index = buttons.indexOf(document.activeElement as HTMLElement);
      if (e.key === 'Escape' || e.key === 'Tab') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
        if (previous instanceof HTMLElement) previous.focus();
      } else if (e.key === 'ArrowDown' && buttons.length > 0) {
        e.preventDefault();
        buttons[(index + 1) % buttons.length]?.focus();
      } else if (e.key === 'ArrowUp' && buttons.length > 0) {
        e.preventDefault();
        buttons[(index - 1 + buttons.length) % buttons.length]?.focus();
      } else if (e.key === 'Home' && buttons.length > 0) {
        e.preventDefault();
        buttons[0]?.focus();
      } else if (e.key === 'End' && buttons.length > 0) {
        e.preventDefault();
        buttons.at(-1)?.focus();
      }
    };
    node.addEventListener('keydown', onKeydown);
    return {
      destroy() {
        node.removeEventListener('keydown', onKeydown);
      },
    };
  }

  function anchorAtPointer(node: HTMLElement, initialPos: ContextMenuPosition) {
    let current = initialPos;
    const apply = () => {
      const placed = computeContextMenuPlacement(
        current,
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
        current = nextPos;
        apply();
      },
      destroy() {
        cancelAnimationFrame(rafId);
        window.removeEventListener('resize', apply);
      },
    };
  }

  function handleWindowPointerDown(e: PointerEvent) {
    if (!open) return;
    if ((e.target as Element | null)?.closest('.context-menu')) return;
    onClose();
  }

  function handleWindowScroll() {
    if (open) onClose();
  }

  function truncate(text: string): string {
    return text.length > 40 ? `${text.substring(0, 40)}...` : text;
  }
</script>

<svelte:window onpointerdown={handleWindowPointerDown} onscroll={handleWindowScroll} />

{#if open}
  {#key `${header}:${x}:${y}`}
    <div
      class="context-menu cui-menu"
      role="menu"
      tabindex="-1"
      aria-label={header || 'Context menu'}
      style="left:{x}px;top:{y}px;"
      use:portal
      use:anchorAtPointer={pos}
      use:menuKeyboard
      onclick={(e) => e.stopPropagation()}
      oncontextmenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
      onkeydown={(e) => e.stopPropagation()}
    >
      {#if header}
        <div class="context-header">{truncate(header)}</div>
      {/if}
      {#each items as item (item.id)}
        {#if item.separatorBefore}
          <div class="context-divider" role="separator"></div>
        {/if}
        <button
          type="button"
          role="menuitem"
          class="context-item"
          class:accent={item.accent && !item.disabled}
          class:danger={item.danger}
          disabled={item.disabled}
          onclick={() => {
            if (item.disabled) return;
            onClose();
            item.onSelect();
          }}
        >
          {#if item.icon === 'dub'}
            <AudioLines size={16} aria-hidden="true" />
          {:else if item.icon === 'subtitles'}
            <Captions size={16} aria-hidden="true" />
          {:else if item.icon === 'search'}
            <TextSearch size={16} aria-hidden="true" />
          {:else if item.icon === 'files'}
            <FolderOpen size={16} aria-hidden="true" />
          {:else if item.icon === 'pause'}
            <Pause size={15} aria-hidden="true" />
          {:else if item.icon === 'resume'}
            <Play size={15} aria-hidden="true" />
          {:else if item.icon === 'inspect'}
            <Eye size={15} aria-hidden="true" />
          {:else if item.icon === 'approve'}
            <Check size={15} aria-hidden="true" />
          {:else if item.icon === 'retry'}
            <RotateCcw size={15} aria-hidden="true" />
          {:else if item.icon === 'cancel'}
            <Ban size={15} aria-hidden="true" />
          {:else if item.icon === 'delete'}
            <Trash2 size={15} aria-hidden="true" />
          {:else if item.icon === 'copy'}
            <Copy size={15} aria-hidden="true" />
          {/if}
          <span class="context-item-copy">
            <span class="context-item-label">{item.label}</span>
            {#if item.meta}
              <span class="context-item-meta">{item.meta}</span>
            {/if}
          </span>
        </button>
      {/each}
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
  .context-item.accent {
    color: var(--cui-primary);
  }
  .context-item.danger {
    color: var(--cui-danger);
  }
  .context-item :global(svg) {
    flex: none;
  }
  .context-item-copy {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
    line-height: 1.3;
  }
  .context-item-label {
    overflow-wrap: anywhere;
  }
  .context-item-meta {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    overflow-wrap: anywhere;
  }
  @media (hover: hover) {
    .context-item.danger:hover:not(:disabled) {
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
