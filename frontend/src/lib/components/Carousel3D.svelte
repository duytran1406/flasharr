<script lang="ts" generics="T">
  import { ChevronLeft, ChevronRight } from 'lucide-svelte';
  import { tick, type Snippet } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';

  interface Props {
    items: T[];
    width?: number;
    height?: number;
    space?: number;
    perspective?: number;
    display?: number;
    loop?: boolean;
    autoplay?: boolean;
    autoplayTimeout?: number;
    currentIndex?: number;
    children: Snippet<[T, boolean]>;
  }

  let {
    items = [],
    width = 540,
    height = 304,
    space = 180, // Spacing between carousel items
    perspective = 1200,
    display = 7,
    loop = true,
    autoplay = true,
    autoplayTimeout = 4500,
    currentIndex = $bindable(0),
    children,
  }: Props = $props();

  // ── Pointer / swipe tuning ─────────────────────────────────────────────
  const SWIPE_THRESHOLD = 60; // px of horizontal travel that counts as a swipe
  const DRAG_INTENT_MIN = 8; // px before a drag is considered intentional
  const HORIZONTAL_BIAS = 1.25; // dx must beat dy by this factor to be horizontal

  // ── 3D layout tuning ───────────────────────────────────────────────────
  const ROTATE_STEP = 32; // deg of rotateY per step away from centre (capped at 46)
  const DEPTH_STEP = 220; // px of translateZ per step away from centre
  const SCALE_STEP = 0.08;
  const MIN_OPACITY = 0.42;
  const RENDER_BUFFER = 1; // extra items kept rendered beyond the visible window

  let hovered = $state(false);
  let focused = $state(false);

  let totalItems = $derived(items.length);

  $effect(() => {
    if (totalItems > 0 && currentIndex >= totalItems) {
      currentIndex = 0;
    }
  });

  // Pointer state
  let startX = 0;
  let startY = 0;
  let activePointerId: number | null = null;
  let pointerActive = $state(false);
  let suppressNextClick = false;

  // ── Autoplay ───────────────────────────────────────────────────────────
  $effect(() => {
    if (
      !autoplay ||
      prefersReducedMotion.current ||
      totalItems <= 1 ||
      hovered ||
      focused ||
      pointerActive
    )
      return;
    const timer = setInterval(next, autoplayTimeout);
    return () => clearInterval(timer);
  });

  // ── Navigation ─────────────────────────────────────────────────────────
  function normalizeIndex(index: number): number {
    if (totalItems === 0) return 0;
    return loop ? (index + totalItems) % totalItems : Math.max(0, Math.min(index, totalItems - 1));
  }

  function goTo(index: number) {
    currentIndex = normalizeIndex(index);
  }

  function next() {
    goTo(currentIndex + 1);
  }

  function prev() {
    goTo(currentIndex - 1);
  }

  function swipe(delta: number) {
    if (delta > 0) next();
    else prev();
  }

  /** Signed distance from the current item, taking the short way round when looping. */
  function offsetFromCurrent(index: number): number {
    let diff = index - currentIndex;
    if (loop && totalItems > 0) {
      while (diff > totalItems / 2) diff -= totalItems;
      while (diff < -totalItems / 2) diff += totalItems;
    }
    return diff;
  }

  function visibleRadius(): number {
    return Math.floor(display / 2) + RENDER_BUFFER;
  }

  function isBeyondDisplay(absDiff: number): boolean {
    return absDiff > visibleRadius();
  }

  function isWithinRenderWindow(index: number): boolean {
    return Math.abs(offsetFromCurrent(index)) <= visibleRadius();
  }

  // ── Pointer handling (swipe on the whole stage) ─────────────────────────
  function isHorizontalDrag(clientX: number, clientY: number): boolean {
    const dx = Math.abs(clientX - startX);
    const dy = Math.abs(clientY - startY);
    return dx >= DRAG_INTENT_MIN && dx >= dy * HORIZONTAL_BIAS;
  }

  function endPointer() {
    activePointerId = null;
    pointerActive = false;
  }

  function handlePointerDown(e: PointerEvent) {
    if (!e.isPrimary || e.button !== 0 || (e.target as Element).closest('button')) return;
    activePointerId = e.pointerId;
    startX = e.clientX;
    startY = e.clientY;
    pointerActive = true;
    suppressNextClick = false;
  }

  function handlePointerMove(e: PointerEvent) {
    if (!pointerActive || e.pointerId !== activePointerId) return;
    if (!isHorizontalDrag(e.clientX, e.clientY)) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    e.preventDefault();
  }

  function handlePointerUp(e: PointerEvent) {
    if (!pointerActive || e.pointerId !== activePointerId) return;
    const delta = startX - e.clientX;
    if (isHorizontalDrag(e.clientX, e.clientY) && Math.abs(delta) >= SWIPE_THRESHOLD) {
      swipe(delta);
      // The pointerup that ends a swipe also fires a click on the item underneath
      suppressNextClick = true;
    }
    endPointer();
  }

  function handlePointerCancel(e: PointerEvent) {
    if (e.pointerId === activePointerId) endPointer();
  }

  function handleLostPointerCapture(e: PointerEvent) {
    if (e.pointerId === activePointerId) endPointer();
  }

  // ── Item interaction ────────────────────────────────────────────────────
  function handleItemClick(index: number, e: MouseEvent) {
    if (suppressNextClick && e.detail > 0) {
      e.preventDefault();
      e.stopPropagation();
      suppressNextClick = false;
      return;
    }
    if (index !== currentIndex) {
      // Not centered, just focus it and stop propagation to prevent navigation
      e.preventDefault();
      e.stopPropagation();
      currentIndex = index;
    }
  }

  async function handleItemKeydown(e: KeyboardEvent) {
    const item = e.currentTarget as HTMLElement;
    if (e.key === ' ' && e.target instanceof HTMLAnchorElement) {
      e.preventDefault();
      e.target.click();
      return;
    }
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    goTo(currentIndex + (e.key === 'ArrowRight' ? 1 : -1));
    await tick();
    item.parentElement
      ?.querySelector<HTMLElement>('.current :is(a[href],button:not([disabled]))')
      ?.focus({ preventScroll: true });
  }

  function handleControlClick(direction: 'prev' | 'next') {
    if (direction === 'prev') prev();
    else next();
  }

  // ── Per-item styling ────────────────────────────────────────────────────
  function transitionValue(): string {
    return prefersReducedMotion.current
      ? 'opacity 0.18s ease'
      : 'transform 0.42s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.24s ease, filter 0.24s ease';
  }

  function translateFor(diff: number): number {
    return diff * space;
  }

  function depthFor(absDiff: number): number {
    return -absDiff * DEPTH_STEP;
  }

  function rotationFor(diff: number): number {
    if (prefersReducedMotion.current) return 0;
    if (diff > 0) return -Math.min(Math.abs(diff) * ROTATE_STEP, 46);
    if (diff < 0) return Math.min(Math.abs(diff) * ROTATE_STEP, 46);
    return 0;
  }

  function scaleFor(absDiff: number): number {
    return Math.max(0.82, 1 - absDiff * SCALE_STEP);
  }

  function zIndexFor(absDiff: number): number {
    return Math.max(1, 100 - absDiff * 10);
  }

  function opacityFor(absDiff: number): number {
    return absDiff === 0 ? 1 : Math.max(MIN_OPACITY, 0.88 - absDiff * 0.16);
  }

  function blurFor(absDiff: number): number {
    return absDiff === 0 ? 0 : Math.min(absDiff * 0.85, 2.6);
  }

  function shadowFor(absDiff: number): string {
    const pct = absDiff === 0 ? 32 : Math.round(Math.max(18, 28 - absDiff * 4));
    return `drop-shadow(0 ${absDiff === 0 ? 18 : 10}px ${absDiff === 0 ? 40 : 24}px color-mix(in srgb, var(--cui-surface-0) ${pct}%, transparent))`;
  }

  function pointerEventsFor(absDiff: number): string {
    return absDiff <= 1 ? 'auto' : 'none';
  }

  // Calculate position and styles for an item
  function getItemStyles(index: number): string {
    const diff = offsetFromCurrent(index);
    const absDiff = Math.abs(diff);

    // Hide items beyond display range
    if (isBeyondDisplay(absDiff)) {
      return `visibility: hidden; opacity: 0; pointer-events: none; transform: translateX(${diff * space}px); transition: ${transitionValue()};`;
    }

    return `
      transform: translateX(${translateFor(diff)}px) translateZ(${depthFor(absDiff)}px) rotateY(${rotationFor(diff)}deg) scale(${scaleFor(absDiff)});
      z-index: ${zIndexFor(absDiff)};
      opacity: ${opacityFor(absDiff)};
      visibility: visible;
      pointer-events: ${pointerEventsFor(absDiff)};
      filter: blur(${blurFor(absDiff)}px) ${shadowFor(absDiff)};
      transition: ${transitionValue()};
    `;
  }

  function glowStyle(index: number): string {
    return `--glow-opacity: ${index === currentIndex ? 0.18 : 0}`;
  }

  function itemStyle(index: number): string {
    return `${getItemStyles(index)} ${glowStyle(index)}`;
  }

  function itemClass(index: number): string {
    return `carousel-3d-item ${index === currentIndex ? 'current' : ''}`;
  }

  function wrapperClass(index: number): string {
    return `item-content-wrapper ${index === currentIndex ? 'is-focused' : ''}`;
  }

  // ── Accessibility helpers ───────────────────────────────────────────────
  function sliderAriaLabel(): string {
    return `Trending items slider, ${totalItems} items`;
  }

  function itemAriaLabel(index: number): string {
    return `Open item ${index + 1} of ${totalItems}`;
  }

  function itemTitle(index: number): string {
    return index === currentIndex ? 'Current item' : 'Focus item';
  }

  function itemAriaCurrent(index: number): 'true' | undefined {
    return index === currentIndex ? 'true' : undefined;
  }

  function controlLabel(direction: 'prev' | 'next'): string {
    return direction === 'prev' ? 'Previous slide' : 'Next slide';
  }

  function controlsClass(): string {
    return totalItems > 1 ? '' : 'hidden';
  }
</script>

<section
  class="carousel-3d-container"
  aria-label={sliderAriaLabel()}
  style="perspective: {perspective}px; height: {height + 13}px;"
  onpointerdown={handlePointerDown}
  onpointermove={handlePointerMove}
  onpointerup={handlePointerUp}
  onpointercancel={handlePointerCancel}
  onpointerleave={handlePointerCancel}
  onlostpointercapture={handleLostPointerCapture}
  onmouseleave={() => (hovered = false)}
  onmouseenter={() => (hovered = true)}
  onfocusin={() => (focused = true)}
  onfocusout={() => (focused = false)}
>
  <div class="carousel-3d-stage">
    <div class="carousel-3d-slider" style="width: {width}px; height: {height}px;">
      {#each items as item, i (i)}
        <div
          class={itemClass(i)}
          style={itemStyle(i)}
          role="group"
          aria-current={itemAriaCurrent(i)}
          aria-label={itemAriaLabel(i)}
          title={itemTitle(i)}
          aria-hidden={!isWithinRenderWindow(i)}
          inert={!isWithinRenderWindow(i) || undefined}
          onclick={(e) => handleItemClick(i, e)}
          onkeydown={handleItemKeydown}
        >
          <div class={wrapperClass(i)}>
            {@render children(item, i === currentIndex)}
          </div>
        </div>
      {/each}
    </div>
  </div>

  <div class="carousel-3d-controls {controlsClass()}">
    <button
      type="button"
      class="ctrl-btn prev"
      aria-label={controlLabel('prev')}
      onclick={() => handleControlClick('prev')}
    >
      <ChevronLeft size={20} aria-hidden="true" />
    </button>
    <button
      type="button"
      class="ctrl-btn next"
      aria-label={controlLabel('next')}
      onclick={() => handleControlClick('next')}
    >
      <ChevronRight size={20} aria-hidden="true" />
    </button>
  </div>
</section>

<style>
  .carousel-3d-container {
    position: relative;
    width: 100%;
    margin: 0 auto;
    overflow: visible;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    user-select: none;
    cursor: grab;
    touch-action: pan-y pinch-zoom;
    contain: layout paint style;
  }

  .carousel-3d-container:active {
    cursor: grabbing;
  }

  .carousel-3d-stage {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    transform-style: preserve-3d;
    mask-image: linear-gradient(to right, transparent 0%, black 5%, black 95%, transparent 100%);
    -webkit-mask-image: linear-gradient(
      to right,
      transparent 0%,
      black 5%,
      black 95%,
      transparent 100%
    );
  }

  .carousel-3d-slider {
    position: relative;
    margin: 0 auto;
    transform-style: preserve-3d;
  }

  .carousel-3d-item {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    cursor: pointer;
    user-select: none;
    border-radius: var(--cui-radius-md);
    -webkit-user-drag: none;
    will-change: transform, opacity, filter;
    backface-visibility: hidden;
    transform-origin: center center;
  }

  .carousel-3d-item.current {
    cursor: default;
    z-index: 100 !important;
  }

  .item-content-wrapper {
    width: 100%;
    height: 100%;
    position: relative;
  }

  .carousel-3d-item.current .item-content-wrapper::after {
    content: '';
    position: absolute;
    inset: -2px;
    border-radius: inherit;
    background: linear-gradient(
      45deg,
      color-mix(in srgb, var(--cui-primary) 28%, transparent),
      color-mix(in srgb, var(--cui-text-primary) 8%, transparent),
      color-mix(in srgb, var(--cui-primary) 18%, transparent)
    );
    z-index: -1;
    opacity: var(--glow-opacity, 0.18);
    filter: blur(10px);
    transition: opacity var(--cui-duration-base) var(--cui-ease-standard);
  }

  .carousel-3d-controls {
    position: absolute;
    top: 50%;
    left: 16px;
    right: 16px;
    transform: translateY(-50%);
    display: flex;
    justify-content: space-between;
    pointer-events: none;
    z-index: 120;
    opacity: 0.96;
  }

  .carousel-3d-controls.hidden {
    display: none;
  }

  .ctrl-btn {
    width: 38px;
    height: 38px;
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-surface-0) 76%, var(--cui-glass-heavy));
    border: 1px solid color-mix(in srgb, var(--cui-text-primary) 18%, transparent);
    color: var(--cui-text-primary);
    cursor: pointer;
    pointer-events: auto;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  @media (hover: hover) {
    .ctrl-btn:hover {
      background: var(--cui-surface-2);
      color: var(--cui-primary);
      border-color: var(--cui-glass-border-active);
    }
  }
  @media (pointer: coarse), (max-width: 768px) {
    .ctrl-btn {
      width: var(--cui-touch-min);
      height: var(--cui-touch-min);
    }
    .carousel-3d-controls {
      inset-inline: var(--cui-space-xs);
      top: 33%;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .carousel-3d-item,
    .ctrl-btn,
    .carousel-3d-item.current .item-content-wrapper::after {
      transition: none !important;
      animation: none !important;
    }
  }
</style>
