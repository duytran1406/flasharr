<script lang="ts">
  import { Ellipsis } from 'lucide-svelte';
  import ShellIcon from './ShellIcon.svelte';
  import { page } from '$app/stores';
  import { resolve } from '$app/paths';

  /**
   * MobileNav — fixed Cyber-Dark Elite glass bottom navigation bar (mobile / short landscape only).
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
      <span class="tab-icon" aria-hidden="true"><ShellIcon name={tab.icon} size={20} /></span>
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
    <span class="tab-icon" aria-hidden="true"><Ellipsis size={20} aria-hidden="true" /></span>
    <span class="tab-label">More</span>
  </button>
</nav>

<style>
  .mobile-bottom-nav {
    display: none;
    position: fixed;
    bottom: 0;
    left: 0;
    right: 0;
    z-index: var(--cui-z-mobile-nav, 900);

    height: calc(var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom));
    padding-block-end: var(--cui-mobile-safe-area-bottom);
    padding-inline: env(safe-area-inset-left, 0px) env(safe-area-inset-right, 0px);

    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px) saturate(160%);
    -webkit-backdrop-filter: blur(24px) saturate(160%);
    border-top: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    align-items: stretch;
    max-width: 100vw;
    overflow: hidden;
  }

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .mobile-bottom-nav {
      display: grid;
      grid-template-columns: repeat(5, minmax(0, 1fr));
    }
  }

  .mobile-nav-tab {
    min-width: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: var(--cui-touch-min);
    padding: 0 4px;
    border: 0;
    background: transparent;
    font: inherit;
    color: var(--cui-text-secondary);
    text-decoration: none;
    position: relative;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
    cursor: pointer;
  }

  .mobile-nav-tab:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
    color: var(--cui-primary);
  }

  .mobile-nav-tab.active {
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 45%, transparent);
  }

  .tab-indicator {
    position: absolute;
    top: 0;
    left: 20%;
    right: 20%;
    height: 2px;
    background: transparent;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .mobile-nav-tab.active .tab-indicator {
    background: var(--cui-primary);
    box-shadow: 0 0 10px var(--cui-primary);
  }

  .tab-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    transition: transform var(--cui-duration-fast) var(--cui-ease-out);
  }

  .mobile-nav-tab.active .tab-icon {
    transform: translateY(-1px);
  }

  .tab-label {
    font-family: var(--cui-font-mono);
    font-size: 0.625rem;
    font-weight: 700;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    line-height: 1;
    white-space: nowrap;
  }

  .mobile-nav-tab.active::after {
    content: '';
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -55%);
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: radial-gradient(
      circle,
      color-mix(in srgb, var(--cui-primary) 14%, transparent) 0%,
      transparent 70%
    );
    pointer-events: none;
  }

  @media (hover: hover) {
    .mobile-nav-tab:not(.active):hover {
      color: var(--cui-text-primary);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .mobile-nav-tab,
    .tab-indicator,
    .tab-icon {
      transition: none;
    }
    .mobile-nav-tab.active .tab-icon {
      transform: none;
    }
  }
  @media (prefers-reduced-transparency: reduce) {
    .mobile-bottom-nav {
      background: var(--cui-surface-1);
      backdrop-filter: none;
      -webkit-backdrop-filter: none;
    }
  }
</style>
