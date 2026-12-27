<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { Badge, Button, Disclosure, libraryStatusBadge, navigateDisclosure } from '@media-set/core-ui';
  import { Link2, Package } from 'lucide-svelte';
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
    includePackages?: boolean;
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
    includePackages = true,
    onToggle,
    onDownload,
    onDetails,
    onManualAdd,
  }: Props = $props();

  let stillFailed = $state(false);

  const numericEpisode = $derived(
    typeof ep.episode_number === 'number' ? ep.episode_number : undefined,
  );

  // Files inside season packs that cover this episode are offered next to the single-episode releases.
  const packageReleases = $derived(
    includePackages && seasonData ? seasonPackageReleases(seasonData, source, numericEpisode) : [],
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
  const hasUnverifiedPack = $derived(
    isPacks && releases.some((r) => !(r.packFiles?.length || r.coveredEpisodes?.length)),
  );
  const hasVerifiedPack = $derived(
    isPacks && releases.some((r) => Boolean(r.packFiles?.length)),
  );
  const epBadgeText = $derived(
    isPacks ? `S${String(season).padStart(2, '0')} PACK` : row.key,
  );
  const stillUrl = $derived(
    !isPacks && ep.still_path ? getPosterUrl(ep.still_path, 'w342') : null,
  );

  /** Tag a release with the episode it is grabbed for, so the download is attributed to it. */
  function withEpisodeContext(release: RawSearchResult): RawSearchResult {
    const episode = isPacks
      ? release.coveredEpisodes?.length === 1
        ? release.coveredEpisodes[0]
        : undefined
      : numericEpisode;
    return episode === undefined ? release : { ...release, _episodeContext: { season, episode } };
  }
  const panelId = $props.id();
</script>

<div class="episode-row" class:is-packs={isPacks} class:is-downloaded={row.downloaded}>
  <button
    class="episode-trigger u044-q"
    type="button"
    id="{panelId}-trigger"
    aria-controls={panelId}
    onkeydown={navigateDisclosure}
    aria-expanded={expanded}
    onclick={onToggle}
  >
    <span class="ep-thumb" class:is-packs-thumb={isPacks} aria-hidden="true">
      {#if isPacks}
        <Package size={18} />
        <span class="ep-thumb-code">PACKS</span>
      {:else if stillUrl && !stillFailed}
        <img
          src={stillUrl}
          alt=""
          loading="lazy"
          class="ep-img"
          onerror={() => (stillFailed = true)}
        />
      {:else}
        <span class="ep-thumb-code">{row.key}</span>
      {/if}
    </span>

    <span class="episode-main">
      <span class="ep-header-row">
        <Badge
          text={epBadgeText}
          tone={isPacks ? 'warning' : 'info'}
          size="xs"
          mono
          noDot
        />
        <strong class="ep-title">{row.title}</strong>
        {#if row.downloaded}
          {@const owned = libraryStatusBadge('owned')}
          <Badge text={owned.label} tone={owned.tone} size="xs" />
        {:else if row.missing}
          {@const missing = libraryStatusBadge('missing')}
          <Badge text={missing.label} tone={missing.tone} size="xs" />
        {/if}
      </span>
      <span class="ep-meta-row">
        <span>{row.releaseCount} release{row.releaseCount === 1 ? '' : 's'}</span>
        {#if row.releaseCount}
          <span class="sep">·</span><span>{row.quality}</span>
          {#if row.health && row.health !== 'Unknown'}
            <span class="sep">·</span><span>{row.health}</span>
          {/if}
          {#if row.size && row.size !== '—'}
            <span class="sep">·</span><span>{row.size}</span>
          {/if}
        {/if}
      </span>
    </span>
    <span class="cui-disclosure-trigger-pm" aria-hidden="true"></span>
  </button>
  <Disclosure bodyOnly id={panelId} open={expanded}>
    <div class="release-list">
      {#if isPacks}
        {#if hasVerifiedPack && !hasUnverifiedPack}
          <p class="pack-note is-verified">
            Verified pack manifests from Debrid. Expand <strong>Contents</strong> on any batch to
            inspect or grab individual episodes.
          </p>
        {:else}
          <p class="pack-note">
            Pack titles do not verify episode coverage. Inspect contents before downloading.
          </p>
        {/if}
      {/if}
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
            ><Link2 size={15} aria-hidden="true" /> Add Fshare URL</Button
          >
        </div>
      {/if}
    </div>
  </Disclosure>
</div>

<style>
  .episode-row {
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background: color-mix(in srgb, var(--cui-surface-2) 65%, transparent);
    overflow: hidden;
  }
  .episode-row.is-packs {
    border-color: color-mix(in srgb, var(--cui-warning) 35%, var(--cui-line));
    box-shadow: inset 2px 0 color-mix(in srgb, var(--cui-warning) 60%, transparent);
  }
  .episode-row.is-downloaded {
    border-color: color-mix(in srgb, var(--cui-success) 32%, var(--cui-line));
    box-shadow: inset 2px 0 color-mix(in srgb, var(--cui-success) 55%, transparent);
  }
  .episode-trigger {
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
    .episode-trigger:hover {
      background: var(--cui-surface-hover);
    }
  }
  .episode-trigger[aria-expanded='true'] {
    background: var(--cui-surface-selected);
  }
  .episode-trigger:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }
  .ep-thumb {
    flex: none;
    width: 88px;
    height: 50px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    overflow: hidden;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    color: var(--cui-text-tertiary);
  }
  .ep-thumb.is-packs-thumb {
    color: var(--cui-warning);
    border-color: color-mix(in srgb, var(--cui-warning) 35%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-warning) 8%, var(--cui-surface-1));
  }
  .ep-img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .ep-thumb-code {
    font: 700 0.62rem/1 var(--cui-font-mono);
    letter-spacing: 0.04em;
  }
  .episode-main {
    display: grid;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }
  .ep-header-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    min-width: 0;
  }
  .ep-title {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ep-meta-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-variant-numeric: tabular-nums;
  }
  .ep-meta-row .sep {
    color: var(--cui-text-tertiary);
  }
  .release-list {
    border-top: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-0) 78%, var(--cui-surface-1));
    padding: 4px 10px 8px;
  }
  .pack-note {
    color: var(--cui-warning);
    font-size: var(--cui-text-xs);
    margin: 6px 0 4px;
    padding: 6px 10px;
    border: 1px solid var(--cui-tone-warning-border);
    background: var(--cui-tone-warning-bg);
    clip-path: var(--cui-chamfer-xs);
  }
  .pack-note.is-verified {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-secondary) 8%, transparent);
  }
  .manual-url-action {
    padding-top: 6px;
    text-align: end;
  }
  @media (max-width: 580px) {
    .episode-trigger {
      gap: var(--cui-space-xs);
      padding: 8px;
    }
    .ep-thumb {
      width: 68px;
      height: 38px;
    }
    .ep-title {
      white-space: normal;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .episode-trigger {
      transition: none;
    }
  }
</style>
