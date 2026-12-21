<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Captions, ExternalLink, Play } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Button } from '@media-set/core-ui';
  import type { TMDBTVShowDetails } from '$lib/services/tmdb';
  import { formatDiskSize, type SonarrSeries } from '$lib/stores/arr';
  import type { LibraryProgress } from './TVDetailHero.svelte';
  import { realExternalId } from './libraryCrud';
  import { tvArrController } from './libraryTitleController.svelte';

  interface Props {
    tv: TMDBTVShowDetails | null;
    loading: boolean;
    inLibrary: boolean;
    librarySeries: SonarrSeries | null;
    libraryProgress: LibraryProgress | null;
    contentRating: string;
    tags: { id?: number; name: string }[];
    discovery: Snippet;
    onWatchTrailer?: () => void;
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
    discovery,
    onWatchTrailer,
    ratingSource,
  }: Props = $props();

  $effect(() => {
    if (inLibrary && librarySeries) {
      tvArrController.sync({
        id: librarySeries.id,
        title: librarySeries.title,
        monitored: librarySeries.monitored,
        path: librarySeries.path,
        qualityProfileId: librarySeries.qualityProfileId,
      });
    } else if (!inLibrary) {
      tvArrController.sync(null);
    }
  });

  const synced = $derived(
    tvArrController.titleId !== null && tvArrController.titleId === librarySeries?.id,
  );
  const isMonitored = $derived(
    synced ? tvArrController.monitored : Boolean(librarySeries?.monitored),
  );
  const selectedProfile = $derived(
    tvArrController.qualityProfiles.find((p) => p.id === tvArrController.activeProfileId) ?? null,
  );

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
  {#if inLibrary && librarySeries?.id}
    <div class="action-panel glass-panel">
      <div class="sidebar-card-title">Media</div>
      <Button
        href={resolve('/library/series/[id]', { id: String(librarySeries.id) })}
        variant="secondary"
        size="sm"
        width="100%"
      >
        <Captions size={16} aria-hidden="true" /> Files &amp; Subtitles
      </Button>
      {#if onWatchTrailer}
        <Button variant="ghost" size="sm" width="100%" disabled={loading} onclick={onWatchTrailer}
          ><Play size={16} aria-hidden="true" /> Watch Trailer</Button
        >
      {/if}
    </div>
  {:else if !inLibrary}
    {@render discovery()}
  {/if}
  <div class="stats-panel glass-panel">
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

      <div class="info-section-label">Broadcast Details</div>
      <div class="info-row">
        <span class="label">First Air</span>
        <span class="value">{formatFirstAir(tv.first_air_date, librarySeries?.year)}</span>
      </div>
      <div class="info-row">
        <span class="label">Content rating</span>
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
        <div class="info-row">
          <span class="label">{ratingSource} rating</span>
          <span class="value">{tv.vote_average.toFixed(1)} / 10</span>
        </div>
      {/if}

      <div class="info-row">
        <span class="label">Language</span>
        <span class="value">{(tv.original_language || 'N/A').toUpperCase()}</span>
      </div>

      {@const cleanTmdb = realExternalId(tv.id)}
      {@const cleanImdb = tv.external_ids?.imdb_id || (synced ? tvArrController.imdbId : null)}
      {#if cleanTmdb !== null || cleanImdb}
        <div class="external-links">
          {#if cleanTmdb !== null}
            <a
              href="https://www.themoviedb.org/tv/{cleanTmdb}"
              target="_blank"
              rel="noreferrer"
              class="ext-link-pill"
              aria-label="Open on TMDB"
            >
              <span>TMDB</span>
              <ExternalLink size={16} aria-hidden="true" />
            </a>
          {/if}
          {#if cleanImdb}
            <a
              href="https://www.imdb.com/title/{cleanImdb}"
              target="_blank"
              rel="noreferrer"
              class="ext-link-pill is-gold"
              aria-label="Open on IMDb"
            >
              <span>IMDb</span>
              <ExternalLink size={16} aria-hidden="true" />
            </a>
          {/if}
        </div>
      {/if}

      {#if inLibrary && librarySeries}
        <div class="info-section-label">IN LIBRARY</div>
        <div class="info-row">
          <span class="label">Monitoring</span>
          <span class="value" class:value-mint={isMonitored} class:value-muted={!isMonitored}>
            {isMonitored ? 'On' : 'Off'}
          </span>
        </div>
        {#if tvArrController.activeProfileName || selectedProfile}
          <div class="info-row">
            <span class="label">Profile</span>
            <span class="value">{selectedProfile?.name ?? tvArrController.activeProfileName}</span>
          </div>
        {/if}
        {#if libraryProgress}
          <div class="info-row">
            <span class="label">Acquired</span>
            <span class="value">{libraryProgress.acquired}/{libraryProgress.total}</span>
          </div>
          <div class="info-row">
            <span class="label">On Disk</span>
            <span class="value">{formatDiskSize(libraryProgress.sizeOnDisk)}</span>
          </div>
        {/if}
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
    border-radius: var(--cui-radius-md);
  }
  .skeleton::after {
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
    margin-bottom: 0.4rem;
  }
  .detail-sidebar {
    position: relative;
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
    min-width: 0;
  }
  .action-panel {
    padding: 1.25rem;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .action-panel::before {
    inset: 0 auto 0 0;
    width: 4px;
    height: auto;
    background: var(--cui-primary);
    box-shadow: 0 0 15px var(--cui-primary);
  }
  .action-panel :global(.flasharr-btn) {
    width: 100%;
    min-height: var(--cui-touch-min);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 25%, var(--cui-glass-border));
  }
  .sidebar-card-title,
  .info-section-label {
    font: 800 var(--cui-text-xs)/1.3 var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.13em;
    color: var(--cui-primary);
    margin: 0;
  }
  .stats-panel {
    padding: 0.5rem 1.25rem;
  }
  .info-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    padding: 0.625rem 0;
    border-bottom: 1px solid var(--cui-glass-border);
  }
  .info-row:last-child {
    border-bottom: none;
  }
  .info-row .label {
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }
  .info-row .value {
    font-size: 0.84rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    text-align: end;
    overflow-wrap: anywhere;
  }
  .info-row .value.value-primary {
    color: var(--cui-primary);
  }
  .info-row .value.value-gold {
    color: var(--cui-gold);
  }
  .info-row .value.value-mint {
    color: var(--cui-secondary);
  }
  .info-row .value.value-muted {
    color: var(--cui-text-secondary);
  }
  .info-section-label {
    padding: var(--cui-space-md) 0 var(--cui-space-xxs);
    font-variant-caps: all-small-caps;
    letter-spacing: 0.03em;
  }
  .external-links {
    display: flex;
    gap: 0.6rem;
    padding: 0.75rem 0;
    flex-wrap: wrap;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-0) 40%, transparent);
  }
  .ext-link-pill {
    flex: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-height: var(--cui-touch-min);
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-primary);
    text-decoration: none;
    font-family: var(--cui-font-mono);
    font-size: 0.76rem;
    font-weight: 700;
    transition:
      border-color 150ms var(--cui-ease-standard),
      background 150ms var(--cui-ease-standard);
  }
  .ext-link-pill.is-gold {
    color: var(--cui-gold);
  }
  .ext-link-pill:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  @media (hover: hover) {
    .ext-link-pill:hover {
      border-color: var(--cui-primary);
      background: var(--cui-surface-hover);
    }
  }
  .keywords-panel {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .keyword-tag {
    overflow-wrap: anywhere;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    padding: 0.25rem 0.65rem;
    font-size: var(--cui-text-xs);
    font-weight: 600;
    color: var(--cui-text-secondary);
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton::after,
    .ext-link-pill {
      animation: none;
      transition: none;
    }
  }
</style>
