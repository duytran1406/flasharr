<!-- Lucian UX/UI Prompt #007 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#007 -->
<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    title?: string;
    subtitle?: string;
    audioUrl?: string | null;
    duration?: number;
    compact?: boolean;
    disabled?: boolean;
    onplay?: () => void;
    onpause?: () => void;
  }

  let {
    title = '',
    subtitle = '',
    audioUrl = null,
    duration = 12,
    compact = false,
    disabled = false,
    onplay,
    onpause,
  }: Props = $props();

  const uid = $props.id();
  const gradId = `u007-g-${uid}`;
  const PLAY_PTS = [
    [
      [13, 8],
      [22.5, 13.6],
      [22.5, 26.4],
      [13, 32],
    ],
    [
      [22.5, 13.6],
      [32, 20],
      [32, 20],
      [22.5, 26.4],
    ],
  ];
  const PAUSE_PTS = [
    [
      [11, 9],
      [17, 9],
      [17, 31],
      [11, 31],
    ],
    [
      [23, 9],
      [29, 9],
      [29, 31],
      [23, 31],
    ],
  ];

  let root: HTMLDivElement | undefined = $state();
  let polyL: SVGPolygonElement | undefined = $state();
  let polyR: SVGPolygonElement | undefined = $state();
  let waveEl: HTMLDivElement | undefined = $state();
  let playing = $state(false);
  let pos = $state(0);
  let total = $derived(duration > 0 ? duration : 12);
  let rm = $state(false);
  let shape = 0;
  let morphRaf = 0;
  let tickRaf = 0;
  let lastTs = 0;
  let audio: HTMLAudioElement | null = null;

  const N = 32;
  const barHeights = Array.from({ length: N }, (_, i) =>
    Math.min(100, Math.round(28 + Math.abs(Math.sin(i * 0.9) * 46 + Math.sin(i * 0.37) * 24)))
  );

  function fmt(s: number): string {
    const sec = Math.max(0, Math.floor(s));
    return `${Math.floor(sec / 60)}:${String(sec % 60).padStart(2, '0')}`;
  }

  function drawPolys(t: number) {
    [polyL, polyR].forEach((poly, k) => {
      if (!poly) return;
      poly.setAttribute(
        'points',
        PLAY_PTS[k]
          .map((p, j) => {
            const q = PAUSE_PTS[k][j];
            return `${(p[0] + (q[0] - p[0]) * t).toFixed(2)},${(p[1] + (q[1] - p[1]) * t).toFixed(2)}`;
          })
          .join(' ')
      );
    });
  }

  function morph(to: number) {
    cancelAnimationFrame(morphRaf);
    const from = shape;
    const t0 = performance.now();
    const D = rm ? 1 : 420;
    const step = (now: number) => {
      const x = Math.min(1, (now - t0) / D);
      const e = 1 + 2.2 * Math.pow(x - 1, 3) + 1.2 * Math.pow(x - 1, 2);
      shape = from + (to - from) * e;
      drawPolys(shape);
      if (x < 1) morphRaf = requestAnimationFrame(step);
    };
    morphRaf = requestAnimationFrame(step);
  }

  function tickSim(now: number) {
    if (!playing || audio) return;
    pos += (now - (lastTs || now)) / 1000;
    lastTs = now;
    if (pos >= total) {
      pos = 0;
      setPlay(false);
      return;
    }
    tickRaf = requestAnimationFrame(tickSim);
  }

  function cleanupAudio() {
    if (audio) {
      audio.pause();
      audio.src = '';
      audio = null;
    }
  }

  function setPlay(next: boolean) {
    playing = next;
    morph(next ? 1 : 0);
    cancelAnimationFrame(tickRaf);

    if (next) {
      onplay?.();
      if (audioUrl) {
        if (!audio || audio.src !== new URL(audioUrl, window.location.href).href) {
          cleanupAudio();
          audio = new Audio(audioUrl);
          audio.addEventListener('timeupdate', () => {
            if (audio) pos = audio.currentTime;
          });
          audio.addEventListener('loadedmetadata', () => {
            if (audio && isFinite(audio.duration) && audio.duration > 0) {
              duration = audio.duration;
            }
          });
          audio.addEventListener('ended', () => {
            pos = 0;
            setPlay(false);
          });
          audio.addEventListener('error', () => {
            cleanupAudio();
            setPlay(false);
          });
        }
        audio.currentTime = pos;
        audio.play().catch(() => {
          setPlay(false);
        });
      } else {
        lastTs = 0;
        tickRaf = requestAnimationFrame(tickSim);
      }
    } else {
      onpause?.();
      if (audio) audio.pause();
    }
  }

  function togglePlay() {
    if (disabled) return;
    setPlay(!playing);
  }

  function seekAt(clientX: number) {
    if (!waveEl) return;
    const r = waveEl.getBoundingClientRect();
    const p = Math.max(0, Math.min(1, (clientX - r.left) / Math.max(1, r.width)));
    pos = p * total;
    if (audio) audio.currentTime = pos;
  }

  function onWaveKey(e: KeyboardEvent) {
    let d: number | null = null;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') d = 2;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') d = -2;
    else if (e.key === 'Home') d = -total;
    else if (e.key === 'End') d = total;
    if (d === null) return;
    e.preventDefault();
    pos = Math.max(0, Math.min(total, pos + d));
    if (audio) audio.currentTime = pos;
  }

  onMount(() => {
    drawPolys(0);
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    rm = mq.matches;
    const onChange = (e: MediaQueryListEvent) => {
      rm = e.matches;
    };
    mq.addEventListener('change', onChange);
    return () => {
      mq.removeEventListener('change', onChange);
      cancelAnimationFrame(morphRaf);
      cancelAnimationFrame(tickRaf);
      cleanupAudio();
    };
  });
</script>

<div
  bind:this={root}
  class="ux u007"
  class:is-play={playing}
  class:is-compact={compact}
  style:--p={(total > 0 ? pos / total : 0).toFixed(4)}
>
  {#if !compact && (title || subtitle)}
    <div class="u007-info">
      {#if title}<b>{title}</b>{/if}
      {#if subtitle}<span>{subtitle}</span>{/if}
    </div>
  {/if}

  <div class="u007-disc">
    <svg class="u007-ring" viewBox="0 0 160 160" aria-hidden="true">
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stop-color="var(--ux-accent)" />
          <stop offset="1" stop-color="var(--ux-accent-2)" />
        </linearGradient>
      </defs>
      <circle class="u007-track" cx="80" cy="80" r="72" />
      <circle
        class="u007-arc"
        cx="80"
        cy="80"
        r="72"
        style:stroke="url(#{gradId})"
      />
    </svg>
    <span class="u007-pulse" aria-hidden="true"></span>
    <button
      class="u007-btn"
      type="button"
      {disabled}
      aria-label={playing ? 'Pause' : 'Play'}
      aria-pressed={playing}
      onclick={togglePlay}
    >
      <svg viewBox="0 0 40 40" aria-hidden="true">
        <polygon bind:this={polyL} class="u007-l" />
        <polygon bind:this={polyR} class="u007-r" />
      </svg>
    </button>
  </div>

  {#if !compact}
    <div
      bind:this={waveEl}
      class="u007-wave"
      role="slider"
      tabindex="0"
      aria-label="Playback position"
      aria-valuemin="0"
      aria-valuemax={Math.round(total)}
      aria-valuenow={Math.floor(pos)}
      aria-valuetext={fmt(pos)}
      onpointerdown={(e) => {
        waveEl?.setPointerCapture(e.pointerId);
        seekAt(e.clientX);
      }}
      onpointermove={(e) => {
        if (waveEl?.hasPointerCapture(e.pointerId)) seekAt(e.clientX);
      }}
      onkeydown={onWaveKey}
    >
      {#each barHeights as h, i (i)}
        {@const on = i < Math.round((total > 0 ? pos / total : 0) * N)}
        <i class:on style:--h={h} style:--d={(i % 7) / 7}></i>
      {/each}
    </div>
    <div class="u007-time">
      <b class="u007-now">{fmt(pos)}</b>
      <span>{fmt(total)}</span>
    </div>
  {/if}
</div>

<style>
  :global(.u007) {
    --grad1: var(--ux-accent);
    --grad2: var(--ux-accent-2);
    position: relative;
    width: 100%;
    max-width: 300px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }
  :global(.u007.is-compact) {
    width: 44px;
    max-width: 44px;
    height: 44px;
  }
  :global(.u007-info) {
    text-align: center;
    margin-bottom: 10px;
  }
  :global(.u007-info b) {
    display: block;
    font-size: 14.5px;
    font-weight: 740;
    letter-spacing: -0.025em;
  }
  :global(.u007-info span) {
    display: block;
    margin-top: 2px;
    font-size: 12px;
    color: var(--ux-ink-3);
  }
  :global(.u007-disc) {
    position: relative;
    width: 84px;
    height: 84px;
    margin: 6px 0 10px;
    display: grid;
    place-items: center;
  }
  :global(.u007.is-compact .u007-disc) {
    width: 44px;
    height: 44px;
    margin: 0;
  }
  :global(.u007-ring) {
    position: absolute;
    inset: 0;
    transform: rotate(-90deg);
  }
  :global(.u007-ring circle) {
    fill: none;
    stroke-width: 5;
    stroke-linecap: round;
  }
  :global(.u007-ring .u007-track) {
    stroke: var(--ux-line-2);
  }
  :global(.u007-ring .u007-arc) {
    stroke-dasharray: 452.4;
    stroke-dashoffset: calc(452.4 * (1 - var(--p, 0)));
  }
  :global(.u007-btn) {
    position: relative;
    width: 60px;
    height: 60px;
    border: 0;
    padding: 0;
    border-radius: 50%;
    color: var(--ux-accent-ink);
    background: linear-gradient(145deg, var(--grad1), var(--grad2));
    box-shadow:
      inset 0 1.5px 0 rgba(255, 255, 255, 0.35),
      0 14px 28px -14px color-mix(in srgb, var(--grad1) 80%, transparent);
    transition:
      transform 0.5s var(--ux-spring),
      box-shadow 0.5s var(--ux-ease);
  }
  :global(.u007.is-compact .u007-btn) {
    width: 34px;
    height: 34px;
  }
  :global(.u007-btn:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }
  :global(.u007-btn:hover:not(:disabled)) {
    transform: scale(1.05);
  }
  :global(.u007-btn:active:not(:disabled)) {
    transform: scale(0.92);
  }
  :global(.u007-btn:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 4px;
  }
  :global(.u007-btn svg) {
    width: 26px;
    height: 26px;
    display: block;
    margin: auto;
  }
  :global(.u007.is-compact .u007-btn svg) {
    width: 18px;
    height: 18px;
  }
  :global(.u007-btn polygon) {
    fill: currentColor;
    stroke: currentColor;
    stroke-width: 2.4;
    stroke-linejoin: round;
  }
  :global(.u007-pulse) {
    position: absolute;
    inset: 4px;
    border-radius: 50%;
    background: linear-gradient(145deg, var(--grad1), var(--grad2));
    opacity: 0;
    z-index: -1;
  }
  :global(.u007.is-play .u007-pulse) {
    animation: u007-pulse 2.4s var(--ux-ease) infinite;
  }
  @keyframes u007-pulse {
    0% {
      opacity: 0.42;
      transform: scale(0.9);
    }
    100% {
      opacity: 0;
      transform: scale(1.45);
    }
  }
  :global(.u007-wave) {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 30px;
    width: 100%;
    cursor: pointer;
    touch-action: none;
    border-radius: 8px;
  }
  :global(.u007-wave:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 4px;
  }
  :global(.u007-wave i) {
    flex: 1;
    height: calc(var(--h) * 1%);
    min-height: 4px;
    border-radius: 3px;
    background: var(--ux-line-2);
    transform-origin: 50% 50%;
    transition: background-color 0.25s var(--ux-ease);
  }
  :global(.u007-wave i.on) {
    background: linear-gradient(180deg, var(--grad1), var(--grad2));
  }
  :global(.u007.is-play .u007-wave i.on:nth-last-child(-n + 32)) {
    animation: u007-eq 0.9s ease-in-out infinite alternate;
    animation-delay: calc(var(--d) * -1s);
  }
  @keyframes u007-eq {
    from {
      transform: scaleY(0.82);
    }
    to {
      transform: scaleY(1.06);
    }
  }
  :global(.u007-time) {
    display: flex;
    justify-content: space-between;
    width: 100%;
    margin-top: 6px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--ux-ink-3);
    font-variant-numeric: tabular-nums;
  }
  :global(.u007-time b) {
    color: var(--ux-ink-2);
    font-weight: 650;
  }
</style>
