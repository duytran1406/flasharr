<script lang="ts">
  import {
    BellRing,
    CirclePause,
    Ellipsis,
    SlidersHorizontal,
    Search,
    ScanSearch,
    Clapperboard,
    RefreshCw,
    FilePen,
    Trash2,
  } from 'lucide-svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { ui } from '$lib/stores/ui.svelte';
  import { libraryActions, type LibraryRow } from './libraryCrud';

  interface Props {
    row: LibraryRow;
    onEdit: (row: LibraryRow) => void;
    onRemove: (row: LibraryRow) => void;
    onChanged?: () => void;
  }

  let { row, onEdit, onRemove, onChanged }: Props = $props();

  let open = $state(false);
  let busy = $state(false);
  let shiftX = $state(0);
  let wrapEl = $state<HTMLDivElement | null>(null);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);

  function clampMenuWithinViewport() {
    if (!menuEl || typeof window === 'undefined') return;
    const rect = menuEl.getBoundingClientRect();
    const pad = 8;
    const vw = window.innerWidth;
    if (rect.left < pad) {
      shiftX = Math.round(pad - rect.left);
    } else if (rect.right > vw - pad) {
      shiftX = -Math.round(rect.right - (vw - pad));
    }
  }

  function toggleMenu(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    open = !open;
    if (open) {
      shiftX = 0;
      queueMicrotask(() => {
        clampMenuWithinViewport();
        menuEl?.querySelector<HTMLButtonElement>('button[role="menuitem"]')?.focus();
      });
    }
  }

  function closeMenu(restoreFocus = false) {
    if (!open) return;
    open = false;
    if (restoreFocus) triggerEl?.focus();
  }

  function handleWindowPointerDown(e: PointerEvent) {
    if (!open || !wrapEl) return;
    if (!wrapEl.contains(e.target as Node)) closeMenu(false);
  }

  function handleMenuKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      closeMenu(true);
      return;
    }
    if (!menuEl) return;
    const items = [...menuEl.querySelectorAll<HTMLButtonElement>('button[role="menuitem"]')];
    if (items.length === 0) return;
    const idx = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      items[(idx + 1) % items.length]?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      items[(idx - 1 + items.length) % items.length]?.focus();
    }
  }

  async function toggleAutoGrab(e: MouseEvent) {
    e.stopPropagation();
    closeMenu();
    if (busy) return;
    busy = true;
    const ok = await libraryActions.setAutoGrab(row.kind, row.id, !row.monitored, row.title);
    busy = false;
    if (ok) onChanged?.();
  }

  async function triggerAutoSearch(e: MouseEvent) {
    e.stopPropagation();
    closeMenu();
    if (busy) return;
    busy = true;
    await libraryActions.search(
      row.kind,
      row.id,
      { target: 'title', season: null, episode: null },
      row.title,
    );
    busy = false;
  }

  function openSmartSearch(e: MouseEvent) {
    e.stopPropagation();
    closeMenu();
    if (row.kind === 'movies') {
      ui.openSmartSearch(
        {
          tmdbId: row.tmdbId ? String(row.tmdbId) : '',
          type: 'movie',
          title: row.title,
          year: row.year ?? undefined,
        },
        { mode: 'target', context: { source: 'library-card', tmdbId: row.tmdbId ?? undefined } },
      );
      return;
    }
    ui.openSmartSearch(
      {
        tmdbId: row.tmdbId ? String(row.tmdbId) : '',
        tvdbId: row.tvdbId ? String(row.tvdbId) : undefined,
        type: 'tv',
        title: row.title,
        year: row.year ?? undefined,
        season: 1,
      },
      { mode: 'season', context: { source: 'library-card', tmdbId: row.tmdbId ?? undefined } },
    );
  }

  async function triggerRefresh(e: MouseEvent) {
    e.stopPropagation();
    closeMenu();
    if (busy) return;
    busy = true;
    const ok = await libraryActions.refresh(row.kind, row.id, row.title);
    busy = false;
    if (ok) onChanged?.();
  }

  async function triggerRename(e: MouseEvent) {
    e.stopPropagation();
    closeMenu();
    if (busy) return;
    busy = true;
    await libraryActions.rename(row.kind, row.id, row.title);
    busy = false;
  }

  function openSeriesFiles(e: MouseEvent) {
    e.stopPropagation();
    closeMenu();
    void goto(resolve('/library/series/[id]', { id: String(row.id) }));
  }
</script>

<svelte:window onpointerdown={handleWindowPointerDown} />

<div class="item-menu-wrap" bind:this={wrapEl}>
  <button
    bind:this={triggerEl}
    type="button"
    class="menu-trigger"
    class:is-open={open}
    aria-label="Manage {row.title}"
    aria-haspopup="menu"
    aria-expanded={open}
    title="Manage {row.title}"
    disabled={busy}
    onclick={toggleMenu}
  >
    <Ellipsis size={16} aria-hidden="true" />
  </button>

  {#if open}
    <div
      bind:this={menuEl}
      class="menu-popover"
      style:transform={shiftX !== 0 ? `translateX(${shiftX}px)` : undefined}
      role="menu"
      tabindex="-1"
      aria-label="Actions for {row.title}"
      onkeydown={handleMenuKeydown}
    >
      <button
        type="button"
        role="menuitem"
        class="menu-item"
        onclick={(e) => {
          e.stopPropagation();
          closeMenu();
          onEdit(row);
        }}
      >
        <SlidersHorizontal size={16} aria-hidden="true" />
        <span>Edit Profile, Folder &amp; Tags</span>
      </button>

      <button type="button" role="menuitem" class="menu-item" onclick={toggleAutoGrab}>
        {#if row.monitored}<CirclePause size={16} aria-hidden="true" />{:else}<BellRing
            size={16}
            aria-hidden="true"
          />{/if}
        <span>{row.monitored ? 'Stop monitoring' : 'Monitor title'}</span>
      </button>

      <button type="button" role="menuitem" class="menu-item" onclick={triggerAutoSearch}>
        <Search size={16} aria-hidden="true" />
        <span>Auto-Search Missing</span>
      </button>

      <button type="button" role="menuitem" class="menu-item" onclick={openSmartSearch}>
        <ScanSearch size={16} aria-hidden="true" />
        <span>Choose Release (Smart Search)</span>
      </button>

      {#if row.kind === 'series'}
        <button type="button" role="menuitem" class="menu-item" onclick={openSeriesFiles}>
          <Clapperboard size={16} aria-hidden="true" />
          <span>Seasons, Files &amp; Subtitles</span>
        </button>
      {/if}

      <div class="menu-sep" role="separator"></div>

      <button type="button" role="menuitem" class="menu-item" onclick={triggerRefresh}>
        <RefreshCw size={16} aria-hidden="true" />
        <span>Refresh &amp; Rescan Disk</span>
      </button>

      <button type="button" role="menuitem" class="menu-item" onclick={triggerRename}>
        <FilePen size={16} aria-hidden="true" />
        <span>Organize &amp; Rename Files</span>
      </button>

      <div class="menu-sep" role="separator"></div>

      <button
        type="button"
        role="menuitem"
        class="menu-item danger"
        onclick={(e) => {
          e.stopPropagation();
          closeMenu();
          onRemove(row);
        }}
      >
        <Trash2 size={16} aria-hidden="true" />
        <span>Remove from Library</span>
      </button>
    </div>
  {/if}
</div>

<style>
  .item-menu-wrap {
    position: relative;
    display: inline-flex;
  }
  .menu-trigger {
    display: inline-grid;
    place-items: center;
    border-radius: var(--cui-radius-sm);
    width: 32px;
    height: 32px;
    padding: 0;
    background: color-mix(in srgb, var(--cui-surface-0) 84%, var(--cui-surface-2));
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-primary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .menu-trigger:hover,
  .menu-trigger:focus-visible,
  .menu-trigger.is-open {
    background: var(--cui-surface-2);
    border-color: color-mix(in srgb, var(--cui-primary) 55%, var(--cui-glass-border));
    color: var(--cui-primary);
  }
  .menu-trigger:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  @media (pointer: coarse), (max-width: 768px) {
    .menu-trigger,
    .menu-item {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
    }
  }
  .menu-popover {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: var(--cui-z-popover, 60);
    min-width: min(240px, calc(100vw - 16px));
    max-width: calc(100vw - 16px);
    padding: 4px;
    background: var(--cui-surface-2);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    box-shadow: var(--cui-shadow-glass);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .menu-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    width: 100%;
    min-height: 36px;
    padding: 6px 10px;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    text-align: start;
    overflow-wrap: anywhere;
    cursor: pointer;
  }
  .menu-item:hover,
  .menu-item:focus-visible {
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-3));
    color: var(--cui-primary);
    outline: none;
  }
  .menu-item.danger {
    color: var(--cui-danger);
  }
  .menu-item.danger:hover,
  .menu-item.danger:focus-visible {
    background: color-mix(in srgb, var(--cui-danger) 14%, var(--cui-surface-3));
    color: var(--cui-danger);
  }
  .menu-item:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .menu-sep {
    height: 1px;
    margin: 2px 4px;
    background: var(--cui-glass-border);
  }
</style>
