<script lang="ts">
  import { ChevronDown, ChevronUp, Link2 } from 'lucide-svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import { animeSlideDown } from '$lib/animations';
  import { getPosterUrl } from '$lib/services/tmdb';
  import SmartSearchReleaseRow from './SmartSearchReleaseRow.svelte';
  import {
    episodeReleaseRow,
    matchesSourceFilter,
    rankReleases,
    seasonPackageReleases,
    type RawSearchResult,
    type SmartSearchEpisodeGroupLike,
    type SmartSearchSeasonLike,
    type SourceFilter,
  } from './resultUtils';

  interface Props {
    /** One `episodes_grouped` entry, or the synthetic `episode_number: "PACKS"` entry for season packs. */
    ep: SmartSearchEpisodeGroupLike;
    season: number;
    seasonData?: SmartSearchSeasonLike;
    expanded?: boolean;
    isDownloaded?: boolean;
    source?: SourceFilter;
    onToggle?: () => void;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
    onManualAdd?: () => void;
  }

  let {
    ep,
    season,
    seasonData,
    expanded = false,
    isDownloaded = false,
    source = 'all',
    onToggle,
    onDownload,
    onDetails,
    onManualAdd,
  }: Props = $props();

  const numericEpisode = $derived(
    typeof ep.episode_number === 'number' ? ep.episode_number : undefined,
  );

  // Files inside season packs that cover this episode are offered next to the single-episode releases.
  const packageReleases = $derived(
    seasonData ? seasonPackageReleases(seasonData, source, numericEpisode) : [],
  );
  const releases = $derived(
    rankReleases([
      ...(ep.files ?? []).filter((file: RawSearchResult) => matchesSourceFilter(file, source)),
      ...packageReleases,
    ]),
  );
  const row = $derived(
    episodeReleaseRow(
      season,
      { ...ep, files: releases },
      source,
      isDownloaded
        ? new Set([
            `S${String(season).padStart(2, '0')}E${String(ep.episode_number).padStart(2, '0')}`,
          ])
        : new Set(),
    ),
  );
  const isPacks = $derived(ep.episode_number === 'PACKS');

  function handleKeydown(event: KeyboardEvent) {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    event.preventDefault();
    onToggle?.();
  }

  /** Tag a release with the episode it is grabbed for, so the download is attributed to it. */
  function withEpisodeContext(release: RawSearchResult): RawSearchResult {
    const episode = isPacks
      ? release.coveredEpisodes?.length === 1
        ? release.coveredEpisodes[0]
        : undefined
      : numericEpisode;
    return episode === undefined ? release : { ...release, _episodeContext: { season, episode } };
  }
</script>

<div class="episode-card" class:expanded class:downloaded={row.downloaded}>
  <div
    class="episode-trigger"
    role="button"
    tabindex="0"
    aria-expanded={expanded}
    onclick={onToggle}
    onkeydown={handleKeydown}
  >
    <div class="episode-thumb">
      {#if ep.still_path}
        <img src={getPosterUrl(ep.still_path, 'w500')} alt="" class="ep-img" />
      {/if}
      <div class="ep-badge-wrapper">
        <Badge text={isPacks ? 'PACKS' : row.key} variant="episode" size="xs" noDot />
      </div>
    </div>
    <div class="episode-main">
      <div class="ep-header-row">
        <span class="ep-num">{isPacks ? 'PACKS' : row.key}</span>
        <h4>{row.title}</h4>
        {#if row.downloaded}
          <Badge text="DOWNLOADED" variant="downloaded" size="xs" />
        {/if}
        {#if row.missing}
          <Badge text="MISSING" variant="warning" size="xs" />
        {/if}
      </div>
      <div class="ep-meta-row">
        <span>{row.releaseCount} release{row.releaseCount === 1 ? '' : 's'}</span>
        <span>•</span><span>{row.quality}</span>
        <span>•</span><span>{row.health}</span>
        <span>•</span><span>{row.size}</span>
      </div>
      {#if ep.overview}
        <p class="ep-overview">{ep.overview}</p>
      {/if}
    </div>
    <span class="chevron" aria-hidden="true"
      >{#if expanded}<ChevronUp size={18} />{:else}<ChevronDown size={18} />{/if}</span
    >
  </div>
  {#if expanded}
    <div class="release-list" transition:animeSlideDown>
      {#each releases as release, index (`${release.download_ref ?? release.info_hash ?? release.url ?? release.name ?? 'rel'}-${index}`)}
        <SmartSearchReleaseRow
          file={withEpisodeContext(release)}
          rank={index + 1}
          onDownload={(file, event) => onDownload?.(file, event)}
          {onDetails}
        />
      {/each}
      {#if !isPacks}
        <div class="manual-url-action">
          <Button size="sm" variant="ghost" onclick={() => onManualAdd?.()}
            ><Link2 size={16} aria-hidden="true" /> Add Fshare URL</Button
          >
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .episode-card {
    background: transparent;
    border-bottom: 1px solid var(--cui-glass-border);
    overflow: hidden;
  }

  .episode-card.downloaded {
    border-color: color-mix(in srgb, var(--cui-secondary) 32%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 6%, var(--cui-glass));
  }

  .episode-trigger {
    min-width: 0;
    display: flex;
    padding: 0.75rem;
    align-items: center;
    gap: 1rem;
    cursor: pointer;
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .episode-trigger:hover {
    background: var(--cui-surface-hover);
  }

  .episode-trigger:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .episode-thumb {
    width: 88px;
    height: 50px;
    background: var(--cui-surface-0);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    position: relative;
    overflow: hidden;
    flex-shrink: 0;
  }

  .ep-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .ep-badge-wrapper {
    position: absolute;
    bottom: 4px;
    left: 4px;
    z-index: 2;
  }

  .episode-main {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    min-width: 0;
  }

  .ep-header-row,
  .ep-meta-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .ep-num {
    color: var(--cui-primary);
    font-weight: 800;
    font-size: 0.78rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  h4 {
    overflow-wrap: anywhere;
    margin: 0;
    font-size: 1rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .ep-meta-row {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .ep-overview {
    margin: 0.25rem 0 0;
    font-size: 0.8rem;
    color: var(--cui-text-secondary);
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .chevron {
    display: flex;
    color: var(--cui-text-tertiary);
  }

  .release-list {
    display: flex;
    flex-direction: column;
    padding-bottom: var(--cui-space-xs);
    background: transparent;
    border-top: 1px solid var(--cui-glass-border);
  }

  .manual-url-action {
    padding-top: var(--cui-space-xs);
    display: flex;
    justify-content: flex-end;
  }

  @media (max-width: 768px) {
    .episode-thumb {
      width: 72px;
      height: 48px;
    }
    .ep-overview {
      display: none;
    }
    h4 {
      font-size: 0.8rem;
    }
    .episode-trigger {
      gap: var(--cui-space-xs);
    }
  }
</style>
