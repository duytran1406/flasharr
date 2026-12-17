<!-- Lucian UX/UI Prompt #076 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#076 -->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    /** Bubble text, shown above (or below) the trigger on hover / focus */
    text: string;
    /** Optional keyboard shortcut pill shown beside the label (#076) */
    shortcut?: string;
    /** Vertical placement relative to trigger */
    placement?: "above" | "below";
    /** Trigger element(s) */
    children: Snippet;
  }

  let { text, shortcut, placement = "above", children }: Props = $props();
  let dismissed = $state(false);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="ux tooltip-wrap"
  class:is-dismissed={dismissed}
  onpointerleave={() => (dismissed = false)}
  onfocusout={() => (dismissed = false)}
  onkeydown={(e) => {
    if (e.key === "Escape") {
      dismissed = true;
    }
  }}
>
  {@render children()}
  <div
    class="tooltip-bubble u076-tip"
    class:below={placement === "below"}
    role="tooltip"
  >
    <div class="tooltip-content u076-box">
      <span>{text}</span>
      {#if shortcut}
        <kbd>{shortcut}</kbd>
      {/if}
    </div>
    <div class="tooltip-arrow u076-arr" aria-hidden="true"></div>
  </div>
</div>

<style>
  .tooltip-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .tooltip-bubble {
    pointer-events: none;
    position: absolute;
    bottom: calc(100% + 8px);
    left: 50%;
    transform: translateX(-50%) translateY(6px) scale(0.92);
    transform-origin: 50% 100%;
    z-index: var(--cui-z-dropdown, 100);
    display: flex;
    flex-direction: column;
    align-items: center;
    opacity: 0;
    transition:
      opacity 0.16s var(--cui-ease-standard),
      transform 0.32s var(--cui-ease-spring);
  }

  .tooltip-bubble.below {
    bottom: auto;
    top: calc(100% + 8px);
    transform: translateX(-50%) translateY(-6px) scale(0.92);
    transform-origin: 50% 0%;
    flex-direction: column-reverse;
  }

  .tooltip-wrap:not(.is-dismissed):hover .tooltip-bubble,
  .tooltip-wrap:not(.is-dismissed):focus-within .tooltip-bubble {
    opacity: 1;
    transform: translateX(-50%) translateY(0) scale(1);
  }

  .tooltip-content {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    white-space: nowrap;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    border: 1px solid var(--cui-glass-border-active);
    padding: 6px 10px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    color: var(--cui-text-primary);
    box-shadow: var(--cui-shadow-glass), var(--cui-glow-primary);
  }

  .tooltip-content kbd {
    height: 20px;
    padding: 0 6px;
    border-radius: 4px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-hover);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
  }

  .tooltip-arrow {
    width: 0;
    height: 0;
    border-left: 5px solid transparent;
    border-right: 5px solid transparent;
    border-top: 6px solid var(--cui-glass-border-active);
  }

  .tooltip-bubble.below .tooltip-arrow {
    border-top: 0;
    border-bottom: 6px solid var(--cui-glass-border-active);
  }
</style>
