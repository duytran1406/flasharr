<script lang="ts">
  import type { TMDBMovie, TMDBTVShow } from "$lib/types/tmdb";
  import { ErrorState } from "@media-set/core-ui";
  import MediaCard from "$lib/components/cards/MediaCard.svelte";
  import type { DiscoverMediaType } from "$lib/components/DiscoverFilterBar.svelte";

  export type DiscoverItem = TMDBMovie | TMDBTVShow;

  /** One pre-allocated slot of the discover object pool. */
  export interface PoolSlot {
    slotId: number;
    visible: boolean;
    data: DiscoverItem | null;
  }

  /** Library state colour: purple = downloading, gray = not in library. */
  export type DiscoverStatusType =
    | "blue"
    | "yellow"
    | "red"
    | "green"
    | "purple"
    | "gray";

  export interface DiscoverBadge {
    text: string;
    variant: string;
  }

  interface Props {
    pool: PoolSlot[];
    loading: boolean;
    error: string | null;
    /** No metadata provider configured: render setup guidance instead of an error. */
    unavailable?: boolean;
    hasMore: boolean;
    mediaType: DiscoverMediaType;
    getTitle: (item: DiscoverItem) => string;
    getBadge: (item: DiscoverItem) => DiscoverBadge | null;
    getStatusType: (item: DiscoverItem) => DiscoverStatusType;
    getStatusLabel: (item: DiscoverItem) => string;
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
    getTitle,
    getBadge,
    getStatusType,
    getStatusLabel,
    onRetry,
    onClear,
  }: Props = $props();

  let visibleCount = $derived(pool.filter((slot) => slot.visible).length);
</script>

<div class="discover-grid">
  {#if loading && visibleCount === 0}
    <div class="initial-loading">
      <div class="spinner"></div><p>Loading content...</p>
    </div>
  {:else if unavailable && visibleCount === 0}
    <div class="setup-hint" role="status">
      <span class="material-icons" aria-hidden="true">travel_explore</span>
      <h2>Discovery needs a metadata provider</h2>
      <p>
        Trending, popular and search come from TMDB (movies and TV) and TheTVDB (TV).
        Add an API key to turn Discovery on.
      </p>
      <ol>
        <li>Create a key at themoviedb.org or thetvdb.com.</li>
        <li>Open <a href="/settings">Settings → General</a>, then Edit on TMDB or TheTVDB.</li>
        <li>Paste the key, save, and retry.</li>
      </ol>
      <div class="setup-actions">
        <a class="setup-primary" href="/settings">Open Settings</a>
        <button type="button" onclick={onRetry}>
          <span class="material-icons" aria-hidden="true">refresh</span>
          Try again
        </button>
      </div>
    </div>
  {:else if error && visibleCount === 0}
    <div class="error-container">
      <ErrorState
        title="Failed to load content"
        message={error}
        showRetry={true}
        {onRetry}
      />
    </div>
  {:else if visibleCount === 0}
    <div class="empty-results" role="status">
      <span class="material-icons" aria-hidden="true">search_off</span>
      <h2>No titles found</h2>
      <p>Try different search terms or fewer filters.</p>
      <button type="button" onclick={onClear}>Clear filters</button>
    </div>
  {:else}
    {#each pool as slot (slot.slotId)}
      {#if slot.visible && slot.data}
        <MediaCard
          id={slot.data.id}
          title={getTitle(slot.data)}
          posterPath={slot.data.poster_path}
          voteAverage={slot.data.vote_average}
          releaseDate={"release_date" in slot.data
            ? slot.data.release_date
            : slot.data.first_air_date}
          overview={slot.data.overview}
          mediaType={mediaType as "movie" | "tv"}
          badge={getBadge(slot.data)
            ? {
                text: getBadge(slot.data)!.text,
                variant: getBadge(slot.data)!.variant,
              }
            : undefined}
          statusType={getStatusType(slot.data)}
          statusLabel={getStatusLabel(slot.data)}
        />
      {/if}
    {/each}
  {/if}
</div>

{#if loading && visibleCount > 0}
  <div class="loading-indicator">
    <div class="spinner"></div><p>Loading more...</p>
  </div>
{/if}

{#if !hasMore && visibleCount > 0 && !loading}
  <p class="end-label">— end of results —</p>
{/if}

<style>
  /* Grid — 5 items per row on wide screens */
  .discover-grid {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: var(--cui-space-lg);
    padding-bottom: var(--cui-space-xl);
  }

  .setup-hint {
    text-align: center;
    color: var(--cui-text-secondary);
  }

  .setup-hint .material-icons {
    font-size: 48px;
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
    color: var(--color-primary);
  }

  .setup-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .setup-actions .setup-primary {
    padding: 0.5rem 1rem;
    border: 1px solid var(--color-primary);
    border-radius: var(--cui-radius-sm);
    color: var(--color-primary);
    text-decoration: none;
    font-weight: 600;
  }

  .setup-actions button {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.5rem 1rem;
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
  }

  .setup-actions button .material-icons {
    font-size: 18px;
  }

  .error-container,
  .initial-loading,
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

  .empty-results {
    text-align: center;
    color: var(--cui-text-secondary);
  }

  .empty-results .material-icons {
    font-size: 2rem;
    color: var(--cui-primary);
  }

  .empty-results h2 {
    margin: 0;
  }

  .empty-results p {
    margin: 0;
  }

  .empty-results button {
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-md);
    border: 1px solid var(--cui-primary);
    background: var(--cui-surface-focus);
    color: var(--cui-primary);
    cursor: pointer;
  }

  .initial-loading p {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-base);
    font-family: var(--cui-font-mono);
    letter-spacing: 0.1em;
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
    color: var(--cui-text-disabled);
    font-size: var(--cui-text-xs);
    font-family: var(--cui-font-mono);
    letter-spacing: 0.12em;
  }

  /* Responsive */
  @media (max-width: 1280px) {
    .discover-grid {
      grid-template-columns: repeat(4, 1fr);
      gap: var(--cui-space-lg);
    }
  }

  @media (max-width: 1024px) {
    .discover-grid {
      grid-template-columns: repeat(3, 1fr);
      gap: var(--cui-space-md);
    }
  }

  @media (max-width: 768px) {
    .discover-grid {
      grid-template-columns: 1fr;
      gap: var(--cui-space-md);
      max-width: 430px;
      margin-inline: auto;
    }
  }
</style>
