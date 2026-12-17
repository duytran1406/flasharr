<!-- Lucian UX/UI Prompt #098 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#098 -->
<script lang="ts">
  interface Props {
    speed: number;
    unit?: string;
  }

  let { speed, unit = 'MB/s' }: Props = $props();

  const DIGITS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] as const;
  const formatted = $derived(Number.isFinite(speed) ? Math.max(0, speed).toFixed(1) : '0.0');
  const chars = $derived(formatted.split(''));
  const isLive = $derived(speed > 0);
</script>

<div class="hero-speed u098" class:paused={!isLive}>
  <div class="hero-speed__core">
    <div class="hero-speed__halo" aria-hidden="true"></div>
    <div class="hero-speed__readout">
      <span
        class="hero-speed__value u098-num"
        role="img"
        aria-label={`Total download speed ${formatted} ${unit}`}
      >
        {#each chars as ch, idx (idx)}
          {#if /\d/.test(ch)}
            <span class="u098-col" aria-hidden="true" style="--d: {Number(ch)}; --i: {idx}">
              {#each DIGITS as digit (digit)}
                <span>{digit}</span>
              {/each}
            </span>
          {:else}
            <span class="u098-sym" aria-hidden="true">{ch}</span>
          {/if}
        {/each}
      </span>
      <span class="hero-speed__unit">{unit}</span>
    </div>
  </div>
  <p class="hero-speed__label">
    <span class="u098-live" aria-hidden="true"></span>
    Total Download Speed
  </p>
</div>

<style>
  .hero-speed {
    text-align: center;
    padding: var(--cui-space-xl) 0;
  }

  .hero-speed__core {
    position: relative;
    display: inline-block;
  }

  .hero-speed__halo {
    position: absolute;
    inset: 0;
    filter: blur(40px);
    background: color-mix(in srgb, var(--cui-primary) 22%, transparent);
    transform: scale(1.4);
    pointer-events: none;
  }

  .hero-speed__readout {
    position: relative;
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: var(--cui-space-xs);
  }

  .hero-speed__value.u098-num {
    display: inline-flex;
    align-items: flex-start;
    height: 1.08em;
    overflow: hidden;
    -webkit-mask-image: linear-gradient(transparent, black 14%, black 86%, transparent);
    mask-image: linear-gradient(transparent, black 14%, black 86%, transparent);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 4rem;
    font-weight: 800;
    line-height: 1.08em;
    letter-spacing: -0.03em;
    color: var(--cui-text-primary);
    text-shadow: 0 0 12px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .u098-col {
    display: inline-flex;
    flex-direction: column;
    transform: translateY(calc(var(--d, 0) * -1.08em));
    transition: transform 0.75s cubic-bezier(0.3, 1.25, 0.5, 1);
    transition-delay: calc(var(--i, 0) * 35ms);
  }

  .u098-col span {
    height: 1.08em;
    display: block;
  }

  .u098-sym {
    display: inline-block;
    height: 1.08em;
  }

  .hero-speed__unit {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-2xl);
    font-weight: 700;
    color: var(--cui-primary);
  }

  .hero-speed__label {
    margin-top: var(--cui-space-sm);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.45rem;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  .u098-live {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--cui-secondary);
    box-shadow: 0 0 0 0 color-mix(in srgb, var(--cui-secondary) 50%, transparent);
    animation: u098-live 1.6s ease-out infinite;
  }

  .u098.paused .u098-live {
    background: var(--cui-text-tertiary);
    animation: none;
  }

  @keyframes u098-live {
    to {
      box-shadow: 0 0 0 8px color-mix(in srgb, var(--cui-secondary) 0%, transparent);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u098-col {
      transition: none;
    }
    .u098-live {
      animation: none;
    }
  }
</style>
