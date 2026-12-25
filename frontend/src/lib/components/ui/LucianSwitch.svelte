<!-- Lucian UX/UI Prompt #013 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#013 -->
<script lang="ts">
  import { onDestroy } from 'svelte';

  interface Props {
    checked: boolean;
    label: string;
    offText: string;
    onText: string;
    id?: string;
    disabled?: boolean;
    onchange?: (checked: boolean) => void;
  }

  let {
    checked = $bindable(false),
    label,
    offText,
    onText,
    id,
    disabled = false,
    onchange,
  }: Props = $props();

  const TRACK_MIN = 4;
  const TRACK_MAX = 30;
  const TRACK_MID = (TRACK_MIN + TRACK_MAX) / 2;
  const KNOB_BASE = 22;

  const uid = $props.id();
  const labelId = `${uid}-label`;
  const switchId = $derived(id ?? `${uid}-sw`);

  let swEl = $state<HTMLButtonElement | null>(null);
  let knobEl = $state<HTMLSpanElement | null>(null);

  let stretching = $state(false);
  let dragging = $state(false);
  let stretchTimer: ReturnType<typeof setTimeout> | null = null;
  let drag: { x: number; moved: boolean; start: number } | null = null;
  let skipClick = false;

  function isReducedMotion(): boolean {
    if (typeof window === 'undefined') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function applyValue(next: boolean) {
    const changed = next !== checked;
    checked = next;
    if (changed) {
      onchange?.(next);
    }
    if (!isReducedMotion()) {
      stretching = true;
      if (stretchTimer) clearTimeout(stretchTimer);
      stretchTimer = setTimeout(() => {
        stretching = false;
        stretchTimer = null;
      }, 170);
    }
  }

  function handlePointerDown(e: PointerEvent) {
    if (disabled || e.button !== 0 || !swEl) return;
    drag = { x: e.clientX, moved: false, start: checked ? TRACK_MAX : TRACK_MIN };
    swEl.setPointerCapture(e.pointerId);
  }

  function handlePointerMove(e: PointerEvent) {
    if (!drag || !swEl || !knobEl) return;
    const scale = swEl.offsetWidth > 0 ? swEl.getBoundingClientRect().width / swEl.offsetWidth : 1;
    const dx = (e.clientX - drag.x) / (scale || 1);
    if (Math.abs(dx) > 4) drag.moved = true;
    if (!drag.moved) return;
    dragging = true;
    const x = Math.max(TRACK_MIN, Math.min(TRACK_MAX, drag.start + dx));
    knobEl.style.left = `${x}px`;
    knobEl.style.width = `${KNOB_BASE + Math.min(10, Math.abs(dx) * 0.25)}px`;
  }

  function handlePointerEnd() {
    if (!drag) return;
    const current = drag;
    drag = null;
    dragging = false;
    const x = knobEl ? parseFloat(knobEl.style.left || String(checked ? TRACK_MAX : TRACK_MIN)) : 0;
    if (knobEl) {
      knobEl.style.left = '';
      knobEl.style.width = '';
    }
    if (current.moved) {
      applyValue(x > TRACK_MID);
      skipClick = true;
    }
  }

  function handleClick() {
    if (disabled) return;
    if (skipClick) {
      skipClick = false;
      return;
    }
    applyValue(!checked);
  }

  onDestroy(() => {
    if (stretchTimer) clearTimeout(stretchTimer);
  });
</script>

<div
  class="ux u013"
  class:is-on={checked}
  class:is-stretch={stretching}
  class:is-drag={dragging}
  class:is-disabled={disabled}
>
  <button
    id={switchId}
    bind:this={swEl}
    class="u013-sw"
    type="button"
    role="switch"
    {disabled}
    aria-checked={checked}
    aria-labelledby={labelId}
    onpointerdown={handlePointerDown}
    onpointermove={handlePointerMove}
    onpointerup={handlePointerEnd}
    onpointercancel={handlePointerEnd}
    onclick={handleClick}
  >
    <span class="u013-knob" bind:this={knobEl} aria-hidden="true">
      <svg viewBox="0 0 24 24">
        <path class="u013-x" d="M7.5 7.5l9 9M16.5 7.5l-9 9" />
        <path class="u013-v" d="M5.5 12.5l4.5 4.5 8.5-9" />
      </svg>
    </span>
  </button>
  <div class="u013-txt">
    <label for={switchId} id={labelId} class="u013-lab">{label}</label>
    <span class="u013-sub" aria-live="polite">
      <span>{offText}</span>
      <span>{onText}</span>
    </span>
  </div>
</div>

<style>
  .u013 {
    --u013-on: linear-gradient(135deg, var(--cui-success), var(--cui-primary));
    --u013-edge: var(--cui-line);
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-width: 0;
    min-height: 54px;
    padding: 10px 12px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    border: 1px solid var(--u013-edge);
    background:
      linear-gradient(135deg, var(--u013-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--u013-edge) 0 5.5px, transparent 5.8px),
      var(--cui-surface-2);
    background-origin: border-box;
    transition:
      border-color 0.2s var(--ux-ease),
      background-color 0.2s var(--ux-ease);
  }

  .u013:hover:not(.is-disabled) {
    --u013-edge: var(--cui-line-strong);
  }

  .u013.is-on:not(.is-disabled) {
    --u013-edge: color-mix(in srgb, var(--cui-primary) 34%, var(--cui-line));
  }

  .u013.is-disabled {
    opacity: 0.55;
  }

  .u013-sw {
    position: relative;
    flex: none;
    width: 56px;
    height: 30px;
    border: 0;
    padding: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--cui-line-strong) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--cui-line-strong) 0 5.5px, transparent 5.8px),
      var(--cui-surface-3, var(--cui-surface-1));
    background-origin: border-box;
    touch-action: pan-y;
    cursor: pointer;
    box-shadow:
      inset 0 2px 5px var(--cui-shadow-color),
      inset 0 0 0 1px var(--cui-line-strong);
    transition: box-shadow 0.5s var(--ux-ease);
  }

  .u013-sw:disabled {
    cursor: not-allowed;
  }

  .u013-sw::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 0;
    background: var(--u013-on);
    opacity: 0;
    transition: opacity 0.45s var(--ux-ease);
  }

  .u013-sw:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 3px;
  }

  .u013.is-on .u013-sw::before {
    opacity: 1;
  }

  .u013.is-on .u013-sw {
    box-shadow:
      inset 0 1px 3px var(--cui-shadow-color),
      0 8px 18px -10px color-mix(in srgb, var(--cui-primary) 75%, transparent);
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 36%, transparent));
  }

  .u013-knob {
    position: absolute;
    top: 4px;
    left: 4px;
    width: 22px;
    height: 22px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-text-primary);
    display: grid;
    place-items: center;
    box-shadow:
      0 1px 0 color-mix(in srgb, var(--cui-text-primary) 80%, transparent) inset,
      0 3px 8px -2px var(--cui-shadow-color-strong);
    transition:
      left 0.5s var(--ux-spring),
      width 0.32s var(--ux-ease);
  }

  .u013.is-on .u013-knob {
    left: 30px;
  }

  .u013.is-stretch .u013-knob {
    width: 32px;
    transition:
      left 0.5s var(--ux-spring),
      width 0.18s var(--ux-ease);
  }

  .u013.is-on.is-stretch .u013-knob {
    left: 20px;
  }

  .u013.is-drag .u013-knob {
    transition: width 0.2s var(--ux-ease);
  }

  .u013-knob svg {
    width: 12px;
    height: 12px;
    fill: none;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u013-x {
    stroke: var(--cui-surface-1);
    stroke-dasharray: 14;
    stroke-dashoffset: 0;
    transition: stroke-dashoffset 0.3s var(--ux-ease) 0.1s;
  }

  .u013-v {
    stroke: var(--cui-primary);
    stroke-dasharray: 20;
    stroke-dashoffset: 20;
    transition: stroke-dashoffset 0.35s var(--ux-ease);
  }

  .u013.is-on .u013-x {
    stroke-dashoffset: 14;
    transition-delay: 0s;
  }

  .u013.is-on .u013-v {
    stroke-dashoffset: 0;
    transition-delay: 0.18s;
  }

  .u013-txt {
    flex: 1;
    min-width: 0;
  }

  .u013-lab {
    display: block;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    line-height: 1.3;
    color: var(--cui-text-primary);
    cursor: pointer;
  }

  .u013.is-disabled .u013-lab {
    cursor: not-allowed;
  }

  .u013-sub {
    position: relative;
    display: grid;
    align-items: center;
    min-height: 18px;
    margin-top: 2px;
    overflow: hidden;
    font-size: 0.6875rem;
    color: var(--cui-text-tertiary);
  }

  .u013-sub span {
    grid-area: 1 / 1;
    display: block;
    line-height: 1.4;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    transition:
      transform 0.5s var(--ux-spring),
      opacity 0.3s var(--ux-ease);
  }

  .u013-sub span + span {
    transform: translateY(100%);
    opacity: 0;
    color: var(--cui-success);
    font-weight: 600;
  }

  @media (max-width: 520px) {
    .u013-sub span {
      white-space: normal;
    }
  }

  .u013.is-on .u013-sub span:first-child {
    transform: translateY(-100%);
    opacity: 0;
  }

  .u013.is-on .u013-sub span + span {
    transform: none;
    opacity: 1;
  }

  @media (forced-colors: active) {
    .u013-sw {
      border: 1px solid ButtonText;
    }
    .u013.is-on .u013-sw {
      background: Highlight;
    }
    .u013-knob {
      border: 2px solid ButtonText;
      background: Canvas;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u013,
    .u013-sw,
    .u013-sw::before,
    .u013-knob,
    .u013-x,
    .u013-v,
    .u013-sub span {
      transition-duration: 0.001ms;
    }
  }
</style>
