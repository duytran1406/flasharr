<!-- Lucian UX/UI Prompt #049 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#049 -->
<script lang="ts" module>
  export type MediaCardAspect = 'poster' | 'banner';
  export type MediaCardDensity = 'default' | 'compact' | 'list';
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import Badge, { type BadgeTone, type BadgeVariant } from './Badge.svelte';
  import Tag from './Tag.svelte';

  interface Props {
    title: string;
    posterUrl?: string | null;
    backdropUrl?: string | null;
    fallbackPosterUrl?: string;
    fallbackBackdropUrl?: string;
    aspect?: MediaCardAspect;
    density?: MediaCardDensity;
    href?: string;
    onClick?: (e: MouseEvent) => void;
    /** Accessible label override for primary hit target. */
    ariaLabel?: string;
    /** Lifecycle strip color & optional status label. */
    status?: { label: string; color: string; tone?: BadgeTone };
    /** Optional episode / collection coverage line. */
    coverage?: { owned: number; total: number; label: string; percent?: number };
    year?: string | number | null;
    rating?: number | null;
    mediaType?: string;
    metadata?: string;
    overview?: string;
    /** Optional top-left badge slot. */
    topBadge?: { text: string; tone?: BadgeTone; variant?: BadgeVariant; color?: string };
    /** Up to 2 concise footer metadata tags (e.g. resolution/source). */
    footerTags?: string[];
    /** Suppress lift on tightly clipped horizontal rails. */
    disableExpansion?: boolean;
    /** External hover highlight (e.g. keyboard shelf focus). */
    isHovered?: boolean;
    /** Optional top-right action slot (use .cui-icon-button). */
    actions?: Snippet;
    /** Optional extra slot inside list view. */
    listExtra?: Snippet;
    /** Optional placeholder icon snippet for missing artwork. */
    placeholder?: Snippet;
    class?: string;
  }

  let {
    title,
    posterUrl = null,
    backdropUrl = null,
    fallbackPosterUrl = '/images/placeholder-poster.svg',
    fallbackBackdropUrl = '/images/placeholder-banner.png',
    aspect = 'poster',
    density = 'default',
    href,
    onClick,
    ariaLabel,
    status,
    coverage,
    year = null,
    rating = null,
    mediaType,
    metadata,
    overview = '',
    topBadge,
    footerTags = [],
    disableExpansion = false,
    isHovered = false,
    actions,
    listExtra,
    placeholder,
    class: cls = '',
  }: Props = $props();

  let loaded = $state(false);
  let failedSrc = $state<string>();
  let imgEl = $state<HTMLImageElement | null>(null);
  let prevSrc = '';

  const primaryArt = $derived(
    aspect === 'banner'
      ? backdropUrl || posterUrl || fallbackBackdropUrl
      : posterUrl || fallbackPosterUrl,
  );

  const displaySrc = $derived(
    failedSrc === primaryArt
      ? aspect === 'banner'
        ? fallbackBackdropUrl
        : fallbackPosterUrl
      : primaryArt,
  );

  $effect(() => {
    const src = displaySrc;
    if (src !== prevSrc) {
      prevSrc = src;
      loaded = Boolean(imgEl?.complete && imgEl.naturalWidth > 0);
    } else if (imgEl?.complete && imgEl.naturalWidth > 0) {
      loaded = true;
    }
  });

  const hasCoverageBar = $derived(Boolean(coverage && coverage.total > 0));
  const coveragePercent = $derived.by(() => {
    if (!coverage || coverage.total <= 0) return 0;
    if (typeof coverage.percent === 'number' && Number.isFinite(coverage.percent)) {
      return Math.min(100, Math.max(0, coverage.percent));
    }
    return Math.min(100, Math.max(0, Math.round((coverage.owned / coverage.total) * 100)));
  });
  const progressBarColor = $derived(status?.color ?? 'var(--cui-primary)');

  const label = $derived(
    ariaLabel ??
      `${title}${year ? ` (${year})` : ''}${status?.label ? ` · ${status.label}` : ''}${coverage ? ` · ${coverage.owned}/${coverage.total} ${coverage.label}` : ''}`,
  );
</script>

{#if density === 'list'}
  <div class="cui-media-list {cls}" role="group" aria-label={title}>
    {#if status}
      <span class="cui-status-strip" style:background={status.color} title={status.label}></span>
    {/if}
    {#if onClick}
      <button type="button" class="cui-list-hit" aria-label={label} onclick={onClick}></button>
    {:else if href}
      <a {href} class="cui-list-hit" aria-label={label}></a>
    {/if}
    <div class="cui-list-poster">
      {#if posterUrl && failedSrc !== posterUrl}
        <img
          src={posterUrl}
          alt=""
          loading="lazy"
          decoding="async"
          onerror={() => (failedSrc = posterUrl ?? undefined)}
        />
      {:else if placeholder}
        <div class="cui-list-placeholder" aria-hidden="true">{@render placeholder()}</div>
      {:else}
        <img src={fallbackPosterUrl} alt="" loading="lazy" decoding="async" />
      {/if}
    </div>
    <div class="cui-list-info">
      <div class="cui-list-title" {title}>{title}</div>
      <div class="cui-list-meta">
        {#if year}<span>{year}</span>{/if}
        {#if coverage}
          {#if year}<span>·</span>{/if}
          <span class="cui-mono">{coverage.owned}/{coverage.total}</span>
        {/if}
        {#if metadata}
          <span>·</span>
          <span class="cui-mono">{metadata}</span>
        {/if}
      </div>
      {#if status}
        <div class="cui-list-status">{status.label}</div>
      {/if}
      {#if listExtra}
        <div class="cui-list-extra">{@render listExtra()}</div>
      {/if}
      {#if footerTags.length > 0}
        <div class="cui-list-tags">
          {#each footerTags.slice(0, 2) as tag (tag)}
            <Tag label={tag} variant="format" size="xs" />
          {/each}
        </div>
      {/if}
    </div>
    {#if actions}
      <div class="cui-list-actions">{@render actions()}</div>
    {/if}
  </div>
{:else}
  <div
    class="cui-media-card mode-{aspect} density-{density} {cls}"
    class:is-hovered={isHovered}
    class:disable-expansion={disableExpansion}
    role="group"
    aria-label={title}
  >
    <div class="cui-mc-inner">
      {#if onClick}
        <button type="button" class="cui-mc-hit" {title} aria-label={label} onclick={onClick}></button>
      {:else if href}
        <a {href} class="cui-mc-hit" {title} aria-label={label}></a>
      {/if}

      <div class="cui-mc-media">
        {#if status && !hasCoverageBar}
          <span class="cui-status-strip" style:background={status.color} title={status.label}></span>
        {/if}
        <img
          bind:this={imgEl}
          src={displaySrc}
          alt=""
          loading="lazy"
          decoding="async"
          class:loaded
          onload={() => (loaded = true)}
          onerror={() => (failedSrc = primaryArt)}
        />
        <div class="cui-mc-shine" aria-hidden="true"></div>
      </div>

      {#if topBadge}
        <div class="cui-mc-badge">
          <Badge
            text={topBadge.text}
            tone={topBadge.tone}
            variant={topBadge.variant}
            color={topBadge.color}
            size="xs"
          />
        </div>
      {/if}

      <div class="cui-mc-overlay">
        <div class="cui-mc-main">
          <div class="cui-mc-title-row">
            <h3 class="cui-mc-title">{title}</h3>
            {#if year}
              <span class="cui-mc-year">{year}</span>
            {/if}
          </div>
          <div class="cui-mc-stats">
            {#if metadata}
              <span class="cui-mc-stat" title={metadata}>{metadata}</span>
            {:else if rating !== null && rating !== undefined}
              <span class="cui-mc-stat cui-mc-rating">
                <svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                  <path d="m12 2 3.1 6.3 6.9 1-5 4.9 1.2 6.8L12 17.8 5.8 21 7 14.2l-5-4.9 6.9-1L12 2Z" />
                </svg>
                {rating.toFixed(1)}
              </span>
            {/if}
            {#if mediaType}
              <Tag label={mediaType.toUpperCase()} variant="media" size="xs" />
            {/if}
          </div>
          {#if hasCoverageBar && coverage}
            <div
              class="cui-mc-progress"
              title="{status?.label ? `${status.label} · ` : ''}{coverage.owned}/{coverage.total} {coverage.label}"
              aria-label="{status?.label ? `${status.label}, ` : ''}{coverage.owned} of {coverage.total} {coverage.label} ({coveragePercent}%)"
            >
              <div class="cui-mc-progress-track">
                <div
                  class="cui-mc-progress-fill"
                  style:width="{coveragePercent}%"
                  style:background={progressBarColor}
                ></div>
              </div>
              <span class="cui-mc-progress-count" style:color={progressBarColor}>
                {coverage.owned}/{coverage.total}
              </span>
            </div>
          {/if}
          {#if footerTags.length > 0}
            <div class="cui-mc-tags">
              {#each footerTags.slice(0, 2) as tag (tag)}
                <Tag label={tag} variant="format" size="xs" />
              {/each}
            </div>
          {/if}
        </div>

        {#if overview && density !== 'compact'}
          <div class="cui-mc-expand">
            <p class="cui-mc-overview" class:clamp-2={aspect === 'banner'}>{overview}</p>
          </div>
        {/if}
      </div>

      {#if actions}
        <div class="cui-mc-actions">{@render actions()}</div>
      {/if}
    </div>
  </div>
{/if}

<style>
  /* Unified MediaCard — 8px radius & cyan hover border/glow parity with .toggle-btn / FilterPill. */
  .cui-media-card {
    --card-radius: var(--cui-control-radius-inner);
    --card-border-idle: var(--cui-glass-border);
    --card-border-active: var(--cui-border-accent-hover);
    --card-glow-active: var(--cui-control-glow);

    position: relative;
    width: 100%;
    aspect-ratio: 2 / 3;
    container-type: inline-size;
    border-radius: var(--card-radius);
    background: var(--cui-surface-2);
    z-index: var(--cui-z-base);
    transition: transform var(--cui-duration-slow) var(--cui-ease-spring);
  }
  .cui-media-card.mode-banner {
    aspect-ratio: 16 / 9;
  }
  .cui-media-card.density-compact {
    width: calc(var(--card-h, 240px) * 2 / 3);
  }

  .cui-mc-inner {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: var(--card-radius);
    border: 1px solid var(--card-border-idle);
    box-shadow: 0 10px 28px -8px var(--cui-shadow-color);
    isolation: isolate;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      box-shadow var(--cui-duration-base) var(--cui-ease-out);
  }

  .cui-media-card.is-hovered .cui-mc-inner,
  .cui-media-card:focus-within .cui-mc-inner {
    border-color: var(--card-border-active);
    box-shadow: var(--card-glow-active);
  }
  @media (hover: hover) and (pointer: fine) {
    .cui-media-card:not(.disable-expansion):hover {
      transform: translateY(-4px);
      z-index: var(--cui-z-raised);
    }
    .cui-media-card:hover .cui-mc-inner {
      border-color: var(--card-border-active);
      box-shadow: var(--card-glow-active);
    }
    .cui-media-card:hover .cui-mc-media img {
      transform: scale(1.06);
    }
    .cui-media-card:hover .cui-mc-shine {
      left: 150%;
    }
    .cui-media-card:hover .cui-mc-expand {
      max-height: 140px;
      opacity: 1;
      margin-top: var(--cui-space-xs);
    }
  }

  .cui-mc-hit {
    position: absolute;
    inset: 0;
    z-index: 4;
    border: 0;
    padding: 0;
    border-radius: inherit;
    background: transparent;
    cursor: pointer;
  }
  .cui-mc-hit:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 3px;
  }

  .cui-mc-media {
    position: absolute;
    inset: 0;
    z-index: 1;
    overflow: hidden;
    border-radius: var(--card-radius);
    background: var(--cui-surface-2);
  }
  .cui-mc-media img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition:
      transform 0.6s var(--cui-ease-out),
      opacity var(--cui-duration-fast) var(--cui-ease-out);
  }
  .cui-mc-media img.loaded {
    opacity: 1;
  }

  .cui-status-strip {
    position: absolute;
    inset: 0 0 auto 0;
    height: 4px;
    z-index: 3;
    overflow: visible;
    box-shadow: 0 1px 6px var(--cui-p-black-35);
  }
  .cui-status-strip::after {
    content: '';
    position: absolute;
    inset: -2px 0 0;
    background: inherit;
    opacity: 0.55;
    filter: blur(6px);
    z-index: -1;
    pointer-events: none;
  }

  .cui-mc-shine {
    position: absolute;
    top: 0;
    left: -100%;
    width: 50%;
    height: 100%;
    background: linear-gradient(to right, transparent, var(--cui-p-white-8), transparent);
    transform: skew(-25deg);
    transition: left 0.7s var(--cui-ease-out);
    pointer-events: none;
    z-index: 2;
  }

  .cui-mc-badge {
    position: absolute;
    top: var(--cui-space-sm);
    left: var(--cui-space-sm);
    z-index: 5;
  }

  .cui-mc-actions {
    position: absolute;
    top: var(--cui-space-sm);
    right: var(--cui-space-sm);
    z-index: 5;
    display: flex;
    gap: var(--cui-space-xxs);
  }

  .cui-mc-overlay {
    position: absolute;
    inset: 0;
    z-index: 2;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    overflow: hidden;
    padding: var(--cui-space-md);
    border-radius: var(--card-radius);
    background: linear-gradient(
      to top,
      var(--cui-surface-0) 0%,
      color-mix(in srgb, var(--cui-surface-0) 76%, transparent) 36%,
      color-mix(in srgb, var(--cui-surface-0) 18%, transparent) 66%,
      transparent 100%
    );
    pointer-events: none;
  }

  .cui-mc-title-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    margin-bottom: var(--cui-space-xxs);
  }
  .cui-mc-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    line-height: 1.2;
    color: var(--cui-text-primary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
    text-wrap: pretty;
    text-shadow: 0 2px 4px var(--cui-p-black-50);
  }
  .cui-mc-year {
    flex-shrink: 0;
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .cui-mc-stats {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .cui-mc-stat {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  .cui-mc-rating {
    color: var(--cui-gold);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .cui-mc-progress {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
  }
  .cui-mc-progress-track {
    flex: 1;
    height: 4px;
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-surface-0) 72%, var(--cui-p-white-12));
    box-shadow: inset 0 0 0 1px var(--cui-p-white-8);
    overflow: hidden;
  }
  .cui-mc-progress-fill {
    height: 100%;
    min-width: 0;
    border-radius: inherit;
    transition: width var(--cui-duration-slow) var(--cui-ease-out);
  }
  .cui-mc-progress-count {
    flex: none;
    font-family: var(--cui-font-mono);
    font-size: 0.6875rem;
    font-weight: 700;
    line-height: 1;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    text-shadow: 0 1px 3px var(--cui-p-black-50);
  }
  .cui-mc-tags {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
    margin-top: var(--cui-space-xxs);
  }

  .cui-mc-expand {
    max-height: 0;
    overflow: hidden;
    opacity: 0;
    transition:
      max-height var(--cui-duration-slow) var(--cui-ease-out),
      opacity var(--cui-duration-base) var(--cui-ease-out),
      margin-top var(--cui-duration-base) var(--cui-ease-out);
  }
  .cui-mc-hit:focus-visible ~ .cui-mc-overlay .cui-mc-expand,
  .cui-mc-inner:focus-within .cui-mc-expand {
    max-height: 140px;
    opacity: 1;
    margin-top: var(--cui-space-xs);
  }
  .cui-mc-overview {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .cui-mc-overview.clamp-2 {
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  /* ── List density (Library list row) ── */
  .cui-media-list {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--cui-space-md);
    padding: var(--cui-space-xs) var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .cui-media-list:hover {
      background: var(--cui-surface-hover);
    }
  }
  .cui-list-hit {
    position: absolute;
    inset: 0;
    z-index: 1;
    border: 0;
    background: transparent;
    cursor: pointer;
  }
  .cui-list-hit:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: -2px;
  }
  .cui-list-poster {
    width: 40px;
    aspect-ratio: 2 / 3;
    flex: none;
    overflow: hidden;
    border-radius: var(--cui-radius-badge);
    background: var(--cui-surface-2);
  }
  .cui-list-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .cui-list-placeholder {
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--cui-text-tertiary);
  }
  .cui-list-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cui-list-title {
    font-family: var(--cui-font-heading);
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .cui-list-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xxs);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .cui-list-status {
    font-size: var(--cui-text-xs);
    font-weight: 500;
    color: var(--cui-text-primary);
  }
  .cui-list-extra,
  .cui-list-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
    margin-top: 2px;
  }
  .cui-list-actions {
    position: relative;
    z-index: 2;
    display: flex;
    gap: var(--cui-space-xxs);
  }
  .cui-mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  /* ── Container scaling & Reduced Motion ── */
  @container (width < 190px) {
    .cui-mc-overlay {
      padding: var(--cui-space-sm);
    }
    .cui-mc-title {
      font-size: var(--cui-text-sm);
    }
    .cui-mc-overview {
      -webkit-line-clamp: 2;
      line-clamp: 2;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cui-media-card,
    .cui-mc-inner,
    .cui-mc-media img,
    .cui-mc-shine,
    .cui-mc-expand,
    .cui-mc-progress-fill {
      transition: none !important;
    }
    .cui-media-card:hover,
    .cui-media-card:hover .cui-mc-media img {
      transform: none !important;
    }
  }
</style>
