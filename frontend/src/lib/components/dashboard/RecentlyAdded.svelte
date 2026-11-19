<script lang="ts">
  import { resolve } from '$app/paths';
  import { home } from '$lib/stores/home.svelte';
  import { MediaCard } from '$lib/components/media-card';
  import type { MediaCardItem } from '$lib/components/media-card/media-card.types';

  let state = $derived(home.recent);
  let items = $derived(state.items);

  let hasAnyArr = $derived(
    home.library.data?.sonarrConnected || home.library.data?.radarrConnected,
  );

  function toMediaCard(item: {
    library: string;
    title: string;
    year: number | null;
    poster: string | null;
    tmdb_id: number | null;
    tvdb_id: number | null;
    library_id: bigint;
    monitored: boolean;
    has_file: boolean;
    season_count: number | null;
    episode_file_count: number | null;
    total_episode_count: number | null;
    runtime_minutes: number | null;
    size_on_disk: number | null;
    status: string | null;
  }): MediaCardItem {
    const isSeries = item.library === 'sonarr';
    const posterUrl = item.poster ? `/api/images/w342/${item.poster.replace(/^\//, '')}` : null;

    return {
      id: Number(item.library_id.toString()),
      title: item.title,
      year: item.year ?? undefined,
      posterUrl,
      mediaType: isSeries ? 'tv' : 'movie',
      monitored: item.monitored,
      hasFile: item.has_file,
      tmdbId: item.tmdb_id ?? undefined,
      tvdbId: item.tvdb_id ?? undefined,
      seriesStatus: isSeries ? (item.status ?? undefined) : undefined,
      seasonCount: item.season_count ?? undefined,
      episodeFileCount: item.episode_file_count ?? undefined,
      episodeCount: item.total_episode_count ?? undefined,
      runtime: item.runtime_minutes ?? undefined,
      sizeOnDisk: item.size_on_disk ?? undefined,
    };
  }
</script>

{#if hasAnyArr && !state.loading && items.length > 0}
  <div class="recently-added premium-card">
    <div class="card-header-premium">
      <span class="material-icons">history</span>
      <span class="label-text">RECENTLY ADDED</span>
      <a href={resolve('/library')} class="view-link-premium">
        <span class="material-icons">arrow_forward</span>
      </a>
    </div>

    <div class="scroller">
      {#each items as item (item.library_id)}
        <MediaCard item={toMediaCard(item)} viewMode="grid" />
      {/each}
    </div>
  </div>
{/if}

<style>
  .recently-added {
    width: 100%;
    margin-top: 1.5rem;
    padding-left: 0 !important;
    padding-right: 0 !important;
    overflow: visible !important;
  }

  :global(.recently-added .card-header-premium) {
    padding-left: 1.25rem !important;
    padding-right: 1.25rem !important;
    margin-bottom: 0.75rem;
  }

  .scroller {
    display: flex;
    gap: 0.875rem;
    overflow-x: auto;
    overflow-y: hidden;
    padding: 0.25rem 1.25rem 0.75rem 1.25rem;
    scroll-behavior: smooth;
    scrollbar-width: none;
  }

  .scroller::-webkit-scrollbar {
    display: none;
  }

  :global(.recently-added .scroller .media-card) {
    flex: 0 0 120px;
    width: 120px;
  }

  :global(.recently-added .scroller .poster-wrap) {
    height: 180px;
    width: 120px;
  }

  @media (max-width: 768px) {
    :global(.recently-added .scroller .media-card),
    :global(.recently-added .scroller .poster-wrap) {
      flex: 0 0 100px;
      width: 100px;
    }
    :global(.recently-added .scroller .poster-wrap) {
      height: 150px;
    }
  }

  .premium-card {
    background: var(--cui-glass, rgba(8, 10, 15, 0.8));
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid var(--cui-glass-border, rgba(255, 255, 255, 0.08));
    border-left: 1px solid var(--card-accent, var(--cui-primary));
    border-radius: var(--cui-radius-md, 12px);
    padding: 1.25rem;
    box-shadow: var(--cui-shadow-glass, 0 4px 24px rgba(0, 0, 0, 0.4));
  }

  :global(.card-header-premium) {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    flex-shrink: 0;
  }

  :global(.card-header-premium .material-icons) {
    font-size: 1.1rem;
    color: var(--cui-text-secondary);
    opacity: 0.8;
  }

  :global(.card-header-premium .label-text) {
    font-size: 0.65rem;
    font-weight: 900;
    letter-spacing: 0.2rem;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono, monospace);
  }

  :global(.view-link-premium) {
    margin-left: auto;
    color: var(--cui-text-secondary);
    text-decoration: none;
    transition: color 0.2s;
    display: flex;
    align-items: center;
  }

  :global(.view-link-premium:hover) {
    color: var(--cui-primary);
  }
</style>
