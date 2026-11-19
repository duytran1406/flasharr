<script module lang="ts">
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';

  /** A movie collection assembled from the Radarr library (M7-6). */
  export interface LibraryCollection {
    tmdbId: number;
    name: string;
    movies: LibraryItemDto[];
  }

  /** Group movies by their collection ref. */
  export function groupCollections(movies: LibraryItemDto[]): LibraryCollection[] {
    const byId: Record<number, LibraryCollection> = {};
    for (const movie of movies) {
      if (!movie.collection?.tmdb_id) continue;
      const existing = byId[movie.collection.tmdb_id];
      if (existing) {
        existing.movies.push(movie);
      } else {
        byId[movie.collection.tmdb_id] = {
          tmdbId: movie.collection.tmdb_id,
          name: movie.collection.name || `Collection ${movie.collection.tmdb_id}`,
          movies: [movie],
        };
      }
    }
    return Object.values(byId).sort((a, b) =>
      a.name.localeCompare(b.name),
    );
  }
</script>

<script lang="ts">
  import { resolve } from '$app/paths';

  interface Props {
    collections: LibraryCollection[];
  }

  let { collections }: Props = $props();

  function posterSrc(movie: LibraryItemDto): string | null {
    if (!movie.poster) return null;
    if (movie.poster.startsWith('http') || movie.poster.startsWith('/api/'))
      return movie.poster;
    return `/api/images/w185/${movie.poster.replace(/^\//, '')}`;
  }
</script>

<div class="col-lib-grid">
  {#each collections as collection (collection.tmdbId)}
    <a href={resolve('/collection/[id]', { id: String(collection.tmdbId) })} class="col-lib-card">
      <div class="col-lib-mosaic">
        {#each collection.movies.slice(0, 4) as movie (movie.library_id)}
          <div class="col-lib-tile">
            {#if posterSrc(movie)}
              <img
                src={posterSrc(movie)!}
                alt={movie.title}
                loading="lazy"
              />
            {:else}
              <div class="col-lib-tile-blank">
                <span class="material-icons">movie</span>
              </div>
            {/if}
          </div>
        {/each}
        {#each Array.from({ length: Math.max(0, 4 - collection.movies.length) }, (_, i) => i) as i (`pad-${collection.tmdbId}-${i}`)}
          <div class="col-lib-tile col-lib-tile-blank">
            <span class="material-icons">add</span>
          </div>
        {/each}
      </div>
      <div class="col-lib-info">
        <span class="col-lib-title">{collection.name}</span>
        <span class="col-lib-count">{collection.movies.length} in library</span>
      </div>
    </a>
  {:else}
    <div class="empty-state">
      <span class="material-icons">collections_bookmark</span>
      <p>No collections found</p>
    </div>
  {/each}
</div>

<style>
  .col-lib-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--cui-space-lg);
  }

  .col-lib-card {
    text-decoration: none;
    color: inherit;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .col-lib-mosaic {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 0.2rem;
    aspect-ratio: 1.35;
    overflow: hidden;
    border-radius: var(--cui-radius-lg, 14px);
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.03));
  }

  .col-lib-tile,
  .col-lib-tile-blank {
    position: relative;
    overflow: hidden;
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.04));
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
    color: var(--cui-text-tertiary, #6b7280);
  }

  .col-lib-info {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .col-lib-title {
    font-size: var(--cui-text-sm, 0.86rem);
    font-weight: 700;
    color: var(--cui-text-primary, #fff);
  }

  .col-lib-count {
    font-size: var(--cui-text-xs, 0.72rem);
    color: var(--cui-text-tertiary, #6b7280);
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-md);
    min-height: 40vh;
    color: var(--cui-text-tertiary, #6b7280);
    text-align: center;
  }

  @media (max-width: 1024px) {
    .col-lib-grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }

  @media (max-width: 768px) {
    .col-lib-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-md);
    }
  }
</style>
