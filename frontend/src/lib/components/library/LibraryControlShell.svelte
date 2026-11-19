<script lang="ts">
  type LibraryTab = 'tv' | 'movies' | 'collections';

  /** Genre labels for the library picker. Matches the common TMDB genre names. */
  const LIBRARY_GENRES: string[] = [
    'Action', 'Adventure', 'Animation', 'Comedy', 'Crime', 'Documentary',
    'Drama', 'Family', 'Fantasy', 'History', 'Horror', 'Kids', 'Music',
    'Mystery', 'Romance', 'Sci-Fi', 'Thriller', 'War', 'Western',
  ];

  interface Props {
    activeTab: LibraryTab;
    sortBy: string;
    sortDir: 'asc' | 'desc';
    searchQuery: string;
    filterStatus: string;
    selectedGenres: string[];
    fromYear: string;
    toYear: string;
    minRating: number;
    maxRating: number;
    onTabChange: (tab: LibraryTab) => void;
    onClearAll: () => void;
  }

  let {
    activeTab,
    sortBy = $bindable(),
    sortDir = $bindable(),
    searchQuery = $bindable(),
    filterStatus = $bindable(),
    selectedGenres = $bindable(),
    fromYear = $bindable(),
    toYear = $bindable(),
    minRating = $bindable(),
    maxRating = $bindable(),
    onTabChange,
    onClearAll,
  }: Props = $props();

  const hasActiveFilters = $derived(
    searchQuery !== '' ||
      filterStatus !== 'all' ||
      selectedGenres.length > 0 ||
      fromYear !== '' ||
      toYear !== '' ||
      minRating > 0 ||
      maxRating < 10 ||
      sortBy !== 'title' ||
      sortDir !== 'asc',
  );

  const sortOptions = [
    { value: 'title', label: 'Title' },
    { value: 'year', label: 'Year' },
    { value: 'size', label: 'Size' },
    { value: 'missing', label: 'Missing' },
  ];

  const tvStatusOptions = [
    { value: 'all', label: 'All' },
    { value: 'continuing', label: 'Continuing' },
    { value: 'ended', label: 'Ended' },
    { value: 'missing', label: 'Has Missing' },
    { value: 'complete', label: 'Complete' },
  ];

  const movieStatusOptions = [
    { value: 'all', label: 'All' },
    { value: 'complete', label: 'Downloaded' },
    { value: 'missing', label: 'Missing' },
    { value: 'monitored', label: 'Monitored' },
  ];

  const statusOptions = $derived(
    activeTab === 'tv' ? tvStatusOptions : movieStatusOptions,
  );

  const currentYear = new Date().getFullYear();

  let genreDropdownOpen = $state(false);

  function toggleGenre(name: string) {
    if (selectedGenres.includes(name)) {
      selectedGenres = selectedGenres.filter((g) => g !== name);
    } else {
      selectedGenres = [...selectedGenres, name];
    }
  }

  function toggleDirection() {
    sortDir = sortDir === 'asc' ? 'desc' : 'asc';
  }

  function handleGenreClick() {
    genreDropdownOpen = !genreDropdownOpen;
  }

  function closeGenreDropdown() {
    genreDropdownOpen = false;
  }
</script>

<div class="library-control-shell">
  <!-- Tab bar -->
  <div class="tab-bar">
    <button
      class="tab"
      class:active={activeTab === 'tv'}
      onclick={() => onTabChange('tv')}
    >
      <span class="material-icons">tv</span>
      <span>TV Series</span>
    </button>
    <button
      class="tab"
      class:active={activeTab === 'movies'}
      onclick={() => onTabChange('movies')}
    >
      <span class="material-icons">movie</span>
      <span>Movies</span>
    </button>
    <button
      class="tab"
      class:active={activeTab === 'collections'}
      onclick={() => onTabChange('collections')}
    >
      <span class="material-icons">collections_bookmark</span>
      <span>Collections</span>
    </button>
  </div>

  {#if activeTab !== 'collections'}
    <!-- Filter row -->
    <div class="filter-row">
      <!-- Search -->
      <div class="search-box">
        <span class="material-icons">search</span>
        <input
          type="text"
          placeholder="Search library..."
          bind:value={searchQuery}
        />
      </div>

      <!-- Sort -->
      <div class="sort-group">
        <select class="ctrl-select" bind:value={sortBy}>
          {#each sortOptions as opt (opt.value)}
            <option value={opt.value}>{opt.label}</option>
          {/each}
        </select>
        <button
          class="ctrl-btn dir-btn"
          onclick={toggleDirection}
          aria-label="Sort direction: {sortDir === 'asc' ? 'ascending' : 'descending'}"
        >
          <span class="material-icons">
            {sortDir === 'asc' ? 'arrow_upward' : 'arrow_downward'}
          </span>
        </button>
      </div>

      <!-- Status -->
      <select class="ctrl-select" bind:value={filterStatus}>
        {#each statusOptions as opt (opt.value)}
          <option value={opt.value}>{opt.label}</option>
        {/each}
      </select>

      <!-- Year range -->
      <div class="year-group">
        <input
          type="number"
          class="ctrl-input year-input"
          placeholder="From"
          min="1900"
          max={currentYear}
          bind:value={fromYear}
        />
        <span class="year-sep">–</span>
        <input
          type="number"
          class="ctrl-input year-input"
          placeholder="To"
          min="1900"
          max={currentYear + 5}
          bind:value={toYear}
        />
      </div>

      <!-- Rating range -->
      <div class="rating-group">
        <span class="material-icons rating-icon">star</span>
        <input
          type="number"
          class="ctrl-input rating-input"
          placeholder="0"
          min="0"
          max="10"
          step="0.5"
          bind:value={minRating}
        />
        <span class="year-sep">–</span>
        <input
          type="number"
          class="ctrl-input rating-input"
          placeholder="10"
          min="0"
          max="10"
          step="0.5"
          bind:value={maxRating}
        />
      </div>

      <!-- Genre picker -->
      <div class="genre-picker">
        <button class="ctrl-btn genre-btn" onclick={handleGenreClick}>
          <span class="material-icons">category</span>
          <span>Genres{selectedGenres.length > 0 ? ` (${selectedGenres.length})` : ''}</span>
        </button>
        {#if genreDropdownOpen}
          <div class="genre-dropdown">
            <div class="genre-grid">
              {#each LIBRARY_GENRES as genre (genre)}
                <button
                  class="genre-chip"
                  class:selected={selectedGenres.includes(genre)}
                  onclick={() => toggleGenre(genre)}
                >
                  {genre}
                </button>
              {/each}
            </div>
            <button class="genre-close" onclick={closeGenreDropdown}>Done</button>
          </div>
        {/if}
      </div>

      <!-- Clear all -->
      {#if hasActiveFilters}
        <button class="ctrl-btn clear-btn" onclick={onClearAll}>
          <span class="material-icons">filter_list_off</span>
          <span>Clear</span>
        </button>
      {/if}
    </div>

    <!-- Active genre chips -->
    {#if selectedGenres.length > 0}
      <div class="active-genres">
        {#each selectedGenres as name (name)}
          <button class="active-chip" onclick={() => toggleGenre(name)}>
            {name}
            <span class="material-icons">close</span>
          </button>
        {/each}
      </div>
    {/if}
  {:else}
    <!-- Collections mode info -->
    <div class="collection-mode-bar">
      <div>
        <p class="collection-kicker">Collection</p>
        <h3>Grouped movie collections</h3>
      </div>
    </div>
  {/if}
</div>

<style>
  .library-control-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-space-lg) 0;
    flex-shrink: 0;
  }

  /* Tab bar */
  .tab-bar {
    display: flex;
    gap: 2px;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs, 0.4rem);
    padding: var(--cui-space-sm) var(--cui-space-md);
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.02));
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.05));
    color: var(--cui-text-tertiary, #6b7280);
    font-size: var(--cui-text-xs, 0.65rem);
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition: all var(--cui-duration-fast, 0.15s);
    font-family: var(--font-mono, monospace);
  }

  .tab .material-icons {
    font-size: 1rem;
  }

  .tab.active {
    background: color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 10%,
      transparent
    );
    border-color: color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 30%,
      transparent
    );
    color: var(--cui-secondary, #34d399);
  }

  .tab:hover:not(.active) {
    background: var(--cui-bg-hover, rgba(255, 255, 255, 0.04));
    color: var(--cui-text-primary, #fff);
  }

  /* Filter row */
  .filter-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    flex-wrap: wrap;
  }

  .search-box {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs, 0.4rem);
    padding: var(--cui-space-xs, 0.4rem) var(--cui-space-sm);
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.03));
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    border-radius: var(--cui-radius-md, 8px);
    flex: 1;
    min-width: 180px;
  }

  .search-box .material-icons {
    font-size: 1.1rem;
    color: var(--cui-text-tertiary, #6b7280);
  }

  .search-box input {
    background: none;
    border: none;
    color: var(--cui-text-primary, #fff);
    font-size: var(--cui-text-sm, 0.8rem);
    outline: none;
    width: 100%;
  }

  .ctrl-select,
  .ctrl-input {
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.03));
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    color: var(--cui-text-primary, #fff);
    padding: var(--cui-space-xs, 0.4rem) var(--cui-space-sm);
    border-radius: var(--cui-radius-md, 8px);
    font-size: var(--cui-text-xs, 0.7rem);
    font-weight: 600;
  }

  .ctrl-select option {
    background: var(--cui-bg-base, #111827);
  }

  .sort-group {
    display: flex;
    gap: 2px;
  }

  .ctrl-btn {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs, 0.3rem);
    padding: var(--cui-space-xs, 0.4rem) var(--cui-space-sm);
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.03));
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.06));
    border-radius: var(--cui-radius-md, 8px);
    color: var(--cui-text-secondary, #9ca3af);
    font-size: var(--cui-text-xs, 0.65rem);
    font-weight: 700;
    cursor: pointer;
    transition: all var(--cui-duration-fast, 0.15s);
  }

  .ctrl-btn:hover {
    background: var(--cui-bg-hover, rgba(255, 255, 255, 0.06));
    color: var(--cui-text-primary, #fff);
  }

  .ctrl-btn .material-icons {
    font-size: 1rem;
  }

  .dir-btn {
    border-radius: 0 var(--cui-radius-md, 8px) var(--cui-radius-md, 8px) 0;
  }

  .year-group,
  .rating-group {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .year-input {
    width: 70px;
  }

  .rating-input {
    width: 50px;
  }

  .rating-icon {
    font-size: 1rem;
    color: var(--cui-warning, #f59e0b);
    margin-right: 2px;
  }

  .year-sep {
    color: var(--cui-text-tertiary, #6b7280);
    font-size: var(--cui-text-xs, 0.7rem);
  }

  /* Genre picker */
  .genre-picker {
    position: relative;
  }

  .genre-dropdown {
    position: absolute;
    top: 100%;
    left: 0;
    z-index: 30;
    margin-top: var(--cui-space-xs, 0.4rem);
    padding: var(--cui-space-sm);
    background: var(--cui-bg-base, #111827);
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.1));
    border-radius: var(--cui-radius-lg, 12px);
    min-width: 320px;
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.4);
  }

  .genre-grid {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs, 0.35rem);
    max-height: 240px;
    overflow-y: auto;
  }

  .genre-chip {
    padding: var(--cui-space-xs, 0.3rem) var(--cui-space-sm);
    background: var(--cui-bg-elevated, rgba(255, 255, 255, 0.05));
    border: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.08));
    border-radius: var(--cui-radius-full, 999px);
    color: var(--cui-text-secondary, #9ca3af);
    font-size: var(--cui-text-xs, 0.65rem);
    font-weight: 600;
    cursor: pointer;
    transition: all var(--cui-duration-fast, 0.15s);
  }

  .genre-chip.selected {
    background: color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 15%,
      transparent
    );
    border-color: color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 40%,
      transparent
    );
    color: var(--cui-secondary, #34d399);
  }

  .genre-chip:hover:not(.selected) {
    background: var(--cui-bg-hover, rgba(255, 255, 255, 0.08));
  }

  .genre-close {
    display: block;
    width: 100%;
    margin-top: var(--cui-space-sm);
    padding: var(--cui-space-xs, 0.4rem);
    background: color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 10%,
      transparent
    );
    border: 1px solid color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 25%,
      transparent
    );
    border-radius: var(--cui-radius-md, 8px);
    color: var(--cui-secondary, #34d399);
    font-size: var(--cui-text-xs, 0.7rem);
    font-weight: 700;
    cursor: pointer;
  }

  /* Active genre chips */
  .active-genres {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs, 0.35rem);
  }

  .active-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs, 0.25rem);
    padding: var(--cui-space-xs, 0.25rem) var(--cui-space-sm);
    background: color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 12%,
      transparent
    );
    border: 1px solid color-mix(
      in srgb,
      var(--cui-secondary, #34d399) 30%,
      transparent
    );
    border-radius: var(--cui-radius-full, 999px);
    color: var(--cui-secondary, #34d399);
    font-size: var(--cui-text-xs, 0.65rem);
    font-weight: 600;
    cursor: pointer;
  }

  .active-chip .material-icons {
    font-size: 0.85rem;
  }

  .clear-btn {
    border-color: color-mix(
      in srgb,
      var(--cui-danger, #ef4444) 25%,
      transparent
    );
    color: var(--cui-danger, #ef4444);
  }

  .clear-btn:hover {
    background: color-mix(
      in srgb,
      var(--cui-danger, #ef4444) 10%,
      transparent
    );
    color: var(--cui-danger, #ef4444);
  }

  /* Collection mode */
  .collection-mode-bar {
    padding: var(--cui-space-md) 0;
  }

  .collection-kicker {
    margin: 0 0 0.2rem;
    font-size: var(--cui-text-xs, 0.68rem);
    font-weight: 700;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary, #6b7280);
  }

  .collection-mode-bar h3 {
    margin: 0;
    font-size: 1rem;
    font-weight: 800;
    color: var(--cui-text-primary, #fff);
  }

  /* Responsive */
  @media (max-width: 768px) {
    .library-control-shell {
      position: sticky;
      top: 0;
      z-index: 20;
      background: var(--cui-bg-base, #0a0f18);
      padding: var(--cui-space-sm);
      border-bottom: 1px solid var(--cui-border-subtle, rgba(255, 255, 255, 0.05));
    }

    .filter-row {
      gap: var(--cui-space-xs, 0.35rem);
    }

    .search-box {
      flex-basis: 100%;
    }

    .year-group,
    .rating-group {
      flex: 1;
    }

    .year-input,
    .rating-input {
      width: 100%;
      min-width: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .tab,
    .ctrl-btn,
    .genre-chip {
      transition: none;
    }
  }
</style>
