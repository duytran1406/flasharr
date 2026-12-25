<!-- Lucian UX/UI Prompt #339 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#339 -->
<script lang="ts" generics="T">
  import { ChevronLeft, ChevronRight } from 'lucide-svelte';
  import { onDestroy, tick, untrack, type Snippet } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { prefersReducedMotion, Tween } from 'svelte/motion';

  interface Props {
    items: T[];
    loop?: boolean;
    autoplay?: boolean;
    autoplayTimeout?: number;
    currentIndex?: number;
    children: Snippet<[T, boolean]>;
  }

  let {
    items,
    loop = true,
    autoplay = true,
    autoplayTimeout = 6000,
    currentIndex = $bindable(0),
    children,
  }: Props = $props();

  // Unwrapped positions keep the two wings continuous across the loop seam.
  // #339 measures distance and velocity in a 208px card pitch.
  const STEP = 208;
  let target = $state(untrack(() => currentIndex));
  const position = new Tween(
    untrack(() => target),
    { easing: cubicOut },
  );
  let count = $derived(items.length);
  let width = $state(0);
  let pitch = $derived(Math.min(368, width * 0.44));
  let hovered = $state(false);
  let focused = $state(false);
  let dragging = $state(false);
  let track: HTMLElement;
  let pointer = $state<number | null>(null);
  let startX = 0,
    startY = 0,
    origin = 0;
  const samples: [number, number][] = [];
  let suppressClick = false;

  function indexOf(slot: number) {
    if (!count) return 0;
    return loop ? ((slot % count) + count) % count : Math.max(0, Math.min(slot, count - 1));
  }

  // Render just the visible arc, plus the destination during a fast throw.
  const slots = $derived.by(() => {
    if (count < 2) return count ? [0] : [];
    const center = Math.round(position.current);
    const visible = [center - 1, center, center + 1];
    if (!visible.includes(target)) visible.push(target);
    return loop ? visible : visible.filter((i) => i >= 0 && i < count);
  });

  function goTo(slot: number, instant = false) {
    target = loop ? slot : indexOf(slot);
    currentIndex = indexOf(target);
    const distance = Math.abs(target - position.current) * STEP;
    position.set(target, {
      duration: instant || prefersReducedMotion.current ? 0 : Math.min(650, 260 + distance * 0.9),
    });
  }

  $effect(() => {
    if (indexOf(target) !== currentIndex || (count <= 1 && target !== 0)) {
      untrack(() => goTo(indexOf(currentIndex), true));
    } else if (prefersReducedMotion.current) {
      position.set(target, { duration: 0 });
    }
  });

  $effect(() => {
    if (
      !autoplay ||
      count <= 1 ||
      prefersReducedMotion.current ||
      hovered ||
      focused ||
      pointer !== null
    )
      return;
    const timer = setInterval(() => goTo(target + 1), autoplayTimeout);
    return () => clearInterval(timer);
  });
  onDestroy(() => position.set(target, { duration: 0 }));

  function down(e: PointerEvent) {
    if (!e.isPrimary || e.button !== 0 || count < 2 || !pitch) return;
    pointer = e.pointerId;
    startX = e.clientX;
    startY = e.clientY;
    origin = position.current;
    position.set(origin, { duration: 0 });
    samples.length = 0;
    samples.push([performance.now(), startX]);
    suppressClick = false;
  }

  function move(e: PointerEvent) {
    if (pointer !== e.pointerId || !pitch) return;
    const dx = startX - e.clientX;
    if (!dragging) {
      if (Math.abs(dx) < Math.max(8, Math.abs(e.clientY - startY) * 1.25)) return;
      track.setPointerCapture(e.pointerId);
      dragging = suppressClick = true;
    }
    let x = origin + dx / pitch;
    if (!loop && x < 0) x /= 3;
    if (!loop && x > count - 1) x = count - 1 + (x - count + 1) / 3;
    position.set(x, { duration: 0 });
    samples.push([performance.now(), e.clientX]);
    if (samples.length > 6) samples.shift();
  }

  function release(e: PointerEvent) {
    if (pointer !== e.pointerId) return;
    pointer = null;
    if (dragging && e.type === 'pointerup' && pitch) {
      const [t, x] = samples[0];
      const [end, last] = samples[samples.length - 1];
      const dt = (end - t) / 1000;
      const speed = dt > 0.01 ? ((x - last) * STEP) / pitch / dt : 0;
      const v = Math.max(-1800, Math.min(1800, speed));
      const destination = Math.round(position.current + (v * 0.28) / STEP);
      goTo(count === 2 ? target + Math.sign(destination - target) : destination);
    } else if (origin !== target || dragging) goTo(target);
    dragging = false;
  }

  function click(e: MouseEvent) {
    if (suppressClick && e.detail > 0) {
      e.preventDefault();
      e.stopPropagation();
      suppressClick = false;
    }
  }

  async function navigate(e: KeyboardEvent) {
    if (e.key === ' ' && e.target instanceof HTMLAnchorElement) {
      e.preventDefault();
      e.target.click();
      return;
    }
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const to =
      e.key === 'ArrowLeft'
        ? target - 1
        : e.key === 'ArrowRight'
          ? target + 1
          : e.key === 'Home'
            ? 0
            : e.key === 'End'
              ? count - 1
              : null;
    if (to === null) return;
    e.preventDefault();
    goTo(to, true);
    await tick();
    track?.querySelector<HTMLElement>('.current a[href]')?.focus({ preventScroll: true });
  }
</script>

<!-- Native links and buttons share the carousel's keyboard handler. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class="carousel-3d-container ux u339"
  aria-label="Featured media"
  aria-roledescription="carousel"
  bind:clientWidth={width}
  onkeydown={navigate}
  onmouseenter={() => (hovered = true)}
  onmouseleave={() => (hovered = false)}
  onfocusin={() => (focused = true)}
  onfocusout={() => (focused = false)}
>
  <!-- The track delegates pointer input, leaving ordinary clicks on native links. -->
  <div
    class="u339-tr"
    class:dragging
    bind:this={track}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={release}
    onpointercancel={release}
    onlostpointercapture={(event) => {
      if (event.target === track) release(event);
    }}
    onpointerleave={release}
    onclickcapture={click}
  >
    {#each slots as slot (slot)}
      {@const i = indexOf(slot)}
      {@const diff = slot - position.current}
      {@const depth = Math.abs(diff)}
      <div
        class="carousel-3d-item"
        class:current={slot === target}
        inert={slot !== target}
        role="group"
        aria-roledescription="slide"
        aria-label={`${i + 1} of ${count}`}
        style:transform={`translateX(${diff * pitch}px) translateZ(${-220 * depth}px) rotateY(${-32 * diff}deg) scale(${Math.max(0.82, 1 - 0.08 * depth)})`}
        style:z-index={Math.round(100 - depth * 10)}
        style:opacity={Math.max(0, 1 - depth * 0.34)}
      >
        {@render children(items[i], slot === target)}
      </div>
    {/each}
  </div>
  {#if count > 1}
    <button
      class="cui-icon-button ctrl-btn prev"
      type="button"
      aria-label="Previous slide"
      disabled={!loop && currentIndex === 0}
      onclick={() => goTo(target - 1)}
    >
      <ChevronLeft size={20} aria-hidden="true" />
    </button>
    <button
      class="cui-icon-button ctrl-btn next"
      type="button"
      aria-label="Next slide"
      disabled={!loop && currentIndex === count - 1}
      onclick={() => goTo(target + 1)}
    >
      <ChevronRight size={20} aria-hidden="true" />
    </button>
    <div class="u339-pg" aria-hidden="true">
      <i style:width={`${100 / count}%`} style:transform={`translateX(${currentIndex * 100}%)`}></i>
    </div>
    <span class="sr-only" aria-live={autoplay && !focused && !hovered ? 'off' : 'polite'}>
      Slide {currentIndex + 1} of {count}
    </span>
  {/if}
</section>

<style>
  .carousel-3d-container {
    position: relative;
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) auto;
    row-gap: 8px;
    align-items: center;
    isolation: isolate;
    overflow: visible;
  }
  .u339-tr {
    grid-row: 1;
    grid-column: 1;
    display: grid;
    place-items: center;
    height: 100%;
    min-height: 0;
    padding-block: 6px;
    box-sizing: border-box;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    perspective: 1200px;
    touch-action: pan-y pinch-zoom;
    user-select: none;
    overflow-x: clip;
    overflow-y: visible;
    mask-image: linear-gradient(to right, transparent, black 5% 95%, transparent);
  }
  .carousel-3d-item {
    grid-area: 1 / 1;
    width: min(720px, 88%);
    height: min(352px, 100%);
    min-height: 0;
    border-radius: var(--cui-radius-xl);
    box-shadow: var(--cui-shadow-glass);
  }
  .carousel-3d-item:not(.current) {
    filter: blur(1.6px);
  }
  .current {
    box-shadow: var(--cui-shadow-glass), var(--cui-glow-primary);
  }
  .dragging,
  .dragging :global(a) {
    cursor: grabbing;
  }
  .ctrl-btn {
    position: absolute;
    grid-row: 1;
    grid-column: 1;
    align-self: center;
    z-index: 120;
    background: var(--cui-glass);
    color: var(--ux-ink);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    box-shadow: inset 0 0 0 1px var(--cui-glass-border);
    transition:
      opacity 0.2s,
      transform 0.15s;
  }
  .ctrl-btn:active {
    transform: scale(0.92);
  }
  .ctrl-btn:disabled {
    opacity: 0.35;
  }
  .prev {
    inset-inline-start: var(--cui-space-sm);
  }
  .next {
    inset-inline-end: var(--cui-space-sm);
  }
  .u339-pg {
    position: relative;
    grid-row: 2;
    grid-column: 1;
    justify-self: center;
    bottom: auto;
    margin-bottom: 2px;
    width: min(160px, 45%);
    height: 4px;
    border-radius: 0;
    overflow: hidden;
    background: var(--ux-line);
  }
  .u339-pg i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--ux-accent);
    transition: transform 0.3s;
  }
  @media (hover: hover) and (pointer: fine) {
    .ctrl-btn:hover {
      color: var(--ux-accent);
      box-shadow: inset 0 0 0 1px var(--cui-glass-border-active);
    }
  }
  @container stage (width < 535px) {
    .carousel-3d-item {
      width: 92%;
    }
    .prev {
      inset-inline-start: var(--cui-space-xxs);
    }
    .next {
      inset-inline-end: var(--cui-space-xxs);
    }
    .u339-pg {
      margin-bottom: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ctrl-btn,
    .u339-pg i {
      transition: none;
    }
    .ctrl-btn:active {
      transform: none;
    }
  }
</style>
