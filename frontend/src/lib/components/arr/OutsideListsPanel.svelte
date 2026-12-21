<script lang="ts">
  /**
   * Authentic Sonarr/Radarr Import Lists (Watchlist Auto-Sync) Tile Grid + Modal Editor
   * (`OutsideListsPanel.svelte`).
   * Renders each connected TMDB / Trakt / MDBList watchlist as a clickable tile with
   * provider badge, target folder/profile pills, and sync timestamp, followed by a
   * `+` Add Import List tile. Clicking a tile opens a `<Modal>` with `Delete` on the left,
   * and `Sync Now`, `Cancel`, `Save` on the right.
   */
  import { onMount } from 'svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import {
    createOutsideList,
    deleteOutsideList,
    fetchOutsideLists,
    syncOutsideListNow,
    updateOutsideList,
  } from '$lib/api/p0';
  import type { OutsideListDto } from '$lib/api/generated/OutsideListDto';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';
  import type { RootFolderDto } from '$lib/api/generated/RootFolderDto';
  import { toasts } from '$lib/stores/toasts';
  import { formatExactTimestamp, formatRelativeTime } from './arrOpsHelpers';

  interface Props {
    mediaScope: 'movie' | 'series';
    rootFolders: RootFolderDto[];
    profiles: QualityProfileDto[];
  }

  let { mediaScope, rootFolders, profiles }: Props = $props();

  type ListProviderKind = 'tmdb' | 'trakt' | 'mdblist';

  const PROVIDER_GUIDES: Record<
    ListProviderKind,
    {
      title: string;
      shortTag: string;
      placeholder: string;
      exampleValue: string;
      helper: string;
      keyLabel?: string;
      keyPlaceholder?: string;
    }
  > = {
    tmdb: {
      title: 'TMDB Public List',
      shortTag: 'TMDB',
      placeholder: 'TMDB List ID (e.g. 8291401) or https://www.themoviedb.org/list/8291401',
      exampleValue: '8291401',
      helper:
        'Paste any public TMDB list ID or URL. Uses your TMDB Metadata key configured in Settings.',
    },
    trakt: {
      title: 'Trakt Watchlist / Custom List',
      shortTag: 'Trakt',
      placeholder: 'users/username/watchlist or users/username/lists/cyberpunk',
      exampleValue: 'users/demo/lists/cyberpunk',
      helper:
        'Paste a Trakt watchlist path or URL. Add your Trakt App Client ID (stored encrypted).',
      keyLabel: 'Trakt Client ID',
      keyPlaceholder: 'Trakt Client ID (from trakt.tv/oauth/applications)',
    },
    mdblist: {
      title: 'MDBList Curated List',
      shortTag: 'MDBList',
      placeholder: 'username/list-slug or https://mdblist.com/lists/user/list/json',
      exampleValue: 'garycrawfordgc/latest-tv-shows',
      helper:
        'Paste any public MDBList `user/slug` or JSON URL. Add an optional MDBList API key for private lists.',
      keyLabel: 'MDBList API key',
      keyPlaceholder: 'Optional MDBList API key (for private lists)',
    },
  };

  const SYNC_INTERVAL_OPTIONS: readonly { hours: number; label: string }[] = [
    { hours: 6, label: 'Every 6 hours' },
    { hours: 12, label: 'Every 12 hours' },
    { hours: 24, label: 'Once daily (24h)' },
    { hours: 72, label: 'Every 3 days' },
    { hours: 168, label: 'Weekly' },
  ];

  let modalOpen = $state(false);
  let lists = $state<OutsideListDto[]>([]);
  let loading = $state(true);
  let saving = $state(false);
  let deleting = $state(false);
  let confirmingDelete = $state(false);
  let syncingIds = $state<Record<number, boolean>>({});
  let editingId = $state<number | null>(null);
  let formError = $state('');
  let formNotice = $state('');

  const PROVIDER_ORDER: readonly ListProviderKind[] = ['tmdb', 'trakt', 'mdblist'];

  let name = $state('');
  let kind = $state<ListProviderKind>('tmdb');
  let listRef = $state('');
  let apiKey = $state('');
  let enabled = $state(true);
  let rootFolderId = $state<number>(0);
  let qualityProfileId = $state<number>(0);
  let syncIntervalHours = $state<number>(6);
  let autoMonitor = $state(false);
  let searchOnAdd = $state(false);

  $effect(() => {
    if (rootFolders.length > 0 && !rootFolders.some((f) => f.id === rootFolderId)) {
      rootFolderId = rootFolders[0]!.id;
    }
    if (profiles.length > 0 && !profiles.some((p) => p.id === qualityProfileId)) {
      qualityProfileId = profiles[0]!.id;
    }
  });

  const scopedLists = $derived(lists.filter((l) => l.media_kind === mediaScope));
  const activeGuide = $derived(PROVIDER_GUIDES[kind]);

  function normalizeKind(raw: string): ListProviderKind {
    const low = raw.toLowerCase();
    if (low.startsWith('trakt')) return 'trakt';
    if (low.startsWith('mdb')) return 'mdblist';
    return 'tmdb';
  }

  function folderLabelFor(id: number): string {
    return rootFolders.find((f) => f.id === id)?.path ?? 'Default Folder';
  }

  function profileLabelFor(id: number): string {
    return profiles.find((p) => p.id === id)?.name ?? 'Default Profile';
  }

  function intervalLabelFor(hours: number): string {
    return SYNC_INTERVAL_OPTIONS.find((o) => o.hours === hours)?.label ?? `Every ${hours}h`;
  }

  function openAddModal(): void {
    editingId = null;
    name = '';
    kind = 'tmdb';
    listRef = '';
    apiKey = '';
    enabled = true;
    syncIntervalHours = 6;
    autoMonitor = false;
    searchOnAdd = false;
    confirmingDelete = false;
    formError = '';
    formNotice = '';
    modalOpen = true;
  }

  function openEditModal(item: OutsideListDto): void {
    editingId = item.id;
    name = item.name;
    kind = normalizeKind(item.kind);
    listRef = item.list_ref;
    apiKey = '';
    enabled = item.enabled;
    rootFolderId = item.root_folder_id || (rootFolders[0]?.id ?? 1);
    qualityProfileId = item.quality_profile_id || (profiles[0]?.id ?? 1);
    syncIntervalHours = item.sync_interval_hours || 6;
    autoMonitor = item.monitor_scope !== 'none';
    searchOnAdd = item.search_on_add;
    confirmingDelete = false;
    formError = '';
    formNotice = '';
    modalOpen = true;
  }

  function closeModal(): void {
    if (saving || deleting) return;
    modalOpen = false;
    editingId = null;
    confirmingDelete = false;
    formError = '';
    formNotice = '';
  }

  function handleProviderKeydown(event: KeyboardEvent): void {
    if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)) {
      return;
    }
    event.preventDefault();
    const curIdx = PROVIDER_ORDER.indexOf(kind);
    const nextIdx =
      event.key === 'Home'
        ? 0
        : event.key === 'End'
          ? PROVIDER_ORDER.length - 1
          : event.key === 'ArrowLeft' || event.key === 'ArrowUp'
            ? (curIdx - 1 + PROVIDER_ORDER.length) % PROVIDER_ORDER.length
            : (curIdx + 1) % PROVIDER_ORDER.length;
    const nextKind = PROVIDER_ORDER[nextIdx]!;
    kind = nextKind;
    queueMicrotask(() => {
      document.getElementById(`watchlist-provider-radio-${nextKind}`)?.focus();
    });
  }

  async function loadLists(): Promise<void> {
    loading = true;
    try {
      lists = await fetchOutsideLists();
    } catch {
      lists = [];
    } finally {
      loading = false;
    }
  }

  async function saveWatchlist(): Promise<void> {
    formError = '';
    formNotice = '';
    if (!name.trim() || !listRef.trim()) {
      formError = 'Enter both a watchlist label and a TMDB, Trakt, or MDBList ID/URL.';
      toasts.error(formError);
      return;
    }
    saving = true;
    const payload = {
      name: name.trim(),
      kind,
      list_ref: listRef.trim(),
      media_kind: mediaScope,
      root_folder_id: rootFolderId || (rootFolders[0]?.id ?? 1),
      quality_profile_id: qualityProfileId || (profiles[0]?.id ?? 1),
      monitor_scope: autoMonitor ? 'all' : 'none',
      search_on_add: searchOnAdd,
      sync_interval_hours: syncIntervalHours,
      enabled,
      ...(apiKey.trim() ? { api_key: apiKey.trim() } : {}),
    };
    try {
      if (editingId !== null) {
        const updated = await updateOutsideList(editingId, payload);
        lists = lists.map((l) => (l.id === updated.id ? updated : l));
        toasts.success(`Updated watchlist "${updated.name}".`);
      } else {
        const created = await createOutsideList(payload);
        lists = [...lists, created];
        toasts.success(`Watchlist "${created.name}" connected.`);
      }
      modalOpen = false;
      editingId = null;
    } catch (err) {
      formError = err instanceof Error ? err.message : 'Could not save watchlist.';
      toasts.error(formError);
    } finally {
      saving = false;
    }
  }

  async function handleSyncNow(item: OutsideListDto): Promise<void> {
    syncingIds = { ...syncingIds, [item.id]: true };
    if (modalOpen && editingId === item.id) {
      formError = '';
      formNotice = '';
    }
    try {
      const res = await syncOutsideListNow(item.id);
      lists = lists.map((l) => (l.id === item.id ? res.list : l));
      const msg = `${item.name}: ${res.newly_added} added, ${res.already_present} already in library.`;
      if (modalOpen && editingId === item.id) formNotice = msg;
      toasts.success(msg);
    } catch (err) {
      const msg = err instanceof Error ? err.message : `Sync failed for "${item.name}".`;
      if (modalOpen && editingId === item.id) formError = msg;
      toasts.error(msg);
      void loadLists();
    } finally {
      syncingIds = { ...syncingIds, [item.id]: false };
    }
  }

  async function handleDeleteCurrent(): Promise<void> {
    if (editingId === null) return;
    const item = lists.find((l) => l.id === editingId);
    deleting = true;
    formError = '';
    try {
      await deleteOutsideList(editingId);
      lists = lists.filter((l) => l.id !== editingId);
      toasts.success(`Removed watchlist "${item?.name ?? 'list'}".`);
      confirmingDelete = false;
      modalOpen = false;
      editingId = null;
    } catch (err) {
      confirmingDelete = false;
      formError = err instanceof Error ? err.message : 'Could not delete watchlist.';
      toasts.error(formError);
    } finally {
      deleting = false;
    }
  }

  onMount(() => {
    void loadLists();
  });
</script>

<div class="lists-card arr-tile-grid" role="list" aria-label="Configured import lists">
  {#each scopedLists as item (item.id)}
    <div class="arr-tile" class:is-paused={!item.enabled} role="listitem">
      <button
        type="button"
        class="tile-hit"
        aria-label={`Edit import list ${item.name}`}
        onclick={() => openEditModal(item)}
      >
        <div class="tile-top">
          <strong class="tile-name">{item.name}</strong>
          <div class="tile-badges">
            <Badge variant="info" size="xs">{item.kind.toUpperCase()}</Badge>
            <Badge variant={item.enabled ? 'success' : 'grey'} size="xs">
              {item.enabled ? 'Auto-Add' : 'Paused'}
            </Badge>
          </div>
        </div>

        <code class="tile-ref">{item.list_ref}</code>

        <div class="route-pills">
          <span class="mini-pill">{profileLabelFor(item.quality_profile_id)}</span>
          <span class="mini-pill">{folderLabelFor(item.root_folder_id)}</span>
          <span class="mini-pill">{intervalLabelFor(item.sync_interval_hours)}</span>
          {#if item.has_api_key}
            <span class="mini-pill key">KEY SET</span>
          {/if}
        </div>
      </button>

      <div class="tile-subbar">
        <span
          class="sync-status"
          class:has-err={Boolean(item.last_error)}
          title={item.last_error || formatExactTimestamp(item.last_synced_at)}
        >
          {#if item.last_error}
            Sync error
          {:else if item.last_synced_at}
            Synced {formatRelativeTime(item.last_synced_at)} (+{item.last_sync_count})
          {:else}
            Not synced yet
          {/if}
        </span>

        <button
          type="button"
          class="quick-sync-btn"
          disabled={Boolean(syncingIds[item.id])}
          aria-label={`Sync ${item.name} now`}
          onclick={() => void handleSyncNow(item)}
        >
          <span class="material-icons" aria-hidden="true">sync</span>
          <span>{syncingIds[item.id] ? 'Syncing…' : 'Sync'}</span>
        </button>
      </div>
    </div>
  {/each}

  <button
    type="button"
    class="arr-add-tile"
    disabled={loading}
    aria-label="Add import list (TMDB, Trakt, or MDBList)"
    onclick={openAddModal}
  >
    <span class="material-icons add-plus" aria-hidden="true">add</span>
    <strong>Add Import List</strong>
    <span class="add-hint">TMDB · Trakt · MDBList Auto-Sync</span>
  </button>
</div>

<Modal
  open={modalOpen}
  onClose={closeModal}
  maxWidth="680px"
  accent="var(--cui-primary)"
  ariaLabel={editingId === null ? 'Add Import List' : `Edit Import List - ${name}`}
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="material-icons modal-icon" aria-hidden="true">playlist_add</span>
          <h3>{editingId === null ? 'Add Import List' : `Edit Import List - ${name}`}</h3>
          <Badge
            variant="primary"
            size="xs"
            text={mediaScope === 'movie' ? 'MOVIES' : 'TV SERIES'}
          />
        </div>
        <p class="modal-sub">
          Automatically add bookmarked titles from TMDB, Trakt, or MDBList on a schedule.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close import list dialog"
        disabled={saving || deleting}
        onclick={closeModal}
      >
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
  {/snippet}

  <form
    class="add-form"
    onsubmit={(e) => {
      e.preventDefault();
      void saveWatchlist();
    }}
  >
    <div class="provider-tabs" role="radiogroup" aria-label="Watchlist provider">
      {#each PROVIDER_ORDER as pKey (pKey)}
        <button
          id={`watchlist-provider-radio-${pKey}`}
          type="button"
          role="radio"
          aria-checked={kind === pKey}
          tabindex={kind === pKey ? 0 : -1}
          class="provider-card-btn"
          class:active={kind === pKey}
          onclick={() => (kind = pKey)}
          onkeydown={handleProviderKeydown}
        >
          <strong>{PROVIDER_GUIDES[pKey].shortTag}</strong>
          <span>{PROVIDER_GUIDES[pKey].title}</span>
        </button>
      {/each}
    </div>

    <div class="form-grid">
      <label class="field-col">
        <span class="field-caption">NAME</span>
        <input
          type="text"
          placeholder="e.g. Trakt Sci-Fi Picks"
          aria-label="Watchlist label"
          bind:value={name}
          required
        />
      </label>

      <label class="field-col">
        <span class="field-caption">LIST URL OR ID</span>
        <input
          type="text"
          placeholder={activeGuide.placeholder}
          aria-label="Watchlist ID or URL"
          bind:value={listRef}
          required
        />
      </label>

      {#if activeGuide.keyLabel}
        <label class="field-col full-span">
          <span class="field-caption">
            {activeGuide.keyLabel.toUpperCase()}
            {editingId !== null ? '(LEAVE BLANK TO KEEP EXISTING)' : ''}
          </span>
          <input
            type="password"
            placeholder={activeGuide.keyPlaceholder}
            aria-label={activeGuide.keyLabel}
            autocomplete="off"
            bind:value={apiKey}
          />
        </label>
      {/if}
    </div>

    <div class="guide-strip">
      <span>{activeGuide.helper}</span>
      <button
        type="button"
        class="example-btn"
        onclick={() => {
          if (!listRef.trim()) listRef = activeGuide.exampleValue;
        }}
      >
        Example: <code>{activeGuide.exampleValue}</code>
      </button>
    </div>

    <div class="routing-grid">
      <label class="field-col">
        <span class="field-caption">ROOT FOLDER</span>
        <select aria-label="Target library folder" bind:value={rootFolderId}>
          {#if rootFolders.length === 0}
            <option value={0}>Default Library Folder</option>
          {:else}
            {#each rootFolders as folder (folder.id)}
              <option value={folder.id}>{folder.path}</option>
            {/each}
          {/if}
        </select>
      </label>

      <label class="field-col">
        <span class="field-caption">QUALITY PROFILE</span>
        <select aria-label="Target quality profile" bind:value={qualityProfileId}>
          {#if profiles.length === 0}
            <option value={0}>Default Quality Profile</option>
          {:else}
            {#each profiles as prof (prof.id)}
              <option value={prof.id}>{prof.name}</option>
            {/each}
          {/if}
        </select>
      </label>

      <label class="field-col">
        <span class="field-caption">REFRESH INTERVAL</span>
        <select aria-label="Watchlist sync schedule" bind:value={syncIntervalHours}>
          {#each SYNC_INTERVAL_OPTIONS as opt (opt.hours)}
            <option value={opt.hours}>{opt.label}</option>
          {/each}
        </select>
      </label>
    </div>

    <div class="toggles-group">
      <label class="check-inline">
        <input type="checkbox" bind:checked={enabled} />
        <span>Enable Automatic Add</span>
      </label>
      <label class="check-inline">
        <input type="checkbox" bind:checked={autoMonitor} />
        <span>Monitor Added Titles</span>
      </label>
      <label class="check-inline">
        <input type="checkbox" bind:checked={searchOnAdd} />
        <span>Search on Add</span>
      </label>
    </div>

    {#if formError}
      <div class="modal-notice is-error" role="alert">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <span>{formError}</span>
      </div>
    {:else if formNotice}
      <div class="modal-notice is-ok" role="status">
        <span class="material-icons" aria-hidden="true">check_circle</span>
        <span>{formNotice}</span>
      </div>
    {/if}
  </form>

  {#snippet footer()}
    {@const editingItem = editingId !== null ? lists.find((l) => l.id === editingId) : undefined}
    <div class="arr-modal-footer">
      <div class="footer-left">
        {#if editingId !== null}
          {#if confirmingDelete}
            <Button
              variant="danger"
              size="sm"
              icon="delete_forever"
              loading={deleting}
              disabled={saving}
              onclick={() => void handleDeleteCurrent()}
            >
              Confirm Delete
            </Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={saving || deleting}
              onclick={() => (confirmingDelete = false)}
            >
              Keep
            </Button>
          {:else}
            <Button
              variant="danger"
              size="sm"
              icon="delete_outline"
              disabled={saving || deleting}
              onclick={() => (confirmingDelete = true)}
            >
              Delete
            </Button>
          {/if}
        {/if}
      </div>
      <div class="footer-right">
        {#if editingItem}
          <Button
            variant="secondary"
            size="sm"
            icon="sync"
            loading={Boolean(syncingIds[editingItem.id])}
            disabled={saving || deleting}
            onclick={() => void handleSyncNow(editingItem)}
          >
            Sync Now
          </Button>
        {/if}
        <Button variant="ghost" size="sm" disabled={saving || deleting} onclick={closeModal}>
          Cancel
        </Button>
        <Button
          variant="primary"
          size="sm"
          icon="save"
          loading={saving}
          disabled={deleting}
          onclick={() => void saveWatchlist()}
        >
          Save
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .arr-tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 265px), 1fr));
    gap: var(--cui-space-sm);
  }

  .arr-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-height: 142px;
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-card, 12px);
    overflow: hidden;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-tile:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 50%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-glass));
  }

  .arr-tile.is-paused {
    opacity: 0.76;
  }

  .tile-hit {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.45rem;
    padding: 0.85rem 1rem 0.6rem;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: start;
    cursor: pointer;
    min-width: 0;
  }

  .tile-hit:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
    box-shadow: none;
  }

  .tile-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .tile-badges {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .tile-name {
    font-family: var(--cui-font-heading);
    font-size: 0.92rem;
    color: var(--cui-text-primary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tile-ref {
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .route-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .mini-pill {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 1px 6px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    color: var(--cui-text-tertiary);
  }

  .mini-pill.key {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, var(--cui-glass-border));
  }

  .tile-subbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 0.36rem 0.85rem;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 68%, transparent);
  }

  .sync-status {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    color: var(--cui-text-tertiary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sync-status.has-err {
    color: var(--cui-danger);
  }

  .quick-sync-btn {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    gap: 3px;
    padding: 2px 8px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 700;
    cursor: pointer;
    flex-shrink: 0;
  }

  .quick-sync-btn:hover:not(:disabled) {
    border-color: var(--cui-primary);
  }

  .quick-sync-btn .material-icons {
    font-size: 0.85rem;
  }

  .arr-add-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-height: 142px;
    padding: var(--cui-space-md);
    border-radius: var(--cui-radius-card, 12px);
    border: 1px dashed color-mix(in srgb, var(--cui-primary) 34%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-2) 55%, transparent);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .arr-add-tile:hover:not(:disabled) {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
  }

  .add-plus {
    font-size: 1.7rem;
    color: var(--cui-primary);
  }

  .arr-add-tile strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .add-hint {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
  }

  /* ── Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-title-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }

  .modal-title-line h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .add-form {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .provider-tabs {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .provider-card-btn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: 0.55rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    text-align: start;
    cursor: pointer;
  }

  .provider-card-btn strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
  }

  .provider-card-btn span {
    font-size: 0.68rem;
    color: var(--cui-text-tertiary);
  }

  .provider-card-btn.active {
    border-color: var(--cui-glass-border-active);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
  }

  .provider-card-btn.active strong {
    color: var(--cui-primary);
  }

  .form-grid {
    display: grid;
    grid-template-columns: minmax(150px, 1fr) minmax(200px, 1.5fr);
    gap: var(--cui-space-sm);
  }

  .routing-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(175px, 1fr));
    gap: var(--cui-space-sm);
  }

  .field-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .field-col.full-span {
    grid-column: 1 / -1;
  }

  .field-caption {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .field-col input,
  .field-col select {
    min-height: 40px;
    padding: 0 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: var(--cui-text-xs);
    min-width: 0;
  }

  .field-col select option {
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
  }

  .guide-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: 6px 10px;
    border-radius: var(--cui-radius-sm);
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .example-btn {
    padding: 3px 8px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-primary);
    font-size: 0.68rem;
    cursor: pointer;
  }

  .example-btn code {
    font-family: var(--cui-font-mono);
  }

  .toggles-group {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-md);
  }

  .check-inline {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .check-inline input {
    width: 18px;
    height: 18px;
    flex-shrink: 0;
    accent-color: var(--cui-primary);
  }

  .modal-notice {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-sm);
    font-size: var(--cui-text-xs);
  }

  .modal-notice .material-icons {
    font-size: 1rem;
    flex-shrink: 0;
  }

  .modal-notice.is-error {
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .modal-notice.is-ok {
    background: color-mix(in srgb, var(--cui-secondary) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .arr-modal-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-sm);
    width: 100%;
  }

  .footer-left,
  .footer-right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  @media (max-width: 640px) {
    .provider-tabs,
    .form-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .arr-tile,
    .arr-add-tile {
      transition: none;
    }
  }
</style>
