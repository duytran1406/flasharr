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
    files: packages,
  });
  const episodes = $derived(
    (season.episodes_grouped ?? []).filter((ep) => ep.episode_number !== 0),
  );
  const coverage = $derived(seasonCoverage(season, source, existingDownloads));
  const coveragePct = $derived(
    coverage.total !== null && coverage.total > 0
      ? Math.min(100, Math.round((coverage.ready / coverage.total) * 100))
      : null,
  );
  const ownedPct = $derived(
    coverage.total !== null && coverage.total > 0
      ? Math.min(100, Math.round((coverage.existing / coverage.total) * 100))
      : 0,
  );
</script>

{#if episodes.length > 0 || packages.length > 0}
  <div class="season-section">
    <header class="season-header">
      <div class="season-head-top">
        <h3 class="season-title">Season {season.season}</h3>
        <p class="coverage-note">
          {#if coverage.total !== null && coverage.total > 0}
            {coverage.ready}/{coverage.total} episodes covered · {coverage.existing} owned ·
            <strong class:gap={coverage.missing}
              >{coverage.missing} gap{coverage.missing === 1 ? '' : 's'}</strong
            >
          {:else}
            {coverage.existing} owned · Episode total unavailable; full-season coverage unknown.
          {/if}
        </p>
      </div>
      {#if coveragePct !== null}
        <div
          class="coverage-track-row"
          role="progressbar"
          aria-label={`Season ${season.season} coverage`}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={coveragePct}
        >
          <div class="coverage-track">
            <div class="coverage-fill-available" style:width={`${coveragePct}%`}></div>
            {#if ownedPct > 0}
              <div class="coverage-fill-owned" style:width={`${ownedPct}%`}></div>
            {/if}
          </div>
          <span class="coverage-pct" class:is-complete={coverage.missing === 0}>
            {coveragePct}%
          </span>
        </div>
      {/if}
    </header>
    {#if coverage.unverifiedPacks}<p class="coverage-note gap">
        {coverage.unverifiedPacks} pack{coverage.unverifiedPacks === 1 ? '' : 's'} with unverified contents;
        excluded from coverage.
      </p>{/if}
    <div class="episode-list u044-group">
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
    margin-block: var(--cui-space-lg);
    font-variant-numeric: tabular-nums;
  }
  .season-section:last-child {
    margin-bottom: 0;
  }
  .season-header {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: 4px 0 8px 12px;
    box-shadow: inset 3px 0 var(--cui-primary);
    border-bottom: 1px solid var(--cui-line);
  }
  .season-head-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs) var(--cui-space-md);
  }
  .season-title {
    margin: 0;
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }
  .coverage-note {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    margin: 0;
  }
  .coverage-track-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
  }
  .coverage-track {
    position: relative;
    flex: 1;
    height: 6px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-3);
    overflow: hidden;
  }
  .coverage-fill-available,
  .coverage-fill-owned {
    position: absolute;
    inset-block: 0;
    inset-inline-start: 0;
    border-radius: inherit;
    transition: width var(--cui-duration-base) var(--cui-ease-out);
  }
  .coverage-fill-available {
    background: var(--cui-primary);
  }
  .coverage-fill-owned {
    background: var(--cui-success);
  }
  .coverage-pct {
    min-width: 3.5ch;
    text-align: end;
    font: 600 var(--cui-text-xs)/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
  }
  .coverage-pct.is-complete {
    color: var(--cui-success);
  }
  .gap {
    color: var(--cui-warning);
  }
  .episode-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: var(--cui-space-sm);
  }
  @media (prefers-reduced-motion: reduce) {
    .coverage-fill-available,
    .coverage-fill-owned {
      transition: none;
    }
  }
</style>
