<!-- Lucian UX/UI Prompt #079 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#079 -->
<!-- Lucian UX/UI Prompt #092 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#092 -->
<script lang="ts">
  import { ArrowRight, Compass, RotateCw, SearchX, Settings } from 'lucide-svelte';
  import type { CardLibraryState } from '$lib/utils/mediaCardStatus';
  import type { TMDBMovie, TMDBTVShow } from '$lib/types/tmdb';
  import { resolve } from '$app/paths';
  import { Button, ErrorState, SkeletonCard, type BadgeVariant } from '@media-set/core-ui';
  import MediaCard from '$lib/components/media/TmdbMediaCard.svelte';
  import type { DiscoverMediaType } from '$lib/components/discover/DiscoverFilterBar.svelte';

  export type DiscoverItem = TMDBMovie | TMDBTVShow;

  /** One pre-allocated slot of the discover object pool. */
  export interface PoolSlot {
    slotId: number;
    visible: boolean;
    data: DiscoverItem | null;
  }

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
    getLibraryState: (item: DiscoverItem) => CardLibraryState | null | undefined;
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
    getLibraryState,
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
      <Compass size={36} color="var(--cui-primary)" aria-hidden="true" />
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
        <Button href={resolve('/settings')} variant="primary" size="sm"
          ><Settings size={16} aria-hidden="true" />
          Open Settings
        </Button>
        <Button variant="ghost" size="sm" onclick={onRetry}
          ><RotateCw size={16} aria-hidden="true" />Try again</Button
        >
      </div>
    </div>
  {:else if error && visibleCount === 0}
    <div class="error-container">
      <ErrorState title="Failed to load content" message={error} showRetry={true} {onRetry} />
    </div>
  {:else if visibleCount === 0}
    <div class="empty-results" role="status">
      <SearchX size={32} color="var(--cui-primary)" aria-hidden="true" />
      <h2>No titles found</h2>
      <p>
        {filterSuggestions.length > 0
          ? 'Remove one filter or clear them all.'
          : 'Try different search terms or fewer filters.'}
      </p>
      {#if filterSuggestions.length > 0}
        <div class="u092-sgs" role="group" aria-label="Loosen active filters">
          {#each filterSuggestions as suggestion, index (suggestion.id)}
            <button
              type="button"
              class="cui-button u092-sg"
              style:--i={index}
              onclick={suggestion.onApply}
            >
              <s>{suggestion.strikeLabel}</s>
              <span><b>{suggestion.actionLabel}</b></span>
              <ArrowRight size={15} aria-hidden="true" />
            </button>
          {/each}
        </div>
      {/if}
      <button type="button" class="cui-button" data-variant="ghost" onclick={onClear}
        >Clear filters</button
      >
    </div>
  {:else}
    {#each pool as slot (slot.slotId)}
      {#if slot.visible && slot.data}
        {@const item = slot.data}
        {@const inLib = isInLibrary(item)}
        <div class="discover-card-wrap">
          <MediaCard
            id={item.id}
            title={getTitle(item)}
            posterPath={item.poster_path}
            backdropPath={item.backdrop_path}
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
            libraryState={getLibraryState(item)}
            onQuickAdd={!inLib && onQuickAdd ? () => onQuickAdd?.(item) : undefined}
          />
        </div>
      {/if}
    {/each}
  {/if}
</div>

{#if loading && visibleCount > 0}
  <div class="loading-indicator" role="status">Loading more…</div>
{/if}

{#if !hasMore && visibleCount > 0 && !loading}
  <p class="end-label">End of results</p>
{/if}

<style>
  .discover-grid {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: var(--cui-space-lg);
  }
  .discover-card-wrap {
    position: relative;
    min-width: 0;
  }
  .error-container,
  .empty-results,
  .setup-hint {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: min(45dvh, 400px);
    gap: var(--cui-space-md);
    text-align: center;
    color: var(--cui-text-secondary);
  }
  h2 {
    margin: 0;
    font: 700 var(--cui-text-xl)/1.3 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .setup-hint p,
  .empty-results p {
    margin: 0;
    max-width: 52ch;
  }
  .setup-hint ol {
    margin: 0;
    padding-inline-start: 1.25rem;
    text-align: start;
  }
  .setup-hint a {
    color: var(--cui-primary);
  }
  .setup-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--cui-space-xs);
  }
  .u092-sgs {
    display: grid;
    gap: var(--cui-space-xs);
    width: min(380px, 100%);
  }
  .u092-sg {
    white-space: normal;
    text-align: start;
    line-height: 1.4;
    padding-block: var(--cui-space-xs);
  }
  .u092-sg s {
    max-width: 45%;
    text-decoration-color: var(--cui-danger);
    overflow-wrap: anywhere;
    color: var(--cui-text-secondary);
  }
  .u092-sg span {
    flex: 1;
    color: var(--cui-primary);
  }
  .loading-indicator,
  .end-label {
    text-align: center;
    padding-block: var(--cui-space-lg);
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-sm);
  }
  @media (hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference) {
    .u092-sg :global(svg) {
      transition: transform 0.3s var(--cui-ease-spring);
    }
    .u092-sg:hover :global(svg) {
      transform: translateX(3px);
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .u092-sg {
      animation: u092-up 0.45s var(--ux-spring) backwards;
      animation-delay: calc(var(--i) * 80ms + 0.1s);
      transition:
        background-color 0.2s,
        transform 0.3s var(--ux-spring);
    }
    .u092-sg:active {
      transform: scale(0.97);
    }
    @keyframes u092-up {
      from {
        opacity: 0;
        transform: translateY(14px) scale(0.95);
      }
    }
  }
  @media (min-width: 1680px) {
    .discover-grid {
      grid-template-columns: repeat(6, minmax(0, 1fr));
    }
  }
  @media (max-width: 1280px) {
    .discover-grid {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }
  @media (max-width: 1024px) {
    .discover-grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: var(--cui-space-md);
    }
  }
  @media (max-width: 768px) {
    .discover-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
  }
  @media (max-width: 420px) {
    .discover-grid {
      gap: var(--cui-space-xs);
    }
  }
</style>
