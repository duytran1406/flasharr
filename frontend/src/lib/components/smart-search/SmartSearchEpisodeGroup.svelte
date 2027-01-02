<!-- Lucian UX/UI Prompt #044 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#044 -->
<script lang="ts">
  import { Badge, Button, libraryStatusBadge, navigateDisclosure } from '@media-set/core-ui';
  import { Link2, Package } from 'lucide-svelte';
  import { getPosterUrl } from '$lib/services/tmdb';
  import SmartSearchReleaseRow from './SmartSearchReleaseRow.svelte';
  import {
    episodeReleaseRow,
    type RawSearchResult,
    type SmartSearchEpisodeGroupLike,
  } from './resultUtils';

  interface Props {
    /** One `episodes_grouped` entry, or the synthetic `episode_number: "PACKS"` entry for season packs. */
    ep: SmartSearchEpisodeGroupLike;
    season: number;
    releases: RawSearchResult[];
    expanded?: boolean;
    isDownloaded?: boolean;
    recommend?: boolean;
    onToggle?: () => void;
    onDownload?: (file: RawSearchResult, event: MouseEvent) => void;
    onDetails?: (file: RawSearchResult) => void;
    onManualAdd?: () => void;
  }

  let {
    ep,
    season,
    releases,
    expanded = false,
    isDownloaded = false,
    recommend = true,
    onToggle,
    onDownload,
    onDetails,
    onManualAdd,
  }: Props = $props();

  let stillFailed = $state(false);

  const numericEpisode = $derived(
    typeof ep.episode_number === 'number' ? ep.episode_number : undefined,
  );

  const row = $derived(episodeReleaseRow(season, ep, releases, isDownloaded));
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
    if (isPacks) return { ...release, _grabTarget: { kind: 'season', season } };
    return numericEpisode === undefined
      ? release
      : { ...release, _grabTarget: { kind: 'episode', season, episode: numericEpisode } };
  }
  const panelId = $props.id();
</script>

<tbody><tr class="episode-row"><td colspan="4">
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
</td></tr></tbody>
<tbody id={panelId} hidden={!expanded} data-disclosure-body>
{#if expanded && isPacks}
  <tr><td colspan="4"><p class="pack-note" class:is-verified={hasVerifiedPack && !hasUnverifiedPack}>
    {#if hasVerifiedPack && !hasUnverifiedPack}
      Verified pack manifests from Debrid. Expand <strong>Contents</strong> on any batch to
      inspect or grab individual episodes.
    {:else}
      Pack titles do not verify episode coverage. Inspect contents before downloading.
    {/if}
  </p></td></tr>
{/if}
{#if expanded}
  {#each releases as release, index (`${release.download_ref ?? release.info_hash ?? release.url ?? release.name ?? 'rel'}-${index}`)}
    <SmartSearchReleaseRow
      file={withEpisodeContext(release)} rank={index + 1} {recommend}
      onDownload={onDownload && ((file, event) => onDownload?.(file, event))} {onDetails}
    />
  {/each}
{/if}
{#if expanded && !isPacks && onManualAdd}
<tr>
  <td colspan="4" class="manual-url-action">
    <Button size="sm" variant="ghost" onclick={() => onManualAdd?.()}
      ><Link2 size={15} aria-hidden="true" /> Add Fshare URL</Button
    >
  </td>
</tr>
{/if}
</tbody>

<style>
  .episode-row td {
    padding: 0;
    border-bottom: 1px solid var(--cui-line);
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
