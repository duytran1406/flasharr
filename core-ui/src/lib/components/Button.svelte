<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<!-- Lucian UX/UI Prompt #086 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#086 -->
<script lang="ts" module>
  export type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger';
  export type ButtonSize = 'sm' | 'md' | 'lg' | 'xl';
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import PrimaryButton from './PrimaryButton.svelte';

  interface Props {
    /** Click handler (suppressed while disabled / loading) */
    onclick?: (e: MouseEvent) => void;
    /** Canonical camelCase alias for onclick */
    onClick?: (e: MouseEvent) => void;
    /** Accent / border color (any CSS color). Defaults to --cui-primary */
    accent?: string;
    variant?: ButtonVariant;
    size?: ButtonSize;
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
    variant = 'primary',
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
  <span class="btn-inner">
    {#if loading}
      <span class="u086-dots" aria-hidden="true"><i></i><i></i><i></i></span>
    {/if}
    {#if children}
      <span class="btn-label">{@render children()}</span>
    {/if}
  </span>
{/snippet}

{#if variant === 'primary'}
  <PrimaryButton
    {onclick}
    {onClick}
    {accent}
    {size}
    {iconOnly}
    {disabled}
    {loading}
    class={cls}
    {type}
    {title}
    aria-label={ariaLabel}
    aria-pressed={ariaPressed}
    aria-expanded={ariaExpanded}
    aria-haspopup={ariaHaspopup}
    {width}
    {href}
    {target}
    {rel}
  >
    {@render children?.()}
  </PrimaryButton>
{:else if href}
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
    data-variant={variant}
    class="flasharr-btn flasharr-btn--{variant} flasharr-btn--{size} {cls}"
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
    data-variant={variant}
    class="flasharr-btn flasharr-btn--{variant} flasharr-btn--{size} {cls}"
    class:flasharr-btn--icon={iconOnly}
    style="--btn-accent: {accent};{width ? ` --btn-width: ${width};` : ''}"
    onclick={!disabled && !loading ? fireClick : undefined}
  >
    {@render content()}
  </button>
{/if}

<style>
  /* Fast press, spring release (#416). Keep hit areas independent of visual size. */
  .flasharr-btn {
    --btn-edge: transparent;
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;

    font-family: var(--cui-font-body);
    font-weight: 600;
    white-space: nowrap;
    text-decoration: none;

    cursor: pointer;
    user-select: none;
    border-width: 1px;
    border-style: solid;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    box-sizing: border-box;
    width: var(--btn-width, auto);
    min-width: var(--btn-width, auto);

    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      box-shadow var(--cui-duration-slow) var(--cui-ease-out),
      transform var(--cui-duration-slow) var(--cui-ease-spring);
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
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  /* ── Sizes (control-height rhythm) ── */
  .flasharr-btn--sm {
    font-size: 0.8125rem;
    min-height: 32px;
    padding: 0 var(--cui-space-sm);
    gap: var(--cui-space-xxs);
  }
  .flasharr-btn--md {
    font-size: var(--cui-text-sm);
    min-height: var(--cui-control-height);
    padding: 0 var(--cui-space-md);
    gap: var(--cui-space-xs);
  }
  .flasharr-btn--lg {
    font-size: var(--cui-text-sm);
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-lg);
    gap: var(--cui-space-xs);
    clip-path: var(--cui-chamfer-md);
  }
  .flasharr-btn--xl {
    font-size: var(--cui-text-base);
    min-height: 48px;
    padding: 0 var(--cui-space-xl);
    gap: var(--cui-space-sm);
    clip-path: var(--cui-chamfer-md);
  }

  .flasharr-btn--icon {
    padding: 0;
    aspect-ratio: 1;
  }
  .flasharr-btn--icon.flasharr-btn--sm {
    width: 32px;
    min-width: 32px;
    clip-path: var(--cui-chamfer-xs);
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

  /* ── Ghost / secondary ── */
  .flasharr-btn--ghost {
    background: transparent;
    border-color: transparent;
    color: var(--cui-text-secondary);
  }
  @media (hover: hover) {
    .flasharr-btn--ghost:hover:not(:disabled, [aria-disabled='true']) {
      background: var(--cui-control-hover);
      color: var(--cui-text-primary);
    }
  }

  .flasharr-btn--secondary {
    --btn-edge: var(--cui-control-border);
    background:
      linear-gradient(135deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-bg);
    background-origin: border-box;
    border-color: var(--btn-edge);
    color: var(--cui-text-primary);
  }
  .flasharr-btn--secondary.flasharr-btn--lg,
  .flasharr-btn--secondary.flasharr-btn--xl {
    background:
      linear-gradient(135deg, var(--btn-edge) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--btn-edge) 0 7px, transparent 7.3px),
      var(--cui-control-bg);
    background-origin: border-box;
  }
  .flasharr-btn--secondary.flasharr-btn--icon.flasharr-btn--sm {
    background:
      linear-gradient(135deg, var(--btn-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--btn-edge) 0 4px, transparent 4.3px),
      var(--cui-control-bg);
    background-origin: border-box;
  }
  @media (hover: hover) {
    .flasharr-btn--secondary:hover:not(:disabled, [aria-disabled='true']) {
      --btn-edge: var(--cui-line-strong);
      background:
        linear-gradient(135deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
        linear-gradient(315deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
        var(--cui-control-hover);
      background-origin: border-box;
      border-color: var(--btn-edge);
    }
    .flasharr-btn--secondary:is(.flasharr-btn--lg, .flasharr-btn--xl):hover:not(
        :disabled,
        [aria-disabled='true']
      ) {
      background:
        linear-gradient(135deg, var(--btn-edge) 0 7px, transparent 7.3px),
        linear-gradient(315deg, var(--btn-edge) 0 7px, transparent 7.3px),
        var(--cui-control-hover);
      background-origin: border-box;
    }
    .flasharr-btn--secondary.flasharr-btn--icon.flasharr-btn--sm:hover:not(
        :disabled,
        [aria-disabled='true']
      ) {
      background:
        linear-gradient(135deg, var(--btn-edge) 0 4px, transparent 4.3px),
        linear-gradient(315deg, var(--btn-edge) 0 4px, transparent 4.3px),
        var(--cui-control-hover);
      background-origin: border-box;
    }
  }

  /* ── Danger: tinted fill, triad tokens ── */
  .flasharr-btn--danger {
    --btn-edge: var(--cui-tone-danger-border);
    background:
      linear-gradient(135deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
      var(--cui-tone-danger-bg);
    background-origin: border-box;
    border-color: var(--btn-edge);
    color: var(--cui-tone-danger-fg);
  }
  .flasharr-btn--danger.flasharr-btn--lg,
  .flasharr-btn--danger.flasharr-btn--xl {
    background:
      linear-gradient(135deg, var(--btn-edge) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--btn-edge) 0 7px, transparent 7.3px),
      var(--cui-tone-danger-bg);
    background-origin: border-box;
  }
  .flasharr-btn--danger.flasharr-btn--icon.flasharr-btn--sm {
    background:
      linear-gradient(135deg, var(--btn-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--btn-edge) 0 4px, transparent 4.3px),
      var(--cui-tone-danger-bg);
    background-origin: border-box;
  }
  @media (hover: hover) {
    .flasharr-btn--danger:hover:not(:disabled, [aria-disabled='true']) {
      --btn-edge: var(--cui-danger);
      background:
        linear-gradient(135deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
        linear-gradient(315deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
        color-mix(in srgb, var(--cui-danger) 24%, transparent);
      background-origin: border-box;
      border-color: var(--btn-edge);
    }
    .flasharr-btn--danger:is(.flasharr-btn--lg, .flasharr-btn--xl):hover:not(
        :disabled,
        [aria-disabled='true']
      ) {
      background:
        linear-gradient(135deg, var(--btn-edge) 0 7px, transparent 7.3px),
        linear-gradient(315deg, var(--btn-edge) 0 7px, transparent 7.3px),
        color-mix(in srgb, var(--cui-danger) 24%, transparent);
      background-origin: border-box;
    }
    .flasharr-btn--danger.flasharr-btn--icon.flasharr-btn--sm:hover:not(
        :disabled,
        [aria-disabled='true']
      ) {
      background:
        linear-gradient(135deg, var(--btn-edge) 0 4px, transparent 4.3px),
        linear-gradient(315deg, var(--btn-edge) 0 4px, transparent 4.3px),
        color-mix(in srgb, var(--cui-danger) 24%, transparent);
      background-origin: border-box;
    }
  }

  /* ── States ── */
  .flasharr-btn:active:not(:disabled, [aria-disabled='true']) {
    transform: scale(0.94);
  }
  .flasharr-btn--icon:active:not(:disabled, [aria-disabled='true']) {
    transform: scale(0.9);
  }

  .flasharr-btn:disabled,
  .flasharr-btn[aria-disabled='true'] {
    opacity: 0.4;
    cursor: not-allowed;
    transform: none;
  }

  .flasharr-btn[aria-busy='true'] .btn-label > :global(svg) {
    display: none;
  }

  /* #086 waiting dots only while an action is in flight. */
  .flasharr-btn[aria-busy='true'] {
    cursor: progress;
    opacity: 1;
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
  @media (prefers-reduced-motion: reduce) {
    .flasharr-btn:active:not(:disabled, [aria-disabled='true']) {
      transform: none;
    }
  }

  /* ── Inner content row ── */
  .btn-inner {
    position: relative;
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
</style>
