<script lang="ts">
  /**
   * Library Ops · Wanted: Missing & Cutoff Unmet (`/arr/wanted`).
   * Authentic Sonarr v4 / Radarr v5 Wanted layout:
   *   - Left Operations Cluster: Refresh, Search All Missing / Upgrades, Profiles shortcut
   *   - Right Filter & Options Cluster: Missing vs Cutoff Unmet, Media Type, Group Series, Search
   *   - Clean scannable table + `<Modal>` detail inspector for any item or series group
   */
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import { Badge, Button, ErrorState, Modal } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
  import LibraryOpsNav from '$lib/components/arr/LibraryOpsNav.svelte';
  import WantedRow from '$lib/components/arr/WantedRow.svelte';
  import {
    buildWantedDisplayRows,
    enrichWantedItems,
    filterEnrichedWantedItems,
    type EnrichedWantedItem,
    type WantedDisplayRow,
    type WantedSeriesGroupRow,
  } from '$lib/components/arr/wantedHelpers';
  import admin, {
    matchesLibraryScope,
    type LibraryScopeFilter,
  } from '$lib/stores/arr-admin.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';

  type WantedTab = 'missing' | 'cutoff';

  let tab = $state<WantedTab>('missing');
  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');
  let groupSeries = $state(true);
  let expandedGroups = new SvelteSet<string>();
  let inspectedRow = $state<WantedDisplayRow | null>(null);

  let libraryMovies = $state<LibraryItemDto[]>([]);
  let librarySeries = $state<LibraryItemDto[]>([]);

  const rawActiveItems = $derived(tab === 'missing' ? admin.wantedMissing : admin.wantedCutoff);
  const activeEnriched = $derived(enrichWantedItems(rawActiveItems, libraryMovies, librarySeries));

  const movieCount = $derived(
    activeEnriched.filter((item) => matchesLibraryScope(item.library, 'movies')).length,
  );
  const episodeCount = $derived(
    activeEnriched.filter((item) => matchesLibraryScope(item.library, 'series')).length,
  );
  const filteredItems = $derived(filterEnrichedWantedItems(activeEnriched, scope, query));
  const displayRows = $derived(buildWantedDisplayRows(filteredItems, groupSeries));

  async function loadLibraryCatalog(): Promise<void> {
    const [moviesRes, seriesRes] = await Promise.allSettled([
      api.get<LibraryListDto>('/api/library/movies'),
      api.get<LibraryListDto>('/api/library/series'),
    ]);
    if (moviesRes.status === 'fulfilled') libraryMovies = moviesRes.value.items;
    if (seriesRes.status === 'fulfilled') librarySeries = seriesRes.value.items;
  }

  function loadAll(): void {
    void admin.fetchAllWanted();
    void admin.fetchQueue({ silent: true });
    void admin.fetchAutoGrab();
    void loadLibraryCatalog();
  }

  onMount(() => {
    pageHeader.set({
      kind: 'title',
      icon: 'playlist_add_check',
      title: 'Wanted · Missing & Cutoff Unmet',
      accent: 'var(--cui-primary)',
    });
    loadAll();
  });

  function selectTab(next: WantedTab): void {
    tab = next;
    if (next === 'missing' && admin.wantedMissing.length === 0 && !admin.loading) {
      void admin.fetchWantedMissing();
    } else if (next === 'cutoff' && admin.wantedCutoff.length === 0 && !admin.loading) {
      void admin.fetchWantedCutoff();
    }
  }

  function toggleGroup(groupKey: string): void {
    if (expandedGroups.has(groupKey)) expandedGroups.delete(groupKey);
    else expandedGroups.add(groupKey);
  }

  function handleTabKeydown(event: KeyboardEvent): void {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    selectTab(tab === 'missing' ? 'cutoff' : 'missing');
  }

  function openItemSearch(item: EnrichedWantedItem): void {
    if (item.mediaKind === 'movie') {
      ui.openSmartSearch(
        {
          tmdbId: item.tmdbId !== null ? String(item.tmdbId) : '',
          type: 'movie',
          title: item.displayTitle,
          year: item.year ?? undefined,
        },
        {
          mode: 'target',
          context: { source: 'library-ops-wanted', tmdbId: item.tmdbId ?? undefined },
        },
      );
      return;
    }

    ui.openSmartSearch(
      {
        tmdbId: item.tmdbId !== null ? String(item.tmdbId) : '',
        tvdbId: item.tvdbId !== null ? String(item.tvdbId) : undefined,
        type: 'tv',
        title: item.displayTitle,
        year: item.year ?? undefined,
        season: item.season ?? 1,
        episode: item.episode ?? undefined,
      },
      {
        mode: item.episode !== null ? 'target' : 'season',
        context: { source: 'library-ops-wanted', tmdbId: item.tmdbId ?? undefined },
      },
    );
  }

  function openSeriesGroupSearch(group: WantedSeriesGroupRow): void {
    ui.openSmartSearch(
      {
        tmdbId: group.tmdbId !== null ? String(group.tmdbId) : '',
        tvdbId: group.tvdbId !== null ? String(group.tvdbId) : undefined,
        type: 'tv',
        title: group.seriesTitle,
        year: group.year ?? undefined,
        season: group.primarySeason,
      },
      {
        mode: 'season',
        context: { source: 'library-ops-wanted', tmdbId: group.tmdbId ?? undefined },
      },
    );
  }
</script>

<svelte:head>
  <title>Library Ops · Wanted &amp; Quality Upgrades - Flasharr</title>
</svelte:head>

<section class="ops-page" aria-label="Library Operations: Wanted Missing and Cutoff Unmet">
  <LibraryOpsNav active="wanted" />

  <!-- Authentic Sonarr/Radarr Operational Toolbar: Left Operations | Right Filters -->
  <div class="arr-toolbar" role="toolbar" aria-label="Wanted operations and filters">
    <div class="ops-cluster" role="group" aria-label="Batch operations">
      <Button
        variant="secondary"
        size="sm"
        icon="refresh"
        loading={admin.loading}
        onclick={loadAll}
      >
        Refresh
      </Button>

      {#if tab === 'missing'}
        <Button
          variant="primary"
          size="sm"
          icon="travel_explore"
          loading={admin.wantedSearching === 'missing'}
          disabled={admin.wantedSearching !== null || admin.wantedMissing.length === 0}
          onclick={() => admin.searchWanted(false)}
        >
          Search All Missing ({admin.wantedMissing.length})
        </Button>
      {:else}
        <Button
          variant="primary"
          size="sm"
          icon="upgrade"
          loading={admin.wantedSearching === 'cutoff'}
          disabled={admin.wantedSearching !== null || admin.wantedCutoff.length === 0}
          onclick={() => admin.searchWanted(true)}
        >
          Search All Cutoff Unmet ({admin.wantedCutoff.length})
        </Button>
      {/if}

      <Button
        variant={admin.autoGrabEnabled ? 'primary' : 'secondary'}
        size="sm"
        icon={admin.autoGrabEnabled ? 'bolt' : 'pause_circle'}
        loading={admin.autoGrabBusy}
        onclick={() => admin.setAutoGrabEnabled(!admin.autoGrabEnabled)}
      >
        Auto-Grab: {admin.autoGrabEnabled ? 'On' : 'Off'}
      </Button>

      <Button href={resolve('/arr/settings')} variant="ghost" size="sm" icon="tune">
        Profiles
      </Button>
    </div>

    <div class="filter-cluster" role="group" aria-label="Filter options">
      <div class="pill-group" role="tablist" aria-label="Wanted mode">
        <button
          type="button"
          role="tab"
          id="wanted-tab-missing"
          aria-controls="wanted-queue-panel"
          aria-selected={tab === 'missing'}
          tabindex={tab === 'missing' ? 0 : -1}
          class="pill-btn"
          class:active={tab === 'missing'}
          onclick={() => selectTab('missing')}
          onkeydown={handleTabKeydown}
        >
          <span>Missing</span>
          <span class="pill-count">{admin.wantedMissing.length}</span>
        </button>
        <button
          type="button"
          role="tab"
          id="wanted-tab-cutoff"
          aria-controls="wanted-queue-panel"
          aria-selected={tab === 'cutoff'}
          tabindex={tab === 'cutoff' ? 0 : -1}
          class="pill-btn"
          class:active={tab === 'cutoff'}
          onclick={() => selectTab('cutoff')}
          onkeydown={handleTabKeydown}
        >
          <span>Cutoff Unmet</span>
          <span class="pill-count">{admin.wantedCutoff.length}</span>
        </button>
      </div>

      <div class="pill-group" role="group" aria-label="Filter media type">
        <button
          type="button"
          class="pill-btn"
          class:active={scope === 'all'}
          aria-pressed={scope === 'all'}
          onclick={() => (scope = 'all')}
        >
          <span>All</span>
          <span class="pill-count">{activeEnriched.length}</span>
        </button>
        <button
          type="button"
          class="pill-btn"
          class:active={scope === 'movies'}
          aria-pressed={scope === 'movies'}
          onclick={() => (scope = 'movies')}
        >
          <span>Movies</span>
          <span class="pill-count">{movieCount}</span>
        </button>
        <button
          type="button"
          class="pill-btn"
          class:active={scope === 'series'}
          aria-pressed={scope === 'series'}
          onclick={() => (scope = 'series')}
        >
          <span>Series</span>
          <span class="pill-count">{episodeCount}</span>
        </button>
      </div>

      {#if episodeCount > 0 && scope !== 'movies'}
        <button
          type="button"
          class="toggle-chip"
          class:active={groupSeries}
          aria-pressed={groupSeries}
          onclick={() => (groupSeries = !groupSeries)}
        >
          <span class="material-icons" aria-hidden="true">account_tree</span>
          <span>Group</span>
        </button>
      {/if}

      <label class="search-field">
        <span class="material-icons" aria-hidden="true">search</span>
        <input
          type="search"
          bind:value={query}
          placeholder="Filter title, S01E02, profile…"
          aria-label="Filter wanted titles"
        />
      </label>
    </div>
  </div>

  <div
    class="queue-panel"
    id="wanted-queue-panel"
    role="tabpanel"
    aria-labelledby={`wanted-tab-${tab}`}
  >
    {#if admin.error && rawActiveItems.length === 0}
      <ErrorState
        title="Wanted queue could not be loaded"
        message={admin.error}
        showRetry
        onRetry={loadAll}
      />
    {:else if admin.error}
      <div class="error-banner" role="alert">
        <div class="error-copy">
          <span class="material-icons" aria-hidden="true">error_outline</span>
          <div>
            <strong>Wanted queue refresh failed.</strong>
            <p>{admin.error}</p>
          </div>
        </div>
        <Button variant="ghost" size="sm" icon="refresh" onclick={loadAll}>Retry</Button>
      </div>
    {/if}

    {#if admin.loading && rawActiveItems.length === 0}
      <div class="table-shell" aria-busy="true" aria-live="polite">
        <div class="skeleton-list">
          {#each [0, 1, 2, 3, 4] as idx (idx)}
            <div class="skeleton-row">
              <span class="sk sk-wide"></span>
              <span class="sk sk-pill"></span>
              <span class="sk sk-pill"></span>
              <span class="sk sk-pill"></span>
              <span class="sk sk-action"></span>
            </div>
          {/each}
        </div>
      </div>
    {:else if !admin.error && displayRows.length === 0}
      <div class="empty-panel">
        <span class="material-icons empty-icon" aria-hidden="true">
          {tab === 'missing' ? 'check_circle' : 'verified'}
        </span>
        {#if rawActiveItems.length === 0}
          {#if tab === 'missing'}
            <h3>Nothing is missing from disk</h3>
            <p>Every monitored Movie and aired TV episode already has a verified file on disk.</p>
            <div class="empty-links">
              <Button href={resolve('/discover')} variant="primary" size="sm" icon="explore">
                Add Titles from Discover
              </Button>
              <Button href={resolve('/arr/settings')} variant="ghost" size="sm" icon="playlist_add">
                Import Lists
              </Button>
            </div>
          {:else}
            <h3>All files meet their Cutoff target</h3>
            <p>
              Every imported Movie and episode meets or exceeds the Upgrade-Until target in its
              Quality Profile.
            </p>
            <div class="empty-links">
              <Button href={resolve('/arr/settings')} variant="primary" size="sm" icon="tune">
                Configure Quality Profiles
              </Button>
            </div>
          {/if}
        {:else}
          <h3>No wanted titles match your current filter</h3>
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
    {:else if displayRows.length > 0}
      <div class="table-shell">
        <table>
          <thead>
            <tr>
              <th scope="col">Title</th>
              <th scope="col">Type</th>
              <th scope="col">Quality Profile</th>
              <th scope="col">Status</th>
              <th scope="col" class="col-actions">Actions</th>
            </tr>
          </thead>
          <tbody>
            {#each displayRows as row (row.kind === 'series-group' ? row.groupKey : row.rowKey)}
              <WantedRow
                {row}
                expanded={row.kind === 'series-group' && expandedGroups.has(row.groupKey)}
                onToggleGroup={toggleGroup}
                onSearchItem={openItemSearch}
                onSearchSeriesGroup={openSeriesGroupSearch}
                onInspect={(r) => (inspectedRow = r)}
              />
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </div>
</section>

<!-- Wanted Item / Series Group Inspector Modal -->
<Modal
  open={inspectedRow !== null}
  onClose={() => (inspectedRow = null)}
  maxWidth="620px"
  accent="var(--cui-primary)"
  ariaLabel="Wanted Item Details"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <h3>
          {inspectedRow?.kind === 'series-group'
            ? inspectedRow.seriesTitle
            : (inspectedRow?.item.displayTitle ?? 'Wanted Item')}
        </h3>
        <p class="modal-sub">
          {tab === 'missing'
            ? 'Monitored and waiting for an initial verified file on disk.'
            : 'Playable file on disk; hunting for a higher-scored Cutoff upgrade.'}
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close wanted details"
        onclick={() => (inspectedRow = null)}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  {#if inspectedRow}
    {#if inspectedRow.kind === 'series-group'}
      <div class="inspect-stack">
        <div class="inspect-kv-grid">
          <div class="kv-box">
            <small>QUALITY PROFILE</small>
            <b>{inspectedRow.qualityProfile ?? 'Default Profile'}</b>
          </div>
          <div class="kv-box">
            <small>SEASONS</small>
            <b>{inspectedRow.seasonsSummary}</b>
          </div>
          <div class="kv-box">
            <small>WANTED EPISODES</small>
            <b>{inspectedRow.episodes.length}</b>
          </div>
        </div>

        <ul class="inspect-ep-list">
          {#each inspectedRow.episodes as ep (ep.rowKey)}
            <li class="inspect-ep-row">
              <div class="ep-lead">
                {#if ep.episodeCode}
                  <span class="ep-tag">{ep.episodeCode}</span>
                {/if}
                <span>{ep.episodeTitle ?? ep.rawTitle}</span>
              </div>
              <Button
                variant="ghost"
                size="sm"
                icon="search"
                onclick={() => {
                  const target = ep;
                  inspectedRow = null;
                  openItemSearch(target);
                }}
              >
                Search
              </Button>
            </li>
          {/each}
        </ul>
      </div>
    {:else}
      {@const item = inspectedRow.item}
      <div class="inspect-stack">
        <div class="inspect-kv-grid">
          <div class="kv-box">
            <small>MEDIA TYPE</small>
            <b>{item.mediaKind === 'movie' ? 'Movie' : 'TV Episode'}</b>
          </div>
          <div class="kv-box">
            <small>QUALITY PROFILE</small>
            <b>{item.qualityProfile ?? 'Default Profile'}</b>
          </div>
          <div class="kv-box">
            <small>DISK STATUS</small>
            <Badge variant={item.hasFile ? 'warning' : 'primary'} size="xs">
              {item.hasFile ? 'On disk · Cutoff Unmet' : 'Missing from disk'}
            </Badge>
          </div>
        </div>
        {#if item.rawTitle !== item.displayTitle}
          <div class="raw-box">
            <small>FULL TARGET LABEL</small>
            <code>{item.rawTitle}</code>
          </div>
        {/if}
      </div>
    {/if}
  {/if}

  {#snippet footer()}
    <div class="modal-footer-bar">
      <div>
        {#if inspectedRow?.kind === 'series-group' && inspectedRow.seriesLibraryId !== null}
          <Button
            href={resolve(`/library/series/${inspectedRow.seriesLibraryId}`)}
            variant="ghost"
            size="sm"
            icon="open_in_new"
          >
            Open Series
          </Button>
        {:else if inspectedRow?.kind === 'single' && inspectedRow.item.detailHref}
          <Button
            href={resolve(inspectedRow.item.detailHref as '/library')}
            variant="ghost"
            size="sm"
            icon="open_in_new"
          >
            Open in Library
          </Button>
        {/if}
      </div>
      <div class="footer-right">
        <Button variant="ghost" size="sm" onclick={() => (inspectedRow = null)}>Close</Button>
        {#if inspectedRow}
          <Button
            variant="primary"
            size="sm"
            icon="travel_explore"
            onclick={() => {
              const target = inspectedRow;
              inspectedRow = null;
              if (!target) return;
              if (target.kind === 'series-group') openSeriesGroupSearch(target);
              else openItemSearch(target.item);
            }}
          >
            Interactive Search
          </Button>
        {/if}
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .ops-page {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-md) var(--cui-screen-margin);
    max-width: 1440px;
    width: 100%;
    margin: 0 auto;
  }

  .arr-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    padding: var(--cui-space-xs) var(--cui-space-md);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
  }

  .ops-cluster,
  .filter-cluster {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .pill-group {
    display: inline-flex;
    flex-wrap: wrap;
    padding: 3px;
    gap: 2px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
  }

  .pill-btn,
  .toggle-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 34px;
    padding: 0 0.7rem;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 0.7rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    cursor: pointer;
  }

  .toggle-chip {
    background: var(--cui-input-bg);
    border-color: var(--cui-glass-border);
  }

  .toggle-chip .material-icons {
    font-size: 0.95rem;
  }

  .pill-btn:hover,
  .toggle-chip:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-hover);
  }

  .pill-btn.active,
  .toggle-chip.active {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    border-color: var(--cui-glass-border-active);
  }

  .pill-count {
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .pill-btn.active .pill-count {
    color: var(--cui-primary);
  }

  .search-field {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 36px;
    padding: 0 0.65rem;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    color: var(--cui-text-tertiary);
  }

  .search-field:focus-within {
    border-color: var(--cui-primary);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 35%, transparent);
  }

  .search-field .material-icons {
    font-size: 0.95rem;
  }

  .search-field input {
    border: none;
    background: transparent;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-body);
    font-size: var(--cui-text-xs);
    width: 12.5rem;
    min-height: 28px;
    min-width: 0;
    outline: none;
  }

  .queue-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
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
    border-radius: var(--cui-radius-card, 12px);
  }

  .error-copy {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
  }

  .error-copy .material-icons {
    color: var(--cui-danger);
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
    border-radius: var(--cui-radius-card, 12px);
    box-shadow: var(--cui-shadow-glass);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--cui-text-sm);
  }

  th {
    padding: 0.65rem var(--cui-space-md);
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    background: color-mix(in srgb, var(--cui-surface-2) 75%, transparent);
    white-space: nowrap;
  }

  .col-actions {
    text-align: end;
  }

  .empty-panel {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-lg);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
  }

  .empty-icon {
    font-size: 1.75rem;
    color: var(--cui-primary);
  }

  .empty-panel h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    color: var(--cui-text-primary);
  }

  .empty-panel p {
    margin: 0;
    max-width: 60ch;
    font-size: var(--cui-text-xs);
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }

  .empty-links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-top: 4px;
  }

  .skeleton-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-md);
  }

  .skeleton-row {
    display: grid;
    grid-template-columns: 2fr 0.8fr 1fr 0.8fr 0.8fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: 4px 0;
  }

  .sk {
    display: block;
    height: 16px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
  }

  .sk-wide {
    height: 28px;
  }

  .sk-pill {
    width: 5rem;
  }

  .sk-action {
    width: 5rem;
    justify-self: end;
  }

  /* ── Inspector Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-head-wrap h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .inspect-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .inspect-kv-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(145px, 1fr));
    gap: var(--cui-space-xs);
  }

  .kv-box,
  .raw-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .kv-box small,
  .raw-box small {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
  }

  .kv-box b {
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .raw-box code {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }

  .inspect-ep-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 260px;
    overflow-y: auto;
  }

  .inspect-ep-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0.45rem 0.65rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-size: var(--cui-text-xs);
  }

  .ep-lead {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .ep-tag {
    padding: 2px 6px;
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    font-family: var(--cui-font-mono);
    font-weight: 700;
    color: var(--cui-primary);
  }

  .modal-footer-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .footer-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 768px) {
    .ops-page {
      padding-bottom: calc(
        var(--cui-mobile-bottom-nav-height) + var(--cui-mobile-safe-area-bottom) +
          var(--cui-space-md)
      );
    }

    .search-field {
      flex: 1 1 100%;
    }

    .search-field input {
      width: 100%;
    }
  }
</style>
