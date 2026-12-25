<!-- Lucian UX/UI Prompt #250 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#250 -->
<script lang="ts">
  import { onMount } from 'svelte';

  interface Props {
    dirtyCount: number;
    status?: 'dirty' | 'saving' | 'saved' | 'warn';
    message?: string;
    discardLabel?: string;
    saveLabel?: string;
    savedLabel?: string;
    warnLabel?: string;
    onsave?: () => void;
    ondiscard?: () => void;
  }

  let {
    dirtyCount,
    status = 'dirty',
    message,
    discardLabel = 'Discard',
    saveLabel = 'Save',
    savedLabel = 'Saved',
    warnLabel = 'Save or discard first',
    onsave,
    ondiscard,
  }: Props = $props();

  let root: HTMLDivElement | undefined = $state();
  let isVisible = $derived(dirtyCount > 0 || status === 'saving' || status === 'saved');
  let text = $derived(
    status === 'saved'
      ? savedLabel
      : status === 'warn'
        ? warnLabel
        : (message ?? `Unsaved changes: ${dirtyCount}`)
  );

  onMount(() => {
    return () => {};
  });
</script>

<div bind:this={root} class="ux u250" class:is-dirty={isVisible}>
  <div
    class="u250-br"
    class:is-warn={status === 'warn'}
    class:is-ok={status === 'saved'}
    role="status"
    aria-live="polite"
  >
    <span class="u250-tx">{text}</span>
    {#if status !== 'saved'}
      <button
        type="button"
        class="u250-cx"
        disabled={status === 'saving'}
        tabindex={isVisible ? 0 : -1}
        onclick={() => ondiscard?.()}
      >
        {discardLabel}
      </button>
      <button
        type="button"
        class="u250-sv"
        class:is-busy={status === 'saving'}
        disabled={status === 'saving'}
        tabindex={isVisible ? 0 : -1}
        onclick={() => onsave?.()}
      >
        <i aria-hidden="true"></i>
        <b>{saveLabel}</b>
      </button>
    {/if}
  </div>
</div>

<style>
  :global(.u250) {
    position: relative;
    width: 100%;
    max-width: 100%;
  }
  :global(.u250-br) {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 6px 6px 6px 14px;
    border-radius: 14px;
    background: var(--ux-ink);
    color: var(--ux-surface);
    font-size: 12px;
    font-weight: 760;
    box-shadow: 0 12px 28px -16px var(--ux-shadow-strong);
    opacity: 0;
    transform: translateY(-8px);
    pointer-events: none;
    transition:
      transform 0.45s cubic-bezier(0.3, 1.3, 0.5, 1),
      opacity 0.25s,
      background 0.3s;
  }
  :global(.u250.is-dirty .u250-br) {
    opacity: 1;
    transform: none;
    pointer-events: auto;
  }
  :global(.u250-br.is-warn) {
    animation: u250-sh 0.45s;
    background: var(--ux-danger);
    color: var(--ux-accent-ink);
  }
  @keyframes u250-sh {
    20%,
    60% {
      transform: translateX(-6px);
    }
    40%,
    80% {
      transform: translateX(6px);
    }
  }
  :global(.u250-br.is-ok) {
    background: var(--ux-mint);
    color: var(--ux-accent-ink);
  }
  :global(.u250-br span) {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :global(.u250-br button) {
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 9px;
    font: inherit;
    font-size: 12px;
    font-weight: 800;
    cursor: pointer;
    flex: none;
  }
  :global(.u250-br button:disabled) {
    opacity: 0.6;
    cursor: not-allowed;
  }
  :global(.u250-cx) {
    background: color-mix(in srgb, var(--ux-surface) 18%, transparent);
    color: var(--ux-surface);
  }
  :global(.u250-sv) {
    position: relative;
    min-width: 58px;
    background: var(--ux-surface);
    color: var(--ux-ink);
  }
  :global(.u250-sv i) {
    display: none;
    width: 13px;
    height: 13px;
    margin: 0 auto;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--ux-ink) 25%, transparent);
    border-top-color: var(--ux-ink);
    animation: u250-sp 0.7s linear infinite;
  }
  :global(.u250-sv.is-busy i) {
    display: block;
  }
  :global(.u250-sv.is-busy b) {
    display: none;
  }
  @keyframes u250-sp {
    to {
      transform: rotate(360deg);
    }
  }
  :global(.u250 button:focus-visible) {
    outline: 2px solid var(--ux-accent);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.u250-br) {
      transition: none;
    }
    :global(.u250-br.is-warn) {
      animation: none;
    }
  }
</style>
