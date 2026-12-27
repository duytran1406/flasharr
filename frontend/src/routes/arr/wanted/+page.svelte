<!-- Lucian UX/UI Prompts #019, #027 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/ -->
<script lang="ts">
  import { authStore } from '$lib/stores/auth.svelte';
  import {
    BadgeCheck,
    CircleAlert,
    CircleCheck,
    CirclePause,
    Compass,
    ExternalLink,
    FunnelX,
    ListPlus,
    Network,
    RefreshCw,
    Search,
    SlidersHorizontal,
    X,
    Zap,
  } from 'lucide-svelte';
  import '../operations.css';
  /**
   * Library Ops · Wanted: Missing & Cutoff Unmet (`/arr/wanted`).
   * Compact single-row toolbar:
   *   - Mode tabs (Missing / Cutoff Unmet), media-type filter pills, optional Group toggle
   *   - Icon buttons for Refresh & Auto-Grab, plus Lucian #027 expanding search icon button
   */
  import { onDestroy, onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { resolve } from '$app/paths';
  import { Badge, Button, ErrorState, Modal } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import type { LibraryItemDto } from '$lib/api/generated/LibraryItemDto';
  import type { LibraryListDto } from '$lib/api/generated/LibraryListDto';
  import WantedRow from '$lib/components/arr/WantedRow.svelte';
  import DeleteDialog from '$lib/components/library/DeleteDialog.svelte';
  import { libraryActions } from '$lib/services/libraryCrud';
  import {
    buildWantedDisplayRows,
    computeTableSlots,
    enrichWantedItems,
    filterEnrichedWantedItems,
    OPS_PAGE_SIZE_DEFAULT,
    OPS_PAGE_SIZE_OPTIONS,
    paginateWantedRows,
    type EnrichedWantedItem,
    type WantedDisplayRow,
    type WantedSeriesGroupRow,
  } from '$lib/components/arr/wantedHelpers';
  import LucianPagination from '$lib/components/ui/LucianPagination.svelte';
  import admin, {
    matchesLibraryScope,
    type LibraryScopeFilter,
  } from '$lib/stores/arr-admin.svelte';
  import TabIndicator from '$lib/components/ui/TabIndicator.svelte';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { ui } from '$lib/stores/ui.svelte';

  type WantedTab = 'missing' | 'cutoff';

  let tab = $state<WantedTab>('missing');
  let scope = $state<LibraryScopeFilter>('all');
  let query = $state('');
  let groupSeries = $state(true);
  let expandedGroups = new SvelteSet<string>();
  let inspectedRow = $state<WantedDisplayRow | null>(null);
  let deleteTarget = $state<{
    kind: 'movies' | 'series';
    id: number;
    title: string;
  } | null>(null);
  let currentPage = $state(1);
  let pageSize = $state<number>(OPS_PAGE_SIZE_DEFAULT);
  let tableShellEl = $state<HTMLDivElement | null>(null);

  let libraryMovies = $state<LibraryItemDto[]>([]);
  let librarySeries = $state<LibraryItemDto[]>([]);

  let searchOpen = $state(false);
  let toolbarRootEl = $state<HTMLDivElement | null>(null);
  let searchTriggerEl = $state<HTMLButtonElement | null>(null);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let focusTimer: ReturnType<typeof setTimeout> | null = null;

  function openSearch() {
    searchOpen = true;
    if (focusTimer) clearTimeout(focusTimer);
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    focusTimer = setTimeout(
      () => {
        focusTimer = null;
        searchInputEl?.focus({ preventScroll: true });
      },
      reduced ? 0 : 180,
    );
  }

  function closeSearch(refocusTrigger: boolean, clearQuery = false) {
    if (clearQuery) query = '';
    if (!searchOpen) return;
    searchOpen = false;
    if (focusTimer) {
      clearTimeout(focusTimer);
      focusTimer = null;
    }
    if (refocusTrigger) {
      searchTriggerEl?.focus({ preventScroll: true });
    }
  }

  function handleSearchKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      if (query.trim()) {
        query = '';
      } else {
        closeSearch(true);
      }
    }
  }

  function handleWindowClick(event: MouseEvent) {
    if (!searchOpen || !toolbarRootEl) return;
    if (!toolbarRootEl.contains(event.target as Node | null)) {
      closeSearch(false);
    }
  }

  onDestroy(() => {
    if (focusTimer) clearTimeout(focusTimer);
  });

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
  const paged = $derived(paginateWantedRows(displayRows, currentPage, pageSize));
  const tableSlots = $derived(computeTableSlots(pageSize, paged.totalItems, paged.totalPages));

  let prevFilterSig = '';
  $effect(() => {
    const sig = `${tab}|${scope}|${query}|${groupSeries}|${pageSize}`;
    if (prevFilterSig && sig !== prevFilterSig) {
      currentPage = 1;
    }
    prevFilterSig = sig;
  });

  function handlePageChange(nextPage: number): void {
    currentPage = nextPage;
    if (tableShellEl && typeof window !== 'undefined') {
      const top = tableShellEl.getBoundingClientRect().top;
      if (top < 0) {
        const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
        tableShellEl.scrollIntoView({ block: 'start', behavior: reduced ? 'auto' : 'smooth' });
      }
    }
  }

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
      title: 'Wanted',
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

  function handleDeleteSeriesGroup(group: WantedSeriesGroupRow): void {
    if (group.seriesLibraryId === null) return;
    deleteTarget = {
      kind: 'series',
      id: group.seriesLibraryId,
      title: group.seriesTitle,
    };
  }

  async function handleDeleteItem(item: EnrichedWantedItem): Promise<void> {
    if (item.mediaKind === 'movie') {
      deleteTarget = {
        kind: 'movies',
        id: item.id,
        title: item.displayTitle,
      };
      return;
    }
    if (item.seriesLibraryId !== null && item.season !== null && item.episode !== null) {
      const label = item.episodeCode
        ? `${item.displayTitle} ${item.episodeCode}`
        : item.displayTitle;
      const ok = await libraryActions.monitor(
        item.seriesLibraryId,
        {
          scope: 'episode',
          season: item.season,
          episode: item.episode,
          monitored: false,
        },
        label,
      );
      if (ok) {
        if (inspectedRow?.kind === 'single' && inspectedRow.rowKey === item.rowKey) {
          inspectedRow = null;
        }
        loadAll();
      }
      return;
    }
    if (item.seriesLibraryId !== null) {
      deleteTarget = {
        kind: 'series',
        id: item.seriesLibraryId,
        title: item.displayTitle,
      };
    }
  }
</script>

<svelte:head>
  <title>Library Ops · Wanted &amp; Quality Upgrades - Flasharr</title>
</svelte:head>

<svelte:window onclick={handleWindowClick} />

<section
  class="ops-page glass-panel"
  aria-label="Library Operations: Wanted Missing and Cutoff Unmet"
>
  <!-- Compact single-row toolbar: Tabs, Filters, Icon Actions & Lucian #027 Search -->
  <div
    class="arr-toolbar wanted-toolbar ux u027"
    class:is-open={searchOpen}
    class:has-query={query.trim().length > 0}
    role="toolbar"
    aria-label="Wanted operations and filters"
    bind:this={toolbarRootEl}
  >
    <div class="u027-bar wanted-bar">
      <div class="u027-nav wanted-nav" inert={searchOpen ? true : undefined}>
        <div class="cui-tabs wanted-mode-tabs" role="tablist" aria-label="Wanted mode">
          <button
            type="button"
            role="tab"
            id="wanted-tab-missing"
            aria-controls="wanted-queue-panel"
            aria-selected={tab === 'missing'}
            tabindex={tab === 'missing' ? 0 : -1}
            class="wanted-tab"
            onclick={() => selectTab('missing')}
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
            class="wanted-tab"
            onclick={() => selectTab('cutoff')}
          >
            <span>Cutoff Unmet</span>
            <span class="pill-count">{admin.wantedCutoff.length}</span>
          </button>
          <TabIndicator active={tab} />
        </div>

        <div class="pill-group u019" role="group" aria-label="Filter media type">
          <button
            type="button"
            class="pill-btn"
            class:active={scope === 'all'}
            aria-pressed={scope === 'all'}
            onclick={() => (scope = 'all')}
          >
            <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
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
            <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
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
            <i aria-hidden="true"><svg viewBox="0 0 16 16"><path d="M3.5 8.4l3 3 6-6.4" /></svg></i>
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
            <Network size={16} aria-hidden="true" />
            <span>Group</span>
          </button>
        {/if}

        <div class="wanted-icon-actions" role="group" aria-label="Queue actions">
          <button
            type="button"
            class="wanted-icon-btn"
            aria-label="Refresh wanted queue"
            title="Refresh wanted queue"
            disabled={admin.loading}
            onclick={loadAll}
          >
            <RefreshCw size={16} class={admin.loading ? 'is-spin' : ''} aria-hidden="true" />
          </button>

          {#if !authStore.isViewer}
            <button
              type="button"
              class="wanted-icon-btn"
              class:is-active={admin.autoGrabEnabled}
              aria-pressed={admin.autoGrabEnabled}
              aria-label={admin.autoGrabEnabled
                ? 'Auto-Grab: On (click to turn off)'
                : 'Auto-Grab: Off (click to turn on)'}
              title={admin.autoGrabEnabled ? 'Auto-Grab: On' : 'Auto-Grab: Off'}
              disabled={admin.autoGrabBusy}
              onclick={() => admin.setAutoGrabEnabled(!admin.autoGrabEnabled)}
            >
              {#if admin.autoGrabEnabled}
                <Zap size={16} aria-hidden="true" />
              {:else}
                <CirclePause size={16} aria-hidden="true" />
              {/if}
            </button>
          {/if}
        </div>
      </div>

      <div class="u027-field">
        <button
          bind:this={searchTriggerEl}
          class="u027-go"
          type="button"
          aria-label={query.trim()
            ? `Filter wanted titles (active: ${query.trim()})`
            : 'Filter wanted titles'}
          title={query.trim() ? `Active filter: ${query.trim()}` : 'Filter wanted titles'}
          aria-expanded={searchOpen}
          onclick={() => (searchOpen ? searchInputEl?.focus() : openSearch())}
        >
          <Search size={16} aria-hidden="true" />
          {#if query.trim() && !searchOpen}
            <span class="u027-dot" aria-hidden="true"></span>
          {/if}
        </button>
        <input
          bind:this={searchInputEl}
          bind:value={query}
          class="u027-in"
          type="search"
          placeholder="Filter title, S01E02, profile…"
          aria-label="Filter wanted titles"
          tabindex={searchOpen ? 0 : -1}
          autocomplete="off"
          onkeydown={handleSearchKeydown}
        />
        <button
          class="u027-x"
          type="button"
          aria-label={query.trim() ? 'Clear filter and close search' : 'Close search'}
          title={query.trim() ? 'Clear filter' : 'Close'}
          tabindex={searchOpen ? 0 : -1}
          onclick={() => closeSearch(true, true)}
        >
          <X size={16} aria-hidden="true" />
        </button>
      </div>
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
          <CircleAlert size={16} aria-hidden="true" />
          <div>
            <strong>Wanted queue refresh failed.</strong>
            <p>{admin.error}</p>
          </div>
        </div>
        <Button variant="ghost" size="sm" onclick={loadAll}
          ><RefreshCw size={16} aria-hidden="true" /> Retry</Button
        >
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
        <span class="empty-icon"
          >{#if tab === 'missing'}<CircleCheck size={26} aria-hidden="true" />{:else}<BadgeCheck
              size={26}
              aria-hidden="true"
            />{/if}</span
        >
        {#if rawActiveItems.length === 0}
          {#if tab === 'missing'}
            <h3>Nothing is missing from disk</h3>
            <p>Every monitored Movie and aired TV episode already has a verified file on disk.</p>
            <div class="empty-links">
              <Button href={resolve('/discover')} variant="primary" size="sm"
                ><Compass size={16} aria-hidden="true" />
                Add Titles from Discover
              </Button>
              <Button href={resolve('/arr/settings')} variant="ghost" size="sm"
                ><ListPlus size={16} aria-hidden="true" />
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
              <Button href={resolve('/arr/settings')} variant="primary" size="sm"
                ><SlidersHorizontal size={16} aria-hidden="true" />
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
              onclick={() => {
                scope = 'all';
                query = '';
              }}
              ><FunnelX size={16} aria-hidden="true" />
              Reset Filters
            </Button>
          </div>
        {/if}
      </div>
    {:else if displayRows.length > 0}
      <div
        class="table-shell"
        bind:this={tableShellEl}
        style={`--cui-table-slots: ${tableSlots};`}
      >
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
            {#each paged.items as row (row.kind === 'series-group' ? row.groupKey : row.rowKey)}
              <WantedRow
                {row}
                expanded={row.kind === 'series-group' && expandedGroups.has(row.groupKey)}
                onToggleGroup={toggleGroup}
                onSearchItem={openItemSearch}
                onSearchSeriesGroup={openSeriesGroupSearch}
                onInspect={(r) => (inspectedRow = r)}
                onDeleteItem={!authStore.isViewer ? handleDeleteItem : undefined}
                onDeleteSeriesGroup={!authStore.isViewer ? handleDeleteSeriesGroup : undefined}
              />
            {/each}
          </tbody>
        </table>
      </div>
      <div class="ops-pagination-footer">
        <div class="ops-page-meta">
          <span class="ops-page-range">
            Showing {paged.start}–{paged.end} of {paged.totalItems}
            {groupSeries ? 'entries' : 'items'}
          </span>
          <label class="ops-page-size">
            <span class="sr-only">Rows per page</span>
            <select
              class="cui-field ops-page-size-select"
              aria-label="Rows per page"
              value={String(pageSize)}
              onchange={(e) => {
                pageSize =
                  Number((e.currentTarget as HTMLSelectElement).value) || OPS_PAGE_SIZE_DEFAULT;
              }}
            >
              {#each OPS_PAGE_SIZE_OPTIONS as opt (opt)}
                <option value={String(opt)}>{opt} / page</option>
              {/each}
            </select>
          </label>
        </div>
        <LucianPagination
          currentPage={paged.currentPage}
          totalPages={paged.totalPages}
          onPage={handlePageChange}
          ariaLabel="Wanted table pagination"
        />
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
    <div class="ops-modal-head">
      <div>
        <h3 class="modal-title">
          {inspectedRow?.kind === 'series-group'
            ? inspectedRow.seriesTitle
            : (inspectedRow?.item.displayTitle ?? 'Wanted Item')}
        </h3>
        <p class="ops-modal-sub">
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
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if inspectedRow}
    {#if inspectedRow.kind === 'series-group'}
      <div class="ops-inspector inspect-stack">
        <div class="inspect-kv-grid">
          <div class="kv-box">
            <small>Quality profile</small>
            <b>{inspectedRow.qualityProfile ?? 'Default Profile'}</b>
          </div>
          <div class="kv-box">
            <small>Seasons</small>
            <b>{inspectedRow.seasonsSummary}</b>
          </div>
          <div class="kv-box">
            <small>Wanted episodes</small>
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
                onclick={() => {
                  const target = ep;
                  inspectedRow = null;
                  openItemSearch(target);
                }}
                ><Search size={16} aria-hidden="true" />
                Search
              </Button>
            </li>
          {/each}
        </ul>
      </div>
    {:else}
      {@const item = inspectedRow.item}
      <div class="ops-inspector inspect-stack">
        <div class="inspect-kv-grid">
          <div class="kv-box">
            <small>Media type</small>
            <b>{item.mediaKind === 'movie' ? 'Movie' : 'TV Episode'}</b>
          </div>
          <div class="kv-box">
            <small>Quality profile</small>
            <b>{item.qualityProfile ?? 'Default Profile'}</b>
          </div>
          <div class="kv-box">
            <small>Disk status</small>
            <Badge variant={item.hasFile ? 'warning' : 'primary'} size="xs">
              {item.hasFile ? 'On disk · Cutoff Unmet' : 'Missing from disk'}
            </Badge>
          </div>
        </div>
        {#if item.rawTitle !== item.displayTitle}
          <div class="raw-box">
            <small>Full target label</small>
            <code>{item.rawTitle}</code>
          </div>
        {/if}
      </div>
    {/if}
  {/if}

  {#snippet footer()}
    <div class="ops-modal-footer">
      <div>
        {#if inspectedRow?.kind === 'series-group' && inspectedRow.seriesLibraryId !== null}
          <Button
            href={resolve(`/library/series/${inspectedRow.seriesLibraryId}`)}
            variant="ghost"
            size="sm"
            ><ExternalLink size={16} aria-hidden="true" />
            Open Series
          </Button>
        {:else if inspectedRow?.kind === 'single' && inspectedRow.item.detailHref}
          <Button
            href={resolve(inspectedRow.item.detailHref as '/library')}
            variant="ghost"
            size="sm"
            ><ExternalLink size={16} aria-hidden="true" />
            Open in Library
          </Button>
        {/if}
      </div>
      <div class="ops-footer-actions">
        <Button variant="ghost" size="sm" onclick={() => (inspectedRow = null)}>Close</Button>
        {#if inspectedRow}
          <Button
            variant="primary"
            size="sm"
            onclick={() => {
              const target = inspectedRow;
              inspectedRow = null;
              if (!target) return;
              if (target.kind === 'series-group') openSeriesGroupSearch(target);
              else openItemSearch(target.item);
            }}
            ><Search size={16} aria-hidden="true" />
            Interactive Search
          </Button>
        {/if}
      </div>
    </div>
  {/snippet}
</Modal>

{#if deleteTarget}
  <DeleteDialog
    open={true}
    kind={deleteTarget.kind}
    id={deleteTarget.id}
    title={deleteTarget.title}
    onClose={() => (deleteTarget = null)}
    onDeleted={() => {
      deleteTarget = null;
      inspectedRow = null;
      loadAll();
    }}
  />
{/if}

<style>
  :global(.ops-page) .wanted-toolbar {
    display: block;
    padding: var(--cui-space-sm) var(--cui-space-lg);
  }

  .u027-bar.wanted-bar {
    position: relative;
    width: 100%;
    min-height: 44px;
    display: flex;
    align-items: center;
  }

  .u027-nav.wanted-nav {
    display: flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: var(--cui-space-sm);
    width: 100%;
    min-width: 0;
    padding-inline-end: 48px;
    transition:
      opacity 0.25s var(--ux-ease),
      transform 0.5s var(--ux-ease);
  }

  .u027.is-open .u027-nav.wanted-nav {
    opacity: 0;
    transform: translateX(-24px);
    pointer-events: none;
  }

  .wanted-mode-tabs {
    flex: none;
  }

  .wanted-mode-tabs :global([role='tab']) {
    min-height: 32px;
    height: 32px;
    padding: 0 12px;
    gap: 6px;
    font-variant-numeric: tabular-nums;
  }

  .wanted-icon-actions {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-inline-start: auto;
    flex: none;
  }

  .wanted-icon-btn {
    --btn-edge: var(--cui-input-border);
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 1px solid var(--btn-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--btn-edge) 0 5.5px, transparent 5.8px), var(--cui-surface-1);
    background-origin: border-box;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color 0.18s var(--ux-ease),
      background-color 0.18s var(--ux-ease),
      border-color 0.18s var(--ux-ease),
      filter 0.18s var(--ux-ease);
  }

  .wanted-icon-btn:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .wanted-icon-btn:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @media (hover: hover) {
    .wanted-icon-btn:hover:not(:disabled) {
      color: var(--cui-text-primary);
      background-color: var(--cui-surface-2);
    }
  }

  .wanted-icon-btn.is-active {
    --btn-edge: var(--cui-glass-border-active);
    color: var(--cui-primary);
    background:
      linear-gradient(135deg, var(--btn-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--btn-edge) 0 5.5px, transparent 5.8px), var(--cui-surface-active);
    background-origin: border-box;
    filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 24%, transparent));
  }

  .wanted-icon-btn :global(.is-spin) {
    animation: wanted-spin 0.8s linear infinite;
  }

  @keyframes wanted-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .u027-field {
    position: absolute;
    right: 0;
    top: 50%;
    transform: translateY(-50%);
    height: 40px;
    width: 40px;
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-input-border);
    overflow: hidden;
    transition:
      width 0.6s var(--ux-spring),
      background-color 0.3s,
      border-color 0.3s,
      box-shadow 0.3s;
  }

  .u027.has-query:not(.is-open) .u027-field {
    border-color: var(--cui-primary);
  }

  .u027.is-open .u027-field {
    width: 100%;
    background: var(--cui-surface-1);
    border-color: var(--cui-primary);
    box-shadow: inset 0 0 0 1px var(--cui-primary);
  }

  .u027-go {
    position: relative;
    width: 38px;
    height: 38px;
    border: 0;
    padding: 0;
    background: none;
    color: var(--cui-text-secondary);
    display: grid;
    place-items: center;
    cursor: pointer;
    z-index: 1;
    transition: color 0.18s var(--ux-ease);
  }

  .u027.has-query:not(.is-open) .u027-go,
  .u027-go:hover {
    color: var(--cui-primary);
  }

  .u027-go:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .u027-dot {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--cui-primary);
  }

  .u027-in {
    position: absolute;
    left: 40px;
    right: 40px;
    top: 0;
    height: 38px;
    border: 0;
    outline: 0;
    background: none;
    padding: 0 4px;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    opacity: 0;
    transition: opacity 0.3s var(--ux-ease) 0.15s;
  }

  .u027-in::-webkit-search-cancel-button {
    display: none;
  }

  .u027-in::placeholder {
    color: var(--cui-text-tertiary);
  }

  .u027.is-open .u027-in {
    opacity: 1;
  }

  .u027-x {
    position: absolute;
    right: 3px;
    top: 3px;
    width: 32px;
    height: 32px;
    border: 0;
    padding: 0;
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    display: grid;
    place-items: center;
    cursor: pointer;
    opacity: 0;
    transform: scale(0.6) rotate(-90deg);
    transition:
      opacity 0.25s,
      color 0.18s var(--ux-ease),
      background-color 0.18s var(--ux-ease),
      transform 0.5s var(--ux-spring);
  }

  .u027.is-open .u027-x {
    opacity: 1;
    transform: none;
  }

  .u027-x:hover {
    color: var(--cui-text-primary);
    background: var(--cui-surface-3, var(--cui-surface-2));
  }

  .u027-x:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }

  .queue-panel {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .skeleton-row {
    display: grid;
    grid-template-columns: 2fr 0.8fr 1fr 0.8fr 0.8fr;
    gap: var(--cui-space-md);
    align-items: center;
    padding: 4px 0;
  }

  /* ── Inspector Modal ── */

  .inspect-ep-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 260px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .inspect-ep-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0.45rem 0.65rem;
    border-bottom: 1px solid var(--cui-line);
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

  @media (max-width: 860px) {
    .u027-nav.wanted-nav {
      overflow-x: auto;
      scrollbar-width: none;
    }
    .u027-nav.wanted-nav::-webkit-scrollbar {
      display: none;
    }
  }

  @media (max-width: 768px) {
    :global(.ops-page) .wanted-toolbar {
      padding-inline: var(--cui-space-sm);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u027-nav.wanted-nav,
    .u027-field,
    .u027-in,
    .u027-x,
    .wanted-icon-btn {
      transition: none;
    }
    .wanted-icon-btn :global(.is-spin) {
      animation: none;
    }
  }
</style>
