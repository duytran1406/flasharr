<script lang="ts">
  import '../app.css';
  import type { Snippet } from 'svelte';
  import { page } from '$app/stores';
  import { beforeNavigate, goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { onMount, onDestroy, tick } from 'svelte';
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  import TabIndicator from '$lib/components/ui/TabIndicator.svelte';
  import { downloadStore, engineStats, formatSpeed } from '$lib/stores/downloads.svelte';
  import { systemStore } from '$lib/stores/system';
  import { theme } from '$lib/stores/theme';
  import { ui } from '$lib/stores/ui.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { settingsStore } from '$lib/stores/settings';
  import { accountStore } from '$lib/stores/account.svelte';
  import { authStore } from '$lib/stores/auth.svelte';
  import { resetCardLibrary } from '$lib/stores/arr';
  import IntroOverlay from '$lib/components/layout/IntroOverlay.svelte';
  import AuthGate from '$lib/components/auth/AuthGate.svelte';
  import AppSidebar from '$lib/components/layout/AppSidebar.svelte';
  import AppViewport from '$lib/components/layout/AppViewport.svelte';
  import { LIBRARY_OPS_ITEMS, NAV_ITEMS, viewNameFor } from '$lib/components/layout/navigation';
  import MobileNav from '$lib/components/layout/MobileNav.svelte';
  import DotGridBackground from '$lib/components/layout/DotGridBackground.svelte';
  import AccountWarningModal from '$lib/components/accounts/AccountWarningModal.svelte';
  import AddDownloadModal from '$lib/components/downloads/add/AddDownloadModal.svelte';
  import SmartSearchModal from '$lib/components/smart-search/SmartSearchModal.svelte';
  import SmartGrabModal from '$lib/components/smart-grab/SmartGrabModal.svelte';
  import DubbingCueReviewModal from '$lib/components/dubbing/DubbingCueReviewModal.svelte';
  import DubbingJobModal from '$lib/components/dubbing/DubbingJobModal.svelte';
  import DubbingWizardModal from '$lib/components/dubbing/DubbingWizardModal.svelte';
  import SubtitleModal from '$lib/components/subtitles/SubtitleModal.svelte';
  import { dubbingStore } from '$lib/stores/dubbing.svelte';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { ToastStack } from '@media-set/core-ui';

  interface Props {
    children: Snippet;
  }

  let { children }: Props = $props();

  let sidebarOpen = $state(false);
  let sidebarCollapsed = $state(false);
  let userToggledSidebar = false;
  let opsSubnavLinksEl: HTMLDivElement | undefined = $state();

  // Account VIP warning modal
  let showAccountWarn = $state(false);
  let isAccountVip = $derived(accountStore.isVip);

  let showIntro = $derived(ui.showIntro);

  let stats = $derived($engineStats);
  let globalSpeed = $derived(formatSpeed(stats.total_speed));

  let currentRoute = $derived($page.url.pathname);
  let isAuthenticated = $derived(!!authStore.session?.authenticated);
  let isSessionActive = $derived(isAuthenticated && !authStore.loggingOut);

  /** Element focused before the mobile drawer opened (restored on close). */
  let drawerReturnFocus: HTMLElement | null = null;
  let mobileDrawer = $state(false);

  let isViewer = $derived(authStore.isViewer);
  const navItems = $derived(
    isViewer ? NAV_ITEMS.filter((item) => item.href !== '/settings') : NAV_ITEMS,
  );
  const libraryOpsItems = $derived(
    isViewer
      ? LIBRARY_OPS_ITEMS.filter((item) => item.href !== '/arr/settings')
      : LIBRARY_OPS_ITEMS,
  );

  let showLibraryOpsNav = $derived(currentRoute === '/arr' || currentRoute.startsWith('/arr/'));
  let activeOpsHref = $derived(
    libraryOpsItems.find(
      (item) => currentRoute === item.href || currentRoute.startsWith(`${item.href}/`),
    )?.href ?? '',
  );
  let opsFadeStart = $state(false);
  let opsFadeEnd = $state(false);

  function updateOpsFade() {
    if (!opsSubnavLinksEl) {
      opsFadeStart = false;
      opsFadeEnd = false;
      return;
    }
    const maxScroll = opsSubnavLinksEl.scrollWidth - opsSubnavLinksEl.clientWidth;
    opsFadeStart = opsSubnavLinksEl.scrollLeft > 4;
    opsFadeEnd = maxScroll - opsSubnavLinksEl.scrollLeft > 4;
  }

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

  $effect(() => {
    void currentRoute;
    const el = opsSubnavLinksEl;
    if (!el) {
      opsFadeStart = false;
      opsFadeEnd = false;
      return;
    }
    void tick().then(() => {
      el.querySelector('[aria-current="page"]')?.scrollIntoView({
        block: 'nearest',
        inline: 'nearest',
      });
      updateOpsFade();
    });
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(updateOpsFade);
    ro.observe(el);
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
    if (authStore.isViewer) return '/';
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
    void capabilities.load().catch(() => {});

    if (!authStore.isViewer) {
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
      if (currentRoute === '/setup') return; // Keep reconfigure and step query parameters.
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
      resetCardLibrary();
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

  onMount(() => {
    authStore.refresh();
    void capabilities.load().catch(() => {});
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
      if (!authStore.isViewer && (e.ctrlKey || e.metaKey) && e.key === 'n') {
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

  // Clear the dynamic header on route change to prevent "ghost" headers.
  // Skip clearing when staying on the same SvelteKit route pattern (e.g. /tv/<tmdb> -> /tv/<tvdb>
  // canonicalization or switching between two /movie/[id] items) so the breadcrumb never vanishes.
  beforeNavigate(({ from, to }) => {
    if (!to || to.url.pathname === currentRoute) return;
    if (from?.route.id && from.route.id === to.route.id) return;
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
    href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&family=Outfit:wght@400;600;700;800&family=JetBrains+Mono:wght@400;500;600;700;800&display=swap"
    rel="stylesheet"
  />
  <title>Flasharr</title>
</svelte:head>

<DotGridBackground />

{#if authStore.loading}
  <div class="auth-loading" role="status">Loading Flasharr…</div>
{:else if !isAuthenticated}
  <AuthGate />
{:else}
  <!-- Global intro animation during initial loading -->
  {#if showIntro}
    <IntroOverlay checkConfig={resolveStartRoute} onComplete={handleIntroComplete} />
  {/if}

  <div class="app-shell" class:loading={showIntro} inert={showIntro}>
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
            <div class="cui-nav-shell">
              <div
                class="ops-subnav-links cui-tabs"
                class:cui-nav-fade-start={opsFadeStart}
                class:cui-nav-fade-end={opsFadeEnd}
                bind:this={opsSubnavLinksEl}
                onscroll={updateOpsFade}
              >
                <TabIndicator active={activeOpsHref} />
                {#each libraryOpsItems as item (item.href)}
                  <a
                    href={resolve(item.href)}
                    class="ops-subnav-link cui-nav-tab"
                    aria-current={activeOpsHref === item.href ? 'page' : undefined}
                  >
                    <ShellIcon name={item.icon} size={18} />
                    <span>{item.label}</span>
                  </a>
                {/each}
              </div>
            </div>
          </nav>
        {/if}
        {@render children()}
      {/snippet}
      <AppViewport
        children={viewportContent}
        {currentRoute}
        {viewName}
        {mobileDrawer}
        {globalSpeed}
        {openMobileDrawer}
        inert={sidebarOpen}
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

  {#if !currentRoute.startsWith('/setup') && !isViewer && showAccountWarn && !isAccountVip}
    <AccountWarningModal
      onDismiss={() => {
        showAccountWarn = false;
        sessionStorage.setItem('vip-warn-dismissed', '1');
      }}
    />
  {/if}

  {#if !isViewer}
    <AddDownloadModal bind:isOpen={ui.addDownloadModalOpen} />
    <SmartGrabModal />
    <DubbingWizardModal />
  {/if}
  <DubbingJobModal
    open={dubbingStore.activeSurface === 'tracker'}
    onBackToWizard={!isViewer && dubbingStore.context
      ? () => {
          dubbingStore.resumedExisting = false;
          dubbingStore.modalMode = 'wizard';
        }
      : undefined}
    onClose={() => dubbingStore.closeModal()}
  />
  <SubtitleModal
    open={dubbingStore.activeSurface === 'subtitle'}
    onClose={() => dubbingStore.closeSubtitleHub()}
    onReturnToWizard={dubbingStore.subtitleHubReturnToWizard
      ? () => dubbingStore.returnToWizardFromSubtitleHub()
      : undefined}
    onOpenJob={(jobId) => void dubbingStore.openJobFromSubtitleHub(jobId)}
    onStartDubbing={!isViewer &&
    capabilities.has('dubbing') &&
    Boolean(dubbingStore.subtitleHubTarget?.dubbingScope) &&
    !dubbingStore.subtitleHubReturnToWizard
      ? () => void dubbingStore.handoverSubtitleHubToDubbing()
      : undefined}
    title={dubbingStore.subtitleHubTarget?.title ?? 'Subtitles'}
    fileId={dubbingStore.subtitleHubTarget?.fileId ?? null}
    movieId={dubbingStore.subtitleHubTarget?.movieId ?? null}
    tmdbId={dubbingStore.subtitleHubTarget?.tmdbId ?? null}
    seriesId={dubbingStore.subtitleHubTarget?.seriesId ?? null}
    season={dubbingStore.subtitleHubTarget?.season ?? null}
    episode={dubbingStore.subtitleHubTarget?.episode ?? null}
    hasFile={dubbingStore.subtitleHubTarget?.hasFile ?? false}
    canonicalPath={dubbingStore.subtitleHubTarget?.canonicalPath ?? null}
    mediaType={dubbingStore.subtitleHubTarget?.mediaType ?? null}
    seasonMissingEpisodes={dubbingStore.subtitleHubTarget?.seasonMissingEpisodes ?? []}
    initialTab={dubbingStore.subtitleHubTarget?.initialTab ?? 'tracks'}
  />
  <DubbingCueReviewModal
    open={Boolean(dubbingStore.reviewJobId)}
    jobId={dubbingStore.reviewJobId}
    onClose={() => dubbingStore.closeCueReview()}
    onChanged={() => {
      void dubbingStore.refreshBatches(50);
      if (dubbingStore.selectedDetailJobId) {
        void dubbingStore.refreshSelectedJobDetail();
      }
    }}
  />
  <SmartSearchModal />
  <ToastStack />
{/if}

<style>
  .auth-loading {
    position: relative;
    display: grid;
    place-items: center;
    min-height: 100dvh;
    color: var(--cui-text-secondary);
  }

  .app-shell.loading {
    visibility: hidden;
  }

  .skip-to-main {
    position: fixed;
    inset-block-start: var(--cui-space-xs);
    inset-inline-start: var(--cui-space-sm);
    z-index: var(--cui-z-modal);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-control);
    background: var(--cui-surface-1);
    color: var(--cui-primary);
    transform: translateY(-200%);
  }

  .skip-to-main:focus {
    transform: none;
  }

  .ops-subnav {
    flex: none;
    padding: var(--cui-space-sm) var(--cui-screen-margin) 0;
  }

  @media (max-width: 767px) {
    .ops-subnav {
      padding: var(--cui-space-xs) var(--cui-space-sm) 0;
    }
  }

  .mobile-drawer-overlay {
    position: fixed;
    inset: 0;
    background: color-mix(in srgb, var(--cui-surface-0) 78%, transparent);
    z-index: calc(var(--cui-z-overlay) - 1);
  }
</style>
