<!-- Lucian UX/UI Prompt #090 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#090 -->
<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    headerTitle: string;
    title: string;
    message: string;
    statusLabel?: string;
    details?: string;
    state?: 'wait' | 'try' | 'ok';
    attempts?: number;
    maxAttempts?: number;
    retryLabel?: string;
    onretry?: () => void;
  }

  let {
    headerTitle,
    title,
    message,
    statusLabel,
    details = '',
    state: plugState = 'wait',
    attempts = 1,
    maxAttempts = 3,
    retryLabel = 'Retry now',
    onretry,
  }: Props = $props();

  const uid = $props.id();
  let root: HTMLDivElement | undefined = $state();
  let expanded = $state(false);

  let pillColor = $derived(
    plugState === 'ok'
      ? 'var(--ux-mint)'
      : plugState === 'try'
        ? 'var(--ux-warn)'
        : 'var(--ux-danger)'
  );
  let pillText = $derived(
    statusLabel ??
      (plugState === 'ok' ? 'Connected' : plugState === 'try' ? 'Reconnecting' : 'Action needed')
  );

  onMount(() => {
    return () => {};
  });
</script>

<div bind:this={root} class="ux u090" data-s={plugState}>
  <div class="u090-h">
    <i aria-hidden="true">
      <svg viewBox="0 0 17 17"><path d="M3 14V9M8.5 14V4M14 14v-7" /></svg>
    </i>
    <b>{headerTitle}</b>
    <span class="u090-pill" role="status" style:--c={pillColor}>{pillText}</span>
  </div>

  <div class="u090-stage">
    <div class="u090-err">
      <svg class="u090-plug" viewBox="0 0 220 70" aria-hidden="true">
        <g class="u090-L">
          <path class="u090-cord" d="M-14 54C24 54 40 35 72 35" />
          <path class="u090-pr" d="M100 28h14M100 42h14" />
          <rect class="u090-bd" x="68" y="19" width="34" height="32" rx="8" />
        </g>
        <g class="u090-spark">
          <path d="M121 20l-2-7M129 24l5-5M113 24l-5-5M121 50l-2 7M129 46l5 5M113 46l-5 5" />
        </g>
        <g class="u090-R">
          <rect class="u090-bd" x="124" y="17" width="38" height="36" rx="9" />
          <path class="u090-hole" d="M124 28h6M124 42h6" />
          <circle class="u090-led" cx="153" cy="25" r="3" />
          <path class="u090-cord" d="M162 35C188 35 194 16 236 16" />
        </g>
      </svg>
      <p class="u090-t">{title}</p>
      <p class="u090-s">{message}</p>

      {#if maxAttempts > 0}
        <div class="u090-at">
          <span class="u090-dots" aria-hidden="true">
            {#each Array.from({ length: maxAttempts }) as _, i (i)}
              <i
                class:f={plugState === 'wait' && i < attempts}
                class:cur={plugState === 'try' && i === Math.min(attempts, maxAttempts - 1)}
                class:ok={plugState === 'ok' && i === Math.min(attempts, maxAttempts - 1)}
              ></i>
            {/each}
          </span>
          <span class="u090-cd">{attempts}/{maxAttempts}</span>
        </div>
      {/if}

      {#if details}
        <button
          class="u090-more"
          type="button"
          aria-expanded={expanded}
          aria-controls="{uid}-det"
          onclick={() => (expanded = !expanded)}
        >
          Details
          <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3 4.5l3 3 3-3" /></svg>
        </button>
        <div id="{uid}-det" class="u090-det" class:is-open={expanded}>
          <div><code>{details}</code></div>
        </div>
      {/if}
    </div>
  </div>

  {#if onretry}
    <button
      class="u090-go"
      type="button"
      disabled={plugState === 'try'}
      onclick={() => onretry?.()}
    >
      <svg class="u090-ring" viewBox="0 0 20 20" aria-hidden="true">
        <circle cx="10" cy="10" r="8" />
        <circle cx="10" cy="10" r="8" pathLength="100" />
      </svg>
      <span>{plugState === 'try' ? 'Connecting…' : retryLabel}</span>
    </button>
  {/if}
</div>

<style>
  :global(.u090) {
    position: relative;
    width: 100%;
    max-width: 100%;
    display: flex;
    flex-direction: column;
    padding: 16px;
    border-radius: 20px;
    background: var(--ux-surface-2);
    box-shadow:
      0 0 0 1px var(--ux-line-2),
      0 20px 44px -28px var(--ux-shadow-strong);
    overflow: hidden;
  }
  :global(.u090-h) {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 34px;
  }
  :global(.u090-h i) {
    width: 30px;
    height: 30px;
    flex: none;
    border-radius: 10px;
    display: grid;
    place-items: center;
    background: var(--ux-surface-3);
    color: var(--ux-ink-2);
  }
  :global(.u090-h i svg) {
    width: 15px;
    height: 15px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }
  :global(.u090-h b) {
    font-size: 14px;
    font-weight: 800;
    letter-spacing: -0.02em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.u090-pill) {
    margin-left: auto;
    flex: none;
    height: 24px;
    padding: 0 9px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: color-mix(in srgb, var(--c) 14%, transparent);
    color: var(--c);
    font-size: 11px;
    font-weight: 780;
    white-space: nowrap;
  }
  :global(.u090-pill::before) {
    content: '';
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }
  :global(.u090-stage) {
    padding: 12px 0;
  }
  :global(.u090-err) {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
  }
  :global(.u090-plug) {
    width: 180px;
    max-width: 100%;
    height: 58px;
    overflow: visible;
  }
  :global(.u090-cord) {
    fill: none;
    stroke: var(--ux-ink-3);
    stroke-width: 4;
    stroke-linecap: round;
  }
  :global(.u090-pr) {
    stroke: var(--ux-ink-2);
    stroke-width: 4.5;
    stroke-linecap: round;
  }
  :global(.u090-bd) {
    fill: var(--ux-ink);
  }
  :global(.u090-hole) {
    stroke: var(--ux-surface);
    stroke-width: 3;
    stroke-linecap: round;
  }
  :global(.u090-led) {
    fill: var(--ux-danger);
    transition: fill 0.3s;
  }
  :global(.u090-L),
  :global(.u090-R) {
    transition: transform 0.55s var(--ux-spring);
  }
  :global(.u090-L) {
    transform: translateX(-10px);
  }
  :global(.u090-R) {
    transform: translateX(8px);
  }
  :global(.u090[data-s='try'] .u090-L) {
    transform: translateX(9px);
    animation: u090-jig 0.28s 0.2s ease-in-out infinite;
  }
  :global(.u090[data-s='try'] .u090-R) {
    transform: translateX(-2px);
  }
  :global(.u090[data-s='try'] .u090-led) {
    fill: var(--ux-warn);
    animation: u090-blink 0.5s steps(1) infinite;
  }
  :global(.u090[data-s='ok'] .u090-L) {
    transform: translateX(16px);
  }
  :global(.u090[data-s='ok'] .u090-R) {
    transform: translateX(-4px);
  }
  :global(.u090[data-s='ok'] .u090-led) {
    fill: var(--ux-mint);
  }
  @keyframes u090-jig {
    50% {
      transform: translateX(6px);
    }
  }
  @keyframes u090-blink {
    50% {
      fill: var(--ux-surface-3);
    }
  }
  :global(.u090-spark) {
    stroke: var(--ux-warn);
    stroke-width: 2.6;
    stroke-linecap: round;
    opacity: 0;
  }
  :global(.u090-t) {
    margin: 10px 0 0;
    font-size: 14.5px;
    font-weight: 800;
    letter-spacing: -0.025em;
  }
  :global(.u090-s) {
    margin: 4px 0 0;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ux-ink-2);
  }
  :global(.u090-at) {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 10px;
    font-size: 12px;
    font-weight: 700;
    color: var(--ux-ink-2);
    font-variant-numeric: tabular-nums;
  }
  :global(.u090-dots) {
    display: flex;
    gap: 4px;
  }
  :global(.u090-dots i) {
    width: 16px;
    height: 5px;
    border-radius: 3px;
    background: var(--ux-surface-3);
    transition: background-color 0.3s;
  }
  :global(.u090-dots i.f) {
    background: var(--ux-danger);
  }
  :global(.u090-dots i.cur) {
    background: var(--ux-warn);
    animation: u090-cur 0.7s ease-in-out infinite;
  }
  :global(.u090-dots i.ok) {
    background: var(--ux-mint);
  }
  @keyframes u090-cur {
    50% {
      opacity: 0.4;
    }
  }
  :global(.u090-more) {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 26px;
    margin-top: 8px;
    padding: 0 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    font-size: 12px;
    font-weight: 720;
    color: var(--ux-ink-3);
  }
  :global(.u090-more:hover) {
    color: var(--ux-ink);
    background: var(--ux-surface-3);
  }
  :global(.u090-more svg) {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.3s var(--ux-ease);
  }
  :global(.u090-more[aria-expanded='true'] svg) {
    transform: rotate(180deg);
  }
  :global(.u090-det) {
    display: grid;
    grid-template-rows: 0fr;
    width: 100%;
    transition: grid-template-rows 0.35s var(--ux-ease);
  }
  :global(.u090-det.is-open) {
    grid-template-rows: 1fr;
  }
  :global(.u090-det > div) {
    min-height: 0;
    overflow: hidden;
  }
  :global(.u090-det code) {
    display: block;
    margin-top: 6px;
    padding: 9px 10px;
    border-radius: 10px;
    background: var(--ux-surface);
    text-align: left;
    font: 600 11px/1.55 ui-monospace, SFMono-Regular, Menlo, monospace;
    color: var(--ux-ink-2);
    white-space: pre-wrap;
    word-break: break-word;
  }
  :global(.u090-go) {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 42px;
    border: 0;
    border-radius: 13px;
    background: var(--ux-accent);
    color: var(--ux-accent-ink);
    font-size: 13.5px;
    font-weight: 740;
    transition:
      transform 0.3s var(--ux-spring),
      opacity 0.3s;
  }
  :global(.u090-go:active:not(:disabled)) {
    transform: scale(0.97);
  }
  :global(.u090-go:disabled) {
    opacity: 0.6;
    cursor: not-allowed;
  }
  :global(.u090-ring) {
    width: 18px;
    height: 18px;
    transform: rotate(-90deg);
  }
  :global(.u090-ring circle) {
    fill: none;
    stroke-width: 2.6;
    stroke-linecap: round;
  }
  :global(.u090-ring circle:first-child) {
    stroke: color-mix(in srgb, var(--ux-accent-ink) 28%, transparent);
  }
  :global(.u090-ring circle + circle) {
    stroke: var(--ux-accent-ink);
    stroke-dasharray: 28 72;
  }
  :global(.u090[data-s='try'] .u090-ring) {
    animation: u090-spin 0.8s linear infinite;
  }
  @keyframes u090-spin {
    to {
      transform: rotate(270deg);
    }
  }
</style>
