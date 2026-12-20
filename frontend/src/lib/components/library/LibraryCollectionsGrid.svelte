<script module lang="ts">
  import type { RadarrMovie } from '$lib/stores/arr';

  /** A movie collection assembled from the Radarr library. */
  export interface LibraryCollection {
    tmdbId: number;
    title: string;
    movies: RadarrMovie[];
  }
</script>

<script lang="ts">
  import { resolve } from '$app/paths';
  import { Badge } from '@media-set/core-ui';
  import { getMoviePoster } from '$lib/stores/arr';

  interface Props {
    collections: LibraryCollection[];
  }

  let { collections }: Props = $props();

  function emptySlotIndexes(movieCount: number): number[] {
    const count = Math.max(0, 4 - movieCount);
    return Array.from({ length: count }, (_, idx) => idx);
  }
</script>

{#if collections.length === 0}
  <div class="empty-state">
    <span class="material-icons" aria-hidden="true">collections_bookmark</span>
    <h3>No movie collections assembled yet</h3>
    <p>Movies sharing a TMDB franchise ID group here automatically as your library grows.</p>
  </div>
{:else}
  <div class="col-lib-grid">
    {#each collections as collection (collection.tmdbId)}
      <a href={resolve(`/collection/${collection.tmdbId}`)} class="col-lib-card">
        <div class="col-lib-mosaic">
          {#each collection.movies.slice(0, 4) as movie (movie.id)}
            {@const poster = getMoviePoster(movie)}
            <div class="col-lib-tile">
              {#if poster}
                <img src={poster} alt={movie.title} loading="lazy" />
              {:else}
                <div class="col-lib-tile-blank">
                  <span class="material-icons" aria-hidden="true">movie</span>
                </div>
              {/if}
            </div>
          {/each}
          {#each emptySlotIndexes(collection.movies.length) as slotIdx (slotIdx)}
            <div class="col-lib-tile col-lib-tile-blank">
              <span class="material-icons" aria-hidden="true">add</span>
            </div>
          {/each}
        </div>
        <div class="col-lib-info">
          <span class="col-lib-title">{collection.title}</span>
          <Badge variant="purple" size="xs">{collection.movies.length} IN LIBRARY</Badge>
        </div>
      </a>
    {/each}
  </div>
{/if}

<style>
  .col-lib-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--cui-space-md);
  }
  .col-lib-card {
    position: relative;
    text-decoration: none;
    color: inherit;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs);
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard),
      transform var(--cui-duration-base) var(--cui-ease-standard);
    overflow: hidden;
  }
  .col-lib-card::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0;
    pointer-events: none;
    mask-image: linear-gradient(to top, black 0%, transparent 65%);
    -webkit-mask-image: linear-gradient(to top, black 0%, transparent 65%);
    transition: opacity var(--cui-duration-base) var(--cui-ease-standard);
  }
  .col-lib-card:hover {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-shadow-glass-hover);
    transform: translateY(-2px);
  }
  .col-lib-card:hover::after {
    opacity: 0.06;
  }
  .col-lib-mosaic {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 2px;
    aspect-ratio: 1.35;
    overflow: hidden;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }
  .col-lib-tile,
  .col-lib-tile-blank {
    position: relative;
    overflow: hidden;
    background: var(--cui-surface-2);
  }
  .col-lib-tile img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .col-lib-tile-blank {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--cui-text-tertiary);
  }
  .col-lib-info {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0 var(--cui-space-xxs) var(--cui-space-xxs);
  }
  .col-lib-title {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .empty-state {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-sm);
    min-height: 36vh;
    padding: var(--cui-space-xxl) var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-tertiary);
    text-align: center;
    overflow: hidden;
  }
  .empty-state::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }
  .empty-state .material-icons {
    font-size: 2.25rem;
    color: var(--cui-accent);
    opacity: 0.7;
  }
  .empty-state h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }
  .empty-state p {
    margin: 0;
    max-width: 52ch;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
  }
  @media (max-width: 1024px) {
    .col-lib-grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  @media (max-width: 768px) {
    .col-lib-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
    .col-lib-info {
      flex-direction: column;
      align-items: flex-start;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .col-lib-card,
    .col-lib-card::after {
      transition: none;
    }
    .col-lib-card:hover {
      transform: none;
    }
  }
</style>
