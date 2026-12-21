<!-- Lucian UX/UI Prompt #040 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#040 -->
<script lang="ts">
  import { PanelLeftClose, X } from 'lucide-svelte';
  import ShellIcon from './ShellIcon.svelte';
  import { resolve } from '$app/paths';

  export type NavHref =
    | '/'
    | '/discover'
    | '/search'
    | '/library'
    | '/arr/wanted'
    | '/calendar'
    | '/downloads'
    | '/settings';

  export interface NavItem {
    href: NavHref;
    label: string;
    icon: string;
    route: string;
  }

  interface Props {
    navItems: readonly NavItem[];
    currentRoute?: string;
    sidebarOpen: boolean;
    mobileDrawer: boolean;
    sidebarCollapsed: boolean;
    isActive: (href: string) => boolean;
    toggleSidebar: () => void;
    closeMobileDrawer: () => void;
  }

  let {
    navItems,
    currentRoute = '',
    sidebarOpen,
    mobileDrawer,
    sidebarCollapsed,
    isActive,
    toggleSidebar,
    closeMobileDrawer,
  }: Props = $props();

  const activeIndex = $derived(navItems.findIndex((item) => isActive(item.href)));
  const compact = $derived(sidebarCollapsed && !mobileDrawer);
</script>

<nav
  id="app-navigation"
  class="u040-rail glass-sidebar"
  class:show={sidebarOpen}
  class:collapsed={compact}
  aria-label="Application drawer"
  aria-modal={mobileDrawer && sidebarOpen ? 'true' : undefined}
  role={mobileDrawer && sidebarOpen ? 'dialog' : undefined}
  inert={mobileDrawer && !sidebarOpen}
>
  <div class="u040-top">
    {#if !compact}
      <div class="brand">
        <img src="/images/flasharr_logo.png" width="40" height="40" alt="" />
        <span class="u040-name">FLASHARR</span>
      </div>
    {/if}
    {#if mobileDrawer}
      <button
        class="drawer-close"
        type="button"
        aria-label="Close navigation menu"
        onclick={closeMobileDrawer}
      >
        <X size={20} aria-hidden="true" />
      </button>
    {:else}
      <button
        class="u040-tog"
        type="button"
        aria-expanded={!compact}
        aria-label={compact ? 'Expand sidebar' : 'Collapse sidebar'}
        title={compact ? 'Expand sidebar' : 'Collapse sidebar'}
        onclick={toggleSidebar}
      >
        {#if compact}
          <img src="/images/flasharr_logo.png" width="40" height="40" alt="" />
        {:else}
          <PanelLeftClose size={18} aria-hidden="true" />
        {/if}
      </button>
    {/if}
  </div>

  <ul class="u040-nav">
    <li
      class="u040-hl"
      class:is-off={activeIndex < 0}
      role="presentation"
      style:--index={activeIndex}
    ></li>
    {#each navItems as item, i (item.href)}
      <li>
        <a
          href={resolve(item.href)}
          class="u040-it"
          class:active={i === activeIndex}
          aria-current={i === activeIndex
            ? currentRoute === item.href
              ? 'page'
              : 'location'
            : undefined}
          aria-label={item.label}
          data-route={item.route}
          title={compact ? item.label : undefined}
          onclick={mobileDrawer ? closeMobileDrawer : undefined}
        >
          <ShellIcon name={item.icon} />
          {#if !compact}<span>{item.label}</span>{/if}
        </a>
      </li>
    {/each}
  </ul>
</nav>

<style>
  .u040-rail {
    position: relative;
    flex: none;
    width: var(--cui-sidebar-width);
    padding-inline: var(--cui-space-sm);
    background: var(--cui-surface-1);
    border-inline-end: 1px solid var(--ux-line);
  }

  .u040-rail.collapsed {
    width: var(--cui-sidebar-collapsed-width);
  }

  .u040-rail::after {
    content: '';
    position: absolute;
    inset: 0 0 0 auto;
    width: 96px;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to left, black, transparent);
  }

  .u040-top,
  .brand {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .u040-top {
    justify-content: space-between;
    min-height: var(--cui-header-height);
    flex: none;
    margin-block-end: var(--cui-space-md);
    border-block-end: 1px solid var(--ux-line);
  }

  .brand {
    padding-inline-start: var(--cui-space-xxs);
  }

  .u040-name {
    font: 400 var(--cui-text-xl)/1 var(--cui-font-display);
    letter-spacing: 0.055em;
    color: var(--cui-text-primary);
  }

  .u040-tog,
  .drawer-close {
    display: grid;
    place-items: center;
    flex: none;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border-radius: var(--cui-radius-control);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .u040-nav {
    --row: max(48px, 3rem);
    --gap: var(--cui-space-xxs);
    position: relative;
    display: grid;
    grid-auto-rows: var(--row);
    gap: var(--gap);
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-block-end: var(--cui-space-sm);
    list-style: none;
  }

  .u040-hl {
    position: absolute;
    inset: 0 0 auto;
    height: var(--row);
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-active);
    border: 1px solid color-mix(in srgb, var(--ux-accent) 24%, transparent);
    transform: translateY(calc(var(--index) * (var(--row) + var(--gap))));
    pointer-events: none;
  }

  .u040-hl.is-off {
    visibility: hidden;
  }

  .u040-it {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    height: 100%;
    padding-inline: var(--cui-space-md);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    font-weight: 500;
    text-decoration: none;
    border-radius: var(--cui-radius-control);
    transition: color var(--cui-duration-fast) var(--ux-ease);
  }

  .collapsed .u040-it,
  .collapsed .u040-top {
    justify-content: center;
    padding: 0;
  }

  .u040-it.active {
    color: var(--ux-accent);
    font-weight: 700;
  }

  .u040-it:focus-visible {
    outline-offset: -2px;
  }

  @media (hover: hover) {
    .u040-it:not(.active):hover,
    .u040-top button:hover {
      background: var(--cui-surface-hover);
      color: var(--cui-text-primary);
    }

    .u040-nav:not(:has(:focus-visible)) .u040-hl {
      transition: transform var(--cui-duration-fast) var(--cui-ease-out);
    }
  }

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .u040-rail {
      position: fixed;
      inset: 0 auto 0 0;
      width: min(var(--cui-mobile-drawer-width), 90vw);
      padding-block: env(safe-area-inset-top, 0px) env(safe-area-inset-bottom, 0px);
      padding-inline-start: max(var(--cui-space-sm), env(safe-area-inset-left, 0px));
      transform: translateX(-100%);
      transition: transform var(--cui-duration-base) var(--cui-ease-out);
      z-index: var(--cui-z-overlay);
    }

    .u040-rail.show {
      transform: none;
    }
  }
</style>
