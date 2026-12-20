<!-- Lucian UX/UI Prompt #079 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#079 -->
<!-- Lucian UX/UI Prompt #092 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#092 -->
<script lang="ts">
  import type { TMDBMovie, TMDBTVShow } from '$lib/types/tmdb';
  import { resolve } from '$app/paths';
  import { Button, ErrorState, type BadgeVariant } from '@media-set/core-ui';
  import MediaCard from '$lib/components/cards/MediaCard.svelte';
  import SkeletonCard from '$lib/components/cards/SkeletonCard.svelte';
  import type { DiscoverMediaType } from '$lib/components/DiscoverFilterBar.svelte';

  export type DiscoverItem = TMDBMovie | TMDBTVShow;

  /** One pre-allocated slot of the discover object pool. */
  export interface PoolSlot {
    slotId: number;
    visible: boolean;
    data: DiscoverItem | null;
  }

  /** Library state colour: purple = downloading, gray = not in library. */
  export type DiscoverStatusType = 'blue' | 'yellow' | 'red' | 'green' | 'purple' | 'gray';

  export interface DiscoverBadge {
    text: string;
    variant: BadgeVariant;
  }

  /** One-click filter loosening suggestion shown on zero-result states (#092). */
  export interface DiscoverFilterSuggestion {
    id: string;
    strikeLabel: string;
    actionLabel: string;
    onApply: () => void;
  }

  interface Props {
    pool: PoolSlot[];
    loading: boolean;
    error: string | null;
    /** No metadata provider configured: render setup guidance instead of an error. */
    unavailable?: boolean;
    hasMore: boolean;
    mediaType: DiscoverMediaType;
    filterSuggestions?: DiscoverFilterSuggestion[];
    getTitle: (item: DiscoverItem) => string;
    getBadge: (item: DiscoverItem) => DiscoverBadge | null;
    getStatusType: (item: DiscoverItem) => DiscoverStatusType;
    getStatusLabel: (item: DiscoverItem) => string;
    isInLibrary?: (item: DiscoverItem) => boolean;
    onQuickAdd?: (item: DiscoverItem) => void;
    onRetry: () => void;
    onClear: () => void;
  }

  let {
    pool,
    loading,
    error,
    unavailable = false,
    hasMore,
    mediaType,
    filterSuggestions = [],
    getTitle,
    getBadge,
    getStatusType,
    getStatusLabel,
    isInLibrary = () => false,
    onQuickAdd,
    onRetry,
    onClear,
  }: Props = $props();

  let visibleCount = $derived(pool.filter((slot) => slot.visible).length);
</script>

<div class="discover-grid" aria-busy={loading && visibleCount === 0}>
  {#if loading && visibleCount === 0}
    <SkeletonCard mode="poster" count={10} />
  {:else if unavailable && visibleCount === 0}
    <div class="setup-hint" role="status">
      <span class="material-icons" aria-hidden="true">travel_explore</span>
      <h2>Discovery needs a metadata provider</h2>
      <p>
        Trending, popular and search come from TMDB (movies and TV) and TheTVDB (TV). Add an API key
        to turn Discovery on.
      </p>
      <ol>
        <li>Create a key at themoviedb.org or thetvdb.com.</li>
        <li>
          Open <a href={resolve('/settings')}>Settings → General</a>, then Edit on TMDB or TheTVDB.
        </li>
        <li>Paste the key, save, and retry.</li>
      </ol>
      <div class="setup-actions">
        <Button href={resolve('/settings')} variant="primary" size="sm" icon="settings">
          Open Settings
        </Button>
        <Button variant="ghost" size="sm" icon="refresh" onclick={onRetry}>Try again</Button>
      </div>
    </div>
  {:else if error && visibleCount === 0}
    <div class="error-container">
      <ErrorState title="Failed to load content" message={error} showRetry={true} {onRetry} />
    </div>
  {:else if visibleCount === 0}
    <div class="empty-results u092-none" role="status">
      <div class="u092-art" aria-hidden="true">
        <svg viewBox="0 0 150 92">
          <path class="u092-shelf" d="M8 30h134M8 56h134M8 82h134" />
          <g class="u092-lens">
            <circle cx="34" cy="38" r="20" />
            <path class="gl" d="M24 30a12 12 0 0 1 8-5" />
            <path d="M48 52l14 14" />
          </g>
        </svg>
      </div>
      <h2>No titles found</h2>
      <p>
        {filterSuggestions.length > 0
          ? 'Remove one filter below to widen matching titles, or reset all filters.'
          : 'Try different search terms or fewer filters.'}
      </p>
      {#if filterSuggestions.length > 0}
        <div class="u092-sgs" role="group" aria-label="Loosen active filters">
          {#each filterSuggestions as suggestion, i (suggestion.id)}
            <button type="button" class="u092-sg" style="--i: {i}" onclick={suggestion.onApply}>
              <s>{suggestion.strikeLabel}</s>
              <span><b>{suggestion.actionLabel}</b></span>
              <svg viewBox="0 0 15 15" aria-hidden="true">
                <path d="M3 7.5h9M8.5 4l3.5 3.5L8.5 11" />
              </svg>
            </button>
          {/each}
        </div>
      {/if}
      <Button variant="primary" size="sm" icon="filter_alt_off" onclick={onClear}>
        Clear filters
      </Button>
    </div>
  {:else}
    {#each pool as slot (slot.slotId)}
      {#if slot.visible && slot.data}
        {@const item = slot.data}
        {@const inLib = isInLibrary(item)}
        <div
          class="u079-bloom discover-card-wrap"
          style="--d: {Math.min(slot.slotId % 20, 12) * 35}ms"
        >
          <MediaCard
            id={item.id}
            title={getTitle(item)}
            posterPath={item.poster_path}
            voteAverage={item.vote_average}
            releaseDate={'release_date' in item ? item.release_date : item.first_air_date}
            overview={item.overview}
            mediaType={mediaType as 'movie' | 'tv'}
            badge={getBadge(item)
              ? {
                  text: getBadge(item)!.text,
                  variant: getBadge(item)!.variant,
                }
              : undefined}
            statusType={getStatusType(item)}
            statusLabel={getStatusLabel(item)}
          />
          {#if !inLib && onQuickAdd}
            <button
              type="button"
              class="discover-quick-add"
              aria-label="Add {getTitle(item)} to library"
              title="Add {getTitle(item)} to library"
              onclick={(e) => {
                e.preventDefault();
                e.stopPropagation();
                onQuickAdd(item);
              }}
            >
              <span class="material-icons" aria-hidden="true">add</span>
              <span>Add</span>
            </button>
          {/if}
        </div>
      {/if}
    {/each}
  {/if}
</div>

{#if loading && visibleCount > 0}
  <div class="loading-indicator">
    <div class="spinner"></div>
    <p>Loading more...</p>
  </div>
{/if}

{#if !hasMore && visibleCount > 0 && !loading}
  <p class="end-label">End of results</p>
{/if}

<style>
  /* Grid — intrinsic container-aware poster columns */
  .discover-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(192px, 1fr));
    gap: var(--cui-space-lg);
    padding-bottom: var(--cui-space-xl);
  }

  .setup-hint,
  .empty-results {
    position: relative;
    padding: var(--cui-space-xxl) var(--cui-space-xl);
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
    text-align: center;
    color: var(--cui-text-secondary);
  }

  .setup-hint::after,
  .empty-results::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .setup-hint .material-icons {
    font-size: 48px;
    color: var(--cui-primary);
  }

  .setup-hint h2 {
    margin: 0;
    color: var(--cui-text-primary);
  }

  .setup-hint p {
    margin: 0;
    max-width: 52ch;
  }

  .setup-hint ol {
    margin: 0;
    padding-left: 1.2rem;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    text-align: left;
  }

  .setup-hint a {
    color: var(--cui-primary);
  }

  .setup-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .error-container,
  .empty-results,
  .setup-hint {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    min-height: 400px;
    gap: var(--cui-space-md);
  }

  .u079-bloom {
    min-width: 0;
    animation: u079-bloom-in 0.55s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1))
      backwards;
    animation-delay: var(--d, 0ms);
  }

  .discover-card-wrap {
    position: relative;
  }

  .discover-quick-add {
    position: absolute;
    top: 0.6rem;
    right: 0.6rem;
    z-index: 7;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 28px;
    padding: 0 0.65rem 0 0.45rem;
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-surface-0) 88%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 55%, var(--cui-glass-border));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    cursor: pointer;
    box-shadow: var(--cui-shadow-glass);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-instant) var(--cui-ease-standard);
  }

  .discover-quick-add:hover,
  .discover-quick-add:focus-visible {
    background: var(--cui-primary);
    color: var(--cui-surface-0);
  }

  .discover-quick-add:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .discover-quick-add:active {
    transform: scale(0.96);
  }

  .discover-quick-add .material-icons {
    font-size: 15px;
  }

  @keyframes u079-bloom-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .empty-results h2 {
    position: relative;
    z-index: 1;
    margin: 0;
    color: var(--cui-text-primary);
  }

  .empty-results p {
    position: relative;
    z-index: 1;
    margin: 0;
    max-width: 46ch;
  }

  /* Lucian #092 scanning magnifier + filter-loosening buttons */
  .u092-art {
    position: relative;
    z-index: 1;
    width: 150px;
    height: 92px;
  }

  .u092-art svg {
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  .u092-shelf {
    stroke: color-mix(in srgb, var(--cui-text-primary) 20%, transparent);
    stroke-width: 3;
    stroke-linecap: round;
    stroke-dasharray: 2 9;
  }

  .u092-lens {
    animation: u092-scan 3.6s ease-in-out infinite;
  }

  @keyframes u092-scan {
    0%,
    100% {
      transform: translate(0, 0) rotate(0);
    }
    25% {
      transform: translate(46px, 10px) rotate(8deg);
    }
    50% {
      transform: translate(78px, -4px) rotate(-4deg);
    }
    75% {
      transform: translate(30px, -8px) rotate(-10deg);
    }
  }

  .u092-lens circle {
    fill: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    stroke: var(--cui-primary);
    stroke-width: 4.5;
  }

  .u092-lens path {
    stroke: var(--cui-primary);
    stroke-width: 6.5;
    stroke-linecap: round;
  }

  .u092-lens .gl {
    fill: none;
    stroke: var(--cui-text-primary);
    stroke-opacity: 0.72;
    stroke-width: 2.8;
  }

  .u092-sgs {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: min(380px, 100%);
    margin-top: 4px;
  }

  .u092-sg {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 44px;
    padding: 6px 12px 6px 8px;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    font-family: var(--cui-font-body);
    font-size: 13px;
    font-weight: 600;
    color: var(--cui-text-secondary);
    text-align: left;
    cursor: pointer;
    animation: u092-up 0.45s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)) backwards;
    animation-delay: calc(var(--i, 0) * 80ms + 0.08s);
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      transform 0.3s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u092-sg:hover,
  .u092-sg:focus-visible {
    background: var(--cui-surface-3);
    border-color: color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    color: var(--cui-text-primary);
  }

  .u092-sg:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .u092-sg:active {
    transform: scale(0.97);
  }

  @keyframes u092-up {
    from {
      opacity: 0;
      transform: translateY(12px) scale(0.96);
    }
  }

  .u092-sg s {
    min-height: 28px;
    max-width: 160px;
    padding: 0 10px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    background: var(--cui-surface-1);
    box-shadow: inset 0 0 0 1px var(--cui-glass-border);
    text-decoration: line-through;
    text-decoration-color: var(--cui-danger);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 11.5px;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .u092-sg span {
    flex: 1;
    min-width: 0;
  }

  .u092-sg b {
    color: var(--cui-primary);
    font-weight: 700;
  }

  .u092-sg svg {
    width: 15px;
    height: 15px;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform 0.3s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u092-sg:hover svg {
    transform: translateX(3px);
  }

  @media (prefers-reduced-motion: reduce) {
    .u079-bloom,
    .u092-lens,
    .u092-sg {
      animation: none;
    }
  }

  /* Loading */
  .loading-indicator {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: var(--cui-space-xxl);
    gap: var(--cui-space-lg);
    color: var(--cui-text-tertiary);
  }

  .spinner {
    width: 30px;
    height: 30px;
    border: 2px solid var(--cui-surface-active);
    border-top-color: var(--cui-primary);
    border-radius: var(--cui-radius-full);
    animation: spin var(--cui-duration-slow) linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .end-label {
    text-align: center;
    padding: var(--cui-space-lg) 0 var(--cui-space-xxl);
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    font-family: var(--cui-font-mono);
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  /* Responsive (container-driven + viewport fallback) */
  @container discover-grid (inline-size < 520px) {
    .discover-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
  }

  @media (max-width: 640px) {
    .discover-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
  }
</style>
