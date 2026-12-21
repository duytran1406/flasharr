<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<!--
  PageHeader — the single type-safe slot for the shell header.
  Replaces six routes writing innerHTML into #header-dynamic-content.
  Flasharr Cyber-Dark Elite language: uppercase tracked headings, cyan Lucide icons, mono tab controls.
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
            <ArrowLeft size={18} aria-hidden="true" />
          </a>
        {/if}
        <span class="title-icon" style:color={$pageHeader.accent ?? 'var(--cui-primary)'}>
          <ShellIcon name={$pageHeader.icon} size={20} />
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
            <ShellIcon name={tab.icon} size={15} />
            <span>{tab.label}</span>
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
    display: inline-flex;
    align-items: center;
    justify-content: center;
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
    width: 32px;
    height: 32px;
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-secondary);
    text-decoration: none;
    flex-shrink: 0;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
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
    inset: 4px auto 4px 0;
    border-radius: 6px;
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, transparent);
    box-shadow:
      0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 15%, transparent);
    opacity: 0;
    pointer-events: none;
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
    border-radius: 6px;
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .page-header-tab.active {
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 45%, transparent);
  }

  .media-toggle:not(.thumb-ready) .page-header-tab.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--cui-primary) 42%, transparent);
  }

  .page-header-tab:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  @media (hover: hover) {
    .back-link:hover {
      color: var(--cui-primary);
      background: var(--cui-surface-hover);
    }

    .page-header-tab:hover:not(.active) {
      color: var(--cui-text-primary);
    }

    .media-toggle:not(:has(:focus-visible)) .u416-th.is-ready {
      transition: transform var(--cui-duration-fast) var(--cui-ease-out);
    }
  }

  @media (pointer: coarse) {
    .media-toggle {
      height: auto;
      min-height: var(--cui-touch-min);
    }

    .page-header-tab {
      min-height: var(--cui-touch-min);
      height: auto;
    }
  }
</style>
