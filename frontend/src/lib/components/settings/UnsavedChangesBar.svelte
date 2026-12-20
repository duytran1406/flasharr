<!-- Lucian UX/UI Prompt #250 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#250 -->
<script lang="ts">
  interface Props {
    dirtyCount: number;
    saving?: boolean;
    savedOk?: boolean;
    warnMessage?: string;
    onDiscard: () => void;
    onSave: () => Promise<void> | void;
  }

  let {
    dirtyCount,
    saving = false,
    savedOk = false,
    warnMessage = '',
    onDiscard,
    onSave,
  }: Props = $props();

  const isVisible = $derived(dirtyCount > 0 || saving || savedOk || Boolean(warnMessage));
  const isWarn = $derived(Boolean(warnMessage) && !savedOk);
</script>

<div class="ux u250" class:is-dirty={isVisible}>
  <div
    class="u250-br"
    class:is-ok={savedOk}
    class:is-warn={isWarn}
    role="status"
    aria-live="polite"
    aria-hidden={!isVisible}
  >
    <span class="u250-tx">
      {#if savedOk}
        Saved
      {:else if isWarn}
        {warnMessage}
      {:else if dirtyCount > 0}
        Unsaved changes: {dirtyCount}
      {/if}
    </span>

    <button
      type="button"
      class="u250-cx"
      tabindex={dirtyCount > 0 && !saving && !savedOk ? 0 : -1}
      disabled={saving || savedOk || dirtyCount === 0}
      onclick={onDiscard}
    >
      Discard
    </button>

    <button
      type="button"
      class="u250-sv"
      class:is-busy={saving}
      tabindex={dirtyCount > 0 && !saving && !savedOk ? 0 : -1}
      disabled={saving || savedOk || dirtyCount === 0}
      onclick={() => void onSave()}
    >
      <i aria-hidden="true"></i>
      <b>Save</b>
    </button>
  </div>
</div>

<style>
  .u250 {
    overflow: hidden;
    block-size: 0;
    opacity: 0;
    interpolate-size: allow-keywords;
    transition:
      block-size 0.4s cubic-bezier(0.3, 1.3, 0.5, 1),
      opacity 0.25s var(--cui-ease-standard);
  }

  .u250.is-dirty {
    block-size: auto;
    opacity: 1;
  }

  @supports not (interpolate-size: allow-keywords) {
    .u250 {
      block-size: auto;
      max-block-size: 0;
      transition:
        max-block-size 0.4s cubic-bezier(0.3, 1.3, 0.5, 1),
        opacity 0.25s var(--cui-ease-standard);
    }

    .u250.is-dirty {
      max-block-size: 64px;
    }
  }

  .u250-br {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: 0.3rem 0.45rem 0.3rem 0.85rem;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    color: var(--cui-text-primary);
    font: 700 0.72rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    font-variant-numeric: tabular-nums;
    transform: translateY(-110%);
    transition:
      transform 0.45s cubic-bezier(0.3, 1.3, 0.5, 1),
      background 0.3s var(--cui-ease-standard),
      border-color 0.3s var(--cui-ease-standard);
  }

  .u250.is-dirty .u250-br {
    transform: none;
  }

  .u250-br.is-warn {
    background: color-mix(in srgb, var(--cui-danger) 20%, var(--cui-surface-2));
    border-bottom-color: var(--cui-danger);
    color: var(--cui-danger);
    animation: u250-sh 0.45s var(--cui-ease-standard);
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

  .u250-br.is-ok {
    background: color-mix(in srgb, var(--cui-secondary) 18%, var(--cui-surface-2));
    border-bottom-color: var(--cui-secondary);
    color: var(--cui-secondary);
  }

  .u250-tx {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    text-transform: uppercase;
  }

  .u250-br button {
    min-height: 34px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 6px);
    font: 800 0.68rem/1 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      background 0.2s var(--cui-ease-standard),
      border-color 0.2s var(--cui-ease-standard),
      color 0.2s var(--cui-ease-standard);
  }

  .u250-cx {
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 72%, transparent);
    color: var(--cui-text-secondary);
  }

  .u250-cx:hover:not(:disabled) {
    border-color: var(--cui-glass-border-active);
    color: var(--cui-text-primary);
  }

  .u250-sv {
    position: relative;
    min-width: 66px;
    border: 1px solid var(--cui-primary);
    background: var(--cui-primary);
    color: var(--cui-surface-0);
  }

  .u250-sv:hover:not(:disabled) {
    background: color-mix(in srgb, var(--cui-primary) 86%, var(--cui-text-primary));
  }

  .u250-sv i {
    display: none;
    width: 13px;
    height: 13px;
    margin: 0 auto;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--cui-surface-0) 28%, transparent);
    border-top-color: var(--cui-surface-0);
    animation: u250-sp 0.7s linear infinite;
  }

  .u250-sv.is-busy i {
    display: block;
  }

  .u250-sv.is-busy b {
    display: none;
  }

  .u250-br.is-ok button {
    visibility: hidden;
  }

  @keyframes u250-sp {
    to {
      transform: rotate(360deg);
    }
  }

  .u250 button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .u250,
    .u250-br,
    .u250-br button {
      transition: none;
    }
    .u250-br.is-warn {
      animation: none;
    }
  }
</style>
