<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import type { Snippet } from 'svelte';
  import { navigateDisclosure } from '../utils/disclosure';

  interface Props {
    /** Stable DOM id linking trigger and collapsible region. */
    id?: string;
    open: boolean;
    /** Optional built-in trigger button rendered when trigger snippet is provided. */
    trigger?: Snippet;
    /** Called when built-in trigger is clicked. */
    onToggle?: () => void;
    /** Render body region only (for callers providing their own header button). */
    bodyOnly?: boolean;
    children: Snippet;
    class?: string;
  }

  const generatedId = $props.id();
  let { id, open, trigger, onToggle, bodyOnly = false, children, class: cls = '' }: Props =
    $props();

  const regionId = $derived(id ?? generatedId);

  // CSS reverses the grid in place. Retain heavy subtrees only through the fold animation.
  const fold: (node: HTMLElement) => { duration: number } = () => ({
    duration: prefersReducedMotion.current ? 0 : 400,
  });
</script>

{#if !bodyOnly && trigger}
  <div class="cui-disclosure {cls}">
    <button
      type="button"
      class="cui-disclosure-trigger"
      id="{regionId}-trigger"
      data-disclosure-trigger
      aria-expanded={open}
      aria-controls={regionId}
      onclick={() => onToggle?.()}
      onkeydown={navigateDisclosure}
    >
      <span class="cui-disclosure-label">{@render trigger()}</span>
      <span class="cui-disclosure-pm" aria-hidden="true"></span>
    </button>
    <div
      class="cui-disclosure-body"
      class:open
      id={regionId}
      data-disclosure-body
      aria-labelledby="{regionId}-trigger"
      role="region"
      inert={!open}
    >
      <div>
        <div class="cui-disclosure-inner">
          {#if open}
            <div out:fold>{@render children()}</div>
          {/if}
        </div>
      </div>
    </div>
  </div>
{:else}
  <div
    class="cui-disclosure-body {cls}"
    class:open
    id={regionId}
    data-disclosure-body
    aria-labelledby="{regionId}-trigger"
    role="region"
    inert={!open}
  >
    <div>
      <div class="cui-disclosure-inner">
        {#if open}
          <div out:fold>{@render children()}</div>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .cui-disclosure-trigger {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    width: 100%;
    min-height: var(--cui-control-height);
    padding: var(--cui-space-xs) 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    text-align: start;
    cursor: pointer;
  }
  .cui-disclosure-trigger:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }
  .cui-disclosure-label {
    flex: 1;
    min-width: 0;
  }

  .cui-disclosure-pm {
    position: relative;
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    transition:
      background-color var(--cui-duration-slow) var(--cui-ease-out),
      border-color var(--cui-duration-slow) var(--cui-ease-out),
      transform var(--cui-duration-slow) var(--cui-ease-spring);
  }
  .cui-disclosure-pm::before,
  .cui-disclosure-pm::after {
    content: '';
    position: absolute;
    left: 50%;
    top: 50%;
    width: 11px;
    height: 2px;
    margin: -1px 0 0 -5.5px;
    border-radius: 2px;
    background: var(--cui-text-primary);
    transition:
      transform var(--cui-duration-slow) var(--cui-ease-spring),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .cui-disclosure-pm::after {
    transform: rotate(90deg);
  }
  .cui-disclosure-trigger[aria-expanded='true'] .cui-disclosure-pm {
    background: var(--cui-primary);
    border-color: var(--cui-primary);
  }
  .cui-disclosure-trigger[aria-expanded='true'] .cui-disclosure-pm::before,
  .cui-disclosure-trigger[aria-expanded='true'] .cui-disclosure-pm::after {
    background: var(--cui-on-primary);
  }
  .cui-disclosure-trigger[aria-expanded='true'] .cui-disclosure-pm::after {
    transform: rotate(180deg);
  }

  .cui-disclosure-body {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.4s var(--cui-ease-out);
  }
  .cui-disclosure-body.open {
    grid-template-rows: 1fr;
  }
  .cui-disclosure-body > div {
    min-height: 0;
    overflow: hidden;
  }
  .cui-disclosure-inner {
    opacity: 0;
    transform: translateY(-6px);
    transition:
      opacity var(--cui-duration-base) var(--cui-ease-out),
      transform 0.35s var(--cui-ease-spring);
  }
  .cui-disclosure-body.open .cui-disclosure-inner {
    opacity: 1;
    transform: none;
    transition-delay: 80ms;
  }

  @media (hover: hover) and (prefers-reduced-motion: no-preference) {
    .cui-disclosure-trigger:hover .cui-disclosure-pm {
      transform: scale(1.08);
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .cui-disclosure-trigger:active .cui-disclosure-pm {
      transform: scale(0.92);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-disclosure-body,
    .cui-disclosure-inner,
    .cui-disclosure-pm,
    .cui-disclosure-pm::before,
    .cui-disclosure-pm::after {
      transition: none;
    }
  }
</style>
