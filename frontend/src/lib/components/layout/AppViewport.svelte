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
   * AppViewport — main content column: mobile glass header, desktop glass header
   * (dynamic page slot, health status, boxed speed / active capsules) and the routed view.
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
        <Menu size={20} aria-hidden="true" />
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
        <img
          src="/images/flasharr_logo.png"
          class="mobile-logo"
          width="30"
          height="30"
          alt="Flasharr"
        />
      {/if}
      <h1 class="mobile-title">
        {$pageHeader?.kind === 'title' ? $pageHeader.title : $pageHeader ? 'Settings' : 'FLASHARR'}
      </h1>
    </div>
    <div class="mobile-header-right">
      <div class="mobile-stat-pill" title="Current Speed">
        <Gauge size={14} aria-hidden="true" />
        <span class="sr-only">Current speed:</span>
        <span class="mobile-stat-value">{globalSpeed}</span>
      </div>
      <button
        type="button"
        class="mobile-icon-btn"
        onclick={() => ui.openAddDownload()}
        aria-label="Add Download"
        title="Add Download"
      >
        <Plus size={20} aria-hidden="true" />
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
            size="sm"
            aria-label="Add Download"
            onclick={() => ui.openAddDownload()}
            title="Add Download (Ctrl+N)"
          >
            <Plus size={16} aria-hidden="true" />
            <span class="dl-btn-text">Add Download</span>
          </Button>
        </div>
      {/if}
      <div class="status-wrap">
        <StatusChecker />
      </div>
      <div class="stat-pill speed-pill" title="Current Speed">
        <Gauge size={16} aria-hidden="true" />
        <span class="sr-only">Current speed:</span>
        <span class="stat-value" id="global-speed">{globalSpeed}</span>
      </div>
      <div class="stat-pill active-pill" title="Active Downloads">
        <Download size={16} aria-hidden="true" />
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

  .mobile-header {
    display: none;
    height: var(--cui-mobile-header-height);
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding-inline: max(var(--cui-space-xs), env(safe-area-inset-left, 0px))
      max(var(--cui-space-xs), env(safe-area-inset-right, 0px));
    flex-shrink: 0;
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border-bottom: 1px solid var(--cui-glass-border);
    z-index: var(--cui-z-sticky);
    position: sticky;
    top: 0;
  }

  .mobile-header-left,
  .mobile-header-right {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }

  .mobile-header-left {
    min-width: 0;
  }

  .mobile-header-right {
    flex-shrink: 0;
  }

  .mobile-menu-btn,
  .mobile-back,
  .mobile-icon-btn {
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-primary);
    cursor: pointer;
    flex: none;
    text-decoration: none;
  }

  .mobile-menu-btn,
  .mobile-back {
    background: var(--cui-surface-hover);
  }

  .mobile-icon-btn {
    background: var(--cui-surface-selected);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .mobile-logo {
    width: 30px;
    height: 30px;
    object-fit: contain;
    flex-shrink: 0;
    filter: brightness(1.25)
      drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent));
  }

  .mobile-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.8rem;
    font-weight: 800;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mobile-stat-pill {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.35rem 0.6rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: 0;
    color: var(--cui-primary);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .mobile-stat-value {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .desktop-header {
    display: flex;
    padding-inline: var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
  }

  .desktop-header::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 65%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 65%);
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

  .add-dl-wrap,
  .status-wrap {
    display: flex;
    align-items: center;
  }

  /* Boxed Cyber-Dark Elite header stat capsules */
  .header-right .stat-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.45rem 0.78rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: 0;
    box-shadow: none;
    color: color-mix(in srgb, var(--cui-primary) 75%, var(--cui-text-secondary));
    white-space: nowrap;
  }

  .header-right .stat-pill .stat-value {
    font-family: var(--cui-font-mono);
    font-size: 0.78rem;
    font-weight: 700;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  @media (hover: hover) {
    .mobile-icon-btn:hover {
      background: var(--cui-surface-active);
      box-shadow: var(--cui-glow-primary);
    }
  }

  @media (max-width: 767px), (pointer: coarse) and (max-height: 500px) {
    .mobile-header {
      display: flex;
      height: calc(var(--cui-mobile-header-height) + env(safe-area-inset-top, 0px));
      padding-top: env(safe-area-inset-top, 0px);
    }

    .desktop-header {
      display: none !important;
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
    .mobile-header-left .mobile-logo,
    .mobile-stat-pill :global(svg.lucide-gauge) {
      display: none;
    }
    .mobile-header-left {
      gap: 0.25rem;
    }
  }

  @media (max-width: 960px) {
    .desktop-header {
      padding-inline: var(--cui-space-md);
    }

    .header-right .active-pill {
      display: none;
    }

    .dl-btn-text {
      display: none;
    }
  }
</style>
