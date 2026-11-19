<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { onMount } from 'svelte';
  import MediaTypeFilter from '$lib/components/discover/MediaTypeFilter.svelte';
  import ListFilter from '$lib/components/discover/ListFilter.svelte';
  import GenreFilter from '$lib/components/discover/GenreFilter.svelte';
  import YearFilter from '$lib/components/discover/YearFilter.svelte';
  import RatingFilter from '$lib/components/discover/RatingFilter.svelte';
  import SearchFilter from '$lib/components/discover/SearchFilter.svelte';
  import ClearFilters from '$lib/components/discover/ClearFilters.svelte';
  import DiscoverResultsGrid from '$lib/components/discover/DiscoverResultsGrid.svelte';
  import {
    DiscoverStore,
    filtersFromParams,
    filtersToParams,
    type DiscoverKind,
    type DiscoverList,
    type UnifiedGenre,
  } from '$lib/stores/discover.svelte';

  const store = new DiscoverStore();

  // Seed from the URL so a shared link restores its filters.
  onMount(() => {
    store.filters = filtersFromParams(new URL(window.location.href).searchParams);
    void store.search(true);
    if (page.url.searchParams.has('search')) {
      requestAnimationFrame(() => document.getElementById('filter-search')?.focus());
    }
  });

  async function syncUrl(): Promise<void> {
    const params = filtersToParams(store.filters);
    const query = params.toString();
    const target = query ? `/discover?${query}` : '/discover';
    await goto(resolve(target), { keepFocus: true, replaceState: true });
  }

  async function runReset(): Promise<void> {
    await Promise.all([store.search(true), syncUrl()]);
  }

  function handleKindChange(kind: DiscoverKind): void {
    store.filters = { ...store.filters, kind };
    void runReset();
  }

  function handleListChange(list: DiscoverList): void {
    store.filters = { ...store.filters, list };
    void runReset();
  }

  function handleGenreToggle(genre: UnifiedGenre): void {
    const i = store.filters.genres.findIndex((g) => g.name === genre.name);
    const next =
      i >= 0
        ? store.filters.genres.filter((_, idx) => idx !== i)
        : [...store.filters.genres, genre];
    store.filters = { ...store.filters, genres: next };
    void runReset();
  }

  function handleClearAll(): void {
    store.clearFilters();
    void runReset();
  }

  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  function handleSearchInput(q: string): void {
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      store.filters = { ...store.filters, q };
      void runReset();
    }, 400);
  }

  function handleYearChange(year: number | null): void {
    store.filters = { ...store.filters, year };
    void runReset();
  }

  function handleRatingMin(n: number): void {
    store.filters = { ...store.filters, minRating: n };
    void runReset();
  }

  function handleRatingMax(n: number): void {
    store.filters = { ...store.filters, maxRating: n };
    void runReset();
  }
</script>

<svelte:head>
  <title>Discover - Flasharr</title>
</svelte:head>

<div class="discover-page">
  <header class="discover-header">
    <div>
      <p class="kicker">Browse</p>
      <h1>Discover</h1>
    </div>
  </header>

  <div class="filter-bar">
    <div class="filter-row">
      <MediaTypeFilter kind={store.filters.kind} onchange={handleKindChange} />
      <ListFilter list={store.filters.list} onchange={handleListChange} />
      <SearchFilter q={store.filters.q} oninput={handleSearchInput} />
      <YearFilter year={store.filters.year} onchange={handleYearChange} />
      <RatingFilter
        min={store.filters.minRating}
        max={store.filters.maxRating}
        onchangemin={handleRatingMin}
        onchangemax={handleRatingMax}
      />
      <ClearFilters active={store.hasActiveFilters} onclick={handleClearAll} />
    </div>
    <div class="filter-row genres-row">
      <GenreFilter
        selected={store.filters.genres}
        kind={store.filters.kind}
        ontoggle={handleGenreToggle}
      />
    </div>
  </div>

  <div class="discover-scroll-container">
    <DiscoverResultsGrid
      items={store.items}
      loading={store.loading}
      error={store.error}
      hasMore={store.hasMore}
      onRetry={() => void store.search(true)}
      onClear={handleClearAll}
      onLoadMore={() => void store.search(false)}
    />
  </div>
</div>

<style>
  .discover-page {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: transparent;
    color: var(--cui-text-primary, #fff);
    overflow: hidden;
  }

  .discover-header {
    padding: var(--cui-space-xl, 24px) calc(var(--cui-space-xl, 24px) + var(--cui-space-xs, 6px))
      var(--cui-space-md, 12px);
    flex-shrink: 0;
  }

  .kicker {
    margin: 0;
    color: var(--cui-primary, #a78bfa);
    font-size: var(--cui-text-xs, 0.75rem);
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  h1 {
    margin: var(--cui-space-2xs, 2px) 0 0;
    font-size: var(--cui-text-2xl, 1.5rem);
    font-weight: 800;
  }

  .filter-bar {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md, 12px);
    padding: var(--cui-space-md, 12px) calc(var(--cui-space-xl, 24px) + var(--cui-space-xs, 6px));
    flex-shrink: 0;
  }

  .filter-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm, 10px);
    flex-wrap: wrap;
  }

  .genres-row {
    align-items: flex-start;
  }

  .discover-scroll-container {
    position: relative;
    z-index: 1;
    flex: 1;
    overflow-y: auto;
    padding: var(--cui-space-md, 12px) calc(var(--cui-space-xl, 24px) + var(--cui-space-xs, 6px))
      var(--cui-space-xxl, 32px);
  }

  @media (max-width: 768px) {
    .filter-bar {
      padding: var(--cui-space-sm, 10px) var(--cui-space-xs, 6px);
      gap: var(--cui-space-sm, 10px);
    }
    .discover-scroll-container {
      padding: var(--cui-space-md, 12px) var(--cui-space-xs, 6px)
        calc(var(--cui-mobile-bottom-nav-height, 64px) + var(--cui-space-xl, 24px));
    }
  }
</style>
