<!-- Lucian UX/UI Prompt #416 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#416 -->
<!-- Lucian UX/UI Prompt #092 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#092 -->
<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { resolve } from '$app/paths';
  import { page } from '$app/stores';
  import { Button } from '@media-set/core-ui';
  import { Search, X, SlidersHorizontal, History, Compass } from 'lucide-svelte';
  import { fetchSearchVerdicts } from '$lib/api/p0';
  import type { MediaRefDto } from '$lib/api/generated/MediaRefDto';
  import type { ReleaseVerdictDto } from '$lib/api/generated/ReleaseVerdictDto';
  import type { TargetDto } from '$lib/api/generated/TargetDto';
  import SearchResultRow from '$lib/components/search/SearchResultRow.svelte';
  import SearchSourceStatus from '$lib/components/search/SearchSourceStatus.svelte';
  import OrbitSearchSpinner from '$lib/components/smart-search/OrbitSearchSpinner.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { pluginsStore } from '$lib/stores/plugins.svelte';
  import { canChoosePath } from '$lib/stores/search.paths';
  import { SearchStore } from '$lib/stores/search.svelte';

  type SearchTargetKind = 'movie' | 'season' | 'episode';

  interface RecentSearchItem {
    title: string;
    kind: SearchTargetKind;
    year?: number;
    season?: number;
    episode?: number;
  }

  const RECENT_STORAGE_KEY = 'flasharr.recentSearches.v1';
  const TARGET_MODES: readonly SearchTargetKind[] = ['movie', 'season', 'episode'];

  const search = new SearchStore();

  let title = $state('');
  let kind = $state<SearchTargetKind>('movie');
  let year = $state<number | undefined>();
  let season = $state(1);
  let episode = $state(1);

  let activeRequest = $state<{ media: MediaRefDto; target: TargetDto } | null>(null);
  let sourceFilter = $state('');
  let textFilter = $state('');
  let sort = $state<'Best' | 'Cache' | 'Seeders' | 'SizeDesc' | 'SizeAsc'>('Best');
  let recentSearches = $state<RecentSearchItem[]>([]);
  let verdictsById = $state<Record<string, ReleaseVerdictDto>>({});
  let lastVerdictKey = '';

  let titleInputEl = $state<HTMLInputElement | null>(null);

  // Lucian #416 jelly thumb for Movie | Season | Episode toggle
  let toggleWrap = $state<HTMLElement | undefined>();
  let toggleBtns: HTMLButtonElement[] = [];
  let thumbL = $state(4);
  let thumbR = $state(4);
  let thumbDuration = $state('0s, 0s');
  let lastKindIdx = -1;

  async function placeThumb() {
    await tick();
    const wrap = toggleWrap;
    const idx = TARGET_MODES.indexOf(kind);
    const btn = toggleBtns[idx];
    if (!wrap || !btn) return;
    const first = lastKindIdx < 0;
    const forward = idx >= lastKindIdx;
    lastKindIdx = idx;
    thumbDuration = first ? '0s, 0s' : forward ? '0.52s, 0.32s' : '0.32s, 0.52s';
    thumbL = btn.offsetLeft;
    thumbR = Math.max(4, wrap.clientWidth - btn.offsetLeft - btn.offsetWidth);
  }

  $effect(() => {
    void kind;
    void placeThumb();
  });

  function loadRecents() {
    try {
      const raw = localStorage.getItem(RECENT_STORAGE_KEY);
      if (!raw) return;
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        recentSearches = parsed.slice(0, 6);
      }
    } catch {
      // Ignore storage errors
    }
  }

  function saveRecent(item: RecentSearchItem) {
    const keyOf = (x: RecentSearchItem) =>
      `${x.kind}:${x.title.toLowerCase()}:${x.year ?? ''}:${x.season ?? ''}:${x.episode ?? ''}`;
    const next = [item, ...recentSearches.filter((r) => keyOf(r) !== keyOf(item))].slice(0, 6);
    recentSearches = next;
    try {
      localStorage.setItem(RECENT_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // Ignore storage errors
    }
  }

  function removeRecent(index: number) {
    recentSearches = recentSearches.filter((_, i) => i !== index);
    try {
      localStorage.setItem(RECENT_STORAGE_KEY, JSON.stringify(recentSearches));
    } catch {
      // Ignore storage errors
    }
  }

  const sourceLabelMap = $derived.by((): Record<string, string> => {
    const map: Record<string, string> = { 'fshare-catalog': 'Fshare' };
    for (const inst of pluginsStore.instances) {
      if (inst.name?.trim()) map[inst.id] = inst.name.trim();
    }
    return map;
  });

  const configuredIndexers = $derived.by(() => {
    const names = ['Fshare Catalog'];
    const nonSearchSlugs = new Set([
      'tmdb',
      'tvdb',
      'jellyfin',
      'emby',
      'opensubtitles',
      'subdl',
      'podnapisi',
      'discord',
      'telegram',
      'ntfy',
      'webhook',
      'fshare',
      'torbox',
      'http_host',
    ]);
    for (const inst of pluginsStore.instances) {
      if (inst.enabled && !nonSearchSlugs.has(inst.plugin) && inst.name?.trim()) {
        if (!names.includes(inst.name.trim())) names.push(inst.name.trim());
      }
    }
    return names;
  });

  const labeledState = $derived({
    ...search.state,
    sources: search.state.sources.map((s) => ({
      ...s,
      label:
        sourceLabelMap[s.source] ??
        (s.label.toLowerCase().startsWith('fshare') ? 'Fshare' : s.label),
    })),
  });

  const isSearching = $derived(
    Boolean(activeRequest) && (search.starting || search.state.lifecycle === 'running'),
  );

  const availableSources = $derived([
    ...new Set([
      ...labeledState.sources.map((s) => s.source),
      ...search.state.rows.flatMap((r) => r.sources),
    ]),
  ]);

  const cachedCount = $derived(search.state.rows.filter((r) => r.cache.kind === 'cached').length);

  const filteredRows = $derived.by(() => {
    const needle = textFilter.trim().toLowerCase();
    const list = search.state.rows.filter((r) => {
      if (sourceFilter === '__cached__' && r.cache.kind !== 'cached') return false;
      if (sourceFilter && sourceFilter !== '__cached__' && !r.sources.includes(sourceFilter)) {
        return false;
      }
      if (needle && !r.name.toLowerCase().includes(needle)) return false;
      return true;
    });

    if (sort === 'SizeDesc') {
      return list.toSorted((a, b) => (b.size_bytes ?? -1) - (a.size_bytes ?? -1));
    }
    if (sort === 'SizeAsc') {
      return list.toSorted(
        (a, b) =>
          (a.size_bytes ?? Number.MAX_SAFE_INTEGER) - (b.size_bytes ?? Number.MAX_SAFE_INTEGER),
      );
    }
    if (sort === 'Seeders') {
      return list.toSorted((a, b) => (b.seeders ?? -1) - (a.seeders ?? -1));
    }
    if (sort === 'Cache') {
      return list.toSorted(
        (a, b) => Number(b.cache.kind === 'cached') - Number(a.cache.kind === 'cached'),
      );
    }
    return list;
  });

  const coveredEpisodes = $derived.by(() => {
    if (!activeRequest || activeRequest.target.kind !== 'season') return [];
    const targetSeason = activeRequest.target.season;
    return [
      ...new Set(
        filteredRows.flatMap((r) =>
          r.coverage.kind === 'episodes' && r.coverage.season === targetSeason
            ? r.coverage.episodes
            : [],
        ),
      ),
    ].sort((a, b) => a - b);
  });

  const hasSeasonPack = $derived.by(() => {
    if (!activeRequest || activeRequest.target.kind !== 'season') return false;
    const s = activeRequest.target.season;
    return filteredRows.some(
      (r) =>
        (r.coverage.kind === 'season_pack' && r.coverage.season === s) ||
        (r.coverage.kind === 'multi_season' && r.coverage.seasons.includes(s)),
    );
  });

  // Enrich rows with P0.3 quality-profile & TRaSH scoring verdicts
  $effect(() => {
    const sessionId = search.session?.id;
    const count = search.state.rows.length;
    const lifecycle = search.state.lifecycle;
    const lib = activeRequest?.media.type === 'series' ? 'sonarr' : 'radarr';
    if (!sessionId || count === 0) return;
    const key = `${sessionId}:${count}:${lifecycle}:${lib}`;
    if (key === lastVerdictKey) return;
    lastVerdictKey = key;
    fetchSearchVerdicts(sessionId, { library: lib })
      .then((entries) => {
        if (search.session?.id !== sessionId) return;
        const map: Record<string, ReleaseVerdictDto> = {};
        for (const entry of entries) map[entry.row_id] = entry.verdict;
        verdictsById = map;
      })
      .catch(() => {});
  });

  async function runSearch() {
    const cleanTitle = title.trim();
    if (!cleanTitle) return;

    sourceFilter = '';
    textFilter = '';
    verdictsById = {};
    lastVerdictKey = '';

    const media: MediaRefDto = {
      type: kind === 'movie' ? 'movie' : 'series',
      title: cleanTitle,
      year: kind === 'movie' && year && Number.isFinite(year) ? year : null,
      tmdb: null,
      tvdb: null,
      imdb: null,
    };
    const target: TargetDto =
      kind === 'movie'
        ? { kind: 'movie' }
        : kind === 'episode'
          ? { kind: 'episode', season, episode }
          : { kind: 'season', season };

    activeRequest = { media, target };
    saveRecent({
      title: cleanTitle,
      kind,
      year: kind === 'movie' ? year : undefined,
      season: kind !== 'movie' ? season : undefined,
      episode: kind === 'episode' ? episode : undefined,
    });

    await search.start(media, target);
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void runSearch();
  }

  function stopSearch() {
    void search.close();
    activeRequest = null;
  }

  function applyPreset(item: RecentSearchItem) {
    title = item.title;
    kind = item.kind;
    year = item.year;
    if (item.season !== undefined) season = item.season;
    if (item.episode !== undefined) episode = item.episode;
    void runSearch();
  }

  function formatRecentLabel(item: RecentSearchItem): string {
    if (item.kind === 'movie') {
      return item.year ? `${item.title} (${item.year})` : item.title;
    }
    if (item.kind === 'episode') {
      return `${item.title} · S${String(item.season ?? 1).padStart(2, '0')}E${String(item.episode ?? 1).padStart(2, '0')}`;
    }
    return `${item.title} · Season ${item.season ?? 1}`;
  }

  onMount(() => {
    pageHeader.set({ kind: 'title', icon: 'manage_search', title: 'Direct Search' });
    loadRecents();
    if (!pluginsStore.loaded) void pluginsStore.load().catch(() => {});

    const urlQuery = $page.url.searchParams.get('q')?.trim();
    if (urlQuery) {
      title = urlQuery;
      void runSearch();
    } else {
      requestAnimationFrame(() => titleInputEl?.focus());
    }

    return () => {
      void search.close();
    };
  });
</script>

<svelte:head><title>Search · Flasharr</title></svelte:head>

<div class="search-workspace">
  <!-- ── Top Search Command Bar ────────────────────────────────────────── -->
  <section class="command-bar" aria-labelledby="search-workspace-heading">
    <div class="command-top">
      <div class="heading-copy">
        <h1 id="search-workspace-heading">Smart Release Search</h1>
        <p>
          Fan out live across Fshare VIP catalog, TorBox cached debrid, and enabled torrent indexers
          in one stream.
        </p>
      </div>

      <!-- Target Mode Segmented Toggle (#416) -->
      <div class="target-toggle" role="tablist" aria-label="Release target" bind:this={toggleWrap}>
        <span
          class="u416-th"
          aria-hidden="true"
          style:left={`${thumbL}px`}
          style:right={`${thumbR}px`}
          style:transition-duration={thumbDuration}
        ></span>
        {#each TARGET_MODES as mode, i (mode)}
          <button
            type="button"
            role="tab"
            bind:this={toggleBtns[i]}
            class="target-btn"
            class:active={kind === mode}
            aria-selected={kind === mode}
            tabindex={kind === mode ? 0 : -1}
            onclick={() => (kind = mode)}
            onkeydown={(e) => {
              const keys = ['ArrowLeft', 'ArrowRight', 'Home', 'End'];
              if (!keys.includes(e.key)) return;
              e.preventDefault();
              const len = TARGET_MODES.length;
              const next =
                e.key === 'Home'
                  ? 0
                  : e.key === 'End'
                    ? len - 1
                    : e.key === 'ArrowRight'
                      ? (i + 1) % len
                      : (i - 1 + len) % len;
              kind = TARGET_MODES[next];
              tick().then(() => toggleBtns[next]?.focus());
            }}
          >
            {mode === 'movie' ? 'Movie' : mode === 'season' ? 'TV Season' : 'Single Episode'}
          </button>
        {/each}
      </div>
    </div>

    <form class="omnibar" onsubmit={submit}>
      <div class="query-field">
        <Search size={17} class="query-icon" />
        <input
          bind:this={titleInputEl}
          id="direct-search-title"
          type="text"
          required
          maxlength="300"
          aria-label="Title or release query"
          bind:value={title}
          placeholder={kind === 'movie'
            ? 'Movie title (e.g. Stand by Me Doraemon, Inception, Dune Part Two)…'
            : 'Series or anime title (e.g. Severance, Frieren, Shogun)…'}
        />
        {#if title}
          <button
            type="button"
            class="clear-query"
            aria-label="Clear search query"
            onclick={() => {
              title = '';
              titleInputEl?.focus();
            }}
          >
            <X size={14} />
          </button>
        {/if}
      </div>

      {#if kind === 'movie'}
        <label class="inline-param">
          <span>YEAR</span>
          <input
            type="number"
            min="1880"
            max="2100"
            aria-label="Release year (optional)"
            bind:value={year}
            placeholder="Any"
          />
        </label>
      {:else}
        <label class="inline-param">
          <span>SEASON</span>
          <input
            type="number"
            required
            min="0"
            max="999"
            aria-label="Season number"
            bind:value={season}
          />
        </label>
        {#if kind === 'episode'}
          <label class="inline-param">
            <span>EPISODE</span>
            <input
              type="number"
              required
              min="1"
              max="9999"
              aria-label="Episode number"
              bind:value={episode}
            />
          </label>
        {/if}
      {/if}

      <div class="omnibar-actions">
        <Button
          type="submit"
          variant="primary"
          icon="travel_explore"
          loading={search.starting}
          disabled={!title.trim()}
        >
          Search
        </Button>
        {#if isSearching}
          <Button variant="ghost" onclick={stopSearch}>Cancel</Button>
        {/if}
      </div>
    </form>

    {#if recentSearches.length > 0 && !isSearching}
      <div class="recent-row" aria-label="Recent searches">
        <span class="recent-label"><History size={12} /> RECENT</span>
        <div class="recent-chips">
          {#each recentSearches as item, index (`${item.kind}:${item.title}:${item.year ?? ''}:${item.season ?? ''}:${item.episode ?? ''}`)}
            <div class="recent-pill">
              <button type="button" class="recent-apply" onclick={() => applyPreset(item)}>
                {formatRecentLabel(item)}
              </button>
              <button
                type="button"
                class="recent-del"
                aria-label={`Remove ${item.title} from recent searches`}
                onclick={() => removeRecent(index)}
              >
                <X size={11} />
              </button>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </section>

  <!-- ── Inline Live Results Canvas (No Modal) ─────────────────────────── -->
  <section class="results-canvas" aria-label="Release search results">
    {#if search.error}
      <div class="error-banner" role="alert">
        <span>{search.error}</span>
        <Button size="sm" variant="secondary" onclick={() => void runSearch()}>Retry</Button>
      </div>
    {/if}

    {#if !activeRequest}
      <!-- Idle Onboarding & Active Indexer Readiness Canvas -->
      <div class="idle-state">
        <div class="idle-head">
          <Compass size={26} class="idle-icon" />
          <div>
            <h2>Ready to scan {configuredIndexers.length} active release sources</h2>
            <p>
              Enter any title above to stream deduplicated releases with quality profile scoring,
              Vietnamese audio/subtitle detection, and instant TorBox cache checks.
            </p>
          </div>
        </div>

        <div class="ready-sources-box">
          <div class="ready-sources-head">
            <span>ACTIVE INDEXERS</span>
            <a href={`${resolve('/settings')}?tab=sources`}>Manage Sources →</a>
          </div>
          <div class="ready-chips">
            {#each configuredIndexers as name (name)}
              <span class="ready-chip">
                <span class="ready-dot" aria-hidden="true"></span>
                {name}
              </span>
            {/each}
          </div>
        </div>
      </div>
    {:else if isSearching && search.state.rows.length === 0}
      <div class="orbit-stage">
        <OrbitSearchSpinner sources={labeledState.sources} done={false} onCancel={stopSearch} />
      </div>
    {:else}
      <SearchSourceStatus state={labeledState} />

      {#if search.state.rows.length > 0}
        <div class="results-toolbar">
          <div class="source-filters" role="group" aria-label="Filter results by source">
            <button
              type="button"
              class="source-tab"
              class:active={!sourceFilter}
              aria-pressed={!sourceFilter}
              onclick={() => (sourceFilter = '')}
            >
              All <b>{search.state.rows.length}</b>
            </button>
            {#if cachedCount > 0}
              <button
                type="button"
                class="source-tab cached-tab"
                class:active={sourceFilter === '__cached__'}
                aria-pressed={sourceFilter === '__cached__'}
                onclick={() => (sourceFilter = sourceFilter === '__cached__' ? '' : '__cached__')}
              >
                TorBox Cached <b>{cachedCount}</b>
              </button>
            {/if}
            {#each availableSources as srcId (srcId)}
              {@const count = search.state.rows.filter((r) => r.sources.includes(srcId)).length}
              {#if count > 0}
                <button
                  type="button"
                  class="source-tab"
                  class:active={sourceFilter === srcId}
                  aria-pressed={sourceFilter === srcId}
                  onclick={() => (sourceFilter = sourceFilter === srcId ? '' : srcId)}
                >
                  {labeledState.sources.find((s) => s.source === srcId)?.label ??
                    sourceLabelMap[srcId] ??
                    srcId}
                  <b>{count}</b>
                </button>
              {/if}
            {/each}
          </div>

          <div class="toolbar-right">
            <div class="quick-filter">
              <Search size={13} />
              <input
                type="text"
                aria-label="Filter release names"
                bind:value={textFilter}
                placeholder="Filter 2160p, ViE, Remux…"
              />
              {#if textFilter}
                <button
                  type="button"
                  aria-label="Clear release filter"
                  onclick={() => (textFilter = '')}
                >
                  <X size={12} />
                </button>
              {/if}
            </div>

            <label class="sort-box">
              <SlidersHorizontal size={13} />
              <select aria-label="Sort releases" bind:value={sort}>
                <option value="Best">Sort: Best Match</option>
                <option value="Cache">Sort: Cached First</option>
                <option value="Seeders">Sort: Most Seeders</option>
                <option value="SizeDesc">Sort: Size ↓</option>
                <option value="SizeAsc">Sort: Size ↑</option>
              </select>
            </label>
          </div>
        </div>
      {/if}

      <div class="results-list" role="region" aria-label="Release list" aria-busy={isSearching}>
        {#each filteredRows as row (row.id)}
          <SearchResultRow
            {row}
            target={activeRequest.target}
            sourceLabels={sourceLabelMap}
            verdict={verdictsById[row.id] ?? row.verdict ?? null}
            choosePath={canChoosePath(row, pluginsStore.instances)}
            grabbed={search.grabbed[row.candidates[0]]}
            busy={search.busy.has(row.candidates[0])}
            onGrab={(candidate, path) => search.grab(candidate, path)}
          />
        {:else}
          <div class="u092-empty" role="status">
            <div class="u092-art" aria-hidden="true">
              <svg viewBox="0 0 150 92">
                <path class="u092-shelf" d="M8 30h134M8 56h134M8 82h134" />
                <g class="u092-lens">
                  <circle cx="34" cy="38" r="20" />
                  <path class="gl" d="M24 30a12 12 0 0 1 8-5" />
                  <path d="M48 52l14 14" />
                </g>
              </svg>
            </div>
            <h3>
              {search.state.rows.length > 0
                ? 'No releases match your active filter'
                : `No releases found for "${activeRequest.media.title}"`}
            </h3>
            <p class="empty-sub">
              {#if search.state.rows.length > 0}
                {search.state.rows.length} releases were found across other sources or quality tiers.
              {:else}
                Try removing the year constraint, checking an alternate title, or enabling built-in
                public trackers in Settings.
              {/if}
            </p>
            {#if (sourceFilter || textFilter) && search.state.rows.length > 0}
              <Button
                size="sm"
                variant="secondary"
                onclick={() => {
                  sourceFilter = '';
                  textFilter = '';
                }}
              >
                Show all {search.state.rows.length} releases
              </Button>
            {/if}
          </div>
        {/each}
      </div>

      {#if activeRequest.target.kind === 'season' && (coveredEpisodes.length > 0 || hasSeasonPack)}
        <footer class="season-coverage" aria-label="Season episode coverage">
          <div class="coverage-head">
            <strong>Season {activeRequest.target.season} Coverage</strong>
            <span>
              {hasSeasonPack ? 'Full Season Pack available' : 'Individual episodes'}
            </span>
          </div>
          {#if coveredEpisodes.length > 0}
            <div class="coverage-chips">
              {#each coveredEpisodes as ep (ep)}
                <span>E{String(ep).padStart(2, '0')}</span>
              {/each}
            </div>
          {/if}
        </footer>
      {/if}
    {/if}
  </section>
</div>

<style>
  .search-workspace {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-md) var(--cui-screen-margin) var(--cui-space-xxl);
    max-width: 1320px;
    width: 100%;
    margin: 0 auto;
    min-height: 100%;
    min-width: 0;
  }

  .command-bar {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-surface-3) 84%, transparent) 0%,
      var(--cui-glass-heavy) 100%
    );
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
    box-shadow: var(--cui-shadow-glass);
  }

  .command-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-md);
  }

  .heading-copy {
    min-width: 0;
  }

  .heading-copy h1 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .heading-copy p {
    margin: 0.2rem 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .target-toggle {
    position: relative;
    display: inline-flex;
    align-items: center;
    height: 38px;
    padding: 4px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .u416-th {
    position: absolute;
    top: 4px;
    bottom: 4px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 42%, transparent);
    box-shadow: 0 0 12px color-mix(in srgb, var(--cui-primary) 18%, transparent);
    pointer-events: none;
    transition-property: left, right;
    transition-timing-function: cubic-bezier(0.25, 1, 0.5, 1);
  }

  .target-btn {
    position: relative;
    z-index: 1;
    height: 30px;
    padding: 0 0.85rem;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--cui-text-tertiary);
    font: 800 0.72rem/1 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    cursor: pointer;
    transition: color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .target-btn:hover:not(.active) {
    color: var(--cui-text-secondary);
  }

  .target-btn.active {
    color: var(--cui-primary);
    text-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 50%, transparent);
  }

  .target-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .omnibar {
    display: flex;
    flex-wrap: wrap;
    align-items: stretch;
    gap: 0.6rem;
  }

  .query-field {
    flex: 1 1 320px;
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-height: 44px;
    padding: 0 0.85rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .query-field:focus-within {
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-1);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 14%, transparent);
  }

  :global(.query-icon) {
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .query-field input {
    flex: 1;
    min-height: 28px;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--cui-text-primary);
    font-size: 0.92rem;
    font-family: var(--cui-font-body);
  }

  .query-field input::placeholder {
    color: var(--cui-text-tertiary);
  }

  .clear-query {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: none;
    border-radius: 6px;
    background: var(--cui-surface-hover);
    color: var(--cui-text-tertiary);
    cursor: pointer;
  }

  .clear-query:hover {
    color: var(--cui-text-primary);
  }

  .inline-param {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-height: 44px;
    padding: 0 0.75rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .inline-param:focus-within {
    border-color: var(--cui-glass-border-active);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 14%, transparent);
  }

  .inline-param span {
    font: 800 0.64rem/1 var(--cui-font-mono);
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .inline-param input {
    width: 64px;
    min-height: 28px;
    border: none;
    outline: none;
    background: transparent;
    color: var(--cui-text-primary);
    font: 700 0.86rem/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    text-align: center;
    appearance: textfield;
    -moz-appearance: textfield;
  }

  .inline-param input::-webkit-outer-spin-button,
  .inline-param input::-webkit-inner-spin-button {
    -webkit-appearance: none;
  }

  .omnibar-actions {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }

  .recent-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding-top: 0.15rem;
  }

  .recent-label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font: 800 0.64rem/1 var(--cui-font-mono);
    letter-spacing: 0.1em;
    color: var(--cui-text-tertiary);
  }

  .recent-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .recent-pill {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-1);
    overflow: hidden;
  }

  .recent-apply {
    border: none;
    background: transparent;
    color: var(--cui-text-secondary);
    padding: 4px 8px 4px 11px;
    font-size: 0.74rem;
    font-weight: 600;
    cursor: pointer;
  }

  .recent-apply:hover {
    color: var(--cui-primary);
  }

  .recent-del {
    display: grid;
    place-items: center;
    border: none;
    background: transparent;
    color: var(--cui-text-tertiary);
    padding: 4px 8px 4px 4px;
    cursor: pointer;
  }

  .recent-del:hover {
    color: var(--cui-danger);
  }

  .results-canvas {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .error-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.75rem 1rem;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 35%, transparent);
    color: var(--cui-danger);
    font-size: var(--cui-text-sm);
  }

  .idle-state {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-xl);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
    background: var(--cui-glass);
  }

  .idle-head {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-md);
  }

  :global(.idle-icon) {
    color: var(--cui-primary);
    flex-shrink: 0;
    margin-top: 2px;
  }

  .idle-head h2 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }

  .idle-head p {
    margin: 0.25rem 0 0;
    max-width: 68ch;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }

  .ready-sources-box {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem 0.9rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }

  .ready-sources-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    font: 800 0.65rem/1 var(--cui-font-mono);
    letter-spacing: 0.09em;
    color: var(--cui-text-tertiary);
  }

  .ready-sources-head a {
    display: inline-flex;
    align-items: center;
    min-height: 26px;
    color: var(--cui-primary);
    text-decoration: none;
  }

  .ready-sources-head a:hover {
    text-decoration: underline;
  }

  .ready-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .ready-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font: 700 0.72rem/1.2 var(--cui-font-mono);
    color: var(--cui-text-primary);
  }

  .ready-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-secondary);
  }

  .orbit-stage {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: var(--cui-space-xl) 0;
  }

  .results-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.55rem 0.75rem;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .source-filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .source-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 11px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    font: 700 0.72rem/1 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .source-tab b {
    color: var(--cui-text-tertiary);
  }

  .source-tab:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .source-tab.active {
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-2));
    color: var(--cui-primary);
  }

  .source-tab.active b {
    color: var(--cui-primary);
  }

  .source-tab.cached-tab.active {
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 14%, var(--cui-surface-2));
    color: var(--cui-secondary);
  }

  .source-tab.cached-tab.active b {
    color: var(--cui-secondary);
  }

  .toolbar-right {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  .quick-filter {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 10px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-tertiary);
  }

  .quick-filter:focus-within {
    border-color: var(--cui-glass-border-active);
  }

  .quick-filter input {
    width: 170px;
    border: none;
    outline: none;
    background: transparent;
    color: var(--cui-text-primary);
    font-size: 0.78rem;
  }

  .quick-filter button {
    display: grid;
    place-items: center;
    border: none;
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 2px;
  }

  .sort-box {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 10px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-tertiary);
  }

  .sort-box select {
    border: none;
    outline: none;
    background: transparent;
    color: var(--cui-text-primary);
    font: 700 0.74rem/1 var(--cui-font-mono);
    cursor: pointer;
  }

  .sort-box select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  .results-list {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .u092-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    padding: var(--cui-space-xxl) var(--cui-space-lg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
    background: var(--cui-glass);
    text-align: center;
  }

  .u092-empty h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }

  .empty-sub {
    margin: 0;
    max-width: 54ch;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }

  .u092-art {
    width: 132px;
    height: 82px;
  }

  .u092-art svg {
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  .u092-shelf {
    stroke: color-mix(in srgb, var(--cui-text-primary) 18%, transparent);
    stroke-width: 3;
    stroke-linecap: round;
    stroke-dasharray: 2 9;
  }

  .u092-lens {
    animation: u092-scan 3.6s ease-in-out infinite;
  }

  @keyframes u092-scan {
    0%,
    100% {
      transform: translate(0, 0) rotate(0);
    }
    25% {
      transform: translate(46px, 10px) rotate(8deg);
    }
    50% {
      transform: translate(78px, -4px) rotate(-4deg);
    }
    75% {
      transform: translate(30px, -8px) rotate(-10deg);
    }
  }

  .u092-lens circle {
    fill: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    stroke: var(--cui-primary);
    stroke-width: 4.5;
  }

  .u092-lens path {
    stroke: var(--cui-primary);
    stroke-width: 6.5;
    stroke-linecap: round;
  }

  .u092-lens .gl {
    fill: none;
    stroke: var(--cui-text-primary);
    stroke-opacity: 0.72;
    stroke-width: 2.8;
  }

  .season-coverage {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.75rem 1rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.72rem;
  }

  .coverage-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    color: var(--cui-text-secondary);
  }

  .coverage-head strong {
    color: var(--cui-text-primary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .coverage-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .coverage-chips span {
    padding: 3px 8px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 35%, transparent);
    color: var(--cui-secondary);
    font-weight: 700;
  }

  @media (prefers-reduced-motion: reduce) {
    .u416-th {
      transition-duration: 0.01ms !important;
    }
    .u092-lens {
      animation: none;
    }
  }

  @media (max-width: 767px) {
    .search-workspace {
      padding: var(--cui-space-sm) var(--cui-space-sm)
        calc(var(--cui-mobile-bottom-nav-height) + var(--cui-space-xxl));
    }

    .command-bar {
      padding: var(--cui-space-md);
    }

    .target-toggle {
      width: 100%;
    }

    .target-btn {
      flex: 1;
      padding: 0 0.4rem;
      font-size: 0.68rem;
    }

    .query-field {
      flex: 1 1 100%;
    }

    .inline-param {
      flex: 1 1 110px;
      justify-content: space-between;
    }

    .omnibar-actions {
      width: 100%;
    }

    .omnibar-actions :global(.flasharr-btn) {
      flex: 1;
    }
  }
</style>
