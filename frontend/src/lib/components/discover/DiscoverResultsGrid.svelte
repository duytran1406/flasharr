<script lang="ts">
  import { ErrorState } from '@media-set/core-ui';
  import { MediaCard } from '$lib/components/media-card';
  import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
  import { fromDiscoveryItem } from '$lib/stores/discover.svelte';

  interface Props {
    items: DiscoveryItemDto[];
    loading: boolean;
    error: string | null;
    hasMore: boolean;
    onRetry: () => void;
    onClear: () => void;
    onLoadMore: () => void;
  }

  let { items, loading, error, hasMore, onRetry, onClear, onLoadMore }: Props = $props();
</script>

{#if loading && items.length === 0}
  <div class="initial-loading">
    <div class="spinner"></div>
    <p>Loading content…</p>
  </div>
{:else if error && items.length === 0}
  <ErrorState title="Failed to load content" message={error} showRetry={true} {onRetry} />
{:else if items.length === 0}
  <div class="empty-results" role="status">
    <span class="material-icons" aria-hidden="true">search_off</span>
    <h2>No titles found</h2>
    <p>Try different search terms or fewer filters.</p>
    <button type="button" onclick={onClear}>Clear filters</button>
  </div>
{:else}
  <div class="discover-grid">
    {#each items as item (item.tmdb_id ?? `${item.media_type}:${item.title}`)}
      <MediaCard
        item={fromDiscoveryItem(item)}
        badge={(item.vote_average ?? 0) >= 8.5
          ? { text: 'TOP RATED', variant: 'warning' }
          : undefined}
        statusType={item.library ? (item.library.has_file ? 'green' : 'red') : 'gray'}
        statusLabel={item.library
          ? item.library.has_file
            ? 'IN LIBRARY'
            : item.acquisition_state
              ? `DOWNLOADING · ${item.acquisition_state.toUpperCase()}`
              : 'IN LIBRARY · MISSING FILE'
          : item.acquisition_state
            ? item.acquisition_state.toUpperCase()
            : 'NOT IN LIBRARY'}
      />
    {/each}
  </div>

  <div class="load-more-row">
    {#if loading}
      <div class="loading-indicator">
        <div class="spinner"></div>
        <span>Loading more…</span>
      </div>
    {:else if hasMore}
      <button type="button" class="load-more" onclick={onLoadMore}>Load more</button>
    {:else}
      <p class="end-label">— end of results —</p>
    {/if}
  </div>
{/if}

<style>
  .discover-grid {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: var(--cui-space-lg, 16px);
    padding-bottom: var(--cui-space-xl, 24px);
  }

  .initial-loading,
  .empty-results {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    min-height: 400px;
    gap: var(--cui-space-md, 12px);
  }

  .empty-results {
    text-align: center;
    color: var(--cui-text-secondary, #9ca3af);
  }

  .empty-results h2 {
    margin: 0;
    font-size: var(--cui-text-xl, 1.25rem);
    font-weight: 700;
    color: var(--cui-text-primary, #fff);
  }

  .empty-results p {
    margin: 0;
    font-size: var(--cui-text-sm, 0.875rem);
  }

  .empty-results button {
    min-height: var(--cui-touch-min, 36px);
    padding: 0 var(--cui-space-md, 12px);
    border: 1px solid var(--cui-primary, #a78bfa);
    background: var(--cui-surface-focus, rgba(139, 92, 246, 0.12));
    color: var(--cui-primary, #a78bfa);
    border-radius: var(--cui-radius-md, 8px);
    font-size: var(--cui-text-sm, 0.875rem);
    font-weight: 600;
    cursor: pointer;
  }

  .initial-loading {
    width: 100%;
  }

  .initial-loading p {
    color: var(--cui-text-tertiary, #6b7280);
    font-size: var(--cui-text-base, 1rem);
  }

  .load-more-row {
    display: flex;
    justify-content: center;
    padding: var(--cui-space-lg, 16px) 0 var(--cui-space-xxl, 32px);
  }

  .loading-indicator {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-sm, 10px);
    color: var(--cui-text-tertiary, #6b7280);
    font-size: var(--cui-text-sm, 0.875rem);
  }

  .load-more {
    min-height: var(--cui-touch-min, 36px);
    padding: 0 var(--cui-space-xl, 24px);
    background: var(--cui-surface-elevated, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.08));
    border-radius: var(--cui-radius-full, 999px);
    color: var(--cui-text-primary, #fff);
    font-size: var(--cui-text-sm, 0.875rem);
    font-weight: 600;
    cursor: pointer;
  }

  .load-more:hover {
    border-color: var(--cui-primary, #a78bfa);
    color: var(--cui-primary, #a78bfa);
  }

  .spinner {
    width: 30px;
    height: 30px;
    border: 2px solid var(--cui-surface-active, rgba(255, 255, 255, 0.12));
    border-top-color: var(--cui-primary, #a78bfa);
    border-radius: var(--cui-radius-full, 999px);
    animation: spin var(--cui-duration-slow, 900ms) linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .end-label {
    margin: 0;
    color: var(--cui-text-disabled, #4b5563);
    font-size: var(--cui-text-xs, 0.75rem);
    letter-spacing: 0.12em;
  }

  @media (max-width: 1280px) {
    .discover-grid {
      grid-template-columns: repeat(4, 1fr);
    }
  }

  @media (max-width: 1024px) {
    .discover-grid {
      grid-template-columns: repeat(3, 1fr);
      gap: var(--cui-space-md, 12px);
    }
  }

  @media (max-width: 768px) {
    .discover-grid {
      grid-template-columns: repeat(2, 1fr);
      gap: var(--cui-space-md, 12px);
    }
  }
</style>
