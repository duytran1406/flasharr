<!-- Lucian UX/UI Prompt #019 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#019 -->
<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<script lang="ts" module>
  export interface UnifiedGenre {
    name: string;
    movieId: number | null;
    tvId: number | null;
  }

  export type DiscoverMediaType = 'movie' | 'tv' | 'collections';

  export interface StreamingProviderOption {
    id: number;
    name: string;
  }

  export const STREAMING_PROVIDERS: readonly StreamingProviderOption[] = [
    { id: 8, name: 'Netflix' },
    { id: 350, name: 'Apple TV+' },
    { id: 337, name: 'Disney+' },
    { id: 119, name: 'Prime Video' },
    { id: 1899, name: 'Max' },
    { id: 283, name: 'Crunchyroll' },
    { id: 15, name: 'Hulu' },
    { id: 531, name: 'Paramount+' },
  ];

  export const ORIGIN_COUNTRIES: readonly { code: string; label: string }[] = [
    { code: '', label: 'All Regions' },
    { code: 'VN', label: 'Vietnam (VN)' },
    { code: 'KR', label: 'Korea (KR)' },
    { code: 'JP', label: 'Japan (JP)' },
    { code: 'US', label: 'USA (US)' },
    { code: 'GB', label: 'UK (GB)' },
    { code: 'CN', label: 'China (CN)' },
    { code: 'TW', label: 'Taiwan (TW)' },
    { code: 'HK', label: 'Hong Kong (HK)' },
    { code: 'TH', label: 'Thailand (TH)' },
    { code: 'FR', label: 'France (FR)' },
  ];
</script>

<script lang="ts">
  /**
   * DiscoverFilterBar - inline horizontal filter bar for the Flasharr Discover page.
   * Adapted from the Jellyflix discover filter bar (jellyflix/src/routes/(app)/discover/+page.svelte).
   *
   * Owns NO data-fetching. All state is passed via $bindable props so the parent
   * (discover page) stays in full control of fetch logic.
   *
   * On phones (max-width: 767px) the genre picker opens as a bottom sheet that is
   * portalled to <body> (dialog semantics + focus trap) instead of the inline dropdown.
   */

  import TabIndicator from '../ui/TabIndicator.svelte';
  import GenreSheetModal from './GenreSheetModal.svelte';
  import ActiveFiltersRow from './ActiveFiltersRow.svelte';
  import {
    X,
    Palette,
    Star,
    Search,
    ChevronDown,
    SlidersHorizontal,
    Tv,
    Globe,
  } from 'lucide-svelte';

  export const UNIFIED_GENRES: UnifiedGenre[] = [
    { name: 'Action', movieId: 28, tvId: 10759 },
    { name: 'Adventure', movieId: 12, tvId: 10759 },
    { name: 'Animation', movieId: 16, tvId: 16 },
    { name: 'Comedy', movieId: 35, tvId: 35 },
    { name: 'Crime', movieId: 80, tvId: 80 },
    { name: 'Documentary', movieId: 99, tvId: 99 },
    { name: 'Drama', movieId: 18, tvId: 18 },
    { name: 'Family', movieId: 10751, tvId: 10751 },
    { name: 'Fantasy', movieId: 14, tvId: 10765 },
    { name: 'History', movieId: 36, tvId: null },
    { name: 'Horror', movieId: 27, tvId: null },
    { name: 'Kids', movieId: null, tvId: 10762 },
    { name: 'Music', movieId: 10402, tvId: null },
    { name: 'Mystery', movieId: 9648, tvId: 9648 },
    { name: 'Romance', movieId: 10749, tvId: null },
    { name: 'Sci-Fi', movieId: 878, tvId: 10765 },
    { name: 'Thriller', movieId: 53, tvId: null },
    { name: 'War', movieId: 10752, tvId: 10768 },
    { name: 'Western', movieId: 37, tvId: 37 },
  ];

  const GENRE_TINT_MAP: Record<string, string> = {
    Action: '#ef4444',
    Adventure: '#00ffa3',
    Animation: '#00f3ff',
    Comedy: '#ffb700',
    Crime: '#64748b',
    Documentary: '#78716c',
    Drama: '#8b5cf6',
    Family: '#38bdf8',
    Fantasy: '#c084fc',
    History: '#d97706',
    Horror: '#6b7280',
    Kids: '#fb923c',
    Music: '#ec4899',
    Mystery: '#6366f1',
    Romance: '#f43f5e',
    'Sci-Fi': '#0ea5e9',
    Thriller: '#7000ff',
    War: '#78716c',
    Western: '#b45309',
  };

  function getGenreTint(name: string): string {
    return GENRE_TINT_MAP[name] ?? '#64748b';
  }

  const MOVIE_BENTO_WIDE = new Set([
    'Action',
    'Adventure',
    'Documentary',
    'Drama',
    'Romance',
    'Sci-Fi',
  ]);
  const TV_BENTO_WIDE = new Set([
    'Action',
    'Adventure',
    'Documentary',
    'Drama',
    'Mystery',
    'Sci-Fi',
    'War',
    'Western',
  ]);

  function getGenreBentoSpan(name: string, type: DiscoverMediaType): 2 | 3 {
    const wideSet = type === 'movie' ? MOVIE_BENTO_WIDE : TV_BENTO_WIDE;
    return wideSet.has(name) ? 3 : 2;
  }

  // ── Props — all $bindable so parent can react to filter changes ───────────
  interface Props {
    mediaType: DiscoverMediaType;
    sortBy: string;
    searchQuery: string;
    selectedGenres: UnifiedGenre[];
    fromYear: string;
    toYear: string;
    minRating: number;
    maxRating: number;
    resolvedGenreIds?: number[];
    hasFilter?: boolean;
    /** Adds a third "Collection" tab to the media toggle. */
    includeCollectionTab?: boolean;
    /** Hides every filter except the media toggle while the collection tab is active. */
    hideNonCollectionFilters?: boolean;
    /** Optional custom sort option list (used by Library view). */
    customSortOptions?: readonly { value: string; label: string }[];
    /** Enables P0.6 streaming service (#019) & origin country discovery strip. */
    showDiscoveryStreams?: boolean;
    selectedProviders?: number[];
    originCountry?: string;
    onStreamFilterChange?: () => void;
    onMediaTypeChange: (t: DiscoverMediaType) => void;
    onSortChange: (v: string) => void;
    onSearchInput: () => void;
    onGenreToggle: (g: UnifiedGenre) => void;
    onYearChange: () => void;
    onRatingChange: () => void;
    onClearAll: () => void;
  }

  let {
    mediaType = $bindable(),
    sortBy = $bindable(),
    searchQuery = $bindable(),
    selectedGenres = $bindable(),
    fromYear = $bindable(),
    toYear = $bindable(),
    minRating = $bindable(),
    maxRating = $bindable(),
    resolvedGenreIds = $bindable([] as number[]),
    hasFilter = $bindable(false),
    includeCollectionTab = false,
    hideNonCollectionFilters = false,
    customSortOptions,
    showDiscoveryStreams = true,
    selectedProviders = $bindable([] as number[]),
    originCountry = $bindable(''),
    onStreamFilterChange,
    onMediaTypeChange,
    onSortChange,
    onSearchInput,
    onGenreToggle,
    onYearChange,
    onRatingChange,
    onClearAll,
  }: Props = $props();

  const defaultSortOptions = [
    { value: 'popular_today', label: 'Popular Today' },
    { value: 'popularity.desc', label: 'Popularity ↓' },
    { value: 'popularity.asc', label: 'Popularity ↑' },
    { value: 'release_date.desc', label: 'Release Date ↓' },
    { value: 'release_date.asc', label: 'Release Date ↑' },
    { value: 'vote_average.desc', label: 'Rating ↓' },
    { value: 'vote_average.asc', label: 'Rating ↑' },
    { value: 'title.asc', label: 'Title A→Z' },
    { value: 'title.desc', label: 'Title Z→A' },
  ];
  const sortOptions = $derived(customSortOptions ?? defaultSortOptions);

  function toggleProvider(providerId: number) {
    if (selectedProviders.includes(providerId)) {
      selectedProviders = selectedProviders.filter((id) => id !== providerId);
    } else {
      selectedProviders = [...selectedProviders, providerId];
    }
    onStreamFilterChange?.();
  }

  function selectCountry(code: string) {
    originCountry = originCountry === code && code !== '' ? '' : code;
    regionDropdownOpen = false;
    onStreamFilterChange?.();
  }

  const currentYear = new Date().getFullYear();

  const toggleModes = $derived<readonly DiscoverMediaType[]>(
    includeCollectionTab ? ['movie', 'tv', 'collections'] : ['movie', 'tv'],
  );
  // Picker dropdowns (desktop) / portalled sheet (mobile) open/close
  let genreDropdownOpen = $state(false);
  let genreDropdownRef = $state<HTMLDivElement | null>(null);
  let genreButtonRef = $state<HTMLButtonElement | null>(null);

  let publisherDropdownOpen = $state(false);
  let publisherDropdownRef = $state<HTMLDivElement | null>(null);
  let publisherButtonRef = $state<HTMLButtonElement | null>(null);

  let regionDropdownOpen = $state(false);
  let regionDropdownRef = $state<HTMLDivElement | null>(null);
  let regionButtonRef = $state<HTMLButtonElement | null>(null);

  let searchInputRef = $state<HTMLInputElement | null>(null);
  let pickerSheetRef = $state<HTMLDialogElement | null>(null);
  let isMobileSheet = $state(false);
  let filtersExpanded = $state(false);

  const activeMobileSheet = $derived<'genre' | 'publisher' | 'region' | null>(
    genreDropdownOpen
      ? 'genre'
      : publisherDropdownOpen
        ? 'publisher'
        : regionDropdownOpen
          ? 'region'
          : null,
  );

  function toggleDropdown(which: 'genre' | 'publisher' | 'region' | 'rating') {
    const nextGenre = which === 'genre' ? !genreDropdownOpen : false;
    const nextPublisher = which === 'publisher' ? !publisherDropdownOpen : false;
    const nextRegion = which === 'region' ? !regionDropdownOpen : false;
    const nextRating = which === 'rating' ? !ratingPanelOpen : false;
    genreDropdownOpen = nextGenre;
    publisherDropdownOpen = nextPublisher;
    regionDropdownOpen = nextRegion;
    ratingPanelOpen = nextRating;
  }

  function closeActiveSheet(restoreFocus = true) {
    const sheet = activeMobileSheet;
    genreDropdownOpen = false;
    publisherDropdownOpen = false;
    regionDropdownOpen = false;
    if (restoreFocus) {
      queueMicrotask(() => {
        if (sheet === 'genre') genreButtonRef?.focus();
        else if (sheet === 'publisher') publisherButtonRef?.focus();
        else if (sheet === 'region') regionButtonRef?.focus();
      });
    }
  }

  // Rating panel open/close
  let ratingPanelOpen = $state(false);
  let ratingPanelRef = $state<HTMLDivElement | null>(null);
  let ratingButtonRef = $state<HTMLButtonElement | null>(null);

  // Sync computed values to bindable props so parent can read them
  $effect(() => {
    hasFilter =
      selectedGenres.length > 0 ||
      selectedProviders.length > 0 ||
      originCountry !== '' ||
      fromYear !== '' ||
      toYear !== '' ||
      minRating > 0 ||
      maxRating < 10 ||
      searchQuery.trim() !== '';
  });

  $effect(() => {
    resolvedGenreIds = selectedGenres
      .map((g) => (mediaType === 'movie' ? g.movieId : g.tvId))
      .filter((id): id is number => id !== null);
  });

  // ── Outside-click & Escape handlers ──────────────────────────────────────
  function onDocClick(e: MouseEvent) {
    const target = e.target as Node;
    if (pickerSheetRef?.contains(target)) return;
    if (genreDropdownRef && !genreDropdownRef.contains(target)) {
      genreDropdownOpen = false;
    }
    if (publisherDropdownRef && !publisherDropdownRef.contains(target)) {
      publisherDropdownOpen = false;
    }
    if (regionDropdownRef && !regionDropdownRef.contains(target)) {
      regionDropdownOpen = false;
    }
    if (ratingPanelRef && !ratingPanelRef.contains(target)) {
      ratingPanelOpen = false;
    }
  }

  function onDocKeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || (isMobileSheet && activeMobileSheet)) return;
    if (genreDropdownOpen) {
      genreDropdownOpen = false;
      genreButtonRef?.focus();
    } else if (publisherDropdownOpen) {
      publisherDropdownOpen = false;
      publisherButtonRef?.focus();
    } else if (regionDropdownOpen) {
      regionDropdownOpen = false;
      regionButtonRef?.focus();
    } else if (ratingPanelOpen) {
      ratingPanelOpen = false;
      ratingButtonRef?.focus();
    }
  }

  // Attach/detach document listeners via $effect
  $effect(() => {
    document.addEventListener('click', onDocClick);
    document.addEventListener('keydown', onDocKeydown);
    return () => {
      document.removeEventListener('click', onDocClick);
      document.removeEventListener('keydown', onDocKeydown);
    };
  });

  // Phones get the portalled picker sheet instead of the inline dropdown
  $effect(() => {
    const query = matchMedia('(max-width: 767px)');
    const update = () => (isMobileSheet = query.matches);
    update();
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  });

  // Open native modal <dialog> and move focus into the sheet when it opens
  $effect(() => {
    const dlg = pickerSheetRef;
    if (!activeMobileSheet || !isMobileSheet || !dlg) return;
    if (typeof dlg.showModal === 'function' && !dlg.open) {
      dlg.showModal();
    }
    queueMicrotask(() => dlg.querySelector('button')?.focus());
    return () => {
      if (typeof dlg.close === 'function' && dlg.open) {
        dlg.close();
      }
    };
  });

  function isGenreSelected(g: UnifiedGenre): boolean {
    return selectedGenres.some((sg) => sg.name === g.name);
  }

  const selectedProviderOptions = $derived(
    STREAMING_PROVIDERS.filter((p) => selectedProviders.includes(p.id)),
  );
  const publisherButtonLabel = $derived(
    selectedProviderOptions.length === 0
      ? 'Publisher'
      : selectedProviderOptions.length === 1
        ? selectedProviderOptions[0].name
        : `${selectedProviderOptions.length} Publishers`,
  );
  const regionButtonLabel = $derived(
    originCountry === ''
      ? 'Region'
      : (ORIGIN_COUNTRIES.find((c) => c.code === originCountry)?.label ?? originCountry),
  );

  // Genres filtered by current media type availability
  const availableGenres = $derived(
    UNIFIED_GENRES.filter((g) => (mediaType === 'movie' ? g.movieId !== null : g.tvId !== null)),
  );

  // Label for rating button
  const ratingLabel = $derived(
    minRating > 0 || maxRating < 10 ? `${minRating.toFixed(1)}-${maxRating.toFixed(1)}` : 'Rating',
  );
  const ratingActive = $derived(minRating > 0 || maxRating < 10);
</script>

{#snippet chip(label: string, tinted = false)}
  {#if tinted}
    <span class="genre-dot" aria-hidden="true"></span>
  {/if}
  <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
  <span>{label}</span>
{/snippet}

{#snippet streams()}
  {#if showDiscoveryStreams}
    <!-- PUBLISHER DROPDOWN -->
    <div class="filter-group stream-filter" bind:this={publisherDropdownRef}>
      <button
        type="button"
        bind:this={publisherButtonRef}
        aria-label={publisherButtonLabel}
        title={publisherButtonLabel}
        class="cui-button filter-btn {selectedProviders.length > 0 ? 'active' : ''}"
        aria-haspopup={isMobileSheet ? 'dialog' : undefined}
        aria-expanded={publisherDropdownOpen}
        onclick={(e) => {
          e.stopPropagation();
          toggleDropdown('publisher');
        }}
      >
        <Tv size={14} aria-hidden="true" />
        <span>{publisherButtonLabel}</span>
        {#if isMobileSheet}<ChevronDown size={14} aria-hidden="true" />{/if}
      </button>
      {#if selectedProviders.length > 0}
        <button
          type="button"
          class="clear-x"
          aria-label="Clear publishers"
          onclick={(e) => {
            e.stopPropagation();
            selectedProviders = [];
            onStreamFilterChange?.();
          }}
        >
          <X size={13} aria-hidden="true" />
        </button>
      {/if}

      {#if publisherDropdownOpen && !isMobileSheet}
        <div
          class="genre-dropdown cui-menu publisher-dropdown"
          role="group"
          aria-label="Choose publishers"
        >
          <div class="ux u019 genre-dropdown-grid two-col">
            {#each STREAMING_PROVIDERS as sp (sp.id)}
              {@const selected = selectedProviders.includes(sp.id)}
              <button
                type="button"
                class="genre-opt u019-chip {selected ? 'selected' : ''}"
                aria-pressed={selected}
                onclick={(e) => {
                  e.stopPropagation();
                  toggleProvider(sp.id);
                }}
              >
                {@render chip(sp.name)}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    <!-- REGION DROPDOWN -->
    <div class="filter-group stream-filter" bind:this={regionDropdownRef}>
      <button
        type="button"
        bind:this={regionButtonRef}
        aria-label={regionButtonLabel}
        title={regionButtonLabel}
        class="cui-button filter-btn {originCountry !== '' ? 'active' : ''}"
        aria-haspopup={isMobileSheet ? 'dialog' : undefined}
        aria-expanded={regionDropdownOpen}
        onclick={(e) => {
          e.stopPropagation();
          toggleDropdown('region');
        }}
      >
        <Globe size={14} aria-hidden="true" />
        <span>{regionButtonLabel}</span>
        {#if isMobileSheet}<ChevronDown size={14} aria-hidden="true" />{/if}
      </button>
      {#if originCountry !== ''}
        <button
          type="button"
          class="clear-x"
          aria-label="Clear region"
          onclick={(e) => {
            e.stopPropagation();
            originCountry = '';
            onStreamFilterChange?.();
          }}
        >
          <X size={13} aria-hidden="true" />
        </button>
      {/if}

      {#if regionDropdownOpen && !isMobileSheet}
        <div
          class="genre-dropdown cui-menu region-dropdown"
          role="group"
          aria-label="Choose region"
        >
          <div class="ux u019 genre-dropdown-grid two-col">
            {#each ORIGIN_COUNTRIES as country (country.code)}
              {@const selected = originCountry === country.code}
              <button
                type="button"
                class="genre-opt u019-chip {country.code === '' ? 'span-full' : ''} {selected
                  ? 'selected'
                  : ''}"
                aria-pressed={selected}
                onclick={(e) => {
                  e.stopPropagation();
                  selectCountry(country.code);
                }}
              >
                {@render chip(country.label)}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet titleSearch()}
  <!-- SEARCH -->
  <div class="filter-group search-group">
    <Search size={15} class="search-icon" aria-hidden="true" />
    <input
      id="filter-search"
      type="text"
      class="search-input"
      bind:this={searchInputRef}
      aria-label="Search titles"
      placeholder="Search title…"
      bind:value={searchQuery}
      oninput={onSearchInput}
    />
    {#if searchQuery}
      <button
        class="clear-x"
        aria-label="Clear title search"
        onclick={() => {
          searchQuery = '';
          onSearchInput();
          searchInputRef?.focus();
        }}
      >
        <X size={13} aria-hidden="true" />
      </button>
    {/if}
  </div>
{/snippet}

<!-- ═══════════════════════════════════════════════════════════════
     FILTER BAR
     ═══════════════════════════════════════════════════════════════ -->
<div class="filter-bar-wrap">
  <div class="filter-bar">
    <!-- MEDIA TYPE TOGGLE -->
    <div class="filter-group media-toggle-group">
      <div class="media-toggle cui-tabs" role="tablist" aria-label="Media type">
        <TabIndicator active={mediaType} />
        {#each toggleModes as m (m)}
          <button
            type="button"
            role="tab"
            aria-selected={mediaType === m}
            tabindex={mediaType === m ? 0 : -1}
            class="toggle-btn {mediaType === m ? 'active' : ''}"
            onclick={() => onMediaTypeChange(m)}
          >
            {m === 'movie' ? 'Movies' : m === 'tv' ? 'TV' : 'Collection'}
          </button>
        {/each}
      </div>
    </div>

    {#if !hideNonCollectionFilters || mediaType !== 'collections'}
      {#if isMobileSheet}{@render titleSearch()}{/if}
      {#if isMobileSheet}
        <button
          type="button"
          class="cui-button filter-btn"
          class:active={hasFilter}
          aria-expanded={filtersExpanded}
          onclick={() => (filtersExpanded = !filtersExpanded)}
        >
          <SlidersHorizontal size={16} aria-hidden="true" />
          Filters
        </button>
      {/if}
      {#if !isMobileSheet || filtersExpanded}
        <!-- GENRE DROPDOWN -->
        <div class="filter-group" bind:this={genreDropdownRef}>
          <button
            type="button"
            bind:this={genreButtonRef}
            class="cui-button filter-btn {selectedGenres.length > 0 ? 'active' : ''}"
            aria-haspopup={isMobileSheet ? 'dialog' : undefined}
            aria-expanded={genreDropdownOpen}
            onclick={(e) => {
              e.stopPropagation();
              toggleDropdown('genre');
            }}
          >
            <Palette size={15} aria-hidden="true" />
            <span
              >{selectedGenres.length === 0
                ? 'Genre'
                : selectedGenres.length === 1
                  ? selectedGenres[0].name
                  : `${selectedGenres.length} genres`}</span
            >
            <ChevronDown size={13} aria-hidden="true" />
          </button>
          {#if selectedGenres.length > 0}
            <button
              type="button"
              class="clear-x"
              aria-label="Clear genres"
              onclick={(e) => {
                e.stopPropagation();
                selectedGenres = [];
                onYearChange();
              }}
            >
              <X size={13} aria-hidden="true" />
            </button>
          {/if}

          {#if genreDropdownOpen && !isMobileSheet}
            <div class="genre-dropdown cui-menu" role="group" aria-label="Choose genres">
              <div class="genre-dropdown-head">
                <span class="genre-dropdown-title">Genres</span>
                <div class="genre-dropdown-meta">
                  <span class="genre-dropdown-count">
                    {selectedGenres.length > 0
                      ? `${selectedGenres.length} selected`
                      : `${availableGenres.length} genres`}
                  </span>
                  {#if selectedGenres.length > 0}
                    <button
                      type="button"
                      class="genre-reset-btn"
                      onclick={(e) => {
                        e.stopPropagation();
                        selectedGenres = [];
                        onYearChange();
                      }}
                    >
                      Reset
                    </button>
                  {/if}
                </div>
              </div>
              <div class="ux u019 genre-dropdown-grid bento-grid">
                {#each availableGenres as g (g.name)}
                  {@const selected = isGenreSelected(g)}
                  {@const tint = getGenreTint(g.name)}
                  {@const span = getGenreBentoSpan(g.name, mediaType)}
                  <button
                    type="button"
                    class="genre-opt u019-chip span-{span} {selected ? 'selected' : ''}"
                    style="--tint: {tint}"
                    aria-pressed={selected}
                    onclick={(e) => {
                      e.stopPropagation();
                      onGenreToggle(g);
                    }}
                  >
                    {@render chip(g.name, true)}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>

        {#if isMobileSheet}{@render streams()}{/if}
        <!-- YEAR RANGE -->
        <div class="filter-group">
          <div class="year-pair">
            <input
              id="filter-year-from"
              type="number"
              class="year-input {fromYear ? 'active' : ''}"
              aria-label="From year"
              placeholder="From"
              min="1900"
              max={currentYear}
              bind:value={fromYear}
              onchange={onYearChange}
            />
            <span class="year-sep">–</span>
            <input
              id="filter-year-to"
              type="number"
              class="year-input {toYear ? 'active' : ''}"
              aria-label="To year"
              placeholder="To"
              min="1900"
              max={currentYear + 2}
              bind:value={toYear}
              onchange={onYearChange}
            />
          </div>
        </div>

        <!-- RATING RANGE (flyout panel) -->
        <div class="filter-group" bind:this={ratingPanelRef}>
          <button
            type="button"
            bind:this={ratingButtonRef}
            class="cui-button filter-btn {ratingActive ? 'active' : ''}"
            aria-expanded={ratingPanelOpen}
            onclick={(e) => {
              e.stopPropagation();
              toggleDropdown('rating');
            }}
          >
            <Star
              size={15}
              aria-hidden="true"
              color={ratingActive ? 'var(--cui-warning)' : 'currentColor'}
            />
            <span>{ratingLabel}</span>
            <ChevronDown size={13} aria-hidden="true" />
          </button>
          {#if ratingActive}
            <button
              class="clear-x"
              aria-label="Clear rating"
              onclick={(e) => {
                e.stopPropagation();
                minRating = 0;
                maxRating = 10;
                onRatingChange();
              }}
            >
              <X size={13} aria-hidden="true" />
            </button>
          {/if}

          {#if ratingPanelOpen}
            <div class="rating-panel cui-menu">
              <div class="rating-row-item">
                <span class="rating-row-label">Min: <strong>{minRating.toFixed(1)}</strong></span>
                <input
                  id="filter-min-rating"
                  type="range"
                  class="score-slider"
                  aria-label="Minimum rating"
                  min="0"
                  max="10"
                  step="0.5"
                  bind:value={minRating}
                  style="--val: {minRating}"
                  onchange={onRatingChange}
                />
              </div>
              <div class="rating-row-item">
                <span class="rating-row-label">Max: <strong>{maxRating.toFixed(1)}</strong></span>
                <input
                  id="filter-max-rating"
                  type="range"
                  class="score-slider"
                  aria-label="Maximum rating"
                  min="0"
                  max="10"
                  step="0.5"
                  bind:value={maxRating}
                  style="--val: {maxRating}"
                  onchange={onRatingChange}
                />
              </div>
            </div>
          {/if}
        </div>

        <!-- SORT -->
        <div class="filter-group sort-group">
          <div class="select-wrapper">
            <SlidersHorizontal size={15} aria-hidden="true" class="select-icon" />
            <select
              class="sort-select"
              aria-label="Sort titles by"
              bind:value={sortBy}
              onchange={() => onSortChange(sortBy)}
            >
              {#each sortOptions as opt (opt.value)}
                <option value={opt.value}>{opt.label}</option>
              {/each}
            </select>
          </div>
        </div>

        {#if !isMobileSheet}
          {@render streams()}
          {@render titleSearch()}
        {/if}
        <!-- CLEAR ALL -->
        {#if hasFilter}
          <button class="clear-all-btn" onclick={onClearAll}>
            <X size={13} aria-hidden="true" />
            Clear
          </button>
        {/if}
      {/if}
    {/if}
  </div>

  <!-- SELECTED MULTI-PICK TAGS (shown when 2+ genres or 2+ publishers are selected) -->
  {#if selectedGenres.length > 1 || selectedProviderOptions.length > 1}
    <ActiveFiltersRow
      picks={[
        ...(selectedGenres.length > 1
          ? selectedGenres.map((g) => ({
              id: `g-${g.name}`,
              label: g.name,
              onRemove: () => onGenreToggle(g),
            }))
          : []),
        ...(selectedProviderOptions.length > 1
          ? selectedProviderOptions.map((sp) => ({
              id: `p-${sp.id}`,
              label: sp.name,
              onRemove: () => toggleProvider(sp.id),
            }))
          : []),
      ]}
      onClearAll={() => {
        const hadGenres = selectedGenres.length > 1;
        const hadProviders = selectedProviderOptions.length > 1;
        if (hadGenres) selectedGenres = [];
        if (hadProviders) selectedProviders = [];
        if (hadProviders && onStreamFilterChange) onStreamFilterChange();
        else if (hadGenres) onYearChange();
      }}
    />
  {/if}
</div>

<!-- MOBILE PICKER SHEET (core-ui Modal presentation="sheet") -->
<GenreSheetModal
  open={Boolean(activeMobileSheet && isMobileSheet)}
  title={activeMobileSheet === 'genre'
    ? 'Choose genres'
    : activeMobileSheet === 'publisher'
      ? 'Choose publishers'
      : 'Choose region'}
  twoCol={activeMobileSheet !== 'genre'}
  options={activeMobileSheet === 'genre'
    ? availableGenres.map((g) => ({
        id: g.name,
        label: g.name,
        selected: isGenreSelected(g),
        onSelect: () => onGenreToggle(g),
      }))
    : activeMobileSheet === 'publisher'
      ? STREAMING_PROVIDERS.map((sp) => ({
          id: String(sp.id),
          label: sp.name,
          selected: selectedProviders.includes(sp.id),
          onSelect: () => toggleProvider(sp.id),
        }))
      : ORIGIN_COUNTRIES.map((country) => ({
          id: country.code || 'all',
          label: country.label,
          selected: originCountry === country.code,
          spanFull: country.code === '',
          onSelect: () => {
            selectCountry(country.code);
            closeActiveSheet();
          },
        }))}
  onClose={() => closeActiveSheet()}
/>

<style>
  /* ── Wrapper ────────────────────────────────────────────────────────── */
  .filter-bar-wrap {
    position: relative;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    flex-shrink: 0;
    z-index: var(--cui-z-dropdown);
  }

  /* ── Bar ────────────────────────────────────────────────────────────── */
  .filter-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-screen-margin);
    background: var(--cui-toolbar-bg);
    backdrop-filter: blur(30px) saturate(180%);
    -webkit-backdrop-filter: blur(30px) saturate(180%);
    border-bottom: 1px solid var(--cui-control-border);
    box-shadow:
      0 8px 32px var(--cui-shadow-color),
      inset 0 1px 0 var(--cui-surface-hover);
    position: relative;
    z-index: 2;
  }

  /* ── Group ──────────────────────────────────────────────────────────── */
  .filter-group {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  .media-toggle {
    display: flex;
    gap: 2px;
    background:
      linear-gradient(135deg, var(--cui-control-border) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--cui-control-border) 0 7px, transparent 7.3px),
      var(--cui-control-inset);
    background-origin: border-box;
    border: 1px solid var(--cui-control-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
    padding: 3px;
    box-shadow: inset 0 2px 4px var(--cui-shadow-color);
    position: relative;
    isolation: isolate;
  }
  .media-toggle .toggle-btn {
    padding: 0 var(--cui-space-md);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
    background: transparent;
    border: none;
    cursor: pointer;
    transition:
      color var(--cui-duration-base) var(--cui-ease-out),
      box-shadow var(--cui-duration-base) var(--cui-ease-out);
    font-family: var(--cui-font-mono);
    position: relative;
    z-index: 1;
    min-height: 30px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  @media (hover: hover) {
    .media-toggle .toggle-btn:hover:not(.active) {
      color: var(--cui-text-primary);
    }
  }
  .media-toggle .toggle-btn.active {
    color: var(--cui-primary);
    box-shadow:
      0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent),
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 15%, transparent);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }
  .search-group :global(.search-icon) {
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  /* ── Generic filter button (Genre, Rating) ──────────────────────────── */
  .filter-btn {
    --fb-edge: var(--cui-control-border);
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: 38px;
    padding: 0 var(--cui-space-sm);
    background:
      linear-gradient(135deg, var(--fb-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--fb-edge) 0 5.5px, transparent 5.8px),
      var(--cui-control-bg);
    background-origin: border-box;
    border: 1px solid var(--fb-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    color: var(--cui-text-secondary);
    font-size: 0.8125rem;
    line-height: 1;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--cui-duration-base) var(--cui-ease-out),
      border-color var(--cui-duration-base) var(--cui-ease-out),
      color var(--cui-duration-base) var(--cui-ease-out),
      box-shadow var(--cui-duration-base) var(--cui-ease-out);
    white-space: nowrap;
    font-family: var(--cui-font-body);
  }
  @media (hover: hover) {
    .filter-btn:hover {
      --fb-edge: var(--cui-line-strong);
      background:
        linear-gradient(135deg, var(--fb-edge) 0 5.5px, transparent 5.8px),
        linear-gradient(315deg, var(--fb-edge) 0 5.5px, transparent 5.8px),
        var(--cui-control-hover);
      background-origin: border-box;
      color: var(--cui-text-primary);
      border-color: var(--fb-edge);
    }
  }
  .filter-btn[aria-expanded='true'],
  .filter-btn.active {
    --fb-edge: color-mix(in srgb, var(--cui-primary) 38%, transparent);
    background:
      linear-gradient(135deg, var(--fb-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--fb-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(
        to bottom,
        color-mix(in srgb, var(--cui-primary) 14%, transparent),
        color-mix(in srgb, var(--cui-primary) 6%, transparent)
      );
    background-origin: border-box;
    border-color: var(--fb-edge);
    color: var(--cui-primary);
    box-shadow:
      inset 0 1px 0 color-mix(in srgb, var(--cui-primary) 18%, transparent),
      0 0 10px color-mix(in srgb, var(--cui-primary) 12%, transparent);
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 22%, transparent));
    text-shadow: 0 0 10px color-mix(in srgb, var(--cui-primary) 40%, transparent);
  }

  /* ── Genre dropdown ─────────────────────────────────────────────────── */
  .genre-dropdown,
  .rating-panel {
    --menu-edge: color-mix(in srgb, var(--cui-line-strong) 82%, var(--cui-primary) 16%);
    position: absolute;
    top: calc(100% + 8px);
    left: 0;
    z-index: var(--cui-z-popover);
    max-height: 60dvh;
    max-width: min(448px, calc(100vw - 24px));
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
    background:
      linear-gradient(135deg, var(--menu-edge) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--menu-edge) 0 7px, transparent 7.3px),
      var(--cui-glass-heavy);
    background-origin: border-box;
    border: 1px solid var(--menu-edge);
    overflow-y: auto;
    overscroll-behavior: contain;
    backdrop-filter: blur(20px);
    transform-origin: top left;
  }
  .genre-dropdown {
    width: 448px;
    padding: 12px;
    box-shadow:
      0 24px 60px var(--cui-shadow-color-strong),
      0 0 0 1px color-mix(in srgb, var(--cui-primary) 6%, transparent);
  }
  .genre-dropdown-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    margin-bottom: 10px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--cui-line);
  }
  .genre-dropdown-title {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }
  .genre-dropdown-meta {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .genre-dropdown-count {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }
  .genre-reset-btn {
    padding: 2px 7px;
    border: 1px solid var(--cui-tone-danger-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-danger);
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out);
  }
  @media (hover: hover) {
    .genre-reset-btn:hover {
      border-color: var(--cui-danger);
      color: var(--cui-text-primary);
    }
  }
  .genre-dropdown-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }
  .genre-dropdown-grid.bento-grid {
    grid-template-columns: repeat(6, minmax(0, 1fr));
    grid-auto-flow: dense;
    gap: 6px;
  }
  .genre-opt.span-2 {
    grid-column: span 2;
  }
  .genre-opt.span-3 {
    grid-column: span 3;
  }
  .u019-chip {
    --chip-edge: var(--cui-control-border);
    position: relative;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    min-width: 0;
    min-height: 34px;
    padding: 0 10px 0 26px;
    border: 1px solid var(--chip-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background:
      linear-gradient(135deg, var(--chip-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--chip-edge) 0 4px, transparent 4.3px),
      var(--cui-surface-hover);
    background-origin: border-box;
    color: var(--cui-text-secondary);
    font-size: 0.75rem;
    line-height: 1.2;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-align: left;
    cursor: pointer;
    font-family: var(--cui-font-body);
    transition:
      background-color 0.35s var(--ux-ease),
      border-color 0.25s var(--ux-ease),
      color 0.3s var(--ux-ease),
      box-shadow 0.3s var(--ux-ease),
      transform 0.4s var(--ux-spring);
  }
  .u019-chip .genre-dot {
    position: absolute;
    inset-inline-start: 10px;
    width: 6px;
    height: 6px;
    background: var(--tint, var(--cui-primary));
    box-shadow: 0 0 6px color-mix(in srgb, var(--tint, var(--cui-primary)) 55%, transparent);
    transform: rotate(45deg);
    transition:
      opacity 0.2s var(--ux-ease),
      transform 0.3s var(--ux-ease);
  }
  .u019-chip i {
    display: grid;
    position: absolute;
    inset-inline-start: 7px;
    width: 14px;
    opacity: 0;
    transition:
      transform 0.45s var(--ux-spring),
      opacity 0.25s var(--ux-ease);
  }
  .u019-chip svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 2.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .u019-chip span:not(.genre-dot) {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .u019-chip[aria-pressed='true'] {
    --chip-edge: var(--tint, var(--cui-primary));
    background:
      linear-gradient(135deg, var(--chip-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--chip-edge) 0 4px, transparent 4.3px),
      color-mix(in srgb, var(--tint, var(--cui-primary)) 22%, var(--cui-control-inset));
    background-origin: border-box;
    border-color: var(--chip-edge);
    color: var(--cui-text-primary);
    box-shadow: 0 0 10px color-mix(in srgb, var(--tint, var(--cui-primary)) 35%, transparent);
  }
  .u019-chip[aria-pressed='true'] .genre-dot {
    opacity: 0;
    transform: rotate(45deg) scale(0.4);
  }
  .u019-chip[aria-pressed='true'] i {
    opacity: 1;
    color: var(--tint, var(--cui-primary));
  }
  @media (hover: hover) and (pointer: fine) {
    .u019-chip:hover:not([aria-pressed='true']) {
      --chip-edge: color-mix(in srgb, var(--tint, var(--cui-primary)) 55%, transparent);
      background:
        linear-gradient(135deg, var(--chip-edge) 0 4px, transparent 4.3px),
        linear-gradient(315deg, var(--chip-edge) 0 4px, transparent 4.3px),
        color-mix(in srgb, var(--tint, var(--cui-primary)) 18%, var(--cui-surface-hover));
      background-origin: border-box;
      border-color: var(--chip-edge);
      color: var(--cui-text-primary);
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .u019-chip:active {
      transform: scale(0.96);
    }
    .u019-chip[aria-pressed='false'] i {
      transform: translateX(-4px);
    }
  }

  /* ── Year inputs ────────────────────────────────────────────────────── */
  .year-pair {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xxs);
  }
  .year-input {
    width: 72px;
    min-height: 38px;
    padding: 0 var(--cui-space-xs);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-control-border);
    border-radius: var(--cui-control-radius);
    color: var(--cui-text-primary);
    font-size: 0.8125rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    text-align: center;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .year-input::-webkit-outer-spin-button,
  .year-input::-webkit-inner-spin-button {
    -webkit-appearance: none;
  }
  .year-input:focus,
  .year-input.active {
    outline: none;
    border-color: color-mix(in srgb, var(--cui-primary) 45%, transparent);
    background: var(--cui-input-bg-heavy);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }
  .year-sep {
    color: var(--cui-text-disabled);
    font-size: 0.9rem;
    pointer-events: none;
  }

  /* ── Rating panel ───────────────────────────────────────────────────── */
  .rating-panel {
    padding: var(--cui-space-md);
    width: 240px;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .rating-row-item {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .rating-row-label {
    font-size: var(--cui-text-xs);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    letter-spacing: 0.05em;
  }

  .rating-row-label strong {
    color: var(--cui-gold);
  }

  .score-slider {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 5px;
    border-radius: 3px;
    cursor: pointer;
    outline: none;
    background: linear-gradient(
      to right,
      var(--cui-gold) 0%,
      var(--cui-gold) calc(var(--val, 0) * 10%),
      var(--cui-glass-border) calc(var(--val, 0) * 10%)
    );
    box-shadow: inset 0 1px 2px var(--cui-shadow-color);
  }
  .score-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 17px;
    height: 17px;
    border-radius: 50%;
    background: var(--cui-gold);
    box-shadow:
      0 0 6px color-mix(in srgb, var(--cui-gold) 50%, transparent),
      inset 0 1px 1px var(--cui-glass-border);
    cursor: pointer;
    transition:
      transform 140ms,
      box-shadow 140ms;
  }

  /* ── Sort select ────────────────────────────────────────────────────── */
  .select-wrapper {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .select-wrapper :global(.select-icon) {
    color: var(--cui-text-tertiary);
    pointer-events: none;
    flex-shrink: 0;
  }

  .sort-select {
    min-height: 38px;
    padding: 0 2rem 0 var(--cui-space-sm);
    background:
      linear-gradient(135deg, var(--cui-control-border) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--cui-control-border) 0 5.5px, transparent 5.8px),
      var(--cui-control-inset);
    background-origin: border-box;
    border: 1px solid var(--cui-control-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    color: var(--cui-text-secondary);
    font-size: 0.8125rem;
    font-weight: 600;
    font-family: var(--cui-font-mono);
    cursor: pointer;
    appearance: none;
    transition:
      border-color var(--cui-duration-base) var(--cui-ease-out),
      color var(--cui-duration-base) var(--cui-ease-out),
      box-shadow var(--cui-duration-base) var(--cui-ease-out);
    background-image:
      url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='12' viewBox='0 0 24 24' fill='none' stroke='rgba(255,255,255,0.4)' stroke-width='2'%3E%3Cpolyline points='6 9 12 15 18 9'%3E%3C/polyline%3E%3C/svg%3E"),
      linear-gradient(135deg, var(--cui-control-border) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--cui-control-border) 0 5.5px, transparent 5.8px);
    background-repeat: no-repeat, no-repeat, no-repeat;
    background-position: right 0.6rem center, 0 0, 0 0;
  }
  .sort-select:focus {
    outline: none;
    border-color: color-mix(in srgb, var(--cui-primary) 40%, transparent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 10%, transparent);
    color: var(--cui-text-primary);
  }
  .sort-select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  /* ── Search ─────────────────────────────────────────────────────────── */
  .search-group {
    flex: 1;
    min-width: 160px;
    max-width: 300px;
    min-height: 38px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-control-border);
    border-radius: var(--cui-control-radius);
    padding: 0 var(--cui-space-sm);
    transition:
      background-color var(--cui-duration-base) var(--cui-ease-out),
      border-color var(--cui-duration-base) var(--cui-ease-out),
      box-shadow var(--cui-duration-base) var(--cui-ease-out);
    box-shadow: inset 0 2px 4px var(--cui-shadow-color);
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .search-group:focus-within {
    background: var(--cui-input-bg-heavy);
    border-color: color-mix(in srgb, var(--cui-primary) 45%, transparent);
    box-shadow:
      0 0 0 2px color-mix(in srgb, var(--cui-primary) 12%, transparent),
      inset 0 2px 4px var(--cui-shadow-color);
  }
  .search-group:has(input:focus-visible) {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .search-input {
    flex: 1;
    background: none;
    border: none;
    outline: none;
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-family: var(--cui-font-body);
    min-width: 0;
    width: 100%;
  }
  .search-input::placeholder {
    color: var(--cui-text-tertiary);
  }

  /* ── Clear X ────────────────────────────────────────────────────────── */
  .clear-x {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 2px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    color: var(--cui-text-secondary);
    background: var(--cui-surface-hover);
    border: none;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      background var(--cui-duration-fast) var(--cui-ease-out);
    min-width: 24px;
    min-height: 24px;
  }
  @media (hover: hover) {
    .clear-x:hover {
      color: var(--cui-text-primary);
      background: var(--cui-control-hover);
    }
  }

  /* ── Clear all button ───────────────────────────────────────────────── */
  .clear-all-btn {
    --ca-edge: var(--cui-tone-danger-border);
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-height: 38px;
    padding: 0 var(--cui-space-sm);
    background:
      linear-gradient(135deg, var(--ca-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--ca-edge) 0 5.5px, transparent 5.8px),
      var(--cui-tone-danger-bg);
    background-origin: border-box;
    border: 1px solid var(--ca-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    color: var(--cui-danger);
    font-size: 0.8125rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out),
      box-shadow var(--cui-duration-fast) var(--cui-ease-out);
    white-space: nowrap;
    font-family: var(--cui-font-body);
  }
  @media (hover: hover) {
    .clear-all-btn:hover {
      --ca-edge: var(--cui-danger);
      background:
        linear-gradient(135deg, var(--ca-edge) 0 5.5px, transparent 5.8px),
        linear-gradient(315deg, var(--ca-edge) 0 5.5px, transparent 5.8px),
        var(--cui-tone-danger-bg);
      background-origin: border-box;
      border-color: var(--ca-edge);
      color: var(--cui-text-primary);
      box-shadow: 0 4px 12px color-mix(in srgb, var(--cui-danger) 15%, transparent);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .filter-btn,
    .media-toggle .toggle-btn,
    .clear-all-btn,
    .u019-chip,
    .u019-chip .genre-dot,
    .u019-chip i,
    .u019-chip span,
    .genre-reset-btn {
      transition: none;
      transform: none;
    }
  }

  .filter-btn:focus-visible,
  .toggle-btn:focus-visible,
  .genre-opt:focus-visible,
  .clear-x:focus-visible,
  .clear-all-btn:focus-visible,
  .year-input:focus-visible,
  .sort-select:focus-visible,
  .score-slider:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  .genre-dropdown.publisher-dropdown,
  .genre-dropdown.region-dropdown {
    width: 340px;
  }

  .genre-dropdown-grid.two-col {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .genre-opt.span-full {
    grid-column: 1 / -1;
  }

  @media (min-width: 768px) {
    .sort-select {
      width: 9.8125rem;
    }
    .search-group {
      flex: 1 1 160px;
    }
    .search-input {
      min-width: 7rem;
      width: 0;
    }
    .search-group > .clear-x {
      flex-shrink: 0;
    }
    .stream-filter .genre-dropdown {
      transform-origin: top right;
      left: auto;
      right: 0;
      max-height: 50dvh;
      overflow-y: auto;
    }
  }

  @media (min-width: 768px) {
    .filter-bar-wrap {
      container: filters / inline-size;
    }
    @container filters (width < 1180px) {
      .select-wrapper :global(.select-icon) {
        display: none;
      }
      .year-input {
        width: 62px;
        padding-inline: var(--cui-space-xs);
      }
    }
    @container filters (width < 1150px) {
      .filter-group:has(.genre-dropdown, .rating-panel) {
        position: static;
      }
      .filter-group .genre-dropdown,
      .rating-panel {
        left: 0;
        right: 0;
        margin-inline: auto;
        top: 100%;
        max-height: 50dvh;
        overflow-y: auto;
      }
    }
  }

  @media (pointer: coarse) {
    .filter-btn,
    .media-toggle .toggle-btn,
    .genre-opt,
    .sort-select,
    .year-input,
    .search-group,
    .clear-all-btn,
    .clear-x {
      min-height: 44px;
    }
    .clear-x {
      min-width: 44px;
    }
  }

  /* ── Mobile ── */
  @media (max-width: 767px) {
    .filter-bar-wrap {
      max-height: 60dvh;
      overflow-y: auto;
      position: sticky;
      top: 0;
      z-index: 2;
      isolation: isolate;
      gap: 0;
      width: 100%;
      max-width: 100%;
    }
    .filter-bar {
      flex-shrink: 0;
      flex-wrap: wrap;
      overflow-x: visible;
      margin: 0;
      background: var(--cui-toolbar-bg);
      width: 100%;
      max-width: 100%;
      box-sizing: border-box;
      padding: var(--cui-space-xs, 8px) var(--cui-space-md, 16px);
      gap: var(--cui-space-xs, 8px);
    }
    .filter-group {
      flex-shrink: 1;
      min-width: 0;
      max-width: 100%;
    }
    .media-toggle-group {
      flex: 1 1 100%;
      width: 100%;
    }
    .media-toggle {
      width: 100%;
      height: auto;
      min-height: 44px;
    }
    .media-toggle .toggle-btn {
      flex: 1 1 0;
      min-width: 0;
      height: auto;
      min-height: 40px;
      padding: 0.4rem 0.7rem;
      font-size: 0.7rem;
      text-align: center;
    }
    .search-group {
      flex: 1 1 100%;
      width: 100%;
      min-width: 0;
      max-width: 100%;
      box-sizing: border-box;
      height: auto;
      min-height: 44px;
      padding: 0 var(--cui-space-md, 16px) 0 var(--cui-space-sm, 12px);
    }
    .filter-btn {
      height: auto;
      padding: var(--cui-space-xs, 8px) var(--cui-space-sm, 12px);
      font-size: var(--cui-text-xs, 0.75rem);
    }
    .sort-group {
      flex: 1 1 130px;
    }
    .select-wrapper {
      width: 100%;
      min-width: 0;
    }
    .sort-select {
      height: auto;
      width: 100%;
      min-width: 0;
      max-width: 100%;
      padding: var(--cui-space-xs, 8px) 1.65rem var(--cui-space-xs, 8px) var(--cui-space-sm, 12px);
    }
    .search-input,
    .sort-select {
      font-size: var(--cui-text-base);
    }
    .search-input {
      min-width: 7rem;
    }
    .clear-x {
      min-width: var(--cui-touch-min);
    }
    .year-input {
      height: auto;
      width: 62px;
      font-size: var(--cui-text-base);
      padding: var(--cui-space-xxs, 4px) var(--cui-space-xs, 8px);
    }
    .clear-all-btn {
      height: auto;
      padding: var(--cui-space-xs, 8px) var(--cui-space-sm, 12px);
      font-size: var(--cui-text-xs, 0.75rem);
    }
    .genre-dropdown {
      position: fixed;
      left: 0.75rem;
      right: 0.75rem;
      width: auto;
      max-width: none;
      top: max(72px, env(safe-area-inset-top));
      bottom: calc(72px + env(safe-area-inset-bottom, 0px));
      max-height: none;
      overflow-y: auto;
      overscroll-behavior: contain;
      z-index: var(--cui-z-overlay);
      touch-action: pan-y;
    }
    .genre-dropdown-grid,
    .genre-dropdown-grid.bento-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: var(--cui-space-xs, 8px);
    }
    .genre-opt.span-2,
    .genre-opt.span-3 {
      grid-column: span 1;
    }
    .genre-opt,
    .filter-btn,
    .media-toggle .toggle-btn,
    .sort-select,
    .year-input,
    .clear-all-btn,
    .clear-x {
      min-height: 44px;
    }
    .filter-group:has(.rating-panel) {
      position: static;
    }
    .rating-panel {
      position: absolute;
      left: 0.75rem;
      right: 0.75rem;
      width: auto;
      max-width: none;
      bottom: 4rem;
      top: auto;
      z-index: var(--cui-z-overlay);
      touch-action: pan-y;
    }
  }
</style>
