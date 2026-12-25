<!-- Lucian UX/UI Prompt #003 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#003 -->
<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    onClear: () => void;
    disabled?: boolean;
    label?: string;
    iconOnly?: boolean;
  }

  let {
    onClear,
    disabled = false,
    label = 'Hold to clear cache',
    iconOnly = false,
  }: Props = $props();

  const HOLD_MS = 1200;

  let buttonEl: HTMLButtonElement | undefined = $state();
  let progress = $state(0);
  let holding = $state(false);
  let shaking = $state(false);
  let liveText = $state('');

  let raf = 0;
  let last = 0;
  let keyHeld = false;
  let reducedMotion = false;

  function step(now: number) {
    const dt = last ? Math.min(64, now - last) : 0;
    last = now;
    if (holding) {
      progress = Math.min(1, progress + dt / HOLD_MS);
    } else {
      progress = Math.max(0, progress - dt / (HOLD_MS / 2.4));
    }

    if (buttonEl) {
      buttonEl.style.setProperty('--p', progress.toFixed(4));
    }

    shaking = holding && progress > 0.55 && !reducedMotion;

    if (progress >= 1 && holding) {
      holding = false;
      shaking = false;
      keyHeld = false;
      progress = 0;
      if (buttonEl) {
        buttonEl.style.setProperty('--p', '0');
      }
      raf = 0;
      last = 0;
      liveText = 'Search cache cleared. Starting a fresh search.';
      onClear();
      return;
    }

    if ((holding && progress < 1) || (!holding && progress > 0)) {
      raf = requestAnimationFrame(step);
    } else {
      raf = 0;
      last = 0;
      shaking = false;
    }
  }

  function startHold() {
    if (disabled || holding) return;
    holding = true;
    liveText = '';
    if (!raf) {
      last = 0;
      raf = requestAnimationFrame(step);
    }
  }

  function stopHold() {
    if (!holding) return;
    holding = false;
    shaking = false;
    keyHeld = false;
    if (!raf && progress > 0) {
      last = 0;
      raf = requestAnimationFrame(step);
    }
  }

  function handlePointerDown(event: PointerEvent) {
    if (disabled || event.button !== 0) return;
    buttonEl?.setPointerCapture(event.pointerId);
    startHold();
  }

  function handleKeyDown(event: KeyboardEvent) {
    if (disabled || event.repeat) return;
    if (event.key === ' ' || event.key === 'Enter') {
      event.preventDefault();
      if (!keyHeld) {
        keyHeld = true;
        startHold();
      }
    }
  }

  function handleKeyUp(event: KeyboardEvent) {
    if (event.key === ' ' || event.key === 'Enter') {
      stopHold();
    }
  }

  function handleContextMenu(event: MouseEvent) {
    event.preventDefault();
  }

  onMount(() => {
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    reducedMotion = mq.matches;
    const onChange = (event: MediaQueryListEvent) => {
      reducedMotion = event.matches;
      if (reducedMotion) shaking = false;
    };
    mq.addEventListener('change', onChange);
    return () => {
      mq.removeEventListener('change', onChange);
      if (raf) cancelAnimationFrame(raf);
      raf = 0;
    };
  });
</script>

<span class="ux u003">
  <button
    bind:this={buttonEl}
    type="button"
    class="u003-btn"
    class:icon-only={iconOnly}
    class:holding
    class:shaking
    {disabled}
    title={`${label} — press and hold to clear search cache and search again`}
    aria-label="{label} — press and hold to clear search cache and search again"
    onpointerdown={handlePointerDown}
    onpointerup={stopHold}
    onpointercancel={stopHold}
    onlostpointercapture={stopHold}
    onkeydown={handleKeyDown}
    onkeyup={handleKeyUp}
    onblur={stopHold}
    oncontextmenu={handleContextMenu}
  >
    <span class="u003-base">
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M4 7h16" />
        <path d="M9.5 7V5.2a1.2 1.2 0 0 1 1.2-1.2h2.6a1.2 1.2 0 0 1 1.2 1.2V7" />
        <path d="M6.8 7 7.6 18.6A1.5 1.5 0 0 0 9.1 20h5.8a1.5 1.5 0 0 0 1.5-1.4L17.2 7" />
      </svg>
      {#if !iconOnly}<span>{label}</span>{/if}
    </span>
    <span class="u003-fill" aria-hidden="true">
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M4 7h16" />
        <path d="M9.5 7V5.2a1.2 1.2 0 0 1 1.2-1.2h2.6a1.2 1.2 0 0 1 1.2 1.2V7" />
        <path d="M6.8 7 7.6 18.6A1.5 1.5 0 0 0 9.1 20h5.8a1.5 1.5 0 0 0 1.5-1.4L17.2 7" />
      </svg>
      {#if !iconOnly}<span>{label}</span>{/if}
    </span>
  </button>
  <span class="u003-live" role="status" aria-live="polite">{liveText}</span>
</span>

<style>
  .u003 {
    position: relative;
    display: inline-flex;
    align-items: center;
    -webkit-user-select: none;
    user-select: none;
  }

  .u003-btn {
    --u003-edge: color-mix(in srgb, var(--cui-danger) 36%, var(--cui-line-strong));
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: var(--cui-control-height);
    padding: 0 14px;
    border: 1px solid var(--u003-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--u003-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--u003-edge) 0 5.5px, transparent 5.8px),
      var(--cui-surface-2);
    background-origin: border-box;
    color: var(--cui-text-secondary);
    font: inherit;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
    box-shadow: 0 6px 16px -10px var(--cui-shadow-color-strong);
    touch-action: none;
    -webkit-tap-highlight-color: transparent;
    transition:
      transform 0.2s var(--cui-ease-out),
      border-color 0.2s var(--cui-ease-out),
      background-color 0.2s var(--cui-ease-out),
      color 0.2s var(--cui-ease-out),
      box-shadow 0.2s var(--cui-ease-out);
  }

  .u003-btn.icon-only {
    width: 38px;
    height: 38px;
    min-width: 38px;
    min-height: 38px;
    padding: 0;
  }

  @media (pointer: coarse) {
    .u003-btn {
      min-height: var(--cui-touch-min);
    }
    .u003-btn.icon-only {
      width: var(--cui-touch-min);
      height: var(--cui-touch-min);
      min-width: var(--cui-touch-min);
    }
  }

  .u003-btn:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }

  @media (hover: hover) {
    .u003-btn:hover:not(:disabled) {
      --u003-edge: color-mix(in srgb, var(--cui-danger) 72%, var(--cui-line-strong));
      background:
        linear-gradient(135deg, var(--u003-edge) 0 5.5px, transparent 5.8px),
        linear-gradient(315deg, var(--u003-edge) 0 5.5px, transparent 5.8px),
        color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-3));
      background-origin: border-box;
      border-color: var(--u003-edge);
      color: var(--cui-text-primary);
    }
  }

  .u003-btn:focus-visible {
    outline: 2px solid var(--cui-danger);
    outline-offset: 3px;
  }

  .u003-btn.holding {
    transform: scale(0.96);
  }

  .u003-btn.shaking {
    animation: u003-shake 0.12s linear infinite;
  }

  @keyframes u003-shake {
    0%,
    100% {
      transform: scale(0.96) translate(0, 0);
    }
    25% {
      transform: scale(0.96) translate(-0.6px, 0.3px);
    }
    75% {
      transform: scale(0.96) translate(0.6px, -0.3px);
    }
  }

  .u003-base,
  .u003-fill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
  }

  .u003-fill {
    position: absolute;
    inset: 0;
    justify-content: center;
    padding: 0 14px;
    border-radius: 0;
    background: var(--cui-danger);
    color: var(--cui-text-on-accent, #07080d);
    clip-path: inset(0 calc(100% - var(--p, 0) * 100%) 0 0);
    pointer-events: none;
  }

  .u003-btn.icon-only .u003-fill {
    padding: 0;
    clip-path: inset(calc(100% - var(--p, 0) * 100%) 0 0 0);
  }

  .u003-base svg,
  .u003-fill svg {
    width: 16px;
    height: 16px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.85;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u003-live {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  @media (prefers-reduced-motion: reduce) {
    .u003-btn,
    .u003-btn.holding,
    .u003-btn.shaking {
      transform: none;
      animation: none;
      transition: none;
    }
  }
</style>
