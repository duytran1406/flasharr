<!-- Lucian UX/UI Prompt #070 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#070 -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import { toasts } from '$lib/stores/toasts';

  interface ToastTimingMeta {
    totalMs: number | null;
    leftMs: number;
    pausedStoreTimer: boolean;
  }

  let toastList = $derived($toasts);
  // Newest toast sits in front (index 0) while older ones tuck behind (#070)
  let orderedToasts = $derived([...toastList].reverse());

  let zoneEl: HTMLDivElement | undefined = $state();
  let expanded = $state(false);
  let heights = $state<Record<string, number>>({});
  let progressMap = $state<Record<string, number>>({});

  let draggingId = $state<string | null>(null);
  let dragStartX = 0;
  let dragDx = $state(0);
  let flingDir = $state<Record<string, 1 | -1>>({});

  const metaMap = new SvelteMap<string, ToastTimingMeta>();
  const flingTimers = new SvelteSet<ReturnType<typeof setTimeout>>();

  function setExpanded(next: boolean) {
    if (expanded === next) return;
    expanded = next;

    for (const [id, meta] of metaMap) {
      if (meta.totalMs === null) continue;
      if (next && !meta.pausedStoreTimer) {
        meta.pausedStoreTimer = true;
        toasts.update(id, { duration: null });
      } else if (!next && meta.pausedStoreTimer) {
        meta.pausedStoreTimer = false;
        toasts.update(id, { duration: Math.max(350, Math.round(meta.leftMs)) });
      }
    }
  }

  // Sync timing metadata with active store items
  $effect(() => {
    const activeIds = new SvelteSet(toastList.map((t) => t.id));
    untrack(() => {
      for (const t of toastList) {
        if (!metaMap.has(t.id)) {
          const totalMs = t.duration;
          const pausedStoreTimer = expanded && totalMs !== null;
          metaMap.set(t.id, {
            totalMs,
            leftMs: totalMs ?? Infinity,
            pausedStoreTimer,
          });
          progressMap[t.id] = 1;
          if (pausedStoreTimer) {
            toasts.update(t.id, { duration: null });
          }
        }
      }
      for (const id of [...metaMap.keys()]) {
        if (!activeIds.has(id)) {
          metaMap.delete(id);
          delete heights[id];
          delete progressMap[id];
          delete flingDir[id];
        }
      }
      if (toastList.length === 0 && expanded) {
        expanded = false;
      }
    });
  });

  // Active-only rAF countdown loop (0 idle frames when no toasts are visible)
  $effect(() => {
    if (toastList.length === 0) return;
    let rafId = 0;
    let last = performance.now();

    const tick = (now: number) => {
      const dt = now - last;
      last = now;
      if (!expanded && draggingId === null) {
        for (const [id, meta] of metaMap) {
          if (meta.totalMs === null || !Number.isFinite(meta.leftMs)) continue;
          meta.leftMs = Math.max(0, meta.leftMs - dt);
          progressMap[id] = Math.max(0, meta.leftMs / meta.totalMs);
        }
      }
      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  });

  function measureToast(node: HTMLElement, id: string) {
    const update = () => {
      const h = node.offsetHeight;
      if (h > 0 && heights[id] !== h) {
        heights[id] = h;
      }
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(node);
    return {
      destroy() {
        ro.disconnect();
      },
    };
  }

  function computeYOffset(index: number): number {
    if (!expanded) return index * 12;
    let acc = 0;
    for (let k = 0; k < index; k++) {
      const prev = orderedToasts[k];
      acc += (prev ? (heights[prev.id] ?? 86) : 86) + 10;
    }
    return acc;
  }

  let stackHeight = $derived.by(() => {
    if (orderedToasts.length === 0) return 0;
    if (!expanded) {
      const frontH = heights[orderedToasts[0].id] ?? 88;
      return frontH + Math.min(orderedToasts.length - 1, 2) * 14;
    }
    let total = 0;
    for (let k = 0; k < orderedToasts.length; k++) {
      total += (heights[orderedToasts[k].id] ?? 88) + (k > 0 ? 10 : 0);
    }
    return total;
  });

  function onPointerDown(e: PointerEvent, id: string) {
    if ((e.target as Element | null)?.closest('button')) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    draggingId = id;
    dragStartX = e.clientX;
    dragDx = 0;
  }

  function onPointerMove(e: PointerEvent, id: string) {
    if (draggingId !== id) return;
    dragDx = e.clientX - dragStartX;
  }

  function onPointerEnd(id: string) {
    if (draggingId !== id) return;
    const finalDx = dragDx;
    draggingId = null;
    dragDx = 0;

    if (Math.abs(finalDx) > 90) {
      const dir: 1 | -1 = finalDx > 0 ? 1 : -1;
      flingDir[id] = dir;
      const reduced =
        typeof window !== 'undefined' &&
        window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      if (reduced) {
        toasts.remove(id);
      } else {
        const timer = setTimeout(() => {
          flingTimers.delete(timer);
          toasts.remove(id);
        }, 280);
        flingTimers.add(timer);
      }
    }
  }

  onDestroy(() => {
    for (const timer of flingTimers) clearTimeout(timer);
    flingTimers.clear();
  });
</script>

<div
  bind:this={zoneEl}
  class="ux u070-zone toasts-container"
  class:is-active={orderedToasts.length > 0}
  style:height={orderedToasts.length > 0 ? `${stackHeight}px` : '0px'}
  role="region"
  aria-label="Notifications"
  onpointerenter={(e) => {
    if (e.pointerType === 'mouse') setExpanded(true);
  }}
  onpointerleave={(e) => {
    if (e.pointerType === 'mouse' && !zoneEl?.contains(document.activeElement)) {
      setExpanded(false);
    }
  }}
  onfocusin={() => setExpanded(true)}
  onfocusout={(e) => {
    const nextTarget = e.relatedTarget as Node | null;
    if (!nextTarget || !zoneEl?.contains(nextTarget)) {
      setExpanded(false);
    }
  }}
>
  {#each orderedToasts as toast, i (toast.id)}
    {@const y = computeYOffset(i)}
    {@const scale = expanded ? 1 : Math.max(0.84, 1 - i * 0.05)}
    {@const isDragging = draggingId === toast.id}
    {@const dx = isDragging ? dragDx : 0}
    {@const baseOpacity = expanded ? 1 : i > 2 ? 0 : 1}
    {@const opacity = isDragging ? Math.max(0.2, 1 - Math.abs(dragDx) / 260) : baseOpacity}
    {@const fling = flingDir[toast.id]}
    {@const leftFrac = progressMap[toast.id] ?? 1}
    <div
      use:measureToast={toast.id}
      class="toast-terminal u070-t toast-{toast.type}"
      class:drag={isDragging}
      class:back={!expanded && i > 0}
      class:leave={Boolean(fling)}
      class:side={Boolean(fling)}
      role={toast.type === 'error' ? 'alert' : 'status'}
      aria-live={toast.type === 'error' ? 'assertive' : 'polite'}
      inert={!expanded && i > 0}
      style:--y={`${y}px`}
      style:--s={scale.toFixed(3)}
      style:--dx={`${dx}px`}
      style:--o={opacity.toFixed(3)}
      style:--dir={fling ?? 1}
      style:--left={leftFrac.toFixed(3)}
      style:z-index={50 - i}
      onpointerdown={(e) => onPointerDown(e, toast.id)}
      onpointermove={(e) => onPointerMove(e, toast.id)}
      onpointerup={() => onPointerEnd(toast.id)}
      onpointercancel={() => onPointerEnd(toast.id)}
      onclick={(e) => {
        if (!(e.target as Element | null)?.closest('button') && orderedToasts.length > 1) {
          setExpanded(!expanded);
        }
      }}
    >
      <div class="toast-header">
        <div class="toast-icon" aria-hidden="true">
          {#if toast.type === 'success'}
            <span class="material-icons">check_circle</span>
          {:else if toast.type === 'error'}
            <span class="material-icons">error</span>
          {:else if toast.type === 'warning'}
            <span class="material-icons">warning</span>
          {:else}
            <span class="material-icons">info</span>
          {/if}
        </div>
        <span class="toast-timestamp">[{toast.timestamp}]</span>
        <span class="toast-level">[{toast.type.toUpperCase()}]</span>
        <button
          type="button"
          class="toast-close"
          onclick={() => toasts.remove(toast.id)}
          aria-label="Close notification"
        >
          <span class="material-icons" aria-hidden="true">close</span>
        </button>
      </div>
      <div class="toast-message">{toast.message}</div>
      {#if toast.duration !== null}
        <span class="u070-bar" aria-hidden="true"></span>
      {/if}
    </div>
  {/each}
</div>

<style>
  .toasts-container {
    position: fixed;
    top: calc(80px + env(safe-area-inset-top, 0px));
    right: max(20px, env(safe-area-inset-right, 0px));
    z-index: var(--cui-z-toast);
    width: min(420px, calc(100vw - 24px));
    max-width: 100%;
    pointer-events: none;
  }

  .toasts-container.is-active {
    pointer-events: auto;
  }

  .toast-terminal {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    width: 100%;
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid var(--cui-glass-border);
    border-radius: 0;
    overflow: hidden;
    box-shadow: var(--cui-shadow-glass);
    pointer-events: auto;
    font-family: var(--cui-font-mono);
    transform-origin: 50% 0%;
    transform: translate(var(--dx, 0px), var(--y, 0px)) scale(var(--s, 1));
    opacity: var(--o, 1);
    transition:
      transform 0.5s var(--cui-ease-spring),
      opacity 0.35s var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
    touch-action: pan-y;
    user-select: none;
    -webkit-user-select: none;
    animation: u070-enter 0.42s var(--cui-ease-spring);
  }

  @keyframes u070-enter {
    from {
      opacity: 0;
      transform: translate(0, -28px) scale(0.92);
    }
  }

  .toast-terminal.drag {
    transition: none;
    cursor: grabbing;
  }

  .toast-terminal.leave.side {
    transform: translate(calc(var(--dir, 1) * 420px), var(--y, 0px))
      rotate(calc(var(--dir, 1) * 6deg));
    opacity: 0;
    pointer-events: none;
  }

  .toast-terminal > .toast-header,
  .toast-terminal > .toast-message {
    transition: opacity 0.22s var(--cui-ease-standard);
  }

  .toast-terminal.back > .toast-header,
  .toast-terminal.back > .toast-message {
    opacity: 0.18;
  }

  /* Halftone dot bleed - masked to left edge, uses severity color */
  .toast-terminal::before {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    width: 110px;
    background-image: radial-gradient(circle, var(--toast-color) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.08;
    pointer-events: none;
    z-index: 0;
    mask-image: linear-gradient(to right, black 0%, transparent 75%);
    -webkit-mask-image: linear-gradient(to right, black 0%, transparent 75%);
  }

  /* Lucian #070 2px severity countdown bar */
  .u070-bar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: var(--toast-color, var(--cui-primary));
    opacity: 0.72;
    transform-origin: 0% 50%;
    transform: scaleX(var(--left, 1));
    pointer-events: none;
    z-index: 2;
  }

  .toast-header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.65rem 0.9rem;
    background: var(--cui-surface-hover);
    border-bottom: 1px solid var(--cui-glass-border);
    font-size: 0.75rem;
    position: relative;
    z-index: 1;
  }

  .toast-icon {
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .toast-icon .material-icons {
    font-size: 1.125rem;
  }

  .toast-timestamp {
    color: var(--cui-text-tertiary);
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
  }

  .toast-level {
    font-weight: 700;
    font-size: 0.7rem;
    letter-spacing: 0.5px;
  }

  .toast-close {
    margin-left: auto;
    background: none;
    border: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    width: var(--cui-touch-min, 44px);
    height: var(--cui-touch-min, 44px);
    padding: 0;
    border-radius: 0;
    transition: all var(--cui-duration-fast) var(--cui-ease-standard);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .toast-close:hover {
    background: var(--cui-surface-active);
    color: var(--cui-text-primary);
  }

  .toast-close:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .toast-close .material-icons {
    font-size: 1rem;
  }

  .toast-message {
    padding: 0.85rem 1rem 0.95rem;
    color: var(--cui-text-primary);
    font-size: 0.8rem;
    line-height: 1.5;
    white-space: pre-line;
    word-break: break-word;
    position: relative;
    z-index: 1;
  }

  /* Severity colors - full border tint + icon + level text */
  .toast-success {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
    --toast-color: var(--cui-secondary);
  }

  .toast-success .toast-icon .material-icons,
  .toast-success .toast-level {
    color: var(--cui-secondary);
  }

  .toast-error {
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    --toast-color: var(--cui-danger);
  }

  .toast-error .toast-icon .material-icons,
  .toast-error .toast-level {
    color: var(--cui-danger);
  }

  .toast-warning {
    border-color: color-mix(in srgb, var(--cui-warning) 40%, var(--cui-glass-border));
    --toast-color: var(--cui-warning);
  }

  .toast-warning .toast-icon .material-icons,
  .toast-warning .toast-level {
    color: var(--cui-warning);
  }

  .toast-info {
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    --toast-color: var(--cui-primary);
  }

  .toast-info .toast-icon .material-icons,
  .toast-info .toast-level {
    color: var(--cui-primary);
  }

  /* Mobile Responsive */
  @media (max-width: 768px) {
    .toasts-container {
      top: calc(70px + env(safe-area-inset-top, 0px));
      right: max(10px, env(safe-area-inset-right, 0px));
      left: max(10px, env(safe-area-inset-left, 0px));
      width: auto;
    }

    .toast-header {
      padding: 0.6rem 0.85rem;
      font-size: 0.7rem;
    }

    .toast-message {
      padding: 0.75rem 0.875rem 0.85rem;
      font-size: 0.75rem;
    }

    .toast-timestamp {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .toast-terminal {
      animation: none;
      transition: none;
    }
  }
</style>
