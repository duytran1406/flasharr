<script lang="ts">
  /**
   * Embedded Wanted Catalog (`/arr/wanted`): Missing & Cutoff Unmet across
   * built-in Movies (Radarr-lite) and Series (Sonarr-lite).
   */
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, ErrorState } from '@media-set/core-ui';
  import admin, {
    formatLibraryLabel,
    itemRowKey,
    matchesLibraryScope,
    type LibraryScopeFilter,
  } from '$lib/stores/arr-admin.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  type WantedTab = 'missing' | 'cutoff';

  let tab = $state<WantedTab>('missing');
  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');

  const TABS: readonly { id: WantedTab; label: string; icon: string }[] = [
    { id: 'missing', label: 'Missing', icon: 'find_in_page' },
    { id: 'cutoff', label: 'Cutoff Unmet', icon: 'trending_up' },
  ];

  const SCOPE_OPTIONS: readonly { id: LibraryScopeFilter; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'movies', label: 'Movies' },
    { id: 'series', label: 'Series' },
  ];

  const activeItems = $derived(tab === 'missing' ? admin.wantedMissing : admin.wantedCutoff);

  const movieCount = $derived(
    activeItems.filter((item) => matchesLibraryScope(item.library, 'movies')).length,
  );

  const seriesCount = $derived(
    activeItems.filter((item) => matchesLibraryScope(item.library, 'series')).length,
  );

  const filteredRows = $derived.by(() => {
    const term = query.trim().toLowerCase();
    return activeItems.filter((item) => {
      if (!matchesLibraryScope(item.library, scope)) return false;
      if (!term) return true;
      return (
        item.title.toLowerCase().includes(term) ||
        String(item.year ?? '').includes(term) ||
        formatLibraryLabel(item.library).toLowerCase().includes(term)
      );
    });
  });

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'playlist_add_check',
      title: 'Wanted: Missing & Cutoff Unmet',
      accent: 'var(--cui-primary)',
    });
    void admin.fetchAllWanted();
  });

  function selectTab(next: WantedTab): void {
    tab = next;
    if (next === 'missing' && admin.wantedMissing.length === 0 && !admin.loading) {
      void admin.fetchWantedMissing();
    } else if (next === 'cutoff' && admin.wantedCutoff.length === 0 && !admin.loading) {
      void admin.fetchWantedCutoff();
    }
  }

  function refresh(): void {
    void admin.fetchAllWanted();
  }

  function handleTabKeydown(event: KeyboardEvent): void {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const currentIndex = TABS.findIndex((t) => t.id === tab);
    const nextIndex =
      event.key === 'Home'
        ? 0
        : event.key === 'End'
          ? TABS.length - 1
          : event.key === 'ArrowRight'
            ? (currentIndex + 1) % TABS.length
            : (currentIndex - 1 + TABS.length) % TABS.length;
    const target = TABS[nextIndex];
    if (target) selectTab(target.id);
  }
</script>

<svelte:head>
  <title>Wanted - Flasharr</title>
</svelte:head>

<section class="ops-page" aria-label="Wanted: Missing and Cutoff Unmet">
  <header class="ops-deck">
    <div class="deck-heading">
      <span class="deck-tag">Wanted: Missing &amp; Cutoff Unmet</span>
      <p class="deck-subtitle">
        Monitored Movies and Series awaiting initial download or higher-scoring quality upgrades (<code
          >Fshare VIP &rarr; TorBox &rarr; BitTorrent</code
        >).
      </p>
    </div>

    <div class="deck-actions">
      <Button
        variant={tab === 'missing' ? 'primary' : 'ghost'}
        size="sm"
        icon="travel_explore"
        loading={admin.wantedSearching === 'missing'}
        disabled={admin.wantedSearching !== null}
        onclick={() => admin.searchWanted(false)}
      >
        {admin.wantedSearching === 'missing' ? 'Searching Missing…' : 'Search All Missing'}
      </Button>

      <Button
        variant={tab === 'cutoff' ? 'primary' : 'ghost'}
        size="sm"
        icon="upgrade"
        loading={admin.wantedSearching === 'cutoff'}
        disabled={admin.wantedSearching !== null}
        onclick={() => admin.searchWanted(true)}
      >
        {admin.wantedSearching === 'cutoff' ? 'Searching Cutoff…' : 'Search Cutoff Unmet'}
      </Button>

      <Button variant="ghost" size="sm" icon="refresh" loading={admin.loading} onclick={refresh}>
        {admin.loading ? 'Refreshing…' : 'Refresh'}
      </Button>
    </div>
  </header>

  <div class="controls-row">
    <div class="wanted-tabs" role="tablist" aria-label="Wanted categories">
      {#each TABS as item (item.id)}
        {@const count =
          item.id === 'missing' ? admin.wantedMissing.length : admin.wantedCutoff.length}
        <button
          type="button"
          class="tab-btn"
          class:active={tab === item.id}
          role="tab"
          aria-selected={tab === item.id}
          tabindex={tab === item.id ? 0 : -1}
          onclick={() => selectTab(item.id)}
          onkeydown={handleTabKeydown}
        >
          <span class="material-icons" aria-hidden="true">{item.icon}</span>
          <span>{item.label}</span>
          <span class="tab-count">{count}</span>
        </button>
      {/each}
    </div>

    <div class="filter-controls">
      <div class="scope-group" role="group" aria-label="Filter Movies versus Series">
        {#each SCOPE_OPTIONS as opt (opt.id)}
          <button
            type="button"
            class="scope-btn"
            class:active={scope === opt.id}
            aria-pressed={scope === opt.id}
            onclick={() => (scope = opt.id)}
          >
            <span>{opt.label}</span>
            <span class="scope-count">
              {opt.id === 'all'
                ? activeItems.length
                : opt.id === 'movies'
                  ? movieCount
                  : seriesCount}
            </span>
          </button>
        {/each}
      </div>

      <label class="search-field">
        <span class="material-icons" aria-hidden="true">search</span>
        <input
          type="search"
          bind:value={query}
          placeholder="Filter title or year…"
          aria-label="Filter wanted titles"
        />
      </label>
    </div>
  </div>

  {#if admin.error && activeItems.length === 0}
    <ErrorState
      title="Wanted catalog could not be loaded"
      message={admin.error}
      showRetry
      onRetry={refresh}
    />
  {:else if admin.error}
    <div class="error-banner" role="alert">
      <div class="error-copy">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <div>
          <strong>Wanted catalog refresh failed.</strong>
          <p>{admin.error}</p>
        </div>
      </div>
      <Button variant="ghost" size="sm" icon="refresh" onclick={refresh}>Retry</Button>
    </div>
  {/if}

  {#if admin.loading && activeItems.length === 0}
    <div class="table-shell" aria-busy="true" aria-live="polite">
      <div class="skeleton-list">
        {#each [0, 1, 2, 3, 4] as row (row)}
          <div class="skeleton-row">
            <span class="sk sk-wide"></span>
            <span class="sk sk-year"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-pill"></span>
            <span class="sk sk-pill"></span>
          </div>
        {/each}
      </div>
    </div>
  {:else if !admin.error && filteredRows.length === 0}
    <div class="empty-panel">
      <span class="material-icons empty-icon" aria-hidden="true">
        {tab === 'missing' ? 'inventory_2' : 'verified'}
      </span>
      {#if activeItems.length === 0}
        {#if tab === 'missing'}
          <h3>No missing monitored titles</h3>
          <p>
            Every monitored movie and aired episode in Flasharr's embedded catalog already has a
            verified file on disk.
          </p>
        {:else}
          <h3>All quality profile cutoffs are satisfied</h3>
          <p>
            Every imported movie and episode meets or exceeds the cutoff target in its assigned
            quality profile.
          </p>
        {/if}
        <div class="empty-links">
          <Button href={resolve('/discover')} variant="primary" size="sm" icon="explore">
            Discover Titles
          </Button>
          <Button href={resolve('/library')} variant="ghost" size="sm" icon="video_library">
            Browse Library
          </Button>
        </div>
      {:else}
        <h3>No wanted titles match the current filter</h3>
        <p>
          Switch between Movies and Series or clear the text filter to see all {activeItems.length} entries.
        </p>
        <div class="empty-links">
          <Button
            variant="ghost"
            size="sm"
            icon="filter_alt_off"
            onclick={() => {
              scope = 'all';
              query = '';
            }}
          >
            Reset Filters
          </Button>
        </div>
      {/if}
    </div>
  {:else if filteredRows.length > 0}
    <div class="table-shell">
      <table>
        <thead>
          <tr>
            <th scope="col">Title</th>
            <th scope="col">Year</th>
            <th scope="col">Library</th>
            <th scope="col">Monitoring</th>
            <th scope="col">Target Status</th>
          </tr>
        </thead>
        <tbody>
          {#each filteredRows as item (itemRowKey(item.library, item.id))}
            {@const isMovie = item.library.trim().toLowerCase() === 'radarr'}
            <tr>
              <td class="cell-title">
                {#if isMovie}
                  <a href={resolve(`/movie/${item.id}`)} class="title-link" title={item.title}>
                    {item.title}
                  </a>
                {:else}
                  <span class="title-text" title={item.title}>{item.title}</span>
                {/if}
              </td>
              <td class="cell-mono">{item.year ?? '-'}</td>
              <td>
                <Badge variant={isMovie ? 'success' : 'primary'} size="xs">
                  {formatLibraryLabel(item.library)}
                </Badge>
              </td>
              <td>
                <Badge variant={item.monitored ? 'success' : 'grey'} size="xs">
                  {item.monitored ? 'Monitored' : 'Unmonitored'}
                </Badge>
              </td>
              <td>
                {#if item.has_file}
                  <Badge variant="warning" size="xs">Cutoff Unmet · Upgrade</Badge>
                {:else}
                  <Badge variant="primary" size="xs">Missing File</Badge>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  .ops-page {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    padding: var(--cui-space-lg) var(--cui-screen-margin);
    max-width: 1440px;
    width: 100%;
    margin: 0 auto;
  }

  .ops-deck {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-md);
    padding: var(--cui-space-sm) var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-top-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .ops-deck::before {
    content: '';
    position: absolute;
    top: 0;
    left: 5%;
    right: 5%;
    height: 1px;
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--cui-primary) 55%, transparent) 30% 70%,
      transparent 100%
    );
    pointer-events: none;
  }

  .ops-deck::after,
  .empty-panel::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .deck-heading {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }

  .deck-tag {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-primary);
  }

  .deck-subtitle {
    margin: 0;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    max-width: 68ch;
    line-height: 1.5;
  }

  .deck-subtitle code {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
  }

  .deck-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .controls-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
  }

  .wanted-tabs {
    display: inline-flex;
    flex-wrap: wrap;
    max-width: 100%;
    padding: 3px;
    gap: 3px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
  }

  .tab-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-md);
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .tab-btn .material-icons {
    font-size: 1rem;
  }

  .tab-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .tab-btn.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .tab-count {
    padding: 1px 7px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg-heavy);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .tab-btn.active .tab-count {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
  }

  .filter-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    max-width: 100%;
    min-width: 0;
  }

  .scope-group {
    display: inline-flex;
    flex-wrap: wrap;
    max-width: 100%;
    padding: 3px;
    gap: 2px;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
  }

  .scope-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .scope-btn:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .scope-btn.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border-color: var(--cui-glass-border-active);
  }

  .scope-count {
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .scope-btn.active .scope-count {
    color: var(--cui-primary);
  }

  .search-field {
    display: inline-flex;
    align-items: center;
    flex: 1 1 11rem;
    max-width: 100%;
    min-width: 0;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: 0 var(--cui-space-sm);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-tertiary);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .search-field:focus-within {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
  }

  .search-field .material-icons {
    font-size: 1rem;
  }

  .search-field input {
    border: none;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-sm);
    width: 100%;
    min-width: 0;
    outline: none;
  }

  .search-field input::placeholder {
    color: var(--cui-text-tertiary);
  }

  .error-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md);
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-glass-heavy));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, transparent);
  }

  .error-copy {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    color: var(--cui-text-primary);
  }

  .error-copy .material-icons {
    color: var(--cui-danger);
  }

  .error-copy strong {
    display: block;
    font-size: var(--cui-text-sm);
  }

  .error-copy p {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .table-shell {
    overflow-x: auto;
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--cui-text-sm);
  }

  th,
  td {
    padding: var(--cui-space-sm) var(--cui-space-md);
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    vertical-align: middle;
  }

  th {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    background: color-mix(in srgb, var(--cui-surface-2) 75%, transparent);
    white-space: nowrap;
  }

  tbody tr {
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  tbody tr:hover {
    background: var(--cui-surface-hover);
  }

  tbody tr:last-child td {
    border-bottom: none;
  }

  .cell-title {
    max-width: 28rem;
  }

  .title-link,
  .title-text {
    display: inline-block;
    max-width: 100%;
    font-weight: 500;
    color: var(--cui-text-primary);
    text-decoration: none;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title-link:hover {
    color: var(--cui-primary);
  }

  .cell-mono {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .empty-panel {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xl) var(--cui-space-lg) calc(var(--cui-space-xl) + 6px);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .empty-icon {
    font-size: 2rem;
    color: var(--cui-primary);
  }

  .empty-panel h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .empty-panel p {
    margin: 0;
    max-width: 62ch;
    font-size: var(--cui-text-sm);
    line-height: 1.55;
    color: var(--cui-text-secondary);
  }

  .empty-links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
  }

  .skeleton-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-md);
  }

  .skeleton-row {
    display: grid;
    grid-template-columns: 2.5fr 0.6fr 0.8fr 0.9fr 1fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: var(--cui-space-xs) 0;
  }

  .sk {
    display: block;
    height: 14px;
    border-radius: var(--cui-radius-sm);
    background: linear-gradient(
      90deg,
      var(--cui-surface-2) 0%,
      var(--cui-surface-hover) 50%,
      var(--cui-surface-2) 100%
    );
    background-size: 200% 100%;
    animation: sk-shimmer 1.5s var(--cui-ease-standard) infinite;
  }

  @keyframes sk-shimmer {
    0% {
      background-position: 100% 0;
    }
    100% {
      background-position: -100% 0;
    }
  }

  @media (max-width: 768px) {
    .ops-page {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-md)
      );
    }
  }

  .sk-year {
    width: 3.2rem;
  }

  .sk-pill {
    height: 22px;
    width: 5.5rem;
  }
</style>
