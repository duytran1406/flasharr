<script lang="ts">
  import { toasts } from '$lib/stores/toasts';
  import { animePop, animeFade } from '$lib/animations';

  // Subscribe to toasts store
  let toastList = $derived($toasts);
</script>

<div class="toasts-container">
  {#each toastList as toast (toast.id)}
    <div
      class="toast-terminal toast-{toast.type}"
      role={toast.type === 'error' ? 'alert' : 'status'}
      aria-live={toast.type === 'error' ? 'assertive' : 'polite'}
      in:animePop={{ duration: 400, scale: 0.9 }}
      out:animeFade={{ duration: 200 }}
    >
      <div class="toast-header">
        <div class="toast-icon">
          {#if toast.type === 'success'}
            <span class="material-icons">check_circle</span>
          {:else if toast.type === 'error'}
            <span class="material-icons">error</span>
          {:else if toast.type === 'warning'}
            <span class="material-icons">warning</span>
          {:else}
            <span class="material-icons">info</span>
          {/if}
        </div>
        <span class="toast-timestamp">[{toast.timestamp}]</span>
        <span class="toast-level">[{toast.type.toUpperCase()}]</span>
        <button
          class="toast-close"
          onclick={() => toasts.remove(toast.id)}
          aria-label="Close notification"
        >
          <span class="material-icons">close</span>
        </button>
      </div>
      <div class="toast-message">{toast.message}</div>
    </div>
  {/each}
</div>

<style>
  .toasts-container {
    position: fixed;
    top: calc(80px + env(safe-area-inset-top, 0px));
    right: max(20px, env(safe-area-inset-right, 0px));
    z-index: 1000000;
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 450px;
    pointer-events: none;
  }

  .toast-terminal {
    background: var(--cui-glass-heavy);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    border: 1px solid var(--cui-glass-border);
    border-radius: 0;
    overflow: hidden;
    box-shadow: var(--cui-shadow-glass);
    pointer-events: auto;
    font-family: var(--cui-font-mono);
    min-width: 350px;
    position: relative;
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  /* Halftone dot bleed — masked to left edge, uses severity color */
  .toast-terminal::before {
    content: '';
    position: absolute;
    top: -5px;
    bottom: -5px;
    left: -20px;
    width: 80px;
    background-image: radial-gradient(circle, var(--toast-color) 0.8px, transparent 0.8px);
    background-size: 5px 5px;
    opacity: 0.12;
    pointer-events: none;
    z-index: 0;
    mask-image: radial-gradient(
      ellipse at 0% 50%,
      black 0%,
      rgba(0, 0, 0, 0.3) 20%,
      transparent 60%
    );
    -webkit-mask-image: radial-gradient(
      ellipse at 0% 50%,
      black 0%,
      rgba(0, 0, 0, 0.3) 20%,
      transparent 60%
    );
  }

  .toast-header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    background: var(--cui-surface-hover);
    border-bottom: 1px solid var(--cui-glass-border);
    font-size: 0.75rem;
    position: relative;
    z-index: 1;
  }

  .toast-icon {
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .toast-icon .material-icons {
    font-size: 1.125rem;
  }

  .toast-timestamp {
    color: var(--cui-text-tertiary);
    font-size: 0.7rem;
  }

  .toast-level {
    font-weight: 700;
    font-size: 0.7rem;
    letter-spacing: 0.5px;
  }

  .toast-close {
    margin-left: auto;
    background: none;
    border: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    width: var(--cui-touch-min, 44px);
    height: var(--cui-touch-min, 44px);
    padding: 0;
    border-radius: 0;
    transition: all var(--cui-duration-fast) var(--cui-ease-standard);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .toast-close:hover {
    background: var(--cui-surface-active);
    color: var(--cui-text-primary);
  }

  .toast-close:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .toast-close .material-icons {
    font-size: 1rem;
  }

  .toast-message {
    padding: 0.875rem 1rem;
    color: var(--cui-text-primary);
    font-size: 0.8rem;
    line-height: 1.5;
    white-space: pre-line;
    word-break: break-word;
    position: relative;
    z-index: 1;
  }

  /* Severity colors — full border tint + icon + level text */
  .toast-success {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
    --toast-color: var(--cui-secondary);
  }

  .toast-success .toast-icon .material-icons,
  .toast-success .toast-level {
    color: var(--cui-secondary);
  }

  .toast-error {
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    --toast-color: var(--cui-danger);
  }

  .toast-error .toast-icon .material-icons,
  .toast-error .toast-level {
    color: var(--cui-danger);
  }

  .toast-warning {
    border-color: color-mix(in srgb, var(--cui-warning) 40%, var(--cui-glass-border));
    --toast-color: var(--cui-warning);
  }

  .toast-warning .toast-icon .material-icons,
  .toast-warning .toast-level {
    color: var(--cui-warning);
  }

  .toast-info {
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
    --toast-color: var(--cui-primary);
  }

  .toast-info .toast-icon .material-icons,
  .toast-info .toast-level {
    color: var(--cui-primary);
  }

  /* Mobile Responsive */
  @media (max-width: 768px) {
    .toasts-container {
      top: calc(70px + env(safe-area-inset-top, 0px));
      right: max(10px, env(safe-area-inset-right, 0px));
      left: max(10px, env(safe-area-inset-left, 0px));
      max-width: none;
    }

    .toast-terminal {
      min-width: auto;
    }

    .toast-header {
      padding: 0.625rem 0.875rem;
      font-size: 0.7rem;
    }

    .toast-message {
      padding: 0.75rem 0.875rem;
      font-size: 0.75rem;
    }

    .toast-timestamp {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .toast-terminal {
      transition: none;
    }
  }
</style>
