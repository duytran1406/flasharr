<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<script lang="ts" module>
  export interface SegmentedOption<T extends string = string> {
    value: T;
    label: string;
    count?: number;
    disabled?: boolean;
    controls?: string;
  }
</script>

<script lang="ts" generics="T extends string = string">
  import { onMount } from 'svelte';

  interface Props {
    options: readonly SegmentedOption<T>[];
    value: T;
    onChange: (value: T) => void;
    typography?: 'ui' | 'mono';
    size?: 'sm' | 'md';
    ariaLabel?: string;
    class?: string;
  }

  let {
    options,
    value,
    onChange,
    typography = 'ui',
    size = 'md',
    ariaLabel = 'Options',
    class: cls = '',
  }: Props = $props();

  let track: HTMLDivElement;
  let thumb: HTMLSpanElement;
  let previous: HTMLElement | null = null;

  function align(animate: boolean) {
    if (!track || !thumb) return;
    const tab = track.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
    thumb.hidden = !tab;
    if (!tab) {
      previous = null;
      return;
    }
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const rightward = !!previous && tab.offsetLeft > previous.offsetLeft;
    thumb.style.transitionDuration =
      !previous || !animate || reduced ? '0s' : rightward ? '.62s, .38s' : '.38s, .62s';
    thumb.style.top = `${tab.offsetTop}px`;
    thumb.style.height = `${tab.offsetHeight}px`;
    thumb.style.left = `${tab.offsetLeft}px`;
    thumb.style.right = `${track.clientWidth - tab.offsetLeft - tab.offsetWidth}px`;
    previous = tab;
  }

  $effect(() => {
    void value;
    void options.length;
    align(true);
  });

  onMount(() => {
    const observer = new ResizeObserver(() => align(false));
    observer.observe(track);
    for (const tab of track.querySelectorAll<HTMLElement>('[role="tab"]')) {
      observer.observe(tab);
    }
    align(false);
    return () => observer.disconnect();
  });

  function handleKeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
    const items = [...track.querySelectorAll<HTMLButtonElement>('[role="tab"]')].filter(
      (btn) => !btn.disabled,
    );
    const index = items.indexOf(event.target as HTMLButtonElement);
    if (index < 0) return;
    const next =
      event.key === 'ArrowRight'
        ? index + 1
        : event.key === 'ArrowLeft'
          ? index - 1
          : event.key === 'Home'
            ? 0
            : event.key === 'End'
              ? items.length - 1
              : null;
    if (next === null) return;
    event.preventDefault();
    const target = items[(next + items.length) % items.length];
    target.focus({ preventScroll: true });
    target.click();
  }
</script>

<div
  bind:this={track}
  class="cui-seg cui-seg--{size} {cls}"
  class:cui-seg--mono={typography === 'mono'}
  role="tablist"
  aria-label={ariaLabel}
  tabindex="-1"
  onkeydown={handleKeydown}
>
  <span class="cui-seg-thumb" aria-hidden="true" bind:this={thumb}></span>
  {#each options as option (option.value)}
    {@const active = option.value === value}
    <button
      type="button"
      role="tab"
      aria-selected={active}
      aria-controls={option.controls}
      tabindex={active ? 0 : -1}
      disabled={option.disabled}
      class="cui-seg-btn"
      onclick={() => {
        if (!option.disabled && option.value !== value) onChange(option.value);
      }}
    >
      <span>{option.label}</span>
      {#if option.count !== undefined}
        <span class="cui-seg-count">{option.count}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .cui-seg {
    position: relative;
    display: inline-flex;
    align-items: stretch;
    gap: 2px;
    min-width: 0;
    max-width: 100%;
    overflow-x: auto;
    scrollbar-width: none;
    isolation: isolate;
    padding: 3px;
    border: 1px solid var(--cui-control-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
    background:
      linear-gradient(135deg, var(--cui-control-border) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--cui-control-border) 0 7px, transparent 7.3px),
      var(--cui-control-inset);
    background-origin: border-box;
    box-shadow: inset 0 2px 6px var(--cui-shadow-color);
  }
  .cui-seg::-webkit-scrollbar {
    display: none;
  }

  .cui-seg-thumb {
    position: absolute;
    z-index: 0;
    box-sizing: border-box;
    border: 1px solid var(--cui-control-selected-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--cui-control-selected-border) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--cui-control-selected-border) 0 5.5px, transparent 5.8px),
      var(--cui-control-selected-bg);
    background-origin: border-box;
    box-shadow: var(--cui-control-glow);
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 28%, transparent));
    pointer-events: none;
    transition-property: left, right;
    transition-timing-function: var(--cui-ease-spring-glide);
  }

  .cui-seg-btn {
    position: relative;
    z-index: 1;
    appearance: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xxs);
    border: 1px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-body);
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
    flex: none;
    transition: color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .cui-seg--sm .cui-seg-btn {
    min-height: 30px;
    padding: 0 var(--cui-space-sm);
    font-size: var(--cui-text-xs);
  }
  .cui-seg--md .cui-seg-btn {
    min-height: 32px;
    padding: 0 var(--cui-space-md);
    font-size: var(--cui-text-sm);
  }
  .cui-seg--mono .cui-seg-btn {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .cui-seg-btn[aria-selected='true'] {
    color: var(--cui-primary);
  }
  .cui-seg-btn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  .cui-seg-btn:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }
  @media (hover: hover) {
    .cui-seg-btn:hover:not(:disabled, [aria-selected='true']) {
      color: var(--cui-text-primary);
    }
  }

  .cui-seg-count {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.7rem;
    opacity: 0.85;
  }

  @media (pointer: coarse) {
    .cui-seg--sm .cui-seg-btn,
    .cui-seg--md .cui-seg-btn {
      min-height: var(--cui-touch-min);
    }
  }
  @media (forced-colors: active) {
    .cui-seg-thumb {
      background: Highlight;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-seg-thumb {
      transition: none;
    }
  }
</style>
