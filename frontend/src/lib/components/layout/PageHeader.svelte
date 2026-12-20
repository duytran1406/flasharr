<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<!--
  PageHeader — the single type-safe slot for the shell header.
  Replaces six routes writing innerHTML into #header-dynamic-content.
  Flasharr language: glass chrome, cyan glow on the active element, mono labels.
-->
<script lang="ts">
  import { tick } from 'svelte';
  import { resolve } from '$app/paths';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  let toggleWrap: HTMLElement | undefined = $state();
  let thumbLeft = $state(4);
  let thumbRight = $state(4);
  let thumbReady = $state(false);
  let thumbDuration = $state('0s, 0s');
  let fadeStart = $state(false);
  let fadeEnd = $state(false);
  let lastIndex = -1;

  function updateScrollFade() {
    if (!toggleWrap) {
      fadeStart = false;
      fadeEnd = false;
      return;
    }
    const maxScroll = toggleWrap.scrollWidth - toggleWrap.clientWidth;
    fadeStart = toggleWrap.scrollLeft > 4;
    fadeEnd = maxScroll - toggleWrap.scrollLeft > 4;
  }

  function syncThumb(index: number, revealActive = false) {
    if (!toggleWrap || index < 0) {
      thumbReady = false;
      updateScrollFade();
      return;
    }
    const btn = toggleWrap.querySelectorAll<HTMLElement>('.page-header-tab')[index];
    if (!btn) {
      thumbReady = false;
      updateScrollFade();
      return;
    }
    if (revealActive) {
      btn.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
    const totalW = Math.max(toggleWrap.scrollWidth, toggleWrap.clientWidth);
    thumbLeft = btn.offsetLeft;
    thumbRight = Math.max(4, totalW - btn.offsetLeft - btn.offsetWidth);
    thumbReady = btn.offsetWidth > 0;
    updateScrollFade();
  }

  $effect(() => {
    const header = $pageHeader;
    if (header?.kind !== 'tabs') {
      lastIndex = -1;
      thumbReady = false;
      fadeStart = false;
      fadeEnd = false;
      return;
    }
    const index = header.tabs.findIndex((tab) => tab.id === header.active);
    const first = lastIndex < 0;
    const forward = index >= lastIndex;
    lastIndex = index;
    thumbDuration = first ? '0s, 0s' : forward ? '0.48s, 0.3s' : '0.3s, 0.48s';

    tick().then(() => syncThumb(index, true));

    if (!toggleWrap || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      thumbDuration = '0s, 0s';
      syncThumb(index, true);
    });
    ro.observe(toggleWrap);
    return () => ro.disconnect();
  });

  function select(
    id: (
      typeof $pageHeader extends { kind: 'tabs'; tabs: readonly (infer T)[] } ? T : never
    ) extends { id: infer I }
      ? I
      : never,
  ) {
    const header = $pageHeader;
    if (header?.kind === 'tabs') header.onSelect(id as never);
  }
</script>

{#if $pageHeader}
  <div class="page-header">
    {#if $pageHeader.kind === 'title'}
      <div class="title-group">
        {#if $pageHeader.backHref}
          <a href={resolve($pageHeader.backHref as '/')} class="back-link" aria-label="Go back">
            <span class="material-icons" aria-hidden="true">arrow_back</span>
          </a>
        {/if}
        <span
          class="material-icons title-icon"
          style:color={$pageHeader.accent ?? 'var(--cui-primary)'}
          aria-hidden="true">{$pageHeader.icon}</span
        >
        <h1 class="title">{$pageHeader.title}</h1>
      </div>
    {:else}
      <div
        class="media-toggle page-header-tabs"
        class:thumb-ready={thumbReady}
        class:fade-start={fadeStart}
        class:fade-end={fadeEnd}
        role="tablist"
        aria-label="Settings sections"
        bind:this={toggleWrap}
        onscroll={updateScrollFade}
      >
        <span
          class="u416-th"
          class:is-ready={thumbReady}
          aria-hidden="true"
          style:left={`${thumbLeft}px`}
          style:right={`${thumbRight}px`}
          style:transition-duration={thumbDuration}
        ></span>
        {#each $pageHeader.tabs as tab (tab.id)}
          <button
            type="button"
            class="page-header-tab"
            class:active={$pageHeader.active === tab.id}
            role="tab"
            aria-selected={$pageHeader.active === tab.id}
            aria-controls={`settings-tabpanel-${tab.id}`}
            tabindex={$pageHeader.active === tab.id ? 0 : -1}
            onclick={() => select(tab.id)}
            onkeydown={(event) => {
              const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
              if (!keys.includes(event.key)) return;
              event.preventDefault();
              const tabs = $pageHeader?.kind === 'tabs' ? $pageHeader.tabs : [];
              const current = tabs.findIndex((item) => item.id === $pageHeader?.active);
              const next =
                event.key === 'Home'
                  ? 0
                  : event.key === 'End'
                    ? tabs.length - 1
                    : event.key === 'ArrowRight'
                      ? (current + 1) % tabs.length
                      : (current - 1 + tabs.length) % tabs.length;
              const target = tabs[next];
              if (target) {
                select(target.id);
                tick().then(() => {
                  const nextBtn = toggleWrap?.querySelectorAll<HTMLElement>('.page-header-tab')[next];
                  nextBtn?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
                  nextBtn?.focus();
                });
              }
            }}
          >
            <span class="material-icons" aria-hidden="true">{tab.icon}</span>{tab.label}
          </button>
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .page-header {
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 0;
  }

  .title-group {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .title-icon {
    font-size: var(--cui-text-2xl);
    flex: none;
  }

  .title {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }

  .back-link {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 28px;
    min-height: 28px;
    color: var(--cui-text-tertiary);
    text-decoration: none;
    flex-shrink: 0;
  }

  .back-link:hover {
    color: var(--cui-primary);
  }

  .media-toggle {
    position: relative;
    display: inline-flex;
    flex-wrap: nowrap;
    align-items: center;
    height: 38px;
    gap: 2px;
    padding: 4px;
    max-width: 100%;
    overflow-x: auto;
    scrollbar-width: none;
    scroll-padding-inline: 28px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .media-toggle.fade-end:not(.fade-start) {
    mask-image: linear-gradient(to right, black 0%, black calc(100% - 28px), transparent 100%);
    -webkit-mask-image: linear-gradient(
      to right,
      black 0%,
      black calc(100% - 28px),
      transparent 100%
    );
  }

  .media-toggle.fade-start:not(.fade-end) {
    mask-image: linear-gradient(to right, transparent 0%, black 28px, black 100%);
    -webkit-mask-image: linear-gradient(to right, transparent 0%, black 28px, black 100%);
  }

  .media-toggle.fade-start.fade-end {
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
    .media-toggle::-webkit-scrollbar {
      display: none;
    }
  }

  .u416-th {
    position: absolute;
    top: 4px;
    bottom: 4px;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, transparent);
    box-shadow:
      0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 15%, transparent);
    opacity: 0;
    pointer-events: none;
    transition-property: left, right;
    transition-timing-function: cubic-bezier(0.25, 1, 0.5, 1);
  }

  .u416-th.is-ready {
    opacity: 1;
  }

  .page-header-tab {
    position: relative;
    z-index: 1;
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: 0.35rem;
    height: 30px;
    min-height: 30px;
    padding: 0 0.78rem;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm, 6px);
    background: transparent;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .page-header-tab .material-icons {
    font-size: 0.96rem;
  }

  .page-header-tab:hover:not(.active) {
    color: var(--cui-text-secondary);
  }

  .page-header-tab.active {
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .media-toggle:not(.thumb-ready) .page-header-tab.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
  }

  .page-header-tab:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .u416-th {
      transition-duration: 0.01ms !important;
    }
  }
</style>
