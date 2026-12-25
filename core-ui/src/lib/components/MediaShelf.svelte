<!-- Lucian UX/UI Prompt #339 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#339 -->
<script lang="ts" generics="T">
  import { onMount, type Snippet } from 'svelte';

  interface Props {
    items: T[];
    card: Snippet<[T, number, boolean]>;
    title?: string;
    heading?: Snippet;
    keyExtractor?: (item: T, index: number) => string | number;
    top10?: boolean;
    cardHeight?: string;
    class?: string;
  }

  let {
    items,
    card,
    title,
    heading,
    keyExtractor,
    top10 = false,
    cardHeight,
    class: cls = '',
  }: Props = $props();
  let track: HTMLDivElement;
  let row: HTMLDivElement;
  let hoveredIndex = $state<number | null>(null);
  let x = $state(0);
  let max = $state(0);
  let width = $state(0);
  const atStart = $derived(x <= 1);
  const atEnd = $derived(x >= max - 1);
  const fraction = $derived(width / (max + width || 1));
  let frame = 0;
  let drag: { id: number; start: number; offset: number; samples: [number, number][] } | null =
    null;
  let moved = false;

  function stop() {
    cancelAnimationFrame(frame);
    track?.classList.remove('is-gliding');
  }

  onMount(() => {
    const observer = new ResizeObserver(() => {
      stop();
      width = track.clientWidth;
      max = Math.max(0, track.scrollWidth - width);
      x = track.scrollLeft;
    });
    observer.observe(track);
    observer.observe(row);
    return () => {
      observer.disconnect();
      stop();
    };
  });

  // Scroll the real track, not a translated clone: Tab, touch and wheel stay native.
  function glide(delta: number, velocity = 0) {
    const [first, second] = row.children;
    if (!first || !second) return;
    stop();
    const step = second.getBoundingClientRect().left - first.getBoundingClientRect().left;
    if (step <= 0) return;
    const from = track.scrollLeft;
    const snapped = Math.round((from + velocity * 0.28) / step) * step;
    const to = Math.max(0, Math.min(max, snapped + delta * step));
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
      track.scrollLeft = to;
      return;
    }
    const start = performance.now();
    const duration = Math.min(650, 260 + Math.abs(to - from) * 0.9);
    track.classList.add('is-gliding');
    function paint(now: number) {
      const t = Math.max(0, Math.min(1, (now - start) / duration));
      track.scrollLeft = from + (to - from) * (1 - (1 - t) ** 3);
      if (t < 1) frame = requestAnimationFrame(paint);
      else stop();
    }
    frame = requestAnimationFrame(paint);
  }

  function startDrag(e: PointerEvent) {
    stop();
    moved = false;
    if (e.pointerType !== 'mouse' || e.button !== 0 || !max) return;
    drag = {
      id: e.pointerId,
      start: e.clientX,
      offset: track.scrollLeft,
      samples: [[performance.now(), e.clientX]],
    };
  }

  function moveDrag(e: PointerEvent) {
    if (!drag || drag.id !== e.pointerId) return;
    const dx = drag.start - e.clientX;
    if (!moved && Math.abs(dx) < 5) return;
    if (!moved) {
      moved = true;
      track.setPointerCapture(e.pointerId);
      track.classList.add('is-drag');
    }
    track.scrollLeft = drag.offset + dx;
    drag.samples.push([performance.now(), e.clientX]);
    if (drag.samples.length > 6) drag.samples.shift();
  }

  function endDrag(e: PointerEvent) {
    if (!drag || drag.id !== e.pointerId) return;
    const samples = drag.samples;
    drag = null;
    if (!moved) return;
    track.classList.remove('is-drag');
    const [t0, left] = samples[0];
    const [t1, right] = samples[samples.length - 1];
    const dt = (t1 - t0) / 1000;
    const velocity = dt > 0.01 && performance.now() - t1 < 100 ? (left - right) / dt : 0;
    glide(0, Math.max(-1800, Math.min(1800, velocity)));
  }

  function keydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
    if ((e.target as Element).closest('input, textarea, select, [contenteditable]')) return;
    const slot = (e.target as HTMLElement).closest('[data-index]');
    if (!slot) return;
    const next = e.key === 'ArrowRight' ? slot.nextElementSibling : slot.previousElementSibling;
    const target = next?.querySelector<HTMLElement>(
      'a[href]:not([tabindex="-1"]),button:not(:disabled)',
    );
    if (target) {
      e.preventDefault();
      stop();
      target.focus();
    }
  }
</script>

<section class="ux u339 row-wrapper {cls}" style:--card-h={cardHeight} aria-label={title}>
  {#if heading || title || max > 0}
    <div class="u339-hd">
      {#if heading}{@render heading()}{:else if title}<h2 class="row-title">{title}</h2>{/if}
      {#if max > 0}
        <button
          type="button"
          aria-label="Previous card"
          aria-disabled={atStart}
          onclick={() => !atStart && glide(-1)}
        >
          <svg viewBox="0 0 14 14" aria-hidden="true"><path d="M9 2.5L4.5 7 9 11.5" /></svg>
        </button>
        <button
          type="button"
          aria-label="Next card"
          aria-disabled={atEnd}
          onclick={() => !atEnd && glide(1)}
        >
          <svg viewBox="0 0 14 14" aria-hidden="true"><path d="M5 2.5L9.5 7 5 11.5" /></svg>
        </button>
      {/if}
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions (cards are keyboard-operable links) -->
  <div
    bind:this={track}
    class="u339-tr row-track no-scrollbar"
    class:top10-track={top10}
    role="list"
    onpointerdown={startDrag}
    onpointermove={moveDrag}
    onpointercancel={endDrag}
    onpointerup={endDrag}
    onpointerleave={(e) => {
      if (!moved) endDrag(e);
    }}
    ondragstart={(e) => e.preventDefault()}
    onwheel={stop}
    onkeydown={keydown}
    onscroll={() => (x = track.scrollLeft)}
    onclickcapture={(e) => {
      if (moved && e.detail) {
        e.preventDefault();
        e.stopPropagation();
        moved = false;
      }
    }}
  >
    <div class="u339-rw" bind:this={row} role="presentation">
      {#each items as item, index (keyExtractor ? keyExtractor(item, index) : index)}
        <div
          class="card-slot"
          class:top10-slot={top10}
          role="listitem"
          data-index={index}
          onpointerenter={(e) => {
            if (e.pointerType === 'mouse') hoveredIndex = index;
          }}
          onpointerleave={() => (hoveredIndex = null)}
          onfocusin={() => (hoveredIndex = index)}
          onfocusout={() => (hoveredIndex = null)}
        >
          {#if top10}<span class="top10-number" aria-hidden="true">{index + 1}</span>{/if}
          {@render card(item, index, hoveredIndex === index)}
        </div>
      {/each}
    </div>
  </div>
  {#if max > 0}
    <div class="u339-pg" aria-hidden="true">
      <i style:width={`${fraction * 100}%`} style:transform={`translateX(${(x / width) * 100}%)`}
      ></i>
    </div>
  {/if}
</section>

<style>
  .row-wrapper {
    width: 100%;
    min-width: 0;
    container-type: inline-size;
    --inset: var(--shelf-inset, var(--cui-screen-margin));
  }
  .u339-hd {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding-inline: var(--inset);
  }
  .row-title {
    margin-inline-end: auto;
    font-size: var(--cui-text-xl);
  }
  .u339-hd button {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    background: var(--cui-surface-2);
    box-shadow: inset 0 0 0 1px var(--cui-line);
    color: var(--cui-text-primary);
    border: 0;
    border-radius: 50%;
    transition:
      opacity 0.2s,
      transform 0.15s;
  }
  .u339-hd button[aria-disabled='true'] {
    opacity: 0.35;
    cursor: default;
  }
  .u339-hd svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.9;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .u339-pg {
    height: 4px;
    border-radius: 2px;
    margin-inline: var(--inset);
    background: var(--cui-line);
    overflow: hidden;
  }
  .u339-pg i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--cui-primary);
    transition: transform 0.3s;
  }
  .u339-tr {
    overflow-x: auto;
    scroll-snap-type: x mandatory;
    scroll-padding-inline: var(--inset);
    overscroll-behavior-x: contain;
    touch-action: pan-y;
    user-select: none;
  }
  .u339-tr.is-drag,
  .u339-tr.is-gliding {
    scroll-snap-type: none;
  }
  .u339-tr.is-drag,
  .u339-tr.is-drag :global(*) {
    cursor: grabbing;
  }
  .u339-rw {
    display: flex;
    width: max-content;
    gap: var(--cui-space-md);
    padding: var(--cui-space-sm) var(--inset);
  }
  .u339-rw:empty {
    padding: 0;
  }
  .card-slot {
    position: relative;
    scroll-snap-align: start;
    width: var(--shelf-width, auto);
  }
  .top10-slot {
    display: flex;
    align-items: flex-end;
    padding-inline-start: 2.5rem;
  }
  .top10-number {
    position: absolute;
    left: 0;
    bottom: 0;
    font: 800 calc(var(--card-h, 264px) * 0.6)/0.75 var(--cui-font-heading);
    color: transparent;
    -webkit-text-stroke: 2px var(--cui-line-strong);
  }
  @media (prefers-reduced-motion: no-preference) {
    .u339-hd button[aria-disabled='false']:active {
      transform: scale(0.92);
    }
  }
  @media (pointer: coarse) {
    .u339-hd button {
      width: var(--cui-touch-min);
      height: var(--cui-touch-min);
    }
  }
  @media (max-width: 768px) {
    .card-slot {
      --card-h: 170px;
    }
  }
</style>
