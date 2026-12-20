<script lang="ts">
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
      columnsMenu?.querySelector<HTMLElement>('[role=menuitemcheckbox]')?.focus();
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
      ...(columnsMenu?.querySelectorAll<HTMLElement>('[role=menuitemcheckbox]') || []),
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
    ><span class="material-icons" aria-hidden="true">search</span><input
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
          ><span class="material-icons" aria-hidden="true">play_arrow</span><span class="bulk-txt"
            >Resume</span
          ></button
        >
        <button
          type="button"
          class="bulk-btn bulk-pause"
          title="Pause selected"
          aria-label="Pause selected"
          onclick={onBulkPause}
          ><span class="material-icons" aria-hidden="true">pause</span><span class="bulk-txt"
            >Pause</span
          ></button
        >
        <button
          type="button"
          class="bulk-btn bulk-retry"
          title="Retry selected"
          aria-label="Retry selected"
          onclick={onBulkRetry}
          ><span class="material-icons" aria-hidden="true">refresh</span><span class="bulk-txt"
            >Retry</span
          ></button
        >
        <button
          type="button"
          class="bulk-btn bulk-delete"
          title="Delete selected"
          aria-label="Delete selected"
          onclick={onBulkDelete}
          ><span class="material-icons" aria-hidden="true">delete_outline</span><span
            class="bulk-txt">Delete</span
          ></button
        >
        <button
          type="button"
          class="bulk-clear"
          title="Clear selection"
          aria-label="Clear selection"
          onclick={onClearSelection}
          ><span class="material-icons" aria-hidden="true">close</span></button
        >
      </div>
    {/if}
    {#if !connected}
      <button
        aria-label="Reconnect live updates"
        title={`Reconnect · ${connectionText}`}
        onclick={onReconnect}><span class="material-icons" aria-hidden="true">wifi</span></button
      >
    {/if}
    <button title="Resume all" aria-label="Resume all" onclick={onResumeAll}
      ><span class="material-icons resume" aria-hidden="true">play_arrow</span></button
    >
    <button title="Pause all" aria-label="Pause all" onclick={onPauseAll}
      ><span class="material-icons pause" aria-hidden="true">pause</span></button
    >
    <button title="Refresh" aria-label="Refresh downloads" onclick={onRefresh}
      ><span class="material-icons" aria-hidden="true">refresh</span></button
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
        }}><span class="material-icons" aria-hidden="true">view_column</span></button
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
              ><span class="material-icons" aria-hidden="true"
                >{visibleColumns.has(column) ? 'check_box' : 'check_box_outline_blank'}</span
              >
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
    min-height: 68px;
    padding: 12px 20px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .search {
    height: 42px;
    flex: 1 1 160px;
    max-width: 680px;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 14px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-tertiary);
  }
  .search:focus-within {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }
  .search .material-icons {
    font-size: 19px;
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font: inherit;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .actions button {
    width: 42px;
    height: 42px;
    display: grid;
    place-items: center;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }
  .actions button:hover,
  .actions button:focus-visible {
    border-color: var(--cui-glass-border-active);
    color: var(--cui-primary);
    outline: none;
  }
  .actions .material-icons {
    font-size: 20px;
  }
  .actions .resume {
    color: var(--cui-secondary);
  }
  .actions .pause {
    color: var(--cui-danger);
  }
  .bulk-bar {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 42px;
    padding: 0 8px 0 12px;
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    margin-right: 4px;
  }
  .bulk-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.7rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-primary);
    padding-right: 4px;
    white-space: nowrap;
  }
  .actions .bulk-btn {
    width: auto;
    height: 30px;
    padding: 0 9px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    background: var(--cui-surface-1);
    border-radius: 6px;
  }
  .actions .bulk-btn .material-icons {
    font-size: 15px;
  }
  .actions .bulk-resume {
    color: var(--cui-secondary);
  }
  .actions .bulk-pause {
    color: var(--cui-warning);
  }
  .actions .bulk-retry {
    color: var(--cui-primary);
  }
  .actions .bulk-delete {
    color: var(--cui-danger);
  }
  .actions .bulk-clear {
    width: 28px;
    height: 28px;
    background: transparent;
    border-color: transparent;
  }
  .actions .bulk-clear .material-icons {
    font-size: 16px;
  }
  @media (max-width: 1120px) {
    .bulk-txt {
      display: none;
    }
  }
  .columns-wrap {
    position: relative;
  }
  .columns-menu {
    position: absolute;
    z-index: 1000;
    right: 0;
    top: 48px;
    width: 190px;
    padding: 6px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
  }
  .columns-menu button {
    width: 100%;
    min-height: 44px;
    display: flex;
    grid-template-columns: none;
    justify-content: flex-start;
    gap: 9px;
    padding: 0 9px;
    border: 0;
    background: transparent;
  }
  .columns-menu button:hover,
  .columns-menu button:focus-visible {
    background: var(--cui-surface-active);
  }
  .columns-menu button:disabled {
    opacity: 0.75;
    cursor: not-allowed;
  }
  .columns-menu .material-icons {
    font-size: 17px;
    color: var(--cui-primary);
  }
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .toolbar {
      height: auto;
      padding: 12px;
    }
    .search {
      width: 100%;
    }
    .actions {
      display: none;
    }
  }
</style>
