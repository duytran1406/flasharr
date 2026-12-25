<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<!-- Lucian UX/UI Prompt #086 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#086 -->
<script lang="ts" module>
  export type PrimaryButtonSize = 'sm' | 'md' | 'lg' | 'xl';
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    /** Click handler (suppressed while disabled / loading) */
    onclick?: (e: MouseEvent) => void;
    /** Canonical camelCase alias for onclick */
    onClick?: (e: MouseEvent) => void;
    /** Accent / border color (any CSS color). Defaults to --cui-primary */
    accent?: string;
    size?: PrimaryButtonSize;
    /** Square 1:1 icon-only button; requires aria-label */
    iconOnly?: boolean;
    disabled?: boolean;
    /** Shows a 3-dot waiting indicator (#086) and blocks clicks */
    loading?: boolean;
    /** Extra CSS class(es) */
    class?: string;
    /** <button type>, ignored when rendered as a link */
    type?: 'button' | 'submit' | 'reset';
    children?: Snippet;
    title?: string;
    'aria-label'?: string;
    'aria-pressed'?: boolean;
    'aria-expanded'?: boolean;
    'aria-haspopup'?: boolean | 'menu' | 'listbox' | 'tree' | 'grid' | 'dialog';
    /** Explicit min-width (any CSS length), e.g. "36px", "180px", "100%" */
    width?: string;
    /** When set, the button renders as an <a> */
    href?: string;
    target?: string;
    rel?: string;
  }

  let {
    onclick,
    onClick,
    accent = 'var(--cui-primary)',
    size = 'md',
    iconOnly = false,
    disabled = false,
    loading = false,
    class: cls = '',
    type = 'button',
    children,
    title,
    'aria-label': ariaLabel,
    'aria-pressed': ariaPressed,
    'aria-expanded': ariaExpanded,
    'aria-haspopup': ariaHaspopup,
    width,
    href,
    target,
    rel,
  }: Props = $props();

  function fireClick(e: MouseEvent) {
    onclick?.(e);
    onClick?.(e);
  }

  function handleLinkClick(e: MouseEvent) {
    if (disabled || loading) e.preventDefault();
    else fireClick(e);
  }
</script>

{#snippet content()}
  <span class="btn-dots" aria-hidden="true"></span>
  <span class="btn-scan" aria-hidden="true"></span>
  <span class="btn-inner">
    {#if loading}
      <span class="u086-dots" aria-hidden="true"><i></i><i></i><i></i></span>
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
    aria-haspopup={ariaHaspopup}
    aria-busy={loading || undefined}
    aria-disabled={disabled || loading}
    tabindex={disabled || loading ? -1 : undefined}
    data-variant="primary"
    class="flasharr-btn flasharr-btn--primary flasharr-btn--{size} {cls}"
    class:flasharr-btn--icon={iconOnly}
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
    aria-pressed={ariaPressed}
    aria-expanded={ariaExpanded}
    aria-haspopup={ariaHaspopup}
    disabled={disabled || loading}
    aria-busy={loading || undefined}
    data-variant="primary"
    class="flasharr-btn flasharr-btn--primary flasharr-btn--{size} {cls}"
    class:flasharr-btn--icon={iconOnly}
    style="--btn-accent: {accent};{width ? ` --btn-width: ${width};` : ''}"
    onclick={!disabled && !loading ? fireClick : undefined}
  >
    {@render content()}
  </button>
{/if}

<style>
  /* Chamfered Obsidian primary CTA evolved from main branch onto --cui-* tokens. */
  .flasharr-btn--primary {
    --action-ink: var(--btn-accent, var(--cui-primary));
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;

    font-family: var(--cui-font-mono);
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    white-space: nowrap;
    text-decoration: none;

    cursor: pointer;
    user-select: none;
    border: 0;
    outline: none;
    border-radius: 0;
    box-sizing: border-box;
    width: var(--btn-width, auto);
    min-width: var(--btn-width, auto);
    opacity: 1;

    color: var(--action-ink);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-surface-1) 92%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-3) 82%, var(--action-ink) 12%) 50%,
      color-mix(in srgb, var(--cui-surface-1) 92%, transparent) 100%
    );
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--action-ink) 78%, transparent);
    filter: drop-shadow(0 0 10px color-mix(in srgb, var(--action-ink) 20%, transparent));
    clip-path: var(--cui-chamfer-md);

    transition:
      box-shadow var(--cui-duration-base) var(--cui-ease-out),
      filter var(--cui-duration-slow) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      transform var(--cui-duration-slow) var(--cui-ease-spring),
      opacity var(--cui-duration-fast) var(--cui-ease-out);
  }

  @media (max-width: 420px) {
    .flasharr-btn--primary {
      white-space: normal;
      text-align: center;
    }
    .flasharr-btn--primary .btn-label {
      line-height: 1.25;
      text-align: center;
    }
  }

  /* ── Sizes ── */
  .flasharr-btn--sm {
    font-size: 0.75rem;
    min-height: 32px;
    padding: 0 var(--cui-space-sm);
    gap: var(--cui-space-xxs);
  }
  .flasharr-btn--md {
    font-size: 0.8125rem;
    min-height: var(--cui-control-height);
    padding: 0 var(--cui-space-md);
    gap: var(--cui-space-xs);
  }
  .flasharr-btn--lg {
    font-size: 0.875rem;
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-lg);
    gap: var(--cui-space-xs);
  }
  .flasharr-btn--xl {
    font-size: 0.9375rem;
    min-height: 48px;
    padding: 0 var(--cui-space-xl);
    gap: var(--cui-space-sm);
  }

  .flasharr-btn--icon {
    padding: 0;
    aspect-ratio: 1;
  }
  .flasharr-btn--icon.flasharr-btn--sm {
    width: 32px;
    min-width: 32px;
  }
  .flasharr-btn--icon.flasharr-btn--md {
    width: var(--cui-control-height);
    min-width: var(--cui-control-height);
  }
  .flasharr-btn--icon.flasharr-btn--lg {
    width: var(--cui-touch-min);
    min-width: var(--cui-touch-min);
  }
  .flasharr-btn--icon.flasharr-btn--xl {
    width: 48px;
    min-width: 48px;
  }

  @media (pointer: coarse) {
    .flasharr-btn--sm,
    .flasharr-btn--md {
      min-height: var(--cui-touch-min);
    }
    .flasharr-btn--icon.flasharr-btn--sm,
    .flasharr-btn--icon.flasharr-btn--md {
      width: var(--cui-touch-min);
      min-width: var(--cui-touch-min);
    }
  }

  /* ── Hover / focus / press / disabled ── */
  @media (hover: hover) and (pointer: fine) {
    .flasharr-btn--primary:hover:not(:disabled, [aria-disabled='true']) {
      color: var(--cui-text-primary);
      box-shadow: inset 0 0 0 1px var(--cui-text-primary);
      filter: drop-shadow(0 0 18px color-mix(in srgb, var(--action-ink) 45%, transparent));
      transform: translateY(-2px);
    }
    .flasharr-btn--primary:hover:not(:disabled, [aria-disabled='true']) .btn-scan {
      opacity: 1;
      animation: btn-scan-sweep 3s linear infinite;
    }
  }

  .flasharr-btn--primary:focus-visible {
    outline: none;
    box-shadow:
      inset 0 0 0 2px var(--cui-text-primary),
      inset 0 0 0 4px var(--cui-surface-0);
  }

  @media (forced-colors: active) {
    .flasharr-btn--primary:focus-visible {
      outline: 2px solid Highlight;
      outline-offset: 2px;
    }
  }

  .flasharr-btn--primary:active:not(:disabled, [aria-disabled='true']) {
    transform: translateY(0) scale(0.96);
  }
  .flasharr-btn--icon:active:not(:disabled, [aria-disabled='true']) {
    transform: scale(0.92);
  }

  .flasharr-btn--primary:disabled,
  .flasharr-btn--primary[aria-disabled='true'] {
    opacity: 0.4;
    cursor: not-allowed;
    filter: none;
    transform: none;
  }

  /* ── Dot-grid micro-texture ── */
  .btn-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      color-mix(in srgb, var(--action-ink) 22%, color-mix(in srgb, var(--cui-surface-0) 40%, transparent))
        1px,
      transparent 1px
    );
    background-size: 5px 5px;
    pointer-events: none;
    z-index: 0;
  }

  /* ── Holographic scan shimmer ── */
  .btn-scan {
    position: absolute;
    inset: -2px;
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--action-ink) 20%, transparent) 45%,
      color-mix(in srgb, var(--action-ink) 60%, transparent) 50%,
      color-mix(in srgb, var(--action-ink) 20%, transparent) 55%,
      transparent 100%
    );
    transform: translateX(-100%);
    opacity: 0;
    pointer-events: none;
    z-index: 1;
    transition: opacity var(--cui-duration-slow) var(--cui-ease-out);
  }

  @keyframes btn-scan-sweep {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(200%);
    }
  }

  /* ── Loading dots (#086) ── */
  .flasharr-btn--primary[aria-busy='true'] {
    cursor: progress;
    opacity: 1;
  }
  .flasharr-btn--primary[aria-busy='true'] .btn-label > :global(svg) {
    display: none;
  }
  .u086-dots {
    display: inline-flex;
    gap: 2px;
    flex: none;
  }
  .u086-dots i {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: currentColor;
  }
  @media (prefers-reduced-motion: no-preference) {
    .u086-dots i {
      animation: u086-b 1.1s ease-in-out infinite;
    }
    .u086-dots i:nth-child(2) {
      animation-delay: 0.15s;
    }
    .u086-dots i:nth-child(3) {
      animation-delay: 0.3s;
    }
  }
  @keyframes u086-b {
    0%,
    60%,
    100% {
      transform: none;
      opacity: 0.45;
    }
    30% {
      transform: translateY(-5px);
      opacity: 1;
    }
  }

  /* ── Inner content row ── */
  .btn-inner {
    position: relative;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
    gap: inherit;
  }

  .btn-label {
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xs);
  }

  .btn-label > :global(svg) {
    flex-shrink: 0;
    display: block;
  }

  @media (prefers-reduced-motion: reduce) {
    .flasharr-btn--primary:hover:not(:disabled, [aria-disabled='true']),
    .flasharr-btn--primary:active:not(:disabled, [aria-disabled='true']),
    .flasharr-btn--icon:active:not(:disabled, [aria-disabled='true']) {
      transform: none;
    }
    .flasharr-btn--primary:hover:not(:disabled, [aria-disabled='true']) .btn-scan {
      animation: none;
      opacity: 0;
    }
  }
</style>
