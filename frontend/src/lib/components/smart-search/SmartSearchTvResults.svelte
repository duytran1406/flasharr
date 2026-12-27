<script lang="ts">
  import SmartSearchSeasonGroup from './SmartSearchSeasonGroup.svelte';
  import {
    seasonsHaveReleases,
    type RawSearchResult,
    type SmartSearchEpisodeGroupLike,
    type SmartSearchResponseLike,
    type SmartSearchSeasonLike,
    type SourceFilter,
  } from './resultUtils';

  interface Props {
    results: SmartSearchResponseLike;
    existingDownloads?: Set<string>;
    expandedEpisodes?: Record<string, boolean>;
    source?: SourceFilter;
    targetSeason?: number | null;
    targetEpisode?: number | null;
    onToggleEpisode?: (key: string) => void;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
    onManualAdd?: (season: number, episode: SmartSearchEpisodeGroupLike) => void;
    onSelectSource?: (source: SourceFilter) => void;
  }

  let {
    results,
    existingDownloads = new Set(),
    expandedEpisodes = {},
    source = 'all',
    targetSeason = null,
    targetEpisode = null,
    onToggleEpisode,
    onDownload,
    onDetails,
    onManualAdd,
    onSelectSource,
  }: Props = $props();

  // Specials are hidden; a targeted search only shows the requested season.
  const seasons = $derived(
    (results?.seasons ?? []).filter(
      (season: SmartSearchSeasonLike) =>
        season.season !== 0 && (!targetSeason || Number(season.season) === targetSeason),
    ),
  );
  const hasReleases = $derived(seasonsHaveReleases(seasons, source));
</script>

{#if !hasReleases}
  <div class="filtered-empty" role="status">
    <span>No {source === 'all' ? '' : `${source} `}episodes in this view.</span>
    {#if source !== 'all'}
      <button
        type="button"
        class="cui-button"
        data-variant="ghost"
        onclick={() => onSelectSource?.('all')}>Show all sources</button
      >
    {/if}
  </div>
{/if}
{#each seasons as season (season.season)}
  <SmartSearchSeasonGroup
    {season}
    {existingDownloads}
    {expandedEpisodes}
    {source}
    {targetEpisode}
    {onToggleEpisode}
    {onDownload}
    {onDetails}
    {onManualAdd}
  />
{/each}

<style>
  .filtered-empty {
    margin-top: var(--cui-space-md);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }
</style>
