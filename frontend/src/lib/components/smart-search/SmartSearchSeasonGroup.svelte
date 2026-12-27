<script lang="ts">
  import { Badge, Disclosure, navigateDisclosure } from '@media-set/core-ui';
  import { Package } from 'lucide-svelte';
  import SeasonPackBatchItem from './SeasonPackBatchItem.svelte';
  import SmartSearchEpisodeGroup from './SmartSearchEpisodeGroup.svelte';
  import {
    formatResultSize,
    rankReleases,
    resultSource,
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
    targetEpisode?: number | null;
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
    targetEpisode = null,
    onToggleEpisode,
    onDownload,
    onDetails,
    onManualAdd,
  }: Props = $props();

  const isSingleEpisode = $derived(targetEpisode !== null && targetEpisode !== undefined);
  const packages = $derived(
    isSingleEpisode ? [] : rankReleases(seasonPackageReleases(season, source)),
  );
  const packsPanelId = $props.id();
  const packsExpanded = $derived(Boolean(expandedEpisodes[`packs-${season.season}`]));
  const debridPackCount = $derived(
    packages.filter(
      (p) =>
        resultSource(p) === 'debrid' ||
        p.cached === true ||
        p.availability === 'cached' ||
        p.debrid_cache_state === 'instant',
    ).length,
  );
  const torrentPackCount = $derived(packages.length - debridPackCount);
  const verifiedPackCount = $derived(
    packages.filter((p) => Boolean(p.packFiles?.length || p.coveredEpisodes?.length)).length,
  );
  const packSizeRange = $derived.by(() => {
    const sizes = packages.map((p) => Number(p.size ?? p.size_bytes ?? 0)).filter((s) => s > 0);
    if (sizes.length === 0) return null;
    const min = Math.min(...sizes);
    const max = Math.max(...sizes);
    return min === max
      ? formatResultSize(min)
      : `${formatResultSize(min)}–${formatResultSize(max)}`;
  });
  const expectedEpisodeNumbers = $derived(
    season.episode_numbers?.length
      ? season.episode_numbers
      : season.episode_metadata_known && season.episodes_grouped?.length
        ? season.episodes_grouped
            .map((ep) => Number(ep.episode_number))
            .filter((n) => Number.isInteger(n) && n > 0)
        : [],
  );
  const episodes = $derived(
    (season.episodes_grouped ?? []).filter(
      (ep) =>
        ep.episode_number !== 0 &&
        (!isSingleEpisode || Number(ep.episode_number) === targetEpisode),
    ),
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
        <h3 class="season-title">
          {#if isSingleEpisode}
            Season {season.season} · Episode {targetEpisode}
          {:else}
            Season {season.season}
          {/if}
        </h3>
        {#if !isSingleEpisode}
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
        {/if}
      </div>
      {#if !isSingleEpisode && coveragePct !== null}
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
    {#if !isSingleEpisode && coverage.unverifiedPacks}<p class="coverage-note gap">
        {coverage.unverifiedPacks} pack{coverage.unverifiedPacks === 1 ? '' : 's'} with unverified contents;
        excluded from coverage.
      </p>{/if}
    <div class="episode-list u044-group">
      {#if packages.length > 0}
        <div class="packs-batch-row">
          <button
            class="packs-trigger u044-q"
            type="button"
            id="{packsPanelId}-trigger"
            aria-controls={packsPanelId}
            onkeydown={navigateDisclosure}
            aria-expanded={packsExpanded}
            onclick={() => onToggleEpisode?.(`packs-${season.season}`)}
          >
            <span class="packs-thumb" aria-hidden="true">
              <Package size={18} />
              <span class="packs-thumb-code">PACKS</span>
            </span>
            <span class="packs-main">
              <span class="packs-head-line">
                <Badge
                  text={`S${String(season.season).padStart(2, '0')} PACKS`}
                  tone="warning"
                  size="xs"
                  mono
                  noDot
                />
                <strong class="packs-title">
                  {packages.length} pack{packages.length === 1 ? '' : 's'}
                </strong>
                {#if verifiedPackCount > 0}
                  <Badge text={`${verifiedPackCount} verified`} tone="success" size="xs" />
                {/if}
              </span>
              <span class="packs-meta-line">
                {#if debridPackCount > 0}<span>{debridPackCount} debrid</span>{/if}
                {#if debridPackCount > 0 && torrentPackCount > 0}<span class="sep">·</span>{/if}
                {#if torrentPackCount > 0}<span>{torrentPackCount} torrent</span>{/if}
                {#if packSizeRange}<span class="sep">·</span><span>{packSizeRange}</span>{/if}
              </span>
            </span>
            <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
          </button>
          <Disclosure bodyOnly id={packsPanelId} open={packsExpanded}>
            <div class="packs-batch-list">
              {#each packages as pack, idx (`${pack.download_ref ?? pack.info_hash ?? pack.url ?? pack.name ?? 'pack'}-${idx}`)}
                <SeasonPackBatchItem
                  file={pack}
                  season={season.season}
                  totalSeasonEpisodes={coverage.total}
                  {expectedEpisodeNumbers}
                  rank={idx + 1}
                  onGrabPack={(file, event) => onDownload?.(file, event)}
                  onGrabFile={(file, event) => onDownload?.(file, event)}
                  {onDetails}
                />
              {/each}
            </div>
          </Disclosure>
        </div>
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
          includePackages={!isSingleEpisode}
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
  .packs-batch-row {
    border: 1px solid color-mix(in srgb, var(--cui-warning) 35%, var(--cui-line));
    clip-path: var(--cui-chamfer-sm);
    background: color-mix(in srgb, var(--cui-surface-2) 65%, transparent);
    box-shadow: inset 2px 0 color-mix(in srgb, var(--cui-warning) 60%, transparent);
    overflow: hidden;
  }
  .packs-trigger {
    display: flex;
    align-items: center;
    width: 100%;
    min-height: 64px;
    gap: var(--cui-space-sm);
    padding: 8px 12px;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: start;
    font: inherit;
    font-size: var(--cui-text-sm);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .packs-trigger:hover {
      background: var(--cui-surface-hover);
    }
  }
  .packs-trigger[aria-expanded='true'] {
    background: var(--cui-surface-selected);
  }
  .packs-trigger:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .packs-thumb {
    flex: none;
    width: 88px;
    height: 50px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    border: 1px solid color-mix(in srgb, var(--cui-warning) 35%, var(--cui-line));
    clip-path: var(--cui-chamfer-xs);
    color: var(--cui-warning);
    background: color-mix(in srgb, var(--cui-warning) 8%, var(--cui-surface-1));
  }
  .packs-thumb-code {
    font: 700 0.62rem/1 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }
  .packs-main {
    display: grid;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }
  .packs-head-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }
  .packs-title {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 700;
  }
  .packs-meta-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
  }
  .packs-meta-line .sep {
    color: var(--cui-text-tertiary);
  }
  .packs-batch-list {
    border-top: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-0) 78%, var(--cui-surface-1));
  }
  @media (prefers-reduced-motion: reduce) {
    .coverage-fill-available,
    .coverage-fill-owned,
    .packs-trigger {
      transition: none;
    }
  }
</style>
