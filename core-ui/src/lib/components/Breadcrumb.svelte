<!-- Lucian UX/UI Prompt #415 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#415 -->
<script lang="ts" module>
  export interface BreadcrumbItem {
    label: string;
    href?: string;
    isHome?: boolean;
    onClick?: () => void;
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    items: readonly BreadcrumbItem[];
    /** Render the current (last) breadcrumb label as an `<h1>`. */
    currentAsHeading?: boolean;
    /** Minimum trail length before folding middle steps behind `…` (defaults to 5 on desktop, 4 below 1024px). */
    foldThreshold?: number;
    ariaLabel?: string;
    class?: string;
  }

  let {
    items,
    currentAsHeading = false,
    foldThreshold,
    ariaLabel = 'Breadcrumb',
    class: cls = '',
  }: Props = $props();

  let expanded = $state(false);
  let isCompact = $state(false);
  let olEl = $state<HTMLOListElement | null>(null);

  onMount(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return;
    const mq = window.matchMedia('(max-width: 1023px)');
    const sync = () => (isCompact = mq.matches);
    sync();
    mq.addEventListener?.('change', sync);
    return () => mq.removeEventListener?.('change', sync);
  });

  const trailKey = $derived(items.map((item) => `${item.label}:${item.href ?? ''}`).join('|'));

  $effect(() => {
    void trailKey;
    expanded = false;
  });

  const activeThreshold = $derived(foldThreshold ?? (isCompact ? 4 : 5));
  const canFold = $derived(items.length >= activeThreshold && items.length >= 4);
  const hiddenCount = $derived(canFold ? items.length - 2 : 0);

  function isHidden(index: number): boolean {
    return canFold && !expanded && index >= 1 && index <= items.length - 2;
  }

  function revealHidden() {
    expanded = true;
    queueMicrotask(() => {
      const firstRevealed = olEl?.querySelector<HTMLElement>('[data-bc-index="1"] a, [data-bc-index="1"] button');
      firstRevealed?.focus({ preventScroll: true });
    });
  }
</script>

{#if items.length > 0}
  <nav class="u415-bc {cls}" aria-label={ariaLabel}>
    <ol class="u415-ol" bind:this={olEl}>
      {#each items as item, i (`${i}-${item.label}`)}
        {@const isCurrent = i === items.length - 1}
        {@const isHome = item.isHome ?? i === 0}
        {@const hidden = isHidden(i)}

        {#if i === 1 && canFold}
          {@const moreShut = expanded}
          <li class="u415-li" class:is-shut={moreShut} inert={moreShut}>
            <span>
              <span class="u415-in">
                <span class="u415-sep" aria-hidden="true">
                  <svg viewBox="0 0 10 10">
                    <path d="M3.8 2 6.8 5l-3 3" />
                  </svg>
                </span>
                <button
                  type="button"
                  class="u415-more"
                  aria-label="Show {hiddenCount} hidden {hiddenCount === 1 ? 'step' : 'steps'}"
                  aria-expanded={expanded}
                  onclick={revealHidden}
                >
                  …
                </button>
              </span>
            </span>
          </li>
        {/if}

        <li class="u415-li" class:is-shut={hidden} inert={hidden} data-bc-index={i}>
          <span>
            <span class="u415-in">
              {#if i > 0}
                <span class="u415-sep" aria-hidden="true">
                  <svg viewBox="0 0 10 10">
                    <path d="M3.8 2 6.8 5l-3 3" />
                  </svg>
                </span>
              {/if}

              {#if isCurrent && !isHome}
                {#if currentAsHeading}
                  <h1 class="u415-cur" aria-current="page" title={item.label}>{item.label}</h1>
                {:else}
                  <span class="u415-cur" aria-current="page" title={item.label}>{item.label}</span>
                {/if}
              {:else if item.href}
                <a
                  class="u415-a"
                  class:hm={isHome}
                  href={item.href}
                  aria-label={isHome ? item.label || 'Home' : undefined}
                  aria-current={isCurrent ? 'page' : undefined}
                  onclick={(e) => {
                    if (item.onClick) {
                      e.preventDefault();
                      item.onClick();
                    }
                  }}
                >
                  {#if isHome}
                    <svg viewBox="0 0 16 16" aria-hidden="true">
                      <path d="M2.5 7 8 2.5 13.5 7v6.5H9.8V10H6.2v3.5H2.5z" />
                    </svg>
                  {:else}
                    {item.label}
                  {/if}
                </a>
              {:else if item.onClick}
                <button
                  type="button"
                  class="u415-a"
                  class:hm={isHome}
                  aria-label={isHome ? item.label || 'Home' : undefined}
                  onclick={item.onClick}
                >
                  {#if isHome}
                    <svg viewBox="0 0 16 16" aria-hidden="true">
                      <path d="M2.5 7 8 2.5 13.5 7v6.5H9.8V10H6.2v3.5H2.5z" />
                    </svg>
                  {:else}
                    {item.label}
                  {/if}
                </button>
              {:else}
                <span class="u415-cur" aria-current={isCurrent ? 'page' : undefined} title={item.label}>
                  {item.label}
                </span>
              {/if}
            </span>
          </span>
        </li>
      {/each}
    </ol>
  </nav>
{/if}

<style>
  .u415-bc {
    display: flex;
    align-items: center;
    height: var(--cui-control-height);
    max-width: 100%;
    min-width: 0;
    padding: 0 8px 0 4px;
    border-radius: var(--cui-radius-card);
    background: color-mix(in srgb, var(--cui-surface-2) 55%, transparent);
    border: 1px solid var(--cui-line);
    color: var(--cui-text-primary);
  }
  .u415-ol {
    display: flex;
    align-items: center;
    margin: 0;
    padding: 0;
    list-style: none;
    min-width: 0;
    overflow: hidden;
  }
  .u415-li {
    display: grid;
    grid-template-columns: 1fr;
    opacity: 1;
    transition:
      grid-template-columns 0.55s cubic-bezier(0.25, 1, 0.35, 1),
      opacity 0.3s var(--cui-ease-out);
  }
  .u415-li > span {
    display: flex;
    align-items: center;
    min-width: 0;
    overflow: hidden;
  }
  .u415-li.is-shut {
    grid-template-columns: 0fr;
    opacity: 0;
    transition:
      grid-template-columns 0.45s cubic-bezier(0.5, 0, 0.2, 1),
      opacity 0.2s;
  }
  .u415-li.is-shut .u415-in {
    transform: translateX(-10px) scale(0.9);
  }
  .u415-in {
    display: flex;
    align-items: center;
    min-width: 0;
    transition: transform 0.6s cubic-bezier(0.3, 1.6, 0.5, 1);
  }
  .u415-sep {
    display: grid;
    place-items: center;
    width: 16px;
    flex: none;
    color: var(--cui-text-tertiary);
  }
  .u415-sep svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .u415-a,
  .u415-more {
    display: flex;
    align-items: center;
    height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--cui-radius-md);
    background: none;
    font: 550 var(--cui-text-sm) / 1 var(--cui-font-body);
    color: var(--cui-text-secondary);
    text-decoration: none;
    white-space: nowrap;
    cursor: pointer;
    transition:
      color 0.2s,
      background-color 0.2s;
  }
  @media (hover: hover) {
    .u415-a:hover,
    .u415-more:hover {
      color: var(--cui-text-primary);
      background: var(--cui-surface-hover);
    }
  }
  .u415-a.hm {
    padding: 0 7px;
  }
  .u415-a.hm svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .u415-more {
    padding: 0 8px;
    font-weight: 800;
    letter-spacing: 0.1em;
  }
  .u415-cur {
    display: flex;
    align-items: center;
    margin: 0;
    height: 32px;
    padding: 0 8px;
    max-width: min(38ch, 34vw);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 700 var(--cui-text-sm) / 1.2 var(--cui-font-heading);
    letter-spacing: -0.01em;
    color: var(--cui-text-primary);
  }
  .u415-a:focus-visible,
  .u415-more:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .u415-li,
    .u415-in,
    .u415-a,
    .u415-more {
      transition: none !important;
    }
  }
</style>
