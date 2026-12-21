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
  <!-- dot-grid texture layer -->
  <span class="btn-dots" aria-hidden="true"></span>
  <!-- holographic scan shimmer -->
  <span class="btn-scan" aria-hidden="true"></span>
  <!-- content row -->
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
  /* ── Base ── */
  .flasharr-btn {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;

    font-family: var(--cui-font-mono);
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.09em;
    white-space: nowrap;
    text-decoration: none;

    cursor: pointer;
    user-select: none;
    border: none;
    outline: none;
    border-radius: 0;

    clip-path: polygon(
      6px 0%,
      100% 0%,
      100% calc(100% - 6px),
      calc(100% - 6px) 100%,
      0% 100%,
      0% 6px
    );

    transition:
      box-shadow var(--cui-duration-base) var(--cui-ease-standard),
      transform var(--cui-duration-base) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      opacity var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);

    min-width: var(--btn-width, auto);
    max-width: 100%;
    min-height: var(--cui-touch-min, 44px);
  }

  @media (max-width: 420px) {
    .flasharr-btn {
      white-space: normal;
      text-align: center;
    }
    .flasharr-btn .btn-label {
      line-height: 1.25;
      text-align: center;
    }
  }

  .flasharr-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  /* ── Sizes ── */
  .flasharr-btn--sm {
    min-height: 36px;
    font-size: 0.68rem;
    padding: 0 0.88rem;
    gap: 0.35rem;
  }
  @media (pointer: coarse) {
    .flasharr-btn--sm {
      min-height: var(--cui-touch-min, 44px);
    }
  }
  .flasharr-btn--md {
    font-size: 0.75rem;
    padding: 0.6rem 1.25rem;
    gap: 0.4rem;
  }
  .flasharr-btn--lg {
    font-size: 0.85rem;
    padding: 0.75rem 1.6rem;
    gap: 0.5rem;
  }
  .flasharr-btn--xl {
    font-size: 1rem;
    padding: 0.9rem 2rem;
    gap: 0.6rem;
  }

  /* ── Primary / flash ── */
  .flasharr-btn--primary,
  .flasharr-btn--flash {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-surface-2) 88%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-3) 86%, var(--cui-primary) 10%) 50%,
      color-mix(in srgb, var(--cui-surface-2) 88%, transparent) 100%
    );
    color: var(--btn-accent, var(--color-primary, var(--cui-primary)));
    box-shadow:
      inset 0 0 0 1px var(--btn-accent, var(--color-primary, var(--cui-primary))),
      0 0 18px
        color-mix(
          in srgb,
          var(--btn-accent, var(--cui-primary)) 22%,
          transparent
        );
    opacity: 0.94;
  }

  /* ── Ghost / secondary ── */
  .flasharr-btn--ghost,
  .flasharr-btn--secondary {
    background: color-mix(in srgb, var(--cui-text-primary) 4%, var(--cui-surface-1));
    color: var(--cui-text-secondary);
    box-shadow: inset 0 0 0 1px var(--cui-glass-border);
    opacity: 0.94;
  }

  /* ── Danger ── */
  .flasharr-btn--danger {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-surface-1) 86%, var(--cui-danger) 10%) 0%,
      color-mix(in srgb, var(--cui-surface-2) 82%, var(--cui-danger) 18%) 50%,
      color-mix(in srgb, var(--cui-surface-1) 86%, var(--cui-danger) 10%) 100%
    );
    color: var(--cui-danger);
    box-shadow:
      inset 0 0 0 1px var(--cui-danger),
      0 0 18px color-mix(in srgb, var(--cui-danger) 18%, transparent);
    opacity: 0.94;
  }

  /* ── Success ── */
  .flasharr-btn--success {
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-surface-1) 86%, var(--cui-secondary) 10%) 0%,
      color-mix(in srgb, var(--cui-surface-2) 82%, var(--cui-secondary) 18%) 50%,
      color-mix(in srgb, var(--cui-surface-1) 86%, var(--cui-secondary) 10%) 100%
    );
    color: var(--cui-secondary);
    box-shadow:
      inset 0 0 0 1px var(--cui-secondary),
      0 0 18px color-mix(in srgb, var(--cui-secondary) 18%, transparent);
    opacity: 0.94;
  }

  /* ── White (solid) ── */
  .flasharr-btn--white {
    background: var(--cui-text-primary);
    color: var(--cui-surface-0);
    box-shadow: none;
    opacity: 1;
  }

  @media (hover: hover) {
    .flasharr-btn--primary:hover:not(:disabled, [aria-disabled="true"]),
    .flasharr-btn--flash:hover:not(:disabled, [aria-disabled="true"]) {
      opacity: 1;
      color: var(--cui-text-primary);
      box-shadow:
        inset 0 0 0 1px var(--cui-text-primary),
        0 0 28px
          color-mix(
            in srgb,
            var(--btn-accent, var(--cui-primary)) 45%,
            transparent
          );
      transform: translateY(-1px);
    }

    .flasharr-btn--ghost:hover:not(:disabled, [aria-disabled="true"]),
    .flasharr-btn--secondary:hover:not(:disabled, [aria-disabled="true"]) {
      opacity: 1;
      background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
      color: var(--cui-text-primary);
      box-shadow: inset 0 0 0 1px
        color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
      transform: translateY(-1px);
    }

    .flasharr-btn--danger:hover:not(:disabled, [aria-disabled="true"]) {
      opacity: 1;
      color: var(--cui-text-primary);
      box-shadow:
        inset 0 0 0 1px var(--cui-danger),
        0 0 28px color-mix(in srgb, var(--cui-danger) 45%, transparent);
      transform: translateY(-1px);
    }

    .flasharr-btn--success:hover:not(:disabled, [aria-disabled="true"]) {
      opacity: 1;
      color: var(--cui-text-primary);
      box-shadow:
        inset 0 0 0 1px var(--cui-secondary),
        0 0 28px color-mix(in srgb, var(--cui-secondary) 45%, transparent);
      transform: translateY(-1px);
    }

    .flasharr-btn--white:hover:not(:disabled, [aria-disabled="true"]) {
      opacity: 0.92;
      transform: translateY(-1px);
    }
  }

  /* ── States ── */
  .flasharr-btn:active:not(:disabled, [aria-disabled="true"]) {
    transform: translateY(0) scale(0.98);
  }

  .flasharr-btn:disabled,
  .flasharr-btn[aria-disabled="true"] {
    opacity: 0.4;
    cursor: not-allowed;
    transform: none !important;
  }

  .flasharr-btn[aria-busy="true"] .btn-label > :global(svg) {
    display: none;
  }

  /* ── Dot-grid background texture (primary/accented CTAs only) ── */
  .flasharr-btn:not(.flasharr-btn--white):not(.flasharr-btn--ghost):not(
      .flasharr-btn--secondary
    )
    .btn-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      color-mix(
          in srgb,
          var(--btn-accent, var(--cui-primary)) 18%,
          color-mix(in srgb, var(--cui-surface-0) 40%, transparent)
        )
        1px,
      transparent 1px
    );
    background-size: 5px 5px;
    pointer-events: none;
    z-index: 0;
  }

  /* ── Holographic scan shimmer (hover for primary/accented CTAs) ── */
  .flasharr-btn:not(.flasharr-btn--white):not(.flasharr-btn--ghost):not(
      .flasharr-btn--secondary
    )
    .btn-scan {
    position: absolute;
    inset: -2px;
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--btn-accent, var(--cui-primary)) 20%, transparent)
        45%,
      color-mix(in srgb, var(--btn-accent, var(--cui-primary)) 60%, transparent)
        50%,
      color-mix(in srgb, var(--btn-accent, var(--cui-primary)) 20%, transparent)
        55%,
      transparent 100%
    );
    transform: translateX(-100%);
    opacity: 0;
    pointer-events: none;
    z-index: 1;
    transition: opacity 0.3s;
  }

  @media (hover: hover) {
    .flasharr-btn:hover:not(:disabled, [aria-disabled="true"]):not(
        .flasharr-btn--white
      ):not(.flasharr-btn--ghost):not(.flasharr-btn--secondary)
      .btn-scan {
      opacity: 1;
      animation: btn-scan-sweep 3s linear infinite;
    }
  }

  @keyframes btn-scan-sweep {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(200%);
    }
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

  /* ── Inner content row (above dots + scan) ── */
  .btn-inner {
    position: relative;
    z-index: 2;
    display: inline-flex;
    min-width: 0;
    align-items: center;
    justify-content: center;
    gap: inherit;
  }

  .btn-icon-text {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 1.05rem;
    line-height: 1;
  }

  .btn-label {
    line-height: 1.15;
    display: inline-flex;
    min-width: 0;
    align-items: center;
    justify-content: center;
    gap: 0.45rem;
    overflow-wrap: anywhere;
  }
</style>
