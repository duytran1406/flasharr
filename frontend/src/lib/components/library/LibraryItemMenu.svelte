<script lang="ts">
  import {
    AudioLines,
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
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import { ui } from '$lib/stores/ui.svelte';
  import { libraryActions, type LibraryRow } from '$lib/services/libraryCrud';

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

  function openLibraryDetail(e: MouseEvent) {
    e.stopPropagation();
    closeMenu();
    void goto(
      row.kind === 'series'
        ? resolve('/library/series/[id]', { id: String(row.id) })
        : resolve('/library/movie/[id]', { id: String(row.id) }),
    );
  }
</script>

<svelte:window onpointerdown={handleWindowPointerDown} />

<div class="item-menu-wrap" bind:this={wrapEl}>
  <button
    bind:this={triggerEl}
    type="button"
    class="cui-icon-button menu-trigger"
    class:is-open={open}
    aria-label="Manage {row.title}"
    aria-haspopup="menu"
    aria-expanded={open}
    title="Manage {row.title}"
    disabled={busy}
    onclick={toggleMenu}
  >
    <Ellipsis size={18} aria-hidden="true" />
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
        <SlidersHorizontal size={18} aria-hidden="true" />
        <span>Edit profile, folder &amp; tags</span>
      </button>

      <button type="button" role="menuitem" class="menu-item" onclick={toggleAutoGrab}>
        {#if row.monitored}<CirclePause size={18} aria-hidden="true" />{:else}<BellRing
            size={18}
            aria-hidden="true"
          />{/if}
        <span>{row.monitored ? 'Stop monitoring' : 'Monitor title'}</span>
      </button>

      <button type="button" role="menuitem" class="menu-item" onclick={triggerAutoSearch}>
        <Search size={18} aria-hidden="true" />
        <span>Auto-search missing</span>
      </button>

      <button type="button" role="menuitem" class="menu-item" onclick={openSmartSearch}>
        <ScanSearch size={18} aria-hidden="true" />
        <span>Choose release (Smart Search)</span>
      </button>

      {#if capabilities.has('dubbing')}
        <button
          type="button"
          role="menuitem"
          class="menu-item"
          onclick={(e) => {
            e.stopPropagation();
            closeMenu();
            void dubbingStore.openForScope(
              row.kind === 'movies' ? 'movie' : 'series',
              row.kind === 'movies' ? `movie:${row.id}` : `tv:${row.id}`,
              row.title,
            );
          }}
        >
          <AudioLines size={18} aria-hidden="true" />
          <span>Vietnamese Dub</span>
        </button>
      {/if}

      <button type="button" role="menuitem" class="menu-item" onclick={openLibraryDetail}>
        <Clapperboard size={18} aria-hidden="true" />
        <span>
          {row.kind === 'series' ? 'Seasons, files & subtitles' : 'Files, subtitles & activity'}
        </span>
      </button>

      <div class="menu-sep" role="separator"></div>

      <button type="button" role="menuitem" class="menu-item" onclick={triggerRefresh}>
        <RefreshCw size={18} aria-hidden="true" />
        <span>Refresh &amp; rescan disk</span>
      </button>

      <button type="button" role="menuitem" class="menu-item" onclick={triggerRename}>
        <FilePen size={18} aria-hidden="true" />
        <span>Organize &amp; rename files</span>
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
        <Trash2 size={18} aria-hidden="true" />
        <span>Remove from library</span>
      </button>
    </div>
  {/if}
</div>

<style>
  .item-menu-wrap {
    position: relative;
    display: inline-flex;
  }
  .menu-trigger.is-open {
    background: var(--cui-surface-selected);
    border-color: var(--cui-control-selected-border);
    color: var(--cui-primary);
  }
  .menu-popover {
    position: absolute;
    top: calc(100% + var(--cui-space-xxs));
    inset-inline-end: 0;
    z-index: var(--cui-z-popover);
    width: min(280px, calc(100vw - 16px));
    max-height: min(60dvh, 420px);
    overflow-y: auto;
    scrollbar-gutter: stable;
    overscroll-behavior: contain;
    padding: var(--cui-space-xs);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line-strong);
    border-radius: var(--cui-radius-card);
    box-shadow: var(--cui-shadow-overlay);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .menu-item {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    width: 100%;
    min-height: var(--cui-control-height);
    padding: var(--cui-space-xs);
    border: 0;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-primary);
    font: 500 var(--cui-text-sm) var(--cui-font-body);
    text-align: start;
    overflow-wrap: anywhere;
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .menu-item :global(svg) {
    flex: none;
  }
  .menu-item:focus-visible {
    background: var(--cui-surface-hover);
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .menu-item.danger {
    color: var(--cui-danger);
  }
  .menu-sep {
    height: 1px;
    margin: var(--cui-space-xxs);
    background: var(--cui-line);
  }
  @media (hover: hover) {
    .menu-item:hover {
      background: var(--cui-surface-hover);
    }
    .menu-item.danger:hover {
      background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
    }
  }
  @media (pointer: coarse) {
    .menu-item {
      min-height: var(--cui-touch-min);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .menu-item {
      transition: none;
    }
  }
</style>
