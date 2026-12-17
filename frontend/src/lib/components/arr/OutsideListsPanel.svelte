<script lang="ts">
  import { onMount } from 'svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import {
    createOutsideList,
    deleteOutsideList,
    fetchOutsideLists,
    syncOutsideListNow,
  } from '$lib/api/p0';
  import type { OutsideListDto } from '$lib/api/generated/OutsideListDto';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    mediaScope: 'movie' | 'series';
    rootFolders: RootFolderDto[];
    profiles: QualityProfileDto[];
  }

  let { mediaScope, rootFolders, profiles }: Props = $props();

  let lists = $state<OutsideListDto[]>([]);
  let loading = $state(true);
  let creating = $state(false);
  let syncingIds = $state<Record<number, boolean>>({});

  let name = $state('');
  let kind = $state<'tmdb' | 'trakt' | 'mdblist'>('tmdb');
  let listRef = $state('');
  let apiKey = $state('');
  let rootFolderId = $state<number>(0);
  let qualityProfileId = $state<number>(0);
  let searchOnAdd = $state(true);

  $effect(() => {
    if (rootFolders.length > 0 && !rootFolders.some((f) => f.id === rootFolderId)) {
      rootFolderId = rootFolders[0].id;
    }
    if (profiles.length > 0 && !profiles.some((p) => p.id === qualityProfileId)) {
      qualityProfileId = profiles[0].id;
    }
  });

  const scopedLists = $derived(lists.filter((l) => l.media_kind === mediaScope));

  function refPlaceholder(k: string): string {
    if (k === 'trakt') return 'username/lists/cyberpunk, username/watchlist, or https://trakt.tv/users/...';
    if (k === 'mdblist') return 'username/list-slug or https://mdblist.com/lists/user/list/json';
    return 'TMDB List ID (e.g. 8291401) or https://www.themoviedb.org/list/8291401';
  }

  function keyPlaceholder(k: string): string {
    if (k === 'trakt') return 'Trakt Client ID (from trakt.tv/oauth/applications)';
    return 'Optional MDBList API key (for private lists)';
  }

  async function loadLists() {
    loading = true;
    try {
      lists = await fetchOutsideLists();
    } catch {
      lists = [];
    } finally {
      loading = false;
    }
  }

  async function handleAdd(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || !listRef.trim()) {
      toasts.error('Enter both a list name and a TMDB, Trakt, or MDBList reference.');
      return;
    }
    creating = true;
    try {
      const created = await createOutsideList({
        name: name.trim(),
        kind,
        list_ref: listRef.trim(),
        media_kind: mediaScope,
        root_folder_id: rootFolderId || 1,
        quality_profile_id: qualityProfileId || 1,
        monitor_scope: 'all',
        search_on_add: searchOnAdd,
        sync_interval_hours: 6,
        enabled: true,
        ...(apiKey.trim() ? { api_key: apiKey.trim() } : {}),
      });
      lists = [...lists, created];
      name = '';
      listRef = '';
      apiKey = '';
      toasts.success(`Outside watchlist "${created.name}" registered.`);
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Could not add outside watchlist.');
    } finally {
      creating = false;
    }
  }

  async function handleSyncNow(item: OutsideListDto) {
    syncingIds = { ...syncingIds, [item.id]: true };
    try {
      const res = await syncOutsideListNow(item.id);
      lists = lists.map((l) => (l.id === item.id ? res.list : l));
      toasts.success(
        `${item.name}: ${res.newly_added} added, ${res.already_present} already in library.`,
      );
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : `Sync failed for "${item.name}".`);
    } finally {
      syncingIds = { ...syncingIds, [item.id]: false };
    }
  }

  async function handleDelete(item: OutsideListDto) {
    try {
      await deleteOutsideList(item.id);
      lists = lists.filter((l) => l.id !== item.id);
      toasts.success(`Removed outside watchlist "${item.name}".`);
    } catch (err) {
      toasts.error(err instanceof Error ? err.message : 'Could not delete watchlist.');
    }
  }

  onMount(() => {
    void loadLists();
  });
</script>

<section class="bento-card lists-card" aria-labelledby="outside-lists-heading">
  <div class="bento-head cyan-accent lists-head">
    <div class="head-left">
      <span class="material-icons" aria-hidden="true">playlist_add</span>
      <h3 id="outside-lists-heading">OUTSIDE WATCHLIST SYNC (TMDB · TRAKT · MDBLIST)</h3>
    </div>
    <Badge variant="primary" size="xs">{scopedLists.length} LISTS</Badge>
  </div>

  <div class="lists-body">
    <form class="add-form" onsubmit={handleAdd}>
      <div class="form-grid">
        <input
          type="text"
          placeholder="Watchlist label (e.g. Trakt Sci-Fi)"
          aria-label="Watchlist label"
          bind:value={name}
        />
        <select aria-label="Watchlist provider" bind:value={kind}>
          <option value="tmdb">TMDB List</option>
          <option value="trakt">Trakt Public List</option>
          <option value="mdblist">MDBList JSON</option>
        </select>
        <input
          type="text"
          class="wide-ref"
          placeholder={refPlaceholder(kind)}
          aria-label="Watchlist ID or URL"
          bind:value={listRef}
        />
        {#if kind === 'trakt' || kind === 'mdblist'}
          <input
            type="password"
            class="key-input"
            placeholder={keyPlaceholder(kind)}
            aria-label={kind === 'trakt' ? 'Trakt Client ID' : 'MDBList API key'}
            autocomplete="off"
            bind:value={apiKey}
          />
        {/if}
      </div>

      <div class="form-actions">
        <label class="check-inline">
          <input type="checkbox" bind:checked={searchOnAdd} />
          <span>Auto-search releases on add</span>
        </label>
        <Button type="submit" variant="primary" size="sm" icon="add" loading={creating}>
          Add Watchlist
        </Button>
      </div>
    </form>

    {#if loading}
      <p class="lists-empty">Loading external watchlists...</p>
    {:else if scopedLists.length === 0}
      <p class="lists-empty">
        No external {mediaScope === 'movie' ? 'movie' : 'TV series'} watchlists configured yet.
      </p>
    {:else}
      <div class="list-rows">
        {#each scopedLists as item (item.id)}
          <div class="list-row">
            <div class="list-meta">
              <div class="list-top">
                <strong>{item.name}</strong>
                <Badge variant="info" size="xs">{item.kind.toUpperCase()}</Badge>
                {#if item.has_api_key}
                  <Badge variant="success" size="xs">KEY SET</Badge>
                {/if}
                {#if item.last_synced_at}
                  <span class="sync-note">+{item.last_sync_count} last sync</span>
                {/if}
              </div>
              <code class="list-ref">{item.list_ref}</code>
              {#if item.last_error}
                <span class="list-err">{item.last_error}</span>
              {/if}
            </div>
            <div class="list-btns">
              <Button
                variant="ghost"
                size="sm"
                icon="sync"
                loading={Boolean(syncingIds[item.id])}
                onclick={() => void handleSyncNow(item)}
              >
                Sync Now
              </Button>
              <Button
                variant="danger"
                size="sm"
                icon="delete"
                onclick={() => void handleDelete(item)}
              >
                Remove
              </Button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</section>

<style>
  .lists-card {
    margin-top: var(--cui-space-md);
  }

  .lists-head {
    justify-content: space-between;
  }

  .head-left {
    display: flex;
    align-items: center;
    gap: 0.55rem;
  }

  .lists-body {
    position: relative;
    z-index: 1;
    padding: 1rem 1.15rem;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .add-form {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  .form-grid {
    display: grid;
    grid-template-columns: minmax(160px, 1fr) 170px minmax(220px, 2fr);
    gap: 0.5rem;
  }

  .form-grid input,
  .form-grid select {
    height: 38px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: 0.78rem;
  }

  .form-grid .key-input {
    grid-column: 1 / -1;
  }

  @media (max-width: 680px) {
    .form-grid {
      grid-template-columns: 1fr;
    }
  }

  .form-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.6rem;
  }

  .check-inline {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.76rem;
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .list-rows {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding-top: 0.45rem;
    border-top: 1px solid var(--cui-glass-border);
  }

  .list-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.65rem;
    padding: 0.65rem 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .list-meta {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .list-top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.45rem;
    font-size: 0.82rem;
    color: var(--cui-text-primary);
  }

  .sync-note {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-secondary);
  }

  .list-ref {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    word-break: break-all;
  }

  .list-err {
    font-size: 0.7rem;
    color: var(--cui-danger);
  }

  .list-btns {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .lists-empty {
    margin: 0;
    font-size: 0.76rem;
    color: var(--cui-text-tertiary);
  }

  @media (max-width: 768px) {
    .form-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
