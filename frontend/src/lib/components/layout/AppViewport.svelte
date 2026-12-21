<script lang="ts">
  import type { Snippet } from 'svelte';
  import { ArrowLeft, Download, Gauge, Menu, Plus } from 'lucide-svelte';
  import { afterNavigate } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { Button } from '@media-set/core-ui';
  import StatusChecker from '$lib/components/StatusChecker.svelte';
  import PageHeader from '$lib/components/layout/PageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';

  /**
   * AppViewport — main content column: mobile header, desktop header
   * (dynamic page slot, health dot, speed / active stats) and the routed view.
   */

  interface Props {
    children: Snippet;
    currentRoute: string;
    viewName: string;
    globalSpeed: string;
    activeCount: number;
    openMobileDrawer: () => void;
    /** Set while the mobile drawer is open */
    inert?: boolean;
    viewContainerEl?: HTMLDivElement;
  }

  let {
    children,
    currentRoute,
    viewName,
    globalSpeed,
    activeCount,
    openMobileDrawer,
    viewContainerEl = $bindable(),
    inert = false,
  }: Props = $props();

  // Preserve the source collection/search when following links. Direct visits use backHref.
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
</script>

<main id="main-content" class="main-viewport" tabindex="-1" {inert}>
  <!-- Mobile header -->
  <header class="mobile-header">
    <div class="mobile-header-left">
      <button
        type="button"
        class="mobile-menu-btn"
        aria-controls="app-navigation"
        aria-expanded={inert}
        aria-haspopup="dialog"
        onclick={openMobileDrawer}
        aria-label="Open navigation menu"
        title="Menu"
      >
        <Menu size={22} aria-hidden="true" />
      </button>
      {#if $pageHeader?.kind === 'title' && $pageHeader.backHref}
        <a
          class="mobile-back"
          href={resolve($pageHeader.backHref as '/')}
          onclick={goBack}
          aria-label="Go back"
        >
          <ArrowLeft size={20} aria-hidden="true" />
        </a>
      {:else}
        <img src="/images/flasharr_logo.png" width="28" height="28" alt="Flasharr" />
      {/if}
      <h1 class="mobile-title">
        {$pageHeader?.kind === 'title' ? $pageHeader.title : $pageHeader ? 'Settings' : 'Flasharr'}
      </h1>
    </div>
    <div class="mobile-header-right">
      <div class="stat" title="Current Speed">
        <Gauge size={16} aria-hidden="true" />
        <span class="sr-only">Current speed:</span>
        <span class="stat-value">{globalSpeed}</span>
      </div>
      <button
        type="button"
        class="mobile-icon-btn"
        onclick={() => ui.openAddDownload()}
        aria-label="Add Download"
        title="Add Download"
      >
        <Plus size={22} aria-hidden="true" />
      </button>
    </div>
  </header>

  <!-- Desktop header -->
  <header class="glass-header desktop-header">
    <div class="header-left">
      <!-- Declarative page header, set by each page via the pageHeader store -->
      <div class="header-slot">
        <PageHeader />
      </div>
    </div>
    <div class="header-right">
      {#if currentRoute === '/downloads'}
        <div class="add-dl-wrap">
          <Button
            aria-label="Add Download"
            onclick={() => ui.openAddDownload()}
            title="Add Download (Ctrl+N)"
          >
            <Plus size={18} aria-hidden="true" />
            <span class="dl-btn-text">Add Download</span>
          </Button>
        </div>
      {/if}
      <div class="status-wrap">
        <StatusChecker />
      </div>
      <div class="stat speed-pill" title="Current Speed">
        <Gauge size={18} aria-hidden="true" />
        <span class="sr-only">Current speed:</span>
        <span class="stat-value" id="global-speed">{globalSpeed}</span>
      </div>
      <div class="stat active-pill" title="Active Downloads">
        <Download size={18} aria-hidden="true" />
        <span class="sr-only">Active downloads:</span>
        <span class="stat-value" id="global-active">{activeCount}</span>
      </div>
    </div>
  </header>

  <div class="view-container" bind:this={viewContainerEl} data-view={viewName}>
    <div class="transition-wrapper">
      {@render children()}
    </div>
  </div>
</main>

<style>
  .header-left,
  .header-right {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
  }

  .header-left {
    flex: 1;
    min-width: 0;
    margin-inline-end: var(--cui-space-sm);
  }

  .header-right {
    gap: var(--cui-space-xs);
    flex-shrink: 0;
  }

  .header-slot {
    flex: 1;
    min-width: 0;
  }

  .main-viewport {
    display: flex;
    min-width: 0;
    height: 100vh;
    height: 100dvh;
    flex: 1;
    flex-direction: column;
    overflow: hidden;
  }

  .mobile-header,
  .desktop-header {
    background: var(--cui-surface-1);
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .desktop-header {
    padding-inline: var(--cui-space-lg);
  }

  .mobile-header {
    display: none;
    align-items: center;
    justify-content: space-between;
    flex: none;
    gap: var(--cui-space-xs);
    padding-inline: max(var(--cui-space-xs), env(safe-area-inset-left, 0px))
      max(var(--cui-space-xs), env(safe-area-inset-right, 0px));
    z-index: var(--cui-z-sticky);
  }

  .mobile-header-left,
  .mobile-header-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .mobile-header-left {
    min-width: 0;
  }

  .mobile-header-left img {
    flex: none;
  }

  .mobile-menu-btn,
  .mobile-back,
  .mobile-icon-btn {
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-control);
    color: var(--cui-text-primary);
    cursor: pointer;
    flex: none;
  }

  .mobile-icon-btn {
    background: var(--cui-surface-active);
    color: var(--cui-primary);
  }

  .mobile-title {
    font: 600 var(--cui-text-base)/1.25 var(--cui-font-heading);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .stat {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    white-space: nowrap;
    color: var(--cui-text-secondary);
  }

  .stat-value {
    color: var(--cui-text-primary);
    font: 600 var(--cui-text-sm)/1.3 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .mobile-header-right .stat-value {
    font-size: var(--cui-text-xs);
  }

  .active-pill {
    margin-inline-start: var(--cui-space-xs);
    border-inline-start: 1px solid var(--cui-glass-border);
    padding-inline-start: var(--cui-space-md);
  }

  .status-wrap :global(.status-checker-compact) {
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border-color: transparent;
  }

  .status-wrap :global(.status-dot-health) {
    animation: none;
    box-shadow: none;
  }

  .transition-wrapper {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
  }

  @media (min-width: 1025px) {
    .view-container[data-view='dashboard'] {
      overflow: hidden !important;
    }

    .view-container[data-view='dashboard'] > .transition-wrapper {
      height: 100%;
      max-height: 100%;
      overflow: hidden;
    }
  }

  @media (max-width: 1024px) {
    .view-container[data-view='dashboard'] > .transition-wrapper {
      height: auto;
      min-height: 100%;
    }
  }

  .add-dl-wrap {
    margin-right: var(--cui-space-xs);
    display: flex;
    align-items: center;
  }

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .mobile-header {
      display: flex;
      height: calc(var(--cui-mobile-header-height) + env(safe-area-inset-top, 0px));
      padding-top: env(safe-area-inset-top, 0px);
    }

    .desktop-header {
      display: none;
    }

    /* Keep the scrollport itself above the fixed nav, even when a routed child overflows. */
    .view-container {
      margin-block-end: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom)
      );
      scroll-padding-block-end: var(--cui-space-md);
    }
  }

  @media (max-width: 380px) {
    .mobile-header-left img,
    .mobile-header-right :global(svg.lucide-gauge) {
      display: none;
    }
    .mobile-header-left {
      gap: 0;
    }
  }

  @media (max-width: 960px) {
    .desktop-header {
      padding-inline: var(--cui-space-md);
    }
    .dl-btn-text {
      display: none;
    }
  }
</style>
