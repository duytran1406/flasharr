<!-- Lucian UX/UI Prompt #449 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#449 -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { ChevronLeft, ChevronRight } from 'lucide-svelte';

  interface Props {
    currentPage: number;
    totalPages: number;
    onPage: (page: number) => void;
    ariaLabel?: string;
  }

  let { currentPage, totalPages, onPage, ariaLabel = 'Downloads pagination' }: Props = $props();

  type SlotValue = number | '';

  interface SlotAnim {
    outText: string;
    inText: string;
    back: boolean;
    key: number;
  }

  const safeTotal = $derived(Math.max(1, Math.trunc(totalPages || 1)));
  const safeCur = $derived(Math.min(Math.max(1, Math.trunc(currentPage || 1)), safeTotal));

  function computeSlots(c: number, total: number): SlotValue[] {
    if (total <= 7) {
      return Array.from({ length: total }, (_, idx) => idx + 1);
    }
    if (c <= 4) return [1, 2, 3, 4, 5, '', total];
    if (c >= total - 3) return [1, '', total - 4, total - 3, total - 2, total - 1, total];
    return [1, '', c - 1, c, c + 1, '', total];
  }

  const slots = $derived(computeSlots(safeCur, safeTotal));
  const activeSlotIdx = $derived(Math.max(0, slots.indexOf(safeCur)));

  let pillEl = $state<HTMLSpanElement | null>(null);
  let prevPage = 0;
  let prevSlots: SlotValue[] = [];
  let animKey = 0;
  let slotAnims = $state<Record<number, SlotAnim | undefined>>({});
  const timers = new SvelteSet<ReturnType<typeof setTimeout>>();

  function scheduleCleanup(fn: () => void, ms: number) {
    const id = setTimeout(() => {
      timers.delete(id);
      fn();
    }, ms);
    timers.add(id);
  }

  function isReducedMotion(): boolean {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function triggerSquash() {
    if (!pillEl || isReducedMotion()) return;
    pillEl.classList.remove('is-sq');
    void pillEl.offsetWidth;
    pillEl.classList.add('is-sq');
  }

  $effect(() => {
    const nextPage = safeCur;
    const nextSlots = slots;

    if (prevPage === 0) {
      prevPage = nextPage;
      prevSlots = nextSlots.slice();
      return;
    }

    const back = nextPage < prevPage;
    if (nextPage !== prevPage) {
      triggerSquash();
    }

    if (!isReducedMotion()) {
      const nextAnims: Record<number, SlotAnim | undefined> = {};
      let changed = false;
      nextSlots.forEach((v, idx) => {
        const oldVal = prevSlots[idx];
        if (oldVal !== undefined && String(oldVal) !== String(v)) {
          changed = true;
          animKey += 1;
          const k = animKey;
          nextAnims[idx] = {
            outText: oldVal === '' ? '…' : String(oldVal),
            inText: v === '' ? '…' : String(v),
            back,
            key: k,
          };
          scheduleCleanup(() => {
            if (slotAnims[idx]?.key === k) {
              slotAnims = { ...slotAnims, [idx]: undefined };
            }
          }, 420);
        }
      });
      if (changed) {
        slotAnims = { ...slotAnims, ...nextAnims };
      }
    }

    prevPage = nextPage;
    prevSlots = nextSlots.slice();
  });

  onDestroy(() => {
    for (const id of timers) clearTimeout(id);
    timers.clear();
  });

  function go(n: number) {
    const target = Math.max(1, Math.min(safeTotal, Math.trunc(n)));
    if (target === safeCur) return;
    onPage(target);
  }
</script>

<div class="ux u449">
  <nav class="u449-nav" aria-label={ariaLabel}>
    <button
      type="button"
      class="u449-ar u449-pv"
      aria-label="Previous page"
      disabled={safeCur <= 1}
      onclick={() => go(safeCur - 1)}
    >
      <ChevronLeft size={16} aria-hidden="true" />
    </button>

    <div class="u449-sl" style:--cols={slots.length}>
      <span
        bind:this={pillEl}
        class="u449-pill"
        style:--x={`${activeSlotIdx * 34}px`}
        aria-hidden="true"
      ></span>
      {#each slots as v, idx (idx)}
        {@const anim = slotAnims[idx]}
        {@const isDots = v === ''}
        {@const txt = isDots ? '…' : String(v)}
        <button
          type="button"
          class="u449-n"
          class:is-dots={isDots}
          class:is-back={anim?.back ?? false}
          aria-hidden={isDots ? 'true' : undefined}
          tabindex={isDots ? -1 : 0}
          aria-label={isDots ? undefined : `Page ${v}`}
          aria-current={v === safeCur ? 'page' : undefined}
          data-v={v}
          onclick={() => {
            if (!isDots) go(v);
          }}
        >
          {#if anim}
            {#key anim.key}
              <span class="is-out" aria-hidden="true">{anim.outText}</span>
              <span class="is-in">{anim.inText}</span>
            {/key}
          {:else}
            <span>{txt}</span>
          {/if}
        </button>
      {/each}
    </div>

    <button
      type="button"
      class="u449-ar u449-nx"
      aria-label="Next page"
      disabled={safeCur >= safeTotal}
      onclick={() => go(safeCur + 1)}
    >
      <ChevronRight size={16} aria-hidden="true" />
    </button>
  </nav>
  <p class="u449-live" role="status" aria-live="polite">Page {safeCur} of {safeTotal}</p>
</div>

<style>
  .u449 {
    position: relative;
    display: inline-flex;
    align-items: center;
    max-width: 100%;
  }

  .u449-nav {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px;
    border: 1px solid var(--cui-control-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
    background:
      linear-gradient(135deg, var(--cui-control-border) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--cui-control-border) 0 7px, transparent 7.3px),
      var(--ux-surface-2);
    background-origin: border-box;
    box-shadow: 0 10px 26px -18px var(--ux-shadow-strong);
    max-width: 100%;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .u449-nav::-webkit-scrollbar {
    display: none;
  }

  .u449-ar {
    width: 32px;
    height: 36px;
    flex: none;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: none;
    color: var(--ux-ink-2);
    cursor: pointer;
    transition:
      background 0.2s,
      color 0.2s,
      opacity 0.25s,
      transform 0.35s var(--ux-spring);
  }

  .u449-ar:hover:not(:disabled) {
    background: var(--ux-surface-3);
    color: var(--ux-ink);
  }

  .u449-ar:active:not(:disabled) {
    transform: scale(0.9);
  }

  .u449-ar:disabled {
    opacity: 0.3;
    cursor: default;
  }

  .u449 button:focus-visible {
    outline: 2px solid var(--ux-accent);
    outline-offset: 1px;
  }

  .u449-sl {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--cols, 7), 32px);
    gap: 2px;
    flex: none;
  }

  .u449-pill {
    position: absolute;
    left: 0;
    top: 0;
    width: 32px;
    height: 36px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--ux-accent);
    transform: translateX(var(--x, 0px));
    transition: transform 0.55s var(--ux-spring);
    pointer-events: none;
  }

  .u449-pill:global(.is-sq) {
    animation: u449-sq 0.55s var(--ux-ease);
  }

  @keyframes u449-sq {
    35% {
      scale: 1.22 0.9;
    }
  }

  .u449-n {
    position: relative;
    width: 32px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: none;
    font-size: 13px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    color: var(--ux-ink-2);
    cursor: pointer;
    overflow: hidden;
    transition:
      color 0.3s,
      background 0.2s;
  }

  .u449-n:hover:not(.is-dots):not([aria-current]) {
    background: var(--ux-surface-3);
    color: var(--ux-ink);
  }

  .u449-n[aria-current] {
    color: var(--ux-accent-ink);
  }

  .u449-n.is-dots {
    cursor: default;
    color: var(--ux-ink-3);
    pointer-events: none;
  }

  .u449-n span {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }

  .u449-n span.is-in {
    animation: u449-in 0.4s var(--ux-spring);
  }

  .u449-n span.is-out {
    animation: u449-out 0.3s var(--ux-ease) forwards;
  }

  .u449-n.is-back span.is-in {
    animation-name: u449-in-b;
  }

  .u449-n.is-back span.is-out {
    animation-name: u449-out-b;
  }

  @keyframes u449-in {
    from {
      transform: translateY(22px);
      opacity: 0;
    }
  }

  @keyframes u449-out {
    to {
      transform: translateY(-22px);
      opacity: 0;
    }
  }

  @keyframes u449-in-b {
    from {
      transform: translateY(-22px);
      opacity: 0;
    }
  }

  @keyframes u449-out-b {
    to {
      transform: translateY(22px);
      opacity: 0;
    }
  }

  .u449-live {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  @media (max-width: 400px) {
    .u449-nav {
      gap: 2px;
      padding: 4px;
    }
    .u449-ar {
      width: 28px;
      height: 34px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u449-pill,
    .u449-ar,
    .u449-n {
      transition: none !important;
    }
    .u449-pill:global(.is-sq),
    .u449-n span.is-in,
    .u449-n span.is-out {
      animation: none !important;
    }
  }
</style>
