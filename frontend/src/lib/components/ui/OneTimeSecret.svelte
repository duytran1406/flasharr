<!-- Lucian UX/UI Prompt #008 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#008 -->
<script lang="ts">
  /**
   * A secret the server returns once (the Sonarr/Radarr API key), with a #008
   * copy-to-check morphing button and status feedback.
   */
  import { onDestroy, tick } from 'svelte';
  import { copyToClipboard } from '$lib/utils/clipboard';

  interface Props {
    value: string;
    label?: string;
  }

  let { value, label = 'API key for Sonarr and Radarr' }: Props = $props();
  let copied = $state(false);
  let failed = $state(false);
  let resetTimer: ReturnType<typeof setTimeout> | null = null;

  async function copy() {
    const ok = await copyToClipboard(value);
    if (resetTimer) clearTimeout(resetTimer);
    if (!ok) {
      copied = false;
      failed = true;
      resetTimer = setTimeout(() => {
        failed = false;
        resetTimer = null;
      }, 2600);
      return;
    }
    failed = false;
    if (copied) {
      copied = false;
      await tick();
    }
    copied = true;
    resetTimer = setTimeout(() => {
      copied = false;
      resetTimer = null;
    }, 1800);
  }

  onDestroy(() => {
    if (resetTimer) clearTimeout(resetTimer);
  });
</script>

<div class="ux u008 secret" class:is-copied={copied} class:is-failed={failed}>
  <span class="label">{label}</span>
  <div class="u008-box row">
    <code class="u008-code">{value}</code>
    <button
      type="button"
      class="u008-btn"
      aria-label={copied ? 'Copied API key' : 'Copy API key'}
      onclick={copy}
    >
      <svg class="u008-cp" viewBox="0 0 24 24" aria-hidden="true">
        <rect x="8.5" y="8.5" width="11" height="11" rx="2" />
        <path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2" />
      </svg>
      <svg class="u008-ok" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M5.5 12.5l4.2 4.2L18.5 8" />
      </svg>
    </button>
    <span class="u008-tip" role="status" aria-live="polite">
      {copied ? 'Copied' : failed ? 'Copy failed — select the text and copy it manually' : ''}
    </span>
  </div>
  <p class="note">
    Copy it now. It will not be shown again; if it is lost, rotate it in Settings → Accounts.
  </p>
</div>

<style>
  .secret {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    max-width: 100%;
  }

  .label {
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    font-weight: 600;
  }

  .u008-box {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xxs) var(--cui-space-xxs) var(--cui-space-xxs) var(--cui-space-sm);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-md);
    background: var(--cui-input-bg);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-out);
    min-width: 0;
  }

  .u008.is-copied .u008-box {
    border-color: var(--cui-success);
  }

  .u008.is-failed .u008-box {
    border-color: var(--cui-danger);
  }

  code {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    overflow-wrap: anywhere;
    padding: 0.25rem 0;
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  code::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(
      100deg,
      transparent 20%,
      color-mix(in srgb, var(--cui-success) 26%, transparent) 50%,
      transparent 80%
    );
    transform: translateX(-110%);
    pointer-events: none;
  }

  .u008.is-copied code::after {
    animation: u008-sweep var(--cui-duration-glacial) var(--ux-ease);
  }

  @keyframes u008-sweep {
    to {
      transform: translateX(110%);
    }
  }

  .u008-btn {
    position: relative;
    flex: none;
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    border: 1px solid var(--cui-line);
    padding: 0;
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    display: grid;
    place-items: center;
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      transform var(--cui-duration-instant) var(--cui-ease-out);
  }

  @media (hover: hover) {
    .u008-btn:hover {
      background: var(--cui-surface-3);
      border-color: var(--cui-glass-border-active);
      color: var(--cui-primary);
    }
  }

  .u008-btn:active {
    transform: scale(0.96);
  }

  .u008-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .u008-btn svg {
    position: absolute;
    width: 19px;
    height: 19px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.9;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition:
      opacity var(--cui-duration-base) var(--cui-ease-out),
      transform var(--cui-duration-slow) var(--ux-spring);
  }

  .u008-ok {
    opacity: 0;
    transform: scale(0.4) rotate(-30deg);
  }

  .u008-ok path {
    stroke-width: 2.6;
    stroke-dasharray: 22;
    stroke-dashoffset: 22;
    transition: stroke-dashoffset 0.4s var(--cui-ease-out) 0.1s;
  }

  .u008.is-copied .u008-btn {
    background: color-mix(in srgb, var(--cui-success) 18%, transparent);
    border-color: var(--cui-success);
    color: var(--cui-success);
  }

  .u008.is-copied .u008-cp {
    opacity: 0;
    transform: scale(0.4) rotate(30deg);
  }

  .u008.is-copied .u008-ok {
    opacity: 1;
    transform: none;
  }

  .u008.is-copied .u008-ok path {
    stroke-dashoffset: 0;
  }

  .u008-tip {
    position: absolute;
    right: 0;
    top: calc(-1 * var(--cui-space-lg) - 10px);
    padding: 5px 10px;
    border: 1px solid var(--cui-line-strong);
    border-radius: var(--cui-radius-md);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transform-origin: 80% 100%;
    transform: translateY(8px) scale(0.8);
    transition:
      opacity var(--cui-duration-fast) var(--ux-ease),
      transform var(--cui-duration-slow) var(--ux-spring);
    z-index: 3;
  }

  .u008.is-copied .u008-tip {
    transform: none;
    color: var(--cui-success);
    opacity: 1;
  }

  .u008.is-failed .u008-tip {
    transform: none;
    color: var(--cui-danger);
    opacity: 1;
    white-space: normal;
    top: auto;
    bottom: calc(100% + var(--cui-space-xxs));
    max-width: min(100%, 260px);
  }

  .note {
    margin: 0;
    color: var(--cui-warning);
    font-size: var(--cui-text-xs);
    line-height: 1.4;
  }

  @media (prefers-reduced-motion: reduce) {
    .u008.is-copied code::after {
      animation: none;
    }
    .u008-btn,
    .u008-btn svg,
    .u008-tip,
    .u008-box {
      transition: none;
    }
    .u008-ok path {
      transition: none;
      stroke-dashoffset: 0;
    }
  }
</style>
