<!-- Lucian UX/UI Prompt #070 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#070 -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import { toasts as defaultToasts, type Toast } from '../stores/toasts';
  import { onModalTopLayer } from '../utils/modalStack';

  interface Props {
    store?: typeof defaultToasts;
  }

  let { store = defaultToasts }: Props = $props();

  interface ToastTimingMeta {
    totalMs: number | null;
    leftMs: number;
    pausedStoreTimer: boolean;
  }

  let toastList = $state<Toast[]>([]);
  $effect(() => {
    const unsubscribe = store.subscribe((value) => {
      toastList = value;
    });
    return unsubscribe;
  });

  // Newest toast sits in front (index 0) while older ones tuck behind (#070).
  let orderedToasts = $derived(toastList.toReversed());

  let zoneEl: HTMLDivElement | undefined = $state();
  let expanded = $state(false);
  let heights = $state<Record<string, number>>({});
  let progressMap = $state<Record<string, number>>({});

  function promoteTopLayer() {
    const el = zoneEl as (HTMLDivElement & { showPopover?: () => void; hidePopover?: () => void }) | undefined;
    if (!el || typeof el.showPopover !== 'function') return;
    try {
      if (el.matches?.(':popover-open')) {
        el.hidePopover?.();
      }
      el.showPopover();
    } catch {
      // Ignore environments without complete Popover Top Layer support.
    }
  }

  function demoteTopLayer() {
    const el = zoneEl as (HTMLDivElement & { hidePopover?: () => void }) | undefined;
    if (!el || typeof el.hidePopover !== 'function') return;
    try {
      if (el.matches?.(':popover-open')) {
        el.hidePopover();
      }
    } catch {
      // Ignore environments without complete Popover Top Layer support.
    }
  }

  let lastPromotedCount = 0;
  let lastPromotedNewestId: string | undefined = undefined;

  $effect(() => {
    const count = orderedToasts.length;
    const newestId = orderedToasts[0]?.id;
    if (!zoneEl) return;
    if (count > 0 && (lastPromotedCount === 0 || newestId !== lastPromotedNewestId)) {
      lastPromotedCount = count;
      lastPromotedNewestId = newestId;
      promoteTopLayer();
    } else if (count === 0 && lastPromotedCount > 0) {
      lastPromotedCount = 0;
      lastPromotedNewestId = undefined;
      demoteTopLayer();
    } else {
      lastPromotedCount = count;
      lastPromotedNewestId = newestId;
    }
  });

  $effect(() => {
    return onModalTopLayer(() => {
      if (orderedToasts.length > 0) promoteTopLayer();
    });
  });

  let draggingId = $state<string | null>(null);
  let dragStartX = 0;
  let dragDx = $state(0);
  let dragMoved = false;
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
        store.update(id, { duration: null });
      } else if (!next && meta.pausedStoreTimer) {
        meta.pausedStoreTimer = false;
        store.update(id, { duration: Math.max(350, Math.round(meta.leftMs)) });
      }
    }
  }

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
            store.update(t.id, { duration: null });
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
      if (h > 0 && heights[id] !== h) heights[id] = h;
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(node);
    return { destroy: () => ro.disconnect() };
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
    dragMoved = false;
  }

  function onPointerMove(e: PointerEvent, id: string) {
    if (draggingId !== id) return;
    dragDx = e.clientX - dragStartX;
    if (Math.abs(dragDx) > 8) dragMoved = true;
  }

  function activateToast(toast: Toast) {
    toast.onClick?.();
    store.markRead?.(toast.id);
    store.remove(toast.id);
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
        store.remove(id);
      } else {
        const timer = setTimeout(() => {
          flingTimers.delete(timer);
          store.remove(id);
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
  popover="manual"
  class="cui-toasts"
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
    {@const scale = expanded ? 1 : Math.max(0.86, 1 - i * 0.05)}
    {@const isDragging = draggingId === toast.id}
    {@const dx = isDragging ? dragDx : 0}
    {@const baseOpacity = expanded ? 1 : i > 2 ? 0 : 1}
    {@const opacity = isDragging ? Math.max(0.2, 1 - Math.abs(dragDx) / 260) : baseOpacity}
    {@const fling = flingDir[toast.id]}
    {@const leftFrac = progressMap[toast.id] ?? 1}
    <div
      use:measureToast={toast.id}
      class="cui-toast cui-toast--{toast.type}"
      class:cui-toast--interactive={Boolean(toast.onClick)}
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
        if ((e.target as Element | null)?.closest('button')) return;
        if (dragMoved) {
          dragMoved = false;
          return;
        }
        if (toast.onClick) {
          activateToast(toast);
        } else if (orderedToasts.length > 1) {
          setExpanded(!expanded);
        }
      }}
    >
      <div class="cui-toast-head">
        <span class="cui-toast-icon" aria-hidden="true">
          {#if toast.type === 'success'}
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9" /><path d="m8.5 12 2.5 2.5 4.5-5" /></svg>
          {:else if toast.type === 'error'}
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9" /><path d="M12 8v4m0 4h.01" /></svg>
          {:else if toast.type === 'warning'}
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0Z" /><path d="M12 9v4m0 4h.01" /></svg>
          {:else}
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9" /><path d="M12 16v-4m0-4h.01" /></svg>
          {/if}
        </span>
        <span class="cui-toast-time">[{toast.timestamp}]</span>
        <span class="cui-toast-level">{toast.type.toUpperCase()}</span>
        <button
          type="button"
          class="cui-toast-close"
          onclick={() => store.remove(toast.id)}
          aria-label="Close notification"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12" /></svg>
        </button>
      </div>
      <div class="cui-toast-body">
        {#if toast.title}
          <div class="cui-toast-title">{toast.title}</div>
        {/if}
        <div class="cui-toast-msg">{toast.message}</div>
        {#if toast.onClick}
          <button
            type="button"
            class="cui-toast-action"
            onclick={() => activateToast(toast)}
          >
            <span>{toast.actionLabel ?? 'Open'}</span>
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 8h10M9 4l4 4-4 4" /></svg>
          </button>
        {/if}
      </div>
      {#if toast.duration !== null}
        <span class="cui-toast-bar" aria-hidden="true"></span>
      {/if}
    </div>
  {/each}
</div>

<style>
  .cui-toasts {
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    overflow: visible;
    inset: auto;
    position: fixed;
    top: calc(80px + env(safe-area-inset-top, 0px));
    right: max(20px, env(safe-area-inset-right, 0px));
    z-index: var(--cui-z-toast);
    width: min(420px, calc(100vw - 24px));
    max-width: 100%;
    pointer-events: none;
  }
  .cui-toasts.is-active {
    pointer-events: auto;
  }

  /* Opaque Obsidian surface (no blur, no halftone dots on stacked toasts). */
  .cui-toast {
    position: absolute;
    inset: 0 0 auto 0;
    width: 100%;
    background: var(--cui-surface-2);
    border: 1px solid var(--toast-border, var(--cui-line-strong));
    border-radius: var(--cui-radius-card);
    overflow: hidden;
    box-shadow: var(--cui-shadow-overlay);
    pointer-events: auto;
    transform-origin: 50% 0%;
    transform: translate(var(--dx, 0px), var(--y, 0px)) scale(var(--s, 1));
    opacity: var(--o, 1);
    transition:
      transform 0.45s var(--cui-ease-spring),
      opacity 0.3s var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-out);
    touch-action: pan-y;
    user-select: none;
    -webkit-user-select: none;
    animation: cui-toast-in 0.38s var(--cui-ease-spring);
  }
  @keyframes cui-toast-in {
    from {
      opacity: 0;
      transform: translate(0, -24px) scale(0.94);
    }
  }
  .cui-toast.drag {
    transition: none;
    cursor: grabbing;
  }
  .cui-toast.leave.side {
    transform: translate(calc(var(--dir, 1) * 420px), var(--y, 0px))
      rotate(calc(var(--dir, 1) * 6deg));
    opacity: 0;
    pointer-events: none;
  }
  .cui-toast.back > .cui-toast-head,
  .cui-toast.back > .cui-toast-body {
    opacity: 0.25;
  }
  .cui-toast--interactive {
    cursor: pointer;
  }
  @media (hover: hover) {
    .cui-toast--interactive:hover {
      border-color: var(--toast-color, var(--cui-primary));
    }
  }

  .cui-toast-bar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: var(--toast-color, var(--cui-primary));
    opacity: 0.85;
    transform-origin: 0% 50%;
    transform: scaleX(var(--left, 1));
    pointer-events: none;
  }

  .cui-toast-head {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding-inline: var(--cui-space-sm) var(--cui-space-xxs);
    background: var(--cui-surface-3);
    border-bottom: 1px solid var(--cui-line);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
  }
  .cui-toast-icon {
    display: flex;
    align-items: center;
    color: var(--toast-color);
  }
  .cui-toast-level {
    color: var(--toast-color);
    font-weight: 700;
    letter-spacing: 0.04em;
  }
  .cui-toast-time {
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
  }
  .cui-toast-close {
    margin-left: auto;
    display: grid;
    place-items: center;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition: color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .cui-toast-close:hover {
      background: var(--cui-surface-hover);
      color: var(--cui-text-primary);
    }
  }
  .cui-toast-close:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }
  .cui-toast-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
  }
  .cui-toast-title {
    color: var(--cui-text-primary);
    font: 700 var(--cui-text-sm)/1.3 var(--cui-font-body);
    letter-spacing: -0.01em;
  }
  .cui-toast-msg {
    color: var(--cui-text-primary);
    font: 400 var(--cui-text-sm)/1.5 var(--cui-font-body);
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
  .cui-toast-title + .cui-toast-msg {
    color: var(--cui-text-secondary);
  }
  .cui-toast-action {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    margin-top: var(--cui-space-xxs);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--toast-color, var(--cui-primary));
    font: 600 var(--cui-text-xs)/1 var(--cui-font-body);
    letter-spacing: 0.01em;
    cursor: pointer;
    transition: opacity var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .cui-toast-action:hover {
      opacity: 0.85;
      text-decoration: underline;
    }
  }
  .cui-toast-action:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 2px;
    border-radius: 4px;
  }

  .cui-toast--success {
    --toast-color: var(--cui-tone-success-fg);
    --toast-border: var(--cui-tone-success-border);
  }
  .cui-toast--error {
    --toast-color: var(--cui-tone-danger-fg);
    --toast-border: var(--cui-tone-danger-border);
  }
  .cui-toast--warning {
    --toast-color: var(--cui-tone-warning-fg);
    --toast-border: var(--cui-tone-warning-border);
  }
  .cui-toast--info {
    --toast-color: var(--cui-tone-primary-fg);
    --toast-border: var(--cui-tone-primary-border);
  }

  @media (max-width: 768px) {
    .cui-toasts {
      top: calc(70px + env(safe-area-inset-top, 0px));
      right: max(10px, env(safe-area-inset-right, 0px));
      left: max(10px, env(safe-area-inset-left, 0px));
      width: auto;
    }
    .cui-toast-time {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-toast {
      animation: none;
      transition: none;
    }
  }
</style>
