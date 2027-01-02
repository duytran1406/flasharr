<script lang="ts">
  import { ArrowDownUp, ChevronDown, Tags } from 'lucide-svelte';
  import type { SourceRow } from '$lib/stores/search.reducer';
  import SmartSearchSourceTabs from './SmartSearchSourceTabs.svelte';
  import SmartSearchReleaseRow from './SmartSearchReleaseRow.svelte';
  import SmartSearchSeasonGroup from './SmartSearchSeasonGroup.svelte';
  import {
    collectResultFiles,
    enrichSmartSearchResponse,
    matchesReleaseTags,
    matchesSourceFilter,
    rankReleases,
    releaseTagLabels,
    releaseTags,
    seasonReleaseView,
    type ReleaseSort,
    type ReleaseTag,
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
    source = 'all',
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

  const tagMenuId = $props.id();
  let tags = $state<ReleaseTag[]>([]);
  let sort = $state<ReleaseSort>('recommended');
  let tagButton: HTMLButtonElement;
  const enrichedResults = $derived(enrichSmartSearchResponse(results));
  const scopedSeasons = $derived(mediaType === 'movie' ? [] : (enrichedResults.seasons ?? [])
    .filter(({ season }) => season !== 0 && (!targetSeason || season === targetSeason)));
  const ungrouped = $derived(collectResultFiles({ groups: enrichedResults.groups }));
  const availableTags = $derived.by(() => {
    const found = new Set<ReleaseTag>(tags);
    const add = (file: RawSearchResult) => releaseTags(file).forEach((tag) => found.add(tag));
    ungrouped.forEach(add);
    for (const season of scopedSeasons) {
      const view = seasonReleaseView(season, 'all', [], 'recommended', targetEpisode);
      view.packages.forEach(add);
      view.episodes.forEach(({ releases }) => releases.forEach(add));
    }
    return releaseTagLabels.filter((tag) => found.has(tag));
  });
  const seasons = $derived(scopedSeasons.map((season) => seasonReleaseView(season, source, tags, sort, targetEpisode)));
  const releases = $derived(rankReleases(ungrouped
    .filter((file) => matchesSourceFilter(file, source) && matchesReleaseTags(file, tags)), sort));
  const matchCount = $derived(releases.length + seasons.reduce((count, { packages, episodes }) =>
    count + packages.length + episodes.reduce((sum, episode) => sum + episode.releases.length, 0), 0));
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
  {#snippet children(sourceFilters)}
    <div class="result-controls" role="group" aria-label="Release filters and sorting">
      {@render sourceFilters()}
      <button
        type="button" class="cui-button filter-button" data-variant="ghost" class:active={tags.length > 0}
        popovertarget={tagMenuId} bind:this={tagButton} disabled={!availableTags.length}
      >
        <Tags size={15} aria-hidden="true" />
        {tags.length === 0 ? 'Tags' : tags.length === 1 ? tags[0] : `Tags (${tags.length})`}
        <ChevronDown size={13} aria-hidden="true" />
      </button>
      <div id={tagMenuId} popover="auto" class="cui-menu tag-menu" role="group" aria-label="Release tags">
        <div class="tag-menu-header">
          <div><strong>Release tags</strong><p>Match all selected tags.</p></div>
          <button type="button" class="cui-button" data-variant="ghost" disabled={!tags.length}
            onclick={() => { tags = []; }}>Clear</button>
        </div>
        <div class="tag-options">
          {#each availableTags as tag (tag)}
            <button type="button" class="cui-button filter-button" data-variant="ghost"
              aria-pressed={tags.includes(tag)}
              onclick={() => { tags = tags.includes(tag) ? tags.filter((item) => item !== tag) : [...tags, tag]; }}
            >{tag}</button>
          {/each}
        </div>
      </div>
      <label class="sort-control">
        <ArrowDownUp size={15} aria-hidden="true" />
        <select class="cui-field" aria-label="Sort by" bind:value={sort}>
          <option value="recommended">Recommended</option>
          <option value="size-desc">Size: largest first</option>
          <option value="size-asc">Size: smallest first</option>
          <option value="profile">Profile: highest score</option>
          <option value="seeders">Most seeders</option>
        </select>
      </label>
    </div>
    <p class="result-count" role="status">
      {matchCount ? `${matchCount} release option${matchCount === 1 ? '' : 's'}` : 'No releases match these filters.'}
    </p>
    {#if matchCount === 0}
      {#if tags.length}
        <button type="button" class="cui-button" data-variant="ghost" onclick={() => { tags = []; tagButton.focus(); }}
          >Clear tag filters</button>
      {/if}
      {#if source !== 'all' && source !== 'best'}
        <button type="button" class="cui-button" data-variant="ghost" onclick={() => onSelectSource?.('all')}
          >Show all sources</button>
      {/if}
    {/if}
    {#if releases.length || seasons.some(({ packages, episodes }) => packages.length || episodes.length)}
      <table class="release-table" aria-label="Smart Search releases" data-disclosure-group>
        <thead><tr>
          <th scope="col">Release</th><th scope="col" class="source-head">Source</th>
          <th scope="col" class="quality-head">Quality / size</th><th scope="col" class="actions-head">Actions</th>
        </tr></thead>
        {#each seasons as view (view.season.season)}
          <SmartSearchSeasonGroup
            {view} {existingDownloads} {expandedEpisodes} {source} {targetEpisode}
            tagged={tags.length > 0} recommend={sort === 'recommended'}
            {onToggleEpisode} {onDownload} {onDetails} {onManualAdd}
          />
        {/each}
        {#if releases.length}
          <tbody>
            {#if mediaType === 'tv'}<tr><td colspan="4" class="unmatched">Unmatched releases · episode coverage unknown</td></tr>{/if}
            {#each releases as file, index (`${file.download_ref ?? file.info_hash ?? file.url ?? file.name ?? 'rel'}-${index}`)}
              <SmartSearchReleaseRow {file} rank={index + 1} recommend={sort === 'recommended'} {onDownload} {onDetails} />
            {/each}
          </tbody>
        {/if}
      </table>
    {/if}
  {/snippet}
</SmartSearchSourceTabs>

<style>
  .result-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-sm);
  }
  .filter-button,
  .sort-control {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-control-height);
  }
  .filter-button {
    border: 1px solid var(--cui-control-border);
  }
  .filter-button.active,
  .filter-button[aria-pressed='true'] {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
    background: var(--cui-surface-hover);
  }
  .sort-control {
    min-width: 0;
    color: var(--cui-text-secondary);
  }
  .sort-control select { min-width: 0; }
  .tag-menu {
    width: min(22rem, calc(100vw - 24px));
    max-height: min(50vh, 24rem);
    overflow: auto;
    box-sizing: border-box;
    padding: var(--cui-space-sm);
    color: var(--cui-text-primary);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-control-border);
    margin: 0;
    position-area: bottom span-right;
    position-try-fallbacks: flip-block, flip-inline, flip-block flip-inline;
  }
  .tag-menu-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    margin-bottom: var(--cui-space-xs);
  }
  .tag-menu-header p,
  .result-count {
    margin: var(--cui-space-xs) 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .tag-options { display: flex; flex-wrap: wrap; gap: var(--cui-space-xs); }
  .release-table {
    width: 100%;
    table-layout: fixed;
    border-collapse: collapse;
    --release-cell-pad: 8px;
  }
  th, .unmatched {
    padding: var(--release-cell-pad);
    text-align: start;
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    border-block: 1px solid var(--cui-line);
    font-size: var(--cui-text-xs);
  }
  .source-head { width: 7rem; }
  .quality-head { width: 8rem; }
  .actions-head { width: 12rem; }
  .quality-head, .actions-head { text-align: end; }
  @media (max-width: 720px) {
    .source-head, .quality-head { display: none; }
    .actions-head { width: 6rem; }
  }
  @media (pointer: coarse) {
    .filter-button { min-height: var(--cui-touch-min); }
  }
</style>
