<script lang="ts">
  import type { Snippet } from 'svelte';
  import { ArrowLeft, Bell, Eye, Gauge, LogOut, Menu, Plus } from 'lucide-svelte';
  import { setBackHandler } from './navigation';
  import { afterNavigate } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { Badge } from '@media-set/core-ui';
  import { authStore } from '$lib/stores/auth.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { toasts } from '$lib/stores/toasts';
  import StatusChecker from '$lib/components/dashboard/StatusChecker.svelte';
  import NotificationCenter from '$lib/components/layout/NotificationCenter.svelte';
  import PageHeader from '$lib/components/layout/PageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';

  interface Props {
    children: Snippet;
    currentRoute: string;
    viewName: string;
    mobileDrawer: boolean;
    globalSpeed: string;
    openMobileDrawer: () => void;
    inert?: boolean;
  }

  let {
    children,
    currentRoute,
    viewName,
    mobileDrawer,
    globalSpeed,
    openMobileDrawer,
    inert = false,
  }: Props = $props();

  const notifPanelId = 'app-notification-center';
  const notifHistory = toasts.history;
  const notifUnread = $derived($notifHistory.filter((item) => !item.read).length);

  // Detail views own their h1 in the page body.
  const pageContext = $derived(
    currentRoute.startsWith('/library/series/')
      ? 'Library / Series'
      : currentRoute.startsWith('/library/movie/')
        ? 'Library / Movie'
        : viewName.startsWith('collection/')
          ? 'Collection'
          : viewName === 'media/movie'
            ? 'Movie'
            : viewName === 'media/tv'
              ? 'TV series'
              : null,
  );

  let appDepth = 0;
  afterNavigate(({ type, delta, from, to }) => {
    if (type === 'popstate') appDepth = Math.max(0, appDepth + delta);
    else if (type === 'link' && from && from.url.href !== to?.url.href) appDepth++;
  });

  function goBack(event: MouseEvent) {
    if (!appDepth || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    window.history.back();
  }
  setBackHandler(goBack);
</script>

<main id="main-content" class="main-viewport" tabindex="-1" {inert}>
  <header class="mobile-header">
    <div class="mobile-header-left">
      <button
        type="button"
        class="mobile-menu-btn cui-icon-button"
        aria-controls="app-navigation"
        aria-expanded={inert}
        aria-haspopup="dialog"
        onclick={openMobileDrawer}
        aria-label="Open navigation menu"
      >
        <Menu size={20} aria-hidden="true" />
      </button>
      {#if $pageHeader?.kind === 'title' && $pageHeader.backHref}
        <a
          class="mobile-back cui-icon-button"
          href={resolve($pageHeader.backHref as '/')}
          onclick={goBack}
          aria-label="Go back"
        >
          <ArrowLeft size={20} aria-hidden="true" />
        </a>
      {:else}
        <img src="/images/flasharr_logo.png" width="28" height="28" alt="Flasharr" />
      {/if}
      <svelte:element this={mobileDrawer && !pageContext ? 'h1' : 'span'} class="mobile-title">
        {$pageHeader?.kind === 'title' ? $pageHeader.title : $pageHeader ? 'Settings' : 'Flasharr'}
      </svelte:element>
    </div>
    <div class="mobile-header-right">
      <div class="mobile-stat-pill" title="Current speed">
        <Gauge size={14} aria-hidden="true" />
        <span class="sr-only">Current speed:</span>
        <span class="mobile-stat-value">{globalSpeed}</span>
      </div>
      <button
        type="button"
        class="mobile-icon-btn cui-icon-button notif-mobile-btn"
        popovertarget={notifPanelId}
        aria-label={notifUnread > 0 ? `Notifications (${notifUnread} unread)` : 'Notifications'}
      >
        <Bell size={19} aria-hidden="true" />
        {#if notifUnread > 0}
          <span class="notif-mobile-dot" aria-hidden="true"></span>
        {/if}
      </button>
      {#if !authStore.isViewer}
        <button
          type="button"
          class="mobile-icon-btn cui-icon-button"
          onclick={() => ui.openAddDownload()}
          aria-label="Add download"
        >
          <Plus size={20} aria-hidden="true" />
        </button>
      {:else}
        <button
          type="button"
          class="mobile-icon-btn cui-icon-button"
          onclick={() => void authStore.logout()}
          aria-label="Sign out"
        >
          <LogOut size={18} aria-hidden="true" />
        </button>
      {/if}
    </div>
  </header>

  <header class="glass-header desktop-header">
    <div class="header-left">
      <div id="header-dynamic-content">
        {#if !mobileDrawer}<PageHeader {pageContext} {currentRoute} />{/if}
      </div>
    </div>
    <div class="header-right">
      {#if authStore.isViewer}
        <Badge tone="info" size="xs">
          <Eye size={12} aria-hidden="true" /> View-only
        </Badge>
      {/if}
      <StatusChecker />
      <div class="stat-pill" title="Current speed">
        <Gauge size={16} aria-hidden="true" /><span class="sr-only">Current speed:</span>
        <span class="stat-value" id="global-speed">{globalSpeed}</span>
      </div>
      <NotificationCenter panelId={notifPanelId} mode="trigger" />
      {#if authStore.isViewer}
        <button
          type="button"
          class="cui-icon-button"
          onclick={() => void authStore.logout()}
          aria-label="Sign out"
          title="Sign out"
        >
          <LogOut size={17} aria-hidden="true" />
        </button>
      {/if}
    </div>
  </header>

  <NotificationCenter panelId={notifPanelId} mode="panel" />

  <div class="view-container" data-view={viewName}>
    <div class="transition-wrapper">
      {@render children()}
    </div>
  </div>
</main>

<style>
  .header-left,
  .header-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-md);
    min-width: 0;
  }

  .header-left,
  #header-dynamic-content {
    flex: 1;
    min-width: 0;
  }

  .header-right {
    flex: none;
    gap: var(--cui-space-xs);
  }

  .main-viewport {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    height: 100dvh;
    overflow: hidden;
  }

  .mobile-header {
    display: none;
    height: var(--cui-mobile-header-height);
    background: var(--cui-glass-heavy);
    align-items: center;
    justify-content: space-between;
  }

  .mobile-header-left,
  .mobile-header-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .mobile-header-left {
    min-width: 0;
  }
  .mobile-header :global(.cui-icon-button),
  .mobile-header-right {
    flex: none;
  }

  .mobile-title {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 700 var(--cui-text-lg)/1.2 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }

  .mobile-stat-pill {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    color: var(--cui-primary);
  }

  .mobile-stat-value {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
  }

  .notif-mobile-btn {
    position: relative;
  }

  .notif-mobile-dot {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--cui-primary);
    box-shadow: 0 0 0 2px var(--cui-surface-0);
  }

  .view-container {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
    scroll-padding-block-end: var(--cui-space-md);
  }

  .transition-wrapper {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
  }

  .stat-pill {
    padding: 0 var(--cui-space-sm);
    height: var(--cui-control-height);
    color: var(--cui-primary);
  }

  .stat-value {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 1120px) {
    .stat-pill {
      padding: 0 var(--cui-space-xs);
      gap: var(--cui-space-xxs);
    }
    .stat-value {
      font-size: var(--cui-text-xs);
    }
  }

  @media (max-width: 1024px) {
    .view-container[data-view='dashboard'] > .transition-wrapper {
      height: auto;
      min-height: 100%;
    }
  }

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .mobile-header {
      display: flex;
      flex: none;
      padding-inline: var(--cui-space-xs);
      gap: var(--cui-space-xs);
      border-bottom: 1px solid var(--cui-line);
      height: calc(var(--cui-mobile-header-height) + env(safe-area-inset-top, 0px));
      padding-top: env(safe-area-inset-top, 0px);
    }

    .desktop-header {
      display: none;
    }

    .view-container {
      margin-block-end: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom)
      );
    }
  }

  @media (max-width: 380px) {
    .mobile-header-left img {
      display: none;
    }
  }
</style>
