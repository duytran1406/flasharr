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
    targetSeason,
    onSelectSource,
    onToggleEpisode,
    onDownload,
    onDetails,
    onManualAdd,
  }: Props = $props();

  const enrichedResults = $derived(enrichSmartSearchResponse(results));
</script>

<!-- TV responses carry seasons[].episodes_grouped[]; movie responses carry groups[].files[]. -->
<div class="results-container">
  {#if (enrichedResults?.seasons?.length ?? 0) > 0}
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
  {:else if (enrichedResults?.groups?.length ?? 0) > 0}
    <SmartSearchMovieResults
      results={enrichedResults}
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
