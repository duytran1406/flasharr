<!-- Lucian UX/UI Prompt #090 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#090 -->
<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";

  interface Props {
    title?: string;
    message?: string;
    /** Optional diagnostic detail block rendered in a collapsible drawer (#090) */
    details?: string;
    /** Show the "Try Again" button (only rendered when onRetry is set) */
    showRetry?: boolean;
    onRetry?: () => void | Promise<unknown>;
    /** Custom icon; defaults to #090 disconnected-plug + status LED SVG */
    icon?: Snippet;
  }

  let {
    title = "Something went wrong",
    message = "We couldn't load the content. Please try again.",
    details,
    showRetry = true,
    onRetry,
    icon,
  }: Props = $props();

  let detailsOpen = $state(false);
  let retrying = $state(false);
  let retryTimer: ReturnType<typeof setTimeout> | null = null;
  const detailsId = `u090-det-${Math.random().toString(36).slice(2, 8)}`;

  async function handleRetry() {
    if (!onRetry || retrying) return;
    retrying = true;
    if (retryTimer) clearTimeout(retryTimer);
    try {
      await onRetry();
    } finally {
      retryTimer = setTimeout(() => {
        retrying = false;
        retryTimer = null;
      }, 380);
    }
  }

  onDestroy(() => {
    if (retryTimer) clearTimeout(retryTimer);
  });
</script>

<div class="ux u090 error-state" data-s={retrying ? "try" : "wait"} role="alert">
  {#if icon}
    <div class="error-icon">
      {@render icon()}
    </div>
  {:else}
    <svg class="u090-plug" viewBox="0 0 220 70" aria-hidden="true">
      <g class="u090-L">
        <path class="u090-cord" d="M-14 54C24 54 40 35 72 35" />
        <path class="u090-pr" d="M100 28h14M100 42h14" />
        <rect class="u090-bd" x="68" y="19" width="34" height="32" rx="4" />
      </g>
      <g class="u090-spark">
        <path d="M121 20l-2-7M129 24l5-5M113 24l-5-5M121 50l-2 7M129 46l5 5M113 46l-5 5" />
      </g>
      <g class="u090-R">
        <rect class="u090-bd" x="124" y="17" width="38" height="36" rx="4" />
        <path class="u090-hole" d="M124 28h6M124 42h6" />
        <circle class="u090-led" cx="153" cy="25" r="3" />
        <path class="u090-cord" d="M162 35C188 35 194 16 236 16" />
      </g>
    </svg>
  {/if}

  <h3 class="error-title">{title}</h3>
  <p class="error-message">{message}</p>

  {#if details}
    <button
      type="button"
      class="u090-more"
      aria-expanded={detailsOpen}
      aria-controls={detailsId}
      onclick={() => (detailsOpen = !detailsOpen)}
    >
      Details
      <svg viewBox="0 0 12 12" aria-hidden="true">
        <path d="M3 4.5l3 3 3-3" />
      </svg>
    </button>
    <div id={detailsId} class="u090-det" class:open={detailsOpen}>
      <div>
        <pre><code>{details}</code></pre>
      </div>
    </div>
  {/if}

  {#if showRetry && onRetry}
    <button
      type="button"
      class="retry-btn u090-go"
      aria-disabled={retrying}
      onclick={handleRetry}
    >
      <span class="material-icons" class:u090-spin-ic={retrying} aria-hidden="true">refresh</span>
      <span>{retrying ? "Reconnecting" : "Try Again"}</span>
    </button>
  {/if}
</div>

<style>
  .error-state {
    position: relative;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: var(--cui-space-xxl) var(--cui-space-xl);
    text-align: center;
    background: color-mix(in srgb, var(--cui-danger) 5%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 24%, var(--cui-glass-border));
    clip-path: polygon(
      8px 0,
      100% 0,
      100% calc(100% - 8px),
      calc(100% - 8px) 100%,
      0 100%,
      0 8px
    );
    min-height: 200px;
    max-width: 100%;
  }

  .error-state::after {
    content: "";
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-danger) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  /* Lucian #090 disconnected plug graphic */
  .u090-plug {
    position: relative;
    z-index: 1;
    width: 188px;
    max-width: 100%;
    height: 60px;
    overflow: visible;
    margin-bottom: 0.65rem;
  }

  .u090-cord {
    fill: none;
    stroke: var(--cui-text-tertiary);
    stroke-width: 3.5;
    stroke-linecap: round;
  }

  .u090-pr {
    stroke: var(--cui-text-secondary);
    stroke-width: 4;
    stroke-linecap: round;
  }

  .u090-bd {
    fill: var(--cui-surface-3);
    stroke: var(--cui-glass-border-active);
    stroke-width: 1.5;
  }

  .u090-hole {
    stroke: var(--cui-surface-0);
    stroke-width: 3;
    stroke-linecap: round;
  }

  .u090-led {
    fill: var(--cui-danger);
    transition: fill var(--cui-duration-base) var(--cui-ease-standard);
  }

  .u090-L,
  .u090-R {
    transition: transform 0.55s var(--cui-ease-spring);
  }

  .u090-L {
    transform: translateX(-10px);
  }

  .u090-R {
    transform: translateX(8px);
  }

  .u090[data-s="try"] .u090-L {
    transform: translateX(9px);
    animation: u090-jig 0.28s 0.2s ease-in-out infinite;
  }

  .u090[data-s="try"] .u090-R {
    transform: translateX(-2px);
  }

  .u090[data-s="try"] .u090-led {
    fill: var(--cui-warning);
    animation: u090-blink 0.5s steps(1) infinite;
  }

  @keyframes u090-jig {
    50% {
      transform: translateX(6px);
    }
  }

  @keyframes u090-blink {
    50% {
      fill: var(--cui-surface-3);
    }
  }

  .u090-spark {
    stroke: var(--cui-warning);
    stroke-width: 2.4;
    stroke-linecap: round;
    opacity: 0.35;
  }

  .error-icon {
    position: relative;
    z-index: 1;
    width: 64px;
    height: 64px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 24%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    margin-bottom: 1rem;
  }

  .error-icon :global(.material-icons) {
    font-size: 32px;
    color: var(--cui-danger);
  }

  .error-title {
    position: relative;
    z-index: 1;
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-xl);
    font-weight: 700;
    color: var(--cui-text-primary);
    margin-bottom: 0.45rem;
  }

  .error-message {
    position: relative;
    z-index: 1;
    margin: 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    max-width: 380px;
    line-height: 1.5;
  }

  /* Lucian #090 collapsible diagnostic drawer */
  .u090-more {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 32px;
    margin-top: 0.75rem;
    padding: 0 10px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-hover);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u090-more:hover {
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-2);
  }

  .u090-more svg {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.3s var(--cui-ease-emphasized);
  }

  .u090-more[aria-expanded="true"] svg {
    transform: rotate(180deg);
  }

  .u090-det {
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-rows: 0fr;
    width: min(100%, 480px);
    transition: grid-template-rows 0.35s var(--cui-ease-emphasized);
  }

  .u090-det.open {
    grid-template-rows: 1fr;
  }

  .u090-det > div {
    min-height: 0;
    overflow: hidden;
  }

  .u090-det pre {
    margin: 0.5rem 0 0;
    padding: 0.65rem 0.85rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: 0;
    background: var(--cui-input-bg);
    text-align: left;
    overflow-x: auto;
  }

  .u090-det code {
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
    line-height: 1.55;
    color: var(--cui-text-secondary);
    white-space: pre-wrap;
    word-break: break-word;
  }

  .retry-btn {
    position: relative;
    z-index: 1;
    margin-top: 1.25rem;
    min-height: var(--cui-touch-min);
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.75rem 1.5rem;
    background: var(--cui-surface-active);
    border: 1px solid var(--cui-glass-border-active);
    color: var(--cui-primary);
    border-radius: var(--cui-radius-sm);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      transform 0.3s var(--cui-ease-spring),
      background var(--cui-duration-base) var(--cui-ease-standard),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
  }

  .retry-btn:hover {
    background: var(--cui-surface-focus);
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .retry-btn:active {
    transform: scale(0.97);
  }

  .retry-btn[aria-disabled="true"] {
    opacity: 0.65;
  }

  .retry-btn .material-icons {
    font-size: 18px;
  }

  .u090-spin-ic {
    animation: u090-rot 0.8s linear infinite;
  }

  @keyframes u090-rot {
    to {
      transform: rotate(360deg);
    }
  }
</style>
