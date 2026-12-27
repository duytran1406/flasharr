<script lang="ts">
  import type { SourceRow } from '$lib/stores/search.reducer';
  import SmartSearchSourceTabs from './SmartSearchSourceTabs.svelte';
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
    sourceStatuses?: SourceRow[];
    existingDownloads?: Set<string>;
    expandedEpisodes?: Record<string, boolean>;
    source?: SourceFilter;
    mediaType?: 'movie' | 'tv';
    targetSeason?: number | null;
    targetEpisode?: number | null;
    onSmartGrab?: () => void;
    onClearCache?: () => void;
    cacheLabel?: string | null;
    onSelectSource?: (source: SourceFilter) => void;
    onToggleEpisode?: (key: string) => void;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
    onManualAdd?: (season?: number, episode?: SmartSearchEpisodeGroupLike) => void;
  }

  let {
    results,
    sourceStatuses = [],
    existingDownloads,
    expandedEpisodes,
    source,
    mediaType,
    targetSeason,
    targetEpisode = null,
    onSmartGrab,
    onClearCache,
    cacheLabel = null,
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
  const showReleases = $derived((enrichedResults.groups?.length ?? 0) > 0);
</script>

<!-- TV responses carry seasons[].episodes_grouped[]; movie responses carry groups[].files[]. -->
<SmartSearchSourceTabs
  {sourceStatuses}
  {onSmartGrab}
  {onClearCache}
  {cacheLabel}
  results={enrichedResults}
  active={source}
  onSelect={onSelectSource}
  onManualAdd={mediaType === 'movie' && onManualAdd ? () => onManualAdd() : undefined}
>
  {#if showTvSeasons}
    <SmartSearchTvResults
      results={enrichedResults}
      {existingDownloads}
      {expandedEpisodes}
      {source}
      {targetSeason}
      {targetEpisode}
      {onToggleEpisode}
      {onDownload}
      {onDetails}
      {onManualAdd}
      {onSelectSource}
    />
  {/if}
  {#if showReleases}
    {#if showTvSeasons}<h3>Unmatched releases · episode coverage unknown</h3>{/if}
    <SmartSearchMovieResults
      results={{ ...enrichedResults, seasons: [] }}
      {source}
      {onDownload}
      {onDetails}
      {onSelectSource}
    />
  {/if}
</SmartSearchSourceTabs>

<style>
  h3 {
    margin: var(--cui-space-lg) 0 var(--cui-space-xs);
    font-size: var(--cui-text-xl);
  }
</style>
