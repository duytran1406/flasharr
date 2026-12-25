<!-- Lucian UX/UI Prompt #042 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#042 -->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';

  export interface LucianWizardStep {
    id: string;
    label: string;
  }

  interface Props {
    steps: LucianWizardStep[];
    current?: number;
    ariaLabel?: string;
    backLabel?: string;
    nextLabel?: string;
    finishLabel?: string;
    hideFooter?: boolean;
    frameless?: boolean;
    canNext?: boolean;
    canSelectStep?: (index: number) => boolean;
    onstepchange?: (index: number) => void;
    onback?: () => void;
    onnext?: () => void;
    onfinish?: () => void;
    children?: Snippet;
  }

  let {
    steps,
    current = $bindable(0),
    ariaLabel = 'Wizard steps',
    backLabel = 'Back',
    nextLabel = 'Next',
    finishLabel = 'Get started',
    hideFooter = false,
    frameless = false,
    canNext = true,
    canSelectStep,
    onstepchange,
    onback,
    onnext,
    onfinish,
    children,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let lastIndex = $state(0);
  let slideDir = $state<1 | -1>(1);
  let animTick = $state(0);

  $effect(() => {
    if (current === lastIndex) return;
    slideDir = current > lastIndex ? 1 : -1;
    lastIndex = current;
    animTick += 1;
  });

  let isLast = $derived(current >= steps.length - 1);
  let progress = $derived(steps.length > 1 ? current / (steps.length - 1) : 1);

  function goTo(i: number) {
    if (i < 0 || i >= steps.length || i === current) return;
    const allowed = canSelectStep ? canSelectStep(i) : i < current;
    if (!allowed) return;
    if (onstepchange) {
      onstepchange(i);
    } else {
      current = i;
    }
  }

  function handlePrev() {
    if (current <= 0) return;
    if (onback) {
      onback();
    } else {
      current = current - 1;
    }
  }

  function handleNext() {
    if (!canNext) return;
    if (isLast) {
      onfinish?.();
    } else if (onnext) {
      onnext();
    } else {
      current = current + 1;
    }
  }

  onMount(() => {
    return () => {};
  });
</script>

<div bind:this={root} class="ux u042" class:is-last={isLast} class:is-frameless={frameless}>
  <ol class="u042-steps" aria-label={ariaLabel}>
    <li class="u042-line" aria-hidden="true" style:--p={progress.toFixed(3)}><i></i></li>
    {#each steps as step, k (step.id)}
      {@const done = k < current}
      {@const cur = k === current}
      {@const selectable = canSelectStep ? canSelectStep(k) : done}
      <li class="u042-st" class:done class:cur class:is-selectable={selectable && !cur}>
        <button
          class="u042-dot"
          type="button"
          tabindex={selectable || cur ? 0 : -1}
          disabled={!selectable && !cur}
          aria-current={cur ? 'step' : undefined}
          aria-label="Step {k + 1}, {step.label}{done ? ', done. Press to go back' : cur ? ', current step' : ''}"
          onclick={() => goTo(k)}
        >
          <span>{k + 1}</span>
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8.4l3 3 6-6.4" /></svg>
        </button>
        <small>{step.label}</small>
      </li>
    {/each}
  </ol>

  <div class="u042-view" aria-live="polite">
    {#key animTick}
      <div class="u042-pane-anim" class:from-next={slideDir === 1} class:from-prev={slideDir === -1}>
        {@render children?.()}
      </div>
    {/key}
  </div>

  {#if !hideFooter}
    <div class="u042-foot">
      <button
        class="u042-b u042-prev"
        type="button"
        aria-disabled={current === 0}
        disabled={current === 0}
        onclick={handlePrev}
      >
        {backLabel}
      </button>
      <button
        class="u042-b u042-next"
        type="button"
        disabled={!canNext}
        onclick={handleNext}
      >
        {isLast ? finishLabel : nextLabel}
      </button>
    </div>
  {/if}
</div>

<style>
  :global(.u042) {
    position: relative;
    width: 100%;
    max-width: 100%;
    display: flex;
    flex-direction: column;
    padding: 18px 18px 16px;
    border-radius: 22px;
    background: var(--ux-surface);
    box-shadow:
      0 0 0 1px var(--ux-line),
      0 24px 48px -32px var(--ux-shadow-strong);
  }
  :global(.u042.is-frameless) {
    padding: 0;
    border-radius: 0;
    background: transparent;
    box-shadow: none;
  }
  :global(.u042-steps) {
    position: relative;
    display: flex;
    justify-content: space-between;
    margin: 0 6px;
    padding: 0;
    list-style: none;
  }
  :global(.u042-line) {
    position: absolute;
    left: 28px;
    right: 28px;
    top: 16px;
    height: 3px;
    border-radius: 2px;
    background: var(--ux-surface-3);
  }
  :global(.u042-line i) {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--ux-grad, var(--ux-accent));
    transform-origin: 0 50%;
    transform: scaleX(var(--p, 0));
    transition: transform 0.6s var(--ux-ease, cubic-bezier(0.22, 1, 0.36, 1));
  }
  :global(.u042-st) {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    min-width: 56px;
  }
  :global(.u042-dot) {
    position: relative;
    width: 34px;
    height: 34px;
    border: 0;
    padding: 0;
    border-radius: 50%;
    background: var(--ux-surface);
    box-shadow: inset 0 0 0 2px var(--ux-line-2);
    font-size: 13px;
    font-weight: 780;
    color: var(--ux-ink-3);
    display: grid;
    place-items: center;
    cursor: default;
    transition:
      box-shadow 0.35s,
      background-color 0.35s,
      color 0.35s,
      transform 0.45s var(--ux-spring, cubic-bezier(0.34, 1.56, 0.64, 1));
  }
  :global(.u042-st.is-selectable .u042-dot) {
    cursor: pointer;
  }
  :global(.u042-st.is-selectable .u042-dot:hover) {
    box-shadow: inset 0 0 0 2px var(--ux-accent);
    color: var(--ux-accent);
  }
  :global(.u042-dot:disabled) {
    opacity: 0.72;
  }
  :global(.u042-dot:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 3px;
  }
  :global(.u042-dot svg) {
    position: absolute;
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0;
  }
  :global(.u042-dot path) {
    stroke-dasharray: 16;
    stroke-dashoffset: 16;
    transition: stroke-dashoffset 0.35s var(--ux-ease, cubic-bezier(0.22, 1, 0.36, 1)) 0.1s;
  }
  :global(.u042-st.cur .u042-dot) {
    box-shadow:
      inset 0 0 0 2px var(--ux-accent),
      0 0 0 5px var(--ux-accent-soft);
    color: var(--ux-accent);
    transform: scale(1.08);
  }
  :global(.u042-st.done .u042-dot) {
    background: var(--ux-accent);
    box-shadow: none;
    color: var(--ux-accent-ink);
    cursor: pointer;
  }
  :global(.u042-st.done .u042-dot span) {
    opacity: 0;
  }
  :global(.u042-st.done .u042-dot svg) {
    opacity: 1;
  }
  :global(.u042-st.done .u042-dot path) {
    stroke-dashoffset: 0;
  }
  :global(.u042-st small) {
    font-size: 11px;
    font-weight: 700;
    color: var(--ux-ink-3);
    white-space: nowrap;
    transition: color 0.3s;
  }
  :global(.u042-st.cur small),
  :global(.u042-st.done small) {
    color: var(--ux-ink);
  }
  :global(.u042-view) {
    position: relative;
    flex: 1;
    margin-top: 16px;
    min-height: 0;
  }
  :global(.u042.is-frameless .u042-view) {
    margin-top: 0;
  }
  :global(.u042-pane-anim.from-next) {
    animation: u042-in-next 0.28s var(--ux-ease, cubic-bezier(0.22, 1, 0.36, 1)) both;
  }
  :global(.u042-pane-anim.from-prev) {
    animation: u042-in-prev 0.28s var(--ux-ease, cubic-bezier(0.22, 1, 0.36, 1)) both;
  }
  @keyframes u042-in-next {
    from {
      opacity: 0;
      transform: translateX(16px);
    }
    to {
      opacity: 1;
      transform: translateX(0);
    }
  }
  @keyframes u042-in-prev {
    from {
      opacity: 0;
      transform: translateX(-16px);
    }
    to {
      opacity: 1;
      transform: translateX(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u042-line i),
    :global(.u042-dot),
    :global(.u042-dot path),
    :global(.u042-st small) {
      transition: none;
    }
    :global(.u042-pane-anim.from-next),
    :global(.u042-pane-anim.from-prev) {
      animation: none;
    }
  }
  :global(.u042-foot) {
    display: flex;
    gap: 8px;
    margin-top: 14px;
  }
  :global(.u042-b) {
    height: 46px;
    border: 0;
    border-radius: 14px;
    font-size: 14.5px;
    font-weight: 700;
    transition:
      transform 0.35s var(--ux-spring, cubic-bezier(0.34, 1.56, 0.64, 1)),
      opacity 0.3s,
      background-color 0.3s;
  }
  :global(.u042-b:active:not(:disabled)) {
    transform: scale(0.96);
  }
  :global(.u042-b:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  :global(.u042-prev) {
    min-width: 96px;
    padding: 0 16px;
    background: var(--ux-surface-2);
    color: var(--ux-ink);
  }
  :global(.u042-prev[aria-disabled='true']),
  :global(.u042-b:disabled) {
    opacity: 0.35;
    cursor: not-allowed;
  }
  :global(.u042-next) {
    flex: 1;
    padding: 0 18px;
    background: var(--ux-ink);
    color: var(--ux-page);
  }
  :global(.u042.is-last .u042-next) {
    background: var(--ux-mint);
    color: var(--ux-accent-ink);
  }
  @media (max-width: 520px) {
    :global(.u042-steps) {
      margin: 0;
    }
    :global(.u042-st) {
      min-width: 0;
      flex: 1;
    }
    :global(.u042-st small) {
      font-size: 10px;
      white-space: normal;
      text-align: center;
      line-height: 1.15;
    }
  }
</style>
