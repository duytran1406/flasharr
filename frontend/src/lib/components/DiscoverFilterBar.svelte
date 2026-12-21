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

  import { tick } from 'svelte';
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

  function getGenreTint(name: string): string {
    const map: Record<string, string> = {
      Action: 'var(--cui-danger)',
      Adventure: 'var(--cui-secondary)',
      Animation: 'var(--cui-primary)',
      Comedy: 'var(--cui-gold)',
      Crime: 'var(--cui-text-secondary)',
      Documentary: 'var(--cui-text-tertiary)',
      Drama: 'var(--cui-score-elite)',
      Family: 'var(--cui-info)',
      Fantasy: 'var(--cui-accent)',
      History: 'var(--cui-score-suboptimal)',
      Horror: 'var(--cui-danger)',
      Kids: 'var(--cui-gold)',
      Music: 'var(--cui-accent)',
      Mystery: 'var(--cui-score-elite)',
      Romance: 'var(--cui-danger)',
      'Sci-Fi': 'var(--cui-primary)',
      Thriller: 'var(--cui-accent)',
      War: 'var(--cui-text-tertiary)',
      Western: 'var(--cui-score-suboptimal)',
    };
    return map[name] ?? 'var(--cui-text-secondary)';
  }

  function getProviderTint(id: number): string {
    const map: Record<number, string> = {
      8: 'var(--cui-danger)',
      350: 'var(--cui-text-primary)',
      337: 'var(--cui-info)',
      119: 'var(--cui-primary)',
      1899: 'var(--cui-accent)',
      283: 'var(--cui-gold)',
      15: 'var(--cui-secondary)',
      531: 'var(--cui-info)',
    };
    return map[id] ?? 'var(--cui-primary)';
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

  // Lucian #416 jelly thumb: leading edge leads, trailing edge catches up.
  let toggleWrap: HTMLElement | undefined = $state();
  let toggleBtns: HTMLButtonElement[] = [];
  let thumbL = $state(2);
  let thumbR = $state(2);
  let thumbTransition = $state({ l: '0s', r: '0s' });

  const TOGGLE_ORDER: DiscoverMediaType[] = ['movie', 'tv', 'collections'];
  const toggleModes = $derived<readonly DiscoverMediaType[]>(
    includeCollectionTab ? ['movie', 'tv', 'collections'] : ['movie', 'tv'],
  );
  let lastToggleIndex = -1;
  let thumbPlaced = false;

  async function placeThumb(dir: number) {
    await tick();
    const wrap = toggleWrap;
    const btn = toggleBtns[TOGGLE_ORDER.indexOf(mediaType)];
    if (!wrap || !btn) return;
    const instant = !thumbPlaced || dir === 0;
    thumbPlaced = true;
    thumbTransition = instant
      ? { l: '0s', r: '0s' }
      : dir > 0
        ? { l: '0.62s', r: '0.38s' }
        : { l: '0.38s', r: '0.62s' };
    thumbL = btn.offsetLeft;
    thumbR = wrap.clientWidth - btn.offsetLeft - btn.offsetWidth;
  }

  $effect(() => {
    void mediaType;
    void includeCollectionTab;
    const idx = TOGGLE_ORDER.indexOf(mediaType);
    const dir = idx >= lastToggleIndex ? 1 : -1;
    lastToggleIndex = idx;
    placeThumb(dir);
  });

  $effect(() => {
    const wrap = toggleWrap;
    if (!wrap || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      void placeThumb(0);
    });
    ro.observe(wrap);
    return () => ro.disconnect();
  });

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

<!-- ═══════════════════════════════════════════════════════════════
     FILTER BAR
     ═══════════════════════════════════════════════════════════════ -->
<div class="filter-bar-wrap">
  <div class="filter-bar">
    <!-- MEDIA TYPE TOGGLE -->
    <div class="filter-group media-toggle-group">
      <div class="media-toggle" role="tablist" aria-label="Media type" bind:this={toggleWrap}>
        <span
          class="u416-th"
          aria-hidden="true"
          style:left={`${thumbL}px`}
          style:right={`${thumbR}px`}
          style:transition-property="left,right"
          style:transition-duration={`${thumbTransition.l},${thumbTransition.r}`}
          style:transition-timing-function="cubic-bezier(0.25, 1, 0.5, 1)"
        ></span>
        {#each toggleModes as m, i (m)}
          <button
            type="button"
            role="tab"
            aria-selected={mediaType === m}
            tabindex={mediaType === m ? 0 : -1}
            bind:this={toggleBtns[i]}
            class="toggle-btn {mediaType === m ? 'active' : ''}"
            onclick={() => onMediaTypeChange(m)}
            onkeydown={(e) => {
              const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
              if (!keys.includes(e.key)) return;
              e.preventDefault();
              const len = toggleModes.length;
              const next =
                e.key === 'Home'
                  ? 0
                  : e.key === 'End'
                    ? len - 1
                    : e.key === 'ArrowRight'
                      ? (i + 1) % len
                      : (i - 1 + len) % len;
              const nextMode = toggleModes[next];
              if (nextMode) {
                onMediaTypeChange(nextMode);
                tick().then(() => toggleBtns[next]?.focus());
              }
            }}
          >
            {m === 'movie' ? 'Movies' : m === 'tv' ? 'TV' : 'Collection'}
          </button>
        {/each}
      </div>
    </div>

    {#if !hideNonCollectionFilters || mediaType !== 'collections'}
      <!-- SEARCH -->
      <div class="filter-group search-group">
        <Search size={14} aria-hidden="true" color="var(--cui-text-secondary)" />
        <input
          id="filter-search"
          type="text"
          class="search-input"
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
            }}
          >
            <X size={14} aria-hidden="true" />
          </button>
        {/if}
      </div>

      {#if isMobileSheet}
        <button
          type="button"
          class="filter-btn"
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
            class="filter-btn {selectedGenres.length > 0 ? 'active' : ''}"
            aria-haspopup={isMobileSheet ? 'dialog' : undefined}
            aria-expanded={genreDropdownOpen}
            onclick={(e) => {
              e.stopPropagation();
              toggleDropdown('genre');
            }}
          >
            <Palette size={14} aria-hidden="true" />
            <span
              >{selectedGenres.length === 0
                ? 'Genre'
                : selectedGenres.length === 1
                  ? selectedGenres[0].name
                  : `${selectedGenres.length} Genres`}</span
            >
            <ChevronDown size={14} aria-hidden="true" />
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
              <X size={14} aria-hidden="true" />
            </button>
          {/if}

          {#if genreDropdownOpen && !isMobileSheet}
            <div class="genre-dropdown" role="group" aria-label="Choose genres">
              <div class="genre-dropdown-grid">
                {#each availableGenres as g (g.name)}
                  {@const selected = isGenreSelected(g)}
                  {@const tint = getGenreTint(g.name)}
                  <button
                    type="button"
                    class="genre-opt {selected ? 'selected' : ''}"
                    style="--tint: {tint}"
                    aria-pressed={selected}
                    onclick={(e) => {
                      e.stopPropagation();
                      onGenreToggle(g);
                    }}
                  >
                    {g.name}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>

        {#if showDiscoveryStreams}
          <!-- PUBLISHER DROPDOWN -->
          <div class="filter-group" bind:this={publisherDropdownRef}>
            <button
              type="button"
              bind:this={publisherButtonRef}
              class="filter-btn {selectedProviders.length > 0 ? 'active' : ''}"
              aria-haspopup={isMobileSheet ? 'dialog' : undefined}
              aria-expanded={publisherDropdownOpen}
              onclick={(e) => {
                e.stopPropagation();
                toggleDropdown('publisher');
              }}
            >
              <Tv size={14} aria-hidden="true" />
              <span>{publisherButtonLabel}</span>
              <ChevronDown size={14} aria-hidden="true" />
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
                <X size={14} aria-hidden="true" />
              </button>
            {/if}

            {#if publisherDropdownOpen && !isMobileSheet}
              <div
                class="genre-dropdown publisher-dropdown"
                role="group"
                aria-label="Choose publishers"
              >
                <div class="genre-dropdown-grid two-col">
                  {#each STREAMING_PROVIDERS as sp (sp.id)}
                    {@const selected = selectedProviders.includes(sp.id)}
                    {@const tint = getProviderTint(sp.id)}
                    <button
                      type="button"
                      class="genre-opt {selected ? 'selected' : ''}"
                      style="--tint: {tint}"
                      aria-pressed={selected}
                      onclick={(e) => {
                        e.stopPropagation();
                        toggleProvider(sp.id);
                      }}
                    >
                      {sp.name}
                    </button>
                  {/each}
                </div>
              </div>
            {/if}
          </div>

          <!-- REGION DROPDOWN -->
          <div class="filter-group" bind:this={regionDropdownRef}>
            <button
              type="button"
              bind:this={regionButtonRef}
              class="filter-btn {originCountry !== '' ? 'active' : ''}"
              aria-haspopup={isMobileSheet ? 'dialog' : undefined}
              aria-expanded={regionDropdownOpen}
              onclick={(e) => {
                e.stopPropagation();
                toggleDropdown('region');
              }}
            >
              <Globe size={14} aria-hidden="true" />
              <span>{regionButtonLabel}</span>
              <ChevronDown size={14} aria-hidden="true" />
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
                <X size={14} aria-hidden="true" />
              </button>
            {/if}

            {#if regionDropdownOpen && !isMobileSheet}
              <div class="genre-dropdown region-dropdown" role="group" aria-label="Choose region">
                <div class="genre-dropdown-grid two-col">
                  {#each ORIGIN_COUNTRIES as country (country.code)}
                    {@const selected = originCountry === country.code}
                    <button
                      type="button"
                      class="genre-opt {country.code === '' ? 'span-full' : ''} {selected
                        ? 'selected'
                        : ''}"
                      style="--tint: var(--cui-primary)"
                      aria-pressed={selected}
                      onclick={(e) => {
                        e.stopPropagation();
                        selectCountry(country.code);
                      }}
                    >
                      {country.label}
                    </button>
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        {/if}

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
            <span class="year-sep">-</span>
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
            class="filter-btn {ratingActive ? 'active' : ''}"
            aria-expanded={ratingPanelOpen}
            onclick={(e) => {
              e.stopPropagation();
              toggleDropdown('rating');
            }}
          >
            <Star
              size={14}
              aria-hidden="true"
              color={ratingActive ? 'var(--cui-gold)' : 'currentColor'}
            />
            <span>{ratingLabel}</span>
            <ChevronDown size={14} aria-hidden="true" />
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
              <X size={14} aria-hidden="true" />
            </button>
          {/if}

          {#if ratingPanelOpen}
            <div class="rating-panel">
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
            <SlidersHorizontal size={14} aria-hidden="true" class="select-icon" />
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

        <!-- CLEAR ALL -->
        {#if hasFilter}
          <button class="clear-all-btn" onclick={onClearAll}>
            <X size={14} aria-hidden="true" />
            Clear
          </button>
        {/if}
      {/if}
    {/if}
  </div>

  <!-- SELECTED MULTI-PICK BADGES (shown when 2+ genres or 2+ publishers are selected) -->
  {#if selectedGenres.length > 1 || selectedProviderOptions.length > 1}
    <div class="genre-badges">
      {#if selectedGenres.length > 1}
        {#each selectedGenres as g (g.name)}
          {@const tint = getGenreTint(g.name)}
          <div class="picked-badge" style="--tint: {tint}">
            <span>{g.name}</span>
            <button
              type="button"
              class="badge-x"
              aria-label={`Remove ${g.name} genre`}
              onclick={() => onGenreToggle(g)}
            >
              <X size={16} aria-hidden="true" />
            </button>
          </div>
        {/each}
      {/if}
      {#if selectedProviderOptions.length > 1}
        {#each selectedProviderOptions as sp (sp.id)}
          {@const tint = getProviderTint(sp.id)}
          <div class="picked-badge" style="--tint: {tint}">
            <span>{sp.name}</span>
            <button
              type="button"
              class="badge-x"
              aria-label={`Remove ${sp.name} publisher`}
              onclick={() => toggleProvider(sp.id)}
            >
              <X size={16} aria-hidden="true" />
            </button>
          </div>
        {/each}
      {/if}
      <button
        type="button"
        class="clear-genres-btn"
        onclick={() => {
          const hadGenres = selectedGenres.length > 1;
          const hadProviders = selectedProviderOptions.length > 1;
          if (hadGenres) {
            selectedGenres = [];
            onYearChange();
          }
          if (hadProviders) {
            selectedProviders = [];
            onStreamFilterChange?.();
          }
        }}
      >
        Clear picks
      </button>
    </div>
  {/if}
</div>

<!-- MOBILE PICKER SHEET (native top-layer modal <dialog>) -->
{#if activeMobileSheet && isMobileSheet}
  <dialog
    class="genre-sheet"
    bind:this={pickerSheetRef}
    aria-modal="true"
    aria-labelledby="picker-sheet-title"
    oncancel={(e) => {
      e.preventDefault();
      closeActiveSheet();
    }}
    onclick={(e) => {
      if (e.target === e.currentTarget && pickerSheetRef) {
        const r = pickerSheetRef.getBoundingClientRect();
        if (
          e.clientX < r.left ||
          e.clientX > r.right ||
          e.clientY < r.top ||
          e.clientY > r.bottom
        ) {
          closeActiveSheet();
        }
      }
    }}
  >
    <header>
      <h2 id="picker-sheet-title">
        {activeMobileSheet === 'genre'
          ? 'Choose genres'
          : activeMobileSheet === 'publisher'
            ? 'Choose publishers'
            : 'Choose region'}
      </h2>
      <button
        type="button"
        class="genre-close"
        aria-label="Close filter dialog"
        onclick={() => closeActiveSheet()}><X size={20} aria-hidden="true" /></button
      >
    </header>
    <div class="genre-sheet-scroll">
      {#if activeMobileSheet === 'genre'}
        <div class="genre-dropdown-grid">
          {#each availableGenres as g (g.name)}
            {@const selected = isGenreSelected(g)}
            {@const tint = getGenreTint(g.name)}
            <button
              type="button"
              class="genre-opt {selected ? 'selected' : ''}"
              style="--tint: {tint}"
              aria-pressed={selected}
              onclick={() => onGenreToggle(g)}
            >
              {g.name}
            </button>
          {/each}
        </div>
      {:else if activeMobileSheet === 'publisher'}
        <div class="genre-dropdown-grid two-col">
          {#each STREAMING_PROVIDERS as sp (sp.id)}
            {@const selected = selectedProviders.includes(sp.id)}
            {@const tint = getProviderTint(sp.id)}
            <button
              type="button"
              class="genre-opt {selected ? 'selected' : ''}"
              style="--tint: {tint}"
              aria-pressed={selected}
              onclick={() => toggleProvider(sp.id)}
            >
              {sp.name}
            </button>
          {/each}
        </div>
      {:else}
        <div class="genre-dropdown-grid two-col">
          {#each ORIGIN_COUNTRIES as country (country.code)}
            {@const selected = originCountry === country.code}
            <button
              type="button"
              class="genre-opt {country.code === '' ? 'span-full' : ''} {selected
                ? 'selected'
                : ''}"
              style="--tint: var(--cui-primary)"
              aria-pressed={selected}
              onclick={() => {
                selectCountry(country.code);
                closeActiveSheet();
              }}
            >
              {country.label}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </dialog>
{/if}

<style>
  /* ── Wrapper ────────────────────────────────────────────────────────── */
  .filter-bar-wrap {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 0.6rem;
    flex-shrink: 0;
    z-index: 100;
  }

  /* ── Bar ────────────────────────────────────────────────────────────── */
  .filter-bar {
    display: flex;
    position: relative;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.45rem;
    padding: 0.65rem 1rem;
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-surface-2) 82%, transparent) 0%,
      color-mix(in srgb, var(--cui-surface-0) 92%, transparent) 100%
    );
    backdrop-filter: blur(24px) saturate(160%);
    -webkit-backdrop-filter: blur(24px) saturate(160%);
    border-bottom: 1px solid var(--cui-glass-border);
    border-top: 1px solid color-mix(in srgb, var(--cui-glass-border) 60%, transparent);
    box-shadow:
      var(--cui-shadow-glass),
      inset 0 1px 0 color-mix(in srgb, var(--cui-text-primary) 4%, transparent);
  }

  /* ── Group ──────────────────────────────────────────────────────────── */
  .filter-group {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.25rem;
    flex-shrink: 0;
  }

  /* ── Media type toggle ──────────────────────────────────────────────── */
  .media-toggle {
    position: relative;
    display: flex;
    align-items: center;
    height: 36px;
    gap: 2px;
    background: color-mix(in srgb, var(--cui-surface-0) 55%, transparent);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    padding: 3px;
    box-shadow: inset 0 2px 4px color-mix(in srgb, var(--cui-surface-0) 50%, transparent);
  }

  /* Jelly thumb (Lucian #416 motion, Flasharr colours) */
  .u416-th {
    position: absolute;
    top: 3px;
    bottom: 3px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, transparent);
    box-shadow: 0 0 10px color-mix(in srgb, var(--cui-primary) 16%, transparent);
    pointer-events: none;
  }

  .toggle-btn {
    position: relative;
    z-index: 1;
    height: 28px;
    padding: 0 0.65rem;
    border-radius: var(--cui-radius-sm, 6px);
    font-size: 0.72rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    white-space: nowrap;
    color: var(--cui-text-secondary);
    background: transparent;
    border: none;
    cursor: pointer;
    transition: color var(--cui-duration-base) var(--cui-ease-standard);
    font-family: var(--cui-font-mono);
  }
  .toggle-btn:hover:not(.active) {
    color: var(--cui-text-primary);
  }
  .toggle-btn.active {
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 45%, transparent);
  }

  @media (prefers-reduced-motion: reduce) {
    .u416-th {
      transition-duration: 0.01ms !important;
    }
  }

  /* ── Generic filter button (Genre, Rating) ──────────────────────────── */
  .filter-btn {
    display: inline-flex;
    align-items: center;
    height: 36px;
    gap: 0.3rem;
    padding: 0 0.6rem;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-secondary);
    font-size: 0.76rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-fast) var(--cui-ease-standard);
    white-space: nowrap;
    font-family: var(--cui-font-body);
  }
  @media (hover: hover) {
    .filter-btn:hover {
      background: color-mix(in srgb, var(--cui-text-primary) 8%, var(--cui-surface-hover));
      color: var(--cui-text-primary);
      border-color: color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    }
  }
  .filter-btn.active {
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--cui-primary) 15%, transparent),
      color-mix(in srgb, var(--cui-primary) 6%, transparent)
    );
    border-color: color-mix(in srgb, var(--cui-primary) 40%, transparent);
    color: var(--cui-primary);
    box-shadow: 0 0 10px color-mix(in srgb, var(--cui-primary) 14%, transparent);
  }

  /* ── Genre dropdown ─────────────────────────────────────────────────── */
  .genre-dropdown {
    position: absolute;
    top: calc(100% + 8px);
    left: 0;
    z-index: 300;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: 0.75rem;
    width: 320px;
    max-width: 90vw;
    box-shadow: var(--cui-shadow-glass);
    backdrop-filter: blur(20px);
  }

  .genre-dropdown.publisher-dropdown,
  .genre-dropdown.region-dropdown {
    width: 280px;
  }

  .genre-dropdown-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.35rem;
  }

  .genre-dropdown-grid.two-col {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .genre-opt.span-full {
    grid-column: 1 / -1;
  }

  .genre-opt {
    overflow-wrap: anywhere;
    padding: 0.38rem 0.5rem;
    border-radius: 8px;
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-align: center;
    cursor: pointer;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    letter-spacing: 0.02em;
    font-family: var(--cui-font-body);
  }
  .genre-opt:hover {
    background: color-mix(in srgb, var(--tint) 18%, var(--cui-surface-hover));
    border-color: color-mix(in srgb, var(--tint) 50%, transparent);
    color: var(--cui-text-primary);
  }
  .genre-opt.selected {
    background: color-mix(in srgb, var(--tint) 22%, var(--cui-surface-1));
    border-color: var(--tint);
    color: var(--cui-text-primary);
  }

  /* ── Year inputs ────────────────────────────────────────────────────── */
  .year-pair {
    display: flex;
    align-items: center;
    gap: 0.2rem;
  }
  .year-input {
    width: 56px;
    height: 36px;
    padding: 0 0.3rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-primary);
    font-size: 0.76rem;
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
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-1);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 15%, transparent);
  }
  .year-sep {
    color: var(--cui-text-tertiary);
    font-size: 0.9rem;
    pointer-events: none;
  }

  /* ── Rating panel ───────────────────────────────────────────────────── */
  .rating-panel {
    position: absolute;
    top: calc(100% + 8px);
    left: 0;
    z-index: 300;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: 1rem 1.25rem;
    width: 240px;
    box-shadow: var(--cui-shadow-glass);
    backdrop-filter: blur(20px);
    display: flex;
    flex-direction: column;
    gap: 1rem;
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
    color: var(--cui-text-tertiary);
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
  }
  .score-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    width: 17px;
    height: 17px;
    border-radius: 50%;
    background: var(--cui-gold);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-gold) 50%, transparent);
    cursor: pointer;
    transition:
      transform var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .score-slider::-webkit-slider-thumb:hover {
    transform: scale(1.15);
    box-shadow: 0 0 14px color-mix(in srgb, var(--cui-gold) 75%, transparent);
  }

  /* ── Sort select ────────────────────────────────────────────────────── */
  .select-wrapper {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  :global(.select-wrapper .select-icon) {
    color: var(--cui-text-tertiary);
    pointer-events: none;
    flex-shrink: 0;
  }

  .sort-select {
    height: 36px;
    max-width: 148px;
    padding: 0 1.6rem 0 0.6rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-secondary);
    font-size: 0.74rem;
    font-weight: 600;
    font-family: var(--cui-font-mono);
    cursor: pointer;
    appearance: none;
    text-overflow: ellipsis;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='12' viewBox='0 0 24 24' fill='none' stroke='white' stroke-opacity='0.45' stroke-width='2'%3E%3Cpolyline points='6 9 12 15 18 9'%3E%3C/polyline%3E%3C/svg%3E");
    background-repeat: no-repeat;
    background-position: right 0.5rem center;
  }
  .sort-select:focus {
    outline: none;
    border-color: var(--cui-glass-border-active);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 12%, transparent);
    color: var(--cui-text-primary);
  }
  .sort-select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  /* ── Search ─────────────────────────────────────────────────────────── */
  .search-group {
    flex: 1 1 130px;
    height: 36px;
    min-width: 110px;
    max-width: 240px;
    gap: 0.35rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    padding: 0 0.6rem;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .search-group:focus-within {
    background: var(--cui-surface-1);
    border-color: var(--cui-glass-border-active);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }

  .search-input {
    flex: 1;
    height: 100%;
    min-height: 24px;
    background: none;
    border: none;
    outline: none;
    color: var(--cui-text-primary);
    font-size: 0.82rem;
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
    min-width: 24px;
    min-height: 24px;
    padding: 4px;
    border-radius: 4px;
    color: var(--cui-text-tertiary);
    background: var(--cui-surface-hover);
    border: none;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .clear-x:hover {
    color: var(--cui-text-primary);
    background: color-mix(in srgb, var(--cui-text-primary) 15%, transparent);
  }

  /* ── Clear all button ───────────────────────────────────────────────── */
  .clear-all-btn {
    display: inline-flex;
    align-items: center;
    height: 36px;
    gap: 0.3rem;
    padding: 0 0.65rem;
    background: color-mix(in srgb, var(--cui-danger) 6%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 24%, transparent);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-danger);
    font-size: 0.75rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-fast) var(--cui-ease-standard);
    white-space: nowrap;
    font-family: var(--cui-font-body);
  }
  .clear-all-btn:hover {
    background: color-mix(in srgb, var(--cui-danger) 15%, transparent);
    border-color: color-mix(in srgb, var(--cui-danger) 45%, transparent);
    color: var(--cui-text-primary);
    transform: translateY(-1px);
  }

  .filter-btn:focus-visible,
  .toggle-btn:focus-visible,
  .genre-opt:focus-visible,
  .clear-x:focus-visible,
  .clear-all-btn:focus-visible,
  .badge-x:focus-visible,
  .clear-genres-btn:focus-visible,
  .genre-close:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  /* ── Genre & Publisher badges row ───────────────────────────────────── */
  .genre-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0 1.25rem 0.6rem;
  }

  .picked-badge {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.28rem 0.6rem;
    background: color-mix(in srgb, var(--tint) 15%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--tint) 40%, transparent);
    border-radius: var(--cui-radius-full);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    animation: badgeIn var(--cui-duration-base) var(--cui-ease-emphasized);
  }

  @keyframes badgeIn {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.95);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .badge-x {
    min-width: 24px;
    min-height: 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    border-radius: 50%;
    padding: 1px;
    background: transparent;
    border: none;
  }
  .badge-x:hover {
    background: color-mix(in srgb, var(--cui-text-primary) 18%, transparent);
    color: var(--cui-text-primary);
  }

  .clear-genres-btn {
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-danger);
    background: none;
    border: none;
    cursor: pointer;
    padding: 0.25rem 0.5rem;
    border-radius: 6px;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .clear-genres-btn:hover {
    color: var(--cui-text-primary);
    background: color-mix(in srgb, var(--cui-danger) 12%, transparent);
  }

  /* ── Responsive ─────────────────────────────────────────────────────── */
  /* ── Mobile genre sheet (top-layer modal <dialog>) ── */
  dialog.genre-sheet {
    padding: 0;
    color: var(--cui-text-primary);
    overscroll-behavior: contain;
  }

  dialog.genre-sheet::backdrop {
    background: color-mix(in srgb, var(--cui-surface-0) 76%, transparent);
    overflow: hidden;
    overscroll-behavior: contain;
  }

  dialog.genre-sheet[open] {
    position: fixed;
    inset: auto 0.75rem
      calc(var(--cui-mobile-bottom-nav-height, 60px) + max(0.75rem, env(safe-area-inset-bottom)))
      0.75rem;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    width: min(calc(100% - 1.5rem), 520px);
    max-height: min(76dvh, 620px);
    overflow: hidden;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    box-shadow: var(--cui-shadow-glass);
  }

  .genre-sheet header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex: 0 0 auto;
    padding: 0.65rem 0.75rem;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .genre-sheet h2 {
    margin: 0;
    font-size: 1rem;
    color: var(--cui-text-primary);
  }

  .genre-close {
    display: grid;
    place-items: center;
    min-width: var(--cui-touch-min);
    min-height: var(--cui-touch-min);
    border: 1px solid var(--cui-glass-border);
    border-radius: 8px;
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .genre-sheet-scroll {
    overflow-y: auto;
    overscroll-behavior: contain;
    touch-action: pan-y;
    padding: 0.75rem;
  }

  @media (min-width: 768px) {
    .filter-bar-wrap {
      container: filters / inline-size;
    }
    @container filters (width < 1150px) {
      .filter-group:has(.genre-dropdown, .rating-panel) {
        position: static;
      }
      .genre-dropdown,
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
      width: 100%;
      max-width: 100%;
      box-sizing: border-box;
      padding: 0.55rem 0.75rem;
      gap: 0.45rem;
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
    .toggle-btn {
      flex: 1 1 0;
      min-width: 0;
      height: auto;
      padding: 0.4rem 0.45rem;
      font-size: 0.7rem;
      text-align: center;
    }
    .search-group {
      flex: 1 1 0;
      width: auto;
      min-width: 0;
      max-width: 100%;
      box-sizing: border-box;
      height: auto;
      min-height: 44px;
      padding: 0 0.75rem;
    }
    .filter-btn {
      height: auto;
      padding: 0.4rem 0.65rem;
      font-size: 0.75rem;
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
      padding: 0.4rem 1.65rem 0.4rem 0.6rem;
    }
    .search-input,
    .sort-select {
      font-size: var(--cui-text-base);
    }
    .clear-x {
      min-width: var(--cui-touch-min);
    }
    .year-input {
      height: auto;
      width: 62px;
      font-size: var(--cui-text-base);
      padding: 0.35rem 0.4rem;
    }
    .clear-all-btn {
      height: auto;
      padding: 0.4rem 0.7rem;
      font-size: 0.75rem;
    }
    .genre-badges {
      display: none;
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
      z-index: 1200;
      touch-action: pan-y;
    }
    .genre-dropdown-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 0.4rem;
    }
    .genre-opt,
    .filter-btn,
    .toggle-btn,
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
      z-index: 1200;
      touch-action: pan-y;
    }
  }
</style>
