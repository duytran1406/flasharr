<!-- Lucian UX/UI Prompt #080 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#080 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { SourceRow } from '$lib/stores/search.reducer';

  interface Props {
    /** Real search session sources: drives the step text and the answered counter. */
    sources?: SourceRow[];
    /** Search finished: orbits collapse into the core, core turns into a check. */
    done?: boolean;
    onCancel?: () => void;
  }

  let { sources = [], done = false, onCancel }: Props = $props();

  const ORBITS = [
    { d: 210, deg: -18, period: 5.5, color: 'var(--cui-secondary)', size: 12 },
    { d: 150, deg: 24, period: 3.6, color: 'var(--cui-accent)', size: 10 },
    { d: 100, deg: -58, period: 2.2, color: 'var(--cui-gold)', size: 9 },
  ];
  const PLANETS = ORBITS.flatMap((o, i) =>
    [0, Math.PI].map((phase, k) => ({
      o,
      phase: phase + i,
      size: k ? o.size - 4 : o.size,
      dim: k > 0,
    })),
  );

  let sys: HTMLDivElement;
  let dots: HTMLElement[] = [];
  let paused = $state(false);

  const answered = $derived(sources.filter((s) => s.state !== 'searching').length);
  const total = $derived(sources.length);

  const title = $derived(
    done
      ? 'Search complete'
      : total === 0
        ? 'Connecting to indexes'
        : answered < total
          ? 'Scanning sources'
          : 'Ranking results',
  );
  const subtitle = $derived(
    done
      ? `${answered} sources · just now`
      : total === 0
        ? 'Hang on a moment'
        : `Sources ${answered} / ${total}`,
  );

  onMount(() => {
    const rm = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    let raf = 0;
    let orbitT = 0;
    let lastF = performance.now();

    function orbit(now: number) {
      if (!sys.isConnected) return;
      if (!rm && !paused) orbitT += (now - lastF) / 1000;
      lastF = now;
      PLANETS.forEach((p, i) => {
        const el = dots[i];
        if (!el) return;
        const a = p.phase + (orbitT * Math.PI * 2) / p.o.period;
        const tilt = (p.o.deg * Math.PI) / 180;
        const x = Math.cos(a) * (p.o.d / 2);
        const y = Math.sin(a) * (p.o.d / 2) * 0.38;
        const rx = x * Math.cos(tilt) - y * Math.sin(tilt);
        const ry = x * Math.sin(tilt) + y * Math.cos(tilt);
        el.style.transform = `translate(${rx.toFixed(1)}px,${ry.toFixed(1)}px)`;
        el.style.zIndex = Math.sin(a) < 0 ? '0' : '2';
      });
      raf = requestAnimationFrame(orbit);
    }
    raf = requestAnimationFrame(orbit);
    return () => cancelAnimationFrame(raf);
  });

  function cancel() {
    paused = true;
    onCancel?.();
  }
</script>

<div class="u080" class:is-done={done} class:is-paused={paused}>
  <div class="u080-sys" bind:this={sys} aria-hidden="true">
    {#each ORBITS as o (o.d)}
      <div
        class="u080-o"
        style={`width:${o.d}px;height:${o.d}px;margin:${-o.d / 2}px 0 0 ${-o.d / 2}px;transform:rotate(${o.deg}deg) scaleY(.38);--t:${o.deg}deg`}
      ></div>
    {/each}
    {#each PLANETS as p, i (i)}
      <i
        class="u080-p"
        bind:this={dots[i]}
        style={`width:${p.size}px;height:${p.size}px;margin:${-p.size / 2}px 0 0 ${-p.size / 2}px;background:${p.o.color};box-shadow:0 0 12px ${p.o.color};opacity:${p.dim ? 0.7 : 1}`}
      ></i>
    {/each}
    <span class="u080-wave"></span>
    <span class="u080-core">
      <svg viewBox="0 0 34 34"><path d="M9 17.5l5.5 5.5L25.5 12" /></svg>
    </span>
  </div>
  <div class="u080-msg" role="status" aria-live="polite">
    <div class="u080-t">
      {#key title}<b>{title}</b>{/key}
    </div>
    <p class="u080-sub">{subtitle}</p>
  </div>
  {#if sources.length > 0}
    <div class="u080-sources" aria-label="Live search source status">
      {#each sources as src (src.source)}
        <span
          class="u080-chip"
          class:searching={src.state === 'searching'}
          class:done={src.state === 'done'}
          class:failed={src.state === 'failed' || src.state === 'timed_out'}
        >
          <span class="u080-chip-dot" aria-hidden="true"></span>
          <span>{src.label}</span>
          {#if src.state === 'done'}
            <strong class="u080-chip-count">{src.count ?? 0}</strong>
          {/if}
        </span>
      {/each}
    </div>
  {/if}
  {#if onCancel}
    <button class="u080-b" type="button" onclick={cancel}>Cancel</button>
  {/if}
</div>

<style>
  /* --ux-* mapped onto Flasharr tokens (dark only) */
  .u080 {
    --ux-surface: var(--cui-surface-1);
    --ux-surface-2: var(--cui-surface-2);
    --ux-page: var(--cui-surface-0);
    --ux-ink: var(--cui-text-primary);
    --ux-ink-3: var(--cui-text-tertiary);
    --ux-line: var(--cui-glass-border);
    --ux-accent: var(--cui-primary);
    --ux-mint: var(--cui-secondary);
    --ux-shadow-strong: color-mix(in srgb, var(--cui-surface-0) 82%, transparent);
    --ux-ease: var(--cui-ease-standard);
    --ux-ease-out: cubic-bezier(0.25, 1, 0.5, 1);
    box-sizing: border-box;
    font-family: inherit;
    color: var(--ux-ink);
    -webkit-font-smoothing: antialiased;
    letter-spacing: -0.01em;
    position: relative;
    width: 420px;
    max-width: 100%;
    min-height: 390px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 26px 24px 22px;
    border-radius: var(--cui-radius-md);
    background:
      radial-gradient(
        80% 60% at 50% 35%,
        color-mix(in srgb, var(--ux-accent) 14%, transparent),
        transparent 70%
      ),
      var(--ux-surface);
    box-shadow:
      0 0 0 1px var(--ux-line),
      0 30px 60px -36px var(--ux-shadow-strong);
    overflow: hidden;
  }

  .u080 :global(*) {
    box-sizing: border-box;
  }

  .u080-sys {
    position: relative;
    width: 230px;
    height: 200px;
    flex: none;
  }

  .u080-o {
    position: absolute;
    left: 50%;
    top: 50%;
    transform-origin: center;
    border-radius: 50%;
    border: 1.5px solid color-mix(in srgb, var(--ux-ink) 14%, transparent);
    transition:
      transform 0.7s var(--ux-ease),
      opacity 0.5s;
  }

  .u080-p {
    position: absolute;
    left: 50%;
    top: 50%;
    border-radius: 50%;
    transition: opacity 0.4s;
  }

  .u080.is-done .u080-p {
    opacity: 0 !important;
  }

  .u080-core {
    position: absolute;
    z-index: 1;
    left: 50%;
    top: 50%;
    width: 56px;
    height: 56px;
    margin: -28px 0 0 -28px;
    border-radius: 50%;
    background: radial-gradient(
      circle at 38% 32%,
      var(--cui-text-primary),
      var(--ux-accent) 40%,
      color-mix(in srgb, var(--ux-accent) 45%, var(--cui-surface-0))
    );
    box-shadow: 0 0 30px color-mix(in srgb, var(--ux-accent) 60%, transparent);
    animation: u080-breath 2.2s ease-in-out infinite;
    display: grid;
    place-items: center;
    transition:
      background 0.5s,
      width 0.6s var(--ux-ease-out),
      height 0.6s var(--ux-ease-out),
      margin 0.6s var(--ux-ease-out);
  }

  @keyframes u080-breath {
    50% {
      transform: scale(1.08);
      box-shadow: 0 0 44px color-mix(in srgb, var(--ux-accent) 70%, transparent);
    }
  }

  .u080-core svg {
    width: 34px;
    height: 34px;
    fill: none;
    stroke: var(--cui-surface-0);
    stroke-width: 3.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u080-core path {
    stroke-dasharray: 30;
    stroke-dashoffset: 30;
    transition: stroke-dashoffset 0.5s var(--ux-ease) 0.35s;
  }

  .u080-wave {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 84px;
    height: 84px;
    margin: -42px 0 0 -42px;
    border-radius: 50%;
    border: 2px solid var(--ux-mint);
    opacity: 0;
  }

  .u080.is-done .u080-o {
    transform: rotate(var(--t)) scaleY(0.38) scale(0) !important;
    opacity: 0;
  }

  .u080.is-done .u080-core {
    width: 84px;
    height: 84px;
    margin: -42px 0 0 -42px;
    background: var(--ux-mint);
    box-shadow: 0 0 0 0 transparent;
    animation: none;
  }

  .u080.is-done .u080-core path {
    stroke-dashoffset: 0;
  }

  .u080.is-done .u080-wave {
    animation: u080-wave 1.1s var(--ux-ease) 0.3s 2;
  }

  @keyframes u080-wave {
    from {
      transform: scale(1);
      opacity: 0.7;
    }
    to {
      transform: scale(2.4);
      opacity: 0;
    }
  }

  .u080.is-paused .u080-core {
    animation-play-state: paused;
  }

  .u080-msg {
    width: 100%;
    text-align: center;
  }

  .u080-t {
    position: relative;
    height: 26px;
    width: 100%;
    margin-top: 14px;
    text-align: center;
  }

  .u080-t :global(b) {
    position: absolute;
    left: 0;
    right: 0;
    font-size: 18px;
    font-weight: 850;
    letter-spacing: -0.04em;
    animation: u080-title-in 0.45s var(--ux-ease-out);
  }

  @keyframes u080-title-in {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .u080-sub {
    margin: 4px 0 0;
    font-size: 13px;
    font-weight: 650;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }

  .u080-sources {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
    width: 100%;
    margin-top: 4px;
  }

  .u080-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u080-chip-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .u080-chip.searching {
    border-color: color-mix(in srgb, var(--cui-primary) 36%, var(--cui-glass-border));
    color: var(--cui-text-primary);
  }

  .u080-chip.searching .u080-chip-dot {
    background: var(--cui-primary);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 70%, transparent);
    animation: u080-dot-pulse 1.1s ease-in-out infinite;
  }

  .u080-chip.done {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .u080-chip.done .u080-chip-dot {
    background: var(--cui-secondary);
  }

  .u080-chip.failed {
    border-color: color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .u080-chip.failed .u080-chip-dot {
    background: var(--cui-danger);
  }

  .u080-chip-count {
    font-weight: 800;
    opacity: 0.9;
  }

  @keyframes u080-dot-pulse {
    50% {
      opacity: 0.35;
    }
  }

  .u080-b {
    margin-top: auto;
    height: 44px;
    padding: 0 20px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--ux-surface-2);
    color: var(--ux-ink);
    font-family: var(--cui-font-mono);
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      transform 0.3s var(--ux-ease-out),
      background-color 0.3s,
      border-color 0.3s,
      color 0.3s;
  }

  .u080-b:hover {
    border-color: var(--ux-accent);
    color: var(--ux-accent);
  }

  .u080-b:active {
    transform: scale(0.95);
  }

  .u080-b:focus-visible {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }

  .u080.is-done .u080-b {
    background: var(--ux-ink);
    color: var(--ux-page);
  }

  @media (prefers-reduced-motion: reduce) {
    .u080-core {
      animation: none;
    }

    .u080.is-done .u080-wave {
      animation: none;
    }

    .u080-chip.searching .u080-chip-dot {
      animation: none;
    }
  }
</style>
