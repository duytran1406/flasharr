<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button } from '@media-set/core-ui';
  import StatusChecker from '$lib/components/StatusChecker.svelte';
  import PageHeader from '$lib/components/layout/PageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';

  /**
   * AppViewport — main content column: mobile header, desktop glass header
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
</script>

<main id="main-content" class="main-viewport" tabindex="-1" {inert}>
  <!-- Mobile header -->
  <header class="mobile-header">
    <div class="mobile-header-left">
      <button
        class="mobile-menu-btn"
        onclick={openMobileDrawer}
        aria-label="Open navigation menu"
        title="Menu"
      >
        <span class="material-icons" aria-hidden="true">menu</span>
      </button>
      <img
        src="/images/flasharr_logo.png"
        class="mobile-logo"
        width="32"
        height="32"
        alt="Flasharr"
      />
      <span class="mobile-brand-name">FLASHARR</span>
    </div>
    <div class="mobile-header-right">
      <div class="mobile-stat-pill" title="Current Speed">
        <span class="material-icons" aria-hidden="true">speed</span>
        <span class="mobile-stat-value">{globalSpeed}</span>
      </div>
      <button
        class="mobile-icon-btn"
        onclick={() => ui.openAddDownload()}
        aria-label="Add Download"
        title="Add Download"
      >
        <span class="material-icons" aria-hidden="true">add_circle</span>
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
            icon="add_circle"
            aria-label="Add Download"
            onclick={() => ui.openAddDownload()}
            title="Add Download (Ctrl+N)"
          >
            <span class="dl-btn-text">Add Download</span>
          </Button>
        </div>
      {/if}
      <div class="status-wrap">
        <StatusChecker />
      </div>
      <div class="stat-pill speed-pill" title="Current Speed">
        <span class="material-icons" aria-hidden="true">speed</span>
        <span class="stat-value" id="global-speed">{globalSpeed}</span>
      </div>
      <div class="stat-pill active-pill" title="Active Downloads">
        <span class="material-icons" aria-hidden="true">downloading</span>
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
    padding: 0 var(--cui-space-md);
    flex-shrink: 0;
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border-bottom: 1px solid var(--cui-glass-border);
    z-index: var(--cui-z-sticky);
    position: sticky;
    top: 0;
  }

  .mobile-header-left {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
  }

  .mobile-menu-btn,
  .mobile-icon-btn {
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-primary);
    cursor: pointer;
    flex-shrink: 0;
  }

  .mobile-menu-btn {
    background: var(--cui-surface-hover);
  }

  .mobile-icon-btn {
    background: var(--cui-surface-selected);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .mobile-menu-btn .material-icons {
    font-size: 1.35rem;
  }

  .mobile-logo {
    width: 32px;
    height: 32px;
    object-fit: contain;
    flex-shrink: 0;
    filter: brightness(1.35)
      drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 55%, transparent));
  }

  .mobile-brand-name {
    font-family: var(--cui-font-heading);
    font-size: 0.82rem;
    font-weight: 800;
    letter-spacing: 0.16em;
    text-transform: uppercase;
    background: linear-gradient(135deg, var(--cui-text-primary) 0%, var(--cui-primary) 100%);
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
  }

  .mobile-header-right {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    flex-shrink: 0;
  }

  .mobile-stat-pill {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.35rem 0.6rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    white-space: nowrap;
    flex-shrink: 0;
  }

  .mobile-stat-pill .material-icons {
    font-size: 0.9rem;
    opacity: 0.55;
    color: var(--cui-primary);
  }

  .mobile-stat-value {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .mobile-icon-btn:hover {
    background: var(--cui-surface-active);
    box-shadow: var(--cui-glow-primary);
  }

  .mobile-icon-btn .material-icons {
    font-size: 1.2rem;
  }

  .desktop-header {
    display: flex;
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

  .add-dl-wrap {
    margin-right: var(--cui-space-xs);
    display: flex;
    align-items: center;
  }

  .status-wrap {
    margin-right: var(--cui-space-xs);
    display: flex;
    align-items: center;
  }

  /* Header stat pills / connection badge (global: also used by page headers) */
  :global(.stat-pill) {
    background: var(--cui-input-bg) !important;
    border: 1px solid var(--cui-glass-border) !important;
    border-radius: var(--cui-radius-control, 8px) !important;
    padding: 0.45rem 0.8rem !important;
    height: auto !important;
    gap: 0.6rem !important;
    clip-path: none;
    transition: all var(--cui-duration-base) var(--cui-ease-standard);
  }

  :global(.stat-pill .stat-value) {
    font-family: var(--cui-font-mono) !important;
    font-size: 0.8rem !important;
    font-weight: 700 !important;
    color: var(--cui-primary) !important;
    font-variant-numeric: tabular-nums;
  }

  :global(.stat-pill .material-icons) {
    font-size: 1rem !important;
    opacity: 0.6;
  }

  :global(.connection-status) {
    background: var(--cui-surface-focus) !important;
    border: 1px solid var(--cui-glass-border) !important;
    padding: 0.45rem 0.8rem !important;
    display: flex;
    align-items: center;
    gap: 0.6rem;
    border-radius: var(--cui-radius-control, 8px);
    clip-path: none;
  }

  :global(.connection-status .status-text) {
    font-family: var(--cui-font-mono) !important;
    color: var(--cui-secondary) !important;
  }

  :global(.connection-status.disconnected) {
    background: color-mix(in srgb, var(--cui-danger) 6%, transparent) !important;
    border-color: var(--cui-danger) !important;
  }

  :global(.connection-status.disconnected .status-text) {
    color: var(--cui-danger) !important;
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

    .header-right .stat-pill {
      display: none;
    }

    :global(.view-container) {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom)
      ) !important;
      scroll-padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-md)
      );
    }
  }

  @media (max-width: 360px) {
    .mobile-stat-value {
      display: none;
    }

    .mobile-stat-pill {
      width: 44px;
      height: 44px;
      justify-content: center;
      padding: 0;
    }

    .mobile-brand-name {
      font-size: 0.68rem;
      letter-spacing: 0.14em;
    }
  }

  @media (max-width: 960px) {
    :global(.desktop-header) {
      padding-inline: var(--cui-space-md) !important;
    }

    .active-pill {
      display: none;
    }
  }

  @media (max-width: 768px) {
    .add-dl-wrap {
      margin-right: 0.5rem;
    }

    .dl-btn-text {
      display: none;
    }
  }
</style>
