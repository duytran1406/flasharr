<script lang="ts">
  import type { Snippet } from 'svelte';
  import Button from './Button.svelte';

  interface Props {
    title?: string;
    message?: string;
    details?: string;
    /** Show the "Try again" button (only rendered when onRetry is set) */
    showRetry?: boolean;
    onRetry?: () => void | Promise<unknown>;
    /** Custom icon; defaults to the error symbol */
    icon?: Snippet;
  }

  let {
    title = "Couldn't load this",
    message = 'Check the connection to Flasharr and try again.',
    details,
    showRetry = true,
    onRetry,
    icon,
  }: Props = $props();

  let retrying = $state(false);

  async function handleRetry() {
    if (!onRetry || retrying) return;
    retrying = true;
    try {
      await onRetry();
    } finally {
      retrying = false;
    }
  }
</script>

<div class="error-state" role="alert">
  <div class="error-icon">
    {#if icon}
      {@render icon()}
    {:else}
      <svg
        width="28"
        height="28"
        viewBox="0 0 24 24"
        fill="none"
        stroke="var(--cui-danger)"
        stroke-width="2"
        stroke-linecap="round"
        aria-hidden="true"
      >
        <circle cx="12" cy="12" r="9" />
        <path d="M12 7v6m0 2v2" />
      </svg>
    {/if}
  </div>

  <h3 class="error-title">{title}</h3>
  <p class="error-message">{message}</p>

  {#if details}
    <details>
      <summary>Details</summary>
      <pre>{details}</pre>
    </details>
  {/if}

  {#if showRetry && onRetry}
    <Button variant="secondary" class="retry-btn" onclick={handleRetry} loading={retrying}>
      <svg
        width="16"
        height="16"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        aria-hidden="true"
      >
        <path d="M20 11a8 8 0 1 0-1 5M20 5v6h-6" />
      </svg>
      {retrying ? 'Retrying' : 'Try again'}
    </Button>
  {/if}
</div>

<style>
  .error-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: var(--cui-space-xl) var(--cui-space-lg);
    text-align: center;
    max-width: 480px;
    margin: var(--cui-space-lg) auto;
  }

  .error-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    margin-bottom: var(--cui-space-sm);
  }

  details {
    max-width: 100%;
    margin-top: var(--cui-space-sm);
    overflow: auto;
    text-align: left;
  }

  summary {
    cursor: pointer;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }

  pre {
    margin: var(--cui-space-xs) 0 0;
    padding: var(--cui-space-sm);
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-md);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .error-title {
    margin: 0 0 var(--cui-space-xxs);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .error-message {
    margin: 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    max-width: 40ch;
    line-height: 1.5;
  }

  .error-state :global(.retry-btn) {
    margin-top: var(--cui-space-md);
  }
</style>
