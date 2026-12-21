<script lang="ts">
  import { Ellipsis } from 'lucide-svelte';
  import ShellIcon from './layout/ShellIcon.svelte';
  import { page } from '$app/stores';
  import { resolve } from '$app/paths';

  /**
   * MobileNav — fixed bottom navigation bar (mobile / short landscape only).
   * Tabs: Home, Discover, Downloads, Library, plus a "More" button that opens
   * the full navigation drawer.
   */

  interface Props {
    /** Set while the mobile drawer is open so the bar is removed from tab order */
    inert?: boolean;
    onMore?: () => void;
  }

  let { inert = false, onMore }: Props = $props();

  const tabs = [
    { href: '/', label: 'Home', icon: 'dashboard' },
    { href: '/discover', label: 'Discover', icon: 'movie_filter' },
    { href: '/downloads', label: 'Downloads', icon: 'cloud_download' },
    { href: '/library', label: 'Library', icon: 'video_library' },
  ] as const;

  let currentPath = $derived($page.url.pathname);

  function isActive(href: string): boolean {
    if (!href) return false;
    if (href === '/') return currentPath === '/';
    if (href === '/library' && currentPath.startsWith('/collection/')) return true;
    return currentPath === href || currentPath.startsWith(`${href}/`);
  }
</script>

<nav class="mobile-bottom-nav" aria-label="Mobile navigation" {inert}>
  {#each tabs as tab (tab.href)}
    <a
      href={resolve(tab.href)}
      class="mobile-nav-tab"
      class:active={isActive(tab.href)}
      aria-current={isActive(tab.href)
        ? currentPath === tab.href
          ? 'page'
          : 'location'
        : undefined}
    >
      <span class="tab-indicator" aria-hidden="true"></span>
      <ShellIcon name={tab.icon} />
      <span class="tab-label">{tab.label}</span>
    </a>
  {/each}
  <button
    class="mobile-nav-tab"
    type="button"
    aria-label="Open more navigation"
    aria-haspopup="dialog"
    aria-controls="app-navigation"
    aria-expanded={inert}
    onclick={onMore}
  >
    <span class="tab-indicator" aria-hidden="true"></span>
    <Ellipsis size={20} aria-hidden="true" />
    <span class="tab-label">More</span>
  </button>
</nav>

<style>
  /* ── Container ─────────────────────────────────────────────── */
  .mobile-bottom-nav {
    display: none; /* hidden on desktop - shown via media query below */
    position: fixed;
    bottom: 0;
    left: 0;
    right: 0;
    z-index: var(--z-mobile-bottom-nav, 900);

    height: calc(var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom));
    padding-block-end: var(--cui-mobile-safe-area-bottom);
    padding-inline: env(safe-area-inset-left, 0px) env(safe-area-inset-right, 0px);
    background: var(--cui-surface-1);
    border-top: 1px solid var(--cui-glass-border);
    align-items: stretch;
  }

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .mobile-bottom-nav {
      display: grid;
      grid-template-columns: 1fr 1.1fr 1.35fr 1fr 1fr;
    }
  }

  .mobile-nav-tab {
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xxs);
    min-height: var(--cui-touch-min);
    color: var(--cui-text-secondary);
    text-decoration: none;
    position: relative;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
    cursor: pointer;
  }

  .mobile-nav-tab:focus-visible {
    outline-offset: -2px;
  }

  .mobile-nav-tab.active {
    color: var(--cui-primary);
  }

  .mobile-nav-tab.active .tab-indicator {
    position: absolute;
    inset: 0 20% auto;
    height: 2px;
    background: currentColor;
  }

  .tab-label {
    font: 500 var(--cui-text-xs)/1.2 var(--cui-font-body);
  }

  @media (hover: hover) {
    .mobile-nav-tab:not(.active):hover {
      color: var(--cui-text-primary);
    }
  }
</style>
