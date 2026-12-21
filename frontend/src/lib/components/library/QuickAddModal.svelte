<script lang="ts">
  import {
    CircleAlert,
    CirclePlus,
    Film,
    KeyRound,
    Plus,
    RefreshCw,
    Search,
    SearchX,
    Star,
    Tv,
    X,
  } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
  import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
  import { resolveLibraryPoster, type LibraryKind } from './libraryCrud';

  export interface QuickAddSelection {
    kind: LibraryKind;
    tmdbId: number;
    title: string;
    year: string | null;
    posterPath: string | null;
  }

  interface Props {
    open: boolean;
    defaultKind?: LibraryKind;
    existingMovieTmdbIds?: ReadonlySet<number>;
    existingSeriesTmdbIds?: ReadonlySet<number>;
    onClose: () => void;
    onSelect: (selection: QuickAddSelection) => void;
  }

  let {
    open,
    defaultKind = 'movies',
    existingMovieTmdbIds = new Set(),
    existingSeriesTmdbIds = new Set(),
    onClose,
    onSelect,
  }: Props = $props();

  const uid = $props.id();
  let kind = $state<LibraryKind>('movies');
  let query = $state('');
  let results = $state<DiscoveryItemDto[]>([]);
  let loading = $state(false);
  let unavailable = $state(false);
  let error = $state<string | null>(null);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let failedPosters = $state<Record<string, true>>({});
  let debounceTimer: ReturnType<typeof setTimeout> | undefined;
  let requestSeq = 0;

  $effect(() => {
    if (!open) {
      if (debounceTimer) clearTimeout(debounceTimer);
      return;
    }
    kind = defaultKind;
    query = '';
    results = [];
    failedPosters = {};
    error = null;
    unavailable = false;
    queueMicrotask(() => searchInputEl?.focus());
    void runLookup('', defaultKind);
  });

  function isAlreadyAdded(item: DiscoveryItemDto): boolean {
    if (item.library) return true;
    const tmdb = item.tmdb_id;
    if (!tmdb) return false;
    return kind === 'movies' ? existingMovieTmdbIds.has(tmdb) : existingSeriesTmdbIds.has(tmdb);
  }

  async function runLookup(rawQuery: string, targetKind: LibraryKind) {
    const seq = ++requestSeq;
    const trimmed = rawQuery.trim();
    const apiKind = targetKind === 'movies' ? 'movie' : 'series';
    loading = true;
    error = null;
    unavailable = false;
    try {
      const page = trimmed
        ? await api.get<DiscoveryPageDto>('/api/discovery/search', {
            query: { kind: apiKind, q: trimmed, page: 1 },
          })
        : await api.get<DiscoveryPageDto>('/api/discovery/popular', {
            query: { kind: apiKind, page: 1 },
          });
      if (seq !== requestSeq) return;
      results = (page.items ?? []).filter((item) => Boolean(item.tmdb_id)).slice(0, 14);
    } catch (err) {
      if (seq !== requestSeq) return;
      if (err instanceof ApiError && err.code === 'unavailable') {
        unavailable = true;
      } else {
        error = err instanceof Error ? err.message : 'Search failed. Try again.';
      }
      results = [];
    } finally {
      if (seq === requestSeq) loading = false;
    }
  }

  function switchKind(next: LibraryKind) {
    if (kind === next) return;
    kind = next;
    if (debounceTimer) clearTimeout(debounceTimer);
    void runLookup(query, next);
  }

  function handleKindKeydown(e: KeyboardEvent, current: LibraryKind) {
    if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key)) return;
    e.preventDefault();
    const next: LibraryKind = current === 'movies' ? 'series' : 'movies';
    switchKind(next);
    const parent = (e.currentTarget as HTMLElement).parentElement;
    queueMicrotask(() => {
      parent?.querySelector<HTMLButtonElement>(`[data-qa-kind="${next}"]`)?.focus();
    });
  }

  function handleQueryInput() {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      void runLookup(query, kind);
    }, 300);
  }

  function pick(item: DiscoveryItemDto) {
    if (!item.tmdb_id) return;
    onSelect({
      kind,
      tmdbId: item.tmdb_id,
      title: item.title,
      year: item.release_date ? item.release_date.slice(0, 4) : null,
      posterPath: item.poster_path ?? null,
    });
  }
</script>

<Modal {open} {onClose} ariaLabel="Search and add title to library" maxWidth="620px">
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true"><CirclePlus size={20} aria-hidden="true" /></span>
      <h2 class="modal-title">Add Title to Library</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <X size={16} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="qa-body">
    <div class="qa-controls">
      <div class="qa-kind" role="radiogroup" aria-label="Media type">
        <button
          type="button"
          role="radio"
          data-qa-kind="movies"
          aria-checked={kind === 'movies'}
          tabindex={kind === 'movies' ? 0 : -1}
          class:active={kind === 'movies'}
          onclick={() => switchKind('movies')}
          onkeydown={(e) => handleKindKeydown(e, 'movies')}
        >
          Movies
        </button>
        <button
          type="button"
          role="radio"
          data-qa-kind="series"
          aria-checked={kind === 'series'}
          tabindex={kind === 'series' ? 0 : -1}
          class:active={kind === 'series'}
          onclick={() => switchKind('series')}
          onkeydown={(e) => handleKindKeydown(e, 'series')}
        >
          TV Series
        </button>
      </div>

      <div class="qa-search">
        <label class="sr-only" for="{uid}-q">Search title</label>
        <Search size={16} aria-hidden="true" />
        <input
          id="{uid}-q"
          bind:this={searchInputEl}
          type="search"
          bind:value={query}
          oninput={handleQueryInput}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              if (debounceTimer) clearTimeout(debounceTimer);
              void runLookup(query, kind);
            }
          }}
          placeholder={kind === 'movies'
            ? 'Search movies by title, e.g. Dune…'
            : 'Search TV series by title, e.g. Severance…'}
          autocomplete="off"
        />
      </div>
    </div>

    {#if unavailable}
      <div class="qa-empty">
        <KeyRound size={16} aria-hidden="true" />
        <p>
          Title search needs a TMDB or TheTVDB API key. Add your metadata key in
          <a href={resolve('/settings')} onclick={onClose}>Settings → General</a>, or import
          existing files from disk instead.
        </p>
      </div>
    {:else if error}
      <div class="qa-empty">
        <CircleAlert size={16} aria-hidden="true" />
        <p>{error}</p>
        <Button variant="ghost" size="sm" onclick={() => runLookup(query, kind)}>
          <RefreshCw size={16} aria-hidden="true" /> Try Again
        </Button>
      </div>
    {:else if loading && results.length === 0}
      <p class="qa-caption" aria-live="polite">Searching catalog…</p>
    {:else if results.length === 0}
      <div class="qa-empty">
        <SearchX size={16} aria-hidden="true" />
        <p>No matching {kind === 'movies' ? 'movies' : 'series'} found. Try another title.</p>
      </div>
    {:else}
      <p class="qa-caption">
        {query.trim()
          ? `Matches for “${query.trim()}”`
          : `Popular ${kind === 'movies' ? 'movies' : 'TV series'}`}
      </p>
      <ul class="qa-list">
        {#each results as item (`${item.media_type}:${item.tmdb_id}`)}
          {@const inLib = isAlreadyAdded(item)}
          {@const posterKey = `${item.media_type}:${item.tmdb_id}`}
          {@const poster = resolveLibraryPoster(item.poster_path, 'w185')}
          {@const year = item.release_date ? item.release_date.slice(0, 4) : null}
          <li class="qa-row">
            {#if poster && !failedPosters[posterKey]}
              <img
                class="qa-poster"
                src={poster}
                alt=""
                loading="lazy"
                onerror={() => {
                  failedPosters = { ...failedPosters, [posterKey]: true };
                }}
              />
            {:else}
              <span class="qa-poster qa-fallback" aria-hidden="true">
                {#if kind === 'movies'}<Film size={20} />{:else}<Tv size={20} />{/if}
              </span>
            {/if}
            <div class="qa-info">
              <div class="qa-title-line">
                <span class="qa-title">{item.title}</span>
                {#if year}
                  <span class="qa-year">{year}</span>
                {/if}
                {#if item.vote_average && item.vote_average > 0}
                  <span class="qa-rating"
                    ><Star size={14} aria-hidden="true" /> {item.vote_average.toFixed(1)}</span
                  >
                {/if}
              </div>
              {#if item.overview}
                <p class="qa-overview">{item.overview}</p>
              {/if}
            </div>
            <div class="qa-action">
              {#if inLib}
                <Badge variant="success" size="xs">In Library</Badge>
              {:else}
                <Button
                  variant="primary"
                  size="sm"
                  onclick={() => pick(item)}
                  aria-label="Add {item.title} to library"
                >
                  <Plus size={16} aria-hidden="true" /> Add
                </Button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="sm" onclick={onClose}>Close</Button>
    </div>
  {/snippet}
</Modal>

<style>
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
  }
  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    color: var(--cui-text-primary);
  }
  .modal-icon {
    display: inline-flex;
    flex: none;
    color: var(--cui-primary);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
  }
  .qa-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  .qa-controls {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .qa-kind {
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
  }
  .qa-kind button {
    min-height: var(--cui-touch-min);
    padding: 0 0.8rem;
    border: 0;
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    cursor: pointer;
  }
  .qa-kind button.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    color: var(--cui-primary);
  }
  .qa-kind button:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .qa-search {
    flex: 1;
    min-width: 220px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 0.65rem;
    min-height: 40px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
  }
  .qa-search:focus-within {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }
  .qa-search :global(svg) {
    color: var(--cui-text-tertiary);
    font-size: 18px;
  }
  .qa-search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-base);
    outline: none;
  }
  .qa-caption {
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  .qa-list {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    max-height: 52vh;
    overflow-y: auto;
  }
  .qa-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }
  .qa-poster {
    width: 44px;
    aspect-ratio: 2 / 3;
    object-fit: cover;
    flex: none;
    background: var(--cui-surface-2);
  }
  .qa-fallback {
    display: grid;
    place-items: center;
    color: var(--cui-text-tertiary);
    font-size: 20px;
  }
  .qa-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .qa-title-line {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 6px;
  }
  .qa-title {
    overflow-wrap: anywhere;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .qa-year,
  .qa-rating {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }
  .qa-rating {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    color: var(--cui-warning);
  }
  .qa-overview {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .qa-action {
    flex: none;
  }
  .qa-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xl) var(--cui-space-md);
    text-align: center;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
  }
  .qa-empty :global(svg) {
    font-size: 32px;
    color: var(--cui-primary);
  }
  .qa-empty p {
    margin: 0;
    max-width: 48ch;
  }
  .qa-empty a {
    color: var(--cui-primary);
  }
</style>
