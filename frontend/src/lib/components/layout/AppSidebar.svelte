<!-- Lucian UX/UI Prompt #040 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#040 -->
<script lang="ts">
  import { tick } from 'svelte';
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

  let navEl: HTMLElement;
  let listEl: HTMLElement | undefined = $state();
  let hlY = $state(0);
  let hlReady = $state(false);

  function placeHighlight(el: HTMLElement | null) {
    const list = listEl;
    if (!el || !list) return;
    const li = el.closest('li');
    hlY = li
      ? li.offsetTop
      : el.getBoundingClientRect().top - list.getBoundingClientRect().top + list.scrollTop;
  }

  const activeIndex = $derived(navItems.findIndex((item) => isActive(item.href)));

  function handleNavClick(el: HTMLElement) {
    placeHighlight(el);
    closeMobileDrawer();
  }

  $effect(() => {
    // Re-place highlight when route/collapse changes
    void currentRoute;
    void activeIndex;
    void sidebarCollapsed;
    const syncHighlight = () => {
      const active = navEl?.querySelector<HTMLElement>(".u040-it[aria-current='page']");
      if (active) {
        placeHighlight(active);
        if (!hlReady) {
          requestAnimationFrame(() => {
            hlReady = true;
          });
        }
      }
    };
    tick().then(syncHighlight);
    if (typeof document !== 'undefined' && 'fonts' in document) {
      document.fonts.ready.then(syncHighlight);
    }
    if (!listEl || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(syncHighlight);
    ro.observe(listEl);
    return () => ro.disconnect();
  });
</script>

<nav
  class="u040-rail glass-sidebar"
  class:show={sidebarOpen}
  class:collapsed={sidebarCollapsed}
  class:is-wide={!sidebarCollapsed}
  aria-label="Application drawer"
  aria-modal={mobileDrawer && sidebarOpen ? 'true' : undefined}
  role={mobileDrawer && sidebarOpen ? 'dialog' : undefined}
  inert={mobileDrawer && !sidebarOpen}
  bind:this={navEl}
>
  <div class="u040-top">
    {#if sidebarCollapsed && !mobileDrawer}
      <button
        type="button"
        class="brand-btn"
        onclick={toggleSidebar}
        aria-label="Expand sidebar"
        style="cursor:pointer"
      >
        <div class="logo-container">
          <img
            src="/images/flasharr_logo.png"
            class="brand-logo-img"
            width="44"
            height="44"
            alt=""
          />
        </div>
        <div class="u040-brand-info" aria-hidden="true">
          <span class="u040-name">FLASHARR</span>
          <span class="u040-tag">MEDIA SUITE</span>
        </div>
      </button>
    {:else}
      <div class="brand-btn">
        <div class="logo-container">
          <img
            src="/images/flasharr_logo.png"
            class="brand-logo-img"
            width="44"
            height="44"
            alt="Flasharr"
          />
        </div>
        <div class="u040-brand-info">
          <span class="u040-name">FLASHARR</span>
          <span class="u040-tag">MEDIA SUITE</span>
        </div>
      </div>
    {/if}
  </div>

  <button
    class="u040-tog"
    type="button"
    aria-expanded={!sidebarCollapsed}
    aria-label={sidebarCollapsed ? 'Expand menu' : 'Collapse menu'}
    onclick={toggleSidebar}
  >
    <svg viewBox="0 0 16 16"><path d="M6 3.5L10.5 8 6 12.5" /></svg>
  </button>

  <ul class="u040-nav" bind:this={listEl}>
    <li
      class="u040-hl"
      class:is-ready={hlReady}
      class:is-off={activeIndex < 0}
      role="presentation"
      style:--y={`${hlY}px`}
    ></li>
    {#each navItems as item, i (item.href)}
      <li>
        <a
          href={resolve(item.href)}
          class="u040-it"
          class:active={isActive(item.href)}
          aria-current={isActive(item.href) ? 'page' : undefined}
          data-route={item.route}
          title={sidebarCollapsed ? item.label : ''}
          onclick={(e) => {
            const target = e.currentTarget as HTMLElement;
            handleNavClick(target);
          }}
          style:--i={i}
        >
          <span class="material-icons nav-icon" aria-hidden="true">{item.icon}</span>
          <span>{item.label}</span>
        </a>
      </li>
    {/each}
  </ul>

  {#if sidebarOpen && mobileDrawer}
    <button
      class="drawer-close"
      type="button"
      aria-label="Close navigation menu"
      onclick={closeMobileDrawer}
    >
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/if}
</nav>

<style>
  /* --ux-* mapped onto Flasharr Cyber-Dark Elite tokens */
  .u040-rail {
    --rw: var(--cui-sidebar-collapsed-width, 96px);
    --ux-surface-2: var(--cui-surface-2);
    --ux-page: var(--cui-surface-0);
    --ux-ink: var(--cui-text-primary);
    --ux-line: var(--cui-glass-border);
    --ux-accent: var(--cui-primary);
    --ux-grad: linear-gradient(120deg, var(--cui-primary), var(--cui-secondary));
    --ux-ease: var(--cui-ease-standard);
    --ux-ease-out: var(--cui-ease-emphasized);
    --ux-spring: var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
    position: relative;
    flex: none;
    width: var(--rw);
    padding: 12px 10px;
    border-radius: 0;
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    color: var(--ux-ink);
    box-shadow: inset -1px 0 0 var(--ux-line);
    overflow: hidden;
    transition: width 0.45s var(--ux-ease-out);
    display: flex;
    flex-direction: column;
    height: 100dvh;
    z-index: 50;
    border-right: 1px solid var(--cui-glass-border);
  }

  /* Sidebar trailing-edge masked halftone bleed (DESIGN.md) */
  .u040-rail::after {
    content: '';
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: 96px;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 80%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 80%);
    z-index: 0;
  }

  .u040-rail.is-wide {
    --rw: var(--cui-sidebar-width, 280px);
  }

  .u040-top {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 54px;
    margin-bottom: 14px;
    flex-shrink: 0;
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
    margin-left: 10px;
  }

  .u040-rail.collapsed:not(.show) .brand-btn {
    margin-left: 0;
    justify-content: center;
  }

  .logo-container {
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: var(--cui-radius-control, 8px);
    background: radial-gradient(
      circle at 50% 50%,
      color-mix(in srgb, var(--cui-primary) 16%, transparent) 0%,
      transparent 75%
    );
    overflow: hidden;
    display: grid;
    place-items: center;
  }

  .brand-logo-img {
    width: 42px;
    height: 42px;
    filter: brightness(1.35)
      drop-shadow(0 0 10px color-mix(in srgb, var(--cui-primary) 58%, transparent));
    animation: logo-breathe 3s ease-in-out infinite;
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

  .u040-brand-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    opacity: 0;
    max-width: 0;
    overflow: hidden;
    transition:
      opacity var(--cui-duration-base) var(--cui-ease-standard),
      max-width var(--cui-duration-slow) var(--cui-ease-standard);
  }

  .u040-rail.is-wide .u040-brand-info,
  .u040-rail.show .u040-brand-info {
    opacity: 1;
    max-width: 180px;
    transition:
      opacity 0.3s 0.12s var(--cui-ease-standard),
      max-width 0.35s var(--cui-ease-standard);
  }

  .u040-name {
    font-family: var(--cui-font-heading);
    font-size: 15.5px;
    font-weight: 800;
    letter-spacing: 0.14em;
    line-height: 1.1;
    white-space: nowrap;
    background: linear-gradient(135deg, var(--cui-text-primary) 0%, var(--cui-primary) 100%);
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
  }

  .u040-tag {
    font-family: var(--cui-font-mono);
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.2em;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }

  .u040-tog {
    position: absolute;
    right: 0;
    top: 18px;
    width: 28px;
    height: 36px;
    border: 1px solid var(--cui-glass-border);
    border-right: 0;
    padding: 0;
    border-radius: 0;
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    display: grid;
    place-items: center;
    opacity: 0;
    transition:
      opacity var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
    cursor: pointer;
    z-index: 2;
  }

  .u040-tog:hover {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
  }

  .u040-rail:hover .u040-tog,
  .u040-tog:focus-visible,
  .u040-rail.is-wide .u040-tog {
    opacity: 1;
  }

  @media (hover: none) {
    .u040-tog {
      opacity: 1;
    }
  }

  .u040-tog:focus-visible {
    outline: 2px solid var(--ux-accent);
    outline-offset: -2px;
  }

  .u040-tog svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.45s var(--ux-ease-out);
  }

  .u040-rail.is-wide .u040-tog svg {
    transform: rotate(180deg);
  }

  .u040-nav {
    position: relative;
    z-index: 1;
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .u040-hl {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 48px;
    border-radius: var(--cui-radius-control, 8px);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 18%, transparent),
      color-mix(in srgb, var(--cui-primary) 4%, transparent)
    );
    box-shadow:
      inset 0 0 0 1px color-mix(in srgb, var(--cui-primary) 28%, transparent),
      var(--cui-glow-primary);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    transform: translateY(var(--y, 0));
    transition: opacity var(--cui-duration-fast) var(--cui-ease-standard);
    pointer-events: none;
    overflow: hidden;
  }

  .u040-hl.is-ready {
    transition:
      transform 0.48s var(--ux-spring),
      opacity var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u040-hl.is-off {
    opacity: 0;
  }

  /* 3px gradient left connector + outer glow */
  .u040-hl::before {
    content: '';
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 3px;
    border-radius: 0;
    background: var(--ux-grad);
    box-shadow: 0 0 10px color-mix(in srgb, var(--cui-primary) 75%, transparent);
  }

  /* Halftone bleed masked to trailing edge on active highlight */
  .u040-hl::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.08;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .u040-it {
    position: relative;
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    height: 48px;
    padding: 0 14px 0 16px;
    border: 0;
    border-radius: var(--cui-radius-control, 8px);
    background: none;
    color: var(--cui-text-secondary);
    text-align: left;
    text-decoration: none;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
    font-size: var(--cui-text-sm);
    font-weight: 600;
    cursor: pointer;
  }

  .u040-rail.collapsed:not(.show) .u040-it {
    padding: 0 0 0 27px;
  }

  .u040-it:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .u040-it[aria-current='page'] {
    color: var(--cui-primary);
    background: transparent;
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .u040-it:hover .nav-icon,
  .u040-it[aria-current='page'] .nav-icon {
    color: var(--cui-primary);
    opacity: 1;
  }

  .u040-it:focus-visible {
    outline: 2px solid var(--ux-accent);
    outline-offset: -2px;
  }

  .u040-it .nav-icon {
    width: 22px;
    height: 22px;
    flex: none;
    font-size: 22px;
    line-height: 22px;
    text-align: center;
    color: var(--cui-text-tertiary);
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u040-it span:not(.nav-icon) {
    white-space: nowrap;
    opacity: 0;
    transform: translateX(-8px);
    transition:
      opacity var(--cui-duration-fast) var(--ux-ease),
      transform var(--cui-duration-slow) var(--ux-ease);
  }

  .u040-rail.is-wide .u040-it span:not(.nav-icon) {
    opacity: 1;
    transform: none;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.45s var(--ux-ease-out);
    transition-delay: calc(0.08s + var(--i, 0) * 28ms);
  }

  .drawer-close {
    position: absolute;
    top: 12px;
    right: 12px;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    display: grid;
    place-items: center;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: 0;
    color: var(--cui-primary);
    cursor: pointer;
    z-index: 10;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .drawer-close:hover {
    background: var(--cui-surface-active);
    border-color: var(--cui-glass-border-active);
  }

  .drawer-close:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  /* Mobile drawer override */
  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .u040-rail {
      position: fixed !important;
      top: 0;
      left: 0;
      bottom: 0;
      width: min(82vw, 320px) !important;
      max-width: 320px;
      height: 100dvh;
      padding-top: max(12px, env(safe-area-inset-top, 0px));
      padding-bottom: max(12px, env(safe-area-inset-bottom, 0px));
      transform: translate(-100%);
      transition: transform var(--cui-duration-base) var(--cui-ease-standard);
      z-index: var(--cui-z-overlay, 1000);
      border-radius: 0;
    }

    .u040-rail.show {
      transform: translate(0);
    }

    .u040-rail.show .u040-name {
      opacity: 1;
      max-width: 180px;
    }

    .u040-rail.show .u040-it {
      padding: 0 14px 0 16px;
    }

    .u040-rail.show .u040-it span:not(.nav-icon) {
      opacity: 1;
      transform: none;
    }

    .u040-tog {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u040-rail,
    .u040-hl,
    .u040-it span:not(.nav-icon),
    .u040-name,
    .u040-tog svg,
    .brand-logo-img {
      animation: none !important;
      transition-duration: 0.01ms !important;
    }
  }
</style>
