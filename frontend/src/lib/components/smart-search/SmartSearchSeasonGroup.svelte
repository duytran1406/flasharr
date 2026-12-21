<script lang="ts">
  import SmartSearchEpisodeGroup from './SmartSearchEpisodeGroup.svelte';
  import {
    seasonPackageReleases,
    seasonCoverage,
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
    name: 'Season packs',
    overview: 'Pack titles do not verify episode coverage. Inspect contents before downloading.',
    files: packages,
  });
  const episodes = $derived(
    (season.episodes_grouped ?? []).filter((ep) => ep.episode_number !== 0),
  );
  const coverage = $derived(seasonCoverage(season, source, existingDownloads));
</script>

{#if episodes.length > 0 || packages.length > 0}
  <div class="season-section">
    <header class="season-header">
      <div>
        <h3 class="season-title">Season {season.season}</h3>
        <p>
          {coverage.covered} episodes found · {coverage.existing} owned · {coverage.sources} sources
        </p>
      </div>
      <div class="fill-rate">
        <strong>{coverage.percent === null ? 'Unknown' : `${coverage.percent}%`}</strong><span
          >fill rate</span
        >
      </div>
    </header>
    {#if coverage.total !== null}
      <progress
        max={coverage.total || 1}
        value={coverage.ready}
        aria-label={`Season ${season.season} coverage: ${coverage.ready} of ${coverage.total} episodes`}
      ></progress>
      <p class="coverage-note">
        {coverage.ready}/{coverage.total} episodes covered · {coverage.missing} gap{coverage.missing ===
        1
          ? ''
          : 's'}. Fill rate combines this source view with owned episodes.
      </p>
    {:else}
      <p class="coverage-note">
        Episode total unavailable. Found releases do not establish full-season coverage.
      </p>
    {/if}
    {#if coverage.unverifiedPacks}<p class="coverage-note">
        {coverage.unverifiedPacks} pack{coverage.unverifiedPacks === 1 ? '' : 's'} with unverified contents;
        excluded from fill rate.
      </p>{/if}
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
    min-width: 0;
    margin-block: var(--cui-space-md);
  }
  .season-header {
    flex-wrap: wrap;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0 var(--cui-space-md);
  }
  .season-title {
    margin: 0;
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }
  .season-header p,
  .coverage-note {
    margin-block: var(--cui-space-xs);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    overflow-wrap: anywhere;
  }
  .fill-rate {
    display: flex;
    gap: var(--cui-space-xs);
    align-items: baseline;
    flex-wrap: wrap;
    justify-content: flex-end;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .fill-rate strong {
    color: var(--cui-primary);
    font-size: var(--cui-text-xl);
  }
  .fill-rate span {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  progress {
    width: 100%;
    height: 4px;
    accent-color: var(--cui-primary);
  }
  .episode-list {
    display: flex;
    flex-direction: column;
    margin-top: var(--cui-space-md);
  }
</style>
