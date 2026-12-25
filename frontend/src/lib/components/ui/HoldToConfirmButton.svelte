<!-- Lucian UX/UI Prompt #003 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#003 -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Loader2, OctagonX, RotateCcw, Trash2 } from 'lucide-svelte';

  interface Props {
    label?: string;
    loadingLabel?: string;
    ariaLabel?: string;
    title?: string;
    holdMs?: number;
    disabled?: boolean;
    loading?: boolean;
    size?: 'xs' | 'sm' | 'md';
    tone?: 'danger' | 'warning';
    icon?: 'reset' | 'cancel' | 'delete';
    iconOnly?: boolean;
    stopPropagation?: boolean;
    onConfirm: () => void | Promise<void>;
  }

  let {
    label = 'Hold to cancel & restart',
    loadingLabel = 'Cancelling…',
    ariaLabel,
    title,
    holdMs = 1200,
    disabled = false,
    loading = false,
    size = 'sm',
    tone = 'danger',
    icon = 'reset',
    iconOnly = false,
    stopPropagation = false,
    onConfirm,
  }: Props = $props();

  const iconSize = $derived(
    iconOnly
      ? size === 'md'
        ? 16
        : size === 'xs'
          ? 14
          : 15
      : size === 'md'
        ? 15
        : size === 'xs'
          ? 12
          : 13,
  );

  let btnEl = $state<HTMLButtonElement | null>(null);
  let p = $state(0);
  let holding = $state(false);
  let raf = 0;
  let last = 0;
  let finished = false;
  let activePointerId: number | null = null;
  const POINTER_SLOP_PX = 12;

  function isReducedMotion(): boolean {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  const shouldShake = $derived(holding && p > 0.55 && !isReducedMotion());
  const computedAriaLabel = $derived(
    loading
      ? loadingLabel
      : (ariaLabel ??
          `${label} (press and hold for ${(holdMs / 1000).toFixed(1)} seconds, or hold Space)`),
  );

  function stopLoop() {
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    last = 0;
  }

  function releaseCapture() {
    if (activePointerId !== null && btnEl) {
      try {
        if (btnEl.hasPointerCapture?.(activePointerId)) {
          btnEl.releasePointerCapture(activePointerId);
        }
      } catch {
        // Ignore if pointer capture is already released or unsupported.
      }
    }
    activePointerId = null;
  }

  function tick(now: number) {
    if (!btnEl?.isConnected) {
      holding = false;
      releaseCapture();
      stopLoop();
      return;
    }
    if (disabled || loading) {
      holding = false;
      releaseCapture();
    }
    const dt = now - (last || now);
    last = now;
    if (holding) {
      p = Math.min(1, p + dt / holdMs);
    } else {
      p = Math.max(0, p - dt / (holdMs / 2.4));
    }

    if (p >= 1 && holding && !disabled && !loading) {
      holding = false;
      finished = true;
      releaseCapture();
      stopLoop();
      void Promise.resolve()
        .then(() => onConfirm())
        .finally(() => {
          finished = false;
          p = 0;
        });
      return;
    }

    if (holding || p > 0) {
      raf = requestAnimationFrame(tick);
    } else {
      stopLoop();
    }
  }

  function startHold() {
    if (disabled || loading || finished) return;
    holding = true;
    if (!raf) {
      last = 0;
      raf = requestAnimationFrame(tick);
    }
  }

  function stopHold() {
    releaseCapture();
    if (!holding) return;
    holding = false;
    if (!raf && p > 0) {
      raf = requestAnimationFrame(tick);
    }
  }

  function isPointerInside(e: PointerEvent): boolean {
    if (!btnEl) return false;
    const rect = btnEl.getBoundingClientRect();
    return (
      e.clientX >= rect.left - POINTER_SLOP_PX &&
      e.clientX <= rect.right + POINTER_SLOP_PX &&
      e.clientY >= rect.top - POINTER_SLOP_PX &&
      e.clientY <= rect.bottom + POINTER_SLOP_PX
    );
  }

  $effect(() => {
    if ((disabled || loading) && holding) {
      stopHold();
    }
  });

  onDestroy(() => {
    releaseCapture();
    stopLoop();
  });
</script>

<button
  bind:this={btnEl}
  type="button"
  class="ux u003-btn"
  class:is-holding={holding}
  class:is-xs={size === 'xs'}
  class:is-md={size === 'md'}
  class:is-icon-only={iconOnly}
  class:is-warning={tone === 'warning'}
  style:--p={p.toFixed(4)}
  style:--shake={shouldShake ? 'running' : 'paused'}
  aria-label={computedAriaLabel}
  aria-busy={loading}
  title={title ?? computedAriaLabel}
  disabled={disabled || loading}
  onpointerdown={(e) => {
    if (stopPropagation) e.stopPropagation();
    if (e.button === 0 && !disabled && !loading) {
      activePointerId = e.pointerId;
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // Ignore if pointer capture unsupported.
      }
      startHold();
    }
  }}
  onpointermove={(e) => {
    if (!holding) return;
    if (activePointerId !== null && e.pointerId !== activePointerId) return;
    if (!isPointerInside(e)) {
      stopHold();
    }
  }}
  onpointerup={(e) => {
    if (stopPropagation) e.stopPropagation();
    stopHold();
  }}
  onpointercancel={(e) => {
    if (stopPropagation) e.stopPropagation();
    stopHold();
  }}
  onlostpointercapture={stopHold}
  oncontextmenu={(e) => e.preventDefault()}
  onkeydown={(e) => {
    if (e.key === ' ' || e.key === 'Enter') {
      if (stopPropagation) e.stopPropagation();
      e.preventDefault();
      if (!e.repeat) startHold();
    }
  }}
  onkeyup={(e) => {
    if (e.key === ' ' || e.key === 'Enter') {
      if (stopPropagation) e.stopPropagation();
      stopHold();
    }
  }}
  onblur={stopHold}
  onclick={(e) => {
    if (stopPropagation) e.stopPropagation();
    e.preventDefault();
  }}
  ondblclick={(e) => {
    if (stopPropagation) e.stopPropagation();
    e.preventDefault();
  }}
>
  <span class="u003-lab">
    {#if loading && iconOnly}
      <Loader2 size={iconSize} class="u003-spin" aria-hidden="true" />
    {:else if icon === 'cancel'}
      <OctagonX size={iconSize} aria-hidden="true" />
    {:else if icon === 'delete'}
      <Trash2 size={iconSize} aria-hidden="true" />
    {:else}
      <RotateCcw size={iconSize} aria-hidden="true" />
    {/if}
    {#if !iconOnly}
      <span>{loading ? loadingLabel : label}</span>
    {/if}
  </span>
  <span class="u003-lab u003-fill" aria-hidden="true">
    {#if loading && iconOnly}
      <Loader2 size={iconSize} class="u003-spin" />
    {:else if icon === 'cancel'}
      <OctagonX size={iconSize} />
    {:else if icon === 'delete'}
      <Trash2 size={iconSize} />
    {:else}
      <RotateCcw size={iconSize} />
    {/if}
    {#if !iconOnly}
      <span>{loading ? loadingLabel : label}</span>
    {/if}
  </span>
</button>

<style>
  .u003-btn {
    --p: 0;
    --u003-tone: var(--ux-danger);
    --u003-ink: var(--ux-accent-ink);
    --u003-edge: color-mix(in srgb, var(--u003-tone) 48%, transparent);
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 32px;
    padding: 0 13px;
    border: 1px solid var(--u003-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    overflow: hidden;
    isolation: isolate;
    background:
      linear-gradient(135deg, var(--u003-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--u003-edge) 0 5.5px, transparent 5.8px),
      color-mix(in srgb, var(--u003-tone) 12%, var(--ux-surface));
    background-origin: border-box;
    color: var(--u003-tone);
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
    cursor: pointer;
    transition:
      transform 0.5s var(--ux-spring),
      opacity 0.4s var(--ux-ease),
      background-color 0.2s var(--ux-ease);
  }

  .u003-btn.is-warning {
    --u003-tone: var(--cui-warning);
    --u003-ink: var(--cui-surface-0, #0a0c10);
  }

  .u003-btn.is-xs {
    height: 28px;
    padding: 0 9px;
    clip-path: var(--cui-chamfer-xs);
    background:
      linear-gradient(135deg, var(--u003-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--u003-edge) 0 4px, transparent 4.3px),
      color-mix(in srgb, var(--u003-tone) 12%, var(--ux-surface));
    background-origin: border-box;
  }

  .u003-btn.is-md {
    height: 38px;
    padding: 0 16px;
  }

  .u003-btn.is-icon-only {
    width: 32px;
    padding: 0;
    flex-shrink: 0;
  }

  .u003-btn.is-xs.is-icon-only {
    width: 28px;
    height: 28px;
    padding: 0;
  }

  .u003-btn.is-md.is-icon-only {
    width: 38px;
    height: 38px;
    padding: 0;
  }

  .u003-btn:hover:not(:disabled) {
    background-color: color-mix(in srgb, var(--u003-tone) 20%, var(--ux-surface));
  }

  .u003-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .u003-btn:focus-visible {
    outline: 2px solid var(--u003-tone);
    outline-offset: 3px;
  }

  .u003-lab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }

  .u003-btn.is-xs .u003-lab {
    font-size: 0.72rem;
    gap: 4px;
  }

  .u003-btn.is-md .u003-lab {
    font-size: var(--cui-text-sm);
  }

  .u003-fill {
    position: absolute;
    inset: 0;
    background: var(--u003-tone);
    color: var(--u003-ink);
    clip-path: inset(0 calc(100% - var(--p) * 100%) 0 0);
    pointer-events: none;
  }

  .u003-btn.is-holding {
    transform: scale(0.97);
    animation: u003-shake 0.12s linear infinite;
    animation-play-state: var(--shake, paused);
  }

  :global(.u003-spin) {
    animation: u003-spin 0.9s linear infinite;
  }

  @keyframes u003-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @keyframes u003-shake {
    0%,
    100% {
      translate: 0 0;
    }
    25% {
      translate: -0.6px 0.3px;
    }
    75% {
      translate: 0.6px -0.3px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u003-btn {
      transition: none;
    }
    .u003-btn.is-holding,
    :global(.u003-spin) {
      animation: none;
    }
  }
</style>
