<script lang="ts">
  import {
    ArrowLeft,
    CircleAlert,
    CirclePlus,
    Film,
    KeyRound,
    ListPlus,
    Plus,
    RefreshCw,
    Search,
    SearchX,
    Star,
    Tv,
    X,
  } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import {
    Badge,
    Button,
    Modal,
    SegmentedControl,
    Switch,
    type SegmentedOption,
  } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { CommandTicketDto } from '$lib/api/generated/CommandTicketDto';
  import type { DiscoveryItemDto } from '$lib/api/generated/DiscoveryItemDto';
  import type { DiscoveryPageDto } from '$lib/api/generated/DiscoveryPageDto';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import type { TagDto } from '$lib/api/generated/TagDto';
  import { toasts } from '$lib/stores/toasts';
  import {
    addedMessage,
    buildAddRequest,
    defaultProfileId,
    defaultRootFolderId,
    errorMessage,
    loadLibraryOptions,
    resolveLibraryPoster,
    resolveSeriesTvdbId,
    type LibraryKind,
  } from '$lib/services/libraryCrud';
  import LibrarySettingsFields from './LibrarySettingsFields.svelte';
  import TagPicker from './TagPicker.svelte';

  /**
   * Unified Add-to-Library modal supporting both direct configuration (from
   * Discover / detail pages) and in-place search-then-configure (from Library).
   */
  interface Props {
    open: boolean;
    mode?: 'direct' | 'search';
    kind?: LibraryKind;
    tmdbId?: number | null;
    tvdbId?: number | null;
    title?: string;
    year?: number | string | null;
    posterPath?: string | null;
    existingMovieTmdbIds?: ReadonlySet<number>;
    existingSeriesTmdbIds?: ReadonlySet<number>;
    onClose: () => void;
    onAdded?: (libraryId: number | null, monitored: boolean) => void | Promise<void>;
  }

  let {
    open,
    mode = 'direct',
    kind = 'movies',
    tmdbId = null,
    tvdbId = null,
    title = '',
    year = null,
    posterPath = null,
    existingMovieTmdbIds = new Set(),
    existingSeriesTmdbIds = new Set(),
    onClose,
    onAdded,
  }: Props = $props();

  const uid = $props.id();
  const kindOptions: readonly SegmentedOption<LibraryKind>[] = [
    { value: 'movies', label: 'Movies' },
    { value: 'series', label: 'TV series' },
  ];

  // Navigation & target state
  let step = $state<'search' | 'configure'>('configure');
  let activeKind = $state<LibraryKind>('movies');
  let activeTmdbId = $state<number | null>(null);
  let activeTitle = $state('');
  let activeYear = $state<number | string | null>(null);
  let activePosterPath = $state<string | null>(null);

  // Search step state
  let query = $state('');
  let results = $state<DiscoveryItemDto[]>([]);
  let searchLoading = $state(false);
  let searchUnavailable = $state(false);
  let searchError = $state<string | null>(null);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let failedPosters = $state<Record<string, true>>({});
  let debounceTimer: ReturnType<typeof setTimeout> | undefined;
  let requestSeq = 0;

  // Configure step state — background/auto-grab safe defaults
  let monitored = $state(false);
  let searchOnAdd = $state(false);
  let seasonFolder = $state(true);
  let rootFolderId = $state<number | null>(null);
  let qualityProfileId = $state<number | null>(null);
  let tags = $state<string[]>([]);

  let rootFolders = $state<RootFolderDto[]>([]);
  let profiles = $state<QualityProfileDto[]>([]);
  let knownTags = $state<TagDto[]>([]);
  let optionsLoading = $state(false);
  let optionsError = $state<string | null>(null);

  let resolvedTvdbId = $state<number | null>(null);
  let resolving = $state(false);
  let resolveFailed = $state(false);
  let busy = $state(false);
  let formError = $state<string | null>(null);
  let posterFailed = $state(false);
  let configSeq = 0;

  const noun = $derived(activeKind === 'movies' ? 'Movie' : 'Series');
  const poster = $derived(resolveLibraryPoster(activePosterPath, 'w185'));
  const missingFolder = $derived(!optionsLoading && rootFolders.length === 0);
  const canAdd = $derived(
    !busy &&
      !optionsLoading &&
      !resolving &&
      !missingFolder &&
      (activeKind === 'movies' ? Boolean(activeTmdbId) : Boolean(resolvedTvdbId)),
  );
  const headerTitle = $derived(
    step === 'search' ? 'Add title to library' : `Add ${noun.toLowerCase()} to library`,
  );

  function resetConfigDefaults() {
    monitored = false;
    searchOnAdd = false;
    seasonFolder = true;
    tags = [];
    formError = null;
    posterFailed = false;
    resolveFailed = false;
  }

  function prepareConfigure(target: {
    kind: LibraryKind;
    tmdbId: number | null;
    tvdbId: number | null;
    title: string;
    year: number | string | null;
    posterPath: string | null;
  }) {
    const seq = ++configSeq;
    activeKind = target.kind;
    activeTmdbId = target.tmdbId;
    activeTitle = target.title;
    activeYear = target.year;
    activePosterPath = target.posterPath;
    resetConfigDefaults();
    resolvedTvdbId = target.tvdbId && target.tvdbId > 0 ? target.tvdbId : null;
    optionsLoading = true;
    optionsError = null;
    step = 'configure';

    void loadLibraryOptions(target.kind).then((opts) => {
      if (seq !== configSeq) return;
      rootFolders = opts.rootFolders;
      profiles = opts.profiles;
      knownTags = opts.tags;
      optionsError = opts.error;
      rootFolderId = defaultRootFolderId(opts.rootFolders);
      qualityProfileId = defaultProfileId(opts.profiles);
      optionsLoading = false;
    });

    if (target.kind === 'series' && !resolvedTvdbId && target.tmdbId) {
      resolving = true;
      void resolveSeriesTvdbId(target.tmdbId).then((id) => {
        if (seq !== configSeq) return;
        resolvedTvdbId = id;
        resolveFailed = id === null;
        resolving = false;
      });
    } else {
      resolving = false;
    }
  }

  $effect(() => {
    if (!open) {
      if (debounceTimer) clearTimeout(debounceTimer);
      configSeq += 1;
      requestSeq += 1;
      return;
    }

    const currentMode = mode;
    const currentKind = kind;
    const currentTmdb = tmdbId;
    const currentTvdb = tvdbId;
    const currentTitle = title;
    const currentYear = year;
    const currentPoster = posterPath;

    if (currentMode === 'search') {
      activeKind = currentKind;
      step = 'search';
      query = '';
      results = [];
      failedPosters = {};
      searchError = null;
      searchUnavailable = false;
      resetConfigDefaults();
      queueMicrotask(() => searchInputEl?.focus());
      void runLookup('', currentKind);
    } else {
      prepareConfigure({
        kind: currentKind,
        tmdbId: currentTmdb,
        tvdbId: currentTvdb,
        title: currentTitle,
        year: currentYear,
        posterPath: currentPoster,
      });
    }
  });

  function isAlreadyAdded(item: DiscoveryItemDto): boolean {
    if (item.library) return true;
    const id = item.tmdb_id;
    if (!id) return false;
    return activeKind === 'movies' ? existingMovieTmdbIds.has(id) : existingSeriesTmdbIds.has(id);
  }

  async function runLookup(rawQuery: string, targetKind: LibraryKind) {
    const seq = ++requestSeq;
    const trimmed = rawQuery.trim();
    const apiKind = targetKind === 'movies' ? 'movie' : 'series';
    searchLoading = true;
    searchError = null;
    searchUnavailable = false;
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
        searchUnavailable = true;
      } else {
        searchError = err instanceof Error ? err.message : 'Search failed. Try again.';
      }
      results = [];
    } finally {
      if (seq === requestSeq) searchLoading = false;
    }
  }

  function switchKind(next: LibraryKind) {
    if (activeKind === next) return;
    activeKind = next;
    if (debounceTimer) clearTimeout(debounceTimer);
    void runLookup(query, next);
  }

  function handleQueryInput() {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      void runLookup(query, activeKind);
    }, 300);
  }

  function pickResult(item: DiscoveryItemDto) {
    if (!item.tmdb_id) return;
    prepareConfigure({
      kind: activeKind,
      tmdbId: item.tmdb_id,
      tvdbId: null,
      title: item.title,
      year: item.release_date ? item.release_date.slice(0, 4) : null,
      posterPath: item.poster_path ?? null,
    });
  }

  function backToSearch() {
    configSeq += 1;
    step = 'search';
    formError = null;
    queueMicrotask(() => searchInputEl?.focus());
  }

  async function handleAdd() {
    if (!canAdd) return;
    formError = null;
    let body;
    try {
      body = buildAddRequest({
        kind: activeKind,
        tmdbId: activeTmdbId,
        tvdbId: resolvedTvdbId,
        rootFolderId,
        qualityProfileId,
        monitored,
        tags,
        seasonFolder,
        searchOnAdd,
      });
    } catch (err) {
      formError = errorMessage(err, 'This title cannot be added.');
      return;
    }

    busy = true;
    try {
      const ticket = await api.post<CommandTicketDto>(`/api/library/${activeKind}`, body);
      toasts.success(
        addedMessage(
          activeTitle,
          activeKind,
          body.monitored !== false,
          body.search_on_add === true,
        ),
      );
      const parsedId = Number(ticket?.id);
      const libraryId = Number.isFinite(parsedId) && parsedId > 0 ? parsedId : null;
      await onAdded?.(libraryId, monitored);
      onClose();
    } catch (err) {
      if (err instanceof ApiError && err.code === 'conflict') {
        toasts.info(`“${activeTitle}” is already in your library.`);
        await onAdded?.(null, monitored);
        onClose();
      } else {
        formError = errorMessage(err, 'Could not add this title. Try again in a moment.');
      }
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  {open}
  {onClose}
  size={step === 'search' ? 'lg' : 'md'}
  ariaLabel={step === 'search' ? 'Search and add title to library' : headerTitle}
>
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon" aria-hidden="true">
        {#if step === 'search'}
          <CirclePlus size={20} aria-hidden="true" />
        {:else}
          <ListPlus size={20} aria-hidden="true" />
        {/if}
      </span>
      <div class="header-copy">
        <h2 class="modal-title">{headerTitle}</h2>
        {#if step === 'configure' && activeTitle}
          <p class="modal-subtitle">{activeTitle}</p>
        {/if}
      </div>
    </div>
    <button type="button" class="cui-icon-button close-btn" aria-label="Close" onclick={onClose}>
      <X size={16} aria-hidden="true" />
    </button>
  {/snippet}

  {#if step === 'search'}
    <div class="qa-body">
      <div class="qa-controls">
        <SegmentedControl
          options={kindOptions}
          value={activeKind}
          onChange={switchKind}
          size="sm"
          ariaLabel="Media type"
        />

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
                void runLookup(query, activeKind);
              }
            }}
            placeholder={activeKind === 'movies'
              ? 'Search movies by title, e.g. Dune…'
              : 'Search TV series by title, e.g. Severance…'}
            autocomplete="off"
          />
        </div>
      </div>

      {#if searchUnavailable}
        <div class="qa-empty">
          <KeyRound size={16} aria-hidden="true" />
          <p>
            Title search needs a TMDB or TheTVDB API key. Add your metadata key in
            <a href={resolve('/settings')} onclick={onClose}>Settings → General</a>, or import
            existing files from disk instead.
          </p>
        </div>
      {:else if searchError}
        <div class="qa-empty">
          <CircleAlert size={16} aria-hidden="true" />
          <p>{searchError}</p>
          <Button variant="ghost" size="md" onclick={() => runLookup(query, activeKind)}>
            <RefreshCw size={16} aria-hidden="true" /> Try again
          </Button>
        </div>
      {:else if searchLoading && results.length === 0}
        <p class="qa-caption" aria-live="polite">Searching catalog…</p>
      {:else if results.length === 0}
        <div class="qa-empty">
          <SearchX size={16} aria-hidden="true" />
          <p>
            No matching {activeKind === 'movies' ? 'movies' : 'series'} found. Try another title.
          </p>
        </div>
      {:else}
        <p class="qa-caption">
          {query.trim()
            ? `Matches for “${query.trim()}”`
            : `Popular ${activeKind === 'movies' ? 'movies' : 'TV series'}`}
        </p>
        <ul class="qa-list">
          {#each results as item (`${item.media_type}:${item.tmdb_id}`)}
            {@const inLib = isAlreadyAdded(item)}
            {@const posterKey = `${item.media_type}:${item.tmdb_id}`}
            {@const itemPoster = resolveLibraryPoster(item.poster_path, 'w185')}
            {@const itemYear = item.release_date ? item.release_date.slice(0, 4) : null}
            <li class="qa-row">
              {#if itemPoster && !failedPosters[posterKey]}
                <img
                  class="qa-poster"
                  src={itemPoster}
                  alt=""
                  loading="lazy"
                  onerror={() => {
                    failedPosters = { ...failedPosters, [posterKey]: true };
                  }}
                />
              {:else}
                <span class="qa-poster qa-fallback" aria-hidden="true">
                  {#if activeKind === 'movies'}<Film size={20} />{:else}<Tv size={20} />{/if}
                </span>
              {/if}
              <div class="qa-info">
                <div class="qa-title-line">
                  <span class="qa-title">{item.title}</span>
                  {#if itemYear}
                    <span class="qa-year">{itemYear}</span>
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
                  <Badge tone="success" size="xs">In library</Badge>
                {:else}
                  <Button
                    variant="primary"
                    size="md"
                    onclick={() => pickResult(item)}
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
  {:else}
    <div class="add-body">
      <div class="title-card">
        {#if poster && !posterFailed}
          <img
            class="tc-poster"
            src={poster}
            alt=""
            loading="lazy"
            onerror={() => {
              posterFailed = true;
            }}
          />
        {:else}
          <span class="tc-poster tc-fallback" aria-hidden="true">
            {#if activeKind === 'movies'}<Film size={20} />{:else}<Tv size={20} />{/if}
          </span>
        {/if}
        <div class="tc-text">
          <p class="tc-title">{activeTitle || `Untitled ${noun.toLowerCase()}`}</p>
          <p class="tc-meta">
            {noun}{activeYear ? ` · ${String(activeYear).slice(0, 4)}` : ''}
            {#if activeKind === 'series' && resolving}
              · Looking up TVDB id…
            {:else if activeKind === 'series' && resolvedTvdbId}
              · TVDB {resolvedTvdbId}
            {/if}
          </p>
        </div>
      </div>

      {#if resolveFailed}
        <div class="callout danger" role="alert">
          <CircleAlert size={16} aria-hidden="true" />
          <span>
            No TVDB id was found for this series, and series are added by TVDB id. Check the TheTVDB
            key in Settings, then try again.
          </span>
        </div>
      {/if}
      {#if optionsError}
        <div class="callout danger" role="alert">
          <CircleAlert size={16} aria-hidden="true" />
          <span>{optionsError}</span>
        </div>
      {/if}

      <LibrarySettingsFields
        bind:rootFolderId
        bind:qualityProfileId
        {rootFolders}
        {profiles}
        loading={optionsLoading}
        disabled={busy}
      />

      <div class="toggles">
        <Switch
          bind:checked={monitored}
          label="Monitor this title"
          description={monitored
            ? 'Tracks missing releases and upgrades. Automatic downloads require Auto-Grab.'
            : 'Adds the title without monitoring it for new releases.'}
          disabled={busy}
        />
        {#if activeKind === 'series'}
          <Switch
            bind:checked={seasonFolder}
            label="Season folders"
            description="Puts each season in its own folder, like Season 01."
            disabled={busy}
          />
        {/if}
        <Switch
          bind:checked={searchOnAdd}
          label="Search for missing files now"
          description={activeKind === 'movies'
            ? 'Starts looking for a release as soon as the movie is added.'
            : 'Starts looking for missing episodes as soon as the series is added.'}
          disabled={busy}
        />
      </div>

      <TagPicker bind:tags suggestions={knownTags.map((t) => t.label)} disabled={busy} />

      {#if formError}
        <p class="form-error" role="alert">{formError}</p>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    <div class="modal-actions">
      {#if step === 'search'}
        <Button variant="ghost" size="md" onclick={onClose}>Close</Button>
      {:else}
        {#if mode === 'search'}
          <Button variant="ghost" size="md" onclick={backToSearch} disabled={busy} class="back-btn">
            <ArrowLeft size={16} aria-hidden="true" /> Back to search
          </Button>
        {/if}
        <Button variant="ghost" size="md" onclick={onClose} disabled={busy}>Cancel</Button>
        <Button variant="primary" size="md" onclick={handleAdd} disabled={!canAdd} loading={busy}>
          <ListPlus size={16} aria-hidden="true" /> Add {noun}
        </Button>
      {/if}
    </div>
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .modal-icon {
    display: inline-flex;
    flex: none;
    color: var(--cui-primary);
  }
  .header-copy {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }
  .modal-subtitle {
    overflow-wrap: anywhere;
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }
  .modal-actions :global(.back-btn) {
    margin-right: auto;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .qa-body {
    display: grid;
    gap: var(--cui-space-md);
  }
  .qa-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }
  .qa-search {
    display: flex;
    align-items: center;
    flex: 1 1 220px;
    gap: var(--cui-space-xs);
    padding: 0 var(--cui-space-sm);
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-md);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
  }
  .qa-search:focus-within {
    border-color: var(--cui-primary);
  }
  .qa-search:has(input:focus-visible) {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }
  .qa-search input {
    min-width: 0;
    width: 100%;
    min-height: var(--cui-control-height);
    background: transparent;
    border: 0;
    outline: none;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
  }
  .qa-search input::placeholder {
    color: var(--cui-text-tertiary);
  }
  .qa-caption {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .qa-list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .qa-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding-block: var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-line);
  }
  .qa-poster {
    width: 42px;
    height: 63px;
    object-fit: cover;
    flex: none;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }
  .qa-fallback {
    display: grid;
    place-items: center;
    color: var(--cui-text-tertiary);
  }
  .qa-info {
    flex: 1;
    min-width: 0;
  }
  .qa-title-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }
  .qa-title {
    overflow-wrap: anywhere;
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .qa-year,
  .qa-rating {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
  }
  .qa-rating {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    color: var(--cui-warning);
  }
  .qa-overview {
    margin: var(--cui-space-xxs) 0 0;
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
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xl) 0;
    text-align: center;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }
  .qa-empty :global(svg) {
    color: var(--cui-primary);
  }
  .qa-empty p {
    margin: 0;
    max-width: 48ch;
  }
  .qa-empty a {
    color: var(--cui-primary);
  }

  .add-body {
    display: grid;
    gap: var(--cui-space-lg);
  }
  .title-card {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding-bottom: var(--cui-space-md);
    border-bottom: 1px solid var(--cui-line);
  }
  .tc-poster {
    width: 48px;
    aspect-ratio: 2 / 3;
    object-fit: cover;
    flex: none;
    background: var(--cui-surface-2);
    border-radius: var(--cui-radius-sm);
  }
  .tc-fallback {
    display: grid;
    place-items: center;
    color: var(--cui-text-tertiary);
  }
  .tc-text {
    min-width: 0;
  }
  .tc-title {
    margin: 0;
    font-size: var(--cui-text-base);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .tc-meta {
    margin: var(--cui-space-xxs) 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .toggles {
    display: grid;
  }
  .callout {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm);
    border: 1px solid var(--cui-tone-danger-border);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-tone-danger-bg);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }
  .callout :global(svg) {
    flex: none;
    color: var(--cui-danger);
  }
  .form-error {
    margin: 0;
    color: var(--cui-danger);
    font-size: var(--cui-text-sm);
  }

  @media (pointer: coarse) {
    .qa-search input {
      min-height: var(--cui-touch-min);
      font-size: var(--cui-text-base);
    }
  }
</style>
