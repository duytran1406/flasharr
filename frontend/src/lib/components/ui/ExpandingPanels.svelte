<!-- Lucian UX/UI Prompt #389 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#389 -->
<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  export interface ExpandingPanelItem {
    id: string;
    title: string;
    summary?: string;
    statusText?: string;
    accent?: string;
    bg?: string;
  }

  interface Props {
    items: ExpandingPanelItem[];
    ariaLabel: string;
    initialActiveId?: string;
    requestedActiveId?: string | null;
    minHeight?: string;
    fillHeight?: boolean;
    headerVariant?: 'default' | 'banner';
    collapsedWidth?: string;
    panelIcon?: Snippet<[string, boolean]>;
    panelContent: Snippet<[string, boolean]>;
  }

  let {
    items,
    ariaLabel,
    initialActiveId,
    requestedActiveId = null,
    minHeight = '340px',
    fillHeight = false,
    headerVariant = 'default',
    collapsedWidth = '58px',
    panelIcon,
    panelContent,
  }: Props = $props();

  let activeId = $state<string>('');
  let buttonRefs: Array<HTMLButtonElement | null> = [];

  $effect(() => {
    if (requestedActiveId && items.some((item) => item.id === requestedActiveId)) {
      activeId = requestedActiveId;
    }
  });

  const resolvedActiveId = $derived.by(() => {
    if (activeId && items.some((item) => item.id === activeId)) return activeId;
    if (initialActiveId && items.some((item) => item.id === initialActiveId)) {
      return initialActiveId;
    }
    return items[0]?.id ?? '';
  });

  function openIndex(idx: number) {
    const item = items[idx];
    if (!item) return;
    activeId = item.id;
  }

  function onStripKeydown(e: KeyboardEvent, idx: number) {
    let nextIdx = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') nextIdx = (idx + 1) % items.length;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp')
      nextIdx = (idx - 1 + items.length) % items.length;
    else if (e.key === 'Home') nextIdx = 0;
    else if (e.key === 'End') nextIdx = items.length - 1;
    if (nextIdx < 0) return;
    e.preventDefault();
    openIndex(nextIdx);
    buttonRefs[nextIdx]?.focus();
  }
</script>

<div
  class="ux u389"
  class:fill-height={fillHeight}
  class:banner-header={headerVariant === 'banner'}
  class:wide-collapsed={collapsedWidth !== '58px'}
  role="region"
  aria-label={ariaLabel}
  style:--u389-min-h={minHeight}
  style:--u389-collapsed-w={collapsedWidth}
>
  {#each items as item, idx (item.id)}
    {@const isOpen = item.id === resolvedActiveId}
    <section
      class="u389-p"
      class:on={isOpen}
      style:--u389-accent={item.accent ?? 'var(--ux-accent)'}
      style:--bg={item.bg ?? 'transparent'}
    >
      <button
        bind:this={buttonRefs[idx]}
        type="button"
        class="u389-trig"
        aria-expanded={isOpen}
        aria-controls={`u389-body-${item.id}`}
        onclick={() => openIndex(idx)}
        onkeydown={(e) => onStripKeydown(e, idx)}
      >
        {#if headerVariant === 'banner' && isOpen}
          <span class="u389-banner-head">
            <span class="u389-banner-title-row">
              {#if panelIcon}
                <span class="u389-banner-mini-ic" aria-hidden="true">
                  {@render panelIcon(item.id, false)}
                </span>
              {/if}
              <span class="u389-banner-title">{item.title}</span>
            </span>
            {#if item.summary}
              <span class="u389-banner-sub">{item.summary}</span>
            {/if}
            {#if item.statusText}
              <span class="u389-st">{item.statusText}</span>
            {/if}
          </span>
          <span class="u389-banner-hero" aria-hidden="true">
            <span class="u389-banner-dots"></span>
            <span class="u389-banner-ring">
              {#if panelIcon}
                {@render panelIcon(item.id, true)}
              {/if}
            </span>
          </span>
        {:else}
          <span class="u389-head">
            {#if panelIcon}
              <span class="u389-ic" aria-hidden="true">
                {@render panelIcon(item.id, isOpen)}
              </span>
            {/if}
            <span class="u389-head-copy">
              <span class="u389-lb">{item.title}</span>
              {#if item.summary}
                <span class="u389-sub" aria-hidden={!isOpen}>{item.summary}</span>
              {/if}
            </span>
          </span>
          {#if item.statusText}
            <span class="u389-st" aria-hidden={!isOpen}>{item.statusText}</span>
          {/if}
        {/if}
      </button>

      <div id={`u389-body-${item.id}`} class="u389-ds" inert={!isOpen ? true : undefined}>
        <div class="u389-content">
          {@render panelContent(item.id, isOpen)}
        </div>
      </div>
    </section>
  {/each}
</div>

<style>
  .u389 {
    --u389-std-h: clamp(560px, calc(100dvh - 196px), 780px);
    position: relative;
    display: flex;
    gap: 10px;
    width: 100%;
    height: var(--u389-h, var(--u389-std-h));
    min-width: 0;
    min-height: 540px;
    padding: 10px;
    border-radius: var(--cui-radius-card, 8px);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-0);
    box-shadow: 0 20px 44px -28px color-mix(in srgb, #000000 72%, transparent);
    overflow: hidden;
  }

  .u389.fill-height {
    flex: 1;
    height: 100%;
    min-height: 540px;
  }

  .u389-p {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 0 0 var(--u389-collapsed-w, 64px);
    min-width: var(--u389-collapsed-w, 64px);
    height: 100%;
    min-height: 0;
    border-radius: var(--cui-radius-card, 8px);
    overflow: hidden;
    background: var(--bg), var(--cui-surface-1);
    color: var(--ux-ink);
    border: 1px solid var(--cui-line);
    box-shadow: none;
    transition:
      flex-grow 0.48s cubic-bezier(0.22, 1, 0.36, 1),
      border-color 0.25s var(--ux-ease),
      box-shadow 0.3s var(--ux-ease),
      background-color 0.25s var(--ux-ease);
  }

  .u389-p:not(.on) {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 10%, var(--cui-surface-1)) 0%,
      var(--cui-surface-1) 44%,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 6%, var(--cui-surface-1)) 100%
    );
    border-color: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 22%, var(--cui-line));
  }

  .u389-p:not(.on):hover {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 16%, var(--cui-surface-2)) 0%,
      color-mix(in srgb, var(--cui-surface-2) 94%, var(--cui-surface-1)) 44%,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 10%, var(--cui-surface-1)) 100%
    );
    border-color: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 52%, var(--cui-line));
  }

  .u389-p::before {
    content: '';
    position: absolute;
    inset: 0 0 auto;
    height: 2px;
    background: var(--u389-accent, var(--ux-accent));
    opacity: 0.45;
    pointer-events: none;
    z-index: 3;
    transition: opacity 0.28s var(--ux-ease);
  }

  .u389-p:not(.on):hover::before {
    opacity: 0.85;
  }

  .u389-p.on::before {
    opacity: 1;
  }

  .u389-p.on {
    flex: 1 0 var(--u389-collapsed-w, 64px);
    border-color: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 38%, var(--cui-line));
    box-shadow: 0 12px 32px -22px
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 35%, transparent);
  }

  .u389-content :global(.bento-card:hover) {
    transform: none;
  }

  .u389-trig {
    position: absolute;
    inset: 0;
    z-index: 2;
    border: 0;
    padding: 16px 20px;
    background: transparent;
    color: var(--cui-text-primary);
    text-align: left;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    transition:
      background-color 0.2s var(--ux-ease),
      color 0.2s var(--ux-ease);
  }

  .u389-trig:hover {
    color: var(--cui-text-primary);
    background: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 5%, transparent);
  }

  .u389-trig:focus-visible {
    outline: 2px solid var(--u389-accent, var(--ux-accent));
    outline-offset: -2px;
  }

  .u389-p.on .u389-trig {
    position: relative;
    inset: auto;
    flex: none;
    min-height: 70px;
    padding: 16px 24px;
    border-bottom: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-1) 85%, transparent);
    color: var(--cui-text-primary);
  }

  .u389-head {
    position: static;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }

  .u389-head-copy {
    position: static;
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .u389-ic {
    position: absolute;
    left: 50%;
    top: 16px;
    transform: translateX(-50%);
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-card, 8px);
    color: var(--u389-accent, var(--ux-accent));
    background: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 12%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 30%, var(--cui-line));
    transition:
      transform 0.4s cubic-bezier(0.22, 1, 0.36, 1),
      left 0.4s cubic-bezier(0.22, 1, 0.36, 1),
      top 0.4s cubic-bezier(0.22, 1, 0.36, 1),
      background-color 0.25s var(--ux-ease),
      border-color 0.25s var(--ux-ease);
  }

  .u389-ic :global(img) {
    width: 22px;
    height: 22px;
    object-fit: contain;
    display: block;
  }

  .u389-p.on .u389-ic {
    position: static;
    left: auto;
    top: auto;
    transform: none;
    width: 38px;
    height: 38px;
    flex: none;
  }

  /* Unified refined header for banner variant (no dot-matrix stripe slab or shouting all-caps) */
  .u389.banner-header .u389-p.on .u389-trig {
    position: relative;
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    min-height: 70px;
    padding: 16px 24px;
    overflow: hidden;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 9%, var(--cui-surface-1)) 0%,
      color-mix(in srgb, var(--cui-surface-1) 92%, transparent) 60%
    );
    border-bottom: 1px solid var(--cui-line);
  }

  .u389-banner-head {
    position: relative;
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    min-height: 0;
    padding: 0;
    background: transparent;
    font-family: var(--cui-font-body);
  }

  .u389-banner-head > * {
    position: relative;
    z-index: 1;
  }

  .u389-banner-title-row {
    display: inline-flex;
    align-items: center;
    gap: 14px;
    flex: none;
  }

  .u389-banner-mini-ic {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    flex: none;
    border-radius: var(--cui-radius-card, 8px);
    color: var(--u389-accent, var(--ux-accent));
    background: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 12%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 30%, var(--cui-line));
  }

  .u389-banner-mini-ic :global(img) {
    width: 22px;
    height: 22px;
    object-fit: contain;
    display: block;
  }

  .u389-banner-title {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: 1.0625rem;
    font-weight: 700;
    letter-spacing: -0.015em;
    white-space: nowrap;
  }

  .u389-banner-sub {
    flex: 1;
    min-width: 0;
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
    white-space: normal;
  }

  .u389-banner-hero {
    display: none;
  }

  .u389.banner-header .u389-p.on .u389-st {
    display: inline-flex;
    align-items: center;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-trig {
    flex-direction: column;
    justify-content: flex-start;
    align-items: center;
    text-align: center;
    gap: 14px;
    padding: 28px 18px 24px;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-head {
    flex: 0 0 auto;
    flex-direction: column;
    align-items: center;
    gap: 14px;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-head-copy {
    align-items: center;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-ic {
    position: static;
    left: auto;
    top: auto;
    transform: none;
    width: 52px;
    height: 52px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 12%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 32%, var(--cui-line));
    box-shadow: 0 8px 24px -14px
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 60%, transparent);
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-ic :global(img) {
    width: 30px;
    height: 30px;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-lb {
    position: static;
    left: auto;
    bottom: auto;
    transform: none;
    white-space: normal;
    text-align: center;
    text-wrap: balance;
    max-width: 16ch;
    font-size: 0.9375rem;
    font-weight: 700;
    line-height: 1.3;
    color: var(--cui-text-primary);
    text-shadow: none;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-st {
    display: inline-flex;
    align-items: center;
    margin-top: auto;
  }

  .u389-lb {
    position: absolute;
    left: 50%;
    bottom: 24px;
    white-space: nowrap;
    font-family: var(--cui-font-heading);
    font-size: 13.5px;
    font-weight: 600;
    letter-spacing: 0.01em;
    color: var(--cui-text-secondary);
    text-shadow: none;
    transform-origin: 0 0;
    transform: rotate(-90deg) translate(0, -50%);
    transition:
      transform 0.44s cubic-bezier(0.22, 1, 0.36, 1),
      left 0.44s cubic-bezier(0.22, 1, 0.36, 1),
      bottom 0.44s cubic-bezier(0.22, 1, 0.36, 1),
      color 0.2s var(--ux-ease),
      font-size 0.3s var(--ux-ease);
  }

  .u389-p:not(.on):hover .u389-lb {
    color: var(--cui-text-primary);
  }

  .u389-p.on .u389-lb {
    position: static;
    left: auto;
    bottom: auto;
    transform: none;
    font-size: 1.0625rem;
    font-weight: 700;
    letter-spacing: -0.015em;
    color: var(--cui-text-primary);
    text-shadow: none;
  }

  .u389-sub {
    display: none;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
    white-space: normal;
  }

  .u389-p.on .u389-sub {
    display: block;
  }

  .u389-st {
    display: none;
    flex: none;
    padding: 4px 10px;
    border-radius: var(--cui-radius-tag, 6px);
    border: 1px solid color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 28%, var(--cui-line));
    background: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 8%, var(--cui-surface-2));
    color: var(--cui-text-secondary);
    font: 600 0.6875rem/1.25 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.01em;
    white-space: nowrap;
  }

  .u389-p.on .u389-st {
    display: inline-flex;
    align-items: center;
    border-color: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 36%, var(--cui-line));
    color: var(--cui-text-primary);
  }

  .u389-ds {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    padding: 20px 24px 22px;
    gap: 16px;
    opacity: 0;
    visibility: hidden;
    transform: translateY(8px);
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    pointer-events: none;
    transition:
      opacity 0.22s var(--ux-ease),
      transform 0.36s cubic-bezier(0.22, 1, 0.36, 1),
      visibility 0.22s;
  }

  .u389-p:not(.on) .u389-ds {
    position: absolute;
    inset: 0;
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
  }

  .u389-p.on .u389-ds {
    opacity: 1;
    visibility: visible;
    transform: none;
    pointer-events: auto;
    transition-delay: 0.14s;
  }

  .u389-content {
    display: flex;
    flex-direction: column;
    flex: 1 1 0;
    min-width: 0;
    min-height: 0;
    gap: var(--cui-space-md);
  }

  @media (max-width: 900px) {
    .u389,
    .u389.fill-height {
      flex: none;
      flex-direction: column;
      height: auto;
      min-height: 0;
      padding: 6px;
    }

    .u389-p {
      flex: none;
      min-width: 0;
      height: auto;
      min-height: 0;
    }

    .u389-p.on {
      flex: none;
    }

    .u389-trig {
      position: relative;
      inset: auto;
      min-height: 52px;
    }

    .u389-ic {
      position: static;
      left: auto;
      top: auto;
      transform: none;
      width: 30px;
      height: 30px;
      flex: none;
    }

    .u389-lb {
      position: static;
      left: auto;
      bottom: auto;
      transform: none;
      font-size: 15px;
      text-shadow: none;
    }

    .u389-p.on .u389-sub {
      white-space: normal;
    }

    .u389-st {
      display: inline-flex;
      align-items: center;
    }

    .u389-p:not(.on) .u389-ds {
      display: none;
    }

    .u389.wide-collapsed .u389-p:not(.on) .u389-trig {
      flex-direction: row;
      justify-content: space-between;
      text-align: left;
      padding: 12px 14px;
      gap: 10px;
    }

    .u389.wide-collapsed .u389-p:not(.on) .u389-head {
      flex-direction: row;
      gap: 10px;
    }

    .u389.wide-collapsed .u389-p:not(.on) .u389-ic {
      width: 32px;
      height: 32px;
    }

    .u389.wide-collapsed .u389-p:not(.on) .u389-ic :global(img) {
      width: 22px;
      height: 22px;
    }

    .u389-content {
      flex: none;
      min-height: auto;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u389-p,
    .u389-trig,
    .u389-ic,
    .u389-lb,
    .u389-ds {
      transition: none !important;
      transition-delay: 0s !important;
    }
  }
</style>
