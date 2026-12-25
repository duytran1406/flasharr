<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { Badge, Disclosure } from '@media-set/core-ui';
  import { Clock, ListX, TextSearch } from 'lucide-svelte';
  import { getPosterUrl } from '$lib/services/tmdb';
  import type { TMDBEpisode, TMDBSeasonDetails, TMDBTVShowDetails } from '$lib/services/tmdb';
  import { ui } from '$lib/stores/ui.svelte';
  import { realExternalId } from '$lib/services/libraryCrud';

  interface Props {
    tv: TMDBTVShowDetails | null;
    seasonDetails: TMDBSeasonDetails | null;
    selectedSeason?: number | null;
    loading: boolean;
    loadingSeason: boolean;
    onSeasonChange: (season: number) => void;
    onEpisodeSearch: (episode: TMDBEpisode) => void;
    /** true = in library, false = missing, null/undefined = unknown */
    getEpisodeAcquisition: (season: number, episode: number) => boolean | null | undefined;
  }

  let {
    tv,
    seasonDetails,
    selectedSeason = $bindable(),
    loading,
    loadingSeason,
    onSeasonChange,
    onEpisodeSearch,
    getEpisodeAcquisition,
  }: Props = $props();

  let collapsedActive = $state(false);
  const regularSeasons = $derived((tv?.seasons ?? []).filter((s) => s.season_number > 0));

  const dateFormatter = new Intl.DateTimeFormat(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });

  function isReleased(episode: TMDBEpisode): boolean {
    if (!episode.air_date) return false;
    return new Date(episode.air_date) <= new Date();
  }

  function formatAirDate(dateStr?: string | null): string {
    if (!dateStr) return 'TBA';
    const parsed = new Date(dateStr);
    if (Number.isNaN(parsed.getTime())) return 'TBA';
    return dateFormatter.format(parsed);
  }

  function handleSeasonSelect(e: Event & { currentTarget: HTMLSelectElement }) {
    const season = Number(e.currentTarget.value);
    collapsedActive = false;
    selectedSeason = season;
    onSeasonChange(season);
  }

  function toggleSeasonAccordion(seasonNum: number) {
    if (selectedSeason === seasonNum) {
      collapsedActive = !collapsedActive;
    } else {
      collapsedActive = false;
      selectedSeason = seasonNum;
      onSeasonChange(seasonNum);
    }
  }

  function openInteractiveSeasonSearch(seasonNum: number) {
    if (!tv) return;
    const yearStr = tv.first_air_date ? tv.first_air_date.slice(0, 4) : undefined;
    const cleanTmdb = realExternalId(tv.id);
    const cleanTvdb = realExternalId(tv.external_ids?.tvdb_id);
    ui.openSmartSearch(
      {
        tmdbId: cleanTmdb ? String(cleanTmdb) : '',
        tvdbId: cleanTvdb ? String(cleanTvdb) : undefined,
        imdbId: tv.external_ids?.imdb_id || undefined,
        type: 'tv',
        title: tv.name,
        year: yearStr,
        season: seasonNum,
      },
      {
        mode: 'season',
        context: {
          source: 'tv-season-header',
          tmdbId: cleanTmdb ?? undefined,
        },
      },
    );
  }

  const groupId = $props.id();
</script>

{#snippet loadingEpisodes()}
  {#each [1, 2, 3] as i (i)}
    <div class="episode-card skeleton-bg">
      <div class="episode-thumbnail skeleton"></div>
      <div class="episode-info">
        <div class="skeleton skeleton-title" style="height:1.5rem;width:60%"></div>
        <div class="skeleton skeleton-text" style="margin-top:1rem"></div>
        <div class="skeleton skeleton-text"></div>
      </div>
    </div>
  {/each}
{/snippet}

<section class="seasons-section">
  <div class="section-header">
    <h2 class="section-label cui-heading">
      {#if !loading && selectedSeason != null}
        {@const sn = selectedSeason}
        <button
          type="button"
          class="season-heading u044-q"
          id="{groupId}-{sn}-trigger"
          aria-controls="{groupId}-{sn}"
          aria-expanded={!collapsedActive}
          onclick={() => toggleSeasonAccordion(sn)}
        >
          Seasons <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
        </button>
        <button
          type="button"
          class="cui-icon-button"
          aria-label={`Interactive search Season ${sn}`}
          title={`Interactive search Season ${sn} (Smart Search)`}
          onclick={() => openInteractiveSeasonSearch(sn)}
        >
          <TextSearch size={16} aria-hidden="true" />
        </button>
      {:else}
        Seasons
      {/if}
    </h2>
    {#if !loading && tv && regularSeasons.length > 1}
      <select
        class="season-selector cui-field"
        aria-label="Select season"
        value={selectedSeason}
        onchange={handleSeasonSelect}
      >
        {#each regularSeasons as season (season.season_number)}
          <option value={season.season_number}>Season {season.season_number}</option>
        {/each}
      </select>
    {/if}
  </div>

  {#if loading}
    <div class="episodes-list">{@render loadingEpisodes()}</div>
  {:else if regularSeasons.length > 0}
    <div class="accordions-stack u044-group bento-card">
      {#each regularSeasons.filter((s) => s.season_number === selectedSeason) as season (season.season_number)}
        {@const sn = season.season_number}
        {@const isExpanded = selectedSeason === sn && !collapsedActive}
        <div class="season-accordion" class:is-expanded={isExpanded}>
          <div class:episodes-list={isExpanded}>
            <Disclosure bodyOnly id="{groupId}-{sn}" open={isExpanded}>
              {#if loadingSeason}
                {@render loadingEpisodes()}
              {:else if seasonDetails && seasonDetails.season_number === sn && seasonDetails.episodes.length > 0}
                {#each seasonDetails.episodes as episode (episode.id ?? episode.episode_number)}
                  {@const released = isReleased(episode)}
                  {@const acq = getEpisodeAcquisition(
                    episode.season_number,
                    episode.episode_number,
                  )}
                  <div class="episode-card" class:episode-unreleased={!released}>
                    <div class="episode-thumbnail">
                      <img
                        src={getPosterUrl(episode.still_path, 'w500') ||
                          '/images/placeholder-poster.svg'}
                        alt=""
                        loading="lazy"
                      />
                      <div class="ep-badge">
                        <Badge variant="episode" size="xs" noDot>EP {episode.episode_number}</Badge>
                      </div>
                      {#if !released}
                        <div class="coming-soon-overlay">
                          <Clock size={32} aria-hidden="true" />
                        </div>
                      {/if}
                    </div>
                    <div class="episode-info">
                      <div class="episode-header">
                        <div class="episode-title-row">
                          <h4 class="episode-name">{episode.name}</h4>
                          {#if released}
                            <span class="episode-date">{formatAirDate(episode.air_date)}</span>
                          {:else}
                            <span class="coming-soon-tag">
                              <Clock size={12} aria-hidden="true" />
                              {formatAirDate(episode.air_date)}
                            </span>
                          {/if}
                        </div>
                        <div class="episode-actions">
                          <div class="col-status">
                            {#if !released}
                              <Badge tone="neutral" size="xs">Unaired</Badge>
                            {:else if acq === true}
                              <Badge tone="success" size="xs" dot>On Disk</Badge>
                            {:else if acq === false}
                              <Badge tone="warning" size="xs" dot>Missing</Badge>
                            {/if}
                          </div>
                          {#if released}
                            <button
                              type="button"
                              class="cui-icon-button"
                              aria-label={`Find release for Season ${episode.season_number} Episode ${episode.episode_number}: ${episode.name}`}
                              title="Interactive Search (Smart Search)"
                              onclick={() => onEpisodeSearch(episode)}
                            >
                              <TextSearch size={16} aria-hidden="true" />
                            </button>
                          {/if}
                        </div>
                      </div>
                      <p class="episode-overview">
                        {episode.overview || 'No overview available.'}
                      </p>
                    </div>
                  </div>
                {/each}
              {:else}
                <div class="episodes-empty">
                  <ListX size={24} aria-hidden="true" />
                  <p>No episodes listed for this season yet.</p>
                </div>
              {/if}
            </Disclosure>
          </div>
        </div>
      {/each}
    </div>
  {:else}
    <div class="episodes-list">
      <div class="episodes-empty">
        <ListX size={24} aria-hidden="true" />
        <p>No seasons available yet.</p>
      </div>
    </div>
  {/if}
</section>

<style>
  .skeleton-bg {
    position: relative;
    overflow: hidden;
  }
  .skeleton-bg:after,
  .skeleton:after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, var(--cui-surface-hover), transparent);
    animation: shimmer 2s infinite linear;
  }
  .skeleton {
    position: relative;
    overflow: hidden;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  @keyframes shimmer {
    0% {
      transform: translate(-100%);
    }
    to {
      transform: translate(100%);
    }
  }
  .skeleton-title {
    margin-bottom: var(--cui-space-xs);
  }
  .skeleton-text {
    width: 100%;
    height: 1rem;
    margin-bottom: var(--cui-space-sm);
  }
  .seasons-section {
    margin-bottom: 0;
    container-type: inline-size;
  }
  .section-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--cui-space-md);
    margin-bottom: var(--cui-space-md);
  }
  .section-header .section-label {
    margin: 0;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .season-selector {
    width: auto;
    cursor: pointer;
  }
  .season-selector:focus-visible,
  .section-header button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .episodes-list {
    display: flex;
    flex-direction: column;
  }
  .episode-card {
    display: flex;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  .episode-card + .episode-card {
    border-top: 1px solid var(--cui-line);
  }
  @media (hover: hover) {
    .episode-card:hover {
      background: var(--cui-surface-hover);
    }
  }
  .episode-unreleased {
    opacity: 0.72;
  }
  .episode-thumbnail {
    position: relative;
    width: 180px;
    aspect-ratio: 16 / 9;
    flex-shrink: 0;
    overflow: hidden;
    border-radius: var(--cui-radius-tag);
    background: var(--cui-surface-2);
  }
  .episode-thumbnail img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .ep-badge {
    position: absolute;
    left: var(--cui-space-xs);
    bottom: var(--cui-space-xs);
  }
  .coming-soon-overlay {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--cui-surface-0) 60%, transparent);
    color: var(--cui-text-secondary);
  }
  .coming-soon-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-warning);
  }
  .episode-info {
    flex: 1;
    min-width: 0;
  }
  .episode-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    margin-bottom: var(--cui-space-xs);
  }
  .episode-title-row {
    flex: 1;
    min-width: 0;
  }
  .episode-name {
    font: 700 var(--cui-text-lg)/1.3 var(--cui-font-heading);
    margin: 0 0 2px;
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .episode-date {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }
  .episode-overview {
    font-size: var(--cui-text-sm);
    line-height: 1.55;
    color: var(--cui-text-secondary);
    text-wrap: pretty;
    margin: 0;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .episode-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-shrink: 0;
  }
  .episodes-empty {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-lg) var(--cui-space-md);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }
  .episodes-empty p {
    margin: 0;
  }
  .col-status :global(.badge) {
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .season-heading {
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    display: inline-flex;
    align-items: center;
    background: none;
    border: 0;
    padding: 0;
    color: inherit;
    cursor: pointer;
    font: inherit;
  }
  @container (max-width: 42rem) {
    .episode-card {
      gap: var(--cui-space-sm);
    }
    .episode-thumbnail {
      width: 140px;
    }
  }
  @container (max-width: 32rem) {
    .episode-card {
      flex-direction: column;
    }
    .episode-thumbnail {
      width: 100%;
    }
  }
  @media (max-width: 768px) {
    .section-header {
      gap: var(--cui-space-xs);
      flex-wrap: wrap;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton-bg:after,
    .skeleton:after {
      animation: none;
    }
    .episode-card {
      transition: none;
    }
  }
</style>
