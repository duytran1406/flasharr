<script lang="ts" module>
  export type BadgeTone =
    | 'neutral'
    | 'primary'
    | 'secondary'
    | 'success'
    | 'warning'
    | 'danger'
    | 'info'
    | 'accent'
    | 'gold';

  export type BadgeAppearance = 'tinted' | 'solid' | 'dot';

  /** Legacy variant union retained as a thin compatibility map during migration. */
  export type BadgeVariant =
    | 'default'
    | 'primary'
    | 'secondary'
    | 'success'
    | 'warning'
    | 'danger'
    | 'info'
    | 'accent'
    | 'gold'
    | 'purple'
    | 'orange'
    | 'grey'
    | 'quality'
    | 'source'
    | 'language'
    | 'episode'
    | 'status'
    | 'vip'
    | 'free'
    | 'best'
    | 'smart'
    | 'downloaded'
    | 'count'
    | 'hdr'
    | 'dv';

  export type BadgeSize = 'xs' | 'sm' | 'md';
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    /** Canonical semantic tone (preferred over legacy variant). */
    tone?: BadgeTone;
    /** Visual treatment: tinted (default), solid fill, or inline status dot. */
    appearance?: BadgeAppearance;
    /** Legacy alias mapped cleanly onto tone + mono. */
    variant?: BadgeVariant;
    size?: BadgeSize;
    /** Use monospace tabular numerals (counts, codes, scores). */
    mono?: boolean;
    /** Render a leading 5px status dot. */
    dot?: boolean;
    /** Legacy alias: when false, shows leading dot. */
    noDot?: boolean;
    /** Plain-text label (ignored when children are passed) */
    text?: string;
    /** Override the tone color with any CSS color */
    color?: string;
    class?: string;
    title?: string;
    children?: Snippet;
  }

  let {
    tone,
    appearance = 'tinted',
    variant = 'default',
    size = 'sm',
    mono,
    dot,
    noDot = true,
    text,
    color,
    class: cls = '',
    title,
    children,
  }: Props = $props();

  const LEGACY_TO_TONE: Record<BadgeVariant, BadgeTone> = {
    default: 'neutral',
    source: 'neutral',
    status: 'neutral',
    count: 'neutral',
    grey: 'neutral',
    free: 'neutral',
    primary: 'primary',
    quality: 'primary',
    secondary: 'secondary',
    success: 'success',
    downloaded: 'success',
    warning: 'warning',
    orange: 'warning',
    danger: 'danger',
    info: 'info',
    accent: 'accent',
    purple: 'accent',
    language: 'accent',
    episode: 'accent',
    smart: 'accent',
    hdr: 'accent',
    gold: 'gold',
    vip: 'gold',
    best: 'gold',
    dv: 'gold',
  };

  const MONO_LEGACY = new Set<BadgeVariant>(['quality', 'episode', 'count', 'hdr', 'dv']);

  const TONE_COLORS: Record<BadgeTone, string> = {
    neutral: 'var(--cui-text-secondary)',
    primary: 'var(--cui-primary)',
    secondary: 'var(--cui-secondary)',
    success: 'var(--cui-success)',
    warning: 'var(--cui-warning)',
    danger: 'var(--cui-danger)',
    info: 'var(--cui-info)',
    accent: 'var(--cui-accent)',
    gold: 'var(--cui-gold)',
  };

  const resolvedTone = $derived<BadgeTone>(tone ?? LEGACY_TO_TONE[variant] ?? 'neutral');
  const resolvedMono = $derived(mono ?? MONO_LEGACY.has(variant));
  const showDot = $derived(appearance === 'dot' || dot === true || !noDot);
  const badgeColor = $derived(color || TONE_COLORS[resolvedTone]);
  const badgeBg = $derived(
    color
      ? `color-mix(in srgb, ${color} 10%, transparent)`
      : resolvedTone === 'neutral'
        ? 'var(--cui-surface-hover)'
        : `var(--cui-tone-${resolvedTone}-bg)`,
  );
  const badgeBorder = $derived(
    color
      ? `color-mix(in srgb, ${color} 32%, var(--cui-glass-border))`
      : resolvedTone === 'neutral'
        ? 'var(--cui-glass-border)'
        : `var(--cui-tone-${resolvedTone}-border)`,
  );
  const badgeFg = $derived(
    color
      ? color
      : resolvedTone === 'neutral'
        ? 'var(--cui-text-secondary)'
        : `var(--cui-tone-${resolvedTone}-fg)`,
  );
</script>

<span
  class="badge badge--{size} badge--{appearance} {cls}"
  class:badge--mono={resolvedMono}
  class:badge--neutral={resolvedTone === 'neutral'}
  data-tone={resolvedTone}
  data-appearance={appearance}
  data-variant={variant}
  style="--badge-color: {badgeColor}; --badge-bg: {badgeBg}; --badge-border: {badgeBorder}; --badge-fg: {badgeFg};"
  {title}
>
  {#if showDot}
    <span class="badge-dot" aria-hidden="true"></span>
  {/if}
  {#if children}
    {@render children()}
  {:else if text}
    {text}
  {/if}
</span>

<style>
  /* Sci-fi Obsidian chamfered signal badge (Level 1/2 semantic state indicator). */
  .badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xxs);
    width: fit-content;
    border: 1px solid var(--badge-border);
    clip-path: polygon(
      3px 0,
      calc(100% - 3px) 0,
      100% 3px,
      100% calc(100% - 3px),
      calc(100% - 3px) 100%,
      3px 100%,
      0 calc(100% - 3px),
      0 3px
    );
    background: var(--badge-bg);
    color: var(--badge-fg);
    font-family: var(--cui-font-mono);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.06em;
    line-height: 1;
    text-transform: uppercase;
    white-space: nowrap;
    vertical-align: middle;
  }

  .badge > :global(svg) {
    flex-shrink: 0;
    display: block;
  }

  .badge--neutral {
    background: var(--cui-surface-hover);
    border-color: var(--cui-glass-border);
    color: var(--cui-text-secondary);
  }

  .badge--solid {
    background: var(--badge-color);
    border-color: var(--badge-color);
    color: var(--cui-on-primary);
  }
  .badge--solid.badge--neutral {
    background: var(--cui-surface-3);
    border-color: var(--cui-line-strong);
    color: var(--cui-text-primary);
  }

  .badge--dot {
    background: transparent;
    border-color: transparent;
    padding-inline: 0;
    clip-path: none;
  }

  .badge--mono {
    font-family: var(--cui-font-mono);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
  }

  .badge--xs {
    padding: 3px 6px;
    font-size: 0.625rem;
  }
  .badge--sm {
    padding: 4px 8px;
    font-size: 0.6875rem;
  }
  .badge--md {
    padding: 5px 10px;
    font-size: 0.75rem;
  }

  .badge--dot.badge--xs,
  .badge--dot.badge--sm,
  .badge--dot.badge--md {
    padding: 0;
  }

  .badge-dot {
    width: 5px;
    height: 5px;
    flex: none;
    border-radius: var(--cui-radius-full);
    background: currentColor;
    box-shadow: 0 0 6px color-mix(in srgb, currentColor 65%, transparent);
  }
</style>
