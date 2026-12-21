<script lang="ts">
  import {
    Columns3,
    Pause,
    Play,
    RefreshCw,
    Search,
    Square,
    SquareCheck,
    Trash2,
    Wifi,
    X,
  } from 'lucide-svelte';
  import { tick } from 'svelte';

  interface Props {
    connectionText: string;
    connected: boolean;
    onReconnect?: () => void;
    onResumeAll?: () => void;
    onPauseAll?: () => void;
    onRefresh?: () => void;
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
    connectionText,
    connected,
    onReconnect,
    onResumeAll,
    onPauseAll,
    onRefresh,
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

  let columnsOpen = $state(false);
  let columnsButton = $state<HTMLButtonElement | undefined>(undefined);
  let columnsMenu = $state<HTMLDivElement | undefined>(undefined);

  async function toggleColumnsMenu() {
    columnsOpen = !columnsOpen;
    if (columnsOpen) {
      await tick();
      columnsMenu?.querySelector<HTMLElement>('[role=menuitemcheckbox]:not(:disabled)')?.focus();
    }
  }

  function toggleColumn(column: string) {
    // Filename is always visible
    if (column !== 'Filename') onToggleColumn(column);
  }

  function closeColumnsMenu() {
    columnsOpen = false;
    tick().then(() => columnsButton?.focus());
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
    if (columnsOpen && !(e.target as HTMLElement).closest('.columns-wrap')) columnsOpen = false;
  }}
  onkeydown={(e) => {
    if (columnsOpen && e.key === 'Escape') {
      e.preventDefault();
      closeColumnsMenu();
    }
  }}
/>

<div class="toolbar">
  <label class="search"
    ><Search size={20} aria-hidden="true" /><input
      type="search"
      placeholder="Search downloads…"
      aria-label="Search downloads"
      bind:value={searchQuery}
    /></label
  >
  <div class="actions" aria-label="Download controls">
    {#if selectedCount > 0}
      <div class="bulk-bar" role="toolbar" aria-label={`${selectedCount} selected downloads`}>
        <span class="bulk-count">{selectedCount} selected</span>
        <button
          type="button"
          class="bulk-btn bulk-resume"
          title="Resume selected"
          aria-label="Resume selected"
          onclick={onBulkResume}
          ><Play size={16} aria-hidden="true" /><span class="bulk-txt">Resume</span></button
        >
        <button
          type="button"
          class="bulk-btn bulk-pause"
          title="Pause selected"
          aria-label="Pause selected"
          onclick={onBulkPause}
          ><Pause size={16} aria-hidden="true" /><span class="bulk-txt">Pause</span></button
        >
        <button
          type="button"
          class="bulk-btn bulk-retry"
          title="Retry selected"
          aria-label="Retry selected"
          onclick={onBulkRetry}
          ><RefreshCw size={16} aria-hidden="true" /><span class="bulk-txt">Retry</span></button
        >
        <button
          type="button"
          class="bulk-btn bulk-delete"
          title="Delete selected"
          aria-label="Delete selected"
          onclick={onBulkDelete}
          ><Trash2 size={16} aria-hidden="true" /><span class="bulk-txt">Delete</span></button
        >
        <button
          type="button"
          class="bulk-clear"
          title="Clear selection"
          aria-label="Clear selection"
          onclick={onClearSelection}><X size={18} aria-hidden="true" /></button
        >
      </div>
    {/if}
    {#if !connected}
      <button
        aria-label="Reconnect live updates"
        title={`Reconnect · ${connectionText}`}
        onclick={onReconnect}><Wifi size={20} aria-hidden="true" /></button
      >
    {/if}
    <button class="resume" title="Resume all" aria-label="Resume all" onclick={onResumeAll}
      ><Play size={20} aria-hidden="true" /></button
    >
    <button class="pause" title="Pause all" aria-label="Pause all" onclick={onPauseAll}
      ><Pause size={20} aria-hidden="true" /></button
    >
    <button title="Refresh" aria-label="Refresh downloads" onclick={onRefresh}
      ><RefreshCw size={20} aria-hidden="true" /></button
    >
    <div class="columns-wrap">
      <button
        bind:this={columnsButton}
        title="Columns"
        aria-label="Download columns"
        aria-haspopup="menu"
        aria-expanded={columnsOpen}
        onclick={(e) => {
          e.stopPropagation();
          toggleColumnsMenu();
        }}><Columns3 size={20} aria-hidden="true" /></button
      >
      {#if columnsOpen}
        <div
          class="columns-menu"
          role="menu"
          aria-label="Download columns"
          tabindex="-1"
          bind:this={columnsMenu}
          onkeydown={handleMenuKeydown}
          onclick={(e) => e.stopPropagation()}
        >
          {#each COLUMNS as column (column)}
            <button
              role="menuitemcheckbox"
              aria-checked={visibleColumns.has(column)}
              disabled={column === 'Filename'}
              onclick={() => toggleColumn(column)}
              >{#if visibleColumns.has(column)}<SquareCheck
                  size={16}
                  aria-hidden="true"
                />{:else}<Square size={16} aria-hidden="true" />{/if}
              {column}</button
            >
          {/each}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .search {
    display: flex;
    align-items: center;
    min-height: var(--cui-touch-min);
    flex: 1 1 15rem;
    max-width: 40rem;
    min-width: 0;
    gap: var(--cui-space-xs);
    padding-inline: var(--cui-space-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control);
    color: var(--cui-text-secondary);
  }
  .search:focus-within {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }
  .search input {
    flex: 1;
    min-width: 0;
    min-height: 40px;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font: inherit;
  }
  .search input::placeholder {
    color: var(--cui-text-secondary);
  }
  .actions,
  .bulk-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xxs);
  }
  .actions {
    gap: var(--cui-space-xs);
    margin-inline-start: auto;
    justify-content: flex-end;
  }
  .actions button {
    min-width: var(--cui-touch-min);
    min-height: var(--cui-touch-min);
    display: inline-flex;
    justify-content: center;
    align-items: center;
    gap: var(--cui-space-xxs);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control);
    color: var(--cui-text-secondary);
    cursor: pointer;
    font: 600 var(--cui-text-sm)/1.3 var(--cui-font-body);
  }
  .actions .resume,
  .actions .bulk-resume {
    color: var(--cui-secondary);
  }
  .actions .pause,
  .actions .bulk-pause {
    color: var(--cui-warning);
  }
  .actions .bulk-delete {
    color: var(--cui-danger);
  }
  .actions button[aria-expanded='true'] {
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-selected);
  }
  .actions .bulk-retry,
  .actions button[aria-expanded='true'] {
    color: var(--cui-primary);
  }
  @media (hover: hover) {
    .actions button:hover:not(:disabled) {
      border-color: var(--cui-glass-border-active);
      background: var(--cui-surface-hover);
    }
  }
  .actions button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .bulk-bar {
    border: 1px solid var(--cui-glass-border-active);
    padding-inline-start: var(--cui-space-sm);
    margin-inline-end: var(--cui-space-xs);
    background: var(--cui-surface-selected);
    border-radius: var(--cui-radius-control);
  }
  .bulk-count {
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-sm);
    font-weight: 600;
    color: var(--cui-primary);
  }
  @media (max-width: 1220px) {
    .bulk-txt {
      display: none;
    }
  }
  .columns-wrap {
    position: relative;
  }
  .columns-menu {
    position: absolute;
    z-index: var(--cui-z-dropdown);
    inset-inline-end: 0;
    top: 48px;
    width: 190px;
    max-height: calc(100dvh - 17rem);
    overflow: auto;
    padding: var(--cui-space-xxs);
    background: var(--cui-surface-3);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control);
    box-shadow: var(--cui-shadow-glass);
  }
  .bulk-bar button,
  .columns-menu button {
    border-color: transparent;
    background: transparent;
  }
  .columns-menu button {
    width: 100%;
    justify-content: flex-start;
    gap: var(--cui-space-xs);
    padding-inline: var(--cui-space-xs);
  }
  .columns-menu button[aria-checked='true'] :global(svg) {
    color: var(--cui-primary);
  }
  .columns-menu button:disabled {
    opacity: 0.75;
    cursor: not-allowed;
  }
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .toolbar {
      padding: var(--cui-space-sm);
    }
    .search {
      max-width: none;
      font-size: var(--cui-text-base);
    }
    .actions {
      display: none;
    }
  }
</style>
