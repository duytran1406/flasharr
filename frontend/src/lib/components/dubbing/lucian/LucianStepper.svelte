<!-- Lucian UX/UI Prompt #444 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#444 -->
<script lang="ts">
  import { onMount } from 'svelte';

  export interface LucianStepperItem {
    id: string;
    label: string;
    disabled?: boolean;
  }

  interface Props {
    steps: LucianStepperItem[];
    current?: number;
    ariaLabel?: string;
    allowJump?: boolean;
    onselect?: (index: number, step: LucianStepperItem) => void;
  }

  let {
    steps,
    current = $bindable(0),
    ariaLabel = 'Steps',
    allowJump = true,
    onselect,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let olEl: HTMLOListElement | undefined = $state();
  let prevIndex = $state(0);
  let rm = $state(false);
  let liveText = $derived(steps[current]?.label ?? '');

  function canJumpTo(index: number): boolean {
    if (steps[index]?.disabled) return false;
    if (allowJump) return true;
    return index <= current;
  }

  function go(index: number, focus = false) {
    if (index < 0 || index >= steps.length) return;
    if (!canJumpTo(index)) return;
    prevIndex = current;
    current = index;
    onselect?.(index, steps[index]);
    if (focus) {
      const btn = olEl?.querySelectorAll<HTMLButtonElement>('.u444-dot')[index];
      btn?.focus({ preventScroll: true });
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    e.stopPropagation();
    const next = Math.max(0, Math.min(steps.length - 1, current + d));
    if (next !== current && canJumpTo(next)) go(next, true);
  }

  function lineDelay(k: number): string {
    const step = rm ? 0 : 0.26;
    const on = k < current;
    const d =
      on && k >= prevIndex
        ? (k - prevIndex) * step
        : !on && k < prevIndex
          ? (prevIndex - 1 - k) * step * 0.6
          : 0;
    return `${d.toFixed(2)}s`;
  }

  function stepDelay(k: number): string {
    const step = rm ? 0 : 0.26;
    const done = k < current;
    const d = done && k >= prevIndex ? (k - prevIndex) * step + step : 0;
    return `${d.toFixed(2)}s`;
  }

  onMount(() => {
    prevIndex = current;
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    rm = mq.matches;
    const onChange = (e: MediaQueryListEvent) => {
      rm = e.matches;
    };
    mq.addEventListener('change', onChange);
    return () => {
      mq.removeEventListener('change', onChange);
    };
  });
</script>

<div bind:this={root} class="ux u444">
  <ol
    bind:this={olEl}
    class="u444-st"
    aria-label={ariaLabel}
    onkeydown={handleKeydown}
  >
    {#each steps as step, i (step.id)}
      {@const done = i < current}
      {@const isCur = i === current}
      {@const pct = steps.length > 0 ? 100 / steps.length : 100}
      {#if i > 0}
        <li
          class="u444-ln"
          class:is-on={i <= current}
          aria-hidden="true"
          style:left="calc({(i - 0.5) * pct}% + 22px)"
          style:width="calc({pct}% - 44px)"
          style:--d={lineDelay(i - 1)}
        >
          <i></i>
        </li>
      {/if}
      <li
        class="u444-s"
        class:is-done={done}
        class:is-cur={isCur}
        aria-current={isCur ? 'step' : undefined}
        style:--d={stepDelay(i)}
      >
        <button
          type="button"
          class="u444-dot"
          tabindex={isCur ? 0 : -1}
          disabled={!canJumpTo(i) && !isCur}
          aria-label="{step.label}{done ? ', completed' : isCur ? ', current step' : ''}"
          style:--d={stepDelay(i)}
          onclick={() => {
            if (i !== current) go(i, false);
          }}
        >
          <b>{i + 1}</b>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
        </button>
        <span aria-hidden="true">{step.label}</span>
      </li>
    {/each}
  </ol>
  <p class="u444-live" role="status">{liveText}</p>
</div>

<style>
  :global(.u444) {
    position: relative;
    width: 100%;
    max-width: 100%;
    display: grid;
    place-items: center;
    padding: 8px 0 4px;
  }
  :global(.u444-st) {
    position: relative;
    display: flex;
    width: 100%;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  :global(.u444-ln) {
    position: absolute;
    top: 17px;
    height: 3px;
    border-radius: 2px;
    background: var(--ux-line-2);
    overflow: hidden;
  }
  :global(.u444-ln i) {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--ux-accent);
    transform-origin: 0 50%;
    transform: scaleX(0);
    transition: transform 0.32s cubic-bezier(0.5, 0, 0.4, 1);
    transition-delay: var(--d, 0s);
  }
  :global(.u444-ln.is-on i) {
    transform: none;
  }
  :global(.u444-s) {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }
  :global(.u444-dot) {
    position: relative;
    z-index: 1;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--ux-surface-2);
    box-shadow: inset 0 0 0 2px var(--ux-line-2);
    font-size: 13.5px;
    font-weight: 700;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
    transform: scale(var(--k, 1));
    transition:
      background-color 0.25s var(--ux-ease),
      box-shadow 0.25s var(--ux-ease),
      color 0.25s,
      transform 0.45s cubic-bezier(0.34, 1.7, 0.5, 1);
    transition-delay: var(--d, 0s);
  }
  :global(.u444-dot:hover:not(:disabled)) {
    --k: 1.07;
  }
  :global(.u444-dot:active:not(:disabled)) {
    --k: 0.9;
    transition-delay: 0s;
  }
  :global(.u444-dot:disabled) {
    cursor: default;
  }
  :global(.u444-dot b),
  :global(.u444-dot svg) {
    grid-area: 1/1;
    transition:
      opacity 0.2s,
      transform 0.5s cubic-bezier(0.3, 1.8, 0.5, 1);
    transition-delay: var(--d, 0s);
  }
  :global(.u444-dot svg) {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
    opacity: 0;
    transform: scale(0.2) rotate(-30deg);
  }
  :global(.u444-s.is-done .u444-dot) {
    background: var(--ux-accent);
    box-shadow: inset 0 0 0 2px var(--ux-accent);
    color: var(--ux-accent-ink);
  }
  :global(.u444-s.is-done .u444-dot b) {
    opacity: 0;
    transform: scale(0.4);
  }
  :global(.u444-s.is-done .u444-dot svg) {
    opacity: 1;
    transform: none;
  }
  :global(.u444-s.is-cur .u444-dot) {
    box-shadow: inset 0 0 0 2px var(--ux-accent);
    color: var(--ux-accent);
  }
  :global(.u444-s.is-cur .u444-dot::after) {
    content: '';
    position: absolute;
    inset: -6px;
    border-radius: 50%;
    box-shadow: 0 0 0 2px var(--ux-accent-soft);
    animation: u444-breathe 2s ease-in-out infinite;
  }
  @keyframes u444-breathe {
    50% {
      transform: scale(1.12);
      opacity: 0.5;
    }
  }
  :global(.u444 .u444-dot:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 6px;
  }
  :global(.u444-s span) {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--ux-ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
    text-align: center;
    transition: color 0.25s;
    transition-delay: var(--d, 0s);
  }
  :global(.u444-s.is-done span) {
    color: var(--ux-ink-2);
  }
  :global(.u444-s.is-cur span) {
    color: var(--ux-ink);
    font-weight: 700;
  }
  :global(.u444-live) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @media (max-width: 480px) {
    :global(.u444-dot) {
      width: 30px;
      height: 30px;
      font-size: 12px;
    }
    :global(.u444-ln) {
      top: 14px;
    }
    :global(.u444-s span) {
      font-size: 10px;
    }
  }
</style>
