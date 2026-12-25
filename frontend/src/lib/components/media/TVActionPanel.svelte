<script lang="ts">
  import { Library, SlidersHorizontal, TextSearch } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Button, PrimaryButton } from '@media-set/core-ui';
  import type { TMDBTVShowDetails } from '$lib/services/tmdb';
  import type { SonarrSeries } from '$lib/stores/arr';
  import type { LibraryProgress } from './TVDetailHero.svelte';
  import { realExternalId } from '$lib/services/libraryCrud';

  interface Props {
    tv: TMDBTVShowDetails | null;
    loading: boolean;
    inLibrary: boolean;
    librarySeries: SonarrSeries | null;
    libraryProgress: LibraryProgress | null;
    contentRating: string;
    tags: { id?: number; name: string }[];
    onSmartSearch: () => void;
    ratingSource: string;
  }

  let {
    tv,
    loading,
    inLibrary,
    librarySeries,
    libraryProgress,
    contentRating,
    tags,
    onSmartSearch,
    ratingSource,
  }: Props = $props();

  function formatFirstAir(dateStr: string, fallbackYear?: number): string {
    if (dateStr) {
      const parsed = new Date(dateStr);
      if (!Number.isNaN(parsed.getTime())) {
        return new Intl.DateTimeFormat(undefined, {
          year: 'numeric',
          month: 'short',
          day: 'numeric',
        }).format(parsed);
      }
    }
    return fallbackYear ? String(fallbackYear) : 'TBA';
  }
</script>

<aside class="detail-sidebar">
  <div class="action-panel glass-panel">
    {#if inLibrary && librarySeries?.id}
      <Button
        href={resolve('/library/series/[id]', { id: String(librarySeries.id) })}
        variant="secondary"
        size="md"
        width="100%"
      >
        <SlidersHorizontal size={16} aria-hidden="true" />
        <span>Manage</span>
        {#if libraryProgress}
          <span class="manage-meta">{libraryProgress.acquired}/{libraryProgress.total} ep</span>
        {/if}
      </Button>
    {:else}
      <div class="library-status-pill" role="status">
        <span class="status-dot" aria-hidden="true"></span>
        <Library size={15} aria-hidden="true" />
        <span>Not in Library</span>
      </div>
    {/if}
    <PrimaryButton size="md" width="100%" disabled={loading} onclick={onSmartSearch}>
      <TextSearch size={18} aria-hidden="true" /> Smart Search
    </PrimaryButton>
  </div>

  <div class="stats-panel bento-card">
    {#if loading}
      {#each [1, 2, 3, 4] as idx (idx)}
        <div class="info-row">
          <div class="skeleton skeleton-small-text" style="width:30%"></div>
        </div>
      {/each}
    {:else if tv}
      <div class="info-row">
        <span class="label">Status</span>
        <span class="value value-primary">{tv.status || 'Unknown'}</span>
      </div>

      <div class="info-section-label">Broadcast</div>
      <div class="info-row">
        <span class="label">First Air</span>
        <span class="value">{formatFirstAir(tv.first_air_date, librarySeries?.year)}</span>
      </div>
      <div class="info-row">
        <span class="label">Rating</span>
        <span class="value value-gold">{contentRating}</span>
      </div>
      <div class="info-row">
        <span class="label">Seasons</span>
        <span class="value">{tv.number_of_seasons}</span>
      </div>
      <div class="info-row">
        <span class="label">Episodes</span>
        <span class="value">{tv.number_of_episodes}</span>
      </div>
      {#if tv.episode_run_time.length > 0}
        <div class="info-row">
          <span class="label">Runtime</span>
          <span class="value">{tv.episode_run_time[0]}m</span>
        </div>
      {/if}

      {#if tv.vote_average > 0}
        <div class="info-section-label">Scores</div>
        <div class="info-row">
          <span class="label">{ratingSource} score</span>
          <span class="value">{Math.round(tv.vote_average * 10)}%</span>
        </div>
      {/if}

      <div class="info-row">
        <span class="label">Language</span>
        <span class="value">{(tv.original_language || 'N/A').toUpperCase()}</span>
      </div>

      {@const cleanTmdb = realExternalId(tv.id)}
      {@const cleanImdb = tv.external_ids?.imdb_id}
      {#if cleanTmdb !== null || cleanImdb}
        <div class="external-links">
          {#if cleanTmdb !== null}
            <a
              href="https://www.themoviedb.org/tv/{cleanTmdb}"
              target="_blank"
              rel="noreferrer"
              class="link-icon"
              aria-label="Open on TMDB"
            >
              <img src="/images/integrations/tmdb.svg" alt="TMDB" />
            </a>
          {/if}
          {#if cleanImdb}
            <a
              href="https://www.imdb.com/title/{cleanImdb}"
              target="_blank"
              rel="noreferrer"
              class="link-icon"
              aria-label="Open on IMDb"
            >
              <span class="imdb-mark">IMDb</span>
            </a>
          {/if}
        </div>
      {/if}
    {/if}
  </div>

  {#if tags.length > 0}
    <div class="keywords-panel">
      {#each tags.slice(0, 10) as tag (tag.id ?? tag.name)}
        <span class="keyword-tag">{tag.name}</span>
      {/each}
    </div>
  {/if}
</aside>

<style>
  .skeleton {
    position: relative;
    overflow: hidden;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  .skeleton:after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
    animation: shimmer 2s infinite linear;
  }
  @keyframes shimmer {
    0% {
      transform: translate(-100%);
    }
    to {
      transform: translate(100%);
    }
  }
  .skeleton-small-text {
    width: 80%;
    height: 0.8rem;
    margin-bottom: var(--cui-space-xxs);
  }
  .external-links {
    display: flex;
    justify-content: flex-start;
    gap: var(--cui-space-md);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-top: 1px solid var(--cui-line);
  }
  .link-icon {
    width: 44px;
    height: var(--cui-touch-min);
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0.9;
    text-decoration: none;
    transition: opacity var(--cui-duration-fast) var(--cui-ease-out);
  }
  .link-icon:hover,
  .link-icon:focus-visible {
    opacity: 1;
  }
  .link-icon img {
    max-width: 100%;
    max-height: 26px;
    object-fit: contain;
  }
  .imdb-mark {
    color: var(--cui-on-primary);
    background: var(--cui-gold);
    padding: 2px 4px;
    border-radius: var(--cui-radius-sm);
    font-weight: 800;
    font-size: var(--cui-text-xs);
  }
  .keywords-panel {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
    padding: 0;
  }
  .keyword-tag {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-sm);
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    font-size: var(--cui-text-xs);
    font-weight: 500;
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }
  .info-row .value.value-primary {
    color: var(--cui-primary);
  }
  .info-row .value.value-gold {
    color: var(--cui-gold);
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton:after {
      animation: none;
    }
    .link-icon {
      transition: none;
    }
  }
</style>
