<script lang="ts">
  /**
   * The app shell on the new API (task M1-10).
   *
   * On load: capabilities and the auth phase. Setup needed → the setup wizard;
   * no session → the login form; otherwise the shell. Each page whose feature the
   * server does not offer renders `NotInThisBuild`, so its code never runs and no
   * request reaches an endpoint this build does not have. Live updates come over
   * one WebSocket (`lib/api/socket.ts`); nothing refreshes on focus or on a timer.
   */
  import '../app.css';
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { beforeNavigate, afterNavigate } from '$app/navigation';
  import { animate, animeStagger } from '$lib/animations';
  import { configureClient } from '$lib/api/client';
  import { featureForPath } from '$lib/features';
  import { authStore } from '$lib/stores/auth.svelte';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import { settingsStore } from '$lib/stores/settings.svelte';
  import { theme } from '$lib/stores/theme';
  import { Button } from '@media-set/core-ui';
  import AuthGate from '$lib/components/AuthGate.svelte';
  import AppSidebar from '$lib/components/layout/AppSidebar.svelte';
  import AppViewport from '$lib/components/layout/AppViewport.svelte';
  import MobileNav from '$lib/components/MobileNav.svelte';
  import SetupWizard from '$lib/components/setup/SetupWizard.svelte';
  import Toasts from '$lib/components/Toasts.svelte';
  import NotInThisBuild from '$lib/components/ui/NotInThisBuild.svelte';
  import { NAV_ITEMS, viewNameFor } from '$lib/components/layout/navigation';
  import SearchHost from '$lib/components/search/SearchHost.svelte';

  interface Props {
    children: Snippet;
  }

  let { children }: Props = $props();

  let sidebarOpen = $state(false);
  let sidebarCollapsed = $state(false);
  let viewContainerEl: HTMLDivElement | undefined = $state();
  let mobileDrawer = $state(false);
  /** Element focused before the mobile drawer opened (restored on close). */
  let drawerReturnFocus: HTMLElement | null = null;

  const currentRoute = $derived(page.url.pathname);
  const viewName = $derived(viewNameFor(currentRoute));
  const required = $derived(featureForPath(currentRoute));
  const pageAvailable = $derived(!required || capabilities.has(required.feature));

  function isActive(href: string): boolean {
    if (href === '/') return currentRoute === '/';
    return currentRoute.startsWith(href);
  }

  function toggleSidebar() {
    sidebarCollapsed = !sidebarCollapsed;
    document.body.classList.toggle('sidebar-collapsed', sidebarCollapsed);
  }

  function closeMobileDrawer() {
    sidebarOpen = false;
    queueMicrotask(() => drawerReturnFocus?.focus());
  }

  function openMobileDrawer() {
    drawerReturnFocus = document.activeElement as HTMLElement | null;
    sidebarOpen = true;
    queueMicrotask(() =>
      document.querySelector<HTMLElement>('.glass-sidebar.show .drawer-close')?.focus(),
    );
  }

  async function start() {
    await Promise.all([capabilities.load().catch(() => {}), authStore.init()]);
  }

  // Live updates while signed in; the socket closes when the last topic is released.
  $effect(() => {
    if (authStore.phase !== 'ready') return;
    settingsStore.start();
    pluginsStore.start();
    return () => {
      settingsStore.stop();
      pluginsStore.stop();
    };
  });

  afterNavigate(() => {
    const wrapper = viewContainerEl?.querySelector('.transition-wrapper');
    if (wrapper) {
      animate(wrapper, { opacity: [0, 1], translateY: [12, 0], duration: 350, ease: 'outQuad' });
    }
  });

  // Clear a page's header content on route change to prevent "ghost" headers.
  beforeNavigate(({ to }) => {
    if (to?.url.pathname === currentRoute) return;
    const headerContainer = document.getElementById('header-dynamic-content');
    if (headerContainer) headerContainer.innerHTML = '';
  });

  onMount(() => {
    theme.init();
    configureClient({ onSessionRequired: () => authStore.sessionExpired() });
    void start();

    const drawerQuery = matchMedia('(max-width: 767px), (pointer: coarse) and (max-height: 500px)');
    const syncDrawer = () => {
      mobileDrawer = drawerQuery.matches;
      if (!mobileDrawer) sidebarOpen = false;
    };
    syncDrawer();
    drawerQuery.addEventListener('change', syncDrawer);

    requestAnimationFrame(() => {
      const links = Array.from(document.querySelectorAll<HTMLElement>('.nav-links .nav-item'));
      if (links.length === 0) return;
      links.forEach((el) => (el.style.opacity = '0'));
      animate(links, {
        opacity: [0, 1],
        translateX: [-20, 0],
        duration: 400,
        delay: animeStagger(50, { start: 300 }),
        ease: 'outCubic',
      });
    });

    function trapDrawerFocus(event: KeyboardEvent) {
      if (!sidebarOpen) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        closeMobileDrawer();
        return;
      }
      if (event.key !== 'Tab') return;
      const focusable = [
        ...document.querySelectorAll<HTMLElement>(
          '.glass-sidebar.show a[href]:not([tabindex="-1"]), .glass-sidebar.show button:not([disabled]):not([tabindex="-1"])',
        ),
      ].filter((el) => el.getClientRects().length > 0);
      const first = focusable[0];
      const last = focusable.at(-1);
      if (!first || !last) return;
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }
    window.addEventListener('keydown', trapDrawerFocus);

    return () => {
      window.removeEventListener('keydown', trapDrawerFocus);
      drawerQuery.removeEventListener('change', syncDrawer);
    };
  });
</script>

<svelte:head>
  <link rel="preconnect" href="https://fonts.googleapis.com" />
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin="anonymous" />
  <link
    href="https://fonts.googleapis.com/css2?family=Inter:wght@300;400;500;600;700&family=Outfit:wght@400;600;700&family=JetBrains+Mono:wght@400;500&display=swap"
    rel="stylesheet"
  />
  <link href="https://fonts.googleapis.com/icon?family=Material+Icons" rel="stylesheet" />
  <title>Flasharr</title>
</svelte:head>

{#snippet content()}
  {#if pageAvailable}
    {@render children()}
  {:else if required}
    <NotInThisBuild label={required.label} />
  {/if}
{/snippet}

{#if authStore.phase === 'loading'}
  <div class="auth-loading">Loading Flasharr…</div>
{:else if authStore.phase === 'unreachable'}
  <div class="auth-loading">
    <p>{authStore.error ?? 'The server could not be reached.'}</p>
    <Button variant="secondary" icon="refresh" onclick={start}>Try again</Button>
  </div>
{:else if authStore.phase === 'setup'}
  <SetupWizard />
{:else if authStore.phase === 'login'}
  <AuthGate />
{:else}
  <div class="app-shell">
    <AppSidebar
      navItems={NAV_ITEMS}
      {currentRoute}
      {sidebarOpen}
      {mobileDrawer}
      {sidebarCollapsed}
      {isActive}
      {toggleSidebar}
      {closeMobileDrawer}
    />
    <AppViewport
      children={content}
      {currentRoute}
      {viewName}
      {openMobileDrawer}
      inert={sidebarOpen}
      bind:viewContainerEl
    />
  </div>

  {#if sidebarOpen}
    <div class="mobile-drawer-overlay active" onclick={closeMobileDrawer} aria-hidden="true"></div>
  {/if}

  <MobileNav inert={sidebarOpen} onMore={openMobileDrawer} />
  <Toasts />
  <SearchHost />
{/if}

<style>
  .auth-loading {
    min-height: 100vh;
    min-height: 100dvh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1rem;
    color: var(--cui-text-secondary);
    background: var(--cui-surface-0, #071018);
  }

  .mobile-drawer-overlay {
    position: fixed;
    inset: 0;
    background: #00000080;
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
