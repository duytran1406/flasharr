<!-- Lucian UX/UI Prompt #096 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#096 -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { prefersReducedMotion, Tween } from 'svelte/motion';

  let {
    data = [],
    labels = [],
    height: chartHeight = 84,
    sample = $bindable(null),
  }: {
    data?: number[];
    labels?: string[];
    height?: string | number;
    sample?: number | null;
  } = $props();
  const id = $props.id();
  const cursor = new Tween(
    untrack(() => data.length - 1),
    { easing: cubicOut },
  );
  const last = $derived(data.length - 1);
  const at = $derived(Math.min(last, Math.max(0, cursor.current)));
  let width = $state(340);
  let height = $state(100);
  let scrubbing = $state(false);
  const max = $derived(Math.max(...data, 0.1));
  const x = (i: number) => 6 + (last > 0 ? i / last : 1) * (width - 12);
  const y = (speed: number) => height - 9 - (speed / max) * (height - 29);
  const line = $derived(data.map((v, i) => `${i ? 'L' : 'M'}${x(i)} ${y(v)}`).join(''));
  const value = $derived(
    data[Math.floor(at)] + (data[Math.ceil(at)] - data[Math.floor(at)]) * (at % 1),
  );
  const age = $derived(last - Math.round(at));
  const label = $derived(labels[Math.round(at)] || (age ? `${age}s ago` : 'Now'));

  function select(i: number) {
    scrubbing = true;
    sample = Math.min(last, Math.max(0, Math.round(i)));
    cursor.set(sample, { duration: 0 });
  }
  function end() {
    if (!scrubbing) return;
    scrubbing = false;
    sample = null;
    cursor.set(last, { duration: prefersReducedMotion.current ? 0 : 450 });
  }
  function point(event: PointerEvent) {
    if (!event.isPrimary) return;
    const target = event.currentTarget as HTMLElement;
    if (event.pointerType !== 'mouse' && event.type === 'pointerdown')
      target.setPointerCapture(event.pointerId);
    if (event.pointerType === 'mouse' || target.hasPointerCapture(event.pointerId)) {
      select(((event.clientX - target.getBoundingClientRect().left - 6) / (width - 12)) * last);
    }
  }
  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape') return end();
    const step =
      event.key === 'ArrowLeft' || event.key === 'ArrowDown'
        ? -1
        : event.key === 'ArrowRight' || event.key === 'ArrowUp'
          ? 1
          : event.key === 'Home'
            ? -last
            : event.key === 'End'
              ? last
              : 0;
    if (step) {
      event.preventDefault();
      select((sample ?? last) + step);
    }
  }
  onDestroy(() => cursor.set(last, { duration: 0 }));
</script>

{#if data.length}
  <div class="speed-chart-container ux u096" class:scrubbing>
    <div
      class="u096-ch"
      style:height={typeof chartHeight === 'number' ? `${chartHeight}px` : chartHeight}
      role="slider"
      tabindex="0"
      aria-label="Download speed history"
      aria-valuemin={0}
      aria-valuemax={last}
      aria-valuenow={Math.round(at)}
      aria-valuetext={`${label}, ${data[Math.round(at)].toFixed(2)} MB/s`}
      bind:clientWidth={width}
      bind:clientHeight={height}
      onpointerdown={point}
      onpointermove={point}
      onpointerup={(event) => {
        if (event.pointerType !== 'mouse') end();
      }}
      onpointerleave={(event) => {
        if (event.pointerType === 'mouse') end();
      }}
      onpointercancel={end}
      onkeydown={keydown}
      onblur={end}
    >
      <svg aria-hidden="true">
        <defs>
          <linearGradient id={`${id}-area`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stop-color="var(--ux-accent)" stop-opacity=".3" />
            <stop offset="1" stop-color="var(--ux-accent)" stop-opacity="0" />
          </linearGradient>
          <clipPath id={`${id}-split`}><rect width={x(at)} {height} /></clipPath>
        </defs>
        {#each [0.5, 1] as level (level)}
          <line class="u096-ref" x1={6} x2={width - 6} y1={y(max * level)} y2={y(max * level)} />
        {/each}
        <path class="u096-base" d={line} />
        <g clip-path={`url(#${id}-split)`}>
          <path fill={`url(#${id}-area)`} d={`${line}L${x(last)} ${height}L6 ${height}Z`} />
          <path class="u096-line" d={line} />
        </g>
        <line class="u096-cur" x1={x(at)} x2={x(at)} y1="0" y2={height} />
        <circle class="u096-dot" cx={x(at)} cy={y(value)} r="5" />
      </svg>
      <span
        class="u096-tag"
        style:transform={`translateX(${Math.max(0, Math.min(width - 76, x(at) - 38))}px)`}
        >{label}</span
      >
    </div>
    <div class="chart-axis-labels" aria-hidden="true">
      <span>−{last}s</span><span>−{Math.round(last / 2)}s</span><span>Now</span>
    </div>
  </div>
{/if}

<style>
  .u096-ch {
    position: relative;
    min-height: 64px;
    touch-action: pan-y pinch-zoom;
    cursor: crosshair;
    user-select: none;
  }
  .u096-ch:focus-visible {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  svg {
    display: block;
    width: 100%;
    height: 100%;
  }
  .u096-base,
  .u096-line {
    fill: none;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .u096-base {
    stroke: var(--ux-ink-3);
    stroke-opacity: 0.35;
    stroke-width: 2.2;
  }
  .u096-line {
    stroke: var(--ux-accent);
    stroke-width: 2.6;
  }
  .u096-ref {
    stroke: var(--ux-ink-3);
    stroke-opacity: 0.35;
    stroke-dasharray: 2 4;
  }
  .u096-cur {
    stroke: var(--ux-ink-3);
    opacity: 0;
    transition: opacity 0.2s;
  }
  .u096-dot {
    fill: var(--ux-accent);
    stroke: var(--ux-surface);
    stroke-width: 2.5;
  }
  .u096-tag {
    position: absolute;
    top: 2px;
    left: 0;
    display: grid;
    place-items: center;
    height: 22px;
    width: 76px;
    border-radius: var(--cui-radius-tag);
    border: 1px solid var(--cui-line-strong);
    background: var(--cui-surface-3);
    color: var(--cui-text-primary);
    box-shadow: var(--cui-shadow-overlay);
    font: 700 var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    pointer-events: none;
    opacity: 0;
    transition: opacity 0.2s;
  }
  .scrubbing .u096-cur {
    opacity: 0.6;
  }
  .scrubbing .u096-tag {
    opacity: 1;
  }
  .chart-axis-labels {
    display: flex;
    justify-content: space-between;
    font: var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--ux-ink-3);
  }
  @media (prefers-reduced-motion: reduce) {
    .u096-cur,
    .u096-tag {
      transition: none;
    }
  }
</style>
