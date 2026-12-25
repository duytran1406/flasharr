<!-- Lucian UX/UI Prompt #087 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#087 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { MacroStageDef } from '../dubbingManagementHelpers';

  interface Props {
    stages: ReadonlyArray<MacroStageDef>;
    activeIndex: number;
    progressPct: number;
    elapsedLabel?: string;
    creditsLabel?: string;
    failedStepLabel?: string | null;
    isDone?: boolean;
    isMoving?: boolean;
    mode?: 'run' | 'done' | 'warn' | 'fail';
    headline?: string;
  }

  let {
    stages,
    activeIndex,
    progressPct,
    elapsedLabel = '—',
    creditsLabel = '—',
    failedStepLabel = null,
    isDone = false,
    isMoving = false,
    mode,
    headline = '',
  }: Props = $props();

  const resolvedMode = $derived<'run' | 'done' | 'warn' | 'fail'>(
    mode ?? (isDone ? 'done' : failedStepLabel ? 'fail' : isMoving ? 'run' : 'warn'),
  );

  let lineEl = $state<HTMLSpanElement | null>(null);
  let lineWidth = $state(0);

  const clampedPct = $derived(Math.max(0, Math.min(100, Math.round(progressPct))));
  const frac = $derived(Math.max(0, Math.min(1, clampedPct / 100)));
  const truckX = $derived(lineWidth > 0 ? Math.round(8 + lineWidth * frac) : 8);
  const valueText = $derived.by(() => {
    if (failedStepLabel) return `Stopped at ${failedStepLabel} (${clampedPct}%)`;
    const active = stages[Math.min(Math.max(0, activeIndex), stages.length - 1)];
    return active ? `${active.label} (${clampedPct}%)` : `${clampedPct}%`;
  });

  onMount(() => {
    if (typeof window === 'undefined' || !lineEl) return;
    const measure = () => {
      lineWidth = lineEl?.offsetWidth ?? 0;
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(lineEl);
    return () => {
      ro.disconnect();
    };
  });
</script>

<section
  class="ux u087 u087-strip"
  class:is-done={resolvedMode === 'done' || isDone}
  class:is-moving={isMoving && resolvedMode !== 'done' && !failedStepLabel}
  class:is-stopped={resolvedMode === 'fail' || Boolean(failedStepLabel)}
  class:is-err={resolvedMode === 'fail'}
  class:is-warn={resolvedMode === 'warn'}
  aria-label="Macro pipeline progress"
>
  <div class="u087-top">
    <div class="u087-h">
      <small>
        {#if failedStepLabel}
          Stopped at <span class="u087-stop-pill">{failedStepLabel}</span>
        {:else if isDone}
          Pipeline complete
        {:else}
          {headline || stages[activeIndex]?.label || 'Processing'}
        {/if}
      </small>
      <b aria-live="polite"><em>{clampedPct}%</em> complete</b>
    </div>

    <div class="u087-metrics">
      <span class="u087-metric">
        <span class="u087-mk">Elapsed</span>
        <span class="u087-mv">{elapsedLabel}</span>
      </span>
      <span class="u087-metric">
        <span class="u087-mk">Credits</span>
        <span class="u087-mv">{creditsLabel}</span>
      </span>
    </div>
  </div>

  <div
    class="u087-trk"
    role="progressbar"
    aria-label="Dubbing pipeline progress"
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={clampedPct}
    aria-valuetext={valueText}
  >
    <span class="u087-line" bind:this={lineEl} aria-hidden="true">
      <i style:--p={frac.toFixed(3)}></i>
    </span>
    <span class="u087-dots" aria-hidden="true">
      {#each stages as stage, i (stage.id)}
        <span
          class:on={isDone || i < activeIndex || (i === activeIndex && resolvedMode !== 'fail' && resolvedMode !== 'warn')}
          class:err={resolvedMode === 'fail' && i === activeIndex}
          class:warn={resolvedMode === 'warn' && i === activeIndex}
        ></span>
      {/each}
    </span>
    <span class="u087-truck" style:--x="{truckX}px" aria-hidden="true">
      <svg viewBox="0 0 44 34">
        <rect x="2" y="6" width="24" height="18" rx="3" fill="var(--ux-accent)" />
        <path d="M26 11h8l6 7v6H26z" fill="var(--ux-mint)" />
        <path d="M29 13.5h4l3.5 4H29z" fill="var(--ux-surface)" />
        <circle cx="10" cy="26" r="4" fill="var(--ux-page)" stroke="var(--ux-ink)" stroke-width="2" />
        <circle cx="33" cy="26" r="4" fill="var(--ux-page)" stroke="var(--ux-ink)" stroke-width="2" />
        <rect x="6" y="10" width="10" height="3" rx="1.5" fill="var(--ux-surface)" opacity=".8" />
      </svg>
      <span class="u087-flag">
        <svg viewBox="0 0 14 14"><path d="M3 7.4l2.6 2.6L11 4.6" /></svg>
      </span>
    </span>
  </div>

  <div class="u087-labs" aria-hidden="true">
    {#each stages as stage, i (stage.id)}
      <span
        class:on={i === activeIndex || isDone}
        class:err={Boolean(failedStepLabel) && i === activeIndex}
      >
        {stage.label}
      </span>
    {/each}
  </div>
</section>

<style>
  :global(.u087) {
    position: relative;
    width: 100%;
    max-width: 100%;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 16px 12px;
    border-bottom: 1px solid var(--ux-line);
    background: var(--ux-surface-1, var(--ux-surface));
    overflow: hidden;
  }
  :global(.u087-top) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  :global(.u087-h) {
    display: flex;
    align-items: baseline;
    gap: 10px;
    flex-wrap: wrap;
    min-width: 0;
  }
  :global(.u087-h small) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 700;
    color: var(--ux-ink-2);
  }
  :global(.u087-h b) {
    font-size: 14px;
    font-weight: 750;
    letter-spacing: -0.02em;
    color: var(--ux-ink);
  }
  :global(.u087-h em) {
    font-style: normal;
    font-variant-numeric: tabular-nums;
    color: var(--ux-accent);
  }
  :global(.u087.is-done .u087-h em) {
    color: var(--ux-mint);
  }
  :global(.u087.is-stopped .u087-h em) {
    color: var(--ux-danger);
  }
  :global(.u087-stop-pill) {
    display: inline-flex;
    align-items: center;
    height: 19px;
    padding: 0 7px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--ux-danger) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--ux-danger) 42%, transparent);
    color: var(--ux-danger);
    font-size: 10.5px;
    font-weight: 700;
  }
  :global(.u087-metrics) {
    display: inline-flex;
    align-items: center;
    gap: 14px;
    flex-shrink: 0;
  }
  :global(.u087-metric) {
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
  }
  :global(.u087-mk) {
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--ux-ink-3);
  }
  :global(.u087-mv) {
    font-family: var(--cui-font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 12px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--ux-ink);
  }
  :global(.u087-trk) {
    position: relative;
    height: 50px;
    margin: 2px 6px 0;
  }
  :global(.u087-line) {
    position: absolute;
    left: 8px;
    right: 8px;
    top: 34px;
    height: 4px;
    border-radius: 2px;
    background: var(--ux-surface-3);
    overflow: hidden;
  }
  :global(.u087-line i) {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--ux-accent), var(--ux-mint));
    transform-origin: 0 50%;
    transform: scaleX(var(--p, 0));
    transition: transform 0.8s cubic-bezier(0.5, 0, 0.2, 1);
  }
  :global(.u087.is-stopped .u087-line i),
  :global(.u087.is-err .u087-line i) {
    background: linear-gradient(90deg, var(--ux-accent), var(--ux-warn) 70%, var(--ux-danger));
  }
  :global(.u087.is-warn .u087-line i) {
    background: linear-gradient(90deg, var(--ux-accent), var(--ux-warn));
  }
  :global(.u087-dots) {
    position: absolute;
    left: 0;
    right: 0;
    top: 28px;
    display: flex;
    justify-content: space-between;
  }
  :global(.u087-dots span) {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--ux-surface);
    box-shadow: inset 0 0 0 3px var(--ux-surface-3);
    transition: box-shadow 0.4s 0.2s;
  }
  :global(.u087-dots span.on) {
    box-shadow: inset 0 0 0 5px var(--ux-mint);
  }
  :global(.u087-dots span.err) {
    box-shadow: inset 0 0 0 5px var(--ux-danger);
  }
  :global(.u087-dots span.warn) {
    box-shadow: inset 0 0 0 5px var(--ux-warn);
  }
  :global(.u087-truck) {
    position: absolute;
    left: 0;
    top: -4px;
    width: 40px;
    height: 30px;
    margin-left: -20px;
    transform: translateX(var(--x, 8px));
    transition: transform 0.8s cubic-bezier(0.5, 0, 0.2, 1);
  }
  :global(.u087-truck svg) {
    width: 40px;
    height: 30px;
  }
  :global(.u087.is-moving .u087-truck svg) {
    animation: u087-bump 0.28s ease-in-out infinite;
  }
  @keyframes u087-bump {
    50% {
      transform: translateY(-2px) rotate(-1deg);
    }
  }
  :global(.u087-flag) {
    position: absolute;
    left: 10px;
    top: -2px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--ux-mint);
    color: var(--ux-accent-ink);
    transform: scale(0);
    transition: transform 0.5s var(--ux-spring) 0.15s;
  }
  :global(.u087-flag svg) {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u087.is-done .u087-flag) {
    transform: none;
  }
  :global(.u087.is-done .u087-truck > svg) {
    opacity: 0.28;
    transition: opacity 0.4s;
  }
  :global(.u087-labs) {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 6px;
    font-size: 10.5px;
    font-weight: 650;
    color: var(--ux-ink-3);
  }
  :global(.u087-labs span) {
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: color 0.3s;
  }
  :global(.u087-labs span:first-child) {
    text-align: left;
  }
  :global(.u087-labs span:last-child) {
    text-align: right;
  }
  :global(.u087-labs span.on) {
    color: var(--ux-ink);
  }
  :global(.u087-labs span.err) {
    color: var(--ux-danger);
  }
  @media (max-width: 680px) {
    :global(.u087-labs) {
      font-size: 9.5px;
    }
    :global(.u087-labs span) {
      white-space: normal;
      line-height: 1.2;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u087-line i),
    :global(.u087-truck),
    :global(.u087-flag),
    :global(.u087-truck svg) {
      animation: none !important;
      transition: none !important;
    }
  }
</style>
