<script lang="ts">
  import { ArrowRight, Bookmark, Film, Square, SquareCheck, Tv } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge, Tag } from '@media-set/core-ui';
  import { mediaCardStatus, type CardLibraryState } from '$lib/utils/mediaCardStatus';
  import { downloadStore } from '$lib/stores/downloads.svelte';
  import { formatDiskSize } from '$lib/stores/arr';
  import LibraryItemMenu from './LibraryItemMenu.svelte';
  import { resolveLibraryPoster, type LibraryRow } from '$lib/services/libraryCrud';

  interface Props {
    row: LibraryRow;
    cardState?: CardLibraryState;
    posterPath?: string | null;
    sizeOnDisk?: number;
    episodeFileCount?: number;
    totalEpisodeCount?: number;
    selected: boolean;
    selectMode: boolean;
    onSelect: (id: number, shiftKey: boolean) => void;
    onEdit?: (row: LibraryRow) => void;
    onRemove?: (row: LibraryRow) => void;
    onChanged?: () => void;
  }

  let {
    row,
    cardState,
    posterPath = null,
    sizeOnDisk = 0,
    episodeFileCount,
    totalEpisodeCount,
    selected,
    selectMode,
    onSelect,
    onEdit,
    onRemove,
    onChanged,
  }: Props = $props();

  const status = $derived(
    mediaCardStatus({
      kind: row.kind === 'series' ? 'series' : 'movie',
      library: cardState ?? {
        monitored: row.monitored,
        hasFile: row.hasFile,
        episodeCount: totalEpisodeCount,
        episodeFileCount,
      },
      transfer: downloadStore.transferFor({
        kind: row.kind === 'series' ? 'series' : 'movie',
        tmdbId: row.tmdbId,
        tvdbId: row.tvdbId,
      }),
    }),
  );

  const coverageLabel = $derived(status.verified ? 'released episodes' : 'catalog episodes');

  let posterFailed = $state(false);
  const poster = $derived(resolveLibraryPoster(posterPath, 'w185'));

  $effect(() => {
    void posterPath;
    posterFailed = false;
  });

  const detailHref = $derived(
    row.kind === 'series'
      ? resolve('/library/series/[id]', { id: String(row.id) })
      : resolve('/library/movie/[id]', { id: String(row.id) }),
  );
</script>

<div class="lib-list-row" class:is-selected={selected} class:select-mode={selectMode}>
  {#if selectMode}
    <button
      type="button"
      class="cui-icon-button row-check"
      class:checked={selected}
      role="checkbox"
      aria-checked={selected}
      aria-label="Select {row.title}"
      onclick={(e) => onSelect(row.id, e.shiftKey)}
    >
      {#if selected}<SquareCheck size={20} aria-hidden="true" />{:else}<Square
          size={20}
          aria-hidden="true"
        />{/if}
    </button>
  {/if}

  {#if poster && !posterFailed}
    <img
      class="row-poster"
      src={poster}
      alt=""
      loading="lazy"
      onerror={() => {
        posterFailed = true;
      }}
    />
  {:else}
    <span class="row-poster row-fallback" aria-hidden="true">
      {#if row.kind === 'movies'}<Film size={18} />{:else}<Tv size={18} />{/if}
    </span>
  {/if}

  <div class="row-main">
    <div class="row-title-line">
      <span
        class="row-bookmark"
        class:is-on={row.monitored}
        title={row.monitored ? 'Monitored' : 'Unmonitored'}
        role="img"
        aria-label={row.monitored ? 'Monitored' : 'Unmonitored'}
      >
        <Bookmark size={16} fill={row.monitored ? 'currentColor' : 'none'} aria-hidden="true" />
      </span>
      <a
        class="row-title"
        title={row.title}
        aria-label={`${row.title} · ${status.label}${row.kind === 'series' && status.total !== null && status.owned !== null ? ` · ${status.owned}/${status.total} ${coverageLabel}` : ''}`}
        href={detailHref}
        onclick={(e) => {
          if (selectMode) {
            e.preventDefault();
            onSelect(row.id, e.shiftKey);
          }
        }}
      >
        {row.title}
      </a>
      {#if row.year}
        <span class="row-year">{row.year}</span>
      {/if}
    </div>
    <div class="row-meta">
      <Badge tone={row.monitored ? 'success' : 'neutral'} size="xs">
        {row.monitored ? 'Monitored' : 'Unmonitored'}
      </Badge>
      {#if row.qualityProfile}
        <Tag variant="format" size="xs" label={row.qualityProfile} />
      {/if}
      {#if row.rootFolderPath || row.path}
        <span class="row-folder" title={row.path ?? row.rootFolderPath ?? ''}>
          {row.rootFolderPath ?? row.path}
        </span>
      {/if}
      {#each row.tags as tag (tag)}
        <Tag variant="user" size="xs" label={tag} />
      {/each}
    </div>
  </div>

  <div class="row-status">
    <span class="row-status-label" title={status.label}>{status.label}</span>
    {#if row.kind === 'series' && status.total !== null && status.owned !== null}
      <span class="row-episode-count">{status.owned} / {status.total} {coverageLabel}</span>
      <div class="row-progress" title={`${status.progress}% acquired`}>
        <div
          style:background={status.color}
          style:transform={`scaleX(${status.progress / 100})`}
        ></div>
      </div>
    {/if}
    <span class="row-size">{formatDiskSize(sizeOnDisk)}</span>
  </div>

  {#if !selectMode}
    <div class="row-actions">
      {#if onEdit && onRemove}
        <LibraryItemMenu {row} {onEdit} {onRemove} {onChanged} />
      {/if}
      <a
        class="cui-button manage-link"
        data-variant="ghost"
        href={detailHref}
        aria-label="Details for {row.title}"
      >
        <span>Details</span>
        <ArrowRight size={16} aria-hidden="true" />
      </a>
    </div>
  {/if}
</div>

<style>
  .lib-list-row {
    display: flex;
    align-items: center;
    min-height: var(--cui-row-height);
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-line);
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .lib-list-row:hover {
      background: var(--cui-surface-hover);
    }
  }
  .lib-list-row.is-selected {
    background: var(--cui-surface-selected);
  }
  .row-check.checked {
    color: var(--cui-primary);
  }
  .row-check,
  .row-poster,
  .row-actions,
  .row-year,
  .row-bookmark {
    flex: none;
  }
  .row-poster {
    width: 32px;
    aspect-ratio: 2 / 3;
    object-fit: cover;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  .row-fallback {
    display: grid;
    place-items: center;
    color: var(--cui-text-secondary);
  }
  .row-main {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: var(--cui-space-xxs);
  }
  .row-title-line,
  .row-meta,
  .row-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .row-title-line,
  .row-meta {
    flex-wrap: wrap;
  }
  .row-bookmark {
    display: flex;
    color: var(--cui-text-tertiary);
  }
  .row-bookmark.is-on {
    color: var(--cui-primary);
  }
  .row-title {
    font: 600 var(--cui-text-sm) var(--cui-font-body);
    color: var(--cui-text-primary);
    text-decoration: none;
    overflow-wrap: anywhere;
    min-width: 0;
  }
  .row-title:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .row-year,
  .row-folder {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .row-year {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .row-size {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .row-folder {
    min-width: 0;
    max-width: min(240px, 100%);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-status {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    min-width: 7.75rem;
    max-width: 100%;
    overflow-wrap: anywhere;
    justify-items: end;
    gap: var(--cui-space-xxs);
    flex: none;
  }
  .row-status-label,
  .row-episode-count {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }
  .row-episode-count {
    font-variant-numeric: tabular-nums;
  }
  .row-progress {
    width: 100%;
    height: 4px;
    overflow: hidden;
    background: var(--cui-line-strong);
  }
  .row-progress > div {
    height: 100%;
    transform-origin: left;
  }
  .row-size {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .manage-link {
    flex: none;
  }
  .row-meta :global(.badge) {
    max-width: 100%;
    overflow-wrap: anywhere;
    white-space: normal;
  }
  @media (hover: hover) {
    .row-title:hover {
      color: var(--cui-primary);
    }
  }
  @container library-grid (width < 720px) {
    .lib-list-row {
      flex-wrap: wrap;
    }
    .row-main {
      flex: 1 1 calc(100% - 48px);
    }
    .lib-list-row.select-mode .row-main {
      flex-basis: calc(100% - 100px);
    }
    .row-status {
      display: grid;
      justify-items: end;
      gap: var(--cui-space-xs);
      margin-inline-start: auto;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .lib-list-row {
      transition: none;
    }
  }
</style>
