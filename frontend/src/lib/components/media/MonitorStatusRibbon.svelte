<!-- Lucian UX/UI Prompt #012 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#012 -->
<script lang="ts">
  let {
    title,
    monitored,
    disabled,
    onclick,
  }: {
    title: string;
    monitored: boolean;
    disabled: boolean;
    onclick: () => void;
  } = $props();

  // No entrance flourish on an already monitored title. Only the controller changes state.
  let interacted = $state(false);
</script>

<button
  type="button"
  class="cui-icon-button hero-bookmark-btn u012-btn"
  class:interacted
  aria-pressed={monitored}
  aria-label={`${monitored ? 'Unmonitor' : 'Monitor'} ${title}`}
  title={monitored ? 'Stop monitoring this title' : 'Monitor this title'}
  aria-disabled={disabled}
  onclick={() => {
    if (disabled) return;
    interacted = !monitored;
    onclick();
  }}
>
  <svg class="u012-icon" aria-hidden="true" width="18" height="24" viewBox="0 0 44 56">
    <path class="u012-in" d="M6 4h32a2 2 0 0 1 2 2v46l-18-12L4 52V6a2 2 0 0 1 2-2z" />
    <path class="u012-out" d="M6 4h32a2 2 0 0 1 2 2v46l-18-12L4 52V6a2 2 0 0 1 2-2z" />
  </svg>
</button>

<style>
  .u012-btn {
    width: var(--cui-touch-min);
    height: var(--cui-touch-min);
    flex: none;
    background: var(--cui-glass);
    border: 1px solid var(--cui-line);
  }
  .u012-btn[aria-pressed='true'] {
    border-color: var(--cui-glass-border-active);
    color: var(--ux-accent);
  }
  .u012-out {
    fill: none;
    stroke: currentColor;
    stroke-width: 2.6;
    stroke-linejoin: round;
  }
  .u012-in {
    fill: var(--ux-accent);
    clip-path: inset(0 0 100% 0);
  }
  [aria-pressed='true'] .u012-in {
    clip-path: inset(0);
  }
  [aria-pressed='true'] .u012-out {
    stroke: transparent;
  }
  @media (prefers-reduced-motion: no-preference) {
    .u012-in {
      transition: clip-path 0.55s cubic-bezier(0.6, 0, 0.3, 1);
    }
    .interacted[aria-pressed='true'] .u012-out {
      transition: stroke 0.2s 0.4s;
    }
    .interacted[aria-pressed='true'] .u012-icon {
      animation: u012-drop 0.7s var(--ux-ease);
    }
    @keyframes u012-drop {
      30% {
        transform: translateY(7px) scaleY(0.9);
      }
      60% {
        transform: translateY(-5px);
      }
    }
  }
</style>
