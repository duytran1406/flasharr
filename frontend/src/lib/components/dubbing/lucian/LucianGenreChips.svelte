<!-- Lucian UX/UI Prompt #019 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#019 -->
<script lang="ts">
  import { onMount } from 'svelte';

  export interface LucianChipOption {
    value: string;
    label: string;
  }

  interface Props {
    options: LucianChipOption[];
    selected?: string[];
    max?: number;
    title?: string;
    subtitle?: string;
    ariaLabel?: string;
    maxMessage?: string;
    onchange?: (selected: string[]) => void;
  }

  let {
    options,
    selected = $bindable([]),
    max = 5,
    title,
    subtitle,
    ariaLabel = 'Select options',
    maxMessage,
    onchange,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let isWarn = $state(false);
  let deniedValue = $state<string | null>(null);
  let warnTimer: ReturnType<typeof setTimeout> | null = null;
  let msg = $derived(
    isWarn
      ? (maxMessage ?? `Maximum ${max}`)
      : selected.length >= max
        ? `${selected.length}/${max}`
        : ''
  );

  function toggle(val: string) {
    const has = selected.includes(val);
    if (!has && max > 0 && selected.length >= max) {
      deniedValue = null;
      isWarn = false;
      requestAnimationFrame(() => {
        deniedValue = val;
        isWarn = true;
      });
      if (warnTimer) clearTimeout(warnTimer);
      warnTimer = setTimeout(() => {
        isWarn = false;
        deniedValue = null;
        warnTimer = null;
      }, 1600);
      return;
    }
    const next = has ? selected.filter((v) => v !== val) : [...selected, val];
    selected = next;
    onchange?.(next);
  }

  onMount(() => {
    return () => {
      if (warnTimer) clearTimeout(warnTimer);
    };
  });
</script>

<div bind:this={root} class="ux u019" class:is-warn={isWarn}>
  {#if title || subtitle || max > 0}
    <div class="u019-head">
      <div>
        {#if title}<b>{title}</b>{/if}
        {#if subtitle}<small>{subtitle}</small>{/if}
      </div>
      {#if max > 0 && max <= 8}
        <span class="u019-cnt">
          <span class="u019-dots" aria-hidden="true">
            {#each Array.from({ length: max }) as _, i (i)}
              <i class:on={i < selected.length}></i>
            {/each}
          </span>
          <span class="u019-n">{selected.length}/{max}</span>
        </span>
      {/if}
    </div>
  {/if}

  <div class="u019-list" role="group" aria-label={ariaLabel}>
    {#each options as opt (opt.value)}
      {@const pressed = selected.includes(opt.value)}
      <button
        type="button"
        class="u019-chip"
        class:is-no={deniedValue === opt.value}
        aria-pressed={pressed}
        onclick={() => toggle(opt.value)}
      >
        <i aria-hidden="true">
          <svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg>
        </i>
        {opt.label}
      </button>
    {/each}
  </div>

  {#if msg}
    <p class="u019-msg" aria-live="polite">{msg}</p>
  {/if}
</div>

<style>
  :global(.u019) {
    position: relative;
    width: 100%;
    max-width: 100%;
  }
  :global(.u019-head) {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 10px;
  }
  :global(.u019-head b) {
    display: block;
    font-size: 14.5px;
    font-weight: 760;
    letter-spacing: -0.02em;
  }
  :global(.u019-head small) {
    display: block;
    margin-top: 2px;
    font-size: 12px;
    color: var(--ux-ink-3);
  }
  :global(.u019-cnt) {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 700;
    color: var(--ux-ink-2);
    font-variant-numeric: tabular-nums;
    transition: color 0.3s var(--ux-ease);
    flex: none;
  }
  :global(.u019-dots) {
    display: flex;
    gap: 3px;
  }
  :global(.u019-dots i) {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ux-line-2);
    transition:
      background-color 0.3s var(--ux-ease),
      transform 0.4s var(--ux-spring);
  }
  :global(.u019-dots i.on) {
    background: var(--ux-accent);
    transform: scale(1.15);
  }
  :global(.u019.is-warn .u019-cnt) {
    color: var(--ux-danger);
    animation: u019-flash 0.5s var(--ux-ease);
  }
  @keyframes u019-flash {
    30% {
      transform: scale(1.08);
    }
  }
  :global(.u019-list) {
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    gap: 8px;
  }
  :global(.u019-chip) {
    display: inline-flex;
    align-items: center;
    height: 36px;
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--ux-surface-2);
    color: var(--ux-ink-2);
    font-size: 13px;
    font-weight: 640;
    box-shadow: inset 0 0 0 1px var(--ux-line-2);
    transition:
      background-color 0.35s var(--ux-ease),
      color 0.3s var(--ux-ease),
      box-shadow 0.3s var(--ux-ease),
      padding 0.45s var(--ux-spring),
      transform 0.4s var(--ux-spring);
  }
  :global(.u019-chip:hover) {
    color: var(--ux-ink);
    box-shadow: inset 0 0 0 1px var(--ux-ink-3);
  }
  :global(.u019-chip:active) {
    transform: scale(0.94);
  }
  :global(.u019-chip:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 3px;
  }
  :global(.u019-chip i) {
    display: grid;
    place-items: center;
    width: 0;
    height: 16px;
    margin-right: 0;
    overflow: hidden;
    opacity: 0;
    transition:
      width 0.45s var(--ux-spring),
      margin 0.45s var(--ux-spring),
      opacity 0.25s var(--ux-ease);
  }
  :global(.u019-chip svg) {
    width: 14px;
    height: 14px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u019-chip[aria-pressed='true']) {
    background: var(--ux-ink);
    color: var(--ux-page);
    box-shadow: 0 10px 18px -12px var(--ux-shadow-strong);
    padding-left: 11px;
  }
  :global(.u019-chip[aria-pressed='true'] i) {
    width: 16px;
    margin-right: 5px;
    opacity: 1;
  }
  :global(.u019-chip.is-no) {
    animation: u019-no 0.4s var(--ux-ease);
  }
  @keyframes u019-no {
    20% {
      transform: translateX(-5px);
    }
    45% {
      transform: translateX(4px);
    }
    70% {
      transform: translateX(-2px);
    }
  }
  :global(.u019-msg) {
    min-height: 18px;
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--ux-ink-3);
    transition: color 0.3s var(--ux-ease);
  }
  :global(.u019.is-warn .u019-msg) {
    color: var(--ux-danger);
  }
</style>
