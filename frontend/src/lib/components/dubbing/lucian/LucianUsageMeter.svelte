<!-- Lucian UX/UI Prompt #299 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#299 -->
<script lang="ts">
  import { onMount } from 'svelte';

  export interface LucianUsageMeterRow {
    id: string;
    label: string;
    used: number;
    limit: number;
    projected?: number;
    unit?: string;
    overMessage?: string;
  }

  interface Props {
    title?: string;
    subtitle?: string;
    rows: LucianUsageMeterRow[];
    warnThreshold?: number;
    warnMessage?: string;
    forecastLabel?: string;
    actionLabel?: string;
    onaction?: () => void;
  }

  let {
    title = 'Usage',
    subtitle = '',
    rows,
    warnThreshold = 0.8,
    warnMessage = 'Approaching limit',
    forecastLabel = 'Forecast',
    actionLabel,
    onaction,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let showForecast = $state(false);

  let isWarn = $derived(
    rows.some((r) => {
      const p = r.limit > 0 ? r.used / r.limit : 0;
      const projP = r.limit > 0 && typeof r.projected === 'number' ? r.projected / r.limit : 0;
      return p >= warnThreshold || (showForecast && projP >= 1);
    })
  );

  let hasForecastData = $derived(rows.some((r) => typeof r.projected === 'number'));

  function fmt(v: number, r: LucianUsageMeterRow): string {
    const unit = r.unit ?? '';
    return (r.limit >= 1000 ? Math.round(v).toLocaleString('en-US') : Math.round(v * 10) / 10) + unit;
  }

  onMount(() => {
    return () => {};
  });
</script>

<div bind:this={root} class="ux u299" class:is-warn={isWarn} class:is-fc={showForecast}>
  {#if isWarn}
    <div class="u299-wn" role="status">
      <i aria-hidden="true">!</i>
      <span class="u299-wt">{warnMessage}</span>
    </div>
  {/if}

  <div class="u299-hd">
    <div>
      <b>{title}</b>
      {#if subtitle}<small>{subtitle}</small>{/if}
    </div>
    {#if hasForecastData}
      <button
        type="button"
        class="u299-fc"
        role="switch"
        aria-checked={showForecast}
        onclick={() => {
          showForecast = !showForecast;
        }}
      >
        {forecastLabel}
        <i aria-hidden="true"></i>
      </button>
    {/if}
  </div>

  <div class="u299-ls">
    {#each rows as r (r.id)}
      {@const p = r.limit > 0 ? Math.min(1, r.used / r.limit) : 0}
      {@const proj = typeof r.projected === 'number' ? r.projected : r.used}
      {@const pp = r.limit > 0 ? Math.min(1, proj / r.limit) : 0}
      {@const isOver = proj > r.limit && r.limit > 0}
      <div class="u299-rw">
        <div class="u299-tp">
          <span class="u299-nm">{r.label}</span>
          <span>
            <b>{fmt(r.used, r)}</b> / {fmt(r.limit, r)}
          </span>
        </div>
        <div
          class="u299-tr"
          role="progressbar"
          aria-label={r.label}
          aria-valuemin="0"
          aria-valuemax={r.limit}
          aria-valuenow={Math.round(r.used)}
        >
          <span
            class="u299-fl"
            class:is-hi={p >= warnThreshold && p < 1}
            class:is-max={p >= 1}
            style:width="{(p * 100).toFixed(2)}%"
          ></span>
          {#if typeof r.projected === 'number'}
            <span
              class="u299-fx"
              style:left="{(p * 100).toFixed(2)}%"
              style:width="{Math.max(0, (pp - p) * 100).toFixed(2)}%"
              style:--c={isOver ? 'var(--ux-danger)' : 'var(--ux-accent)'}
            ></span>
          {/if}
          <span class="u299-lm" aria-hidden="true"></span>
          <span class="u299-tt" style:left="{(p * 100).toFixed(2)}%">
            {fmt(r.used, r)} ({Math.round(p * 100)}%)
          </span>
        </div>
        {#if isOver && r.overMessage}
          <em class="u299-ov is-on">{r.overMessage}</em>
        {/if}
      </div>
    {/each}
  </div>

  {#if actionLabel && isWarn}
    <button type="button" class="u299-up" onclick={() => onaction?.()}>
      {actionLabel}
    </button>
  {/if}
</div>

<style>
  :global(.u299) {
    position: relative;
    width: 100%;
    max-width: 100%;
    padding: 16px 18px;
    border-radius: 20px;
    overflow: hidden;
    background: var(--ux-surface);
    box-shadow:
      0 0 0 1px var(--ux-line),
      0 20px 44px -28px var(--ux-shadow-strong);
    color: var(--ux-ink);
  }
  :global(.u299-wn) {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 11px;
    margin-bottom: 12px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--ux-warn) 16%, var(--ux-surface));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ux-warn) 42%, transparent);
    color: var(--ux-warn);
    font-size: 11.5px;
    font-weight: 760;
    animation: u299-drop 0.4s cubic-bezier(0.3, 1.3, 0.5, 1);
  }
  @keyframes u299-drop {
    from {
      opacity: 0;
      transform: translateY(-10px);
    }
  }
  :global(.u299-wn i) {
    flex: none;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--ux-warn);
    color: var(--ux-accent-ink);
    font-style: normal;
    font-size: 10px;
    font-weight: 900;
    display: grid;
    place-items: center;
  }
  :global(.u299-hd) {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-bottom: 10px;
  }
  :global(.u299-hd div) {
    margin-right: auto;
  }
  :global(.u299-hd b) {
    display: block;
    font-size: 15px;
    font-weight: 800;
    letter-spacing: -0.025em;
  }
  :global(.u299-hd small) {
    display: block;
    margin-top: 2px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--ux-ink-3);
  }
  :global(.u299-fc) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 4px 0 10px;
    border: 0;
    border-radius: 999px;
    background: var(--ux-surface-2);
    box-shadow: inset 0 0 0 1px var(--ux-line);
    color: var(--ux-ink-2);
    font: inherit;
    font-size: 11px;
    font-weight: 760;
    cursor: pointer;
  }
  :global(.u299-fc i) {
    position: relative;
    width: 28px;
    height: 18px;
    border-radius: 9px;
    background: var(--ux-surface-3);
    transition: background 0.2s;
  }
  :global(.u299-fc i::after) {
    content: '';
    position: absolute;
    left: 2px;
    top: 2px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--ux-surface);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25);
    transition: transform 0.25s cubic-bezier(0.3, 1.5, 0.5, 1);
  }
  :global(.u299-fc[aria-checked='true'] i) {
    background: var(--ux-accent);
  }
  :global(.u299-fc[aria-checked='true'] i::after) {
    transform: translateX(10px);
  }
  :global(.u299-rw) {
    position: relative;
    padding: 10px 0 10px;
  }
  :global(.u299-rw + .u299-rw) {
    border-top: 1px solid var(--ux-line);
  }
  :global(.u299-tp) {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    font-weight: 750;
  }
  :global(.u299-tp span) {
    font-size: 11.5px;
    font-weight: 650;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }
  :global(.u299-tp span b) {
    color: var(--ux-ink);
    font-weight: 850;
  }
  :global(.u299-tr) {
    position: relative;
    height: 10px;
    margin-top: 8px;
    border-radius: 5px;
    background: var(--ux-surface-3);
  }
  :global(.u299-fl) {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    border-radius: 5px;
    background: var(--ux-accent);
    transition:
      width 0.6s cubic-bezier(0.3, 1, 0.4, 1),
      background 0.4s;
  }
  :global(.u299-fl.is-hi) {
    background: var(--ux-warn);
  }
  :global(.u299-fl.is-max) {
    background: var(--ux-danger);
  }
  :global(.u299-fx) {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: 0 5px 5px 0;
    background: repeating-linear-gradient(90deg, var(--c) 0 4px, transparent 4px 7px);
    opacity: 0.6;
    transform: scaleX(0);
    transform-origin: 0 50%;
    transition: transform 0.7s cubic-bezier(0.3, 1, 0.4, 1);
  }
  :global(.u299.is-fc .u299-fx) {
    transform: none;
  }
  :global(.u299-lm) {
    position: absolute;
    right: 0;
    top: -3px;
    width: 2px;
    height: 16px;
    border-radius: 1px;
    background: var(--ux-ink-2);
  }
  :global(.u299-ov) {
    display: block;
    font-style: normal;
    font-size: 11px;
    font-weight: 760;
    color: var(--ux-danger);
    height: 0;
    overflow: hidden;
    transition:
      height 0.3s,
      margin 0.3s;
  }
  :global(.u299.is-fc .u299-ov.is-on) {
    height: 16px;
    margin-top: 6px;
  }
  :global(.u299-tt) {
    position: absolute;
    top: -22px;
    padding: 2px 7px;
    border-radius: 7px;
    background: var(--ux-ink);
    color: var(--ux-surface);
    font-size: 10px;
    font-weight: 760;
    white-space: nowrap;
    transform: translateX(-50%);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.15s;
    font-variant-numeric: tabular-nums;
  }
  :global(.u299-rw:hover .u299-tt) {
    opacity: 1;
  }
  :global(.u299-up) {
    width: 100%;
    height: 38px;
    margin-top: 10px;
    border: 0;
    border-radius: 11px;
    background: var(--ux-ink);
    color: var(--ux-surface);
    font: inherit;
    font-size: 12.5px;
    font-weight: 780;
    cursor: pointer;
  }
  :global(.u299 button:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u299-wn),
    :global(.u299-fl),
    :global(.u299-fx),
    :global(.u299-ov) {
      transition: none;
      animation: none;
    }
  }
</style>
