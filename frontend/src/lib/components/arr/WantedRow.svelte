<script lang="ts">
  import { Film, Info, Search, Tv } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Wanted Row (`WantedRow.svelte`).
   * Renders single Movie / Episode rows and collapsible TV Series group rows
   * with compact status badges, 1-click Smart Search, and Details modal trigger.
   */
  import { resolve } from '$app/paths';
  import { Badge, Button, CuiTableCell, type CuiTableCellMenuItem } from '@media-set/core-ui';
  import { formatArrMediaKind, humanizeQueueStage } from './arrOpsHelpers';
  import type { EnrichedWantedItem, WantedDisplayRow, WantedSeriesGroupRow } from './wantedHelpers';

  interface Props {
    row: WantedDisplayRow;
    expanded?: boolean;
    onToggleGroup?: (groupKey: string) => void;
    onSearchItem: (item: EnrichedWantedItem) => void;
    onSearchSeriesGroup: (group: WantedSeriesGroupRow) => void;
    onInspect?: (row: WantedDisplayRow) => void;
    onDeleteItem?: (item: EnrichedWantedItem) => void;
    onDeleteSeriesGroup?: (group: WantedSeriesGroupRow) => void;
  }

  let {
    row,
    expanded = false,
    onToggleGroup,
    onSearchItem,
    onSearchSeriesGroup,
    onInspect,
    onDeleteItem,
    onDeleteSeriesGroup,
  }: Props = $props();

  function buildGroupMenu(group: WantedSeriesGroupRow): CuiTableCellMenuItem[] {
    const items: CuiTableCellMenuItem[] = [];
    if (onInspect) {
      items.push({
        id: 'inspect',
        label: 'Inspect series',
        onSelect: () => onInspect(row),
      });
    }
    items.push({
      id: 'search',
      label: 'Search missing episodes',
      tone: 'primary',
      onSelect: () => onSearchSeriesGroup(group),
    });
    if (onToggleGroup) {
      items.push({
        id: 'toggle',
        label: expanded ? 'Collapse episodes' : 'Expand episodes',
        separatorBefore: true,
        onSelect: () => onToggleGroup(group.groupKey),
      });
    }
    if (onDeleteSeriesGroup && group.seriesLibraryId !== null) {
      items.push({
        id: 'delete',
        label: 'Delete series',
        tone: 'danger',
        separatorBefore: true,
        onSelect: () => onDeleteSeriesGroup(group),
      });
    }
    return items;
  }

  function buildItemMenu(item: EnrichedWantedItem, isChild = false): CuiTableCellMenuItem[] {
    const items: CuiTableCellMenuItem[] = [];
    if (!isChild && onInspect) {
      items.push({
        id: 'inspect',
        label: 'Inspect details',
        onSelect: () => onInspect(row),
      });
    }
    items.push({
      id: 'search',
      label: 'Smart Search',
      tone: 'primary',
      onSelect: () => onSearchItem(item),
    });
    if (onDeleteItem) {
      if (item.mediaKind === 'movie') {
        items.push({
          id: 'delete',
          label: 'Delete movie',
          tone: 'danger',
          separatorBefore: true,
          onSelect: () => onDeleteItem(item),
        });
      } else if (item.seriesLibraryId !== null) {
        const isEpisode = item.season !== null && item.episode !== null;
        items.push({
          id: 'delete',
          label: isEpisode ? 'Delete from wanted' : 'Delete series',
          tone: 'danger',
          separatorBefore: true,
          onSelect: () => onDeleteItem(item),
        });
      }
    }
    return items;
  }
</script>

{#if row.kind === 'series-group'}
  {@const inFlight = row.inFlightState ? humanizeQueueStage(row.inFlightState) : null}
  {@const statusColor = row.hasAnyFile ? 'var(--cui-warning)' : 'var(--cui-danger)'}
  {@const statusLabel = row.hasAnyFile ? 'Cutoff Unmet' : 'Missing'}
  <CuiTableCell
    class="series-group-row"
    {statusColor}
    {statusLabel}
    collapsible={true}
    {expanded}
    expandLabel={`${expanded ? 'Collapse' : 'Expand'} episodes for ${row.seriesTitle}`}
    onToggle={() => onToggleGroup?.(row.groupKey)}
    onclick={(e) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest('a, button, input, label')) return;
      onToggleGroup?.(row.groupKey);
    }}
    leadClass="cell-title"
    menuLabel={row.seriesTitle}
    menuItems={buildGroupMenu(row)}
  >
    {#snippet banner()}
      <div class="poster-thumb is-series">
        {#if row.posterUrl}
          <img src={row.posterUrl} alt="" loading="lazy" />
        {:else}
          <span>{row.monogram}</span>
        {/if}
      </div>
    {/snippet}

    {#snippet lead()}
      <div class="title-stack">
        <div class="title-main">
          {#if row.seriesLibraryId !== null}
            <a
              href={resolve(`/library/series/${row.seriesLibraryId}`)}
              class="title-link"
              title={row.seriesTitle}
              onclick={(e) => e.stopPropagation()}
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
    {/snippet}

    {#snippet cells()}
      <td>
        <Badge tone="accent" size="xs">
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
          <Badge tone="warning" size="xs">Cutoff Unmet ({row.episodes.length})</Badge>
        {:else}
          <Badge tone="warning" size="xs">Missing ({row.episodes.length})</Badge>
        {/if}
      </td>

      <td class="cell-actions">
        <div class="row-actions">
          {#if onInspect}
            <button
              type="button"
              class="cui-icon-button icon-btn"
              title={`Inspect ${row.seriesTitle}`}
              aria-label={`Inspect ${row.seriesTitle}`}
              onclick={() => onInspect(row)}
            >
              <Info size={16} aria-hidden="true" />
            </button>
          {/if}
          <button
            type="button"
            class="cui-icon-button icon-btn"
            title={`Search ${row.seriesTitle}`}
            aria-label={`Search ${row.seriesTitle}`}
            onclick={() => onSearchSeriesGroup(row)}
          >
            <Search size={16} aria-hidden="true" />
          </button>
        </div>
      </td>
    {/snippet}

    {#snippet expandedContent()}
      {#each row.episodes as ep (ep.rowKey)}
        <CuiTableCell
          class="episode-child-row"
          tier={2}
          statusColor={ep.hasFile ? 'var(--cui-warning)' : 'var(--cui-danger)'}
          statusLabel={ep.hasFile ? 'Cutoff Unmet' : 'Missing'}
          leadClass="cell-title child-indent"
          menuLabel={ep.episodeCode ? `${ep.episodeCode} · ${ep.displayTitle}` : ep.displayTitle}
          menuItems={buildItemMenu(ep, true)}
        >
          {#snippet lead()}
            <div class="episode-line">
              {#if ep.episodeCode}
                <span class="ep-code">{ep.episodeCode}</span>
              {/if}
              <span class="ep-name" title={ep.episodeTitle ?? ep.rawTitle}>
                {ep.episodeTitle ?? ep.rawTitle}
              </span>
            </div>
          {/snippet}

          {#snippet cells()}
            <td>
              <span class="child-kind">Episode</span>
            </td>
            <td>
              <span class="profile-muted">{ep.qualityProfile ?? 'Series Profile'}</span>
            </td>
            <td>
              {#if ep.hasFile}
                <Badge tone="warning" size="xs">Cutoff Unmet</Badge>
              {:else}
                <Badge tone="warning" size="xs">Missing</Badge>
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
          {/snippet}
        </CuiTableCell>
      {/each}
    {/snippet}
  </CuiTableCell>
{:else}
  {@const item = row.item}
  {@const kindMeta = formatArrMediaKind(item.library)}
  {@const inFlight = item.inFlightState ? humanizeQueueStage(item.inFlightState) : null}
  {@const statusColor = item.hasFile ? 'var(--cui-warning)' : 'var(--cui-danger)'}
  {@const statusLabel = item.hasFile ? 'Cutoff Unmet' : 'Missing'}
  <CuiTableCell
    {statusColor}
    {statusLabel}
    leadClass="cell-title"
    menuLabel={item.displayTitle}
    menuItems={buildItemMenu(item)}
  >
    {#snippet banner()}
      <div
        class="poster-thumb"
        class:is-movie={kindMeta.kind === 'movie'}
        class:is-series={kindMeta.kind === 'series'}
      >
        {#if item.posterUrl}
          <img src={item.posterUrl} alt="" loading="lazy" />
        {:else}
          <span>{item.monogram}</span>
        {/if}
      </div>
    {/snippet}

    {#snippet lead()}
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
    {/snippet}

    {#snippet cells()}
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
          <Badge tone="warning" size="xs">Cutoff Unmet</Badge>
        {:else}
          <Badge tone="warning" size="xs">Missing</Badge>
        {/if}
      </td>

      <td class="cell-actions">
        <div class="row-actions">
          {#if onInspect}
            <button
              type="button"
              class="cui-icon-button icon-btn"
              title={`Inspect ${item.displayTitle}`}
              aria-label={`Inspect ${item.displayTitle}`}
              onclick={() => onInspect(row)}
            >
              <Info size={16} aria-hidden="true" />
            </button>
          {/if}
          <button
            type="button"
            class="cui-icon-button icon-btn"
            title={`Search ${item.displayTitle}`}
            aria-label={`Search ${item.displayTitle}`}
            onclick={() => onSearchItem(item)}
          >
            <Search size={16} aria-hidden="true" />
          </button>
        </div>
      </td>
    {/snippet}
  </CuiTableCell>
{/if}
