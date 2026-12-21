<script lang="ts">
  import { Film } from 'lucide-svelte';
  import MediaCard from '../cards/MediaCard.svelte';
  import SkeletonCard from '../cards/SkeletonCard.svelte';

  interface MediaItem {
    id: number;
    title?: string;
    name?: string;
    poster_path?: string | null;
    vote_average?: number;
    release_date?: string;
    first_air_date?: string;
    overview?: string;
  }

  interface Props {
    title: string;
    items: MediaItem[];
    mediaType: 'movie' | 'tv';
    loading?: boolean;
    columns?: number;
  }

  let { title, items, mediaType, loading = false, columns = 4 }: Props = $props();

  // Safety: Ensure columns is always a valid positive integer
  const safeColumns = $derived(Math.max(0, Math.floor(columns || 4)));

  function getTitle(item: MediaItem): string {
    return item.title || item.name || 'Unknown';
  }

  function getReleaseDate(item: MediaItem): string {
    return item.release_date || item.first_air_date || '';
  }
</script>

<section class="related-section">
  <h2 class="section-label">{title}</h2>
  <div class="related-grid" style="--columns: {columns}">
    {#if loading}
      {#each Array.from({ length: safeColumns }, (_, idx) => idx) as idx (idx)}
        <SkeletonCard mode="poster" />
      {/each}
    {:else if items.length > 0}
      {#each items as item (item.id)}
        <MediaCard
          id={item.id}
          title={getTitle(item)}
          posterPath={item.poster_path}
          voteAverage={item.vote_average}
          releaseDate={getReleaseDate(item)}
          overview={item.overview}
          {mediaType}
        />
      {/each}
    {:else}
      <div class="empty-state">
        <Film size={32} aria-hidden="true" />
        <p>No related content found</p>
      </div>
    {/if}
  </div>
</section>

<style>
  .related-section {
    container-type: inline-size;
  }

  .section-label {
    font: 650 var(--cui-text-lg)/1.3 var(--cui-font-heading);
    margin: 0 0 0.75rem;
    color: var(--cui-text-primary);
  }

  .related-grid {
    display: grid;
    grid-template-columns: repeat(var(--columns, 4), minmax(0, 1fr));
    gap: 1.25rem;
  }

  .empty-state {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 3rem;
    color: var(--cui-text-tertiary);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
  }

  .empty-state :global(svg) {
    font-size: 40px;
    margin-bottom: 0.75rem;
    color: var(--cui-text-tertiary);
  }

  .empty-state p {
    font-size: 0.8rem;
    font-family: var(--cui-font-mono);
  }

  @container (max-width: 48rem) {
    .related-grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }

  @container (max-width: 36rem) {
    .related-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.9rem;
    }
  }
</style>
