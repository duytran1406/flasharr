<!-- Lucian UX/UI Prompt #038 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#038 -->
<script lang="ts" module>
  export type CuiTableCellTone = 'default' | 'primary' | 'danger' | 'warning';

  export interface CuiTableCellMenuItem {
    id: string;
    label: string;
    tone?: CuiTableCellTone;
    disabled?: boolean;
    separatorBefore?: boolean;
    onSelect: () => void;
  }

  let activeMenuCloser: (() => void) | null = null;
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    statusColor?: string | null;
    statusLabel?: string;
    tier?: 1 | 2 | 3;
    collapsible?: boolean;
    expanded?: boolean;
    showExpandButton?: boolean;
    expandLabel?: string;
    onToggle?: () => void;
    prefixCells?: Snippet;
    banner?: Snippet;
    lead?: Snippet;
    leadClass?: string;
    leadTitle?: string;
    cells?: Snippet;
    expandedContent?: Snippet;
    menuItems?: CuiTableCellMenuItem[];
    menuLabel?: string;
    onContextMenu?: (e: MouseEvent) => void;
    selected?: boolean;
    error?: boolean;
    highlighted?: boolean;
    interactive?: boolean;
    rowId?: string;
    ariaLabel?: string;
    id?: string;
    dataId?: string;
    dataDownloadId?: string;
    dataBatchId?: string;
    dataSortRowId?: string;
    onclick?: (e: MouseEvent) => void;
    ondblclick?: (e: MouseEvent) => void;
    onkeydown?: (e: KeyboardEvent) => void;
    class?: string;
  }

  let {
    statusColor = null,
    statusLabel,
    tier = 1,
    collapsible = false,
    expanded = false,
    showExpandButton = true,
    expandLabel,
    onToggle,
    prefixCells,
    banner,
    lead,
    leadClass = '',
    leadTitle,
    cells,
    expandedContent,
    menuItems,
    menuLabel,
    onContextMenu,
    selected = false,
    error = false,
    highlighted = false,
    interactive = false,
    rowId,
    ariaLabel,
    id,
    dataId,
    dataDownloadId,
    dataBatchId,
    dataSortRowId,
    onclick,
    ondblclick,
    onkeydown,
    class: className = '',
  }: Props = $props();

  let menuOpen = $state(false);
  let menuPos = $state<{ x: number; y: number }>({ x: 0, y: 0 });
  let menuEl = $state<HTMLDivElement | null>(null);
  let lastTriggerEl: HTMLElement | null = null;

  const hasBuiltInMenu = $derived(Boolean(menuItems && menuItems.length > 0));
  const isFocusable = $derived(
    interactive || collapsible || hasBuiltInMenu || Boolean(onContextMenu),
  );
  const effectiveStatusColor = $derived(
    statusColor && statusColor.trim() ? statusColor.trim() : 'transparent',
  );
  const rowStyle = $derived(
    statusColor && statusColor.trim() ? `--cui-cell-status: ${effectiveStatusColor};` : undefined,
  );

  function closeMenu(restoreFocus = false) {
    if (!menuOpen) return;
    menuOpen = false;
    if (activeMenuCloser === closeMenu) {
      activeMenuCloser = null;
    }
    if (restoreFocus && lastTriggerEl && lastTriggerEl.isConnected) {
      lastTriggerEl.focus({ preventScroll: true });
    }
  }

  function openBuiltInMenuAt(x: number, y: number, trigger: HTMLElement | null) {
    if (!hasBuiltInMenu) return;
    if (activeMenuCloser && activeMenuCloser !== closeMenu) {
      activeMenuCloser();
    }
    lastTriggerEl = trigger;
    menuPos = { x, y };
    menuOpen = true;
    activeMenuCloser = closeMenu;
  }

  function handleContextMenu(e: MouseEvent) {
    if (onContextMenu) {
      onContextMenu(e);
      return;
    }
    if (!hasBuiltInMenu) return;
    e.preventDefault();
    e.stopPropagation();
    openBuiltInMenuAt(e.clientX, e.clientY, e.currentTarget as HTMLElement);
  }

  function handleKeydown(e: KeyboardEvent) {
    onkeydown?.(e);
    if (e.defaultPrevented) return;
    if (e.target !== e.currentTarget) return;

    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      if (onContextMenu || hasBuiltInMenu) {
        e.preventDefault();
        const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
        const synthetic = new MouseEvent('contextmenu', {
          bubbles: true,
          cancelable: true,
          clientX: rect.left + 24,
          clientY: rect.top + 24,
        });
        if (onContextMenu) {
          onContextMenu(synthetic);
        } else {
          openBuiltInMenuAt(rect.left + 24, rect.top + 24, e.currentTarget as HTMLElement);
        }
      }
      return;
    }

    if (collapsible && onToggle && (e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault();
      onToggle();
    }
  }

  function handleRowClick(e: MouseEvent) {
    onclick?.(e);
  }

  function portal(node: HTMLElement) {
    if (typeof document === 'undefined') return;
    document.body.appendChild(node);
    return {
      destroy() {
        node.remove();
      },
    };
  }

  function clampPosition(node: HTMLElement, pos: { x: number; y: number }) {
    const place = (p: { x: number; y: number }) => {
      if (typeof window === 'undefined') return;
      const margin = 10;
      const rect = node.getBoundingClientRect();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      let left = Math.max(margin, p.x);
      if (p.x + rect.width > vw - margin) {
        const flipped = p.x - rect.width;
        left = flipped >= margin ? flipped : Math.max(margin, vw - rect.width - margin);
      }
      let top = Math.max(margin, p.y);
      if (p.y + rect.height > vh - margin) {
        const flipped = p.y - rect.height;
        top = flipped >= margin ? flipped : Math.max(margin, vh - rect.height - margin);
      }
      node.style.left = `${left}px`;
      node.style.top = `${top}px`;
    };
    requestAnimationFrame(() => place(pos));
    return {
      update(next: { x: number; y: number }) {
        requestAnimationFrame(() => place(next));
      },
    };
  }

  function getFocusableItems(container: HTMLElement): HTMLButtonElement[] {
    return Array.from(
      container.querySelectorAll<HTMLButtonElement>('button[role="menuitem"]:not(:disabled)'),
    );
  }

  function handleMenuKeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') {
      e.preventDefault();
      closeMenu(true);
      return;
    }
    if (e.key === 'Tab') {
      closeMenu(false);
      return;
    }
    if (!menuEl) return;
    const items = getFocusableItems(menuEl);
    if (items.length === 0) return;
    const current = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      items[(current + 1) % items.length].focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      items[(current - 1 + items.length) % items.length].focus();
    } else if (e.key === 'Home') {
      e.preventDefault();
      items[0].focus();
    } else if (e.key === 'End') {
      e.preventDefault();
      items[items.length - 1].focus();
    }
  }

  function focusFirstItem(node: HTMLElement) {
    requestAnimationFrame(() => {
      const items = getFocusableItems(node);
      if (items.length > 0) items[0].focus({ preventScroll: true });
      else node.focus({ preventScroll: true });
    });
  }

  function handleWindowPointerDown(e: MouseEvent) {
    if (!menuOpen) return;
    if (menuEl && menuEl.contains(e.target as Node)) return;
    closeMenu(false);
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    if (menuOpen && e.key === 'Escape') {
      closeMenu(true);
    }
  }

  function handleWindowScroll() {
    if (menuOpen) closeMenu(false);
  }

  $effect(() => {
    return () => {
      if (activeMenuCloser === closeMenu) {
        activeMenuCloser = null;
      }
    };
  });
</script>

<svelte:window
  onmousedown={handleWindowPointerDown}
  onscroll={handleWindowScroll}
  onresize={handleWindowScroll}
  onkeydown={handleWindowKeydown}
/>

<tr
  class="cui-table-cell {className}"
  class:is-collapsible={collapsible}
  class:is-expanded={collapsible && expanded}
  class:is-selected={selected}
  class:is-error={error}
  class:is-highlighted={highlighted}
  class:is-interactive={isFocusable}
  class:tier-2={tier === 2}
  class:tier-3={tier === 3}
  style={rowStyle}
  {id}
  data-row-id={rowId}
  data-id={dataId}
  data-download-id={dataDownloadId}
  data-batch-id={dataBatchId}
  data-sort-row-id={dataSortRowId}
  data-status-label={statusLabel}
  tabindex={isFocusable ? 0 : undefined}
  aria-label={ariaLabel}
  aria-expanded={collapsible ? expanded : undefined}
  onclick={handleRowClick}
  ondblclick={ondblclick}
  onkeydown={handleKeydown}
  oncontextmenu={handleContextMenu}
>
  {#if prefixCells}
    {@render prefixCells()}
  {/if}

  <td
    class="cui-tc-lead {leadClass}"
    class:is-tier-2={tier === 2}
    class:is-tier-3={tier === 3}
    title={leadTitle}
  >
    <div class="cui-tc-lead-inner">
      {#if collapsible && showExpandButton}
        <button
          type="button"
          class="cui-tc-expand"
          aria-expanded={expanded}
          aria-label={expandLabel ?? `${expanded ? 'Collapse' : 'Expand'} row`}
          onclick={(e) => {
            e.stopPropagation();
            onToggle?.();
          }}
        >
          <svg
            class="cui-tc-expand-svg"
            viewBox="0 0 24 24"
            width="13"
            height="13"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <path d="m9 18 6-6-6-6" />
          </svg>
        </button>
      {/if}

      {#if banner}
        <span class="cui-tc-banner" aria-hidden="true">
          {@render banner()}
        </span>
      {/if}

      {#if lead}
        <div class="cui-tc-content">
          {@render lead()}
        </div>
      {/if}
    </div>
  </td>

  {#if cells}
    {@render cells()}
  {/if}
</tr>

{#if collapsible && expanded && expandedContent}
  {@render expandedContent()}
{/if}

{#if menuOpen && hasBuiltInMenu && menuItems}
  <div
    bind:this={menuEl}
    class="cui-tc-menu cui-menu"
    role="menu"
    tabindex="-1"
    aria-label={menuLabel ?? 'Row actions'}
    style="left:{menuPos.x}px;top:{menuPos.y}px;"
    use:portal
    use:clampPosition={menuPos}
    use:focusFirstItem
    onclick={(e) => e.stopPropagation()}
    onmousedown={(e) => e.stopPropagation()}
    oncontextmenu={(e) => {
      e.preventDefault();
      e.stopPropagation();
    }}
    onkeydown={handleMenuKeydown}
  >
    {#if menuLabel}
      <div class="cui-tc-menu-header">{menuLabel}</div>
    {/if}
    {#each menuItems as item (item.id)}
      {#if item.separatorBefore}
        <div class="cui-tc-menu-sep" role="separator"></div>
      {/if}
      <button
        type="button"
        role="menuitem"
        class="cui-tc-menu-item"
        class:is-primary={item.tone === 'primary'}
        class:is-danger={item.tone === 'danger'}
        class:is-warning={item.tone === 'warning'}
        disabled={item.disabled}
        onclick={() => {
          if (item.disabled) return;
          closeMenu(false);
          item.onSelect();
        }}
      >
        <span>{item.label}</span>
      </button>
    {/each}
  </div>
{/if}

<style>
  .cui-table-cell {
    --cui-cell-status: transparent;
    position: relative;
    height: var(--cui-table-row-h, 64px);
    background: var(--cui-table-row-bg, color-mix(in srgb, var(--cui-surface-2) 76%, var(--cui-surface-3) 14%));
    transition: background-color var(--cui-duration-fast, 140ms) var(--cui-ease-out, ease-out);
  }

  .cui-table-cell.is-interactive {
    cursor: pointer;
  }

  .cui-table-cell:hover {
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-3) 76%);
  }

  .cui-table-cell.is-collapsible {
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-3) 84%);
  }

  .cui-table-cell.is-collapsible:hover {
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-3) 86%);
  }

  .cui-table-cell.is-expanded {
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-3) 86%);
  }

  .cui-table-cell.tier-2 {
    background: color-mix(in srgb, var(--cui-surface-2) 90%, var(--cui-surface-3) 10%);
  }

  .cui-table-cell.tier-3 {
    background: color-mix(in srgb, var(--cui-surface-1) 92%, var(--cui-surface-2) 8%);
  }

  .cui-table-cell.is-selected {
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2) 84%);
  }

  .cui-table-cell.is-error {
    background: color-mix(in srgb, var(--cui-danger) 8%, var(--cui-surface-2) 86%);
  }

  .cui-table-cell.is-highlighted {
    background: color-mix(in srgb, var(--cui-success) 10%, var(--cui-surface-2) 86%);
  }

  .cui-table-cell:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }

  .cui-table-cell :global(> td:first-child) {
    box-shadow: inset 3px 0 0 var(--cui-cell-status, transparent);
  }

  .cui-tc-lead-inner {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    min-width: 0;
  }

  .cui-tc-lead.is-tier-2 .cui-tc-lead-inner {
    padding-inline-start: 1.5rem;
  }

  .cui-tc-lead.is-tier-3 .cui-tc-lead-inner {
    padding-inline-start: 2.75rem;
  }

  .cui-tc-expand {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 24px;
    margin-inline-end: -2px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    transition: color var(--cui-duration-fast, 140ms) var(--cui-ease-out, ease-out);
  }

  .cui-tc-expand-svg {
    transition: transform var(--cui-duration-fast, 140ms) var(--cui-ease-out, ease-out);
  }

  .cui-tc-expand:hover,
  .cui-table-cell.is-expanded .cui-tc-expand {
    color: var(--cui-primary);
  }

  .cui-table-cell.is-expanded .cui-tc-expand-svg {
    transform: rotate(90deg);
  }

  .cui-tc-expand:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 1px;
  }

  .cui-tc-banner {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .cui-tc-content {
    flex: 1 1 auto;
    min-width: 0;
  }

  /* Portalled Lucian #038 Context Menu */
  :global(.cui-tc-menu) {
    position: fixed;
    z-index: 9500;
    min-width: 196px;
    max-width: 280px;
    padding: 5px;
    background: color-mix(in srgb, var(--cui-surface-3) 96%, var(--cui-surface-0));
    border: 1px solid color-mix(in srgb, var(--cui-line) 95%, transparent);
    box-shadow: 0 18px 40px color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
    clip-path: var(--cui-chamfer-sm);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    outline: none;
  }

  :global(.cui-tc-menu-header) {
    padding: 6px 10px 7px;
    margin-bottom: 3px;
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 70%, transparent);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  :global(.cui-tc-menu-sep) {
    height: 1px;
    margin: 4px 6px;
    background: color-mix(in srgb, var(--cui-line) 70%, transparent);
  }

  :global(.cui-tc-menu-item) {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-sans);
    font-size: 0.8rem;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    clip-path: var(--cui-chamfer-xs);
    transition:
      background-color var(--cui-duration-fast, 140ms) var(--cui-ease-out, ease-out),
      color var(--cui-duration-fast, 140ms) var(--cui-ease-out, ease-out);
  }

  :global(.cui-tc-menu-item:hover:not(:disabled)),
  :global(.cui-tc-menu-item:focus-visible:not(:disabled)) {
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
    outline: none;
  }

  :global(.cui-tc-menu-item.is-primary) {
    color: var(--cui-primary);
  }

  :global(.cui-tc-menu-item.is-warning) {
    color: var(--cui-warning);
  }

  :global(.cui-tc-menu-item.is-danger) {
    color: var(--cui-danger);
  }

  :global(.cui-tc-menu-item.is-danger:hover:not(:disabled)),
  :global(.cui-tc-menu-item.is-danger:focus-visible:not(:disabled)) {
    background: color-mix(in srgb, var(--cui-danger) 16%, transparent);
    color: var(--cui-danger);
  }

  :global(.cui-tc-menu-item:disabled) {
    opacity: 0.42;
    cursor: not-allowed;
  }

  @media (prefers-reduced-motion: reduce) {
    .cui-table-cell,
    .cui-tc-expand,
    .cui-tc-expand-svg,
    :global(.cui-tc-menu-item) {
      transition-duration: 0.001ms !important;
    }
  }
</style>
