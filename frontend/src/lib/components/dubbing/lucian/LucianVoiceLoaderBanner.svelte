<!-- Lucian UX/UI Prompt #084 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#084 -->
<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Badge, type BadgeTone } from '@media-set/core-ui';

  interface Props {
    mode: 'listen' | 'think' | 'idle';
    statusLabel: string;
    statusTone?: BadgeTone;
    message?: string | null;
    hybridFallbackBadge?: string | null;
    heartbeatLabel?: string | null;
    isLive?: boolean;
  }

  let {
    mode,
    statusLabel,
    statusTone = 'info',
    message = null,
    hybridFallbackBadge = null,
    heartbeatLabel = null,
    isLive = false,
  }: Props = $props();

  let dotsEl = $state<HTMLDivElement | null>(null);
  let rafId = 0;

  $effect(() => {
    const activeMode = mode;
    if (typeof window === 'undefined' || !dotsEl) return;
    const dotNodes = Array.from(dotsEl.querySelectorAll<HTMLElement>('i'));
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }

    if (activeMode !== 'listen' || reduced) {
      for (const dot of dotNodes) {
        dot.style.setProperty('--h', activeMode === 'listen' ? '0.45' : '0');
      }
      return;
    }

    const t0 = performance.now();
    const tick = (now: number) => {
      const t = (now - t0) / 1000;
      dotNodes.forEach((d, i) => {
        const raw = Math.abs(
          Math.sin(t * 7 + i * 1.3) * 0.6 +
            Math.sin(t * 13 + i * 2.1) * 0.3 +
            Math.sin(t * 3.1) * 0.2,
        );
        const v = Math.min(1, raw * (0.7 + 0.3 * Math.sin(t * 2 + i)));
        d.style.setProperty('--h', v.toFixed(3));
      });
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);

    return () => {
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
    };
  });

  onDestroy(() => {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
  });
</script>

<div class="ux u084 u084-banner" data-s={mode} role="status" aria-live="polite">
  <div class="u084-banner-left">
    <div class="u084-dots" bind:this={dotsEl} aria-hidden="true">
      <i style="--i:0"></i>
      <i style="--i:1"></i>
      <i style="--i:2"></i>
      <i style="--i:3"></i>
      <i style="--i:4"></i>
    </div>
    <div class="u084-copy">
      <span class="u084-lab">
        {#if mode === 'listen'}
          Audio Engine Active
        {:else if mode === 'think'}
          LLM / Pipeline Active
        {:else}
          Engine Idle
        {/if}
      </span>
      <span class="u084-msg">{message || statusLabel}</span>
    </div>
  </div>

  <div class="u084-badges">
    <Badge tone={statusTone} size="xs" mono>{statusLabel}</Badge>
    {#if hybridFallbackBadge}
      <span class="u084-hybrid" title={hybridFallbackBadge}>{hybridFallbackBadge}</span>
    {/if}
    <span class="u084-hb" aria-live="polite">
      <span class="u084-hb-dot" class:is-live={isLive} aria-hidden="true"></span>
      <span class="u084-hb-text">{heartbeatLabel || (isLive ? 'SSE live' : 'Synced')}</span>
    </span>
  </div>
</div>

<style>
  :global(.u084) {
    position: relative;
    width: 100%;
    max-width: 100%;
    height: auto;
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    justify-content: flex-start;
    gap: 10px;
    padding: 14px 16px;
    border: 1px solid var(--ux-line-2);
    background: var(--ux-surface-2);
    text-align: left;
    overflow: hidden;
  }
  :global(.u084-banner-left) {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-width: 0;
    flex: none;
  }
  :global(.u084-dots) {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 34px;
    width: 52px;
    margin: 0;
  }
  :global(.u084-dots i) {
    width: 6px;
    height: 30px;
    border-radius: 999px;
    background: linear-gradient(180deg, var(--c1), var(--c2));
    transform-origin: center;
    transform: scaleY(calc(0.28 + var(--h, 0) * 0.72));
    will-change: transform;
    display: block;
  }
  :global(.u084-dots i:nth-child(1)) {
    --c1: #22c3a6;
    --c2: #0ea5e9;
  }
  :global(.u084-dots i:nth-child(2)) {
    --c1: #3d8bff;
    --c2: #7b61ff;
  }
  :global(.u084-dots i:nth-child(3)) {
    --c1: #06b6d4;
    --c2: #22c3a6;
  }
  :global(.u084-dots i:nth-child(4)) {
    --c1: #3d8bff;
    --c2: #06b6d4;
  }
  :global(.u084-dots i:nth-child(5)) {
    --c1: #22c3a6;
    --c2: #0ea5e9;
  }
  :global(.u084[data-s='idle'] .u084-dots i) {
    animation: u084-breath 2.4s ease-in-out infinite;
    animation-delay: calc(var(--i) * 0.12s);
    opacity: 0.6;
  }
  @keyframes u084-breath {
    0%,
    100% {
      transform: scaleY(0.28);
    }
    50% {
      transform: scaleY(0.42);
      opacity: 0.85;
    }
  }
  :global(.u084[data-s='think'] .u084-dots i) {
    transform: scaleY(0.32);
    animation: u084-wave 1s cubic-bezier(0.45, 0, 0.55, 1) infinite;
    animation-delay: calc(var(--i) * 0.1s);
  }
  @keyframes u084-wave {
    0%,
    60%,
    100% {
      transform: translateY(0) scaleY(0.32);
    }
    30% {
      transform: translateY(-7px) scaleY(0.32);
    }
  }
  :global(.u084-copy) {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  :global(.u084-lab) {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ux-ink-3);
  }
  :global(.u084[data-s='listen'] .u084-lab) {
    color: var(--ux-mint);
  }
  :global(.u084[data-s='think'] .u084-lab) {
    color: var(--ux-accent-2, var(--ux-accent));
  }
  :global(.u084-msg) {
    font-size: 13px;
    line-height: 1.4;
    min-height: 2.8em;
    font-weight: 560;
    color: var(--ux-ink);
    overflow-wrap: break-word;
    word-break: normal;
  }
  :global(.u084-badges) {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding-top: 9px;
    border-top: 1px solid var(--ux-line);
  }
  :global(.u084-hybrid) {
    display: inline-flex;
    align-items: center;
    height: 19px;
    padding: 0 7px;
    border: 1px solid color-mix(in srgb, var(--ux-accent) 40%, transparent);
    background: var(--ux-accent-soft);
    color: var(--ux-accent);
    font-size: 10.5px;
    font-weight: 650;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.u084-hb) {
    margin-left: auto;
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-family: var(--cui-font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
    font-size: 11px;
    color: var(--ux-ink-3);
  }
  :global(.u084-hb-dot) {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ux-ink-3);
  }
  :global(.u084-hb-dot.is-live) {
    background: var(--ux-mint);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--ux-mint) 22%, transparent);
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u084-dots i) {
      animation: none !important;
      transition: none !important;
    }
  }
</style>
