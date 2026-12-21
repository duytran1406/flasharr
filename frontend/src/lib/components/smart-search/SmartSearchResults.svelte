<script lang="ts">
  import SmartSearchTvResults from './SmartSearchTvResults.svelte';
  import SmartSearchMovieResults from './SmartSearchMovieResults.svelte';
  import {
    enrichSmartSearchResponse,
    type RawSearchResult,
    type SmartSearchEpisodeGroupLike,
    type SmartSearchResponseLike,
    type SourceFilter,
  } from './resultUtils';

  interface Props {
    results: SmartSearchResponseLike;
    existingDownloads?: Set<string>;
    expandedEpisodes?: Record<string, boolean>;
    source?: SourceFilter;
    mediaType?: 'movie' | 'tv';
    targetSeason?: number | null;
    onSelectSource?: (source: SourceFilter) => void;
    onToggleEpisode?: (key: string) => void;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
    onManualAdd?: (season?: number, episode?: SmartSearchEpisodeGroupLike) => void;
  }

  let {
    results,
    existingDownloads,
    expandedEpisodes,
    source,
    mediaType,
    targetSeason,
    onSelectSource,
    onToggleEpisode,
    onDownload,
    onDetails,
    onManualAdd,
  }: Props = $props();

  const enrichedResults = $derived(enrichSmartSearchResponse(results));
  const showTvSeasons = $derived(
    mediaType !== 'movie' && (enrichedResults?.seasons?.length ?? 0) > 0,
  );
</script>

<!-- TV responses carry seasons[].episodes_grouped[]; movie responses carry groups[].files[]. -->
<div class="results-container">
  {#if showTvSeasons}
    <SmartSearchTvResults
      results={enrichedResults}
      {existingDownloads}
      {expandedEpisodes}
      {source}
      {targetSeason}
      {onToggleEpisode}
      {onDownload}
      {onDetails}
      {onManualAdd}
      {onSelectSource}
    />
  {/if}
  {#if (enrichedResults?.groups?.length ?? 0) > 0}
    {#if showTvSeasons}<h3>Unmatched releases · episode coverage unknown</h3>{/if}
    <SmartSearchMovieResults
      results={{ ...enrichedResults, seasons: [] }}
      {source}
      {onDownload}
      {onDetails}
      {onManualAdd}
      {onSelectSource}
    />
  {/if}
</div>

<style>
  .results-container {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
</style>
