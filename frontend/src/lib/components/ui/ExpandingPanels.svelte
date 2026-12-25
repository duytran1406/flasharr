<!-- Lucian UX/UI Prompt #389 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#389 -->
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
    if (e.key === 'ArrowRight') nextIdx = (idx + 1) % items.length;
    else if (e.key === 'ArrowLeft') nextIdx = (idx - 1 + items.length) % items.length;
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
    --u389-std-h: clamp(540px, calc(100dvh - 210px), 740px);
    position: relative;
    display: flex;
    gap: 8px;
    width: 100%;
    height: var(--u389-h, var(--u389-std-h));
    min-width: 0;
    min-height: 520px;
    padding: 8px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-lg);
    background: var(--ux-surface-2);
    box-shadow:
      0 0 0 1px var(--ux-line),
      0 24px 50px -32px var(--ux-shadow-strong);
    overflow: hidden;
  }

  .u389.fill-height {
    flex: 1;
    height: 100%;
    min-height: 520px;
  }

  .u389-p {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 0 0 var(--u389-collapsed-w, 58px);
    min-width: var(--u389-collapsed-w, 58px);
    height: 100%;
    min-height: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
    overflow: hidden;
    background: var(--bg), var(--ux-surface);
    color: var(--ux-ink);
    box-shadow: inset 0 0 0 1px var(--ux-line);
    transition:
      flex-grow 0.6s cubic-bezier(0.3, 1, 0.3, 1),
      box-shadow 0.3s var(--ux-ease),
      background-color 0.3s var(--ux-ease);
  }

  .u389-p:not(.on) {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 20%, var(--cui-surface-3)) 0%,
      color-mix(in srgb, var(--cui-surface-3) 86%, var(--cui-text-primary) 14%) 52%,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 12%, var(--cui-surface-2)) 100%
    );
    box-shadow: inset 0 0 0 1px
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 38%, var(--cui-line-strong));
  }

  .u389-p:not(.on):hover {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 28%, var(--cui-surface-3)) 0%,
      color-mix(in srgb, var(--cui-surface-3) 82%, var(--cui-text-primary) 18%) 52%,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 16%, var(--cui-surface-2)) 100%
    );
    box-shadow: inset 0 0 0 1px
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 68%, var(--cui-line-strong));
  }

  .u389-p::before {
    content: '';
    position: absolute;
    inset: 0 0 auto;
    height: 3px;
    background: var(--u389-accent, var(--ux-accent));
    opacity: 0.72;
    pointer-events: none;
    z-index: 3;
    transition: opacity 0.3s var(--ux-ease);
  }

  .u389-p.on::before {
    opacity: 1;
  }

  .u389-p.on {
    flex: 1 0 var(--u389-collapsed-w, 58px);
    box-shadow: inset 0 0 0 1px
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 42%, var(--ux-line));
  }

  .u389-content :global(.bento-card:hover) {
    transform: none;
  }

  .u389-trig {
    position: absolute;
    inset: 0;
    z-index: 2;
    border: 0;
    padding: 14px 16px;
    background: transparent;
    color: var(--cui-text-primary);
    text-align: left;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    transition:
      background-color 0.25s var(--ux-ease),
      color 0.25s var(--ux-ease);
  }

  .u389-trig:hover {
    color: var(--cui-text-primary);
    background: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 8%, transparent);
  }

  .u389-trig:focus-visible {
    outline: 2px solid var(--u389-accent, var(--ux-accent));
    outline-offset: -3px;
  }

  .u389-p.on .u389-trig {
    position: relative;
    inset: auto;
    flex: none;
    min-height: 60px;
    padding: 12px 20px;
    border-bottom: 1px solid var(--ux-line);
    color: var(--cui-text-primary);
  }

  .u389-head {
    position: static;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .u389-head-copy {
    position: static;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .u389-ic {
    position: absolute;
    left: 50%;
    top: 16px;
    transform: translateX(-50%);
    width: 34px;
    height: 34px;
    display: grid;
    place-items: center;
    clip-path: var(--cui-chamfer-xs);
    color: var(--u389-accent, var(--ux-accent));
    background: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 18%, var(--cui-surface-2));
    box-shadow: inset 0 0 0 1px
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 45%, transparent);
    transition:
      transform 0.45s var(--ux-spring),
      left 0.45s var(--ux-spring),
      top 0.45s var(--ux-spring);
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
    width: 32px;
    height: 32px;
    flex: none;
  }

  .u389.banner-header .u389-p.on .u389-trig {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    gap: 0;
    min-height: 0;
    padding: 0;
    overflow: hidden;
    background: transparent;
    border-bottom: 1px solid
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 32%, var(--ux-line));
  }

  .u389-banner-head {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    padding: 10px 18px;
    overflow: hidden;
    background: color-mix(in srgb, var(--cui-surface-1) 92%, transparent);
    font-family: var(--cui-font-mono);
  }

  .u389-banner-head::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      color-mix(in srgb, var(--cui-surface-0) 42%, transparent) 1px,
      transparent 1px
    );
    background-size: 6px 6px;
    mask-image: linear-gradient(to right, #000, transparent 70%);
    pointer-events: none;
  }

  .u389-banner-head > * {
    position: relative;
    z-index: 1;
  }

  .u389-banner-title-row {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    flex: none;
  }

  .u389-banner-mini-ic {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    flex: none;
    color: var(--u389-accent, var(--ux-accent));
  }

  .u389-banner-mini-ic :global(img) {
    width: 20px;
    height: 20px;
    object-fit: contain;
    display: block;
  }

  .u389-banner-title {
    color: var(--cui-text-primary);
    font-size: 0.78rem;
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.12em;
    white-space: nowrap;
  }

  .u389-banner-sub {
    flex: 1;
    min-width: 0;
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    color: var(--ux-ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .u389-banner-hero {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 56px;
    width: 100%;
    overflow: hidden;
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 20%, transparent),
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 7%, transparent) 52%,
      color-mix(in srgb, var(--cui-surface-0) 78%, transparent)
    );
  }

  .u389-banner-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      color-mix(in srgb, var(--cui-surface-0) 42%, transparent) 1px,
      transparent 1px
    );
    background-size: 6px 6px;
    pointer-events: none;
  }

  .u389-banner-ring {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    color: var(--u389-accent, var(--ux-accent));
    background: radial-gradient(
      circle,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 28%, transparent) 0%,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 8%, transparent) 58%,
      transparent 76%
    );
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 42%, transparent),
      0 0 24px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 36%, transparent);
  }

  .u389-banner-ring :global(img) {
    width: 28px;
    height: 28px;
    object-fit: contain;
    display: block;
    filter: drop-shadow(
        0 0 10px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 68%, transparent)
      )
      drop-shadow(
        0 0 20px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 32%, transparent)
      );
  }

  .u389-banner-ring :global(svg) {
    filter: drop-shadow(
        0 0 10px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 68%, transparent)
      )
      drop-shadow(
        0 0 20px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 32%, transparent)
      );
  }

  .u389.banner-header .u389-p.on .u389-st {
    display: inline-flex;
    align-items: center;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-trig {
    flex-direction: column;
    justify-content: center;
    align-items: center;
    text-align: center;
    gap: 14px;
    padding: 24px 16px;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-head {
    flex-direction: column;
    align-items: center;
    gap: 12px;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-head-copy {
    align-items: center;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-ic {
    position: static;
    left: auto;
    top: auto;
    transform: none;
    width: 58px;
    height: 58px;
    border-radius: 50%;
    clip-path: none;
    background: radial-gradient(
      circle,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 28%, transparent) 0%,
      color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 8%, transparent) 58%,
      transparent 76%
    );
    box-shadow:
      0 0 0 1px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 42%, transparent),
      0 0 22px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 32%, transparent);
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-ic :global(img) {
    width: 38px;
    height: 38px;
    filter: drop-shadow(
      0 0 10px color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 62%, transparent)
    );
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
    line-height: 1.28;
  }

  .u389.wide-collapsed .u389-p:not(.on) .u389-st {
    display: inline-flex;
    align-items: center;
  }

  .u389-lb {
    position: absolute;
    left: 50%;
    bottom: 20px;
    white-space: nowrap;
    font-family: var(--cui-font-heading);
    font-size: 15px;
    font-weight: 800;
    letter-spacing: 0.02em;
    color: var(--cui-text-primary);
    text-shadow: 0 1px 8px var(--cui-shadow-color);
    transform-origin: 0 0;
    transform: rotate(-90deg) translate(0, -50%);
    transition:
      transform 0.5s var(--ux-spring),
      left 0.5s var(--ux-spring),
      bottom 0.5s var(--ux-spring),
      font-size 0.4s var(--ux-ease);
  }

  .u389-p.on .u389-lb {
    position: static;
    left: auto;
    bottom: auto;
    transform: none;
    font-size: 18px;
    font-weight: 800;
    letter-spacing: -0.01em;
    color: var(--cui-text-primary);
    text-shadow: none;
  }

  .u389-sub {
    display: none;
    font-size: var(--cui-text-xs);
    color: var(--ux-ink-2);
    line-height: 1.35;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .u389-p.on .u389-sub {
    display: block;
  }

  .u389-st {
    display: none;
    flex: none;
    padding: 3px 10px;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 30%, var(--ux-line));
    background: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 8%, var(--ux-surface-2));
    color: var(--cui-text-secondary);
    font: 700 0.6875rem/1.25 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.02em;
    white-space: nowrap;
  }

  .u389-p.on .u389-st {
    display: inline-flex;
    align-items: center;
    border-color: color-mix(in srgb, var(--u389-accent, var(--ux-accent)) 42%, var(--ux-line));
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
    padding: 16px 20px 18px;
    gap: 14px;
    opacity: 0;
    visibility: hidden;
    transform: translateY(12px);
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    scrollbar-gutter: stable;
    pointer-events: none;
    transition:
      opacity 0.2s var(--ux-ease),
      transform 0.4s var(--ux-spring),
      visibility 0.2s;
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
    transition-delay: 0.22s;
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
