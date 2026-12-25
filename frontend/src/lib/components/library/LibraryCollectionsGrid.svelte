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
  import { Film, Library, Plus } from 'lucide-svelte';
  import { resolve } from '$app/paths';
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
    <Library color="var(--cui-primary)" size={36} aria-hidden="true" />
    <h3>No movie collections assembled yet</h3>
    <p>Movies sharing a TMDB franchise ID group here automatically as your library grows.</p>
  </div>
{:else}
  <div class="col-lib-grid">
    {#each collections as collection (collection.tmdbId)}
      <a
        href={resolve(`/collection/${collection.tmdbId}`)}
        class="col-lib-card poster-card"
        title={collection.title}
      >
        <div class="col-lib-mosaic poster-wrap">
          {#each collection.movies.slice(0, 4) as movie (movie.id)}
            {@const poster = getMoviePoster(movie)}
            <div class="col-lib-tile">
              {#if poster}
                <img src={poster} alt={movie.title} loading="lazy" />
              {:else}
                <div class="col-lib-tile-blank">
                  <Film size={20} aria-hidden="true" />
                </div>
              {/if}
            </div>
          {/each}
          {#each emptySlotIndexes(collection.movies.length) as slotIdx (slotIdx)}
            <div class="col-lib-tile col-lib-tile-blank">
              <Plus size={20} aria-hidden="true" />
            </div>
          {/each}
        </div>
        <div class="col-lib-info poster-caption">
          <span class="col-lib-title poster-title" title={collection.title}>{collection.title}</span
          >
          <span class="col-lib-count poster-meta">{collection.movies.length} in library</span>
        </div>
      </a>
    {/each}
  </div>
{/if}

<style>
  .col-lib-mosaic {
    display: grid;
    grid-template: repeat(2, minmax(0, 1fr)) / repeat(2, minmax(0, 1fr));
    gap: 2px;
  }
  .col-lib-tile {
    min-height: 0;
    overflow: hidden;
  }
  .col-lib-tile img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: transform 0.9s var(--ux-ease);
  }
  @media (prefers-reduced-motion: no-preference) {
    .col-lib-tile img {
      transform: scale(var(--art-scale, 1));
    }
  }
  .col-lib-tile-blank {
    display: grid;
    place-items: center;
    color: var(--cui-text-tertiary);
    background: var(--cui-surface-1);
  }
  .col-lib-info {
    display: grid;
    gap: var(--cui-space-xxs);
  }
  .empty-state {
    display: grid;
    justify-items: center;
    gap: var(--cui-space-sm);
    padding-block: var(--cui-space-xxl);
    color: var(--cui-text-secondary);
    text-align: center;
  }
  h3 {
    margin: 0;
    font: 700 var(--cui-text-xl) var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  p {
    margin: 0;
    font-size: var(--cui-text-sm);
    max-width: 56ch;
    line-height: 1.5;
  }
</style>
