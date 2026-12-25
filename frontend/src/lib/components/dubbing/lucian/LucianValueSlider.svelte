<!-- Lucian UX/UI Prompt #017 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#017 -->
<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    value: number;
    min?: number;
    max?: number;
    step?: number;
    label: string;
    hint?: string;
    ticks?: string[];
    disabled?: boolean;
    formatValue?: (val: number) => string;
    onchange?: (val: number) => void;
  }

  let {
    value = $bindable(0),
    min = 0,
    max = 100,
    step = 1,
    label,
    hint,
    ticks,
    disabled = false,
    formatValue = (v: number) => String(v),
    onchange,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let trackEl: HTMLDivElement | undefined = $state();
  let thumbEl: HTMLSpanElement | undefined = $state();
  let bubEl: HTMLSpanElement | undefined = $state();
  let isDrag = $state(false);
  let rm = $state(false);
  let lastX = 0;
  let lastT = 0;
  let stillTimer: ReturnType<typeof setTimeout> | null = null;

  let pct = $derived(max > min ? Math.max(0, Math.min(1, (value - min) / (max - min))) : 0);
  let valueText = $derived(formatValue(value));

  function clampStep(raw: number): number {
    const snapped = Math.round((raw - min) / step) * step + min;
    return Math.max(min, Math.min(max, Number(snapped.toFixed(4))));
  }

  function setTilt(deg: number) {
    if (rm || !bubEl) return;
    const clamped = Math.max(-22, Math.min(22, deg));
    bubEl.style.setProperty('--tilt', `${clamped.toFixed(1)}deg`);
    if (stillTimer) clearTimeout(stillTimer);
    stillTimer = setTimeout(() => {
      bubEl?.style.setProperty('--tilt', '0deg');
      stillTimer = null;
    }, 90);
  }

  function updateFromX(clientX: number) {
    if (!trackEl) return;
    const r = trackEl.getBoundingClientRect();
    const p = Math.max(0, Math.min(1, (clientX - r.left) / Math.max(1, r.width)));
    const next = clampStep(min + p * (max - min));
    if (next !== value) {
      value = next;
      onchange?.(next);
    }
  }

  function onPointerDown(e: PointerEvent) {
    if (disabled || e.button !== 0 || !trackEl) return;
    trackEl.setPointerCapture(e.pointerId);
    isDrag = true;
    lastX = e.clientX;
    lastT = performance.now();
    updateFromX(e.clientX);
    thumbEl?.focus({ preventScroll: true });
  }

  function onPointerMove(e: PointerEvent) {
    if (!trackEl || !trackEl.hasPointerCapture(e.pointerId)) return;
    const now = performance.now();
    const vel = (e.clientX - lastX) / Math.max(8, now - lastT);
    lastX = e.clientX;
    lastT = now;
    setTilt(-vel * 14);
    updateFromX(e.clientX);
  }

  function endDrag() {
    isDrag = false;
    bubEl?.style.setProperty('--tilt', '0deg');
  }

  function onKeydown(e: KeyboardEvent) {
    if (disabled) return;
    const bigStep = Math.max(step, (max - min) / 10);
    let delta: number | null = null;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') delta = step;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') delta = -step;
    else if (e.key === 'PageUp') delta = bigStep;
    else if (e.key === 'PageDown') delta = -bigStep;
    else if (e.key === 'Home') delta = min - value;
    else if (e.key === 'End') delta = max - value;
    if (delta === null) return;
    e.preventDefault();
    const next = clampStep(value + delta);
    if (next !== value) {
      value = next;
      onchange?.(next);
      setTilt(delta > 0 ? -9 : 9);
    }
  }

  onMount(() => {
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    rm = mq.matches;
    const onChange = (e: MediaQueryListEvent) => {
      rm = e.matches;
    };
    mq.addEventListener('change', onChange);
    return () => {
      mq.removeEventListener('change', onChange);
      if (stillTimer) clearTimeout(stillTimer);
    };
  });
</script>

<div
  bind:this={root}
  class="ux u017"
  class:is-drag={isDrag}
  class:is-disabled={disabled}
  style:--v={pct.toFixed(4)}
>
  <div class="u017-head">
    <b>{label}</b>
    {#if hint}<span>{hint}</span>{/if}
  </div>
  <div
    bind:this={trackEl}
    class="u017-track"
    onpointerdown={onPointerDown}
    onpointermove={onPointerMove}
    onpointerup={endDrag}
    onpointercancel={endDrag}
  >
    <span class="u017-fill" aria-hidden="true"></span>
    <span bind:this={bubEl} class="u017-bub" aria-hidden="true">
      <span class="u017-val">{valueText}</span>
    </span>
    <span
      bind:this={thumbEl}
      class="u017-thumb"
      role="slider"
      tabindex={disabled ? -1 : 0}
      aria-label={label}
      aria-disabled={disabled}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-valuetext={valueText}
      onkeydown={onKeydown}
    ></span>
  </div>
  {#if ticks && ticks.length > 1}
    <div class="u017-ticks" aria-hidden="true">
      {#each ticks as t, i (i)}
        <span class:on={i / (ticks.length - 1) <= pct + 0.001}>{t}</span>
      {/each}
    </div>
  {/if}
</div>

<style>
  :global(.u017) {
    position: relative;
    width: 100%;
    max-width: 100%;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding: 8px 12px 4px;
  }
  :global(.u017.is-disabled) {
    opacity: 0.45;
    pointer-events: none;
  }
  :global(.u017-head) {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 52px;
  }
  :global(.u017-head b) {
    font-size: 13.5px;
    font-weight: 720;
    letter-spacing: -0.02em;
  }
  :global(.u017-head span) {
    font-size: 12px;
    color: var(--ux-ink-3);
  }
  :global(.u017-track) {
    position: relative;
    height: 10px;
    border-radius: 999px;
    background: var(--ux-surface-3);
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.14);
    cursor: pointer;
    touch-action: none;
  }
  :global(.u017-fill) {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: calc(var(--v) * 100%);
    border-radius: inherit;
    background: var(--ux-grad);
  }
  :global(.u017-fill::after) {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.28), transparent 60%);
  }
  :global(.u017-thumb) {
    position: absolute;
    left: calc(var(--v) * 100%);
    top: 50%;
    width: 26px;
    height: 26px;
    margin: -13px 0 0 -13px;
    border-radius: 50%;
    background: var(--ux-surface);
    cursor: grab;
    box-shadow:
      0 0 0 3px var(--ux-accent),
      0 6px 14px -6px var(--ux-shadow-strong);
    transition:
      transform 0.35s var(--ux-spring),
      box-shadow 0.3s var(--ux-ease);
  }
  :global(.u017-thumb:hover) {
    transform: scale(1.08);
  }
  :global(.u017.is-drag .u017-thumb) {
    cursor: grabbing;
    transform: scale(1.15);
    box-shadow:
      0 0 0 3px var(--ux-accent),
      0 0 0 9px var(--ux-accent-soft),
      0 8px 18px -6px var(--ux-shadow-strong);
  }
  :global(.u017-thumb:focus-visible) {
    outline: none;
    box-shadow:
      0 0 0 3px var(--ux-accent),
      0 0 0 8px color-mix(in srgb, var(--ux-accent) 35%, transparent);
  }
  :global(.u017-bub) {
    position: absolute;
    left: calc(var(--v) * 100%);
    bottom: 24px;
    transform-origin: 50% 100%;
    transform: translateX(-50%) rotate(var(--tilt, 0deg)) scale(var(--bs, 1));
    transition: transform 0.55s var(--ux-spring);
    pointer-events: none;
  }
  :global(.u017.is-drag .u017-bub) {
    --bs: 1.1;
    transition: transform 0.12s linear;
  }
  :global(.u017-bub span) {
    display: block;
    padding: 6px 11px;
    border-radius: 12px;
    background: var(--ux-ink);
    color: var(--ux-page);
    font-size: 13.5px;
    font-weight: 760;
    letter-spacing: -0.02em;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
    box-shadow: 0 10px 20px -10px var(--ux-shadow-strong);
  }
  :global(.u017-bub::after) {
    content: '';
    position: absolute;
    left: 50%;
    bottom: -4px;
    width: 10px;
    height: 10px;
    margin-left: -5px;
    border-radius: 2px;
    background: var(--ux-ink);
    transform: rotate(45deg);
  }
  :global(.u017-ticks) {
    display: flex;
    justify-content: space-between;
    margin-top: 16px;
    font-size: 11px;
    font-weight: 600;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }
  :global(.u017-ticks span) {
    position: relative;
    transition: color 0.3s var(--ux-ease);
  }
  :global(.u017-ticks span.on) {
    color: var(--ux-ink);
  }
  :global(.u017-ticks span::before) {
    content: '';
    position: absolute;
    left: 50%;
    top: -9px;
    width: 2px;
    height: 5px;
    margin-left: -1px;
    border-radius: 1px;
    background: currentColor;
    opacity: 0.6;
  }
</style>
