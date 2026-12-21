<script lang="ts">
  import { ArrowRight, Bookmark, Film, Square, SquareCheck, Tv } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge } from '@media-set/core-ui';
  import { formatDiskSize } from '$lib/stores/arr';
  import LibraryItemMenu from './LibraryItemMenu.svelte';
  import { resolveLibraryPoster, type LibraryRow } from './libraryCrud';

  interface Props {
    row: LibraryRow;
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
    posterPath = null,
    sizeOnDisk = 0,
    episodeFileCount = 0,
    totalEpisodeCount = 0,
    selected,
    selectMode,
    onSelect,
    onEdit,
    onRemove,
    onChanged,
  }: Props = $props();

  let posterFailed = $state(false);
  const poster = $derived(resolveLibraryPoster(posterPath, 'w185'));

  $effect(() => {
    void posterPath;
    posterFailed = false;
  });

  const detailHref = $derived(
    row.kind === 'series'
      ? row.tvdbId
        ? resolve('/tv/[id]', { id: String(row.tvdbId) })
        : row.tmdbId
          ? resolve('/tv/[id]', { id: String(row.tmdbId) })
          : resolve('/library/series/[id]', { id: String(row.id) })
      : row.tmdbId && row.tmdbId > 0
        ? resolve('/movie/[id]', { id: String(row.tmdbId) })
        : resolve('/movie/[id]', { id: `lib-${row.id}` }),
  );
</script>

<div class="lib-list-row" class:is-selected={selected} class:select-mode={selectMode}>
  {#if selectMode}
    <button
      type="button"
      class="row-check"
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
      <Badge variant={row.monitored ? 'success' : 'default'} size="xs">
        {row.monitored ? 'Monitored' : 'Unmonitored'}
      </Badge>
      {#if row.qualityProfile}
        <Badge variant="quality" size="xs">{row.qualityProfile}</Badge>
      {/if}
      {#if row.rootFolderPath || row.path}
        <span class="row-folder" title={row.path ?? row.rootFolderPath ?? ''}>
          {row.rootFolderPath ?? row.path}
        </span>
      {/if}
      {#each row.tags as tag (tag)}
        <Badge variant="primary" size="xs">{tag}</Badge>
      {/each}
    </div>
  </div>

  <div class="row-status">
    {#if row.kind === 'series'}
      <Badge
        variant={totalEpisodeCount > 0 && episodeFileCount === totalEpisodeCount
          ? 'success'
          : row.monitored
            ? 'warning'
            : 'default'}
        size="xs"
      >
        {episodeFileCount} / {totalEpisodeCount}
      </Badge>
    {:else}
      <Badge variant={row.hasFile ? 'success' : row.monitored ? 'warning' : 'default'} size="xs">
        {row.hasFile ? 'On Disk' : 'Missing'}
      </Badge>
    {/if}
    <span class="row-size">{formatDiskSize(sizeOnDisk)}</span>
  </div>

  {#if !selectMode}
    <div class="row-actions">
      {#if onEdit && onRemove}
        <LibraryItemMenu {row} {onEdit} {onRemove} {onChanged} />
      {/if}
      <a class="manage-link" href={detailHref} aria-label="Details for {row.title}">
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
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-glass-border);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .lib-list-row:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
  }
  .lib-list-row.is-selected {
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-1));
    border-color: color-mix(in srgb, var(--cui-primary) 55%, var(--cui-glass-border));
  }
  .row-check {
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    flex: none;
  }
  .row-check.checked,
  .row-check:hover,
  .row-check:focus-visible {
    color: var(--cui-primary);
  }
  .row-check:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .row-poster {
    width: 38px;
    aspect-ratio: 2 / 3;
    object-fit: cover;
    flex: none;
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-2);
  }
  .row-fallback {
    display: grid;
    place-items: center;
    color: var(--cui-text-secondary);
    font-size: 18px;
  }
  .row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .row-title-line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .row-bookmark {
    font-size: 16px;
    color: var(--cui-text-secondary);
    flex-shrink: 0;
  }
  .row-bookmark.is-on {
    color: var(--cui-primary);
  }
  .row-title {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
    text-decoration: none;
    overflow-wrap: anywhere;
  }
  .row-title:hover,
  .row-title:focus-visible {
    color: var(--cui-primary);
  }
  .row-year {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    flex: none;
  }
  .row-meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .row-folder {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    min-width: 0;
    max-width: min(240px, 100%);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row-status {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 3px;
    flex: none;
  }
  .row-size {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
  }
  .row-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    flex: none;
  }
  .manage-link {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-height: 32px;
    padding: 0 0.7rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-decoration: none;
    white-space: nowrap;
    flex: none;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .manage-link:hover,
  .manage-link:focus-visible {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
  }
  .manage-link:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .row-meta :global(.badge) {
    max-width: 100%;
    overflow-wrap: anywhere;
    white-space: normal;
  }
  @media (pointer: coarse), (max-width: 768px) {
    .row-check,
    .manage-link {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
    }
  }
  @container library-grid (width < 720px) {
    .lib-list-row {
      flex-wrap: wrap;
      gap: var(--cui-space-xs);
      padding-inline: 0;
    }
    .lib-list-row.select-mode .row-main {
      flex-basis: calc(100% - 100px);
    }
    .row-main {
      flex: 1 1 calc(100% - 48px);
      min-width: 0;
    }
    .row-status {
      flex-direction: row;
      align-items: center;
      gap: 8px;
      margin-inline-start: auto;
    }
  }
</style>
