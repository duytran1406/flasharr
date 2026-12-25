<!-- Lucian UX/UI Prompt #417 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#417 -->
<script lang="ts">
  import { PanelLeftClose, PanelLeftOpen, X } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import ShellIcon from './ShellIcon.svelte';

  export type NavHref =
    | '/'
    | '/discover'
    | '/calendar'
    | '/library'
    | '/arr/wanted'
    | '/downloads'
    | '/dubbing'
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

  const compact = $derived(sidebarCollapsed && !mobileDrawer);
  let links: HTMLDivElement;
  let marker: HTMLSpanElement;

  $effect(() => {
    const index = navItems.findIndex((item) => isActive(item.href));
    const link = links.querySelectorAll('a')[index];
    marker.hidden = !link;
    if (!link) return;
    function position() {
      marker.style.transform = `translateY(${link.offsetTop}px)`;
      marker.style.height = `${link.offsetHeight}px`;
    }
    position();
    const observer = new ResizeObserver(position);
    observer.observe(link);
    return () => observer.disconnect();
  });
</script>

<nav
  id="app-navigation"
  class="glass-sidebar"
  class:show={sidebarOpen}
  class:collapsed={compact}
  aria-label="Application drawer"
  aria-modal={mobileDrawer && sidebarOpen ? 'true' : undefined}
  role={mobileDrawer && sidebarOpen ? 'dialog' : undefined}
  inert={mobileDrawer && !sidebarOpen}
>
  <div class="sidebar-brand">
    <div class="brand-lockup u417-lb" aria-hidden={compact}>
      <img src="/images/flasharr_logo.png" width="36" height="36" alt="" />
      <span class="brand-name">Flasharr</span>
    </div>
    {#if mobileDrawer}
      <button
        class="drawer-close cui-icon-button"
        type="button"
        aria-label="Close navigation menu"
        onclick={closeMobileDrawer}
      >
        <X size={20} aria-hidden="true" />
      </button>
    {:else}
      <button
        type="button"
        class="collapse-btn cui-icon-button"
        onclick={toggleSidebar}
        aria-controls="app-navigation"
        aria-expanded={!compact}
        aria-label={compact ? 'Expand sidebar' : 'Collapse sidebar'}
        title={compact ? 'Expand sidebar' : 'Collapse sidebar'}
      >
        {#if compact}<PanelLeftOpen size={18} aria-hidden="true" />{:else}<PanelLeftClose
            size={18}
            aria-hidden="true"
          />{/if}
      </button>
    {/if}
  </div>

  <div class="nav-links" bind:this={links}>
    <span class="u417-pl" bind:this={marker} aria-hidden="true"></span>
    {#each navItems as item (item.href)}
      {@const active = isActive(item.href)}
      <a
        href={resolve(item.href)}
        class="nav-item"
        class:active
        aria-current={active ? (currentRoute === item.href ? 'page' : 'location') : undefined}
        aria-label={compact ? item.label : undefined}
        data-route={item.route}
        title={compact ? item.label : undefined}
        onkeydown={(event) => {
          const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
          if (!step) return;
          const next =
            step > 0
              ? event.currentTarget.nextElementSibling
              : event.currentTarget.previousElementSibling;
          if (next instanceof HTMLAnchorElement) {
            event.preventDefault();
            next.focus();
          }
        }}
        onclick={mobileDrawer ? closeMobileDrawer : undefined}
      >
        <ShellIcon name={item.icon} size={18} />
        <span class="u417-lb" aria-hidden={compact}>{item.label}</span>
      </a>
    {/each}
  </div>
</nav>

<style>
  .glass-sidebar.collapsed {
    width: var(--cui-sidebar-collapsed-width);
  }

  .sidebar-brand {
    display: flex;
    align-items: center;
    flex: none;
    min-height: var(--cui-header-height);
    padding-inline: var(--cui-space-md);
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .collapse-btn {
    position: absolute;
    inset-inline-end: var(--cui-space-md);
    background: var(--cui-surface-hover);
    border-color: var(--cui-glass-border);
    transition:
      inset-inline-end 0.6s cubic-bezier(0.3, 1.3, 0.45, 1),
      transform 0.25s var(--ux-spring),
      color 0.2s;
  }
  .collapsed .collapse-btn {
    inset-inline-end: calc((var(--cui-sidebar-collapsed-width) - var(--cui-control-height)) / 2);
  }
  .sidebar-brand:has(.collapse-btn) .brand-lockup {
    padding-inline-end: var(--cui-control-height);
  }

  .brand-lockup {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  @media (min-width: 768px) and (max-width: 1279px) {
    .brand-lockup .brand-name {
      font-size: var(--cui-text-base);
    }
  }

  .brand-lockup img,
  .sidebar-brand button {
    flex: none;
  }

  .brand-name {
    font: 400 var(--cui-text-xl)/1.2 var(--cui-font-display);
    text-shadow: var(--cui-glow-primary);
    color: var(--cui-primary);
  }

  .nav-links {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    padding: var(--cui-space-lg) var(--cui-space-sm);
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
  }

  .nav-item {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--cui-space-sm);
    padding-inline: calc((var(--cui-sidebar-collapsed-width) - 18px) / 2 - var(--cui-space-sm))
      var(--cui-space-sm);
    min-height: var(--cui-touch-min);
    border-radius: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
    letter-spacing: 0.015em;
    white-space: nowrap;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .nav-item[data-route='downloads'],
  .nav-item[data-route='settings'] {
    margin-block-start: var(--cui-space-md);
  }

  .u417-pl {
    position: absolute;
    inset-block-start: 0;
    inset-inline: var(--cui-space-sm);
    border: 1px solid var(--cui-control-selected-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
    background:
      linear-gradient(135deg, var(--cui-control-selected-border) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--cui-control-selected-border) 0 7px, transparent 7.3px),
      var(--cui-control-selected);
    background-origin: border-box;
    box-shadow: var(--cui-control-shadow);
    filter: drop-shadow(0 0 10px color-mix(in srgb, var(--cui-primary) 26%, transparent));
    pointer-events: none;
  }

  .nav-item.active {
    color: var(--cui-text-primary);
  }
  .nav-item.active :global(svg) {
    color: var(--cui-primary);
    filter: drop-shadow(0 0 6px var(--cui-glass-border-active));
  }

  .u417-lb {
    overflow: hidden;
    white-space: nowrap;
  }

  .collapsed .u417-lb {
    opacity: 0;
    transform: translateX(-8px);
  }

  @media (prefers-reduced-motion: no-preference) {
    .u417-pl {
      transition: transform 550ms cubic-bezier(0.3, 1.45, 0.5, 1);
    }

    .u417-lb {
      transition:
        opacity 300ms var(--ux-ease) 120ms,
        transform 450ms var(--ux-ease) 100ms;
    }

    .collapsed .u417-lb {
      transition:
        opacity 150ms,
        transform 250ms;
    }

    .nav-item :global(svg) {
      transition: transform 450ms var(--ux-spring);
    }

    .nav-item:active :global(svg) {
      transform: scale(0.85);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .collapse-btn,
    .nav-item,
    .glass-sidebar {
      transition: none;
    }
  }

  @media (forced-colors: active) {
    .u417-pl {
      outline: 1px solid Highlight;
    }
  }

  @media (hover: hover) {
    .nav-item:not(.active):hover {
      background: var(--cui-control-hover);
      clip-path: var(--cui-chamfer-md);
      color: var(--cui-primary);
    }
  }

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .glass-sidebar {
      position: fixed;
      inset: 0 auto 0 0;
      width: min(82vw, 320px);
      padding: env(safe-area-inset-top) 0 env(safe-area-inset-bottom) env(safe-area-inset-left);
      transform: translateX(-100%);
      transition: transform var(--cui-duration-base) var(--cui-ease-out);
      z-index: var(--cui-z-overlay);
    }

    .glass-sidebar.show {
      transform: none;
    }
  }
</style>
