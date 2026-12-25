<script lang="ts">
  import { onMount } from 'svelte';
  import { cardLibrary, fetchCardLibraryItems, onLibraryRefresh } from '$lib/stores/arr';
  import { Film } from 'lucide-svelte';
  import { SkeletonCard } from '@media-set/core-ui';
  import MediaCard from './TmdbMediaCard.svelte';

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

  const safeColumns = $derived(Math.max(1, Math.floor(columns || 4)));

  onMount(() => {
    const refresh = () => {
      void fetchCardLibraryItems(mediaType === 'movie' ? 'movies' : 'series').catch(() => {});
    };
    refresh();
    return onLibraryRefresh(refresh);
  });

  const libraryByTmdb = $derived(
    new Map(
      (mediaType === 'movie' ? $cardLibrary.movies : $cardLibrary.series)?.map((item) => [
        item.tmdbId,
        item.cardState,
      ]) ?? [],
    ),
  );
  const libraryLoaded = $derived(
    (mediaType === 'movie' ? $cardLibrary.movies : $cardLibrary.series) !== null,
  );

  function getTitle(item: MediaItem): string {
    return item.title || item.name || 'Unknown';
  }

  function getReleaseDate(item: MediaItem): string {
    return item.release_date || item.first_air_date || '';
  }
</script>

<section class="related-section">
  <h2 class="section-label cui-heading">{title}</h2>
  <div class="related-grid" style="--columns: {safeColumns}">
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
          libraryState={libraryByTmdb.get(item.id) ?? (libraryLoaded ? null : undefined)}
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
    margin-bottom: 0;
    container-type: inline-size;
  }

  .related-grid {
    display: grid;
    grid-template-columns: repeat(var(--columns, 4), minmax(0, 1fr));
    gap: var(--cui-space-md);
  }

  .empty-state {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xl);
    color: var(--cui-text-secondary);
  }

  .empty-state :global(svg) {
    color: var(--cui-text-tertiary);
  }

  .empty-state p {
    margin: 0;
    font-size: var(--cui-text-sm);
  }

  @container (max-width: 43rem) {
    .related-grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  @container (max-width: 30rem) {
    .related-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-sm);
    }
  }
</style>
