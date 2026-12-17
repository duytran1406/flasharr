<script lang="ts">
  import '../app.css';
  import type { Snippet } from 'svelte';
  import { page } from '$app/stores';
  import { beforeNavigate, afterNavigate, goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { onMount, onDestroy } from 'svelte';
  import { animate, animeStagger } from '$lib/animations';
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
  let viewContainerEl: HTMLDivElement | undefined = $state();

  // Account VIP warning modal
  let showAccountWarn = $state(false);
  let isAccountVip = $derived(accountStore.isVip);

  let showIntro = $derived(ui.showIntro);

  let stats = $derived($engineStats);
  let globalSpeed = $derived(formatSpeed(stats.total_speed));
  let activeCount = $derived(stats.active_downloads);

  let currentRoute = $derived($page.url.pathname);
  let isAuthenticated = $derived(!!authStore.session?.authenticated);

  /** Element focused before the mobile drawer opened (restored on close). */
  let drawerReturnFocus: HTMLElement | null = null;
  let mobileDrawer = $state(false);

  const navItems = [
    { href: '/', label: 'Dashboard', icon: 'dashboard', route: 'dashboard' },
    {
      href: '/discover',
      label: 'Discover',
      icon: 'movie_filter',
      route: 'discover',
    },
    {
      href: '/search',
      label: 'Smart Search',
      icon: 'search',
      route: 'search',
    },
    {
      href: '/library',
      label: 'Library',
      icon: 'video_library',
      route: 'library',
    },
    {
      href: '/arr/wanted',
      label: 'Library Ops',
      icon: 'tune',
      route: 'arr',
    },
    {
      href: '/calendar',
      label: 'Calendar',
      icon: 'calendar_month',
      route: 'calendar',
    },
    {
      href: '/downloads',
      label: 'Downloads',
      icon: 'cloud_download',
      route: 'downloads',
    },
    {
      href: '/settings',
      label: 'Settings',
      icon: 'settings_suggest',
      route: 'settings',
    },
  ];

  const libraryOpsItems = [
    { href: '/arr/wanted', label: 'Wanted', icon: 'playlist_add_check' },
    { href: '/arr/queue', label: 'Queue', icon: 'queue' },
    { href: '/arr/history', label: 'History', icon: 'history' },
    { href: '/arr/blocklist', label: 'Blocklist', icon: 'block' },
    { href: '/arr/tasks', label: 'Tasks', icon: 'schedule' },
    { href: '/arr/settings', label: 'Settings', icon: 'settings' },
  ] as const;

  let showLibraryOpsNav = $derived(
    currentRoute === '/arr' ||
      currentRoute.startsWith('/arr/') ||
      currentRoute === '/library' ||
      currentRoute.startsWith('/library/'),
  );

  // Compute data-view from route for CSS targeting
  function getViewName(path: string): string {
    if (path === '/') return 'dashboard';
    if (path.startsWith('/tv/')) return 'media/tv';
    if (path.startsWith('/movie/')) return 'media/movie';
    if (path.startsWith('/collection/')) return 'collection/' + path.split('/')[2];
    return path.split('/')[1] || 'dashboard';
  }
  let viewName = $derived(getViewName(currentRoute));

  function isActive(href: string): boolean {
    if (href === '/') return currentRoute === '/';
    if (href === '/arr/wanted') {
      return currentRoute === '/arr' || currentRoute.startsWith('/arr/');
    }
    return currentRoute === href || currentRoute.startsWith(`${href}/`);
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
  let routingToSetup = $state(false);

  async function startAppRuntime() {
    if (runtimeStarted) return;
    runtimeStarted = true;

    systemStore.ensureRealtimeStatusSync();
    downloadStore.initWebSocket();
    systemStore.initIntegrationStatusSync();

    try {
      await systemStore.refreshIntegrationState();
    } catch {
      // best-effort initial load
    }
    try {
      await settingsStore.fetchSettings();
    } catch {
      // best-effort initial load
    }
    try {
      await accountStore.load();
      if (
        accountStore.primary &&
        !accountStore.isVip &&
        !sessionStorage.getItem('vip-warn-dismissed')
      ) {
        showAccountWarn = true;
      }
    } catch {
      // best-effort initial load
    }

    setTimeout(async () => {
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
    if (
      isAuthenticated &&
      !showIntro &&
      !routingToSetup &&
      !currentRoute.startsWith('/setup') &&
      !runtimeStarted
    ) {
      void startAppRuntime();
    }
  });

  // Animate page content on route change
  afterNavigate(() => {
    const wrapper = viewContainerEl?.querySelector('.transition-wrapper');
    if (wrapper) {
      animate(wrapper, {
        opacity: [0, 1],
        translateY: [12, 0],
        duration: 350,
        ease: 'outQuad',
      });
    }
  });

  onMount(() => {
    authStore.refresh();
    ui.startIntroSequence();

    const drawerQuery = matchMedia('(max-width: 767px), (pointer: coarse) and (max-height: 500px)');
    const onDrawerQueryChange = () => syncMobileDrawer();
    onDrawerQueryChange();
    drawerQuery.addEventListener('change', onDrawerQueryChange);

    // Animate sidebar nav items with stagger
    requestAnimationFrame(() => {
      const navLinks = document.querySelectorAll<HTMLElement>('.nav-links .nav-item');
      if (navLinks.length) {
        navLinks.forEach((el) => (el.style.opacity = '0'));
        animate(Array.from(navLinks), {
          opacity: [0, 1],
          translateX: [-20, 0],
          duration: 400,
          delay: animeStagger(50, { start: 300 }),
          ease: 'outCubic',
        });
      }
    });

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
        ui.openAddDownload();
      }
    }
    window.addEventListener('keydown', handleKeydown);

    return () => {
      window.removeEventListener('keydown', handleKeydown);
      drawerQuery.removeEventListener('change', onDrawerQueryChange);
    };
  });

  // Clear the dynamic header on route change to prevent "ghost" headers
  beforeNavigate(({ to }) => {
    if (to?.url.pathname === currentRoute) return;
    pageHeader.set(null);
  });

  onDestroy(() => {
    systemStore.stopIntegrationStatusSync();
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
              <span class="material-icons" aria-hidden="true">tune</span>
              <span>Automation / Library Ops</span>
            </div>
            <div class="ops-subnav-links">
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
                  <span class="material-icons" aria-hidden="true">{item.icon}</span>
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
    color: var(--cui-text-secondary);
    background: var(--cui-surface-0);
  }

  .app-shell.hidden {
    opacity: 0;
    pointer-events: none;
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
    border-bottom: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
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

  .ops-subnav-brand .material-icons {
    font-size: 1rem;
    color: var(--cui-primary);
  }

  .ops-subnav-links {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    overflow-x: auto;
    max-width: 100%;
  }

  .ops-subnav-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 36px;
    padding: 0 var(--cui-space-sm);
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    text-decoration: none;
    white-space: nowrap;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .ops-subnav-link .material-icons {
    font-size: 0.95rem;
  }

  .ops-subnav-link:hover,
  .ops-subnav-link.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border-color: var(--cui-glass-border-active);
  }

  .ops-subnav-link.active {
    box-shadow: var(--cui-glow-primary);
  }

  .mobile-drawer-overlay {
    position: fixed;
    inset: 0;
    background: color-mix(in srgb, var(--cui-surface-0) 75%, transparent);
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
