<script lang="ts">
  import SmartSearchEpisodeGroup from './SmartSearchEpisodeGroup.svelte';
  import {
    seasonPackageReleases,
    type RawSearchResult,
    type SmartSearchEpisodeGroupLike,
    type SmartSearchSeasonLike,
    type SourceFilter,
  } from './resultUtils';

  interface Props {
    season: SmartSearchSeasonLike;
    existingDownloads?: Set<string>;
    expandedEpisodes?: Record<string, boolean>;
    source?: SourceFilter;
    onToggleEpisode?: (key: string) => void;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
    onManualAdd?: (season: number, episode: SmartSearchEpisodeGroupLike) => void;
  }

  let {
    season,
    existingDownloads = new Set(),
    expandedEpisodes = {},
    source = 'best',
    onToggleEpisode,
    onDownload,
    onDetails,
    onManualAdd,
  }: Props = $props();

  const packages = $derived(seasonPackageReleases(season, source));
  const packsEntry = $derived<SmartSearchEpisodeGroupLike>({
    episode_number: 'PACKS',
    name: 'Full-Season Packs',
    overview: `${packages.length} season pack${packages.length === 1 ? '' : 's'} covering multiple episodes in one download`,
    files: packages,
  });
  const episodes = $derived(
    (season.episodes_grouped ?? []).filter((ep) => ep.episode_number !== 0),
  );
</script>

{#if episodes.length > 0 || packages.length > 0}
  <div class="season-section">
    <h3 class="season-title">{season.season === 0 ? 'Specials' : `Season ${season.season}`}</h3>
    <div class="episode-list">
      {#if packages.length > 0}
        <SmartSearchEpisodeGroup
          ep={packsEntry}
          season={season.season}
          expanded={expandedEpisodes[`packs-${season.season}`]}
          {source}
          onToggle={() => onToggleEpisode?.(`packs-${season.season}`)}
          {onDownload}
          {onDetails}
        />
      {/if}
      {#each episodes as ep (ep.episode_number)}
        {@const key = `ep-${season.season}-${ep.episode_number}`}
        {@const code = `S${String(season.season).padStart(2, '0')}E${String(ep.episode_number).padStart(2, '0')}`}
        <SmartSearchEpisodeGroup
          {ep}
          season={season.season}
          seasonData={season}
          expanded={expandedEpisodes[key]}
          isDownloaded={existingDownloads.has(code)}
          {source}
          onToggle={() => onToggleEpisode?.(key)}
          {onDownload}
          {onDetails}
          onManualAdd={() => onManualAdd?.(season.season, ep)}
        />
      {/each}
    </div>
  </div>
{/if}

<style>
  .season-section {
    margin-bottom: 2rem;
  }

  .season-title {
    display: inline-flex;
    align-items: center;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.82rem;
    font-weight: 800;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--cui-primary);
    margin: 0 0 1rem;
    padding: 0.4rem 0.75rem;
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-glass));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
  }

  .episode-list {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
</style>
