<script lang="ts">
  import { ChevronLeft, X } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import ShellIcon from './ShellIcon.svelte';

  /**
   * AppSidebar — Cyber-Dark Elite glass navigation sidebar (desktop) /
   * slide-in drawer (mobile). State lives in the root layout.
   */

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

  const compact = $derived(sidebarCollapsed && !mobileDrawer);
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
    {#if mobileDrawer && sidebarOpen}
      <button
        class="drawer-close"
        type="button"
        aria-label="Close navigation menu"
        onclick={closeMobileDrawer}
      >
        <X size={20} aria-hidden="true" />
      </button>
    {/if}

    {#if compact}
      <button
        type="button"
        class="brand-btn"
        onclick={toggleSidebar}
        aria-label="Expand sidebar"
        title="Expand sidebar"
      >
        <div class="logo-container">
          <img
            src="/images/flasharr_logo.png"
            class="brand-logo-img"
            width="54"
            height="54"
            alt=""
          />
        </div>
      </button>
    {:else}
      <div class="brand-btn">
        <div class="logo-container">
          <img
            src="/images/flasharr_logo.png"
            class="brand-logo-img"
            width="54"
            height="54"
            alt="Flasharr"
          />
        </div>
        <div class="brand-info">
          <span class="brand-name">FLASHARR</span>
          <span class="brand-tag">MEDIA SUITE</span>
        </div>
      </div>
    {/if}

    {#if !compact && !mobileDrawer}
      <button
        type="button"
        class="collapse-btn"
        onclick={toggleSidebar}
        aria-expanded="true"
        aria-label="Collapse sidebar"
        title="Collapse sidebar"
      >
        <ChevronLeft size={16} aria-hidden="true" />
      </button>
    {/if}
  </div>

  <div class="sidebar-divider"></div>

  <ul class="nav-links">
    {#each navItems as item (item.href)}
      {@const active = isActive(item.href)}
      <li>
        <a
          href={resolve(item.href)}
          class="nav-item"
          class:active
          aria-current={active ? (currentRoute === item.href ? 'page' : 'location') : undefined}
          aria-label={compact ? item.label : undefined}
          data-route={item.route}
          title={compact ? item.label : undefined}
          onclick={mobileDrawer ? closeMobileDrawer : undefined}
        >
          <span class="nav-hover-particles" aria-hidden="true"></span>
          <span class="nav-icon" aria-hidden="true">
            <ShellIcon name={item.icon} size={19} />
          </span>
          {#if !compact}
            <span class="nav-label">{item.label}</span>
          {/if}
        </a>
      </li>
    {/each}
  </ul>
</nav>

<style>
  .glass-sidebar {
    width: var(--cui-sidebar-width);
    height: 100dvh;
    display: flex;
    flex-direction: column;
    position: relative;
    z-index: 50;
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border-right: 1px solid var(--cui-glass-border);
    border-radius: 0;
    overflow: hidden;
    flex-shrink: 0;
    transition: width var(--cui-duration-slow) var(--cui-ease-standard);
  }

  /* Trailing-edge halftone bleed */
  .glass-sidebar::before {
    content: '';
    position: absolute;
    top: 0;
    right: 0;
    width: 180px;
    height: 100%;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  /* Cyan right vertical hairline */
  .glass-sidebar::after {
    content: '';
    position: absolute;
    top: 8%;
    bottom: 8%;
    right: 0;
    width: 1px;
    background: linear-gradient(
      180deg,
      transparent 0%,
      var(--cui-primary) 25%,
      var(--cui-primary) 75%,
      transparent 100%
    );
    opacity: 0.22;
    filter: blur(0.5px);
    pointer-events: none;
  }

  .glass-sidebar.collapsed {
    width: var(--cui-sidebar-collapsed-width);
  }

  .glass-sidebar.collapsed .sidebar-brand {
    justify-content: center;
    padding-inline: 0;
  }

  .glass-sidebar.collapsed .brand-btn {
    flex: 0 0 auto;
    gap: 0;
    justify-content: center;
  }

  .glass-sidebar.collapsed .nav-links {
    padding-inline: 0.5rem;
  }

  .glass-sidebar.collapsed .nav-item {
    justify-content: center;
    padding-inline: 0;
    gap: 0;
  }

  .sidebar-brand {
    display: flex;
    align-items: center;
    padding: 1.1rem 0.75rem 0.9rem calc(1.6rem - 17px);
    gap: 0.5rem;
    flex-shrink: 0;
    min-height: 72px;
    position: relative;
    z-index: 1;
  }

  .drawer-close {
    display: grid;
    width: var(--cui-touch-min, 44px);
    height: var(--cui-touch-min, 44px);
    place-items: center;
    flex: 0 0 var(--cui-touch-min, 44px);
    padding: 0;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-hover);
    color: var(--cui-primary);
    cursor: pointer;
  }

  .drawer-close:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .brand-btn {
    display: flex;
    align-items: center;
    gap: 0.85rem;
    flex: 1;
    background: none;
    border: none;
    padding: 0;
    min-width: 0;
    text-align: left;
    color: inherit;
  }

  button.brand-btn {
    cursor: pointer;
    border-radius: var(--cui-radius-sm, 6px);
  }

  .logo-container {
    position: relative;
    width: 54px;
    height: 54px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .logo-container::before {
    content: '';
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    background: linear-gradient(
      to bottom,
      transparent 0%,
      color-mix(in srgb, var(--cui-primary) 60%, transparent) 50%,
      transparent 100%
    );
    animation: vertical-scan 0.6s ease-out forwards;
    pointer-events: none;
    z-index: 2;
  }

  .logo-container::after {
    content: '';
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    background: linear-gradient(
      to right,
      transparent 0%,
      color-mix(in srgb, var(--cui-primary) 80%, transparent) 50%,
      transparent 100%
    );
    animation: horizontal-sweep 0.5s 0.4s ease-out forwards;
    pointer-events: none;
    z-index: 2;
  }

  .brand-logo-img {
    width: 54px;
    height: 54px;
    object-fit: contain;
    animation:
      logo-flash 0.2s 0.8s ease-out,
      logo-breathe 3s 1.2s ease-in-out infinite;
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 40%, transparent));
  }

  .brand-info {
    display: flex;
    flex-direction: column;
    gap: 0.12rem;
    overflow: hidden;
    min-width: 0;
  }

  .brand-name {
    font-family: var(--cui-font-heading);
    font-size: 0.88rem;
    font-weight: 900;
    letter-spacing: 0.2em;
    text-transform: uppercase;
    line-height: 1.1;
    background: linear-gradient(135deg, var(--cui-text-primary) 0%, var(--cui-primary) 100%);
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
    white-space: nowrap;
  }

  .brand-tag {
    font-family: var(--cui-font-mono);
    font-size: 0.54rem;
    font-weight: 700;
    letter-spacing: 0.18em;
    text-transform: uppercase;
    color: color-mix(in srgb, var(--cui-primary) 55%, transparent);
    white-space: nowrap;
  }

  .collapse-btn {
    width: 28px;
    height: 28px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    color: var(--cui-text-secondary);
    cursor: pointer;
    flex-shrink: 0;
    margin-left: auto;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .sidebar-divider {
    height: 1px;
    margin: 0.35rem 0.85rem;
    background: linear-gradient(
      90deg,
      transparent 0%,
      var(--cui-glass-border) 25%,
      var(--cui-glass-border) 75%,
      transparent 100%
    );
    flex-shrink: 0;
  }

  .nav-links {
    flex: 1;
    margin: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    padding: 0.45rem 0.6rem;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    position: relative;
    z-index: 1;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 0.9rem;
    min-height: var(--cui-touch-min, 44px);
    padding: 0.72rem 1rem;
    clip-path: polygon(
      0% 0%,
      calc(100% - 10px) 0%,
      100% 10px,
      100% 100%,
      10px 100%,
      0% calc(100% - 10px)
    );
    color: var(--cui-text-secondary);
    text-decoration: none;
    font-size: 0.82rem;
    font-weight: 600;
    letter-spacing: 0.03em;
    white-space: nowrap;
    overflow: hidden;
    position: relative;
    cursor: pointer;
    background: transparent;
    width: 100%;
    text-align: left;
    border: none;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .nav-item:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .nav-hover-particles {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
    clip-path: polygon(
      0% 0%,
      calc(100% - 10px) 0%,
      100% 10px,
      100% 100%,
      10px 100%,
      0% calc(100% - 10px)
    );
    background-image:
      radial-gradient(circle, var(--cui-primary) 1.2px, transparent 1.2px),
      radial-gradient(circle, var(--cui-primary) 1px, transparent 1px),
      radial-gradient(circle, var(--cui-primary) 0.8px, transparent 0.8px);
    background-size:
      10px 10px,
      14px 14px,
      18px 18px;
    background-position:
      0 0,
      4px 5px,
      9px 2px;
    opacity: 0;
    mask-image: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-surface-0) 55%, transparent) 0%,
      transparent 55%
    );
    -webkit-mask-image: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-surface-0) 55%, transparent) 0%,
      transparent 55%
    );
    transition: opacity var(--cui-duration-base) var(--cui-ease-standard);
  }

  .nav-item.active {
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 14%, transparent) 0%,
      color-mix(in srgb, var(--cui-primary) 5%, transparent) 55%,
      transparent 100%
    );
    color: var(--cui-text-primary);
  }

  /* 3px glowing cyan left bar */
  .nav-item.active::before {
    content: '';
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 3px;
    background: linear-gradient(
      180deg,
      var(--cui-primary) 0%,
      color-mix(in srgb, var(--cui-primary) 40%, transparent) 100%
    );
    box-shadow:
      0 0 10px var(--cui-primary),
      2px 0 12px color-mix(in srgb, var(--cui-primary) 30%, transparent);
    pointer-events: none;
  }

  /* Subtle active halftone dot field */
  .nav-item.active::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      circle,
      color-mix(in srgb, var(--cui-primary) 45%, transparent) 1.1px,
      transparent 1.1px
    );
    background-size: 6px 6px;
    pointer-events: none;
    mask-image: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-surface-0) 45%, transparent) 0%,
      transparent 50%
    );
    -webkit-mask-image: linear-gradient(
      to right,
      color-mix(in srgb, var(--cui-surface-0) 45%, transparent) 0%,
      transparent 50%
    );
  }

  .nav-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    flex-shrink: 0;
    opacity: 0.72;
    transition:
      opacity var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    position: relative;
    z-index: 1;
  }

  .nav-item.active .nav-icon {
    opacity: 1;
    color: var(--cui-primary);
  }

  .nav-label {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    position: relative;
    z-index: 1;
  }

  @media (hover: hover) {
    .collapse-btn:hover {
      background: var(--cui-surface-selected);
      border-color: var(--cui-glass-border-active);
      color: var(--cui-primary);
    }

    .nav-item:hover:not(.active) {
      color: var(--cui-primary);
      background: var(--cui-surface-focus);
    }

    .nav-item:hover .nav-icon {
      opacity: 1;
      color: var(--cui-primary);
    }

    .nav-item:hover .nav-hover-particles {
      opacity: 1;
      animation: particles-drift 1.8s linear infinite;
    }

    .logo-container:hover .brand-logo-img {
      animation: logo-breathe 1.5s ease-in-out infinite;
      filter: drop-shadow(0 0 15px color-mix(in srgb, var(--cui-primary) 75%, transparent));
    }
  }

  @keyframes particles-drift {
    0% {
      background-position:
        0 0,
        4px 5px,
        9px 2px;
    }
    to {
      background-position:
        20px 0,
        24px 5px,
        29px 2px;
    }
  }

  @keyframes vertical-scan {
    0% {
      transform: translateY(-100%);
      opacity: 0;
    }
    50% {
      opacity: 1;
    }
    to {
      transform: translateY(100%);
      opacity: 0;
    }
  }

  @keyframes horizontal-sweep {
    0% {
      transform: translate(-100%);
      opacity: 0;
    }
    50% {
      opacity: 1;
    }
    to {
      transform: translate(100%);
      opacity: 0;
    }
  }

  @keyframes logo-flash {
    0% {
      filter: drop-shadow(0 0 0 transparent) brightness(1);
    }
    50% {
      filter: drop-shadow(0 0 20px var(--cui-primary)) brightness(1.4);
    }
    to {
      filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 40%, transparent))
        brightness(1);
    }
  }

  @keyframes logo-breathe {
    0%,
    to {
      filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 40%, transparent));
      transform: scale(1);
    }
    50% {
      filter: drop-shadow(0 0 12px color-mix(in srgb, var(--cui-primary) 60%, transparent));
      transform: scale(1.02);
    }
  }

  /* Mobile slide-in drawer */
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .glass-sidebar {
      display: flex !important;
      position: fixed !important;
      top: 0;
      left: 0;
      bottom: 0;
      width: min(82vw, 320px) !important;
      max-width: 320px;
      height: 100dvh;
      padding-top: env(safe-area-inset-top, 0px);
      padding-bottom: env(safe-area-inset-bottom, 0px);
      padding-left: env(safe-area-inset-left, 0px);
      transform: translateX(-100%);
      transition: transform var(--cui-duration-base) var(--cui-ease-standard);
      z-index: var(--cui-z-overlay, 1000);
    }

    .glass-sidebar.show {
      transform: translateX(0);
    }

    .glass-sidebar.show .sidebar-brand {
      gap: 0.5rem;
      padding-left: 0.75rem;
    }
  }

  @media (min-width: 768px) and (min-height: 501px) {
    .glass-sidebar.show {
      transform: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .glass-sidebar,
    .brand-logo-img,
    .logo-container::before,
    .logo-container::after,
    .nav-hover-particles {
      animation: none !important;
      transition: none !important;
    }
  }
</style>
