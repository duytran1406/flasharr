<script lang="ts">
  import SmartSearchReleaseRow from './SmartSearchReleaseRow.svelte';
  import {
    collectResultFiles,
    matchesSourceFilter,
    rankReleases,
    type RawSearchResult,
    type SmartSearchResponseLike,
    type SourceFilter,
  } from './resultUtils';

  interface Props {
    results: SmartSearchResponseLike;
    source?: SourceFilter;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
    onSelectSource?: (source: SourceFilter) => void;
  }

  let { results, source = 'all', onDownload, onDetails, onSelectSource }: Props = $props();

  const ranked = $derived(
    rankReleases(collectResultFiles(results).filter((file) => matchesSourceFilter(file, source))),
  );
</script>

{#if ranked.length === 0}
  <div class="filtered-empty" role="status">
    <span>No {source === 'all' ? '' : `${source} `}results in this view.</span>
    {#if source !== 'all'}
      <button
        type="button"
        class="cui-button"
        data-variant="ghost"
        onclick={() => onSelectSource?.('all')}>Show all sources</button
      >
    {/if}
  </div>
{:else}
  <div class="ranked-list" role="region" aria-label="Ranked releases">
    {#each ranked as file, index (`${file.download_ref ?? file.info_hash ?? file.url ?? file.name ?? 'rel'}-${index}`)}
      <SmartSearchReleaseRow {file} rank={index + 1} {onDownload} {onDetails} />
    {/each}
  </div>
{/if}

<style>
  .filtered-empty {
    margin-top: var(--cui-space-md);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }
</style>
