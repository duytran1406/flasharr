<!-- Lucian UX/UI Prompts #027, #076 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/ -->
<script lang="ts">
  import {
    Columns3,
    Pause,
    Play,
    Plus,
    RefreshCw,
    Search,
    Square,
    SquareCheck,
    Trash2,
    Wifi,
    X,
  } from 'lucide-svelte';
  import { Button } from '@media-set/core-ui';
  import { onDestroy, tick } from 'svelte';

  interface Props {
    loading?: boolean;
    readOnly?: boolean;
    connectionText: string;
    connected: boolean;
    onReconnect?: () => void;
    onResumeAll?: () => void;
    onPauseAll?: () => void;
    onRefresh?: () => void;
    onAddDownload?: () => void;
    selectedCount?: number;
    onBulkResume?: () => void;
    onBulkPause?: () => void;
    onBulkRetry?: () => void;
    onBulkDelete?: () => void;
    onClearSelection?: () => void;
    visibleColumns: Set<string>;
    onToggleColumn: (column: string) => void;
    searchQuery?: string;
  }

  let {
    loading = false,
    readOnly = false,
    connectionText,
    connected,
    onReconnect,
    onResumeAll,
    onPauseAll,
    onRefresh,
    onAddDownload,
    selectedCount = 0,
    onBulkResume,
    onBulkPause,
    onBulkRetry,
    onBulkDelete,
    onClearSelection,
    visibleColumns,
    onToggleColumn,
    searchQuery = $bindable(),
  }: Props = $props();

  const COLUMNS = [
    'Filename',
    'Source',
    'Status',
    'Size',
    'Progress',
    'Speed',
    'ETA',
    'Date added',
  ];

  const tipId = $props.id();
  let tooltip: HTMLDivElement;
  let current = $state<HTMLButtonElement>();
  let glide = $state(false);
  let timer: ReturnType<typeof setTimeout>;
  let warmUntil = 0;

  let searchOpen = $state(false);
  let toolbarRootEl = $state<HTMLDivElement | null>(null);
  let searchTriggerEl = $state<HTMLButtonElement | null>(null);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let searchFocusTimer: ReturnType<typeof setTimeout> | null = null;

  const hasSearchQuery = $derived(Boolean((searchQuery ?? '').trim()));

  function hideTip() {
    clearTimeout(timer);
    if (!current) return;
    current.removeAttribute('aria-describedby');
    current = undefined;
    warmUntil = performance.now() + 300;
    glide = false;
  }

  function openSearch() {
    hideTip();
    columnsOpen = false;
    searchOpen = true;
    if (searchFocusTimer) clearTimeout(searchFocusTimer);
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    searchFocusTimer = setTimeout(
      () => {
        searchFocusTimer = null;
        searchInputEl?.focus({ preventScroll: true });
      },
      reduced ? 0 : 180,
    );
  }

  function closeSearch(refocusTrigger: boolean, clearQuery = false) {
    if (clearQuery) searchQuery = '';
    if (!searchOpen) return;
    searchOpen = false;
    if (searchFocusTimer) {
      clearTimeout(searchFocusTimer);
      searchFocusTimer = null;
    }
    if (refocusTrigger) {
      searchTriggerEl?.focus({ preventScroll: true });
    }
  }

  function handleSearchKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      if ((searchQuery ?? '').trim()) {
        searchQuery = '';
      } else {
        closeSearch(true);
      }
    }
  }

  onDestroy(() => {
    clearTimeout(timer);
    if (searchFocusTimer) clearTimeout(searchFocusTimer);
  });

  function hint(node: HTMLElement) {
    const button =
      node instanceof HTMLButtonElement ? node : node.querySelector<HTMLButtonElement>('button');
    if (!button) return {};

    function show() {
      clearTimeout(timer);
      if (columnsOpen || searchOpen || !button!.isConnected) return;
      const root = tooltip.parentElement!.getBoundingClientRect();
      const rect = button!.getBoundingClientRect();
      const center = rect.left - root.left + rect.width / 2;
      tooltip.firstElementChild!.textContent =
        node.dataset.hint || button!.dataset.hint || button!.ariaLabel;
      const x = Math.max(
        8,
        Math.min(root.width - tooltip.offsetWidth - 8, center - tooltip.offsetWidth / 2),
      );
      tooltip.style.setProperty('--x', `${x}px`);
      tooltip.style.setProperty('--y', `${rect.bottom - root.top + 8}px`);
      tooltip.style.setProperty('--ax', `${center - x}px`);
      glide = !!current;
      current?.removeAttribute('aria-describedby');
      current = button!;
      button!.setAttribute('aria-describedby', tipId);
    }
    function enter(event: PointerEvent) {
      if (event.pointerType !== 'mouse') return;
      clearTimeout(timer);
      if (current || performance.now() < warmUntil) show();
      else timer = setTimeout(show, 450);
    }
    function leave() {
      clearTimeout(timer);
      timer = setTimeout(hideTip, 80);
    }
    function focus() {
      if (button!.matches(':focus-visible')) show();
    }
    button.addEventListener('pointerenter', enter);
    button.addEventListener('pointerleave', leave);
    button.addEventListener('focus', focus);
    button.addEventListener('blur', leave);
    button.addEventListener('click', hideTip);
    return {
      destroy() {
        button.removeEventListener('pointerenter', enter);
        button.removeEventListener('pointerleave', leave);
        button.removeEventListener('focus', focus);
        button.removeEventListener('blur', leave);
        button.removeEventListener('click', hideTip);
        if (current === button) hideTip();
      },
    };
  }

  let columnsOpen = $state(false);
  let columnsWrap = $state<HTMLDivElement | undefined>(undefined);
  let columnsMenu = $state<HTMLDivElement | undefined>(undefined);

  function getColumnsButton(): HTMLButtonElement | null {
    return columnsWrap?.querySelector<HTMLButtonElement>('button[aria-haspopup="menu"]') ?? null;
  }

  async function toggleColumnsMenu() {
    columnsOpen = !columnsOpen;
    if (columnsOpen) {
      await tick();
      columnsMenu?.querySelector<HTMLElement>('[role=menuitemcheckbox]:not(:disabled)')?.focus();
    }
  }

  function toggleColumn(column: string) {
    if (column !== 'Filename') onToggleColumn(column);
  }

  function closeColumnsMenu() {
    columnsOpen = false;
    tick().then(() => getColumnsButton()?.focus());
  }

  function handleMenuKeydown(e: KeyboardEvent) {
    const items = [
      ...(columnsMenu?.querySelectorAll<HTMLElement>('[role=menuitemcheckbox]:not(:disabled)') ||
        []),
    ];
    const index = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'Escape') {
      e.preventDefault();
      closeColumnsMenu();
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
  }
</script>

<svelte:window
  onclick={(e) => {
    const target = e.target as HTMLElement;
    if (columnsOpen && !target.closest('.columns-wrap')) columnsOpen = false;
    if (searchOpen && toolbarRootEl && !toolbarRootEl.contains(target)) {
      closeSearch(false);
    }
  }}
  onresize={hideTip}
  onkeydown={(e) => {
    if (e.key === 'Escape') hideTip();
    if (columnsOpen && e.key === 'Escape') {
      e.preventDefault();
      closeColumnsMenu();
    }
  }}
/>

<div
  class="toolbar u076 ux u027"
  class:is-open={searchOpen}
  class:has-query={hasSearchQuery}
  bind:this={toolbarRootEl}
>
  <div
    class="u076-tip"
    class:on={!!current}
    class:glide
    id={tipId}
    role="tooltip"
    aria-hidden={!current}
    bind:this={tooltip}
  >
    <span class="u076-box"></span><i class="u076-arr"></i>
  </div>

  <div class="u027-bar dl-bar">
    <div class="u027-nav dl-nav" inert={searchOpen ? true : undefined}>
      <div class="actions" role="group" aria-label="Download controls">
        {#if !readOnly && onAddDownload}
          <span class="toolbar-btn-slot" use:hint data-hint="Add download (Ctrl+N)">
            <Button
              variant="primary"
              size="md"
              iconOnly
              accent="var(--cui-primary)"
              onclick={onAddDownload}
              aria-label="Add download"
            >
              <Plus size={18} aria-hidden="true" />
            </Button>
          </span>
        {/if}
        {#if !connected}
          <span class="toolbar-btn-slot" use:hint data-hint={`Reconnect · ${connectionText}`}>
            <Button
              variant="primary"
              size="md"
              iconOnly
              accent="var(--cui-danger)"
              onclick={onReconnect}
              aria-label="Reconnect live updates"
            >
              <Wifi size={18} aria-hidden="true" />
            </Button>
          </span>
        {/if}
        {#if !readOnly}
          <span class="toolbar-btn-slot" use:hint data-hint="Resume all">
            <Button
              variant="primary"
              size="md"
              iconOnly
              accent="var(--cui-secondary)"
              onclick={onResumeAll}
              aria-label="Resume all"
            >
              <Play size={18} aria-hidden="true" />
            </Button>
          </span>
          <span class="toolbar-btn-slot" use:hint data-hint="Pause all">
            <Button
              variant="primary"
              size="md"
              iconOnly
              accent="var(--cui-warning)"
              onclick={onPauseAll}
              aria-label="Pause all"
            >
              <Pause size={18} aria-hidden="true" />
            </Button>
          </span>
        {/if}
        <span class="toolbar-btn-slot" use:hint data-hint="Refresh downloads">
          <Button
            variant="primary"
            size="md"
            iconOnly
            accent="var(--cui-info)"
            {loading}
            disabled={loading}
            onclick={onRefresh}
            aria-label="Refresh downloads"
          >
            <RefreshCw size={18} aria-hidden="true" />
          </Button>
        </span>
        <div class="columns-wrap" bind:this={columnsWrap}>
          <span class="toolbar-btn-slot" use:hint data-hint="Download columns">
            <Button
              variant="primary"
              size="md"
              iconOnly
              accent="var(--cui-accent)"
              aria-label="Download columns"
              aria-haspopup="menu"
              aria-expanded={columnsOpen}
              onclick={(e) => {
                e.stopPropagation();
                toggleColumnsMenu();
              }}
            >
              <Columns3 size={18} aria-hidden="true" />
            </Button>
          </span>
          {#if columnsOpen}
            <div
              class="columns-menu"
              role="menu"
              aria-label="Download columns"
              tabindex="-1"
              bind:this={columnsMenu}
              onfocusout={(e) => {
                if (
                  !e.currentTarget.contains(e.relatedTarget as Node | null) &&
                  e.relatedTarget !== getColumnsButton()
                )
                  columnsOpen = false;
              }}
              onkeydown={handleMenuKeydown}
              onclick={(e) => e.stopPropagation()}
            >
              {#each COLUMNS as column (column)}
                <button
                  type="button"
                  tabindex="-1"
                  role="menuitemcheckbox"
                  aria-checked={visibleColumns.has(column)}
                  disabled={column === 'Filename'}
                  onclick={() => toggleColumn(column)}
                >
                  {#if visibleColumns.has(column)}<SquareCheck
                      size={16}
                      aria-hidden="true"
                    />{:else}<Square size={16} aria-hidden="true" />{/if}
                  <span>{column}</span>
                </button>
              {/each}
            </div>
          {/if}
        </div>
      </div>
    </div>

    <div class="u027-field">
      <button
        bind:this={searchTriggerEl}
        class="u027-go"
        type="button"
        use:hint
        data-hint={hasSearchQuery ? `Filter active: ${searchQuery?.trim()}` : 'Search downloads'}
        aria-label="Search downloads"
        aria-expanded={searchOpen}
        onclick={() => (searchOpen ? searchInputEl?.focus() : openSearch())}
      >
        <Search size={18} aria-hidden="true" />
        {#if hasSearchQuery && !searchOpen}
          <span class="u027-dot" aria-hidden="true"></span>
        {/if}
      </button>
      <input
        bind:this={searchInputEl}
        bind:value={searchQuery}
        class="u027-in"
        type="search"
        placeholder="Search downloads…"
        aria-label="Search downloads input"
        tabindex={searchOpen ? 0 : -1}
        autocomplete="off"
        onkeydown={handleSearchKeydown}
      />
      <button
        class="u027-x"
        type="button"
        aria-label={hasSearchQuery ? 'Clear search and close' : 'Close search'}
        tabindex={searchOpen ? 0 : -1}
        onclick={() => closeSearch(true, true)}
      >
        <X size={16} aria-hidden="true" />
      </button>
    </div>
  </div>

  {#if !readOnly && selectedCount > 0}
    <div class="bulk-bar" role="group" aria-label={`${selectedCount} selected downloads`}>
      <span class="bulk-count">{selectedCount} selected</span>
      <button
        type="button"
        class="cui-button"
        use:hint
        aria-label="Resume selected"
        onclick={onBulkResume}><Play size={16} aria-hidden="true" /><span>Resume</span></button
      >
      <button
        type="button"
        class="cui-button"
        use:hint
        aria-label="Pause selected"
        onclick={onBulkPause}><Pause size={16} aria-hidden="true" /><span>Pause</span></button
      >
      <button
        type="button"
        class="cui-button"
        use:hint
        aria-label="Retry selected"
        onclick={onBulkRetry}><RefreshCw size={16} aria-hidden="true" /><span>Retry</span></button
      >
      <button
        type="button"
        class="cui-button bulk-delete"
        data-variant="danger"
        use:hint
        aria-label="Delete selected"
        onclick={onBulkDelete}><Trash2 size={16} aria-hidden="true" /><span>Delete</span></button
      >
      <button
        type="button"
        class="cui-icon-button"
        use:hint
        aria-label="Clear selection"
        onclick={onClearSelection}><X size={18} aria-hidden="true" /></button
      >
    </div>
  {/if}
</div>

<style>
  .u076 {
    position: relative;
  }
  .u076-tip {
    position: absolute;
    inset: 0 auto auto 0;
    z-index: var(--cui-z-dropdown);
    pointer-events: none;
    opacity: 0;
    transform: translate(var(--x, 0px), var(--y, 0px)) scale(0.92);
    transition:
      opacity 0.16s,
      transform 0.16s;
  }
  .u076-tip.on {
    opacity: 1;
    transform: translate(var(--x), var(--y));
  }
  .u076-tip.glide {
    transition:
      opacity 0.16s,
      transform 0.32s var(--ux-spring);
  }
  .u076-box {
    display: flex;
    align-items: center;
    height: 34px;
    padding: 0 11px;
    border: 1px solid var(--cui-line-strong);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-3);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    white-space: nowrap;
    box-shadow: var(--cui-shadow-overlay);
  }
  .u076-arr {
    position: absolute;
    width: 10px;
    height: 10px;
    top: -5px;
    left: var(--ax, 20px);
    margin-left: -5px;
    background: var(--cui-surface-3);
    border-left: 1px solid var(--cui-line-strong);
    border-top: 1px solid var(--cui-line-strong);
    transform: rotate(45deg);
    border-radius: 2px;
    transition: left 0.32s var(--cui-ease-spring);
  }

  /* Lifted toolbar matching Obsidian surface hierarchy */
  .toolbar {
    min-height: 64px;
    padding: 10px 20px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 10px;
    background: color-mix(in srgb, var(--cui-surface-3) 82%, var(--cui-primary) 3%);
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line-strong) 78%, transparent);
  }
  .u027-bar.dl-bar {
    position: relative;
    width: 100%;
    min-height: 44px;
    display: flex;
    align-items: center;
  }
  .u027-nav.dl-nav {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding-inline-end: 48px;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.5s var(--ux-ease);
  }
  .u027.is-open .u027-nav.dl-nav {
    opacity: 0;
    transform: translateX(-24px);
    pointer-events: none;
  }
  .u027-field {
    position: absolute;
    right: 0;
    top: 50%;
    transform: translateY(-50%);
    height: 40px;
    width: 40px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background: color-mix(in srgb, var(--cui-surface-1) 88%, var(--cui-surface-3) 12%);
    border: 1px solid color-mix(in srgb, var(--cui-input-border) 82%, transparent);
    overflow: hidden;
    transition:
      width 0.6s var(--ux-spring),
      background-color 0.3s,
      border-color 0.3s,
      box-shadow 0.3s;
  }
  .u027.has-query:not(.is-open) .u027-field {
    border-color: var(--cui-primary);
  }
  .u027.is-open .u027-field {
    width: 100%;
    background: var(--cui-surface-1);
    border-color: var(--cui-primary);
    box-shadow:
      inset 0 0 0 1px var(--cui-primary),
      var(--cui-glow-primary);
  }
  .u027-go {
    position: relative;
    width: 38px;
    height: 38px;
    border: 0;
    padding: 0;
    background: none;
    color: var(--cui-text-secondary);
    display: grid;
    place-items: center;
    cursor: pointer;
    z-index: 1;
    transition: color 0.18s var(--ux-ease);
  }
  .u027.has-query:not(.is-open) .u027-go,
  .u027-go:hover {
    color: var(--cui-primary);
  }
  .u027-go:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .u027-dot {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-primary);
  }
  .u027-in {
    position: absolute;
    left: 40px;
    right: 40px;
    top: 0;
    height: 38px;
    border: 0;
    outline: 0;
    background: none;
    padding: 0 4px;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    opacity: 0;
    transition: opacity 0.3s var(--ux-ease) 0.15s;
  }
  .u027-in::-webkit-search-cancel-button {
    display: none;
  }
  .u027-in::placeholder {
    color: var(--cui-text-tertiary);
  }
  .u027.is-open .u027-in {
    opacity: 1;
  }
  .u027-x {
    position: absolute;
    right: 3px;
    top: 3px;
    width: 32px;
    height: 32px;
    border: 0;
    padding: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    display: grid;
    place-items: center;
    cursor: pointer;
    opacity: 0;
    transform: scale(0.6) rotate(-90deg);
    transition:
      opacity 0.25s,
      color 0.18s var(--ux-ease),
      background-color 0.18s var(--ux-ease),
      transform 0.5s var(--ux-spring);
  }
  .u027.is-open .u027-x {
    opacity: 1;
    transform: none;
  }
  .u027-x:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-3, var(--cui-surface-2));
  }
  .u027-x:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .toolbar-btn-slot {
    display: contents;
  }
  .columns-wrap {
    position: relative;
  }
  .columns-menu {
    position: absolute;
    z-index: 1000;
    right: 0;
    top: calc(100% + 8px);
    width: 196px;
    padding: 6px;
    background: color-mix(in srgb, var(--cui-surface-2) 97%, transparent);
    border: 1px solid var(--cui-line-strong);
    border-radius: var(--cui-radius-md);
    backdrop-filter: blur(16px);
    box-shadow: var(--cui-shadow-overlay);
  }
  .columns-menu button {
    width: 100%;
    min-height: 36px;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 10px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-primary);
    font: inherit;
    font-size: var(--cui-text-sm);
    cursor: pointer;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .columns-menu button:hover:not(:disabled) {
    background: var(--cui-surface-active);
  }
  .columns-menu button:focus-visible {
    background: var(--cui-surface-active);
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }
  .columns-menu button:disabled {
    opacity: 0.65;
    cursor: not-allowed;
  }
  .columns-menu button :global(svg) {
    color: var(--cui-primary);
    flex: none;
  }
  .bulk-bar {
    flex: 1 0 100%;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding-top: 10px;
    border-top: 1px solid color-mix(in srgb, var(--cui-line) 65%, transparent);
  }
  .bulk-count {
    color: var(--cui-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    margin-inline-end: var(--cui-space-xs);
  }
  .bulk-delete {
    color: var(--cui-danger);
  }
  @media (pointer: coarse) {
    .columns-menu button {
      min-height: var(--cui-touch-min);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .u076-tip,
    .u076-tip.glide,
    .u076-arr,
    .u027-nav.dl-nav,
    .u027-field,
    .u027-in,
    .u027-x,
    .columns-menu button {
      transition: none;
    }
  }
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .toolbar {
      min-height: 0;
      padding: var(--cui-space-sm);
    }
    .u027-field {
      width: 100%;
    }
    .u027-in {
      opacity: 1;
    }
    .u027.has-query .u027-x {
      opacity: 1;
      transform: none;
    }
    .actions,
    .bulk-bar {
      display: none;
    }
  }
</style>
