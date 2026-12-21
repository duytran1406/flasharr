<script lang="ts">
  import '../app.css';
  import type { Snippet } from 'svelte';
  import { page } from '$app/stores';
  import { beforeNavigate, afterNavigate, goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { onMount, onDestroy } from 'svelte';
  import { SlidersHorizontal } from 'lucide-svelte';
  import { animate } from '$lib/animations';
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  import { downloadStore, engineStats, formatSpeed } from '$lib/stores/downloads.svelte';
  import { systemStore } from '$lib/stores/system';
  import { theme } from '$lib/stores/theme';
  import { ui } from '$lib/stores/ui.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { settingsStore } from '$lib/stores/settings';
  import { accountStore } from '$lib/stores/account.svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import IntroOverlay from '$lib/components/ui/IntroOverlay.svelte';
  import AuthGate from '$lib/components/AuthGate.svelte';
  import AppSidebar from '$lib/components/layout/AppSidebar.svelte';
  import AppViewport from '$lib/components/layout/AppViewport.svelte';
  import { LIBRARY_OPS_ITEMS, NAV_ITEMS, viewNameFor } from '$lib/components/layout/navigation';
  import MobileNav from '$lib/components/MobileNav.svelte';
  import AccountWarningModal from '$lib/components/AccountWarningModal.svelte';
  import AddDownloadModal from '$lib/components/AddDownloadModal.svelte';
  import SmartSearchModal from '$lib/components/SmartSearchModal.svelte';
  import SmartGrabModal from '$lib/components/SmartGrabModal.svelte';
  import Toasts from '$lib/components/Toasts.svelte';

  interface Props {
    children: Snippet;
  }

  let { children }: Props = $props();

  let sidebarOpen = $state(false);
  let sidebarCollapsed = $state(false);
  let userToggledSidebar = false;
  let viewContainerEl: HTMLDivElement | undefined = $state();
  let opsSubnavLinksEl: HTMLDivElement | undefined = $state();
  let opsFadeStart = $state(false);
  let opsFadeEnd = $state(false);

  // Account VIP warning modal
  let showAccountWarn = $state(false);
  let isAccountVip = $derived(accountStore.isVip);

  let showIntro = $derived(ui.showIntro);

  let stats = $derived($engineStats);
  let globalSpeed = $derived(formatSpeed(stats.total_speed));
  let activeCount = $derived(stats.active_downloads);

  let currentRoute = $derived($page.url.pathname);
  let isAuthenticated = $derived(!!authStore.session?.authenticated);
  let isSessionActive = $derived(isAuthenticated && !authStore.loggingOut);

  /** Element focused before the mobile drawer opened (restored on close). */
  let drawerReturnFocus: HTMLElement | null = null;
  let mobileDrawer = $state(false);

  const navItems = NAV_ITEMS;
  const libraryOpsItems = LIBRARY_OPS_ITEMS;

  let showLibraryOpsNav = $derived(currentRoute === '/arr' || currentRoute.startsWith('/arr/'));

  let viewName = $derived(viewNameFor(currentRoute));

  function isActive(href: string): boolean {
    if (href === '/') return currentRoute === '/';
    if (href === '/arr/wanted') {
      return currentRoute === '/arr' || currentRoute.startsWith('/arr/');
    }
    if (href === '/library') {
      return (
        currentRoute === '/library' ||
        currentRoute.startsWith('/library/') ||
        currentRoute.startsWith('/collection/')
      );
    }
    return currentRoute === href || currentRoute.startsWith(`${href}/`);
  }

  function setSidebarCollapsed(next: boolean) {
    sidebarCollapsed = next;
    if (typeof document !== 'undefined') {
      document.body.classList.toggle('sidebar-collapsed', next);
    }
  }

  function toggleSidebar() {
    userToggledSidebar = true;
    setSidebarCollapsed(!sidebarCollapsed);
  }

  function updateOpsSubnavFade() {
    const el = opsSubnavLinksEl;
    if (!el) {
      opsFadeStart = false;
      opsFadeEnd = false;
      return;
    }
    const maxScroll = el.scrollWidth - el.clientWidth;
    opsFadeStart = el.scrollLeft > 4;
    opsFadeEnd = maxScroll - el.scrollLeft > 4;
  }

  $effect(() => {
    void currentRoute;
    if (!showLibraryOpsNav || !opsSubnavLinksEl) return;
    queueMicrotask(() => {
      const activeEl = opsSubnavLinksEl?.querySelector<HTMLElement>('.ops-subnav-link.active');
      activeEl?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      updateOpsSubnavFade();
    });
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => updateOpsSubnavFade());
    ro.observe(opsSubnavLinksEl);
    return () => ro.disconnect();
  });

  function closeMobileDrawer() {
    sidebarOpen = false;
    const trigger = drawerReturnFocus;
    drawerReturnFocus = null;
    queueMicrotask(() => trigger?.focus({ preventScroll: true }));
  }

  function openMobileDrawer() {
    drawerReturnFocus = document.activeElement as HTMLElement | null;
    sidebarOpen = true;
    queueMicrotask(() =>
      document.querySelector<HTMLElement>('.glass-sidebar.show .drawer-close')?.focus(),
    );
  }

  function syncMobileDrawer() {
    // Same breakpoint as the CSS: phones and short landscape touch screens
    mobileDrawer = matchMedia(
      '(max-width: 767px), (pointer: coarse) and (max-height: 500px)',
    ).matches;
    if (!mobileDrawer) sidebarOpen = false;
  }

  function isSetupDismissed(): boolean {
    try {
      return (
        sessionStorage.getItem('flasharr_setup_dismissed') === '1' ||
        localStorage.getItem('flasharr_setup_dismissed') === '1'
      );
    } catch {
      return false;
    }
  }

  /** IntroOverlay asks where to go once the intro has played. */
  async function resolveStartRoute(): Promise<string> {
    if (currentRoute.startsWith('/setup')) return '/setup';
    if (isSetupDismissed()) return '/';
    return (await settingsStore.hasAccounts()) ? '/' : '/setup';
  }

  let runtimeStarted = false;
  let runtimeFetchTimer: ReturnType<typeof setTimeout> | null = null;
  let routingToSetup = $state(false);

  function canRunAuthenticatedInit(): boolean {
    return !!authStore.session?.authenticated && !authStore.loggingOut;
  }

  async function startAppRuntime() {
    if (runtimeStarted || !canRunAuthenticatedInit()) return;
    runtimeStarted = true;

    systemStore.ensureRealtimeStatusSync();
    downloadStore.initWebSocket();
    systemStore.initIntegrationStatusSync();

    try {
      if (!canRunAuthenticatedInit()) return;
      await systemStore.refreshIntegrationState();
    } catch {
      // best-effort initial load
    }
    try {
      if (!canRunAuthenticatedInit()) return;
      await settingsStore.fetchSettings();
    } catch {
      // best-effort initial load
    }
    try {
      if (!canRunAuthenticatedInit()) return;
      await accountStore.load();
      if (
        canRunAuthenticatedInit() &&
        accountStore.primary &&
        !accountStore.isVip &&
        !sessionStorage.getItem('vip-warn-dismissed')
      ) {
        showAccountWarn = true;
      }
    } catch {
      // best-effort initial load
    }

    if (!canRunAuthenticatedInit()) return;
    if (runtimeFetchTimer) clearTimeout(runtimeFetchTimer);
    runtimeFetchTimer = setTimeout(async () => {
      runtimeFetchTimer = null;
      if (!canRunAuthenticatedInit()) return;
      try {
        await downloadStore.fetchAll();
      } catch {
        // best-effort initial load
      }
    }, 100);
  }

  /** Runs when the intro finishes: kick off background initialisation. */
  async function handleIntroComplete(destination: string) {
    theme.init();

    if (destination === '/setup') {
      routingToSetup = true;
      try {
        await goto(resolve('/setup'));
      } finally {
        routingToSetup = false;
      }
      return;
    }

    await startAppRuntime();
  }

  $effect(() => {
    if (!isSessionActive) {
      runtimeStarted = false;
      if (runtimeFetchTimer) {
        clearTimeout(runtimeFetchTimer);
        runtimeFetchTimer = null;
      }
      return;
    }
    if (!showIntro && !routingToSetup && !currentRoute.startsWith('/setup') && !runtimeStarted) {
      void startAppRuntime();
    }
  });

  // Subtle route-change entrance animation (skipped under prefers-reduced-motion)
  afterNavigate(() => {
    if (
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    ) {
      return;
    }
    const wrapper = viewContainerEl?.querySelector<HTMLElement>('.transition-wrapper');
    if (wrapper) {
      animate(wrapper, {
        opacity: [0, 1],
        translateY: [10, 0],
        duration: 240,
        ease: 'outQuad',
        onComplete: () => {
          wrapper.style.removeProperty('transform');
        },
      });
    }
  });

  onMount(() => {
    authStore.refresh();
    ui.startIntroSequence();

    const drawerQuery = matchMedia('(max-width: 767px), (pointer: coarse) and (max-height: 500px)');
    const compactRailQuery = matchMedia('(min-width: 768px) and (max-width: 1120px)');
    const onDrawerQueryChange = () => {
      syncMobileDrawer();
      onCompactRailChange();
    };
    const onCompactRailChange = () => {
      if (!userToggledSidebar && !drawerQuery.matches) {
        setSidebarCollapsed(compactRailQuery.matches);
      }
    };
    onDrawerQueryChange();
    drawerQuery.addEventListener('change', onDrawerQueryChange);
    compactRailQuery.addEventListener('change', onCompactRailChange);

    function handleKeydown(e: KeyboardEvent) {
      // Mobile drawer: Escape closes, Tab is trapped inside the drawer
      if (sidebarOpen && e.key === 'Escape') {
        e.preventDefault();
        closeMobileDrawer();
        return;
      }
      if (sidebarOpen && e.key === 'Tab') {
        const focusable = [
          ...document.querySelectorAll<HTMLElement>(
            '.glass-sidebar.show a[href]:not([tabindex="-1"]), .glass-sidebar.show button:not([disabled]):not([tabindex="-1"])',
          ),
        ].filter((el) => el.getClientRects().length > 0);
        if (!focusable.length) return;
        const first = focusable[0];
        const last = focusable.at(-1)!;
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }

      // Add Download modal shortcut (Ctrl+N / Cmd+N)
      if ((e.ctrlKey || e.metaKey) && e.key === 'n') {
        e.preventDefault();
        if (sidebarOpen) closeMobileDrawer();
        ui.openAddDownload();
      }
    }
    window.addEventListener('keydown', handleKeydown);

    return () => {
      window.removeEventListener('keydown', handleKeydown);
      drawerQuery.removeEventListener('change', onDrawerQueryChange);
      compactRailQuery.removeEventListener('change', onCompactRailChange);
    };
  });

  // Clear the dynamic header on route change to prevent "ghost" headers
  beforeNavigate(({ to }) => {
    if (to?.url.pathname === currentRoute) return;
    pageHeader.set(null);
  });

  onDestroy(() => {
    if (runtimeFetchTimer) {
      clearTimeout(runtimeFetchTimer);
      runtimeFetchTimer = null;
    }
    systemStore.stopIntegrationStatusSync();
  });
</script>

<svelte:head>
  <link rel="preconnect" href="https://fonts.googleapis.com" />
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin="anonymous" />
  <link
    href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&family=Outfit:wght@600;700;800;900&family=JetBrains+Mono:wght@400;500;600;700;800&display=swap"
    rel="stylesheet"
  />
  <link href="https://fonts.googleapis.com/icon?family=Material+Icons" rel="stylesheet" />
  <title>Flasharr</title>
</svelte:head>

{#if authStore.loading}
  <div class="auth-loading">Loading Flasharr…</div>
{:else if !isAuthenticated}
  <AuthGate />
{:else}
  <!-- Global intro animation during initial loading -->
  {#if showIntro}
    <IntroOverlay checkConfig={resolveStartRoute} onComplete={handleIntroComplete} />
  {/if}

  <div class="app-shell" class:hidden={showIntro}>
    {#if !currentRoute.startsWith('/setup')}
      <a class="skip-to-main" href="#main-content" inert={sidebarOpen}>Skip to main content</a>
      <AppSidebar
        {navItems}
        {currentRoute}
        {sidebarOpen}
        {mobileDrawer}
        {sidebarCollapsed}
        {isActive}
        {toggleSidebar}
        {closeMobileDrawer}
      />
      {#snippet viewportContent()}
        {#if showLibraryOpsNav}
          <nav class="ops-subnav" aria-label="Automation and Library Operations">
            <div class="ops-subnav-brand">
              <SlidersHorizontal size={15} aria-hidden="true" />
              <span>Automation / Library Ops</span>
            </div>
            <div
              class="ops-subnav-links"
              class:fade-start={opsFadeStart}
              class:fade-end={opsFadeEnd}
              bind:this={opsSubnavLinksEl}
              onscroll={updateOpsSubnavFade}
            >
              {#each libraryOpsItems as item (item.href)}
                <a
                  href={resolve(item.href)}
                  class="ops-subnav-link"
                  class:active={currentRoute === item.href ||
                    currentRoute.startsWith(`${item.href}/`)}
                  aria-current={currentRoute === item.href ||
                  currentRoute.startsWith(`${item.href}/`)
                    ? 'page'
                    : undefined}
                >
                  <ShellIcon name={item.icon} size={15} />
                  <span>{item.label}</span>
                </a>
              {/each}
            </div>
          </nav>
        {/if}
        {@render children()}
      {/snippet}
      <AppViewport
        children={viewportContent}
        {currentRoute}
        {viewName}
        {globalSpeed}
        {activeCount}
        {openMobileDrawer}
        inert={sidebarOpen}
        bind:viewContainerEl
      />
    {:else}
      <!-- Setup route renders without the app shell -->
      {@render children()}
    {/if}
  </div>

  <!-- Mobile drawer backdrop -->
  {#if !currentRoute.startsWith('/setup') && sidebarOpen}
    <div class="mobile-drawer-overlay active" onclick={closeMobileDrawer} aria-hidden="true"></div>
  {/if}

  {#if !currentRoute.startsWith('/setup')}
    <MobileNav inert={sidebarOpen} onMore={openMobileDrawer} />
  {/if}

  {#if !currentRoute.startsWith('/setup') && showAccountWarn && !isAccountVip}
    <AccountWarningModal
      onDismiss={() => {
        showAccountWarn = false;
        sessionStorage.setItem('vip-warn-dismissed', '1');
      }}
    />
  {/if}

  <AddDownloadModal bind:isOpen={ui.addDownloadModalOpen} />
  <SmartSearchModal />
  <SmartGrabModal />
  <Toasts />
{/if}

<style>
  .auth-loading {
    min-height: 100vh;
    min-height: 100dvh;
    display: grid;
    place-items: center;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
    background: var(--cui-surface-0);
  }

  .app-shell.hidden {
    opacity: 0;
    pointer-events: none;
  }

  .skip-to-main {
    position: fixed;
    top: var(--cui-space-xs);
    inset-inline-start: var(--cui-space-sm);
    z-index: var(--cui-z-modal);
    padding: 0.55rem 0.9rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-primary);
    background: var(--cui-surface-0);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    text-decoration: none;
    transform: translateY(-200%);
    transition: transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .skip-to-main:focus,
  .skip-to-main:focus-visible {
    transform: translateY(0);
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .ops-subnav {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border-bottom: 1px solid var(--cui-glass-border);
    border-radius: 0;
    flex-shrink: 0;
    overflow: hidden;
  }

  .ops-subnav::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .ops-subnav-brand {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }

  .ops-subnav-brand :global(svg) {
    color: var(--cui-primary);
  }

  .ops-subnav-links {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    height: 38px;
    padding: 4px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    overflow-x: auto;
    max-width: 100%;
    scrollbar-width: none;
    scroll-padding-inline: 24px;
  }

  .ops-subnav-links.fade-end:not(.fade-start) {
    mask-image: linear-gradient(to right, black 0%, black calc(100% - 28px), transparent 100%);
    -webkit-mask-image: linear-gradient(
      to right,
      black 0%,
      black calc(100% - 28px),
      transparent 100%
    );
  }

  .ops-subnav-links.fade-start:not(.fade-end) {
    mask-image: linear-gradient(to right, transparent 0%, black 28px, black 100%);
    -webkit-mask-image: linear-gradient(to right, transparent 0%, black 28px, black 100%);
  }

  .ops-subnav-links.fade-start.fade-end {
    mask-image: linear-gradient(
      to right,
      transparent 0%,
      black 28px,
      black calc(100% - 28px),
      transparent 100%
    );
    -webkit-mask-image: linear-gradient(
      to right,
      transparent 0%,
      black 28px,
      black calc(100% - 28px),
      transparent 100%
    );
  }

  @supports not (scrollbar-width: none) {
    .ops-subnav-links::-webkit-scrollbar {
      display: none;
    }
  }

  .ops-subnav-link {
    position: relative;
    z-index: 1;
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 0.35rem;
    height: 30px;
    min-height: 30px;
    padding: 0 0.72rem;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm, 6px);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    text-decoration: none;
    white-space: nowrap;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .ops-subnav-link:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  @media (hover: hover) {
    .ops-subnav-link:hover:not(.active) {
      color: var(--cui-text-primary);
      background: var(--cui-surface-hover);
    }
  }

  .ops-subnav-link.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
    box-shadow:
      0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 15%, transparent);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 45%, transparent);
  }

  @media (pointer: coarse) {
    .ops-subnav-links {
      height: auto;
      min-height: var(--cui-touch-min);
    }

    .ops-subnav-link {
      height: auto;
      min-height: var(--cui-touch-min);
    }
  }

  .mobile-drawer-overlay {
    position: fixed;
    inset: 0;
    background: color-mix(in srgb, var(--cui-surface-0) 78%, transparent);
    backdrop-filter: blur(4px);
    -webkit-backdrop-filter: blur(4px);
    z-index: var(--z-mobile-overlay, 999);
    display: none;
    border: none;
    cursor: pointer;
  }

  .mobile-drawer-overlay.active {
    display: block;
  }

  @media (min-width: 768px) and (min-height: 501px) {
    .mobile-drawer-overlay {
      display: none !important;
    }
  }
</style>
