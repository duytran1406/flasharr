<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<!--
  PageHeader — the single type-safe slot for the shell header.
  Replaces six routes writing innerHTML into #header-dynamic-content.
-->
<script lang="ts">
  import { tick } from 'svelte';
  import { ArrowLeft } from 'lucide-svelte';
  import ShellIcon from './ShellIcon.svelte';
  import type { SettingsTabId } from '$lib/components/settings/settingsTabs';
  import { resolve } from '$app/paths';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  let toggleWrap: HTMLElement | undefined = $state();
  let thumbLeft = $state(4);
  let thumbWidth = $state(0);
  let thumbReady = $state(false);
  let fadeStart = $state(false);
  let fadeEnd = $state(false);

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

  function syncThumb(index: number) {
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
    btn.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    thumbLeft = btn.offsetLeft;
    thumbWidth = btn.offsetWidth;
    thumbReady = btn.offsetWidth > 0;
    updateScrollFade();
  }

  $effect(() => {
    const header = $pageHeader;
    if (header?.kind !== 'tabs') {
      thumbReady = false;
      fadeStart = false;
      fadeEnd = false;
      return;
    }
    const index = header.tabs.findIndex((tab) => tab.id === header.active);
    tick().then(() => syncThumb(index));

    if (!toggleWrap || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => syncThumb(index));
    ro.observe(toggleWrap);
    for (const button of toggleWrap.querySelectorAll('.page-header-tab')) ro.observe(button);
    return () => ro.disconnect();
  });

  function select(id: SettingsTabId) {
    const header = $pageHeader;
    if (header?.kind === 'tabs') header.onSelect(id);
  }
</script>

{#if $pageHeader}
  <div class="page-header">
    {#if $pageHeader.kind === 'title'}
      <div class="title-group">
        {#if $pageHeader.backHref}
          <a href={resolve($pageHeader.backHref as '/')} class="back-link" aria-label="Go back">
            <ArrowLeft size={20} aria-hidden="true" />
          </a>
        {/if}
        <span class="title-icon" style:color={$pageHeader.accent ?? 'var(--cui-primary)'}>
          <ShellIcon name={$pageHeader.icon} />
        </span>
        <h1 class="title" title={$pageHeader.title}>{$pageHeader.title}</h1>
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
          style:transform={`translateX(${thumbLeft}px)`}
          style:width={`${thumbWidth}px`}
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
                  const nextBtn =
                    toggleWrap?.querySelectorAll<HTMLElement>('.page-header-tab')[next];
                  nextBtn?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
                  nextBtn?.focus();
                });
              }
            }}
          >
            <ShellIcon name={tab.icon} size={16} />{tab.label}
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
    display: flex;
    flex: none;
  }

  .title {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 600;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }

  .back-link {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border-radius: var(--cui-radius-control);
    color: var(--cui-text-secondary);
    text-decoration: none;
    flex-shrink: 0;
  }

  .media-toggle {
    position: relative;
    display: inline-flex;
    flex-wrap: nowrap;
    align-items: center;
    min-height: var(--cui-touch-min);
    gap: 2px;
    padding: 4px;
    max-width: 100%;
    overflow-x: auto;
    scrollbar-width: none;
    scroll-padding-inline: 28px;
    background: var(--cui-surface-2);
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
    inset: 4px auto 4px 0;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-active);
    border: 1px solid var(--cui-glass-border-active);
    opacity: 0;
    pointer-events: none;
  }

  .u416-th.is-ready {
    opacity: 1;
  }

  .page-header-tab {
    position: relative;
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: 36px;
    padding-inline: var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-sm)/1.3 var(--cui-font-body);
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .page-header-tab.active {
    color: var(--cui-primary);
  }

  .media-toggle:not(.thumb-ready) .page-header-tab.active {
    background: var(--cui-surface-active);
  }

  .page-header-tab:focus-visible {
    outline-offset: -2px;
  }

  @media (hover: hover) {
    .page-header-tab:hover:not(.active),
    .back-link:hover {
      background: var(--cui-surface-hover);
      color: var(--cui-text-primary);
    }

    .media-toggle:not(:has(:focus-visible)) .u416-th.is-ready {
      transition: transform var(--cui-duration-fast) var(--cui-ease-out);
    }
  }

  @media (pointer: coarse) {
    .page-header-tab {
      min-height: var(--cui-touch-min);
    }
  }
</style>
