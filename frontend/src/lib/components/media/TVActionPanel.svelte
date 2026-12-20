<script lang="ts">
  import { resolve } from '$app/paths';
  import { Badge, Button } from '@media-set/core-ui';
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
    onWatchTrailer?: () => void;
    onOpenAddModal?: () => void;
    onOpenEditModal?: () => void;
    onOpenFilesModal?: () => void;
  }

  let {
    tv,
    loading,
    inLibrary,
    librarySeries,
    libraryProgress,
    contentRating,
    tags,
    onWatchTrailer,
    onOpenAddModal,
    onOpenEditModal,
    onOpenFilesModal,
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
    synced ? tvArrController.monitored : Boolean(librarySeries?.monitored ?? true),
  );
  const selectedProfile = $derived(
    tvArrController.qualityProfiles.find((p) => p.id === tvArrController.activeProfileId) ?? null,
  );

  function formatScore(score: number): number {
    return Math.round(score * 10);
  }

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
    {#if inLibrary}
      <div class="library-control">
        <Badge variant="success" size="sm" class="w-full justify-center">
          <span class="material-icons" style="font-size: 13px" aria-hidden="true"
            >video_library</span
          >
          IN LIBRARY
        </Badge>
      </div>
    {:else if !loading && tv && onOpenAddModal}
      <Button icon="library_add" size="md" width="100%" onclick={onOpenAddModal}>
        Add to Library
      </Button>
    {/if}

    {#if inLibrary && librarySeries?.id}
      <Button
        href={resolve('/library/series/[id]', { id: String(librarySeries.id) })}
        variant="secondary"
        icon="subtitles"
        size="sm"
        width="100%"
      >
        Files &amp; Subtitles
      </Button>
    {/if}

    {#if onWatchTrailer}
      <Button
        variant="ghost"
        icon="smart_display"
        size="sm"
        width="100%"
        disabled={loading}
        onclick={onWatchTrailer}>Watch Trailer</Button
      >
    {/if}
  </div>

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

      <div class="info-section-label">Community Ratings</div>
      <div class="info-row">
        <span class="label">TMDB Score</span>
        <span class="value">{formatScore(tv.vote_average)}%</span>
      </div>
      {#if tv.external_ids?.imdb_id}
        <div class="info-row">
          <span class="label">IMDb Score</span>
          <span class="value">{tv.vote_average.toFixed(1)}</span>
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
              class="link-icon"
              aria-label="Open on TMDB"
              title="Open on TMDB"
            >
              <img
                src="https://www.themoviedb.org/assets/2/v4/logos/v2/blue_square_2-d537fb228cf3ded904ef09b136fe3fec72548ebc1fea3fbbd1ad9e36364db38b.svg"
                alt="TMDB"
              />
            </a>
          {/if}
          {#if cleanImdb}
            <a
              href="https://www.imdb.com/title/{cleanImdb}"
              target="_blank"
              rel="noreferrer"
              class="link-icon"
              aria-label="Open on IMDb"
              title="Open on IMDb"
            >
              <img
                src="https://upload.wikimedia.org/wikipedia/commons/6/69/IMDB_Logo_2016.svg"
                alt="IMDb"
              />
            </a>
          {/if}
        </div>
      {/if}

      {#if inLibrary && librarySeries}
        <div class="info-section-label">Library Status</div>
        <div class="info-row">
          <span class="label">Auto-Grab</span>
          <span class="value" class:value-mint={isMonitored} class:value-muted={!isMonitored}>
            {isMonitored ? 'Active' : 'Paused'}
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
    gap: 1.5rem;
    min-width: 0;
  }
  .action-panel {
    padding: 1.15rem;
    background: color-mix(in srgb, var(--cui-primary) 5%, var(--cui-glass));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    border-radius: var(--cui-radius-card, 12px);
    position: relative;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .action-panel::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 75%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 75%);
  }
  .library-control {
    width: 100%;
    height: 31.2px;
    display: flex;
    min-width: 0;
  }
  .library-control :global(.badge) {
    display: flex;
    width: 100%;
    height: 31.2px;
    box-sizing: border-box;
    justify-content: center;
    align-items: center;
    white-space: nowrap;
    overflow: visible;
  }
  .stats-panel {
    padding: 0.5rem 0;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
    background: var(--cui-glass);
    -webkit-backdrop-filter: blur(20px);
    backdrop-filter: blur(20px);
    overflow: hidden;
    position: relative;
  }
  .stats-panel::after {
    content: '';
    position: absolute;
    bottom: 0;
    right: 0;
    width: 20px;
    height: 20px;
    background: linear-gradient(
      135deg,
      transparent 50%,
      color-mix(in srgb, var(--cui-primary) 22%, transparent) 50%
    );
    pointer-events: none;
  }
  .info-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    padding: 0.85rem 1.35rem;
    border-bottom: 1px solid var(--cui-glass-border);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      padding-left var(--cui-duration-fast) var(--cui-ease-standard);
  }
  @media (hover: hover) {
    .info-row:hover {
      background: var(--cui-surface-focus);
      padding-left: 1.55rem;
    }
  }
  .info-row:last-child {
    border-bottom: none;
  }
  .info-row .label {
    font-size: 0.65rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.15em;
    font-family: var(--cui-font-mono);
    flex-shrink: 0;
  }
  .info-row .value {
    font-size: 0.86rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    text-align: right;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    padding: 0.9rem 1.35rem 0.45rem;
    font-size: 0.6rem;
    font-weight: 900;
    color: var(--cui-primary);
    text-transform: uppercase;
    letter-spacing: 0.25em;
    background: var(--cui-surface-focus);
    border-top: 1px solid color-mix(in srgb, var(--cui-primary) 16%, var(--cui-glass-border));
  }
  .external-links {
    display: flex;
    justify-content: center;
    gap: 1.5rem;
    padding: 1.25rem;
    border-top: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
  }
  .link-icon {
    width: 40px;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0.5;
    transition:
      opacity var(--cui-duration-base) var(--cui-ease-standard),
      filter var(--cui-duration-base) var(--cui-ease-standard),
      transform var(--cui-duration-base) var(--cui-ease-standard);
    filter: grayscale(1);
  }
  @media (hover: hover) {
    .link-icon:hover {
      opacity: 1;
      filter: grayscale(0);
      transform: scale(1.1);
    }
  }
  .link-icon img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .keywords-panel {
    margin-top: 0.5rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.25rem;
  }
  .keyword-tag {
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    padding: 0.35rem 0.75rem;
    font-size: 0.65rem;
    font-weight: 600;
    color: var(--cui-text-tertiary);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
    cursor: default;
    clip-path: polygon(
      4px 0%,
      100% 0%,
      100% calc(100% - 4px),
      calc(100% - 4px) 100%,
      0% 100%,
      0% 4px
    );
  }
  @media (hover: hover) {
    .keyword-tag:hover {
      background: var(--cui-surface-active);
      color: var(--cui-primary);
      border-color: var(--cui-glass-border-active);
    }
  }
  @media (max-width: 768px) {
    .action-panel {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton::after,
    .info-row,
    .link-icon,
    .keyword-tag {
      animation: none;
      transition: none;
    }
  }
</style>
