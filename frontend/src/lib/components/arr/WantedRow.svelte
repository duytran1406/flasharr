<script lang="ts">
  import { ChevronDown, ChevronRight, Film, Info, Search, Tv } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Wanted Row (`WantedRow.svelte`).
   * Renders single Movie / Episode rows and collapsible TV Series group rows
   * with compact status badges, 1-click Smart Search, and Details modal trigger.
   */
  import { resolve } from '$app/paths';
  import { Badge, Button } from '@media-set/core-ui';
  import { formatArrMediaKind, humanizeQueueStage } from './arrOpsHelpers';
  import type { EnrichedWantedItem, WantedDisplayRow, WantedSeriesGroupRow } from './wantedHelpers';

  interface Props {
    row: WantedDisplayRow;
    expanded?: boolean;
    onToggleGroup?: (groupKey: string) => void;
    onSearchItem: (item: EnrichedWantedItem) => void;
    onSearchSeriesGroup: (group: WantedSeriesGroupRow) => void;
    onInspect?: (row: WantedDisplayRow) => void;
  }

  let {
    row,
    expanded = false,
    onToggleGroup,
    onSearchItem,
    onSearchSeriesGroup,
    onInspect,
  }: Props = $props();
</script>

{#if row.kind === 'series-group'}
  {@const inFlight = row.inFlightState ? humanizeQueueStage(row.inFlightState) : null}
  <tr class="series-group-row" class:expanded>
    <td class="cell-title">
      <div class="media-lead">
        <button
          type="button"
          class="expand-btn"
          aria-expanded={expanded}
          aria-label={`${expanded ? 'Collapse' : 'Expand'} episodes for ${row.seriesTitle}`}
          onclick={() => onToggleGroup?.(row.groupKey)}
        >
          {#if expanded}<ChevronDown size={16} aria-hidden="true" />{:else}<ChevronRight
              size={16}
              aria-hidden="true"
            />{/if}
        </button>

        <div class="poster-thumb is-series" aria-hidden="true">
          {#if row.posterUrl}
            <img src={row.posterUrl} alt="" loading="lazy" />
          {:else}
            <span>{row.monogram}</span>
          {/if}
        </div>

        <div class="title-stack">
          <div class="title-main">
            {#if row.seriesLibraryId !== null}
              <a
                href={resolve(`/library/series/${row.seriesLibraryId}`)}
                class="title-link"
                title={row.seriesTitle}
              >
                {row.seriesTitle}
              </a>
            {:else}
              <button
                type="button"
                class="title-toggle-text"
                onclick={() => onToggleGroup?.(row.groupKey)}
                title={row.seriesTitle}
              >
                {row.seriesTitle}
              </button>
            {/if}

            {#if row.year}
              <span class="year-pill">{row.year}</span>
            {/if}

            <button
              type="button"
              class="episodes-chip"
              aria-expanded={expanded}
              onclick={() => onToggleGroup?.(row.groupKey)}
            >
              {row.episodes.length} ep · {row.seasonsSummary}
            </button>
          </div>
        </div>
      </div>
    </td>

    <td>
      <Badge variant="primary" size="xs">
        <span class="badge-icon"><Tv size={18} aria-hidden="true" /></span>
        <span>TV Series</span>
      </Badge>
    </td>

    <td>
      <div class="cell-profile">
        <span class="profile-label">{row.qualityProfile ?? 'Default Profile'}</span>
        {#if inFlight}
          <Badge variant={inFlight.variant} size="xs">{inFlight.label}</Badge>
        {/if}
      </div>
    </td>

    <td>
      {#if row.hasAnyFile}
        <Badge variant="warning" size="xs">Cutoff Unmet ({row.episodes.length})</Badge>
      {:else}
        <Badge variant="primary" size="xs">Missing ({row.episodes.length})</Badge>
      {/if}
    </td>

    <td class="cell-actions">
      <div class="row-actions">
        {#if onInspect}
          <button
            type="button"
            class="icon-btn"
            title={`Inspect ${row.seriesTitle}`}
            aria-label={`Inspect ${row.seriesTitle}`}
            onclick={() => onInspect(row)}
          >
            <Info size={16} aria-hidden="true" />
          </button>
        {/if}
        <Button variant="ghost" size="sm" onclick={() => onSearchSeriesGroup(row)}
          ><Search size={16} aria-hidden="true" />
          Search Season
        </Button>
      </div>
    </td>
  </tr>

  {#if expanded}
    {#each row.episodes as ep (ep.rowKey)}
      <tr class="episode-child-row">
        <td class="cell-title child-indent">
          <div class="episode-line">
            {#if ep.episodeCode}
              <span class="ep-code">{ep.episodeCode}</span>
            {/if}
            <span class="ep-name" title={ep.episodeTitle ?? ep.rawTitle}>
              {ep.episodeTitle ?? ep.rawTitle}
            </span>
          </div>
        </td>
        <td>
          <span class="child-kind">Episode</span>
        </td>
        <td>
          <span class="profile-muted">{ep.qualityProfile ?? 'Series Profile'}</span>
        </td>
        <td>
          {#if ep.hasFile}
            <Badge variant="warning" size="xs">Cutoff Unmet</Badge>
          {:else}
            <Badge variant="grey" size="xs">Missing</Badge>
          {/if}
        </td>
        <td class="cell-actions">
          <div class="row-actions">
            <Button variant="ghost" size="sm" onclick={() => onSearchItem(ep)}
              ><Search size={16} aria-hidden="true" />
              Search
            </Button>
          </div>
        </td>
      </tr>
    {/each}
  {/if}
{:else}
  {@const item = row.item}
  {@const kindMeta = formatArrMediaKind(item.library)}
  {@const inFlight = item.inFlightState ? humanizeQueueStage(item.inFlightState) : null}
  <tr>
    <td class="cell-title">
      <div class="media-lead">
        <div
          class="poster-thumb"
          class:is-movie={kindMeta.kind === 'movie'}
          class:is-series={kindMeta.kind === 'series'}
          aria-hidden="true"
        >
          {#if item.posterUrl}
            <img src={item.posterUrl} alt="" loading="lazy" />
          {:else}
            <span>{item.monogram}</span>
          {/if}
        </div>

        <div class="title-stack">
          <div class="title-main">
            {#if item.mediaKind === 'movie' && item.tmdbId !== null}
              <a
                href={resolve(`/movie/${item.tmdbId}`)}
                class="title-link"
                title={item.displayTitle}
              >
                {item.displayTitle}
              </a>
            {:else if item.mediaKind === 'series' && item.seriesLibraryId !== null}
              <a
                href={resolve(`/library/series/${item.seriesLibraryId}`)}
                class="title-link"
                title={item.displayTitle}
              >
                {item.displayTitle}
              </a>
            {:else}
              <span class="title-text" title={item.displayTitle}>
                {item.displayTitle}
              </span>
            {/if}
            {#if item.year}
              <span class="year-pill">{item.year}</span>
            {/if}
            {#if item.episodeCode}
              <span class="ep-code">{item.episodeCode}</span>
            {/if}
            {#if item.episodeTitle}
              <span class="ep-sub-title" title={item.episodeTitle}>{item.episodeTitle}</span>
            {/if}
          </div>
        </div>
      </div>
    </td>

    <td>
      <Badge variant={kindMeta.badgeVariant} size="xs">
        <span class="badge-icon"
          >{#if kindMeta.icon === 'movie'}<Film size={16} aria-hidden="true" />{:else}<Tv
              size={16}
              aria-hidden="true"
            />{/if}</span
        >
        <span>{item.mediaKind === 'movie' ? 'Movie' : 'TV Episode'}</span>
      </Badge>
    </td>

    <td>
      <div class="cell-profile">
        <span class="profile-label">{item.qualityProfile ?? 'Default Profile'}</span>
        {#if inFlight}
          <Badge variant={inFlight.variant} size="xs">{inFlight.label}</Badge>
        {/if}
      </div>
    </td>

    <td>
      {#if item.hasFile}
        <Badge variant="warning" size="xs">Cutoff Unmet</Badge>
      {:else}
        <Badge variant="primary" size="xs">Missing</Badge>
      {/if}
    </td>

    <td class="cell-actions">
      <div class="row-actions">
        {#if onInspect}
          <button
            type="button"
            class="icon-btn"
            title={`Inspect ${item.displayTitle}`}
            aria-label={`Inspect ${item.displayTitle}`}
            onclick={() => onInspect(row)}
          >
            <Info size={16} aria-hidden="true" />
          </button>
        {/if}
        <Button variant="ghost" size="sm" onclick={() => onSearchItem(item)}
          ><Search size={16} aria-hidden="true" />
          Search
        </Button>
      </div>
    </td>
  </tr>
{/if}

<style>
  td {
    padding: 0.55rem var(--cui-space-md);
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    vertical-align: middle;
  }

  tr {
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  tr:hover {
    background: var(--cui-surface-hover);
  }

  .series-group-row.expanded {
    background: color-mix(in srgb, var(--cui-primary) 5%, transparent);
  }

  .episode-child-row {
    background: color-mix(in srgb, var(--cui-surface-0) 45%, transparent);
  }

  .cell-title {
    max-width: 30rem;
  }

  .child-indent {
    padding-inline-start: calc(var(--cui-space-md) + 4rem);
  }

  .media-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .poster-thumb {
    width: 30px;
    height: 42px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    color: var(--cui-primary);
    overflow: hidden;
  }

  .poster-thumb.is-movie {
    background: color-mix(in srgb, var(--cui-secondary) 12%, var(--cui-surface-2));
    color: var(--cui-secondary);
  }

  .poster-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .title-stack {
    min-width: 0;
    flex: 1;
  }

  .title-main {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }

  .expand-btn,
  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    cursor: pointer;
    flex-shrink: 0;
  }

  .expand-btn:hover,
  .icon-btn:hover {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
  }

  .title-link,
  .title-text {
    display: inline-flex;
    align-items: center;
    min-height: 26px;
    font-weight: 600;
    color: var(--cui-text-primary);
    text-decoration: none;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 18rem;
  }

  .title-link:hover {
    color: var(--cui-primary);
    text-decoration: underline;
  }

  .title-toggle-text {
    display: inline-flex;
    align-items: center;
    min-height: 26px;
    padding: 0;
    border: none;
    background: transparent;
    font: inherit;
    font-weight: 600;
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: start;
  }

  .title-toggle-text:hover {
    color: var(--cui-primary);
  }

  .year-pill {
    padding: 1px 6px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .episodes-chip {
    display: inline-flex;
    align-items: center;
    min-height: 26px;
    padding: 2px 8px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-primary) 8%, transparent);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
    cursor: pointer;
  }

  .ep-code {
    padding: 1px 6px;
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, transparent);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .ep-sub-title,
  .ep-name {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 15rem;
  }

  .episode-line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .badge-icon {
    display: inline-flex;
    font-size: 0.85rem;
    margin-inline-end: 3px;
  }

  .child-kind,
  .profile-muted {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .cell-profile {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .profile-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .cell-actions {
    text-align: end;
    white-space: nowrap;
  }

  .row-actions {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }
  @media (pointer: coarse) {
    .expand-btn,
    .icon-btn {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
    }
  }
</style>
