<script lang="ts" module>
  export type ButtonVariant =
    | "primary"
    | "flash"
    | "ghost"
    | "secondary"
    | "danger"
    | "success"
    | "white";

  export type ButtonSize = "sm" | "md" | "lg" | "xl";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    /** Click handler (suppressed while disabled / loading) */
    onclick?: (e: MouseEvent) => void;
    /** Accent / border color (any CSS color). Defaults to --color-primary */
    accent?: string;
    variant?: ButtonVariant;
    /** Material Icons ligature shown left of the label */
    icon?: string;
    size?: ButtonSize;
    disabled?: boolean;
    /** Replaces the icon with a spinner and blocks clicks */
    loading?: boolean;
    /** Extra CSS class(es) */
    class?: string;
    /** <button type>, ignored when rendered as a link */
    type?: "button" | "submit" | "reset";
    children?: Snippet;
    title?: string;
    "aria-label"?: string;
    /** Explicit min-width (any CSS length), e.g. "36px", "180px", "100%" */
    width?: string;
    /** When set, the button renders as an <a> */
    href?: string;
    target?: string;
    rel?: string;
  }

  let {
    onclick,
    accent = "var(--color-primary, var(--cui-primary))",
    variant = "primary",
    icon,
    size = "md",
    disabled = false,
    loading = false,
    class: cls = "",
    type = "button",
    children,
    title,
    "aria-label": ariaLabel,
    width,
    href,
    target,
    rel,
  }: Props = $props();

  function handleLinkClick(e: MouseEvent) {
    if (disabled || loading) e.preventDefault();
    else onclick?.(e);
  }
</script>

{#snippet content()}
  <span class="btn-inner">
    {#if loading}
      <svg
        class="btn-spinner"
        viewBox="0 0 24 24"
        fill="none"
        aria-hidden="true"
      >
        <circle
          cx="12"
          cy="12"
          r="10"
          stroke="currentColor"
          stroke-width="2.5"
          stroke-dasharray="31.4 31.4"
          stroke-linecap="round"
        />
      </svg>
    {:else if icon}
      <span class="btn-icon-text material-icons" aria-hidden="true">{icon}</span
      >
    {/if}
    {#if children}
      <span class="btn-label">{@render children()}</span>
    {/if}
  </span>
{/snippet}

{#if href}
  <a
    {href}
    {target}
    {rel}
    {title}
    aria-label={ariaLabel}
    aria-busy={loading || undefined}
    aria-disabled={disabled || loading}
    tabindex={disabled || loading ? -1 : undefined}
    data-variant={variant}
    class="flasharr-btn flasharr-btn--{variant} flasharr-btn--{size} {cls}"
    style="--btn-accent: {accent};{width ? ` --btn-width: ${width};` : ''}"
    onclick={handleLinkClick}
  >
    {@render content()}
  </a>
{:else}
  <button
    {type}
    {title}
    aria-label={ariaLabel}
    disabled={disabled || loading}
    aria-busy={loading || undefined}
    data-variant={variant}
    class="flasharr-btn flasharr-btn--{variant} flasharr-btn--{size} {cls}"
    style="--btn-accent: {accent};{width ? ` --btn-width: ${width};` : ''}"
    onclick={!disabled && !loading ? onclick : undefined}
  >
    {@render content()}
  </button>
{/if}

<style>
  .flasharr-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: var(--btn-width, auto);
    max-width: 100%;
    min-height: var(--cui-touch-min);
    padding: 0.625rem var(--cui-space-md);
    gap: var(--cui-space-xs);
    font: 600 var(--cui-text-sm)/1.3 var(--cui-font-body);
    text-decoration: none;
    cursor: pointer;
    user-select: none;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-control);
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .flasharr-btn--sm {
    min-height: 36px;
    font-size: var(--cui-text-xs);
    padding: var(--cui-space-xxs) var(--cui-space-sm);
  }

  @media (pointer: coarse) {
    .flasharr-btn--sm {
      min-height: var(--cui-touch-min);
    }
  }

  .flasharr-btn--lg {
    padding: var(--cui-space-sm) var(--cui-space-lg);
  }

  .flasharr-btn--xl {
    font-size: var(--cui-text-base);
    padding: var(--cui-space-md) var(--cui-space-xl);
  }

  .flasharr-btn--primary,
  .flasharr-btn--flash {
    background: var(--btn-accent);
    color: var(--cui-surface-0);
  }

  .flasharr-btn--white {
    background: var(--cui-text-primary);
    color: var(--cui-surface-0);
  }

  .flasharr-btn--ghost {
    color: var(--cui-text-secondary);
    background: transparent;
  }

  .flasharr-btn--secondary {
    color: var(--cui-text-primary);
    border-color: var(--ux-line-2);
    background: var(--cui-surface-3);
  }

  .flasharr-btn--danger {
    color: var(--cui-danger);
  }

  .flasharr-btn--success {
    color: var(--cui-secondary);
  }

  .flasharr-btn--danger,
  .flasharr-btn--success {
    border-color: color-mix(in srgb, currentColor 48%, transparent);
    background: color-mix(in srgb, currentColor 8%, var(--cui-surface-1));
  }

  @media (hover: hover) {
    .flasharr-btn:hover:not(:disabled, [aria-disabled="true"]) {
      border-color: currentColor;
    }

    .flasharr-btn--primary:hover:not(:disabled, [aria-disabled="true"]),
    .flasharr-btn--flash:hover:not(:disabled, [aria-disabled="true"]) {
      background: color-mix(
        in srgb,
        var(--btn-accent) 72%,
        var(--cui-text-primary)
      );
    }

    .flasharr-btn--ghost:hover:not(:disabled, [aria-disabled="true"]),
    .flasharr-btn--secondary:hover:not(:disabled, [aria-disabled="true"]) {
      background: var(--cui-surface-hover);
      border-color: var(--ux-line-2);
      color: var(--cui-text-primary);
    }
  }

  .flasharr-btn:active:not(:disabled, [aria-disabled="true"]) {
    opacity: 0.82;
  }

  .flasharr-btn:disabled,
  .flasharr-btn[aria-disabled="true"] {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .flasharr-btn[aria-busy="true"] .btn-label > :global(svg) {
    display: none;
  }

  /* ── Loading spinner ── */
  .btn-spinner {
    width: 1.1em;
    height: 1.1em;
    animation: btn-spin-rotate 0.8s linear infinite;
    flex-shrink: 0;
  }

  @keyframes btn-spin-rotate {
    from {
      transform: rotate(0deg);
    }
    to {
      transform: rotate(360deg);
    }
  }

  .btn-inner,
  .btn-label {
    display: inline-flex;
    min-width: 0;
    align-items: center;
    justify-content: center;
    gap: inherit;
    overflow-wrap: anywhere;
    text-align: center;
  }

  .btn-icon-text {
    font-size: var(--cui-text-lg);
  }
</style>
