<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteDate } from 'svelte/reactivity';
  import { get as getStore } from 'svelte/store';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import type { SettingsTabId } from '$lib/components/settings/settingsTabs';
  import { api } from '$lib/api/client';
  import { ApiError } from '$lib/api/errors';
  import type { AddFolderSourceRequest } from '$lib/api/generated/AddFolderSourceRequest';
  import type { FolderSourceDto } from '$lib/api/generated/FolderSourceDto';
  import type { FolderSourceListDto } from '$lib/api/generated/FolderSourceListDto';
  import type { SyncStatusDto } from '$lib/api/generated/SyncStatusDto';
  import {
    systemStore,
    prowlarrSettings,
    importedFolderSources,
    integrationStatusKind,
    integrationStatusLabel,
    type IntegrationStatusState,
    type ProwlarrSettings,
  } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import StremioAddonsSettings from '$lib/components/settings/StremioAddonsSettings.svelte';

  interface ImportFolderSourcesPayload {
    content?: string;
    use_bundled_default?: boolean;
  }

  interface ImportFolderSourcesResult {
    added: number;
    skipped: number;
    invalid: number;
    total: number;
  }

  interface Props {
    integrationStatusValue: IntegrationStatusState;
    folderImportedSourceCountValue?: number;
    savedFolderSourceUrl?: string;
  }

  let {
    integrationStatusValue,
    folderImportedSourceCountValue = 0,
    savedFolderSourceUrl = '',
  }: Props = $props();

  const INITIAL_VISIBLE_SOURCES = 50;
  const VISIBLE_STEP = 100;
  const MAX_TXT_FILE_BYTES = 2 * 1024 * 1024;

  // ── Modal state ──
  let showFshareModal = $state(false);
  let showProwlarrModal = $state(false);

  // ── Prowlarr connection state ──
  let prowlarrUrl = $state('http://localhost:9696');
  let prowlarrApiKey = $state('');
  let savedProwlarrUrl = $state('');
  let savedProwlarrApiKey = $state('');
  let prowlarrChangedElsewhere = $state(false);
  let testingProwlarr = $state(false);
  let savingProwlarr = $state(false);
  let prowlarrHydrated = $state(false);
  let prowlarrFeedback = $state('');
  let prowlarrError = $state('');

  $effect(() => {
    const p = $prowlarrSettings;
    if (!prowlarrHydrated) {
      prowlarrUrl = savedProwlarrUrl = p.url;
      prowlarrApiKey = savedProwlarrApiKey = p.api_key;
      prowlarrHydrated = true;
      return;
    }
    if (p.url !== savedProwlarrUrl || p.api_key !== savedProwlarrApiKey) {
      if (prowlarrUrl !== savedProwlarrUrl || prowlarrApiKey !== savedProwlarrApiKey) {
        prowlarrChangedElsewhere = true;
      } else {
        prowlarrUrl = savedProwlarrUrl = p.url;
        prowlarrApiKey = savedProwlarrApiKey = p.api_key;
      }
    }
  });

  function resetProwlarrForm(settings: ProwlarrSettings = getStore(prowlarrSettings)) {
    prowlarrUrl = savedProwlarrUrl = settings.url;
    prowlarrApiKey = savedProwlarrApiKey = settings.api_key;
    prowlarrChangedElsewhere = false;
  }

  function openProwlarrEditor() {
    resetProwlarrForm();
    prowlarrFeedback = '';
    prowlarrError = '';
    showProwlarrModal = true;
  }

  async function testProwlarr() {
    testingProwlarr = true;
    prowlarrFeedback = '';
    prowlarrError = '';
    const result = await systemStore.testProwlarrConnection({
      enabled: true,
      url: prowlarrUrl,
      api_key: prowlarrApiKey,
      limit: 50,
    });
    const message = result.message || (result.success ? 'Prowlarr connected.' : 'Prowlarr failed.');
    if (result.success) {
      prowlarrFeedback = message;
      toasts.success(message);
    } else {
      prowlarrError = message;
      toasts.error(message);
    }
    testingProwlarr = false;
  }

  async function saveProwlarr() {
    savingProwlarr = true;
    prowlarrFeedback = '';
    prowlarrError = '';
    const result = await systemStore.saveProwlarrSettings({
      enabled: true,
      url: prowlarrUrl,
      api_key: prowlarrApiKey,
      limit: 50,
    });
    savingProwlarr = false;
    const message =
      result.message || (result.success ? 'Prowlarr settings saved.' : 'Failed to save Prowlarr.');
    if (result.success) {
      resetProwlarrForm();
      showProwlarrModal = false;
      toasts.success(message);
    } else {
      prowlarrError = message;
      toasts.error(message);
    }
  }

  // ── Fshare Catalog Sources & Sync state ──
  let sources = $state<FolderSourceDto[]>([]);
  let syncStatus = $state<SyncStatusDto | null>(null);
  let loadingCatalog = $state(false);
  let catalogHydrated = $state(false);

  let singleUrl = $state('');
  let addingSingle = $state(false);

  let bulkContent = $state('');
  let stagedFileName = $state('');
  let sourceFileInput = $state<HTMLInputElement | undefined>(undefined);
  let importingBulk = $state(false);
  let loadingBundled = $state(false);

  let startingSync = $state(false);
  let deletingSourceId = $state<string | null>(null);

  let filterQuery = $state('');
  let visibleCount = $state(INITIAL_VISIBLE_SOURCES);

  let catalogNotice = $state('');
  let catalogNoticeKind = $state<'ok' | 'error' | ''>('');

  let filteredSources = $derived.by(() => {
    const q = filterQuery.trim().toLowerCase();
    if (!q) return sources;
    return sources.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        item.code.toLowerCase().includes(q) ||
        item.url.toLowerCase().includes(q),
    );
  });

  let visibleSources = $derived(filteredSources.slice(0, visibleCount));
  let displayedFolderCount = $derived(
    catalogHydrated ? sources.length : folderImportedSourceCountValue,
  );
  let singleUrlPlaceholder = $derived(
    savedFolderSourceUrl.trim() || 'https://www.fshare.vn/folder/...',
  );

  let indexedItemCount = $derived(Number(syncStatus?.total_items ?? 0));
  let syncStateLabel = $derived.by(() => {
    const raw = syncStatus?.status ?? 'idle';
    if (raw === 'syncing') return 'SYNCING';
    if (raw === 'failed') return 'FAILED';
    return 'IDLE';
  });

  let syncBadgeVariant = $derived.by(() => {
    const raw = syncStatus?.status ?? 'idle';
    if (raw === 'syncing') return 'primary' as const;
    if (raw === 'failed') return 'danger' as const;
    return displayedFolderCount > 0 ? ('success' as const) : ('grey' as const);
  });

  let formattedLastSync = $derived.by(() => {
    const raw = syncStatus?.last_sync;
    if (raw === null || raw === undefined) return 'Never synced';
    const secs = Number(raw);
    if (!Number.isFinite(secs) || secs <= 0) return 'Never synced';
    return new SvelteDate(secs * 1000).toLocaleString([], {
      month: 'short',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
    });
  });

  let prowlarrStatusState = $derived(
    integrationStatusKind(integrationStatusValue.prowlarr, testingProwlarr || savingProwlarr),
  );
  let prowlarrStatusText = $derived(
    integrationStatusLabel(integrationStatusValue.prowlarr, testingProwlarr || savingProwlarr),
  );

  function singleLineText(raw: string): string {
    return raw.replace(/\s+/g, ' ').trim();
  }

  function setCatalogFeedback(message: string, isError = false, showToast = false) {
    catalogNotice = message;
    catalogNoticeKind = isError ? 'error' : 'ok';
    if (showToast) {
      if (isError) toasts.error(message);
      else toasts.success(message);
    }
  }

  function errorMessageOf(err: unknown, fallback: string): string {
    if (err instanceof ApiError) return err.message || fallback;
    if (err instanceof Error) return err.message || fallback;
    return fallback;
  }

  async function loadCatalogState() {
    loadingCatalog = true;
    try {
      const [sourceList, status] = await Promise.all([
        api.get<FolderSourceListDto>('/api/catalog/sources'),
        api.get<SyncStatusDto>('/api/catalog/sync-status'),
      ]);
      sources = sourceList.sources;
      syncStatus = status;
      catalogHydrated = true;
      importedFolderSources.set(sourceList.sources.length);
    } catch (err) {
      setCatalogFeedback(errorMessageOf(err, 'Unable to load Fshare catalog sources.'), true);
    } finally {
      loadingCatalog = false;
    }
  }

  async function addSingleSource() {
    const url = singleUrl.trim();
    if (!url) {
      setCatalogFeedback('Enter an Fshare folder URL to add.', true);
      return;
    }
    addingSingle = true;
    catalogNotice = '';
    try {
      const payload: AddFolderSourceRequest = {
        url,
        label: null,
      };
      const created = await api.post<FolderSourceDto>('/api/catalog/sources', payload);
      singleUrl = '';
      await loadCatalogState();
      setCatalogFeedback(`Added Fshare source ${created.label} (${created.code}).`, false, true);
    } catch (err) {
      setCatalogFeedback(
        errorMessageOf(err, 'Could not add Fshare folder source. Verify the URL format.'),
        true,
        true,
      );
    } finally {
      addingSingle = false;
    }
  }

  async function stageSourceFile(files: FileList | null | undefined) {
    const file = files?.[0];
    if (!file) return;
    if (!file.name.toLowerCase().endsWith('.txt')) {
      setCatalogFeedback('Choose a .txt folder list file.', true);
      return;
    }
    if (file.size === 0 || file.size > MAX_TXT_FILE_BYTES) {
      setCatalogFeedback('Folder list file must be between 1 byte and 2 MiB.', true);
      return;
    }
    bulkContent = await file.text();
    stagedFileName = file.name;
    setCatalogFeedback(`Staged ${file.name} — click Import .txt to apply.`, false);
    if (sourceFileInput) sourceFileInput.value = '';
  }

  function clearBulkInput() {
    bulkContent = '';
    stagedFileName = '';
    if (sourceFileInput) sourceFileInput.value = '';
  }

  async function importBulkSources() {
    const content = bulkContent.trim();
    if (!content) {
      setCatalogFeedback('Upload a .txt folder list first.', true);
      return;
    }
    importingBulk = true;
    catalogNotice = '';
    try {
      const payload: ImportFolderSourcesPayload = { content };
      const res = await api.post<ImportFolderSourcesResult>('/api/catalog/sources/import', payload);
      clearBulkInput();
      await loadCatalogState();
      setCatalogFeedback(
        `Imported ${res.added.toLocaleString()} added · ${res.skipped.toLocaleString()} skipped (${res.total.toLocaleString()} total folders).`,
        false,
        true,
      );
    } catch (err) {
      setCatalogFeedback(errorMessageOf(err, 'Bulk folder import failed.'), true, true);
    } finally {
      importingBulk = false;
    }
  }

  async function loadBundledFolderList() {
    loadingBundled = true;
    catalogNotice = '';
    try {
      const payload: ImportFolderSourcesPayload = { use_bundled_default: true };
      const res = await api.post<ImportFolderSourcesResult>('/api/catalog/sources/import', payload);
      await loadCatalogState();
      setCatalogFeedback(
        `Bundled list loaded: ${res.added.toLocaleString()} added · ${res.total.toLocaleString()} total folders.`,
        false,
        true,
      );
    } catch (err) {
      setCatalogFeedback(
        errorMessageOf(err, 'Bundled fshare_folder_list.txt could not be loaded.'),
        true,
        true,
      );
    } finally {
      loadingBundled = false;
    }
  }

  async function removeSource(source: FolderSourceDto) {
    deletingSourceId = source.source_id;
    try {
      await api.del(`/api/catalog/sources/${encodeURIComponent(source.source_id)}`);
      sources = sources.filter((item) => item.source_id !== source.source_id);
      importedFolderSources.set(sources.length);
      setCatalogFeedback(`Removed source ${source.label} (${source.code}).`, false, true);
    } catch (err) {
      setCatalogFeedback(errorMessageOf(err, `Failed to delete ${source.label}.`), true, true);
    } finally {
      deletingSourceId = null;
    }
  }

  async function triggerSyncNow() {
    startingSync = true;
    catalogNotice = '';
    try {
      await api.post<void>('/api/catalog/sync');
      await loadCatalogState();
      setCatalogFeedback('Catalog sync started in background.', false, true);
    } catch (err) {
      const msg = errorMessageOf(err, 'Failed to start catalog sync.');
      const alreadyRunning =
        (err instanceof ApiError && err.code === 'conflict') ||
        msg.toLowerCase().includes('already running');
      await loadCatalogState();
      if (alreadyRunning) {
        setCatalogFeedback('Catalog sync is already running.', false, true);
      } else {
        setCatalogFeedback(msg, true, true);
      }
    } finally {
      startingSync = false;
    }
  }

  onMount(() => {
    void loadCatalogState();
  });

  function jumpToSettingsTab(event: MouseEvent, targetTab: SettingsTabId) {
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey
    ) {
      return;
    }
    const currentHeader = getStore(pageHeader);
    if (currentHeader?.kind === 'tabs' && currentHeader.tabs.some((tab) => tab.id === targetTab)) {
      event.preventDefault();
      currentHeader.onSelect(targetTab);
    }
  }
</script>

<div class="sources-tab-shell">
  <div class="sibling-guide-banner" role="note">
    <div class="guide-copy">
      <span class="material-icons" aria-hidden="true">travel_explore</span>
      <span>
        <strong>Catalogs, Stremio Addons &amp; Prowlarr Bridge:</strong> Aggregated release catalogs and
        Debrid stream resolvers live here. Looking for 1-click built-in public trackers (Nyaa, 1337x,
        YTS, EZTV) or direct Torznab/RSS feeds?
      </span>
    </div>
    <a
      class="inline-tab-link"
      href={resolve('/settings?tab=indexers' as '/settings')}
      onclick={(event) => jumpToSettingsTab(event, 'indexers')}
    >
      <span>Switch to Indexers</span>
      <span class="material-icons" aria-hidden="true">arrow_forward</span>
    </a>
  </div>

  <!-- Functional Cluster 1: Catalogs & Multi-Indexer Bridges -->
  <section class="cluster-section" aria-labelledby="cluster-bridges-heading">
    <header class="cluster-header">
      <div class="cluster-title-row">
        <h3 id="cluster-bridges-heading">Catalogs &amp; Multi-Indexer Bridges</h3>
        <Badge variant="primary" text="Fshare Offline FTS · Prowlarr Sync" size="xs" />
      </div>
    </header>

    <div class="bridges-tile-grid">
      <!-- Tile 1: Fshare Catalog Sources -->
      <article class="bento-card bridge-tile fshare-tile" aria-labelledby="source-fshare-title">
        <div class="tile-top">
          <div class="tile-identity">
            <img class="tile-logo" src="/images/logo_fshare.png" alt="" />
            <div>
              <h4 id="source-fshare-title">Fshare Catalog Sources</h4>
              <p class="tile-sub">Curated Vietnamese &amp; 4K Fshare folder full-text index</p>
            </div>
          </div>
          <div class="tile-top-right">
            <Badge
              variant={syncBadgeVariant}
              text={syncStateLabel}
              size="xs"
              noDot={syncBadgeVariant === 'grey'}
            />
            <button
              type="button"
              class="icon-refresh-btn"
              title="Refresh catalog status"
              aria-label="Refresh catalog status and folder list"
              disabled={loadingCatalog}
              onclick={loadCatalogState}
            >
              <span class="material-icons" class:spinning={loadingCatalog} aria-hidden="true">
                refresh
              </span>
            </button>
          </div>
        </div>

        <div class="pill-strip" role="status" aria-live="polite">
          <span class="metric-pill">
            <span class="pill-key">Folders</span>
            <strong>{displayedFolderCount.toLocaleString()}</strong>
          </span>
          <span class="metric-pill">
            <span class="pill-key">Indexed</span>
            <strong>{indexedItemCount.toLocaleString()}</strong>
          </span>
          <span class="metric-pill">
            <span class="pill-key">Last Sync</span>
            <strong>{formattedLastSync}</strong>
          </span>
        </div>

        {#if syncStatus?.last_error}
          <div class="tile-error-bar" role="alert" title={syncStatus.last_error}>
            <span class="material-icons" aria-hidden="true">error_outline</span>
            <span>{singleLineText(syncStatus.last_error)}</span>
          </div>
        {/if}

        <div class="tile-footer">
          <Button
            size="sm"
            variant="ghost"
            icon="sync"
            loading={startingSync}
            disabled={startingSync || syncStatus?.status === 'syncing'}
            onclick={triggerSyncNow}
          >
            {syncStatus?.status === 'syncing' ? 'Syncing…' : 'Sync Catalog'}
          </Button>
          <Button
            size="sm"
            variant="secondary"
            icon="folder_special"
            onclick={() => {
              showFshareModal = true;
            }}
          >
            Manage Folders ({displayedFolderCount.toLocaleString()})
          </Button>
        </div>
      </article>

      <!-- Tile 2: Prowlarr Multi-Indexer Sync -->
      <article class="bento-card bridge-tile prowlarr-tile" aria-labelledby="source-prowlarr-title">
        <div class="tile-top">
          <div class="tile-identity">
            <img class="tile-logo" src="/images/integrations/prowlarr.svg" alt="" />
            <div>
              <h4 id="source-prowlarr-title">Prowlarr Multi-Indexer Bridge</h4>
              <p class="tile-sub">Search all external Prowlarr indexers in one pass</p>
            </div>
          </div>
          <span
            class="prowlarr-status-pill"
            class:connected={prowlarrStatusState === 'connected'}
            class:unreachable={prowlarrStatusState === 'unreachable'}
            role="status"
            aria-label={`Prowlarr: ${prowlarrStatusText}`}
          >
            <span class="status-dot" aria-hidden="true"></span>
            <span>{prowlarrStatusText}</span>
          </span>
        </div>

        <div class="pill-strip">
          <span class="metric-pill mono-pill" title={savedProwlarrUrl || prowlarrUrl}>
            <span class="pill-key">Host</span>
            <strong>{savedProwlarrUrl || prowlarrUrl || 'http://localhost:9696'}</strong>
          </span>
          <span class="metric-pill">
            <span class="pill-key">Auth</span>
            <strong>{savedProwlarrApiKey ? 'API Key Set' : 'Key Not Set'}</strong>
          </span>
        </div>

        <div class="tile-footer">
          {#if savedProwlarrApiKey}
            <Button
              size="sm"
              variant="ghost"
              icon="network_check"
              loading={testingProwlarr}
              disabled={testingProwlarr || savingProwlarr}
              onclick={testProwlarr}
            >
              Test
            </Button>
          {/if}
          <Button size="sm" variant="secondary" icon="tune" onclick={openProwlarrEditor}>
            Configure
          </Button>
        </div>
      </article>
    </div>
  </section>

  <!-- Functional Cluster 2: Stremio Stream & Catalog Addons -->
  <StremioAddonsSettings />
</div>

<!-- Modal 1: Manage Fshare Catalog Sources -->
<Modal
  open={showFshareModal}
  onClose={() => {
    showFshareModal = false;
  }}
  maxWidth="720px"
  accent="var(--cui-primary)"
  ariaLabel="Manage Fshare Catalog Sources"
>
  {#snippet header()}
    <div class="modal-title-wrap">
      <img class="tile-logo" src="/images/logo_fshare.png" alt="" />
      <div>
        <h3>Fshare Catalog Sources</h3>
        <p class="modal-subtitle">
          Add individual Fshare folder URLs, import a <code>.txt</code> list, or load the bundled curated
          folder catalog.
        </p>
      </div>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close Fshare catalog dialog"
      onclick={() => {
        showFshareModal = false;
      }}
    >
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  <div class="fshare-modal-body">
    <div class="pill-strip">
      <span class="metric-pill">
        <span class="pill-key">Folders</span>
        <strong>{displayedFolderCount.toLocaleString()}</strong>
      </span>
      <span class="metric-pill">
        <span class="pill-key">Indexed Items</span>
        <strong>{indexedItemCount.toLocaleString()}</strong>
      </span>
      <span class="metric-pill">
        <span class="pill-key">Status</span>
        <strong>{syncStateLabel} · {formattedLastSync}</strong>
      </span>
    </div>

    {#if catalogNotice && catalogNoticeKind === 'error'}
      <div class="tile-error-bar" role="alert">
        <span class="material-icons" aria-hidden="true">warning_amber</span>
        <span>{singleLineText(catalogNotice)}</span>
        <button
          type="button"
          class="dismiss-notice-btn"
          aria-label="Dismiss error"
          onclick={() => {
            catalogNotice = '';
            catalogNoticeKind = '';
          }}
        >
          <span class="material-icons" aria-hidden="true">close</span>
        </button>
      </div>
    {:else if catalogNotice}
      <p class="catalog-feedback-ok" role="status">
        <span class="material-icons" aria-hidden="true">check_circle</span>
        <span>{singleLineText(catalogNotice)}</span>
      </p>
    {/if}

    <form
      class="source-entry"
      onsubmit={(event) => {
        event.preventDefault();
        void addSingleSource();
      }}
    >
      <input
        id="fshare-single-url"
        class="modal-input mono"
        aria-label="Fshare folder URL"
        bind:value={singleUrl}
        placeholder={singleUrlPlaceholder}
        disabled={addingSingle}
      />
      <button
        type="button"
        class="upload-txt-btn"
        title="Upload local .txt folder list"
        aria-label="Upload local .txt folder list"
        disabled={importingBulk}
        onclick={() => sourceFileInput?.click()}
      >
        <span class="material-icons" aria-hidden="true">upload_file</span>
        <span>.txt</span>
      </button>
      <Button
        type="submit"
        size="sm"
        variant="primary"
        loading={addingSingle}
        disabled={addingSingle || !singleUrl.trim()}
      >
        Add Folder
      </Button>
      <input
        bind:this={sourceFileInput}
        class="sr-only"
        type="file"
        aria-label="Upload Fshare folder list text file"
        accept=".txt,text/plain"
        onchange={(event) => stageSourceFile(event.currentTarget.files)}
      />
    </form>

    {#if stagedFileName}
      <div class="staged-bar">
        <span class="staged-name mono" title={stagedFileName}>{stagedFileName}</span>
        <div class="staged-actions">
          <Button size="sm" variant="ghost" disabled={importingBulk} onclick={clearBulkInput}>
            Clear
          </Button>
          <Button
            size="sm"
            variant="primary"
            loading={importingBulk}
            disabled={importingBulk}
            onclick={importBulkSources}
          >
            Import .txt
          </Button>
        </div>
      </div>
    {/if}

    <div class="bundled-bar">
      <div class="bundled-copy">
        <strong>Curated Vietnamese &amp; 4K Folder List</strong>
        <span>Load or merge the built-in <code>fshare_folder_list.txt</code> bundle.</span>
      </div>
      <Button
        size="sm"
        variant="secondary"
        icon="playlist_add_check"
        loading={loadingBundled}
        disabled={loadingBundled || importingBulk}
        onclick={loadBundledFolderList}
      >
        Load Bundled List
      </Button>
    </div>

    <div class="folders-list-section">
      <div class="folders-list-head">
        <label class="list-label" for="fshare-source-filter">
          Configured Folders ({filteredSources.length.toLocaleString()})
        </label>
        <input
          id="fshare-source-filter"
          class="modal-input filter-input"
          aria-label="Filter configured Fshare sources"
          bind:value={filterQuery}
          oninput={() => {
            visibleCount = INITIAL_VISIBLE_SOURCES;
          }}
          placeholder="Search folder label, code, or URL…"
        />
      </div>

      {#if loadingCatalog && sources.length === 0}
        <p class="empty-sources" role="status">Loading configured folder sources…</p>
      {:else if sources.length === 0}
        <p class="empty-sources">
          No folders configured yet — load the bundled list or add a folder URL above.
        </p>
      {:else if filteredSources.length === 0}
        <p class="empty-sources">No folders match "{filterQuery.trim()}".</p>
      {:else}
        <ul class="source-rows" aria-label="Configured Fshare folder sources">
          {#each visibleSources as source (source.source_id)}
            <li class="source-row">
              <div class="source-meta">
                <div class="source-title-line">
                  <strong class="source-label" title={source.label}>{source.label}</strong>
                  <span class="source-code mono">{source.code}</span>
                </div>
                <a
                  class="source-url mono"
                  href={source.url}
                  target="_blank"
                  rel="noreferrer external"
                >
                  {source.url}
                </a>
              </div>
              <button
                type="button"
                class="delete-source-btn"
                title={`Delete ${source.label}`}
                aria-label={`Delete source ${source.label}`}
                disabled={deletingSourceId === source.source_id}
                onclick={() => removeSource(source)}
              >
                <span class="material-icons" aria-hidden="true">delete_outline</span>
              </button>
            </li>
          {/each}
        </ul>

        {#if filteredSources.length > visibleCount}
          <Button
            size="sm"
            variant="ghost"
            width="100%"
            onclick={() => {
              visibleCount += VISIBLE_STEP;
            }}
          >
            Show More ({(filteredSources.length - visibleCount).toLocaleString()} remaining)
          </Button>
        {/if}
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <div class="modal-footer-split">
      <Button
        size="sm"
        variant="secondary"
        icon="sync"
        loading={startingSync}
        disabled={startingSync || syncStatus?.status === 'syncing'}
        onclick={triggerSyncNow}
      >
        {syncStatus?.status === 'syncing' ? 'Syncing…' : 'Sync Catalog Now'}
      </Button>
      <Button
        size="sm"
        variant="primary"
        onclick={() => {
          showFshareModal = false;
        }}
      >
        Done
      </Button>
    </div>
  {/snippet}
</Modal>

<!-- Modal 2: Configure Prowlarr Multi-Indexer Bridge -->
<Modal
  open={showProwlarrModal}
  onClose={() => {
    if (!savingProwlarr) showProwlarrModal = false;
  }}
  maxWidth="520px"
  accent="var(--cui-gold)"
  ariaLabel="Configure Prowlarr Bridge"
>
  {#snippet header()}
    <div class="modal-title-wrap">
      <img class="tile-logo" src="/images/integrations/prowlarr.svg" alt="" />
      <div>
        <h3>Configure Prowlarr Bridge</h3>
        <p class="modal-subtitle">
          Query your external Prowlarr server across all enabled torrent and Usenet indexers.
        </p>
      </div>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close Prowlarr configuration dialog"
      disabled={savingProwlarr}
      onclick={() => {
        showProwlarrModal = false;
      }}
    >
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  <form
    class="prowlarr-modal-form"
    onsubmit={(event) => {
      event.preventDefault();
      void saveProwlarr();
    }}
  >
    {#if prowlarrChangedElsewhere}
      <button type="button" class="reload-config" onclick={() => resetProwlarrForm()}>
        Configuration changed elsewhere · Reload latest values
      </button>
    {/if}

    <div class="modal-field">
      <label for="prowlarr-url">Server URL</label>
      <input
        id="prowlarr-url"
        class="modal-input mono"
        bind:value={prowlarrUrl}
        placeholder="http://localhost:9696"
        spellcheck="false"
      />
      <span class="field-hint">Base URL of your Prowlarr instance (including port).</span>
    </div>

    <div class="modal-field">
      <label for="prowlarr-key">API Key</label>
      <input
        id="prowlarr-key"
        class="modal-input mono"
        type="password"
        bind:value={prowlarrApiKey}
        placeholder="Prowlarr Settings -> General -> API Key"
        autocomplete="off"
        spellcheck="false"
      />
      <span class="field-hint">Found in Prowlarr under Settings → General → Security.</span>
    </div>

    {#if prowlarrError}
      <div class="tile-error-bar" role="alert">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <span>{singleLineText(prowlarrError)}</span>
      </div>
    {:else if prowlarrFeedback}
      <p class="catalog-feedback-ok" role="status">
        <span class="material-icons" aria-hidden="true">check_circle</span>
        <span>{singleLineText(prowlarrFeedback)}</span>
      </p>
    {/if}
  </form>

  {#snippet footer()}
    <div class="modal-footer-right">
      <Button
        variant="secondary"
        size="sm"
        icon="network_check"
        loading={testingProwlarr}
        disabled={testingProwlarr || savingProwlarr}
        onclick={testProwlarr}
      >
        Test
      </Button>
      <Button
        variant="ghost"
        size="sm"
        disabled={savingProwlarr}
        onclick={() => {
          showProwlarrModal = false;
        }}
      >
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        loading={savingProwlarr}
        disabled={savingProwlarr}
        onclick={() => void saveProwlarr()}
      >
        Save
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .sources-tab-shell {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
    width: 100%;
    max-width: 1280px;
    margin: 0 auto;
    min-width: 0;
    padding-bottom: var(--cui-space-xl);
  }

  .sibling-guide-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 0.65rem 0.9rem;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-2));
    font-size: 0.76rem;
    color: var(--cui-text-secondary);
  }

  .guide-copy {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex: 1 1 320px;
    min-width: 0;
    line-height: 1.45;
  }

  .guide-copy .material-icons {
    color: var(--cui-primary);
    font-size: 1.1rem;
    flex-shrink: 0;
  }

  .guide-copy strong {
    color: var(--cui-text-primary);
  }

  .inline-tab-link {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    height: 32px;
    padding: 0 0.75rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 36%, var(--cui-glass-border));
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-0);
    color: var(--cui-primary);
    font: 700 0.72rem/1 var(--cui-font-mono);
    text-decoration: none;
    white-space: nowrap;
  }

  .inline-tab-link:hover {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-0));
  }

  .inline-tab-link .material-icons {
    font-size: 0.95rem;
  }

  .cluster-section {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .cluster-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .cluster-title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.55rem;
  }

  .cluster-title-row h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.96rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .bridges-tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 300px), 1fr));
    gap: var(--cui-space-sm);
  }

  .bridge-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.8rem;
    padding: 0.95rem 1.05rem;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
  }

  .fshare-tile {
    border-color: color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
  }

  .prowlarr-tile {
    border-color: color-mix(in srgb, var(--cui-gold) 26%, var(--cui-glass-border));
  }

  .tile-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.65rem;
  }

  .tile-identity {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    min-width: 0;
  }

  .tile-logo {
    width: 28px;
    height: 28px;
    object-fit: contain;
    flex-shrink: 0;
  }

  .tile-identity h4 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: 0.9rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .tile-sub {
    margin: 2px 0 0;
    font-size: 0.74rem;
    color: var(--cui-text-secondary);
    line-height: 1.35;
  }

  .tile-top-right {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }

  .icon-refresh-btn {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .icon-refresh-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
  }

  .icon-refresh-btn .material-icons {
    font-size: 0.95rem;
  }

  .spinning {
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .pill-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .metric-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    max-width: 100%;
    padding: 3px 9px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    font: 600 0.68rem/1.3 var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .metric-pill .pill-key {
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .metric-pill strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 220px;
  }

  .prowlarr-status-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    padding: 3px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    font: 700 0.65rem/1.2 var(--cui-font-mono);
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .prowlarr-status-pill .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--cui-text-tertiary);
  }

  .prowlarr-status-pill.connected {
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
    color: var(--cui-secondary);
  }

  .prowlarr-status-pill.connected .status-dot {
    background: var(--cui-secondary);
  }

  .prowlarr-status-pill.unreachable {
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    color: var(--cui-danger);
  }

  .prowlarr-status-pill.unreachable .status-dot {
    background: var(--cui-danger);
  }

  .tile-error-bar {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.4rem 0.65rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: 0.73rem;
  }

  .tile-error-bar .material-icons {
    font-size: 0.95rem;
    flex-shrink: 0;
  }

  .tile-error-bar span:nth-child(2) {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tile-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 0.45rem;
    padding-top: 0.55rem;
    border-top: 1px solid var(--cui-glass-border);
  }

  /* ── Modals ── */
  .modal-title-wrap {
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    min-width: 0;
  }

  .modal-title-wrap h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .modal-subtitle {
    margin: 3px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .fshare-modal-body {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .catalog-feedback-ok {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.45rem 0.65rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 9%, var(--cui-surface-1));
    color: var(--cui-secondary);
    font-size: 0.75rem;
  }

  .catalog-feedback-ok .material-icons {
    font-size: 0.95rem;
  }

  .dismiss-notice-btn {
    display: grid;
    place-items: center;
    border: 0;
    background: transparent;
    color: inherit;
    cursor: pointer;
    padding: 2px;
  }

  .source-entry {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }

  .modal-input {
    min-height: 38px;
    padding: 0.45rem 0.7rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-size: 0.8rem;
  }

  .modal-input.mono {
    font-family: var(--cui-font-mono);
  }

  .source-entry .modal-input {
    flex: 1 1 240px;
    min-width: 0;
  }

  .modal-input:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 1px;
  }

  .upload-txt-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    height: 38px;
    padding: 0 0.65rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 700 0.72rem/1 var(--cui-font-mono);
    cursor: pointer;
  }

  .upload-txt-btn:hover:not(:disabled) {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
  }

  .upload-txt-btn .material-icons {
    font-size: 1rem;
  }

  .staged-bar,
  .bundled-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.6rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }

  .staged-name {
    font: 600 0.75rem/1.3 var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .staged-actions {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .bundled-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.74rem;
    color: var(--cui-text-secondary);
  }

  .bundled-copy strong {
    color: var(--cui-text-primary);
    font-size: 0.8rem;
  }

  .folders-list-section {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding-top: 0.4rem;
    border-top: 1px solid var(--cui-glass-border);
  }

  .folders-list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .list-label {
    font: 700 0.72rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  .filter-input {
    flex: 1 1 220px;
    max-width: 300px;
  }

  .source-rows {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 260px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .source-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.45rem 0.65rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
  }

  .source-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .source-title-line {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }

  .source-label {
    font-size: 0.78rem;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .source-code {
    padding: 1px 6px;
    border-radius: var(--cui-radius-sm, 4px);
    background: var(--cui-surface-0);
    color: var(--cui-text-tertiary);
    font: 600 0.66rem/1.3 var(--cui-font-mono);
    flex-shrink: 0;
  }

  .source-url {
    font: 400 0.68rem/1.3 var(--cui-font-mono);
    color: var(--cui-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-decoration: none;
  }

  .source-url:hover {
    text-decoration: underline;
  }

  .delete-source-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm, 6px);
    background: transparent;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    flex-shrink: 0;
  }

  .delete-source-btn:hover:not(:disabled) {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 40%, var(--cui-glass-border));
  }

  .empty-sources {
    margin: 0;
    padding: 1rem;
    text-align: center;
    font-size: 0.78rem;
    color: var(--cui-text-secondary);
  }

  .prowlarr-modal-form {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .modal-field {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .modal-field label {
    font: 700 0.72rem/1.2 var(--cui-font-mono);
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  .field-hint {
    font-size: 0.72rem;
    color: var(--cui-text-tertiary);
  }

  .reload-config {
    padding: 0.45rem 0.65rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 12%, var(--cui-surface-1));
    color: var(--cui-gold);
    font: 700 0.72rem/1.3 var(--cui-font-mono);
    cursor: pointer;
    text-align: left;
  }

  .modal-footer-split {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .modal-footer-right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  @media (prefers-reduced-motion: reduce) {
    .spinning {
      animation: none;
    }
  }
</style>
