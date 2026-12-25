<!-- Lucian UX/UI Prompt #438 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#438 -->
<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    label: string;
    busyLabel?: string;
    doneLabel?: string;
    state?: 'idle' | 'busy' | 'ok';
    disabled?: boolean;
    onclick?: () => void;
  }

  let {
    label,
    busyLabel = 'Working…',
    doneLabel = 'Done',
    state: btnState = 'idle',
    disabled = false,
    onclick,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let isDown = $state(false);
  let liveText = $derived(
    btnState === 'busy' ? busyLabel : btnState === 'ok' ? doneLabel : ''
  );

  onMount(() => {
    return () => {};
  });
</script>

<div bind:this={root} class="ux u438">
  <button
    type="button"
    class="u438-b"
    class:is-down={isDown}
    data-s={btnState}
    disabled={disabled || btnState === 'busy'}
    aria-busy={btnState === 'busy' ? 'true' : undefined}
    onpointerdown={(e) => {
      if (e.button === 0 && btnState === 'idle' && !disabled) isDown = true;
    }}
    onpointerup={() => (isDown = false)}
    onpointerleave={() => (isDown = false)}
    onpointercancel={() => (isDown = false)}
    onclick={() => {
      if (!disabled && btnState === 'idle') onclick?.();
    }}
  >
    <span class="u438-l">{label}</span>
    <i class="u438-sp" aria-hidden="true"></i>
    <svg class="u438-ck" viewBox="0 0 24 24" aria-hidden="true">
      <path d="m5.5 12.5 4.5 4.5 8.5-9.5" />
    </svg>
    <i class="u438-ring" aria-hidden="true"></i>
  </button>
  <p class="u438-live" role="status">{liveText}</p>
</div>

<style>
  :global(.u438) {
    position: relative;
    display: inline-grid;
    place-items: center;
    max-width: 100%;
  }
  :global(.u438-b) {
    position: relative;
    min-width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: 22px;
    background: var(--ux-accent);
    color: var(--ux-accent-ink);
    font-size: 13.5px;
    font-weight: 680;
    letter-spacing: -0.01em;
    box-shadow:
      0 1px 0 rgba(255, 255, 255, 0.2) inset,
      0 10px 24px -12px var(--ux-accent),
      0 2px 4px -2px var(--ux-shadow);
    cursor: pointer;
    transform: scale(var(--k, 1));
    transition:
      min-width 0.46s cubic-bezier(0.65, 0, 0.35, 1),
      background-color 0.35s var(--ux-ease),
      box-shadow 0.3s var(--ux-ease),
      transform 0.5s cubic-bezier(0.34, 1.7, 0.5, 1);
  }
  :global(.u438-b:hover:not(:disabled)) {
    --k: 1.02;
  }
  :global(.u438-b:disabled) {
    opacity: 0.55;
    cursor: not-allowed;
  }
  :global(.u438-b.is-down) {
    --k: 0.93;
  }
  :global(.u438 .u438-b:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 4px;
  }
  :global(.u438-l) {
    display: block;
    padding: 0 22px;
    white-space: nowrap;
    transition:
      opacity 0.22s var(--ux-ease),
      filter 0.22s var(--ux-ease),
      transform 0.3s var(--ux-ease);
  }
  :global(.u438-b[data-s='busy'] .u438-l),
  :global(.u438-b[data-s='ok'] .u438-l) {
    opacity: 0;
    filter: blur(4px);
    transform: scale(0.9);
  }
  :global(.u438-sp),
  :global(.u438-ck) {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 20px;
    height: 20px;
    margin: -10px 0 0 -10px;
    opacity: 0;
    transform: scale(0.4);
    transition:
      opacity 0.2s var(--ux-ease),
      transform 0.4s cubic-bezier(0.34, 1.6, 0.5, 1);
    pointer-events: none;
  }
  :global(.u438-sp) {
    border-radius: 50%;
    border: 2.5px solid color-mix(in srgb, currentColor 28%, transparent);
    border-top-color: currentColor;
    animation: u438-spin 0.75s linear infinite;
  }
  @keyframes u438-spin {
    to {
      rotate: 360deg;
    }
  }
  :global(.u438-b[data-s='busy'] .u438-sp) {
    opacity: 1;
    transform: none;
    transition-delay: 0.12s;
  }
  :global(.u438-ck) {
    fill: none;
    stroke: currentColor;
    stroke-width: 2.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  :global(.u438-ck path) {
    stroke-dasharray: 20;
    stroke-dashoffset: 20;
    transition: stroke-dashoffset 0.38s var(--ux-ease) 0.12s;
  }
  :global(.u438-b[data-s='ok']) {
    background: var(--ux-mint);
    box-shadow:
      0 1px 0 rgba(255, 255, 255, 0.2) inset,
      0 10px 24px -12px var(--ux-mint),
      0 2px 4px -2px var(--ux-shadow);
    animation: u438-pop 0.5s cubic-bezier(0.34, 1.7, 0.5, 1);
  }
  @keyframes u438-pop {
    40% {
      transform: scale(1.08);
    }
  }
  :global(.u438-b[data-s='ok'] .u438-ck) {
    opacity: 1;
    transform: none;
  }
  :global(.u438-b[data-s='ok'] .u438-ck path) {
    stroke-dashoffset: 0;
  }
  :global(.u438-ring) {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: 0 0 0 2px var(--ux-mint);
    opacity: 0;
    pointer-events: none;
  }
  :global(.u438-b[data-s='ok'] .u438-ring) {
    animation: u438-ring 0.7s var(--ux-ease) 0.1s;
  }
  @keyframes u438-ring {
    0% {
      opacity: 0.7;
      transform: scale(1);
    }
    100% {
      opacity: 0;
      transform: scale(1.45);
    }
  }
  :global(.u438-live) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
