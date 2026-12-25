<!-- Lucian UX/UI Prompt #003 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#003 -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { RotateCcw } from 'lucide-svelte';

  interface Props {
    label?: string;
    loadingLabel?: string;
    ariaLabel?: string;
    holdMs?: number;
    disabled?: boolean;
    loading?: boolean;
    size?: 'sm' | 'md';
    onConfirm: () => void | Promise<void>;
  }

  let {
    label = 'Hold to cancel & restart',
    loadingLabel = 'Cancelling…',
    ariaLabel,
    holdMs = 1200,
    disabled = false,
    loading = false,
    size = 'sm',
    onConfirm,
  }: Props = $props();

  let btnEl = $state<HTMLButtonElement | null>(null);
  let p = $state(0);
  let holding = $state(false);
  let raf = 0;
  let last = 0;
  let finished = false;

  function isReducedMotion(): boolean {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  const shouldShake = $derived(holding && p > 0.55 && !isReducedMotion());
  const computedAriaLabel = $derived(
    ariaLabel ?? `${label} (press and hold for ${(holdMs / 1000).toFixed(1)} seconds, or hold Space)`,
  );

  function stopLoop() {
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    last = 0;
  }

  function tick(now: number) {
    if (!btnEl?.isConnected) {
      stopLoop();
      return;
    }
    const dt = now - (last || now);
    last = now;
    if (holding) {
      p = Math.min(1, p + dt / holdMs);
    } else {
      p = Math.max(0, p - dt / (holdMs / 2.4));
    }

    if (p >= 1 && holding) {
      holding = false;
      finished = true;
      stopLoop();
      void Promise.resolve(onConfirm()).finally(() => {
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
    if (!holding) return;
    holding = false;
    if (!raf && p > 0) {
      raf = requestAnimationFrame(tick);
    }
  }

  onDestroy(() => {
    stopLoop();
  });
</script>

<button
  bind:this={btnEl}
  type="button"
  class="ux u003-btn"
  class:is-holding={holding}
  class:is-md={size === 'md'}
  style:--p={p.toFixed(4)}
  style:--shake={shouldShake ? 'running' : 'paused'}
  aria-label={computedAriaLabel}
  aria-busy={loading}
  disabled={disabled || loading}
  onpointerdown={(e) => {
    if (e.button === 0 && !disabled && !loading) {
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // Ignore if pointer capture unsupported.
      }
      startHold();
    }
  }}
  onpointerup={stopHold}
  onpointercancel={stopHold}
  onlostpointercapture={stopHold}
  oncontextmenu={(e) => e.preventDefault()}
  onkeydown={(e) => {
    if (e.key === ' ' || e.key === 'Enter') {
      e.preventDefault();
      if (!e.repeat) startHold();
    }
  }}
  onkeyup={(e) => {
    if (e.key === ' ' || e.key === 'Enter') stopHold();
  }}
  onblur={stopHold}
  onclick={(e) => e.preventDefault()}
>
  <span class="u003-lab">
    <RotateCcw size={size === 'md' ? 15 : 13} aria-hidden="true" />
    <span>{loading ? loadingLabel : label}</span>
  </span>
  <span class="u003-lab u003-fill" aria-hidden="true">
    <RotateCcw size={size === 'md' ? 15 : 13} />
    <span>{loading ? loadingLabel : label}</span>
  </span>
</button>

<style>
  .u003-btn {
    --p: 0;
    --u003-edge: color-mix(in srgb, var(--ux-danger) 48%, transparent);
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
      color-mix(in srgb, var(--ux-danger) 12%, var(--ux-surface));
    background-origin: border-box;
    color: var(--ux-danger);
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
    cursor: pointer;
    transition:
      transform 0.5s var(--ux-spring),
      opacity 0.4s var(--ux-ease);
  }

  .u003-btn.is-md {
    height: 38px;
    padding: 0 16px;
  }

  .u003-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .u003-btn:focus-visible {
    outline: 2px solid var(--ux-danger);
    outline-offset: 3px;
  }

  .u003-lab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }

  .u003-btn.is-md .u003-lab {
    font-size: var(--cui-text-sm);
  }

  .u003-fill {
    position: absolute;
    inset: 0;
    background: var(--ux-danger);
    color: var(--ux-accent-ink);
    clip-path: inset(0 calc(100% - var(--p) * 100%) 0 0);
    pointer-events: none;
  }

  .u003-btn.is-holding {
    transform: scale(0.97);
    animation: u003-shake 0.12s linear infinite;
    animation-play-state: var(--shake, paused);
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
    .u003-btn.is-holding {
      animation: none;
    }
  }
</style>
